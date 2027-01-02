//! The rows of the settings. What there is, and what it is set to, the engine says; a click or a
//! word typed goes back to it.

use std::collections::HashMap;

use essefin_engine::preferences::{Ask, Choice, Kind, Row};
use essefin_engine::settings::ColorStyle;
use essefin_engine::settings::app::PALETTES;
use essefin_engine::video::subtitle_look::Look;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::base::A11yDisabledExt as _;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::color_picker::{ColorPickerEvent, ColorPickerState, ColorSelect};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::searchable_list::{SearchableListItem, SearchableVec};
use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Disableable as _, Icon, IndexPath, Sizable as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use serde_json::Value;

use super::look::{colour, css, subtitles};
use super::mpv::REST;
use super::{SettingsPage, WHOLE, home_screen};
use crate::look::material::Palette;
use crate::look::rows::keys_of;
use crate::look::widgets::{progress, segmented, setting_row};
use crate::pages::mpv::{field, pill, sign};
use crate::words::tr;

/// More choices are looked for by their names.
const MANY: usize = 20;
/// Pills side by side are not wider.
const PILLS: usize = 440;
/// How wide a control is that could have any width.
const WIDE: Pixels = px(280.);
const HIGH: Pixels = px(40.);
const COLOURS: [&str; 8] = ["#ffffff", "#eeeeee", "#ffff00", "#ffd54f", "#00ffff", "#00ff00", "#ff8a80", "#90caf9"];

/// One of many, as the list to look through has it.
#[derive(Clone)]
pub struct Named(Choice);

impl SearchableListItem for Named {
    type Value = Value;

    fn title(&self) -> SharedString {
        self.0.label.clone().into()
    }

    fn value(&self) -> &Value {
        &self.0.value
    }
}

type Listed = SelectState<SearchableVec<Named>>;

struct List {
    state: Entity<Listed>,
    given: (Vec<Choice>, Option<usize>),
    _events: Subscription,
}

struct Slide {
    state: Entity<SliderState>,
    given: f64,
    _events: Subscription,
}

struct Typed {
    state: Entity<InputState>,
    given: String,
    /// What was typed is not kept yet.
    waits: Option<Task<()>>,
    _events: Subscription,
}

struct Coloured {
    state: Entity<ColorPickerState>,
    given: String,
    _events: Subscription,
}

/// What a control has of its own, by the row it is in.
#[derive(Default)]
pub struct Kept {
    lists: HashMap<String, List>,
    slides: HashMap<String, Slide>,
    typed: HashMap<String, Typed>,
    colours: HashMap<String, Coloured>,
}

/// The colours of the program, which are chosen by seeing them.
pub const PALETTE: &str = "palette";

/// As it is written beside a slider.
fn number(n: f64) -> String {
    ((n * 100.).round() / 100.).to_string()
}

fn at(now: Option<usize>) -> Option<IndexPath> {
    now.map(|n| IndexPath::default().row(n))
}

impl SettingsPage {
    /// `place`: where it stands, when it was looked for.
    pub(super) fn row(&mut self, row: &Row, place: Option<&str>, narrow: bool, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if let Kind::Look(style) = &row.kind {
            return self.preview(row, style, p, cx).into_any_element();
        }
        if let Kind::Order(all) = &row.kind {
            let name = place.map(|place| v_flex().child(div().text_xs().text_color(p.primary).child(place.to_owned())).child(row.label.clone()));
            return v_flex().gap_3().children(name).child(self.order(row, all, p, cx)).into_any_element();
        }
        if home_screen::is_drawn(&row.id) {
            return self.home_row(row, place, narrow, p, window, cx);
        }
        // These have room beside the words in the smallest window.
        let small = matches!(row.kind, Kind::Switch(_));
        let dim = self.does_nothing(row);
        let control = self.control(row, narrow, p, window, cx);
        let control = if dim { div().opacity(0.4).child(control).into_any_element() } else { control };
        let help = v_flex().gap_1p5().max_w(px(640.)).children(row.help.split("\n\n").filter(|t| !t.trim().is_empty()).map(|t| div().child(t.trim().to_owned())));
        let label = v_flex().children(place.map(|place| div().text_xs().text_color(p.primary).child(place.to_owned()))).child(div().when(dim, |d| d.opacity(0.5)).child(row.label.clone()));
        if narrow && !small {
            return v_flex().gap_3().child(setting_row(label, help, div(), p)).child(control).into_any_element();
        }
        setting_row(label, help, div().flex_none().child(control), p).into_any_element()
    }

