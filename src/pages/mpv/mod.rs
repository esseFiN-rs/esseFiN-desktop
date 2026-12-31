//! "Player configuration (mpv)": the user's own options, keys, scripts and profiles of mpv, with
//! controls or as text. The engine has the files and says what there is ([`ConfigState`]); here
//! it is drawn, and what is done to it is told.

mod bindings;
mod fields;
mod parts;
mod rows;
mod scripts;
mod sheets;
#[cfg(test)]
mod tests;
mod text;

use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use essefin_engine::video::player::config::{ConfigTab, Place};
use essefin_engine::video::player::shortcuts::Shows;
use essefin_engine::video::player::{ConfigState, MpvConfig, Player};
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::{Disableable as _, Icon, VirtualListScrollHandle, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use self::fields::Kept;
pub use self::parts::{field, pill, sign};
use self::text::TextSide;
use crate::look::material::{DISPLAY_FONT, Material as _, Palette};
use crate::look::widgets::{icon_button, segmented};
use crate::shortcuts::NOT_YET;
use crate::words::tr;

/// What lies on top and has the keys.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Layer {
    #[default]
    Page,
    Option,
    Binding,
    Picker,
    Question,
}

impl Layer {
    fn of(s: &ConfigState) -> Self {
        match s {
            _ if s.question.is_some() => Self::Question,
            _ if s.picker.is_some() => Self::Picker,
            _ if s.binding.is_some() => Self::Binding,
            _ if s.option.is_some() => Self::Option,
            _ => Self::Page,
        }
    }
}

pub struct MpvPage {
    config: MpvConfig,
    state: ConfigState,
    /// One for each [`Layer`].
    focus: [FocusHandle; 5],
    /// What had the keys in here when it was last drawn.
    had_keys: Option<FocusHandle>,
    kept: Kept,
    /// The options, profiles, or options of a script; how high their rows are.
    list: VirtualListScrollHandle,
    sizes: Rc<Vec<Size<Pixels>>>,
    /// The row something was done in: it stays where it is when others come and go.
    in_hand: Option<String>,
    /// Options that were not set when somebody began to type a value.
    fresh: HashSet<Place>,
    text: Option<TextSide>,
    /// The key bindings, the program's own keys, the scripts, the sheet of an option and of a
    /// binding, and what is wrong with a text.
    scrolls: [ScrollHandle; 6],
    /// In a narrow window the program's own keys fold.
    app_keys: bool,
    /// The next key or button is for the binding in the sheet.
    catching: Option<Subscription>,
    /// The marked place in the list to choose from.
    choices: VirtualListScrollHandle,
    marked: usize,
    /// A name with a value is being added.
    adding: bool,
    /// How much of the window is not its own.
    around: Size<f32>,
    _following: Task<()>,
}

/// A window under this height has no room for a title.
const LOW: f32 = 520.;

const BINDINGS: usize = 0;
const APP_KEYS: usize = 1;
const SCRIPTS: usize = 2;
const OPTION: usize = 3;
const BINDING: usize = 4;
const PROBLEMS: usize = 5;

impl MpvPage {
    pub fn new(player: &Player, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let config = player.mpv_config();
        config.keys(Shows { japanese: true, without: NOT_YET, ..Default::default() }, Vec::new());
        let mut watch = config.watch();
        let state = watch.borrow_and_update().clone();
        let _following = cx.spawn_in(window, async move |this, cx| {
            while watch.changed().await.is_ok() {
                let now = watch.borrow_and_update().clone();
                if this.update_in(cx, |this, window, cx| this.show(now, window, cx)).is_err() {
                    break;
                }
            }
        });
        Self {
            config,
            state,
            focus: std::array::from_fn(|_| cx.focus_handle()),
            had_keys: None,
            kept: Kept::default(),
            list: VirtualListScrollHandle::new(),
            sizes: Rc::default(),
            in_hand: None,
            fresh: HashSet::new(),
            text: None,
            scrolls: std::array::from_fn(|_| ScrollHandle::new()),
            app_keys: false,
            catching: None,
            choices: VirtualListScrollHandle::new(),
            marked: 0,
            adding: false,
            around: Size::default(),
            _following,
        }
    }

