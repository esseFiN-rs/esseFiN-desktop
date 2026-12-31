//! What opens over the page: everything about an option, a key binding, a list to choose from,
//! a question.

use std::ops::Range;
use std::rc::Rc;

use essefin_engine::video::player::config::{Argument, BindingField, BindingSheet, ConfigAnswer, ConfigQuestion, Control, OptionSheet, Pick, PickItem, Picker, Pressed};
use essefin_engine::video::user_mpv::keys::Mouse;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::base::FocusTrapElement as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::input::{InputState, MoveDown, MoveUp};
use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::component::{Disableable as _, Icon, h_flex, v_flex, v_virtual_list};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::fields::When;
use super::parts::{badge, field, in_one_line, mono, pick, pill, sign, warning};
use super::{BINDING, Layer, MpvPage, OPTION};
use crate::look::material::{DISPLAY_FONT, Palette};
use crate::player::{key_name, mods};
use crate::words::{tr, tr_with};

/// How much is left free around a sheet; under this width it has everything.
const EDGE: f32 = 24.;
const SMALL: f32 = 640.;

/// The size of a sheet, where there is room for it.
struct Most(f32, f32);

fn labelled(label: SharedString, p: Palette) -> Div {
    v_flex().w_full().gap_1p5().child(div().text_sm().font_weight(FontWeight::MEDIUM).text_color(p.on_surface_variant).child(label))
}

fn hint(text: impl Into<SharedString>, colour: Hsla) -> Div {
    div().text_xs().text_color(colour).child(text.into())
}

impl MpvPage {
    pub(super) fn sheets(&mut self, room: Size<f32>, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let s = self.state.clone();
        let mut all = Vec::new();
        if let Some(option) = s.option.filter(|_| s.open) {
            all.push(self.option_sheet(&option, room, p, window, cx));
        }
        if let Some(binding) = s.binding.filter(|_| s.open) {
            all.push(self.binding_sheet(&binding, room, p, window, cx));
        }
        if let Some(picker) = s.picker.filter(|_| s.open) {
            all.push(self.choice(&picker, room, p, window, cx));
        }
        if let Some(question) = s.question {
            all.push(self.question(&question, room, p, window, cx));
        }
        all
    }

