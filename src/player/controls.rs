//! The controls over a video: what the pointer does on them. How they look is in `minimal`.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::prelude::*;
use gpui_kit::*;

use super::fit::Fit;
use super::glide::Glide;
use super::menu::{Menu, Row};
use super::osd::{Ask, Osd};
use super::rail::Rail;

/// How high a line of text is, beside its size.
pub(super) const TEXT: f32 = 1.36;
/// A name comes up after the pointer has rested this long.
const TIP: Duration = Duration::from_millis(500);

pub struct Controls {
    pub(super) osd: Osd,
    /// Which bar is held, and where.
    held: Option<(Rail, f32)>,
    /// Where the pointer is over the seek bar.
    pub(super) over_bar: Option<f32>,
    /// What the pointer is on, and whether its name shows.
    pub(super) over: Option<&'static str>,
    pub(super) tip: bool,
    over_volume: bool,
    /// The seek bar grows under the pointer.
    pub(super) bar: Glide,
    /// The volume slides out of its button.
    pub(super) volume: Glide,
    /// Where buttons end on the right, for the menus that open from them.
    edges: HashMap<&'static str, Rc<Cell<f32>>>,
    pub(super) menu: Option<Menu>,
    _resting: Task<()>,
}

impl EventEmitter<Ask> for Controls {}

impl Controls {
    pub fn new(osd: Osd) -> Self {
        Self {
            osd,
            held: None,
            over_bar: None,
            over: None,
            tip: false,
            over_volume: false,
            bar: Glide::new(Duration::from_millis(120)),
            volume: Glide::new(Duration::from_millis(200)),
            edges: ["tracks", "settings"].map(|id| (id, Rc::default())).into(),
            menu: None,
            _resting: Task::ready(()),
        }
    }

    pub fn show(&mut self, osd: Osd, cx: &mut Context<Self>) {
        self.osd = osd;
        cx.notify();
    }

    /// Opens a menu whose right edge stands at `right`. `from`: the button it belongs to.
    pub fn open_menu(&mut self, title: SharedString, rows: Vec<Row>, from: &'static str, right: f32, window: &mut Window, cx: &mut Context<Self>) {
        let (focus, before) = (cx.focus_handle(), window.focused(cx));
        window.focus(&focus, cx);
        self.menu = Some(Menu::new(title, rows, from, right, focus, before));
        self.no_tip(cx);
    }

    pub fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(menu) = self.menu.take() {
            match menu.before {
                Some(before) => window.focus(&before, cx),
                None => window.blur(cx),
            }
        }
        cx.notify();
    }

    pub fn has_menu(&self) -> bool {
        self.menu.is_some()
    }

    pub(super) fn edge(&self, id: &str) -> Rc<Cell<f32>> {
        self.edges.get(id).cloned().unwrap_or_default()
    }

    /// Where the bar is held.
    pub(super) fn held(&self, rail: Rail) -> Option<f32> {
        self.held.filter(|(held, _)| *held == rail).map(|(_, at)| at)
    }

    /// Where it is, and how long or how much is left; and the first alone. While the bar is held: at
    /// that place.
    pub(super) fn time(&self) -> (SharedString, SharedString) {
        let (osd, held) = (&self.osd, self.held(Rail::Seek).is_some());
        let there = |there: &SharedString, now: &SharedString| if held && !there.is_empty() { there.clone() } else { now.clone() };
        let position = there(&osd.bubble.time, &osd.position);
        let rest = if osd.show_remaining { there(&osd.bubble.remaining, &osd.duration) } else { osd.duration.clone() };
        let whole = if rest.is_empty() { position.clone() } else { format!("{position} / {rest}").into() };
        (whole, position)
    }

    pub(super) fn hover(&mut self, id: &'static str, over: bool, cx: &mut Context<Self>) {
        if over {
            (self.over, self.tip) = (Some(id), false);
            self._resting = cx.spawn(async move |this, cx| {
                cx.background_executor().timer(TIP).await;
                _ = this.update(cx, |this, cx| {
                    this.tip = this.menu.is_none();
                    cx.notify();
                });
            });
        } else if self.over == Some(id) {
            self.over = None;
            self.no_tip(cx);
        }
        cx.notify();
    }

    /// Until the pointer comes again.
    pub(super) fn no_tip(&mut self, cx: &mut Context<Self>) {
        (self.tip, self._resting) = (false, Task::ready(()));
        cx.notify();
    }

    pub(super) fn hover_volume(&mut self, over: bool, cx: &mut Context<Self>) {
        self.over_volume = over;
        self.turn(cx);
    }

    fn turn(&mut self, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        self.bar.turn(self.osd.can_seek && (self.over_bar.is_some() || self.held(Rail::Seek).is_some()), now);
        self.volume.turn(self.over_volume || self.held(Rail::Volume).is_some(), now);
        cx.notify();
    }

    pub(super) fn grab(&mut self, rail: Rail, at: f32, cx: &mut Context<Self>) {
        self.held = Some((rail, at));
        cx.emit(Ask::Active);
        match rail {
            Rail::Seek => self.look(Some(at), cx),
            Rail::Volume => cx.emit(Ask::Volume(at)),
        }
        self.turn(cx);
    }

    /// The pointer moved, over this bar or elsewhere.
    pub(super) fn slide(&mut self, rail: Rail, at: f32, over: bool, cx: &mut Context<Self>) {
        let held = self.held(rail);
        if held.is_some() && held != Some(at) {
            self.held = Some((rail, at));
            if rail == Rail::Volume {
                cx.emit(Ask::Volume(at));
            }
            cx.notify();
        }
        if rail == Rail::Seek {
            self.look((over || held.is_some()).then_some(at), cx);
        }
    }

    pub(super) fn let_go(&mut self, rail: Rail, at: f32, over: bool, cx: &mut Context<Self>) {
        if self.held(rail).is_none() {
            return;
        }
        self.held = None;
        if rail == Rail::Seek {
            cx.emit(Ask::SeekTo(at));
            self.look(over.then_some(at), cx);
        }
        self.turn(cx);
    }

    fn look(&mut self, at: Option<f32>, cx: &mut Context<Self>) {
        if self.over_bar != at {
            self.over_bar = at;
            cx.emit(Ask::Look(at));
            self.turn(cx);
        }
    }

    pub(super) fn wheel(&mut self, e: &ScrollEvent, cx: &mut Context<Self>) {
        let up = f32::from(e.delta.pixel_delta(px(20.)).y);
        if up != 0. {
            cx.emit(Ask::Louder(up > 0.));
        }
        cx.emit(Ask::Active);
        cx.stop_propagation();
    }
}

