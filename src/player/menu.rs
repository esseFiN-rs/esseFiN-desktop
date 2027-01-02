//! The menus over the controls: one list, whose rows may open another in its place
//! (PLY-089 to 094).

use gpui_kit::component::{InteractiveElementExt as _, h_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::button::glyph;
use super::controls::Controls;
use super::fit::Fit;
use super::osd::Ask;
use super::over::{Rest, What, surface};
use super::scroll_bar::Scroll;

const ROW: f32 = 40.;
/// So many rows at once.
const PAGE: usize = 6;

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
    /// Somebody may choose it again and again: the menu stays open after it.
    pub stays: bool,
}

pub struct Menu {
    title: SharedString,
    pub(super) rows: Vec<Row>,
    /// The row whose rows show.
    level: String,
    lit: Option<usize>,
    rest: Rest,
    scroll: Scroll,
    /// The list stays this high, whatever its rows are by now.
    high: Option<Pixels>,
}

impl Menu {
    pub fn new(title: SharedString, rows: Vec<Row>) -> Self {
        Self { title, rows, level: String::new(), lit: None, rest: Rest::default(), scroll: Scroll::default(), high: None }
    }

    /// The rows as they are after a choice that left it open. It stays as high as it was: with a row
    /// more, another one would come under the pointer.
    fn renew_in_place(&mut self, rows: Vec<Row>) {
        self.renew(self.title.clone(), rows);
        // (Not one that was never drawn: somebody went back before these rows were there.)
        self.high = self.high.or(Some(self.scroll.at.bounds().size.height).filter(|high| *high > px(0.)));
    }

    /// Other rows under the same pointer: what is lit stays so where it is still there.
    pub(super) fn renew(&mut self, title: SharedString, rows: Vec<Row>) {
        let lit = self.lit.and_then(|n| self.rows.get(n)).map(|r| r.id.clone());
        self.lit = lit.and_then(|id| rows.iter().position(|r| r.id == id));
        (self.title, self.rows) = (title, rows);
    }

