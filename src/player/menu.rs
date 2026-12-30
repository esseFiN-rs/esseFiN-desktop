//! The menus over the controls: one list, whose rows may open another in its place
//! (PLY-089 to 094).

use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::component::{InteractiveElementExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::button::glyph;
use super::controls::{Controls, TEXT};
use super::fit::Fit;
use super::osd::Ask;
use super::style;

const ROW: f32 = 40.;
/// The least height a menu is of any use with.
const LEAST: f32 = 160.;
/// How far a pointer moves before it means the list that came under it.
const MOVED: f32 = 4.;

/// A row, as the engine makes it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub id: String,
    pub name: String,
    /// The value that is set, or the key that does the same.
    pub aside: String,
    pub icon: &'static str,
    pub chosen: bool,
    pub disabled: bool,
    /// The row that opens it. Empty: it is there from the start.
    pub parent: String,
    pub opens: bool,
}

pub struct Menu {
    title: SharedString,
    rows: Vec<Row>,
    /// The button it belongs to, and where its right edge stands.
    pub from: &'static str,
    right: f32,
    /// The row whose rows show.
    level: String,
    lit: Option<usize>,
    /// Where a click changed the list. What came under the pointer there waits until it moves.
    rests: Option<Point<Pixels>>,
    scroll: ScrollHandle,
    pub focus: FocusHandle,
    /// What had the keys before.
    pub before: Option<FocusHandle>,
}

impl Menu {
    pub fn new(title: SharedString, rows: Vec<Row>, from: &'static str, right: f32, focus: FocusHandle, before: Option<FocusHandle>) -> Self {
        Self { title, rows, from, right, level: String::new(), lit: None, rests: None, scroll: ScrollHandle::new(), focus, before }
    }

    fn shown(&self) -> impl DoubleEndedIterator<Item = usize> + '_ {
        (0..self.rows.len()).filter(|&n| self.rows[n].parent == self.level)
    }

    /// Lights this row, and brings it into view.
    fn light(&mut self, row: Option<usize>, by_key: bool) {
        self.lit = row.filter(|_| by_key);
        if let Some(at) = row.and_then(|row| self.shown().position(|n| n == row)) {
            self.scroll.scroll_to_item(at);
        }
    }

    fn step(&mut self, down: bool) {
        self.rests = None;
        let usable = |n: &usize| !self.rows[*n].disabled;
        let next = match (self.lit, down) {
            (None, _) => self.shown().find(usable),
            (Some(lit), true) => self.shown().filter(usable).find(|&n| n > lit),
            (Some(lit), false) => self.shown().filter(usable).rfind(|&n| n < lit),
        };
        if next.is_some() {
            self.light(next, true);
        }
    }

    /// `at`: where the pointer chose it; none: a key. Gives the id when that was a choice.
    fn choose(&mut self, row: usize, at: Option<Point<Pixels>>) -> Option<SharedString> {
        let Row { id, disabled, opens, .. } = self.rows.get(row)?.clone();
        if disabled || (at.is_some() && self.rests.is_some()) {
            return None;
        }
        if !opens {
            return Some(id.into());
        }
        self.go(id, at);
        // The choice that holds is in view.
        let chosen = self.shown().find(|&n| self.rows[n].chosen);
        let first = self.shown().find(|&n| !self.rows[n].disabled);
        self.light(chosen.or(first), at.is_none());
        None
    }

    /// One level back. False: there is none.
    fn back(&mut self, at: Option<Point<Pixels>>) -> bool {
        if self.level.is_empty() {
            return false;
        }
        let left = self.rows.iter().position(|r| r.id == self.level);
        self.go(String::new(), at);
        self.light(left, at.is_none());
        true
    }

    fn go(&mut self, level: String, at: Option<Point<Pixels>>) {
        (self.level, self.rests, self.scroll) = (level, at, ScrollHandle::new());
    }

    /// The pointer moved over this row, or over none.
    fn pointer(&mut self, row: Option<usize>, at: Point<Pixels>) {
        if self.rests.is_some_and(|from| f32::from((at.x - from.x).abs() + (at.y - from.y).abs()) <= MOVED) {
            return;
        }
        self.rests = None;
        self.lit = row.filter(|&n| !self.rows[n].disabled);
    }

    /// Wide enough for its longest row, as Kurara reckons it.
    fn width(&self) -> f32 {
        let letters = |s: &str| s.chars().count() as f32;
        let longest = |least: f32, most: f32, by: f32, more: f32, name: f32, aside: f32| {
            let row = |r: &Row| {
                let aside = letters(&r.aside).min(aside);
                letters(&r.name).min(name) + aside + if aside > 0. { 4. } else { 0. }
            };
            (self.rows.iter().map(row).fold(0., f32::max) * by + more).max(letters(&self.title) * 10. + 40.).clamp(least, most)
        };
        if self.from == "settings" {
            longest(300., 420., 8., 108., 40., 24.)
        } else {
            longest(200., 520., 8.4, 96., f32::MAX, f32::MAX)
        }
    }
}