impl Render for Controls {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = cx.background_executor().now();
        if self.bar.moves(now) || self.volume.moves(now) {
            window.request_animation_frame();
        }
        let view = window.viewport_size();
        let fit = Fit::new(f32::from(view.width), f32::from(view.height));
        self.minimal(&fit, window, cx)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::time::Duration;

    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{Bounds, Modifiers, MouseButton, Pixels, ScrollDelta, ScrollEvent, SharedString, TestAppContext, point, px, size};

    use super::super::fit::Has;
    use super::super::menu::Row;
    use super::super::osd::{Ask, Bubble, Osd, Side};
    use super::Controls;
    use crate::trial::{self, Trial};

    const ALL: Has = Has { tracks: true, subtitles: true, queue: true, words: false, mini: true, reset: true };

    fn osd() -> Osd {
        Osd {
            title: "Frieren".into(),
            sub: "S1:E12 A Real Hero".into(),
            favourite: Some(false),
            can_seek: true,
            at: Some(0.5),
            position: "12:05".into(),
            duration: "24:10".into(),
            chapter: "The Forest".into(),
            bubble: Bubble { time: "6:02".into(), remaining: "-18:08".into(), ..Default::default() },
            volume: 80.,
            volume_max: 100.,
            skip_back: 10,
            skip_forward: 30,
            has: ALL,
            ..Default::default()
        }
    }