    /// The dark behind a sheet, and the keys that stay in it. A click beside it closes it.
    fn over(&self, layer: Layer, room: Size<f32>, card: impl IntoElement, close: impl Fn(&mut Self, &mut Context<Self>) + 'static, cx: &mut Context<Self>) -> AnyElement {
        div()
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .when(room.width >= SMALL || layer == Layer::Question, |d| d.p(px(EDGE)))
            .bg(black().opacity(0.5))
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| close(this, cx)))
            .child(card)
            .focus_trap(("mpv-over", layer as usize), &self.focus[layer as usize])
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn sheet(
        &self,
        id: &'static str,
        title: SharedString,
        close_id: &'static str,
        most: Most,
        room: Size<f32>,
        close: fn(&MpvPage),
        body: impl IntoElement,
        foot: Option<Div>,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> gpui_kit::base::ObservedElement<Stateful<Div>> {
        let whole = room.width < SMALL;
        let card = v_flex().id(id).test_support();
        let high = px(most.1.min(room.height - 2. * EDGE));
        // As high as what is in it; a list stays as it is while it is searched.
        let card = match foot {
            _ if whole => card.size_full(),
            Some(_) => card.w(px(most.0)).max_w_full().max_h(high).rounded(px(28.)).shadow_lg(),
            None => card.w(px(most.0)).max_w_full().h(high).rounded(px(28.)).shadow_lg(),
        };
        card.bg(p.surface_container_high)
            .text_color(p.on_surface)
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                h_flex()
                    .flex_none()
                    .h(px(60.))
                    .pl_6()
                    .pr_3()
                    .gap_2()
                    .child(div().flex_1().min_w_0().truncate().font_family(DISPLAY_FONT).text_lg().font_weight(FontWeight::MEDIUM).child(title))
                    .child(sign(close_id, Lucide::X, tr("ButtonClose")).ghost().on_click(cx.listener(move |this, _, _, _| close(this)))),
            )
            .child(body)
            .children(foot.map(|foot| foot.flex_none().h(px(64.)).px_6().gap_2().border_t_1().border_color(p.outline_variant)))
    }

    fn scrolled(&self, id: &'static str, scroll: usize, whole: bool, body: Div) -> Div {
        v_flex()
            .relative()
            .min_h_0()
            .w_full()
            .when(whole, |d| d.flex_1())
            .child(div().id(id).min_h_0().w_full().track_scroll(&self.scrolls[scroll]).overflow_y_scroll().child(body.w_full().px_6().pb_5().pt_1().gap_4()))
            .child(Scrollbar::vertical(&self.scrolls[scroll]))
    }

    // ------------------------------------------------------------------ an option

    fn option_sheet(&mut self, o: &OptionSheet, room: Size<f32>, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let default = match o.row.default.as_deref() {
            None | Some("") => tr("MpvConfDefaultEmpty"),
            Some(default) => tr_with("MpvConfDefault", &[default]),
        };
        let about = h_flex()
            .flex_wrap()
            .gap_2()
            .child(badge(o.kind.clone(), false, p))
            .when(!o.row.badge.is_empty(), |d| d.child(badge(o.row.badge.clone(), false, p)))
            .when(!o.effect.is_empty(), |d| d.child(badge(o.effect.clone(), false, p)))
            .child(div().min_w_0().truncate().font_family(mono(cx)).text_sm().text_color(p.on_surface_variant).child(default));
        let mut body = v_flex().child(about);
        match o.row.control {
            Control::List => body = body.child(self.items(o, p, window, cx)),
            Control::KeyValue => body = body.child(self.pairs(o, p, window, cx)),
            _ if o.row.is_set() => {
                body = body.child(div().font_family(mono(cx)).text_sm().child(format!("{}={}", o.row.at.name, o.row.value)));
            }
            _ => {}
        }
        if !o.row.error.is_empty() {
            body = body.child(div().text_sm().text_color(p.error).child(o.row.error.clone()));
        } else if !o.row.warning.is_empty() {
            body = body.child(div().text_sm().text_color(warning(cx)).child(o.row.warning.clone()));
        }
        let body = body.child(div().text_sm().line_height(px(22.)).child(o.text.clone()));
        let at = o.row.at.clone();
        let foot = h_flex()
            .when(o.row.is_set(), |d| {
                d.child(pill("mpv-option-unset", Some(Lucide::X), tr("MpvConfResetOption")).ghost().on_click(cx.listener(move |this, _, _, _| {
                    this.config.unset(at.clone());
                    this.config.close_option();
                })))
            })
            .child(div().flex_1())
            .child(pill("mpv-option-done", None, tr("MpvConfDone")).primary().on_click(cx.listener(|this, _, _, _| this.config.close_option())));
        let body = self.scrolled("mpv-option-body", OPTION, room.width < SMALL, body);
        let card = self.sheet("mpv-option", o.row.at.name.clone().into(), "mpv-option-close", Most(720., 760.), room, |this| this.config.close_option(), body, Some(foot), p, cx);
        self.over(Layer::Option, room, card, |this, _| this.config.close_option(), cx)
    }

    fn items(&mut self, o: &OptionSheet, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let chips = o.items.iter().enumerate().map(|(n, item)| {
            let gone = sign(SharedString::from(format!("mpv-item-gone:{n}")), Lucide::X, tr("MpvConfRemoveItem")).ghost().on_click(cx.listener(move |this, _, _, _| this.config.remove_item(n)));
            h_flex()
                .id(SharedString::from(format!("mpv-item:{n}")))
                .test_support()
                .max_w_full()
                .h(px(40.))
                .pl_4()
                .pr_1()
                .gap_1()
                .rounded_full()
                .bg(p.secondary_container)
                .text_color(p.on_secondary_container)
                .child(div().min_w_0().truncate().font_family(mono(cx)).text_size(px(14.)).child(item.clone()))
                .child(gone)
        });
        let chips = h_flex().flex_wrap().gap_2().children(chips).when(o.items.is_empty(), |d| d.child(div().text_sm().text_color(p.on_surface_variant).child(tr("MpvConfNotSet"))));
        let heard = |this: &mut MpvPage, _: String, when: When, window: &mut Window, cx: &mut Context<MpvPage>| {
            if when == When::Enter {
                this.adds_item(window, cx);
            }
        };
        let new = self.field("item new", "", tr("MpvConfAddItem"), heard, window, cx);
        labelled(tr("MpvConfItems"), p).child(chips).child(
            h_flex()
                .gap_2()
                .child(field("mpv-new-item", &new, tr("MpvConfAddItem"), true, false, p, cx))
                .child(pill("mpv-add-item", Some(Lucide::Plus), tr("MpvConfAdd")).outline().on_click(cx.listener(|this, _, window, cx| this.adds_item(window, cx)))),
        )
    }

    fn adds_item(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = self.kept.state("item new").cloned() else { return };
        let text = field.read(cx).value().to_string();
        if !text.is_empty() {
            self.config.add_item(text);
            field.update(cx, |field, cx| field.set_value("", window, cx));
        }
    }

    fn pairs(&mut self, o: &OptionSheet, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let mut pairs = o.pairs.clone();
        if self.adding {
            pairs.push(Default::default());
        }
        let mut rows = Vec::new();
        for (n, (name, value)) in pairs.iter().enumerate() {
            let heard = move |this: &mut MpvPage, _: String, when: When, _: &mut Window, cx: &mut Context<MpvPage>| {
                if when != When::Typed {
                    this.tells_pair(n, cx);
                }
            };
            let names = self.field(&format!("item name {n}"), name, tr("MpvConfKey"), heard, window, cx);
            let values = self.field(&format!("item value {n}"), value, tr("MpvConfValue"), heard, window, cx);
            let gone = sign(SharedString::from(format!("mpv-pair-gone:{n}")), Lucide::X, tr("MpvConfRemoveItem")).ghost().on_click(cx.listener(move |this, _, _, cx| {
                this.adding = false;
                this.config.set_pair(n, String::new(), String::new());
                cx.notify();
            }));
            rows.push(
                h_flex()
                    .gap_2()
                    .child(field(SharedString::from(format!("mpv-name:{n}")), &names, tr("MpvConfKey"), true, false, p, cx))
                    .child(field(SharedString::from(format!("mpv-value:{n}")), &values, tr("MpvConfValue"), true, false, p, cx))
                    .child(gone),
            );
        }
        let add = pill("mpv-add-pair", Some(Lucide::Plus), tr("MpvConfAddItem")).outline().disabled(self.adding).on_click(cx.listener(|this, _, _, cx| {
            this.adding = true;
            cx.notify();
        }));
        labelled(tr("MpvConfItems"), p).children(rows).child(h_flex().child(add))
    }

    /// Told when a field is left: a name without its value is half a pair.
    fn tells_pair(&mut self, n: usize, cx: &App) {
        let typed = |what: &str| self.kept.text(&format!("item {what} {n}"), cx).map(|t| t.to_string()).unwrap_or_default();
        let pair = (typed("name"), typed("value"));
        let Some(option) = &self.state.option else { return };
        match option.pairs.get(n) {
            Some(now) if *now == pair => {}
            None if pair.0.is_empty() => {}
            _ => self.config.set_pair(n, pair.0, pair.1),
        }
    }

    // ------------------------------------------------------------------ a key binding

    fn binding_sheet(&mut self, b: &BindingSheet, room: Size<f32>, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let mut typed = |this: &mut Self, name: &str, value: &str, hint: &str, what: BindingField, cx: &mut Context<Self>| {
            let heard = move |this: &mut MpvPage, text: String, when: When, _: &mut Window, _: &mut Context<MpvPage>| {
                if when == When::Typed {
                    this.config.binding_field(what, text);
                }
            };
            this.field(&format!("bind {name}"), value, hint.to_owned(), heard, window, cx)
        };
        let key = typed(self, "key", &b.key, "Ctrl+RIGHT", BindingField::Key, cx);
        let text = typed(self, "text", &b.command, "", BindingField::Command, cx);
        let section = typed(self, "section", &b.section, "default", BindingField::Section, cx);
        let comment = typed(self, "comment", &b.comment, "", BindingField::Comment, cx);
        let arguments: Vec<_> = b
            .arguments
            .iter()
            .enumerate()
            .map(|(n, a)| if a.choices { None } else { Some(typed(self, &format!("argument {n}"), &a.value, &a.kind, BindingField::Argument(n), cx)) })
            .collect();
        let keys = labelled(tr("MpvConfColKey"), p)
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .child(field("mpv-bind-key", &key, tr("MpvConfColKey"), true, false, p, cx))
                    .child(self.catcher(p, cx))
                    .child(sign("mpv-bind-keys", Lucide::List, tr("MpvConfKeyList")).ghost().on_click(cx.listener(|this, _, _, _| this.config.binding_pick(Pick::Key)))),
            )
            .child(if b.replaces.is_empty() { hint(tr("MpvConfKeySequenceHelp"), p.on_surface_variant) } else { hint(b.replaces.clone(), warning(cx)) });
        let choose = tr("MpvConfChooseCommand");
        let command = labelled(tr("MpvConfColCommand"), p)
            .child(h_flex().child(pick("mpv-bind-command", choose.clone(), b.name.clone(), choose, false, p, cx.listener(|this, _, _, _| this.config.binding_pick(Pick::Command)))))
            .when(!b.summary.is_empty(), |d| d.child(div().text_sm().text_color(p.on_surface_variant).child(b.summary.clone())))
            .children(b.arguments.iter().zip(&arguments).enumerate().map(|(n, (a, state))| self.argument(n, a, state.as_ref(), p, cx)));
        let raw = labelled(tr("MpvConfRawCommand"), p)
            .child(h_flex().child(field("mpv-bind-text", &text, tr("MpvConfRawCommand"), true, !b.error.is_empty(), p, cx)))
            .child(if b.error.is_empty() { hint(tr("MpvConfRawCommandHelp"), p.on_surface_variant) } else { hint(b.error.clone(), p.error) });
        let examples = labelled(tr("MpvConfExamples"), p).child(h_flex().flex_wrap().gap_2().children(b.examples.iter().map(|(id, name)| {
            let id = *id;
            pill(SharedString::from(format!("mpv-example:{id}")), None, name.clone()).outline().on_click(cx.listener(move |this, _, _, _| this.config.binding_example(id)))
        })));
        let rest = h_flex()
            .gap_3()
            .items_start()
            .child(labelled(tr("MpvConfColSection"), p).w(relative(0.34)).child(h_flex().child(field("mpv-bind-section", &section, tr("MpvConfColSection"), true, false, p, cx))))
            .child(labelled(tr("MpvConfColComment"), p).flex_1().child(h_flex().child(field("mpv-bind-comment", &comment, tr("MpvConfColComment"), false, false, p, cx))));
        let body = self.scrolled("mpv-binding-body", BINDING, room.width < SMALL, v_flex().child(keys).child(command).child(raw).child(examples).child(rest));
        let foot = h_flex()
            .when(!b.new, |d| d.child(pill("mpv-bind-delete", Some(Lucide::Trash), tr("Delete")).ghost().on_click(cx.listener(|this, _, _, _| this.config.delete_binding()))))
            .child(div().flex_1())
            .child(pill("mpv-bind-cancel", None, tr("ButtonCancel")).ghost().on_click(cx.listener(|this, _, _, _| this.config.close_binding())))
            .child(pill("mpv-bind-ok", None, tr("ButtonOk")).primary().disabled(!b.can_save).on_click(cx.listener(|this, _, _, _| this.config.keep_binding())));
        let card = self.sheet("mpv-binding", b.title.clone().into(), "mpv-binding-close", Most(720., 820.), room, |this| this.config.close_binding(), body, Some(foot), p, cx);
        self.over(
            Layer::Binding,
            room,
            card,
            |this, cx| {
                // While a key is waited for, a click beside only ends that.
                if this.catching.take().is_none() {
                    this.config.close_binding();
                }
                cx.notify();
            },
            cx,
        )
    }

    fn argument(&self, n: usize, a: &Argument, state: Option<&Entity<InputState>>, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let id = SharedString::from(format!("mpv-argument:{n}"));
        let name = format!("{}{}", a.name, if a.optional { "" } else { " *" });
        let value = match state {
            Some(state) => field(id, state, a.name.clone().into(), true, false, p, cx).into_any_element(),
            None => pick(id, a.name.clone(), a.value.clone(), a.kind.clone(), false, p, cx.listener(move |this, _, _, _| this.config.binding_pick(Pick::Argument(n)))).into_any_element(),
        };
        h_flex()
            .gap_3()
            .child(div().w(px(130.)).flex_none().truncate().font_family(mono(cx)).text_size(px(13.)).text_color(p.on_surface_variant).child(name))
            .child(value)
    }

    /// "Press a key": the next key or button, with what is held to it, becomes the key.
    fn catcher(&self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let waits = self.catching.is_some();
        let button = |button, its| {
            (button, cx.listener(move |this: &mut Self, e: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>| {
                if this.catching.take().is_some() {
                    cx.stop_propagation();
                    this.config.binding_pressed(Pressed::Button { button: its, double: false }, mods(&e.modifiers));
                    cx.notify();
                }
            }))
        };
        let others = [
            button(MouseButton::Right, Mouse::Right),
            button(MouseButton::Middle, Mouse::Middle),
            button(MouseButton::Navigate(NavigationDirection::Back), Mouse::Back),
            button(MouseButton::Navigate(NavigationDirection::Forward), Mouse::Forward),
        ];
        let mut catcher = h_flex()
            .id("mpv-press")
            .test_support()
            .role(Role::Button)
            .aria_label(tr("MpvConfPressKey"))
            .tab_index(0)
            .flex_none()
            .h(px(40.))
            .px_4()
            .gap_2()
            .rounded_full()
            .border_1()
            .border_color(if waits { p.primary } else { p.outline_variant })
            .bg(if waits { p.primary.opacity(0.16) } else { p.surface_container })
            .text_sm()
            .font_weight(FontWeight::MEDIUM)
            .cursor_pointer()
            .hover(move |d| d.border_color(p.primary))
            .focus_visible(move |d| d.border_color(p.primary))
            .child(Icon::new(if waits { Lucide::Keyboard } else { Lucide::Mouse }).size(px(18.)))
            .child(tr(if waits { "MpvConfPressKeyWaiting" } else { "MpvConfPressKey" }))
            .on_click(cx.listener(|this, e: &ClickEvent, window, cx| {
                let double = e.click_count() > 1;
                if this.catching.take().is_some() || double {
                    this.config.binding_pressed(Pressed::Button { button: Mouse::Left, double }, mods(&e.modifiers()));
                    cx.notify();
                } else {
                    this.waits_for_a_key(window, cx);
                }
            }))
            .on_scroll(cx.listener(|this, e: &ScrollEvent, _, cx| {
                let by = e.delta.pixel_delta(px(20.));
                if (by.x != px(0.) || by.y != px(0.)) && this.catching.take().is_some() {
                    cx.stop_propagation();
                    this.config.binding_pressed(Pressed::Wheel { dx: by.x.into(), dy: by.y.into() }, mods(&e.modifiers));
                    cx.notify();
                }
            }));
        for (button, heard) in others {
            catcher = catcher.on_mouse_down(button, heard);
        }
        catcher
    }

    fn waits_for_a_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // (No field takes it for a letter.)
        self.focus[Layer::Binding as usize].focus(window, cx);
        let this = cx.weak_entity();
        // Before every shortcut: it can be one.
        self.catching = Some(cx.intercept_keystrokes(move |e, _, cx| {
            let stroke = e.keystroke.clone();
            let caught = this.update(cx, |this, cx| {
                let waits = this.catching.is_some();
                if waits {
                    this.config.binding_pressed(Pressed::Key(key_name(&stroke).to_owned()), mods(&stroke.modifiers));
                    // (Not dropped here: this is it.)
                    let ended = this.catching.take();
                    cx.defer(move |_| drop(ended));
                    cx.notify();
                }
                waits
            });
            if caught.unwrap_or(false) {
                cx.stop_propagation();
            }
        }));
        cx.notify();
    }

    // ------------------------------------------------------------------ a list to choose from

    pub(super) fn search_of_choices(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        let query = self.state.picker.as_ref().map(|p| p.query.clone()).unwrap_or_default();
        let heard = |this: &mut MpvPage, text: String, when: When, _: &mut Window, _: &mut Context<MpvPage>| match when {
            When::Typed => this.config.picker_search(text),
            When::Enter => this.takes_marked(),
            When::Left => {}
        };
        self.field("choose", &query, tr("Search"), heard, window, cx)
    }

    fn takes_marked(&self) {
        if let Some(item) = self.state.picker.as_ref().and_then(|p| p.items.get(self.marked)) {
            self.config.pick(item.id.clone());
        }
    }

    fn mark(&mut self, by: isize, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let last = self.state.picker.as_ref().map_or(0, |p| p.items.len().saturating_sub(1));
        self.marked = self.marked.saturating_add_signed(by).min(last);
        self.choices.scroll_to_item(self.marked, ScrollStrategy::Nearest);
        cx.notify();
    }

    fn choice(&mut self, picker: &Picker, room: Size<f32>, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let search = self.search_of_choices(window, cx);
        let sizes = Rc::new(picker.items.iter().map(|i| size(px(0.), px(if i.text.is_empty() { 44. } else { 60. }))).collect::<Vec<_>>());
        let draw = move |this: &mut Self, range: Range<usize>, _: &mut Window, cx: &mut Context<Self>| {
            let Some(picker) = this.state.picker.clone() else { return Vec::new() };
            range.filter_map(|n| Some((n, picker.items.get(n)?))).map(|(n, item)| this.item(n, item, p, cx)).collect()
        };
        let list = div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(v_virtual_list(cx.entity(), "mpv-choices", sizes, draw).track_scroll(&self.choices))
            .child(Scrollbar::vertical(&self.choices));
        let body = v_flex()
            .flex_1()
            .min_h_0()
            .px_4()
            .pb_4()
            .gap_3()
            .child(h_flex().flex_none().gap_3().child(field("mpv-choose", &search, tr("Search"), false, false, p, cx)).child(div().text_sm().text_color(p.on_surface_variant).child(picker.items.len().to_string())))
            .child(list);
        let card = self
            .sheet("mpv-picker", picker.title.clone().into(), "mpv-picker-close", Most(640., 760.), room, |this| this.config.close_picker(), body, None, p, cx)
            // Before the field takes them for its own.
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| this.mark(-1, cx)))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| this.mark(1, cx)))
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| match e.keystroke.key.as_str() {
                "pageup" => this.mark(-8, cx),
                "pagedown" => this.mark(8, cx),
                _ => {}
            }));
        self.over(Layer::Picker, room, card, |this, _| this.config.close_picker(), cx)
    }

    fn item(&self, n: usize, item: &PickItem, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let id = item.id.clone();
        h_flex()
            .id(SharedString::from(format!("mpv-pick:{id}")))
            .test_support()
            .role(Role::Button)
            .aria_label(item.title.clone())
            .h_full()
            .w_full()
            .px_3()
            .gap_3()
            .rounded(px(12.))
            .cursor_pointer()
            .when(self.marked == n, |d| d.bg(p.secondary_container).text_color(p.on_secondary_container))
            .hover(move |d| d.bg(p.hover()))
            .on_click(cx.listener(move |this, _, _, _| this.config.pick(id.clone())))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().font_family(mono(cx)).text_size(px(14.)).font_weight(FontWeight::MEDIUM).child(item.title.clone()))
                    .when(!item.text.is_empty(), |d| d.child(div().truncate().text_xs().opacity(0.8).child(in_one_line(&item.text)))),
            )
            .when(item.chosen, |d| d.child(Icon::new(Lucide::Check).size(px(18.)).text_color(p.primary)))
    }

    // ------------------------------------------------------------------ a question

    pub(super) fn answer_field(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Entity<InputState>> {
        let name = self.state.question.as_ref()?.field.clone()?;
        let heard = |this: &mut MpvPage, text: String, when: When, _: &mut Window, _: &mut Context<MpvPage>| {
            if when == When::Enter && !text.trim().is_empty() {
                this.config.answer(ConfigAnswer::Yes(text));
            }
        };
        Some(self.field("answer", "", name, heard, window, cx))
    }

    fn question(&mut self, q: &ConfigQuestion, room: Size<f32>, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let answer = self.answer_field(window, cx);
        let empty = answer.as_ref().is_some_and(|a| a.read(cx).value().trim().is_empty());
        let yes = pill("mpv-yes", None, q.yes.clone()).disabled(empty).on_click(cx.listener(move |this, _, _, cx| {
            let text = answer_of(this, cx);
            this.config.answer(ConfigAnswer::Yes(text));
        }));
        let yes = if q.deletes { yes.danger() } else { yes.primary() };
        let foot = h_flex()
            .flex_wrap()
            .justify_end()
            .gap_2()
            .child(pill("mpv-no", None, q.no.clone()).ghost().on_click(cx.listener(|this, _, _, _| this.config.answer(ConfigAnswer::No))))
            .children(q.other.clone().map(|other| pill("mpv-other", None, other).ghost().on_click(cx.listener(|this, _, _, _| this.config.answer(ConfigAnswer::Other)))))
            .child(yes);
        let card = v_flex()
            .id("mpv-question")
            .test_support()
            .w(px(460.))
            .max_w_full()
            .p_6()
            .gap_4()
            .rounded(px(28.))
            .bg(p.surface_container_high)
            .text_color(p.on_surface)
            .shadow_lg()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(div().font_family(DISPLAY_FONT).text_xl().child(q.title.clone()))
            .when(!q.text.is_empty(), |d| d.child(div().text_sm().text_color(p.on_surface_variant).child(q.text.clone())))
            .children(answer.map(|a| h_flex().child(field("mpv-answer", &a, q.field.clone().unwrap_or_default().into(), false, false, p, cx))))
            .child(foot);
        self.over(Layer::Question, room, card, |this, _| this.config.answer(ConfigAnswer::No), cx)
    }
}

fn answer_of(page: &MpvPage, cx: &App) -> String {
    page.kept.text("answer", cx).map(|t| t.to_string()).unwrap_or_default()
}