    fn shown(&self) -> impl DoubleEndedIterator<Item = usize> + '_ {
        (0..self.rows.len()).filter(|&n| self.rows[n].parent == self.level)
    }

    /// Lights this row, and brings it into view.
    fn light(&mut self, row: Option<usize>, by_key: bool) {
        self.lit = row.filter(|_| by_key);
        if let Some(at) = row.and_then(|row| self.shown().position(|n| n == row)) {
            self.scroll.at.scroll_to_item(at);
        }
    }

    fn step(&mut self, down: bool) {
        self.rest = Rest::default();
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
        if disabled || (at.is_some() && self.rest.rests()) {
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
    pub(super) fn back(&mut self, at: Option<Point<Pixels>>) -> bool {
        if self.level.is_empty() {
            return false;
        }
        let left = self.rows.iter().position(|r| r.id == self.level);
        self.go(String::new(), at);
        self.light(left, at.is_none());
        true
    }

    fn go(&mut self, level: String, at: Option<Point<Pixels>>) {
        (self.level, self.rest, self.scroll, self.high) = (level, Rest(at), Scroll::default(), None);
    }

    /// The pointer moved over this row, or over none.
    fn pointer(&mut self, row: Option<usize>, at: Point<Pixels>) {
        if self.rest.moved(at) {
            self.lit = row.filter(|&n| !self.rows[n].disabled);
        }
    }

    /// Wide enough for its longest row, as Kurara reckons it.
    /// `gear`: it is the menu of the settings.
    fn width(&self, gear: bool) -> f32 {
        let letters = |s: &str| s.chars().count() as f32;
        let longest = |least: f32, most: f32, by: f32, more: f32, name: f32, aside: f32| {
            let row = |r: &Row| {
                let aside = letters(&r.aside).min(aside);
                letters(&r.name).min(name) + aside + if aside > 0. { 4. } else { 0. }
            };
            (self.rows.iter().map(row).fold(0., f32::max) * by + more).max(letters(&self.title) * 10. + 40.).clamp(least, most)
        };
        if gear {
            longest(300., 420., 8., 108., 40., 24.)
        } else {
            longest(200., 520., 8.4, 96., f32::MAX, f32::MAX)
        }
    }
}

impl Controls {
    fn menu(&mut self) -> Option<&mut Menu> {
        match &mut self.over_all.as_mut()?.what {
            What::Menu(menu) => Some(menu),
            What::Tracks(_) => None,
        }
    }

    pub(super) fn menu_keys(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.menu() else { return };
        let lit = menu.lit;
        let opens = lit.is_some_and(|n| menu.rows[n].opens);
        let key = e.keystroke.key.as_str();
        let chosen = match key {
            "down" | "up" | "pagedown" | "pageup" | "end" | "home" => {
                let far = match key {
                    "pagedown" | "pageup" => PAGE,
                    "end" | "home" => menu.rows.len(),
                    _ => 1,
                };
                (0..far).for_each(|_| menu.step(matches!(key, "down" | "pagedown" | "end")));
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
        let Some(menu) = self.menu() else { return };
        let before = (menu.lit, menu.rest.rests());
        menu.pointer(row, at);
        if (menu.lit, menu.rest.rests()) != before {
            cx.notify();
        }
    }

    fn chosen(&mut self, id: Option<SharedString>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = id {
            if !self.menu().is_some_and(|menu| menu.rows.iter().any(|r| r.stays && r.id == *id)) {
                self.close_menu(window, cx);
            }
            cx.emit(Ask::Choose(id));
        }
        cx.notify();
    }

    /// What the rows of the gear's menu are by now, if it is still open.
    pub fn renew_gear(&mut self, rows: Vec<Row>, cx: &mut Context<Self>) {
        let gear = self.over_all.as_ref().is_some_and(|over| over.from == "settings");
        if let Some(menu) = self.menu().filter(|_| gear) {
            menu.renew_in_place(rows);
            cx.notify();
        }
    }

    /// It, and how wide it is.
    pub(super) fn menu_panel(&self, fit: &Fit, cx: &mut Context<Self>) -> Option<(AnyElement, f32)> {
        let (st, k) = (self.style, fit.k);
        let over = self.over_all.as_ref()?;
        let What::Menu(menu) = &over.what else { return None };
        let width = (menu.width(over.from == "settings") * k).min(fit.width - 2. * fit.gutter);
        let back = (!menu.level.is_empty()).then(|| {
            let (name, aside) = menu.rows.iter().find(|r| r.id == menu.level).map(|r| (r.name.clone(), r.aside.clone())).unwrap_or_default();
            // Where somebody goes step by step, the value may be a row that is out of view.
            let value = menu.shown().any(|n| menu.rows[n].stays).then(|| {
                div().id("menu-value").test_support().aria_label(aside.clone()).flex_none().text_size(px(13. * k)).text_color(st.dim).child(aside)
            });
            h_flex()
                .id("menu-back")
                .test_support()
                .flex_none()
                .h(px(ROW * k))
                .pl(px(12. * k))
                .pr(px(16. * k))
                .gap(px(12. * k))
                .cursor_pointer()
                .when(!menu.rest.rests(), |d| d.hover(|d| d.bg(st.hover)))
                .child(glyph("arrow_back", 22. * k, st.dim))
                .child(div().flex_1().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).child(name))
                .children(value)
                .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| this.menu_pointer(None, e.position, cx)))
                .on_click(cx.listener(|this, e: &ClickEvent, _, cx| {
                    if let Some(menu) = this.menu().filter(|m| !m.rest.rests()) {
                        menu.back(Some(e.position()));
                    }
                    cx.notify();
                }))
        });
        let title = (!menu.title.is_empty()).then(|| {
            div().flex_none().px(px(16. * k)).py(px(8. * k)).text_size(px(18. * k)).font_weight(FontWeight::SEMIBOLD).child(menu.title.clone())
        });
        let rows: Vec<_> = menu.shown().map(|n| self.menu_row(menu, n, fit, cx)).collect();
        let list = div()
            .relative()
            .flex()
            .flex_col()
            .min_h_0()
            .when_some(menu.high, |d, high| d.h(high))
            .child(div().id("list").flex().flex_col().min_h_0().overflow_y_scroll().lock_scroll_axis().track_scroll(&menu.scroll.at).children(rows))
            .child(menu.scroll.bar(st).absolute().top_0().bottom_0().right(px(1.)));
        let panel = surface("menu", Role::Menu, menu.title.clone(), &over.focus, st)
            .text_size(px(15. * k))
            .py(px(6. * k))
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| this.menu_keys(e, window, cx)))
            .children(title)
            .children(back)
            .child(list);
        Some((panel.into_any_element(), width))
    }

    fn menu_row(&self, menu: &Menu, n: usize, fit: &Fit, cx: &Context<Self>) -> impl IntoElement + use<> {
        // (With hardly any room names take the lines they need.)
        let (st, k, whole) = (self.style, fit.k, fit.tiny);
        let row = &menu.rows[n];
        let lit = menu.lit == Some(n);
        let icon = match row.icon {
            "" if row.chosen => Some(glyph("check", 20. * k, st.accent)),
            "" => None,
            icon => Some(glyph(icon, 20. * k, if lit { st.text } else { st.dim })),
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
            .px(px(6. * k))
            .child(
                h_flex()
                    .id("face")
                    .w_full()
                    .min_h(px(ROW * k))
                    .when(whole, |d| d.py(px(10. * k)))
                    .pl(px(10. * k))
                    .pr(px(12. * k))
                    .gap(px(12. * k))
                    .rounded(px(st.row_corner))
                    .when(lit, |d| d.bg(st.hover))
                    .when(row.disabled, |d| d.opacity(0.45))
                    .when(!row.disabled, |d| d.cursor_pointer().group_active(group, |d| d.bg(st.press)))
                    .child(div().flex_none().size(px(20. * k)).children(icon))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .when(!whole, |d| d.truncate())
                            .when(row.chosen, |d| d.font_weight(FontWeight::SEMIBOLD))
                            .child(row.name.clone()),
                    )
                    .when(!row.aside.is_empty(), |d| {
                        d.child(div().flex_none().text_size(px(13. * k)).text_color(st.dim).child(row.aside.clone()))
                    })
                    .when(row.chosen && !row.icon.is_empty(), |d| d.child(glyph("check", 18. * k, st.accent)))
                    .when(row.opens, |d| d.child(glyph("chevron_right", 20. * k, st.dim))),
            )
            .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| this.menu_pointer(Some(n), e.position, cx)))
            .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                let id = this.menu().and_then(|menu| menu.choose(n, Some(e.position())));
                this.chosen(id, window, cx);
            }))
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{Modifiers, ScrollDelta, ScrollEvent, TestAppContext, point, px, size};

    use super::super::osd::Ask;
    use super::super::seen::{Seen, open, osd};
    use super::Row;

    fn rows() -> Vec<Row> {
        let row = |id: &str, name: &str, aside: &str, icon| Row { id: id.into(), name: name.into(), aside: aside.into(), icon, ..Default::default() };
        let choice = |group: &str, value: &str, chosen| Row { id: format!("{group}/{value}"), name: value.into(), chosen, parent: group.into(), ..Default::default() };
        let mut rows = vec![
            Row { opens: true, ..row("speed", "Playback speed", "1x", "speed") },
            Row { opens: true, ..row("skip", "Skip length", "10 s back, 30 s on", "fast_forward") },
            Row { disabled: true, ..row("off", "Not now", "", "tv") },
            Row { chosen: true, ..row("shuffle", "Shuffle", "", "shuffle") },
            row("stats", "Playback info", "I", "info_outline"),
        ];
        rows.extend(["0.5", "0.75", "1", "1.25", "1.5", "1.75", "2", "2.5", "3", "3.5", "4"].map(|v| choice("speed", v, v == "1.25")));
        rows.push(Row { disabled: true, ..choice("skip", "heading", false) });
        rows.extend(["5", "10"].map(|v| choice("skip", v, v == "10")));
        rows
    }

    impl Seen<'_> {
        pub(in crate::player) fn menu(&mut self) {
            let right = f32::from(self.place("settings").unwrap().right());
            let page = self.t.page.clone();
            self.t.cx.update(|window, cx| page.update(cx, |c, cx| c.open_menu("".into(), rows(), "settings", right, window, cx)));
            self.t.cx.run_until_parked();
        }
        fn shown(&mut self) -> Vec<String> {
            self.list(&ids())
        }
        fn lit_row(&mut self) -> Option<String> {
            self.lit(&ids())
        }
    }

    fn ids() -> Vec<String> {
        rows().into_iter().map(|r| r.id).collect()
    }

    #[gpui_kit::test]
    fn a_menu_stands_over_its_button(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 1280., 720.);
        s.menu();
        assert_eq!(s.shown(), ["speed", "skip", "off", "shuffle", "stats"]);
        let (menu, button, bar) = (s.place("menu").unwrap(), s.place("settings").unwrap(), s.place("seek").unwrap());
        assert_eq!((menu.right(), menu.bottom()), (button.right(), bar.top() - px(8.)));
        // A longer list grows upwards, the foot stays.
        s.press("speed");
        let opened = s.place("menu").unwrap();
        assert_eq!((opened.bottom(), opened.right()), (menu.bottom(), menu.right()));
        assert!(opened.top() < menu.top());
        for (w, h) in [(640., 360.), (400., 300.), (213., 120.)] {
            s.t.cx.simulate_resize(size(px(w), px(h)));
            s.t.cx.run_until_parked();
            let menu = s.place("menu").unwrap();
            assert!(menu.left() >= px(16.) && menu.right() <= px(w - 16.) && menu.top() >= px(0.) && menu.bottom() <= px(h), "{w} × {h}: {menu:?}");
        }
    }

    /// Pulled down, the bar brings the last rows. Beside a list that fits there is none.
    #[gpui_kit::test]
    fn a_long_menu_has_a_bar(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 640., 360.);
        s.menu();
        s.press("speed");
        let menu = s.place("menu").unwrap();
        let (x, last) = (menu.right() - px(7.), |s: &mut Seen| s.place("speed/4").unwrap().bottom());
        assert!(last(&mut s) > menu.bottom());
        s.pull(point(x, menu.top() + px(60.)), point(x, menu.bottom()));
        assert!(last(&mut s) <= menu.bottom());
        s.t.cx.simulate_resize(size(px(1280.), px(900.)));
        s.t.cx.run_until_parked();
        let (menu, before) = (s.place("menu").unwrap(), last(&mut s));
        let x = menu.right() - px(7.);
        s.pull(point(x, menu.top() + px(60.)), point(x, menu.bottom()));
        assert_eq!((last(&mut s), s.has_menu(), s.asked()), (before, true, vec![]));
    }

    #[gpui_kit::test]
    fn keys_walk_through_a_menu(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 1280., 720.);
        s.menu();
        assert_eq!(s.lit_row(), None);
        s.keys("down");
        assert_eq!(s.lit_row().as_deref(), Some("speed"));
        // Over what cannot be chosen, and no further than the end.
        s.keys("down down");
        assert_eq!(s.lit_row().as_deref(), Some("shuffle"));
        s.keys("down down down");
        assert_eq!(s.lit_row().as_deref(), Some("stats"));
        s.keys("up up up up right");
        // The choice that holds is lit.
        assert_eq!(s.lit_row().as_deref(), Some("speed/1.25"));
        s.keys("left");
        assert_eq!((s.lit_row().as_deref(), s.has_menu()), (Some("speed"), true));
        s.keys("down enter");
        assert_eq!(s.shown(), ["skip/heading", "skip/5", "skip/10*"]);
        // (In the other lists the row that holds says it.)
        assert!(s.place("menu-value").is_none());
        s.keys("backspace enter up space");
        assert_eq!(s.asked(), [Ask::Choose("skip/5".into())]);
        assert!(!s.has_menu());
        s.menu();
        s.keys("down enter escape");
        assert!(s.has_menu());
        s.keys("escape");
        assert!(!s.has_menu());
        assert_eq!(s.asked(), []);
    }

    /// None of them gets through to the video, where End goes to its end.
    #[gpui_kit::test]
    fn a_long_menu_is_walked_by_page_and_to_its_ends(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 640., 360.);
        s.menu();
        s.keys("down enter");
        for (key, row) in [("end", "speed/4"), ("home", "speed/0.5"), ("pagedown", "speed/2"), ("pagedown", "speed/4"), ("pageup", "speed/1.5")] {
            s.keys(key);
            assert_eq!(s.lit_row().as_deref(), Some(row), "{key}");
            let (menu, row) = (s.place("menu").unwrap(), s.place(row).unwrap());
            assert!(row.top() >= menu.top() && row.bottom() <= menu.bottom(), "{key}: {row:?} in {menu:?}");
        }
        assert_eq!((s.has_menu(), s.asked()), (true, vec![]));
    }

    /// How far something was moved, by steps or to one of the usual values.
    fn steps(now: i32) -> Vec<Row> {
        let choice = |value: String, chosen| Row { id: format!("moved/{value}"), name: value, chosen, parent: "moved".into(), ..Default::default() };
        let mut values: Vec<i32> = (-4..=4).map(|n| n * 100).chain([now]).collect();
        values.sort_unstable();
        values.dedup();
        let mut rows = vec![Row { id: "moved".into(), name: "Moved".into(), aside: now.to_string(), opens: true, ..Default::default() }];
        rows.extend(["less", "more"].map(|step| Row { stays: true, ..choice(step.into(), false) }));
        rows.extend(values.into_iter().map(|v| choice(v.to_string(), v == now)));
        rows
    }

    /// A step can be made again and again: the same row stays under the pointer, whatever comes to
    /// stand under it.
    #[gpui_kit::test]
    fn a_step_leaves_the_menu_open(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 1280., 720.);
        s.menu();
        s.tell(|c, cx| c.renew_gear(steps(0), cx));
        s.press("moved");
        let before = (s.place("menu"), s.place("moved/more"));
        let at = s.press("moved/more");
        for now in [10, 20, 0, 30] {
            assert_eq!((s.asked(), s.has_menu()), (vec![Ask::Choose("moved/more".into())], true), "{now}");
            s.tell(|c, cx| c.renew_gear(steps(now), cx));
            assert_eq!((s.place("menu"), s.place("moved/more")), before, "{now}");
            assert_eq!(s.name("menu-value"), now.to_string());
            s.t.cx.simulate_click(at, Modifiers::default());
        }
        s.asked();
        // By key the same, and the light stays where it is.
        s.keys("up up down");
        for now in [40, 50] {
            s.keys("enter");
            assert_eq!(s.asked(), [Ask::Choose("moved/more".into())]);
            s.tell(|c, cx| c.renew_gear(steps(now), cx));
            assert_eq!(s.lit(&["moved/less", "moved/more"].map(String::from)).as_deref(), Some("moved/more"));
        }
        // The list can still be scrolled to its end, and another value closes it.
        s.keys("down down down down down down down down down down down down");
        let (menu, last) = (s.place("menu").unwrap(), s.place("moved/400").unwrap());
        assert!(last.bottom() <= menu.bottom(), "{last:?} {menu:?}");
        s.keys("left");
        assert!(s.place("menu").unwrap().size.height < menu.size.height);
        s.keys("enter enter");
        assert_eq!((s.asked(), s.has_menu()), (vec![Ask::Choose("moved/50".into())], false));
        // It is closed by now.
        s.tell(|c, cx| c.renew_gear(steps(60), cx));
        assert!(!s.has_menu());
    }

    /// Somebody went back before the new rows were there: the list they went to was never drawn yet.
    #[gpui_kit::test]
    fn rows_that_come_late_do_not_squash_the_list(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 1280., 720.);
        s.menu();
        s.tell(|c, cx| c.renew_gear(steps(0), cx));
        s.press("moved");
        s.press("moved/more");
        s.tell(|c, cx| {
            c.menu().unwrap().back(None);
            c.renew_gear(steps(10), cx);
        });
        let (menu, row) = (s.place("menu").unwrap(), s.place("moved").unwrap());
        assert!(row.top() >= menu.top() && row.bottom() <= menu.bottom(), "{row:?} in {menu:?}");
    }

    /// The list changes under a pointer that rests: a second click there chooses nothing by accident.
    #[gpui_kit::test]
    fn a_new_level_waits_for_the_pointer(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 1280., 720.);
        s.menu();
        let at = s.press("speed");
        assert_eq!((s.shown().len(), s.lit_row()), (11, None));
        s.t.cx.simulate_click(at, Modifiers::default());
        s.to(point(at.x + px(2.), at.y), false);
        s.t.cx.simulate_click(at, Modifiers::default());
        assert_eq!((s.asked(), s.has_menu()), (vec![], true));
        s.press("speed/3");
        assert_eq!((s.asked(), s.has_menu()), (vec![Ask::Choose("speed/3".into())], false));
        s.menu();
        s.press("speed");
        s.press("menu-back");
        assert_eq!((s.shown().len(), s.lit_row()), (5, None));
        s.press("off");
        assert_eq!((s.asked(), s.has_menu()), (vec![], true));
    }

    #[gpui_kit::test]
    fn a_click_beside_a_menu_only_closes_it(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 1280., 720.);
        let play = s.at("play", 0.5);
        for beside in [point(px(300.), px(300.)), play] {
            s.menu();
            s.t.cx.simulate_event(ScrollEvent { position: beside, delta: ScrollDelta::Pixels(point(px(0.), px(40.))), ..Default::default() });
            assert!(s.has_menu());
            s.t.cx.simulate_click(beside, Modifiers::default());
            s.t.cx.run_until_parked();
            assert_eq!((s.asked(), s.has_menu()), (vec![], false));
        }
        // No names while it is open.
        s.menu();
        let over = s.at("fullscreen", 0.5);
        s.to(over, false);
        s.after(510);
        assert!(s.place("tip").is_none());
    }
}