    /// Without colours there is none to choose. (What the colour is for says so.)
    fn does_nothing(&self, row: &Row) -> bool {
        matches!(row.id.as_str(), PALETTE | "pictureColours") && self.app.color_style() == ColorStyle::Mono
    }

    fn control(&mut self, row: &Row, narrow: bool, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let id = row.id.clone();
        let wide = |d: Div| if narrow { d.w_full() } else { d.w(WIDE) };
        match &row.kind {
            Kind::Switch(on) => Switch::new(SharedString::from(id.clone()))
                .checked(*on)
                .disabled(self.does_nothing(row))
                .accessibility_label(row.label.clone())
                .on_click(cx.listener(move |this, on: &bool, _, cx| this.set(&id, &Value::Bool(*on), cx)))
                .into_any_element(),
            Kind::Choice { options, now } if row.id == PALETTE => self.dots(row, options, *now, p, window, cx).into_any_element(),
            Kind::Choice { options, now } if options.len() > MANY => {
                let list = self.list(&id, options, *now, window, cx);
                let select = Select::new(&list).h(HIGH).rounded(px(12.)).search_placeholder(tr("Search")).placeholder(tr("Custom")).accessibility_label(row.label.clone());
                wide(div()).id(SharedString::from(id)).test_support().child(select).into_any_element()
            }
            Kind::Choice { options, now } => {
                let letters: usize = options.iter().map(|o| o.label.chars().count() * 8 + 26).sum();
                if options.len() > 5 || letters > PILLS { self.menu(row, options, *now, narrow, cx).into_any_element() } else { self.pills(row, options, *now, cx).into_any_element() }
            }
            Kind::Slider { now, min, max, step } => {
                let state = self.slide(&id, *now, (*min, *max, *step), window, cx);
                let slider = div().id(SharedString::from(id)).test_support().flex_1().min_w_0().child(Slider::new(&state).accessibility_label(row.label.clone()));
                let value = div().flex_none().text_sm().text_right().text_color(p.on_surface_variant);
                match home_screen::says(&row.id, *now) {
                    // (Words need more room than a number.)
                    Some(says) => wide(h_flex().gap_3()).when(!narrow, |d| d.w(px(400.))).child(slider).child(value.w(px(150.)).child(says)).into_any_element(),
                    None => wide(h_flex().gap_3()).child(slider).child(value.w(px(40.)).child(number(*now))).into_any_element(),
                }
            }
            Kind::Text(now) => {
                let state = self.typed(&id, now, window, cx);
                wide(h_flex()).child(field(SharedString::from(id), &state, row.label.clone().into(), false, false, p, cx)).into_any_element()
            }
            Kind::Folder(now) => self.folder(row, now, p, cx).into_any_element(),
            Kind::Color(now) => {
                let state = self.coloured(&id, now, window, cx);
                let select = ColorSelect::new(&state).featured_colors(COLOURS.iter().filter_map(|c| colour(c)).collect()).accessibility_label(row.label.clone()).h(HIGH).rounded(px(12.));
                wide(div()).id(SharedString::from(id)).test_support().child(select).into_any_element()
            }
            Kind::Actions { now, buttons } => {
                let said = (!now.is_empty()).then(|| div().text_sm().text_color(p.on_surface_variant).child(now.clone()));
                let buttons: Vec<Button> = buttons.iter().map(|button| self.action(&id, button, cx)).collect();
                h_flex().id(SharedString::from(id)).test_support().flex_wrap().gap_2().children(said).children(buttons).into_any_element()
            }
            Kind::Progress(percent) => h_flex()
                .id(SharedString::from(id))
                .test_support()
                .role(Role::ProgressIndicator)
                .aria_label(format!("{}: {percent} %", row.label))
                .gap_3()
                .child(progress(*percent, px(160.), p))
                .child(div().w(px(40.)).flex_none().text_sm().text_right().text_color(p.on_surface_variant).child(format!("{percent} %")))
                .into_any_element(),
            Kind::Button(ask) => {
                let ask = ask.clone();
                pill(SharedString::from(id.clone()), None, ask.title.clone())
                    .outline()
                    .on_click(cx.listener(move |_, _, window, cx| Self::ask(&id, &ask, window, cx)))
                    .into_any_element()
            }
            Kind::Look(_) | Kind::Order(_) | Kind::Bars(_) => div().into_any_element(),
        }
    }