    pub fn is_open(&self) -> bool {
        self.state.open
    }

    /// It has something to show: also a question alone does.
    pub fn is_there(&self) -> bool {
        self.state.open || self.state.question.is_some()
    }

    pub fn set_around(&mut self, around: Size<f32>) {
        self.around = around;
    }

    pub fn has_keys(&self, window: &Window, cx: &App) -> bool {
        self.focus[Layer::Page as usize].contains_focused(window, cx)
    }

    /// To the field that finds an option. False: there is none here, or the key belongs to another
    /// field.
    pub fn find(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let there = self.layer() == Layer::Page && self.state.tab == ConfigTab::Options && !self.state.text && !self.kept.have_keys(window, cx);
        let field = self.kept.state("search").cloned().filter(|_| there);
        field.map(|search| search.update(cx, |search, cx| search.focus(window, cx))).is_some()
    }

    /// One step back; out of the page last.
    pub fn back(&self) {
        self.config.back();
    }

    fn layer(&self) -> Layer {
        Layer::of(&self.state)
    }

    fn show(&mut self, now: ConfigState, window: &mut Window, cx: &mut Context<Self>) {
        let before = std::mem::replace(&mut self.state, now);
        let now = self.state.clone();
        if !now.open {
            self.kept = Kept::default();
            self.text = None;
        }
        // Another list begins at its top.
        let other = (before.open, before.tab, before.text, &before.script, &before.search) != (now.open, now.tab, now.text, &now.script, &now.search);
        if other {
            self.fresh.clear();
            for scroll in &self.scrolls[..=SCRIPTS] {
                scroll.set_offset(Point::default());
            }
        }
        if other || !Arc::ptr_eq(&before.rows, &now.rows) {
            self.lay_out(&before, other);
        }
        if before.option.as_ref().map(|o| &o.row.at.name) != now.option.as_ref().map(|o| &o.row.at.name) {
            self.kept.forget("item ");
            self.scrolls[OPTION].set_offset(Point::default());
            self.adding = false;
        }
        if before.option.as_ref().map(|o| o.pairs.len()) != now.option.as_ref().map(|o| o.pairs.len()) {
            self.adding = false;
        }
        if before.binding.as_ref().map(|b| b.version) != now.binding.as_ref().map(|b| b.version) {
            self.kept.forget("bind ");
        }
        if before.binding.is_some() != now.binding.is_some() {
            self.catching = None;
            self.scrolls[BINDING].set_offset(Point::default());
        }
        self.show_text(&before, window, cx);
        if let Some(jump) = now.jump.filter(|j| before.jump != Some(*j)) {
            self.jump(jump.line, cx);
        }
        let chooses = |s: &ConfigState| s.picker.as_ref().map(|p| (p.title.clone(), p.query.clone(), p.items.len()));
        if let Some(picker) = now.picker.as_ref().filter(|_| chooses(&before) != chooses(&now)) {
            self.marked = picker.items.iter().position(|i| i.chosen).filter(|_| picker.query.is_empty()).unwrap_or(0);
            self.choices.scroll_to_item(self.marked, ScrollStrategy::Center);
        }
        let layer = Layer::of(&now);
        if layer != Layer::of(&before) || before.open != now.open {
            self.take_keys(layer, window, cx);
        }
        cx.notify();
    }

    /// What lies on top has the keys, and a field in it that is there to be typed in.
    fn take_keys(&mut self, layer: Layer, window: &mut Window, cx: &mut Context<Self>) {
        self.kept.forget(if layer == Layer::Picker { "choose" } else { "answer" });
        let field = match layer {
            Layer::Picker => Some(self.search_of_choices(window, cx)),
            Layer::Question => self.answer_field(window, cx),
            _ => None,
        };
        match field {
            Some(field) => field.update(cx, |field, cx| field.focus(window, cx)),
            None if self.is_there() => self.focus[layer as usize].focus(window, cx),
            // (The window has them again.)
            None => {}
        }
    }