    struct Seen<'a> {
        t: Trial<'a, Controls>,
        asked: Rc<RefCell<Vec<Ask>>>,
    }

    fn open(cx: &mut TestAppContext, osd: Osd, w: f32, h: f32) -> Seen<'_> {
        let t = trial::page(cx, |_, _| Controls::new(osd));
        let asked = Rc::new(RefCell::new(Vec::new()));
        let heard = asked.clone();
        let page = t.page.clone();
        t.cx.update(|_, cx| cx.subscribe(&page, move |_, ask: &Ask, _| heard.borrow_mut().push(ask.clone())).detach());
        t.cx.simulate_resize(size(px(w), px(h)));
        t.cx.run_until_parked();
        Seen { t, asked }
    }

    impl Seen<'_> {
        fn place(&mut self, id: &'static str) -> Option<Bounds<Pixels>> {
            self.t.cx.update(|window, _| window.try_find(id).map(|e| e.bounds()))
        }
        fn name(&mut self, id: &'static str) -> String {
            self.t.cx.update(|window, _| window.find(id).label().unwrap_or_default().to_owned())
        }
        /// So much later, with a frame drawn.
        fn after(&mut self, ms: u64) {
            self.t.cx.executor().advance_clock(Duration::from_millis(ms));
            self.t.cx.update(|window, _| window.refresh());
            self.t.cx.run_until_parked();
        }
        fn asked(&self) -> Vec<Ask> {
            self.asked.borrow_mut().drain(..).filter(|a| !matches!(a, Ask::Active)).collect()
        }
        /// Those of these that are there, from left to right.
        fn row(&mut self, ids: &[&'static str]) -> Vec<&'static str> {
            let mut there: Vec<_> = ids.iter().filter_map(|id| Some((f32::from(self.place(id)?.origin.x), *id))).collect();
            there.sort_by(|a, b| a.0.total_cmp(&b.0));
            there.into_iter().map(|(_, id)| id).collect()
        }
        fn at(&mut self, id: &'static str, part: f32) -> gpui_kit::Point<Pixels> {
            let b = self.place(id).unwrap_or_else(|| panic!("no {id}"));
            point(b.origin.x + b.size.width * part, b.center().y)
        }
        fn to(&mut self, p: gpui_kit::Point<Pixels>, held: bool) {
            self.t.cx.simulate_mouse_move(p, held.then_some(MouseButton::Left), Modifiers::default());
            self.t.cx.run_until_parked();
        }
    }

    const ROW: [&str; 14] = [
        "play", "back", "forward", "previous", "next", "volume", "time", "chapter", "tracks", "subtitles", "reset", "settings", "mini", "fullscreen",
    ];

    #[gpui_kit::test]
    fn the_row_is_kuraras(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 1280., 720.);
        assert_eq!(s.row(&ROW), ROW);
        assert_eq!(s.row(&["go-back", "title", "favourite"]), ["go-back", "title", "favourite"]);
        // The seek bar goes from gutter to gutter, right above the row.
        let bar = s.place("seek").unwrap();
        assert_eq!((bar.left(), bar.right(), bar.top(), bar.size.height), (px(24.), px(1256.), px(646.), px(20.)));
        let play = s.place("play").unwrap();
        assert_eq!((play.left(), play.top(), play.size.width), (px(7.), px(668.), px(44.)));
        assert_eq!(s.place("fullscreen").unwrap().right(), px(1271.));
        assert_eq!(s.place("go-back").unwrap().origin, point(px(10.), px(10.)));
    }

    #[gpui_kit::test]
    fn a_narrow_window_keeps_what_matters_most(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 640., 360.);
        assert_eq!(s.row(&ROW), ["play", "back", "forward", "previous", "next", "volume", "time", "tracks", "subtitles", "settings", "mini", "fullscreen"]);
        s.t.cx.simulate_resize(size(px(400.), px(300.)));
        s.t.cx.run_until_parked();
        assert_eq!(s.row(&ROW), ["play", "volume", "time", "tracks", "subtitles", "settings", "fullscreen"]);
        assert!(s.place("favourite").is_none());
    }

    /// Whatever the size and however long the names, nothing leaves the window or lies on another.
    #[gpui_kit::test]
    fn nothing_overlaps_at_any_size(cx: &mut TestAppContext) {
        let long = "A very long name ".repeat(12);
        let long = Osd { title: long.clone().into(), sub: long.clone().into(), chapter: long.into(), ..osd() };
        let mut s = open(cx, long, 1280., 720.);
        for (w, h) in [(213., 120.), (320., 180.), (479., 270.), (640., 360.), (900., 506.), (1384., 1077.), (2560., 1440.)] {
            s.t.cx.simulate_resize(size(px(w), px(h)));
            s.t.cx.run_until_parked();
            let mut before = px(0.);
            for id in s.row(&ROW) {
                let b = s.place(id).unwrap();
                assert!(b.left() >= before - px(0.5) && b.right() <= px(w + 0.5) && b.bottom() <= px(h + 0.5), "{id} at {w} × {h}: {b:?}, the one before ends at {before:?}");
                before = b.right();
            }
            let (top, bar) = (s.place("title").unwrap(), s.place("seek").unwrap());
            assert!(top.right() <= px(w) && top.bottom() <= bar.top(), "{w} × {h}: {top:?}, {bar:?}");
        }
    }

    #[gpui_kit::test]
    fn every_button_asks_for_its_own(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 1280., 720.);
        let right = |s: &mut Seen, id| f32::from(s.place(id).unwrap().right());
        let (tracks, settings) = (right(&mut s, "tracks"), right(&mut s, "settings"));
        for (id, ask) in [
            ("go-back", Ask::Stop),
            ("favourite", Ask::ToggleFavourite),
            ("play", Ask::PlayPause),
            ("back", Ask::Skip(Side::Back)),
            ("forward", Ask::Skip(Side::Forward)),
            ("previous", Ask::Previous),
            ("next", Ask::Next),
            ("time", Ask::ToggleRemaining),
            ("tracks", Ask::Tracks(tracks)),
            ("subtitles", Ask::ToggleSubtitles),
            ("reset", Ask::Reset),
            ("settings", Ask::Settings(settings)),
            ("mini", Ask::Mini),
            ("fullscreen", Ask::Fullscreen),
        ] {
            s.t.cx.update(|window, cx| window.click(id, cx));
            assert_eq!(s.asked(), [ask], "{id}");
        }
        s.t.cx.update(|window, cx| window.click("volume-button", cx));
        assert_eq!(s.asked(), [Ask::ToggleMute]);
    }

    /// The video plays on while the bar is dragged, and moves once, when it is let go.
    #[gpui_kit::test]
    fn dragging_the_bar_seeks_once_at_the_end(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 1280., 720.);
        let (from, to) = (s.at("seek", 0.25), s.at("seek", 0.75));
        s.to(from, false);
        assert_eq!(s.asked(), [Ask::Look(Some(0.25))]);
        s.t.cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        // Also far above the bar.
        s.to(point(to.x, px(200.)), true);
        assert!(s.asked().iter().all(|a| matches!(a, Ask::Look(_))));
        // The time tells the place under the pointer meanwhile.
        assert_eq!(s.t.page.read_with(s.t.cx, |c, _| c.time().0).as_ref(), "6:02 / 24:10");
        s.t.cx.simulate_mouse_up(point(to.x, px(200.)), MouseButton::Left, Modifiers::default());
        let asked = s.asked();
        assert_eq!(asked[0], Ask::SeekTo(0.75), "{asked:?}");
        assert!(!asked[1..].iter().any(|a| matches!(a, Ask::SeekTo(_))));
        assert_eq!(s.t.page.read_with(s.t.cx, |c, _| c.time().0).as_ref(), "12:05 / 24:10");
    }

    #[gpui_kit::test]
    fn what_cannot_be_moved_in_has_a_bar_that_does_nothing(cx: &mut TestAppContext) {
        let mut s = open(cx, Osd { can_seek: false, at: None, duration: "".into(), ..osd() }, 1280., 720.);
        let at = s.at("seek", 0.5);
        s.to(at, false);
        s.t.cx.simulate_click(at, Modifiers::default());
        s.t.cx.update(|window, cx| {
            window.click("back", cx);
            window.click("forward", cx);
        });
        assert_eq!(s.asked(), []);
        assert_eq!(s.t.page.read_with(s.t.cx, |c, _| c.time().0).as_ref(), "12:05");
    }

    #[gpui_kit::test]
    fn the_volume_slides_out_and_the_wheel_turns_it(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 1280., 720.);
        let time = s.place("time").unwrap().left();
        assert!(s.place("volume-slider").is_none());
        let over = s.at("volume-button", 0.5);
        s.to(over, false);
        s.after(400);
        assert_eq!(s.place("time").unwrap().left(), time + px(88.));
        let half = s.at("volume-slider", 0.5);
        s.t.cx.simulate_click(half, Modifiers::default());
        assert_eq!(s.asked(), [Ask::Volume(0.5)]);
        for (dy, louder) in [(40., true), (-40., false)] {
            let position = s.at("tracks", 0.5);
            s.t.cx.simulate_event(ScrollEvent { position, delta: ScrollDelta::Pixels(point(px(0.), px(dy))), ..Default::default() });
            assert_eq!(s.asked(), [Ask::Louder(louder)]);
        }
    }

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
        fn menu(&mut self) {
            let right = f32::from(self.place("settings").unwrap().right());
            let page = self.t.page.clone();
            self.t.cx.update(|window, cx| page.update(cx, |c, cx| c.open_menu("".into(), rows(), "settings", right, window, cx)));
            self.t.cx.run_until_parked();
        }
        /// The rows of the menu from top to bottom, with a star at the one that is lit.
        fn list(&mut self) -> Vec<String> {
            let ids: Vec<_> = rows().into_iter().map(|r| r.id).collect();
            let mut there: Vec<_> = ids
                .into_iter()
                .filter_map(|id| {
                    let e = self.t.cx.update(|window, _| window.try_find(SharedString::from(id.clone())))?;
                    Some((f32::from(e.bounds().top()), if e.selected() == Some(true) { format!("{id}*") } else { id }))
                })
                .collect();
            there.sort_by(|a, b| a.0.total_cmp(&b.0));
            there.into_iter().map(|(_, id)| id).collect()
        }
        fn lit(&mut self) -> Option<String> {
            self.list().into_iter().find_map(|id| id.strip_suffix('*').map(str::to_owned))
        }
        fn keys(&mut self, keys: &str) {
            self.t.cx.simulate_keystrokes(keys);
            self.t.cx.run_until_parked();
        }
        fn press(&mut self, id: &str) -> gpui_kit::Point<Pixels> {
            let at = self.t.cx.update(|window, _| window.find(SharedString::from(id.to_owned())).bounds().center());
            self.to(at, false);
            self.t.cx.simulate_click(at, Modifiers::default());
            self.t.cx.run_until_parked();
            at
        }
        fn has_menu(&mut self) -> bool {
            self.t.page.read_with(self.t.cx, |c, _| c.has_menu())
        }
    }

    #[gpui_kit::test]
    fn a_menu_stands_over_its_button(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 1280., 720.);
        s.menu();
        assert_eq!(s.list(), ["speed", "skip", "off", "shuffle", "stats"]);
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

    #[gpui_kit::test]
    fn keys_walk_through_a_menu(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 1280., 720.);
        s.menu();
        assert_eq!(s.lit(), None);
        s.keys("down");
        assert_eq!(s.lit().as_deref(), Some("speed"));
        // Over what cannot be chosen, and no further than the end.
        s.keys("down down");
        assert_eq!(s.lit().as_deref(), Some("shuffle"));
        s.keys("down down down");
        assert_eq!(s.lit().as_deref(), Some("stats"));
        s.keys("up up up up right");
        // The choice that holds is lit.
        assert_eq!(s.lit().as_deref(), Some("speed/1.25"));
        s.keys("left");
        assert_eq!((s.lit().as_deref(), s.has_menu()), (Some("speed"), true));
        s.keys("down enter");
        assert_eq!(s.list(), ["skip/heading", "skip/5", "skip/10*"]);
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

    /// The list changes under a pointer that rests: a second click there chooses nothing by accident.
    #[gpui_kit::test]
    fn a_new_level_waits_for_the_pointer(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 1280., 720.);
        s.menu();
        let at = s.press("speed");
        assert_eq!((s.list().len(), s.lit()), (11, None));
        s.t.cx.simulate_click(at, Modifiers::default());
        s.to(point(at.x + px(2.), at.y), false);
        s.t.cx.simulate_click(at, Modifiers::default());
        assert_eq!((s.asked(), s.has_menu()), (vec![], true));
        s.press("speed/3");
        assert_eq!((s.asked(), s.has_menu()), (vec![Ask::Choose("speed/3".into())], false));
        s.menu();
        s.press("speed");
        s.press("menu-back");
        assert_eq!((s.list().len(), s.lit()), (5, None));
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

    /// Its name comes after half a second, above the seek bar, and goes with a click.
    #[gpui_kit::test]
    fn a_button_tells_its_name_and_key(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 1280., 720.);
        let over = s.at("fullscreen", 0.5);
        s.to(over, false);
        assert!(s.place("tip").is_none());
        s.after(510);
        let tip = s.place("tip").expect("a name");
        assert!(tip.bottom() <= s.place("seek").unwrap().top() && tip.right() <= px(1272.), "{tip:?}");
        assert_eq!(s.name("fullscreen"), "Full screen (F)");
        assert_eq!(s.name("back"), "Rewind 10 seconds (J)");
        s.t.cx.simulate_click(over, Modifiers::default());
        assert!(s.place("tip").is_none());
    }

    /// Never at the very edge, though it would just fit there.
    #[gpui_kit::test]
    fn a_name_keeps_away_from_the_edge(cx: &mut TestAppContext) {
        let mut s = open(cx, Osd { favourite: Some(true), ..osd() }, 1280., 720.);
        for w in (1280..2560).step_by(80) {
            let (w, h) = (w as f32, w as f32 * 9. / 16.);
            s.t.cx.simulate_resize(size(px(w), px(h)));
            for id in ["go-back", "favourite", "play", "fullscreen"] {
                let over = s.at(id, 0.5);
                s.to(over, false);
                s.after(510);
                let tip = s.place("tip").expect("a name");
                // (Whole pixels, so half a one may be missing.)
                assert!(tip.left() >= px(7.5) && tip.right() <= px(w - 7.5), "{id} at {w}: {tip:?}");
            }
        }
    }
}