    /// Things under each other, each with a button that moves it up and one that moves it down.
    fn order(&self, row: &Row, all: &[Choice], p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let values: Vec<Value> = all.iter().map(|o| o.value.clone()).collect();
        let lines = all.iter().enumerate().map(|(n, o)| {
            let step = |name: &'static str, icon: Lucide, says: SharedString, to: Option<usize>, cx: &mut Context<Self>| {
                let (id, mut new) = (row.id.clone(), values.clone());
                if let Some(to) = to {
                    new.swap(n, to);
                }
                let new = Value::from(new);
                let whole = format!("{says}: {}", o.label);
                sign(name, icon, says)
                    .ghost()
                    .disabled(to.is_none())
                    .accessibility_label(whole)
                    .on_click(cx.listener(move |this, _, _, cx| this.set(&id, &new, cx)))
            };
            let (up, down) = (n.checked_sub(1), Some(n + 1).filter(|n| *n < all.len()));
            h_flex()
                // (By what it is, so that the keys go with it.)
                .id(SharedString::from(format!("{}:{}", row.id, o.value.as_str().unwrap_or_default())))
                .role(Role::ListItem)
                .aria_label(o.label.clone())
                .h(px(48.))
                .pl_4()
                .pr_2()
                .gap_2()
                .rounded(px(12.))
                .bg(p.surface_container_high)
                .child(div().flex_1().min_w_0().truncate().child(o.label.clone()))
                .child(step("up", Lucide::ChevronUp, tr("MoveUp"), up, cx))
                .child(step("down", Lucide::ChevronDown, tr("MoveDown"), down, cx))
                .test_support()
        });
        let lines: Vec<_> = lines.collect();
        v_flex().id(SharedString::from(row.id.clone())).role(Role::List).aria_label(row.label.clone()).max_w(px(640.)).gap_1().children(lines).test_support()
    }

    fn action(&self, id: &str, button: &Choice, cx: &mut Context<Self>) -> Button {
        let (id, value) = (id.to_owned(), button.value.clone());
        let name = SharedString::from(format!("{id}:{}", value.as_str().unwrap_or_default()));
        pill(name, None, button.label.clone()).outline().on_click(cx.listener(move |this, _, _, cx| this.set(&id, &value, cx)))
    }

    fn pills(&self, row: &Row, options: &[Choice], now: Option<usize>, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let names: Vec<SharedString> = options.iter().map(|o| o.label.clone().into()).collect();
        let (id, values) = (row.id.clone(), options.iter().map(|o| o.value.clone()).collect::<Vec<_>>());
        let picked = cx.listener(move |this, picked: &Vec<usize>, _, cx| {
            if let Some(value) = picked.first().and_then(|n| values.get(*n)) {
                this.set(&id, value, cx);
            }
        });
        h_flex().child(segmented(row.id.clone(), &names, now, picked).max_w_full())
    }

    /// Each colour as itself, with its name for who rests on it or listens.
    fn dots(&self, row: &Row, options: &[Choice], now: Option<usize>, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let off = self.does_nothing(row);
        let dot = |(n, option): (usize, &Choice)| {
            let id = ElementId::from((SharedString::from(row.id.clone()), n));
            let (keys, _) = keys_of(&id, window, cx);
            let (row, value, name) = (row.id.clone(), option.value.clone(), SharedString::from(option.label.clone()));
            let colour = PALETTES.iter().find(|(name, _)| option.value == *name).map_or(0, |(_, colour)| *colour);
            let (chosen, says) = (now == Some(n), name.clone());
            div()
                .id(id)
                .role(Role::RadioButton)
                .aria_label(name)
                .aria_toggled(if chosen { Toggled::True } else { Toggled::False })
                .p(px(2.))
                .rounded_full()
                .border_2()
                .border_color(transparent_black())
                .tooltip(move |window, cx| Tooltip::new(says.clone()).build(window, cx))
                .child(
                    div()
                        .size(px(28.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .border_1()
                        .border_color(p.outline)
                        .bg(rgb(colour))
                        .when(chosen, |d| d.child(Icon::new(Lucide::Check).with_size(px(18.)).text_color(white()))),
                )
                .test_support()
                .when(!off, |d| {
                    d.cursor_pointer().focus_visible(|s| s.border_color(p.primary)).on_click(cx.listener(move |this, _, _, cx| this.set(&row, &value, cx))).track_focus(&keys)
                })
                .a11y_disabled(off)
        };
        let dots: Vec<_> = options.iter().enumerate().map(dot).collect();
        h_flex().id(SharedString::from(row.id.clone())).role(Role::RadioGroup).aria_label(row.label.clone()).flex_wrap().gap_1().children(dots).test_support()
    }

    fn menu(&self, row: &Row, options: &[Choice], now: Option<usize>, narrow: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let shown: SharedString = now.map_or_else(|| tr("Custom"), |n| options[n].label.clone().into());
        let (id, options, this) = (row.id.clone(), options.to_vec(), cx.weak_entity());
        let button = Button::new(SharedString::from(id.clone()))
            .outline()
            .rounded(ButtonRounded::Size(px(12.)))
            .h(HIGH)
            .dropdown_caret(true)
            .accessibility_label(format!("{}: {shown}", row.label))
            .label(shown);
        let button = if narrow { button.w_full() } else { button.min_w(px(140.)) };
        button.dropdown_menu_with_anchor(if narrow { Anchor::TopLeft } else { Anchor::TopRight }, move |menu, _, _| {
            options.iter().enumerate().fold(menu.min_w(px(180.)).scrollable(options.len() > 12), |menu, (n, o)| {
                let (this, id, value) = (this.clone(), id.clone(), o.value.clone());
                menu.item(PopupMenuItem::new(o.label.clone()).checked(now == Some(n)).on_click(move |_, _, cx| {
                    _ = this.update(cx, |this, cx| this.set(&id, &value, cx));
                }))
            })
        })
    }

    fn folder(&self, row: &Row, now: &str, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (id, name) = (row.id.clone(), SharedString::from(row.label.clone()));
        let browse = pill(SharedString::from(id.clone()), Some(Lucide::FolderOpen), tr("MpvConfBrowse")).outline().on_click(cx.listener(move |_, _, _, cx| {
            let chosen = cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt: Some(name.clone()) });
            let id = id.clone();
            cx.spawn(async move |this, cx| {
                if let Ok(Ok(Some(paths))) = chosen.await
                    && let Some(path) = paths.first().and_then(|path| path.to_str())
                {
                    _ = this.update(cx, |this, cx| this.set(&id, &path.into(), cx));
                }
            })
            .detach();
        }));
        let id = row.id.clone();
        let none = (!now.is_empty()).then(|| {
            sign(SharedString::from(format!("{id}:none")), Lucide::X, tr("ButtonRemove")).ghost().on_click(cx.listener(move |this, _, _, cx| this.set(&id, &"".into(), cx)))
        });
        let path = (!now.is_empty()).then(|| div().min_w_0().max_w(px(260.)).truncate().text_sm().text_color(p.on_surface_variant).child(now.to_owned()));
        h_flex().min_w_0().gap_2().children(path).children(none).child(browse)
    }

    /// What cannot be brought back needs a second word.
    fn ask(id: &str, ask: &Ask, window: &mut Window, cx: &mut Context<Self>) {
        let (id, ask, this) = (id.to_owned(), ask.clone(), cx.weak_entity());
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let (id, this) = (id.clone(), this.clone());
            dialog
                .title(ask.title.clone())
                .description(ask.text.clone())
                .ok_text(ask.yes.clone())
                .cancel_text(tr("ButtonCancel"))
                .show_cancel(true)
                .on_ok(move |_, _, cx| {
                    _ = this.update(cx, |this, cx| this.set(&id, &Value::Null, cx));
                    true
                })
        });
    }

    /// A piece of a film, and what is said in it.
    fn preview(&self, row: &Row, look: &Look, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        const TALL: f32 = 252.;
        let sky = linear_gradient(160., linear_color_stop(rgb(0x4a_5a_78), 0.), linear_color_stop(rgb(0x12_15_1d), 1.));
        let picture = div()
            .id("previewBox")
            .test_support()
            .relative()
            .h(px(TALL))
            .w(px(TALL * 16. / 9.))
            .max_w_full()
            .rounded(px(16.))
            .overflow_hidden()
            .bg(sky)
            .child(subtitles(row.label.clone().into(), look, TALL, cx));
        let whole = Switch::new(WHOLE).checked(self.whole).accessibility_label(tr("SubtitlePreviewWhole")).on_click(cx.listener(|this, on: &bool, _, cx| {
            this.whole = *on;
            cx.notify();
        }));
        v_flex().gap_5().child(h_flex().justify_center().child(picture)).child(setting_row(tr("SubtitlePreviewWhole"), "", whole, p))
    }

    /// The same over everything, where a video would show them.
    pub(super) fn over_all(&self, pages: &[essefin_engine::preferences::Page], window: &Window, cx: &App) -> Option<impl IntoElement + use<>> {
        let row = pages.iter().flat_map(|page| &page.cards).flat_map(|card| &card.rows).find(|row| matches!(row.kind, Kind::Look(_)))?;
        let Kind::Look(look) = &row.kind else { return None };
        let room = window.viewport_size();
        let words = subtitles(row.label.clone().into(), look, f32::from(room.height), cx);
        // (No clicks are for it.)
        let all = div().id("subtitles-over-all").test_support().relative().w(room.width).h(room.height).child(words);
        Some(deferred(anchored().position(Point::default()).child(all)))
    }

    // ------------------------------------------------------------------ what controls keep

    fn list(&mut self, id: &str, options: &[Choice], now: Option<usize>, window: &mut Window, cx: &mut Context<Self>) -> Entity<Listed> {
        let named = || SearchableVec::new(options.iter().cloned().map(Named).collect::<Vec<_>>());
        if let Some(list) = self.kept.lists.get_mut(id) {
            if list.given.0 != options {
                list.state.update(cx, |state, cx| state.set_items(named(), window, cx));
            }
            if list.given.0 != options || list.given.1 != now {
                list.given = (options.to_vec(), now);
                list.state.update(cx, |state, cx| match now {
                    Some(n) => state.set_selected_value(&options[n].value, window, cx),
                    None => state.set_selected_index(None, window, cx),
                });
            }
            return list.state.clone();
        }
        let state = cx.new(|cx| SelectState::new(named(), at(now), window, cx).searchable(true));
        let of = id.to_owned();
        let _events = cx.subscribe(&state, move |this, _, event: &SelectEvent<SearchableVec<Named>>, cx| {
            if let SelectEvent::Confirm(Some(value)) = event {
                this.set(&of, value, cx);
            }
        });
        self.kept.lists.insert(id.to_owned(), List { state: state.clone(), given: (options.to_vec(), now), _events });
        state
    }

    fn slide(&mut self, id: &str, now: f64, (min, max, step): (f64, f64, f64), window: &mut Window, cx: &mut Context<Self>) -> Entity<SliderState> {
        if let Some(slide) = self.kept.slides.get_mut(id) {
            if slide.given != now {
                slide.given = now;
                // (It is there already where it was moved by hand.)
                if (f64::from(slide.state.read(cx).value().start()) - now).abs() > step / 2. {
                    slide.state.update(cx, |state, cx| state.set_value(now as f32, window, cx));
                }
            }
            return slide.state.clone();
        }
        let state = cx.new(|_| SliderState::new().min(min as f32).max(max as f32).step(step as f32).default_value(now as f32));
        let of = id.to_owned();
        let _events = cx.subscribe(&state, move |this, _, event: &SliderEvent, cx| {
            if let SliderEvent::Change(to) = event {
                this.set(&of, &f64::from(to.start()).into(), cx);
            }
        });
        self.kept.slides.insert(id.to_owned(), Slide { state: state.clone(), given: now, _events });
        state
    }

    fn typed(&mut self, id: &str, now: &str, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        if let Some(typed) = self.kept.typed.get_mut(id) {
            if typed.given != now {
                typed.given = now.to_owned();
                if typed.waits.is_none() && !typed.state.focus_handle(cx).is_focused(window) {
                    typed.state.update(cx, |state, cx| state.set_value(now.to_owned(), window, cx));
                }
            }
            return typed.state.clone();
        }
        let state = cx.new(|cx| InputState::new(window, cx).default_value(now.to_owned()));
        let of = id.to_owned();
        let _events = cx.subscribe(&state, move |this, _, event: &InputEvent, cx| match event {
            InputEvent::Change => {
                let name = of.clone();
                let rest = cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(REST).await;
                    _ = this.update(cx, |this, cx| this.keep(&name, cx));
                });
                if let Some(typed) = this.kept.typed.get_mut(&of) {
                    typed.waits = Some(rest);
                }
            }
            InputEvent::Blur | InputEvent::PressEnter { .. } => this.keep(&of, cx),
            _ => {}
        });
        self.kept.typed.insert(id.to_owned(), Typed { state: state.clone(), given: now.to_owned(), waits: None, _events });
        state
    }

    fn keep(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(typed) = self.kept.typed.get_mut(id) else { return };
        if typed.waits.take().is_some() {
            let text = typed.state.read(cx).value().to_string();
            self.set(id, &text.into(), cx);
        }
    }

    /// Other rows come: what was typed is kept, and the rest is made anew when it is needed.
    pub(super) fn leave_rows(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<String> = self.kept.typed.keys().cloned().collect();
        ids.iter().for_each(|id| self.keep(id, cx));
        self.kept = Kept::default();
    }

    fn coloured(&mut self, id: &str, now: &str, window: &mut Window, cx: &mut Context<Self>) -> Entity<ColorPickerState> {
        let value = colour(now).unwrap_or_else(white);
        if let Some(kept) = self.kept.colours.get_mut(id) {
            if kept.given != now {
                kept.given = now.to_owned();
                if kept.state.read(cx).value().is_none_or(|c| css(c) != css(value)) {
                    kept.state.update(cx, |state, cx| state.set_value(value, window, cx));
                }
            }
            return kept.state.clone();
        }
        let state = cx.new(|cx| ColorPickerState::new(window, cx).default_value(value));
        let of = id.to_owned();
        let _events = cx.subscribe(&state, move |this, _, event: &ColorPickerEvent, cx| {
            if let ColorPickerEvent::Change(Some(colour)) = event {
                this.set(&of, &css(*colour).into(), cx);
            }
        });
        self.kept.colours.insert(id.to_owned(), Coloured { state: state.clone(), given: now.to_owned(), _events });
        state
    }

    #[cfg(test)]
    pub fn slid(&self, id: &str, cx: &App) -> Option<f32> {
        self.kept.slides.get(id).map(|s| s.state.read(cx).value().start())
    }
}