    /// A button can go with the click on it, and with it the keys would go nowhere.
    fn keep_keys(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_there() {
            self.had_keys = None;
            return;
        }
        let has = window.focused(cx);
        if self.focus[Layer::Page as usize].contains_focused(window, cx) {
            self.had_keys = has;
        } else if has.is_none() || has == self.had_keys {
            self.take_keys(self.layer(), window, cx);
        }
    }

    // ------------------------------------------------------------------ the place

    /// The line of the file that is at the top.
    fn top_line(&self, cx: &App) -> Option<usize> {
        if self.state.text {
            return self.text.as_ref()?.top_line(cx);
        }
        match self.state.tab {
            ConfigTab::Bindings => {
                let first = (-f32::from(self.scrolls[BINDINGS].offset().y) / bindings::ROW) as usize;
                self.state.bindings.get(first).map(|b| b.line)
            }
            _ => self.state.rows.iter().skip(self.first_row().0).find_map(|r| r.line()),
        }
    }

    /// The other side opened at this line.
    fn jump(&mut self, line: usize, cx: &mut Context<Self>) {
        if self.state.text {
            if let Some(text) = &self.text {
                text.go_near(line, cx);
            }
        } else if self.state.tab == ConfigTab::Bindings {
            let row = self.state.bindings.iter().position(|b| b.line >= line).unwrap_or(0);
            self.scrolls[BINDINGS].set_offset(point(px(0.), px(-(row as f32) * bindings::ROW)));
        } else if let Some(row) = self.state.row_at(line) {
            self.scroll_to_row(row, cx);
        }
    }

    // ------------------------------------------------------------------ keys