impl Controls {
    pub(super) fn menu_keys(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = &mut self.menu else { return };
        let lit = menu.lit;
        let opens = lit.is_some_and(|n| menu.rows[n].opens);
        let chosen = match e.keystroke.key.as_str() {
            "down" => {
                menu.step(true);
                None
            }
            "up" => {
                menu.step(false);
                None
            }
            "enter" | "space" => lit.and_then(|n| menu.choose(n, None)),
            "right" if opens => lit.and_then(|n| menu.choose(n, None)),
            "left" if !menu.level.is_empty() => {
                menu.back(None);
                None
            }
            "escape" | "backspace" => {
                if !menu.back(None) {
                    self.close_menu(window, cx);
                }
                None
            }
            // Nothing is there, and the video does not skip under a menu.
            "left" | "right" => None,
            _ => return,
        };
        self.chosen(chosen, window, cx);
        cx.stop_propagation();
    }

    fn menu_pointer(&mut self, row: Option<usize>, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(menu) = &mut self.menu else { return };
        let before = (menu.lit, menu.rests);
        menu.pointer(row, at);
        if (menu.lit, menu.rests) != before {
            cx.notify();
        }
    }

    fn chosen(&mut self, id: Option<SharedString>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = id {
            self.close_menu(window, cx);
            cx.emit(Ask::Choose(id));
        }
        cx.notify();
    }

    /// The menu that is open, and under it what a click beside it falls on.
    pub(super) fn menu_layer(&self, fit: &Fit, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let menu = self.menu.as_ref()?;
        let width = menu.width().min(fit.width - 2. * fit.gutter);
        let left = (menu.right - width).min(fit.width - width - fit.gutter).max(fit.gutter);
        // With hardly any room over the controls it covers them.
        let above = fit.controls_top() - 16.;
        let (foot, height) = if above < LEAST { (8., fit.height - 16.) } else { (fit.height - fit.controls_top() + 8., above) };
        Some(
            div()
                .id("beside")
                .absolute()
                .size_full()
                .occlude()
                .on_scroll(|_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(|this, _, window, cx| this.close_menu(window, cx)))
                .child(self.menu_panel(menu, fit.tiny, cx).absolute().left(px(left)).bottom(px(foot)).w(px(width)).max_h(px(height))),
        )
    }

