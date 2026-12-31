//! What the finder is drawn of.

use essefin_engine::video::player::{FinderMark, FinderRow};
use gpui_kit::base::ObservedElement;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::keys::Spot;
use super::super::button::glyph;
use super::super::signs::ring;
use super::{Finding, Press};
use crate::words::tr;

const BODY: f32 = 15.;
const SMALL: f32 = 13.;
const CAPTION: f32 = 12.;
/// Round buttons, others and the field, and the least height of a row.
const ROUND: f32 = 32.;
const BUTTON: f32 = 36.;
const ROW: f32 = 44.;
/// A row of the menu, and how wide that is.
const MENU_ROW: f32 = 40.;
const MENU: f32 = 220.;
/// The line round what has the keys.
const RING: f32 = 2.;

fn words(size: f32, colour: Hsla, text: impl Into<SharedString>) -> Div {
    div().text_size(px(size)).text_color(colour).child(text.into())
}

impl Finding {
    /// A button of its own: the keys stay with the finder.
    fn tap(&self, id: impl Into<SharedString>, name: impl Into<SharedString>, press: Press, cx: &Context<Self>) -> ObservedElement<Stateful<Div>> {
        div()
            .id(id.into())
            .test_support()
            .role(Role::Button)
            .aria_label(name.into())
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .on_click(cx.listener(move |_, _, _, cx| {
                cx.stop_propagation();
                cx.emit(press.clone());
            }))
    }

    fn round(&self, id: impl Into<SharedString>, sign: &str, name: SharedString, press: Press, at: bool, cx: &Context<Self>) -> ObservedElement<Stateful<Div>> {
        let (st, side) = (self.style, ROUND * self.k);
        self.tap(id, name, press, cx)
            .size(px(side))
            .rounded_full()
            .border(px(RING))
            .border_color(if at { st.accent } else { transparent_black() })
            .hover(|d| d.bg(st.hover))
            .active(|d| d.bg(st.press))
            .child(glyph(sign, 20. * self.k, st.text))
    }

    /// `main`: the one that is meant.
    fn wide(&self, id: &'static str, name: &str, press: Press, main: bool, at: bool, cx: &Context<Self>) -> impl IntoElement + use<> {
        let st = self.style;
        let (under, over, colour) = if main { (st.accent, st.accent_hover, st.on_accent) } else { (st.plain, st.plain_hover, st.on_plain) };
        self.tap(id, name.to_owned(), press, cx)
            .h(px(BUTTON * self.k))
            .px(px(14. * self.k))
            .rounded(px(st.button_corner))
            .border(px(RING))
            .border_color(if at { st.text } else { transparent_black() })
            .bg(under)
            .hover(|d| d.bg(over))
            .child(words(SMALL * self.k, colour, name.to_owned()).font_weight(FontWeight::SEMIBOLD).whitespace_nowrap())
    }

