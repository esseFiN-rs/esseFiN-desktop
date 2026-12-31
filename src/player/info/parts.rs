//! What the card and the panel are made of: texts, round buttons, buttons of words, and surfaces
//! that take a click.

use essefin_engine::video::player::info::{Remedy, StateText, Tone};
use gpui_kit::base::ObservedElement;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::super::button::{bubble, glyph, hung};
use super::{Info, Press, TIP};

pub(super) const CAPTION: f32 = 12.;
pub(super) const SMALL: f32 = 13.;
pub(super) const BODY: f32 = 15.;
pub(super) const TITLE: f32 = 18.;
/// How far the field of a row reaches out on both sides, and how thick the ring of the keys is.
pub(super) const OUT: f32 = 8.;
const RING: f32 = 2.;

impl Info {
    pub(super) fn text(&self, size: f32, colour: Hsla) -> Div {
        div().text_size(px(size * self.k)).text_color(colour)
    }

    pub(super) fn strong(&self, size: f32, colour: Hsla) -> Div {
        self.text(size, colour).font_weight(FontWeight::SEMIBOLD)
    }

    pub(super) fn line(&self) -> Div {
        div().flex_none().w_full().h(px(1.)).bg(self.style.line)
    }

    pub(super) fn tone(&self, tone: Tone) -> Hsla {
        let st = self.style;
        match tone {
            Tone::Normal => st.text,
            Tone::Dim => st.dim,
            Tone::Warn => st.warn,
            Tone::Bad => st.bad,
            Tone::Good => st.good,
        }
    }

    /// What a click, Enter and Space do something on. Its padding begins inside of the ring.
    pub(super) fn tap(&self, id: impl Into<SharedString>, role: Role, name: impl Into<SharedString>, press: Press, cx: &Context<Self>) -> ObservedElement<Stateful<Div>> {
        let st = self.style;
        self.surface(id, role, name, press, (st.hover, st.press), cx)
    }

    /// `under`: its colour under the pointer, and while it is held down.
    fn surface(
        &self,
        id: impl Into<SharedString>,
        role: Role,
        name: impl Into<SharedString>,
        press: Press,
        under: (Hsla, Hsla),
        cx: &Context<Self>,
    ) -> ObservedElement<Stateful<Div>> {
        let st = self.style;
        let id = id.into();
        let handle = self.handle(&id, cx);
        div()
            .id(id)
            .test_support()
            .role(role)
            .aria_label(name.into())
            .rounded(px(st.row_corner))
            .border(px(RING))
            .border_color(transparent_black())
            .cursor_pointer()
            .track_focus(&handle)
            .focus_visible(|d| d.border_color(st.accent))
            .hover(|d| d.bg(under.0))
            .active(|d| d.bg(under.1))
            // The keys stay with the player.
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(move |_, _, _, cx| {
                cx.stop_propagation();
                cx.emit(press.clone());
            }))
    }

    /// A row that reaches out on both sides.
    pub(super) fn wide_tap(&self, id: impl Into<SharedString>, role: Role, name: impl Into<SharedString>, press: Press, cx: &Context<Self>) -> ObservedElement<Stateful<Div>> {
        self.tap(id, role, name, press, cx).mx(px(-OUT)).px(px(OUT - RING)).flex_none().flex().items_center()
    }

    /// A round button of the head. Its name comes under it.
    pub(super) fn button(&self, id: &'static str, sign: &'static str, name: String, press: Press, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (st, side) = (self.style, 44. * self.s);
        let over = self.over == Some(id);
        let name = SharedString::from(name);
        let tip = (over && self.tip).then(|| {
            div().absolute().top_0().left(relative(0.5)).w(px(0.)).child(hung(Anchor::TopCenter, side + 4., bubble(name.clone(), None, st)))
        });
        self.tap(id, Role::Button, name.clone(), press, cx)
            .relative()
            .flex_none()
            .size(px(side))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .child(glyph(sign, 20. * self.s, if over { st.text } else { st.icon }))
            .children(tip)
            .on_hover(cx.listener(move |this, over: &bool, _, cx| this.hover(id, *over, cx)))
    }

    fn hover(&mut self, id: &'static str, over: bool, cx: &mut Context<Self>) {
        if over {
            (self.over, self.tip) = (Some(id), false);
            self._resting = cx.spawn(async move |this, cx| {
                cx.background_executor().timer(TIP).await;
                _ = this.update(cx, |this, cx| {
                    this.tip = true;
                    cx.notify();
                });
            });
        } else if self.over == Some(id) {
            (self.over, self.tip, self._resting) = (None, false, Task::ready(()));
        }
        cx.notify();
    }

    /// Quiet words that lead somewhere.
    pub(super) fn link(&self, id: &'static str, text: &str, press: Press, cx: &Context<Self>) -> impl IntoElement + use<> {
        let words = self.strong(SMALL, self.style.text).min_w_0().truncate().child(text.to_owned());
        self.tap(id, Role::Button, text.to_owned(), press, cx).mx(px(-6.)).px(px(6. - RING)).min_w_0().h(px(24. * self.k)).flex().items_center().child(words)
    }

    /// The button that can help.
    pub(super) fn remedy(&self, n: usize, (remedy, text): &(Remedy, String), cx: &Context<Self>) -> impl IntoElement + use<> {
        let st = self.style;
        let words = self.strong(SMALL, st.on_plain).whitespace_nowrap().child(text.clone());
        let under = (st.plain_hover, st.plain_hover);
        self.surface(format!("info-remedy-{n}"), Role::Button, text.clone(), Press::Remedy(*remedy), under, cx)
            .flex_none()
            .h(px(36. * self.k))
            .px(px(14. - RING))
            .rounded(px(st.button_corner))
            .bg(st.plain)
            .flex()
            .items_center()
            .child(words)
    }

    /// How it is doing, in the large panel: a sign, words, the reason, and what can help.
    pub(super) fn state_view(&self, n: usize, state: &StateText, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (st, k) = (self.style, self.k);
        let (sign, size) = if n == 0 { (26., TITLE) } else { (20., BODY) };
        let colour = if state.problem { st.warn } else if n == 0 { st.text } else { st.dim };
        h_flex()
            .id(SharedString::from(format!("info-state-{n}")))
            .test_support()
            .role(Role::Status)
            .aria_label(state.title.clone())
            .items_start()
            .gap(px(10. * k))
            .child(glyph(state.icon, sign * k, colour))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(self.strong(size, st.text).min_h(px(sign * k)).flex().items_center().child(div().w_full().child(state.title.clone())))
                    .children((!state.text.is_empty()).then(|| self.text(SMALL, st.dim).child(state.text.clone())))
                    .children(state.remedy.as_ref().map(|remedy| h_flex().pt(px(6.)).child(self.remedy(n, remedy, cx)))),
            )
    }

    /// Something that is on or off.
    pub(super) fn switch(&self, id: &'static str, text: SharedString, on: bool, press: Press, cx: &Context<Self>) -> impl IntoElement + use<> {
        let st = self.style;
        let knob = div().absolute().top(px(3.)).left(px(if on { 23. } else { 3. })).size(px(14.)).rounded_full().bg(if on { st.on_accent } else { st.text });
        self.wide_tap(id, Role::Switch, text.clone(), press, cx)
            .aria_toggled(if on { Toggled::True } else { Toggled::False })
            .min_h(px(36. * self.k))
            .gap(px(12.))
            .child(self.text(SMALL, st.text).flex_1().min_w_0().child(text))
            .child(div().relative().flex_none().w(px(40.)).h(px(20.)).rounded_full().bg(if on { st.accent } else { st.track }).child(knob))
    }
}