    /// `whole`: names take the lines they need.
    fn menu_panel(&self, menu: &Menu, whole: bool, cx: &mut Context<Self>) -> impl Styled + IntoElement + use<> {
        let back = (!menu.level.is_empty()).then(|| {
            let name = menu.rows.iter().find(|r| r.id == menu.level).map(|r| r.name.clone()).unwrap_or_default();
            h_flex()
                .id("menu-back")
                .test_support()
                .flex_none()
                .h(px(ROW))
                .pl(px(12.))
                .pr(px(16.))
                .gap(px(12.))
                .cursor_pointer()
                .when(menu.rests.is_none(), |d| d.hover(|d| d.bg(style::hover())))
                .child(glyph("arrow_back", 22., style::dim()))
                .child(div().flex_1().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).child(name))
                .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| this.menu_pointer(None, e.position, cx)))
                .on_click(cx.listener(|this, e: &ClickEvent, _, cx| {
                    if let Some(menu) = this.menu.as_mut().filter(|m| m.rests.is_none()) {
                        menu.back(Some(e.position()));
                    }
                    cx.notify();
                }))
        });
        let title = (!menu.title.is_empty()).then(|| {
            div().flex_none().px(px(16.)).py(px(8.)).text_size(px(18.)).font_weight(FontWeight::SEMIBOLD).child(menu.title.clone())
        });
        let rows: Vec<_> = menu.shown().map(|n| self.menu_row(menu, n, whole, cx)).collect();
        let list = div()
            .relative()
            .flex()
            .flex_col()
            .min_h_0()
            .child(div().id("list").flex().flex_col().min_h_0().overflow_y_scroll().lock_scroll_axis().track_scroll(&menu.scroll).children(rows))
            .child(div().absolute().top_0().right_0().bottom_0().w(px(12.)).child(Scrollbar::vertical(&menu.scroll)));
        v_flex()
            .id("menu")
            .test_support()
            .role(Role::Menu)
            .aria_label(menu.title.clone())
            .track_focus(&menu.focus)
            .py(px(6.))
            .rounded(px(12.))
            .border_1()
            .border_color(style::line())
            .bg(style::panel())
            .shadow(vec![BoxShadow { color: black().opacity(0.5), offset: point(px(0.), px(10.)), blur_radius: px(28.), spread_radius: px(0.), inset: false }])
            .text_size(px(15.))
            .line_height(relative(TEXT))
            .occlude()
            .on_click(|_, _, cx| cx.stop_propagation())
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| this.menu_keys(e, window, cx)))
            .children(title)
            .children(back)
            .child(list)
    }

    fn menu_row(&self, menu: &Menu, n: usize, whole: bool, cx: &Context<Self>) -> impl IntoElement + use<> {
        let row = &menu.rows[n];
        let lit = menu.lit == Some(n);
        let icon = match row.icon {
            "" if row.chosen => Some(glyph("check", 20., style::accent())),
            "" => None,
            icon => Some(glyph(icon, 20., if lit { style::text() } else { style::dim() })),
        };
        let group = SharedString::from(row.id.clone());
        div()
            .id(group.clone())
            .group(group.clone())
            .test_support()
            .role(Role::MenuItem)
            .aria_label(row.name.clone())
            .aria_selected(lit)
            .aria_disabled(row.disabled)
            .flex_none()
            .px(px(6.))
            .child(
                h_flex()
                    .id("face")
                    .w_full()
                    .min_h(px(ROW))
                    .when(whole, |d| d.py(px(10.)))
                    .pl(px(10.))
                    .pr(px(12.))
                    .gap(px(12.))
                    .rounded(px(6.))
                    .when(lit, |d| d.bg(style::hover()))
                    .when(row.disabled, |d| d.opacity(0.45))
                    .when(!row.disabled, |d| d.cursor_pointer().group_active(group, |d| d.bg(style::press())))
                    .child(div().flex_none().size(px(20.)).children(icon))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .when(!whole, |d| d.truncate())
                            .when(row.chosen, |d| d.font_weight(FontWeight::SEMIBOLD))
                            .child(row.name.clone()),
                    )
                    .when(!row.aside.is_empty(), |d| {
                        d.child(div().flex_none().text_size(px(13.)).text_color(style::dim()).child(row.aside.clone()))
                    })
                    .when(row.chosen && !row.icon.is_empty(), |d| d.child(glyph("check", 18., style::accent())))
                    .when(row.opens, |d| d.child(glyph("chevron_right", 20., style::dim()))),
            )
            .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| this.menu_pointer(Some(n), e.position, cx)))
            .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                let id = this.menu.as_mut().and_then(|menu| menu.choose(n, Some(e.position())));
                this.chosen(id, window, cx);
            }))
    }
}