    pub(super) fn head(&self, window: &Window, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (st, state) = (self.style, &self.state);
        let back = state.deeper.then(|| self.round("finder-back", "arrow_back", tr("ButtonBack"), Press::Back, false, cx));
        let saving = state.saving.then(|| div().id("finder-saving").test_support().flex_none().child(self.spins(cx)));
        h_flex()
            .flex_none()
            .gap(px(4.))
            .when(back.is_none(), |d| d.pl(px(10.)))
            .children(back)
            .child(words(BODY * self.k, st.text, state.heading.clone()).flex_1().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD))
            .children(saving)
            .child(self.round("finder-close", "close", tr("ButtonClose"), Press::Close, self.at(Spot::Close, window), cx))
    }

    fn spins(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let side = 18. * self.k;
        div().flex_none().size(px(side)).child(ring(side, cx.background_executor().now(), cx.reduce_motion(), self.style))
    }

    pub(super) fn item_line(&self) -> Option<impl IntoElement + use<>> {
        let line = &self.state.item_line;
        (!line.is_empty()).then(|| words(SMALL * self.k, self.style.dim, line.clone()).flex_none().px(px(10.)).truncate())
    }

    /// Where it looks. (There is one place until Jimaku comes.)
    pub(super) fn tabs(&self) -> Option<impl IntoElement + use<>> {
        let (st, state, k) = (self.style, &self.state, self.k);
        let tab = |(n, name): (usize, &&'static str)| {
            let on = n == state.tab;
            div()
                .id(SharedString::from(format!("finder-tab-{n}")))
                .test_support()
                .role(Role::Tab)
                .aria_label(*name)
                .aria_selected(on)
                .h(px(28. * k))
                .px(px(12. * k))
                .flex()
                .items_center()
                .rounded_full()
                .border_1()
                .border_color(st.line)
                .when(on, |d| d.bg(st.press))
                .child(words(SMALL * k, if on { st.text } else { st.dim }, *name))
        };
        let there = !state.tabs.is_empty() && !state.deeper;
        there.then(|| h_flex().flex_none().pl(px(6.)).gap(px(6.)).children(state.tabs.iter().enumerate().map(tab)))
    }

    pub(super) fn search(&self, window: &Window, cx: &App) -> Option<impl IntoElement + use<>> {
        let (st, k) = (self.style, self.k);
        let field = self.filter.as_ref()?;
        let sign = div().flex_none().pl(px(10.)).child(glyph("search", 18. * k, st.dim)).into_any_element();
        let field = field.draw("finder-text", tr("Search"), (BUTTON * k, SMALL * k), Some(sign), st, field.has_keys(window, cx)).test_support().aria_value(field.text(cx));
        Some(div().flex_none().px(px(6.)).child(field))
    }

    /// What went wrong, or that nothing was found, and what to do about it.
    pub(super) fn message(&self, window: &Window, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let message = self.state.message.as_ref()?;
        let action = self.state.action.as_ref().map(|name| h_flex().child(self.wide("finder-action", name, Press::Retry, false, self.at(Spot::Action, window), cx)));
        let text = words(SMALL * self.k, self.style.text, message.clone()).id("finder-message").test_support().role(Role::Status).aria_label(message.clone());
        Some(v_flex().flex_none().px(px(10.)).pt(px(4.)).gap(px(10.)).child(text).children(action))
    }

    /// The row, under the name of its group where that begins.
    pub(super) fn row(&self, n: usize, window: &Window, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (st, k, rows) = (self.style, self.k, &self.state.rows);
        let row = &rows[n];
        let begins = !row.group.is_empty() && (n == 0 || rows[n - 1].group != row.group);
        let group = begins.then(|| {
            words(CAPTION * k, st.dim, row.group.clone())
                .id(SharedString::from(format!("finder-group:{n}")))
                .test_support()
                .role(Role::Label)
                .pl(px(10.))
                .pt(px(if n == 0 { 8. } else { 20. }))
                .pb(px(2.))
                .font_weight(FontWeight::SEMIBOLD)
        });
        v_flex().flex_none().w_full().children(group).child(self.face(n, row, window, cx))
    }

    fn face(&self, n: usize, row: &FinderRow, window: &Window, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (st, k) = (self.style, self.k);
        let (on, meant) = (row.state == FinderMark::On, self.spot == Spot::Rows && self.row == Some(n));
        let has_keys = meant && self.at(Spot::Rows, window);
        let name: Vec<_> = [&row.title, &row.detail, &row.badge].into_iter().filter(|s| !s.is_empty()).cloned().collect();
        let detail = (!row.detail.is_empty()).then(|| if row.opens { words(SMALL * k, st.dim, row.detail.clone()) } else { words(CAPTION * k, st.dim, row.detail.clone()) });
        // What a click does is no part of the name: it stands at the end.
        let (under, aside) = if row.opens { (None, detail) } else { (detail, None) };
        let badge = (!row.badge.is_empty()).then(|| {
            div().flex_none().px(px(5.)).py(px(1.)).rounded(px(4.)).border_1().border_color(st.line).child(words(CAPTION * k, st.dim, row.badge.clone()).whitespace_nowrap())
        });
        let mark = match row.state {
            FinderMark::Busy => Some(div().id(SharedString::from(format!("finder-busy:{}", row.id))).test_support().flex_none().child(self.spins(cx)).into_any_element()),
            _ if row.opens => Some(glyph("chevron_right", 20. * k, st.dim).into_any_element()),
            FinderMark::On => Some(glyph("check", 20. * k, st.accent).into_any_element()),
            FinderMark::None => None,
        };
        let id = row.id.clone();
        let more = row.more.then(|| {
            let (rows, place) = (self.rows.clone(), id.clone());
            // (A menu stands under the row it is for.)
            let measures = canvas(move |bounds, _, _| _ = rows.borrow_mut().insert(place, bounds), |_, _, _, _| ()).absolute().top_0().left_0().size_full();
            let dots = self.round(format!("finder-more:{id}"), "more_vert", tr("ButtonMore"), Press::More(id.clone()), has_keys && self.on_more, cx);
            (measures, dots)
        });
        let (measures, dots) = more.unzip();
        let asks = row.more.then(|| id.clone());
        div()
            .id(SharedString::from(format!("finder:{id}")))
            .test_support()
            .role(Role::ListItem)
            .aria_label(name.join(", "))
            .aria_selected(meant)
            .aria_toggled(if on { Toggled::True } else { Toggled::False })
            .relative()
            .w_full()
            .min_h(px(ROW))
            .py(px(6. - RING))
            .pl(px(10. - RING))
            .pr(px(if row.more { 4. } else { 10. } - RING))
            .flex()
            .items_center()
            .gap(px(10.))
            .rounded(px(st.row_corner))
            .border(px(RING))
            .border_color(if has_keys && !self.on_more { st.accent } else { transparent_black() })
            .when(meant, |d| d.bg(st.hover))
            .when(!id.is_empty(), |d| d.cursor_pointer().hover(|d| d.bg(st.hover)).active(|d| d.bg(st.press)))
            .children(measures)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(words(SMALL * k, st.text, row.title.clone()).w_full().when(on, |d| d.font_weight(FontWeight::SEMIBOLD)))
                    .children(under.map(|under| under.w_full())),
            )
            .children(aside.map(|aside| aside.flex_none()))
            .children(badge)
            .children(mark)
            .children(dots)
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                (this.row, this.spot, this.on_more) = (Some(n), Spot::Rows, false);
                if !id.is_empty() {
                    cx.emit(Press::Choose(id.clone()));
                }
                cx.notify();
            }))
            .on_mouse_down(MouseButton::Right, cx.listener(move |_, _, _, cx| {
                cx.stop_propagation();
                if let Some(id) = &asks {
                    cx.emit(Press::More(id.clone()));
                }
            }))
    }

    /// The menu of a row, under it or, where that has no room, over it.
    pub(super) fn more_menu(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let (st, k, more) = (self.style, self.k, self.more.as_ref()?);
        let (all, row) = (self.all.get(), self.rows.borrow().get(&more.id).copied()?);
        let high = more.rows.len() as f32 * MENU_ROW * k + 10.;
        let (top, foot) = (f32::from(row.top() - all.top()) - RING, f32::from(row.bottom() - all.top()) + RING);
        let at = if foot + high + 8. <= self.size.1 { foot } else { (top - high).max(8.) };
        let rows = more.rows.iter().enumerate().map(|(n, row)| {
            let id = row.id.clone();
            h_flex()
                .id(SharedString::from(format!("finder-do:{id}")))
                .test_support()
                .role(Role::MenuItem)
                .aria_label(row.name.clone())
                .aria_selected(n == more.lit)
                .h(px(MENU_ROW * k))
                .px(px(10.))
                .gap(px(12.))
                .rounded(px(st.row_corner))
                .cursor_pointer()
                .when(n == more.lit, |d| d.bg(st.hover))
                .child(glyph(row.icon, 20. * k, st.dim))
                .child(words(SMALL * k, st.text, row.name.clone()).flex_1().min_w_0().truncate())
                .on_mouse_move(cx.listener(move |this, _, _, cx| {
                    if let Some(more) = this.more.as_mut().filter(|more| more.lit != n) {
                        more.lit = n;
                        cx.notify();
                    }
                }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.more = None;
                    cx.emit(Press::Choose(id.clone()));
                    cx.notify();
                }))
        });
        let menu = v_flex()
            .id("finder-menu")
            .test_support()
            .role(Role::Menu)
            .aria_label(tr("ButtonMore"))
            .absolute()
            .top(px(at))
            .right(px(8.))
            .w(px((MENU * k).min(self.size.0 - 16.)))
            .p(px(4.))
            .rounded(px(st.corner))
            .border_1()
            .border_color(st.line)
            .bg(st.spot)
            .shadow(vec![BoxShadow { color: black().opacity(0.5), offset: point(px(0.), px(8.)), blur_radius: px(24.), spread_radius: px(0.), inset: false }])
            .occlude()
            .children(rows);
        // A click beside it closes it.
        let beside = div().id("finder-beside").absolute().top_0().left_0().size_full().occlude().on_click(cx.listener(|this, _, _, cx| {
            cx.stop_propagation();
            this.more = None;
            cx.notify();
        }));
        Some(beside.child(menu))
    }

    /// It waits for an answer: nothing gets through to what is under it.
    pub(super) fn question(&self, window: &Window, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let (st, k, question) = (self.style, self.k, self.state.question.as_ref()?);
        let keys = self.keys && self.focus.is_focused(window);
        let text = div().id("finder-question-text").flex_1().min_h_0().overflow_y_scroll().child(words(SMALL * k, st.dim, question.text.clone()));
        let no = (!question.no.is_empty()).then(|| self.wide("finder-no", &question.no, Press::Answer(false), false, keys && !self.yes, cx));
        let card = v_flex()
            .id("finder-question")
            .test_support()
            .role(Role::Dialog)
            .aria_label(question.title.clone())
            .w_full()
            .max_h_full()
            .p(px(16.))
            .gap(px(12.))
            .rounded(px(st.corner))
            .border_1()
            .border_color(st.line)
            .bg(st.panel)
            .child(words(BODY * k, st.text, question.title.clone()).font_weight(FontWeight::SEMIBOLD))
            .child(text)
            .child(
                h_flex()
                    .flex_none()
                    .flex_wrap()
                    .justify_end()
                    .gap(px(8.))
                    .children(no)
                    .child(self.wide("finder-yes", &question.yes, Press::Answer(true), true, keys && self.yes, cx)),
            );
        let under = div().id("finder-asks").absolute().top_0().left_0().size_full().p(px(8.)).flex().items_center().justify_center();
        Some(under.bg(st.ground.opacity(0.6)).occlude().on_click(|_, _, cx| cx.stop_propagation()).child(card))
    }
}