    fn key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = e.keystroke.key.as_str();
        let layer = self.layer();
        if e.keystroke.modifiers.secondary(cx) {
            if key == "s" && self.state.open && layer != Layer::Question {
                cx.stop_propagation();
                self.config.save();
            }
            return;
        }
        match key {
            "escape" => {
                cx.stop_propagation();
                let search = self.kept.state("search").cloned().filter(|s| s.focus_handle(cx).is_focused(window) && !s.read(cx).value().is_empty());
                match search {
                    Some(search) if layer == Layer::Page => {
                        search.update(cx, |search, cx| search.set_value("", window, cx));
                        self.config.search(String::new());
                    }
                    _ => self.back(),
                }
            }
            "/" if self.find(window, cx) => {
                cx.stop_propagation();
                window.prevent_default();
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------------ files and folders

    /// A file somebody picks, for this.
    fn browse(&self, what: PathPromptOptions, then: impl FnOnce(&MpvConfig, PathBuf) + 'static, cx: &mut Context<Self>) {
        let (picked, config) = (cx.prompt_for_paths(what), self.config.clone());
        cx.spawn(async move |_, _| {
            if let Ok(Ok(Some(files))) = picked.await
                && let Some(file) = files.into_iter().next()
            {
                then(&config, file);
            }
        })
        .detach();
    }

    // ------------------------------------------------------------------ what is drawn

    fn room(&self, window: &Window) -> Size<f32> {
        window.viewport_size().map(f32::from) - self.around
    }

    fn head(&self, room: Size<f32>, gutter: f32, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let wide = room.width;
        let title = div().flex_1().min_w_0().truncate().font_family(DISPLAY_FONT);
        let title = if wide < 600. { title.text_base() } else { title.text_size(px(28.)).line_height(px(36.)) };
        let sides = segmented(
            "mpv-side",
            &[tr("MpvConfVisual"), tr("MpvConfText")],
            usize::from(self.state.text),
            cx.listener(|this, picked: &Vec<usize>, _, cx| this.config.show_text(picked.first() == Some(&1), this.top_line(cx))),
        );
        let tabs = segmented(
            "mpv-tab",
            &ConfigTab::ALL.map(|tab| tr(tab.title_key())),
            self.state.tab as usize,
            cx.listener(|this, picked: &Vec<usize>, _, _| {
                if let Some(tab) = picked.first().and_then(|n| ConfigTab::ALL.get(*n)) {
                    this.config.select(*tab);
                }
            }),
        );
        let back = icon_button("mpv-back", Lucide::ArrowLeft, tr("ButtonBack")).ml_neg_2().on_click(cx.listener(|this, _, _, _| this.config.close()));
        let tabs = h_flex().id("mpv-tabs").min_w_0().overflow_x_scroll().child(tabs);
        let head = v_flex().flex_none().px(px(gutter)).gap_3().text_color(p.on_surface);
        if room.height < LOW && wide >= 600. {
            // The rows need the room more than the title.
            return head.pt_3().child(h_flex().gap_2().child(back).child(tabs.flex_1()).child(sides));
        }
        head.pt(px(if wide < 600. { 12. } else { 24. })).child(h_flex().gap_2().child(back).child(title.child(tr("MpvConfTitle"))).child(sides)).child(tabs)
    }

    /// What became of the changes, and what can be done with them.
    fn foot(&self, gutter: f32, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let s = &self.state;
        let (icon, colour) = match () {
            _ if s.warns => (Lucide::TriangleAlert, parts::warning(cx)),
            _ if s.dirty => (Lucide::Pencil, p.on_surface_variant),
            _ => (Lucide::CircleCheck, p.primary),
        };
        h_flex()
            .flex_none()
            .h(px(64.))
            .px(px(gutter))
            .gap_3()
            .border_t_1()
            .border_color(p.outline_variant)
            .child(Icon::new(icon).size(px(20.)).flex_none().text_color(colour))
            .child(
                div()
                    .id("mpv-status")
                    .test_support()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .text_color(if s.warns { colour } else { p.on_surface_variant })
                    .child(s.status.clone()),
            )
            .child(pill("mpv-revert", Some(Lucide::Undo2), tr("MpvConfRevert")).ghost().disabled(!s.dirty).on_click(cx.listener(|this, _, _, _| this.config.revert())))
            .child(pill("mpv-save", Some(Lucide::Save), tr("Save")).primary().disabled(!s.can_save).on_click(cx.listener(|this, _, _, _| this.config.save())))
    }

    fn page(&mut self, room: Size<f32>, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let wide = room.width;
        let gutter = if wide < 700. { 16. } else { 32. };
        let inner = wide - 2. * gutter;
        let content = match self.state.tab {
            _ if self.state.text => self.text_side(p, window, cx).into_any_element(),
            ConfigTab::Options => self.options(inner, p, window, cx).into_any_element(),
            ConfigTab::Bindings => self.bindings(inner, p, cx).into_any_element(),
            ConfigTab::Scripts => self.scripts(inner, p, cx).into_any_element(),
            ConfigTab::Profiles => self.profiles(inner, p, cx).into_any_element(),
        };
        v_flex()
            .id("mpv")
            .test_support()
            .size_full()
            .child(self.head(room, gutter, p, cx))
            .child(v_flex().flex_1().min_h_0().w_full().px(px(gutter)).pt_4().pb_3().child(content))
            .child(self.foot(gutter, p, cx))
    }
}

impl Focusable for MpvPage {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus[self.layer() as usize].clone()
    }
}

impl Render for MpvPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.m3();
        self.kept.next(window, cx);
        cx.defer_in(window, Self::keep_keys);
        let room = self.room(window);
        let page = self.state.open.then(|| self.page(room, p, window, cx));
        let sheets = self.sheets(room, p, window, cx);
        div()
            .relative()
            .size_full()
            .key_context("Mpv")
            .track_focus(&self.focus[Layer::Page as usize])
            .on_key_down(cx.listener(Self::key))
            .when(self.state.open, |d| d.bg(p.surface).text_color(p.on_surface))
            .children(page)
            .children(sheets)
    }
}

impl MpvPage {
    pub fn config(&self) -> &MpvConfig {
        &self.config
    }
}

#[cfg(test)]
impl MpvPage {
    pub fn touches(&mut self, row: &str) {
        self.in_hand = Some(row.to_owned());
    }
    pub fn typed(&self, field: &str, cx: &App) -> Option<SharedString> {
        self.kept.text(field, cx)
    }
}
