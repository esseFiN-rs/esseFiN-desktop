use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use essefin_engine::video::player::keys::PlayerKey;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{App, Entity, FocusHandle, Focusable as _, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point, ScrollDelta, ScrollEvent, TestAppContext, point, px, size};

use super::place::{Rect, Saved};
use super::{Does, Mini, Stay};
use crate::player::offers::{Question, Skip};
use crate::player::osd::Osd;
use crate::player::repeats::Repeats;
use crate::player::{Ask, seen};
use crate::player::style::Style;
use crate::trial::{self, Trial};

struct Small<'a> {
    t: Trial<'a, Mini>,
    does: Rc<RefCell<Vec<Does>>>,
}

fn open(cx: &mut TestAppContext, osd: Osd) -> Small<'_> {
    open_as(Stay::Layer, cx, osd)
}

fn open_as(stay: Stay, cx: &mut TestAppContext, osd: Osd) -> Small<'_> {
    let t = trial::page(cx, |_, cx| Mini::new(osd, Style::minimal(), stay, 16. / 9., None, Repeats::new(true), cx));
    let does = Rc::new(RefCell::new(Vec::new()));
    let (page, heard) = (t.page.clone(), does.clone());
    t.cx.update(|_, cx| cx.subscribe(&page, move |_, d: &Does, _| heard.borrow_mut().push(d.clone())).detach());
    t.cx.update(|window, cx| window.focus(&page_focus(&t.page, cx), cx));
    t.cx.run_until_parked();
    Small { t, does }
}

fn page_focus(page: &Entity<Mini>, cx: &App) -> FocusHandle {
    page.focus_handle(cx)
}

impl Small<'_> {
    fn place(&mut self) -> Rect {
        self.t.cx.run_until_parked();
        self.t.page.read_with(self.t.cx, |m, _| m.place().unwrap())
    }
    fn at(&mut self, x: f32, y: f32) -> Point<Pixels> {
        let r = self.place();
        point(px(r.x + r.w * x), px(r.y + r.h * y))
    }
    /// (Nobody draws the frames of a window that is not on a screen.)
    fn after(&mut self, ms: u64) {
        self.t.cx.executor().advance_clock(Duration::from_millis(ms));
        self.t.cx.run_until_parked();
        self.t.page.update(self.t.cx, |_, cx| cx.notify());
        self.t.cx.run_until_parked();
    }
    fn stir(&mut self) {
        let at = self.at(0.4, 0.6);
        self.t.cx.simulate_mouse_move(at, None, Modifiers::default());
        self.t.cx.run_until_parked();
    }
    fn there(&mut self, id: &'static str) -> bool {
        self.t.cx.run_until_parked();
        self.t.cx.update(|window, _| window.try_find(id).is_some())
    }
    fn click(&mut self, id: &'static str) -> Vec<Does> {
        self.t.cx.update(|window, cx| window.click(id, cx));
        self.t.cx.run_until_parked();
        self.did()
    }
    fn did(&mut self) -> Vec<Does> {
        self.does.borrow_mut().drain(..).filter(|d| !matches!(d, Does::Stirred)).collect()
    }
    fn drag(&mut self, from: Point<Pixels>, by: (f32, f32)) {
        let left = Some(MouseButton::Left);
        self.t.cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        for n in 1..=4 {
            let to = from + point(px(by.0 * n as f32 / 4.), px(by.1 * n as f32 / 4.));
            self.t.cx.simulate_mouse_move(to, left, Modifiers::default());
        }
        self.t.cx.simulate_mouse_up(from + point(px(by.0), px(by.1)), MouseButton::Left, Modifiers::default());
        self.t.cx.run_until_parked();
    }
    fn show(&mut self, change: impl FnOnce(&mut Osd)) {
        let mut osd = seen::osd();
        change(&mut osd);
        self.t.page.update(self.t.cx, |m, cx| m.show(osd, cx));
        self.t.cx.run_until_parked();
    }
}

const FIRST: Rect = Rect { x: 784., y: 514., w: 480., h: 270. };

#[gpui_kit::test]
fn the_controls_come_with_the_pointer_and_go(cx: &mut TestAppContext) {
    let mut s = open(cx, seen::osd());
    assert_eq!(s.place(), FIRST);
    assert!(s.there("mini-progress") && !s.there("mini-play"));
    s.stir();
    s.after(200);
    for id in ["mini-full", "mini-close", "mini-play", "mini-position"] {
        assert!(s.there(id), "{id}");
        let b = s.t.cx.update(|window, _| window.find(id).bounds());
        assert!(FIRST.bounds().contains(&b.origin) && FIRST.bounds().contains(&(b.bottom_right() - point(px(1.), px(1.)))), "{id}: {b:?}");
    }
    s.after(2000);
    s.stir();
    let at = s.at(0.5, 0.7);
    s.t.cx.simulate_mouse_move(at, None, Modifiers::default());
    s.after(2900);
    assert!(s.there("mini-play"));
    s.after(400);
    assert!(!s.there("mini-play"));
}

#[gpui_kit::test]
fn the_controls_stay_as_long_as_the_user_wants(cx: &mut TestAppContext) {
    let mut s = open(cx, seen::osd());
    for secs in [2, 10] {
        s.t.page.update(s.t.cx, |m, _| m.go_after(Duration::from_secs(secs)));
        s.stir();
        s.after(secs * 1000 - 100);
        assert!(s.there("mini-play"), "{secs}");
        s.after(200);
        s.after(200);
        assert!(!s.there("mini-play"), "{secs}");
    }
}

#[gpui_kit::test]
fn a_right_click_is_told_unless_it_is_on_a_button(cx: &mut TestAppContext) {
    let mut s = open(cx, seen::osd());
    s.stir();
    s.after(200);
    s.did();
    let right = |s: &mut Small, at| {
        s.t.cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
        s.t.cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
        s.after(300);
        s.did()
    };
    let at = s.at(0.3, 0.7);
    assert_eq!(right(&mut s, at), [Does::RightClick]);
    for id in ["mini-play", "mini-full", "mini-close"] {
        let at = s.t.cx.update(|window, _| window.find(id).bounds().center());
        assert_eq!(right(&mut s, at), [], "{id}");
    }
}

#[gpui_kit::test]
fn its_buttons_do_what_they_say(cx: &mut TestAppContext) {
    let mut s = open(cx, seen::osd());
    s.stir();
    s.after(200);
    s.did();
    assert_eq!(s.click("mini-play"), [Does::Ask(Ask::PlayPause)]);
    assert_eq!(s.click("mini-full"), [Does::Full]);
    assert_eq!(s.click("mini-close"), [Does::Stop]);
}

#[gpui_kit::test]
fn a_click_pauses_and_two_go_back(cx: &mut TestAppContext) {
    let mut s = open(cx, seen::osd());
    let at = s.at(0.3, 0.7);
    s.did();
    s.t.cx.simulate_click(at, Modifiers::default());
    s.after(200);
    assert_eq!(s.did(), []);
    s.after(100);
    assert_eq!(s.did(), [Does::Ask(Ask::PlayPause)]);
    s.t.cx.simulate_click(at, Modifiers::default());
    s.t.cx.simulate_event(MouseDownEvent { position: at, button: MouseButton::Left, click_count: 2, ..Default::default() });
    s.t.cx.simulate_event(MouseUpEvent { position: at, button: MouseButton::Left, click_count: 2, ..Default::default() });
    s.after(400);
    assert_eq!(s.did(), [Does::Full]);
}

#[gpui_kit::test]
fn it_is_dragged_into_another_corner(cx: &mut TestAppContext) {
    let mut s = open(cx, seen::osd());
    let from = s.at(0.3, 0.7);
    s.did();
    // Less than 6 px is still a click.
    s.drag(from, (4., 0.));
    s.after(300);
    assert_eq!(s.did(), [Does::Ask(Ask::PlayPause)]);
    s.drag(from, (-750., -480.));
    s.after(300);
    let corner = Rect { x: 16., y: 16., ..FIRST };
    assert_eq!(s.place(), corner);
    assert_eq!(s.did(), [Does::Moved(corner)]);
    let from = s.at(0.3, 0.7);
    s.drag(from, (200., 100.));
    assert_eq!(s.place(), Rect { x: 216., y: 116., ..FIRST });
}

/// Beyond the edge there may be another display.
#[gpui_kit::test]
fn it_is_let_go_beyond_its_display(cx: &mut TestAppContext) {
    let mut s = open(cx, seen::osd());
    let from = s.at(0.5, 0.5);
    s.did();
    s.drag(from, (400., -200.));
    assert_eq!(s.did(), [Does::Away((1424., 449.), Rect { x: 1184., y: 314., ..FIRST })]);
    // Until it is there it stays where it can be seen.
    assert_eq!(s.place(), Rect { x: 800., y: 314., ..FIRST });
}

#[gpui_kit::test]
fn a_corner_sizes_it(cx: &mut TestAppContext) {
    let mut s = open(cx, seen::osd());
    let from = point(px(FIRST.x + 3.), px(FIRST.y + 3.));
    s.drag(from, (160., 90.));
    assert_eq!(s.place(), Rect { x: 944., y: 604., w: 320., h: 180. });
    let from = s.at(0.5, 0.5);
    let wheel = |s: &mut Small, lines: f32, control: bool| {
        let modifiers = Modifiers { control, ..Default::default() };
        s.t.cx.simulate_event(ScrollEvent { position: from, delta: ScrollDelta::Lines(point(0., lines)), modifiers, ..Default::default() });
        s.t.cx.run_until_parked();
    };
    s.did();
    wheel(&mut s, 3., true);
    // It stays in its corner.
    assert_eq!(s.place(), Rect { x: 912., y: 586., w: 352., h: 198. });
    assert_eq!(s.did(), []);
    wheel(&mut s, -3., false);
    assert_eq!(s.did(), [Does::Notch(false)]);
}

#[gpui_kit::test]
fn it_has_keys_of_its_own(cx: &mut TestAppContext) {
    let mut s = open(cx, seen::osd());
    let mut keys = |keys: &str| {
        s.t.cx.simulate_keystrokes(keys);
        s.did()
    };
    let press = |key| vec![Does::Press(key, false)];
    keys("a");
    for key in ["space", "k"] {
        assert_eq!(keys(key), press(PlayerKey::PlayPause), "{key}");
    }
    for key in ["p", "f", "enter", "escape"] {
        assert_eq!(keys(key), [Does::Full], "{key}");
    }
    assert_eq!(keys("left"), press(PlayerKey::SeekBack));
    assert_eq!(keys("right"), press(PlayerKey::SeekForward));
    assert_eq!(keys("up"), press(PlayerKey::VolumeUp));
    assert_eq!(keys("down"), press(PlayerKey::VolumeDown));
    assert_eq!(keys("s"), press(PlayerKey::SaveFrame));
    assert_eq!(keys("shift-s"), press(PlayerKey::SaveFramePlain));
    assert_eq!(keys("ctrl-w"), [Does::Stop]);
    for other in ["g", "shift-k", "alt-p", "ctrl-p"] {
        assert_eq!(keys(other), [], "{other}");
    }
    assert_eq!(keys(if cfg!(target_os = "macos") { "cmd-q" } else { "ctrl-q" }), [Does::Quit]);
    keys("-");
    assert_eq!(s.place().w, 436.);
    s.t.cx.simulate_keystrokes("+ =");
    assert_eq!(s.place().w, 528.);
}

/// It opens while P is still down, which must not take it back.
#[gpui_kit::test]
fn a_key_that_is_held_since_before_closes_nothing(cx: &mut TestAppContext) {
    let mut s = open(cx, seen::osd());
    let repeats = Repeats::new(false);
    s.t.page.update(s.t.cx, |m, _| m.repeats = repeats.clone());
    let down = |key: &'static str| KeyDownEvent { keystroke: Keystroke::parse(key).unwrap(), is_held: false, prefer_character_input: false };
    repeats.press(&down("p"), s.t.cx.executor().now());
    s.did();
    s.t.cx.simulate_event(down("p"));
    assert_eq!(s.did(), []);
    s.t.cx.simulate_event(KeyUpEvent { keystroke: Keystroke::parse("p").unwrap() });
    s.after(40);
    s.t.cx.simulate_event(down("p"));
    assert_eq!(s.did(), [Does::Full]);
    // What the player makes of the others is its own affair.
    for held in [false, true] {
        s.t.cx.simulate_event(down("space"));
        assert_eq!(s.did(), [Does::Press(PlayerKey::PlayPause, held)]);
    }
}

#[gpui_kit::test]
fn an_intro_can_be_skipped_without_the_controls(cx: &mut TestAppContext) {
    let mut s = open(cx, seen::osd());
    s.show(|o| o.skip = Some(Skip { text: "Skip Intro".into(), serial: 1, lasts: Some(Duration::from_secs(8)) }));
    assert!(!s.there("mini-play"));
    assert_eq!(s.click("mini-skip"), [Does::Ask(Ask::SkipSegment)]);
}

#[gpui_kit::test]
fn it_asks_whether_somebody_is_still_there(cx: &mut TestAppContext) {
    let mut s = open(cx, seen::osd());
    let question = Question { id: 7, title: "".into(), text: "Still there?".into(), yes: "Yes".into(), no: "No".into() };
    s.show(|o| o.question = Some(question));
    s.did();
    // The controls stay for it, and the picture is no button.
    s.after(5000);
    assert!(s.there("mini-still") && s.there("mini-full") && !s.there("mini-play") && !s.there("mini-position"));
    let at = s.at(0.2, 0.7);
    s.t.cx.simulate_click(at, Modifiers::default());
    s.after(300);
    assert_eq!(s.did(), []);
    assert_eq!(s.click("mini-continue"), [Does::Ask(Ask::Answer(7, true))]);
}

#[gpui_kit::test]
fn a_note_stays_a_moment(cx: &mut TestAppContext) {
    let mut s = open(cx, seen::osd());
    s.t.page.update(s.t.cx, |m, cx| m.note("Volume 65 %".into(), Duration::from_millis(1500), cx));
    assert!(s.there("mini-note"));
    let b = s.t.cx.update(|window, _| window.find("mini-note").bounds());
    assert_eq!((b.top(), b.center().x), (px(FIRST.y + 10.), px(FIRST.x + 240.)));
    s.after(1400);
    assert!(s.there("mini-note"));
    s.after(200);
    assert!(!s.there("mini-note"));
}

#[test]
fn an_ordinary_window_opens_where_it_stood() {
    let saved = |there| (Saved { x: 200., y: 300., w: 400., display: "one".into() }, there);
    let at = |saved: Option<&(Saved, bool)>| Mini::window((1920., 1080.), 16. / 9., saved);
    assert_eq!(at(Some(&saved(true))), Rect { x: 200., y: 300., w: 400., h: 225. });
    // On another display only as large as it was.
    assert_eq!(at(Some(&saved(false))), Rect { x: 1504., y: 839., w: 400., h: 225. });
    assert_eq!(at(None).w, 480.);
}

/// X11 does not see a press on it: what lies over the video is a window of GPUI's own.
#[gpui_kit::test]
fn a_press_gives_an_ordinary_window_the_keys(cx: &mut TestAppContext) {
    let mut s = open_as(Stay::Window, cx, seen::osd());
    s.t.cx.deactivate_window();
    assert!(!s.t.cx.update(|window, _| window.is_window_active()));
    let at = s.at(0.2, 0.7);
    s.t.cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    s.t.cx.run_until_parked();
    assert!(s.t.cx.update(|window, _| window.is_window_active()));
}

/// The desktop says how large the layer is only after the first picture.
#[gpui_kit::test]
fn it_waits_for_its_display(cx: &mut TestAppContext) {
    let mut s = open(cx, seen::osd());
    s.t.page.update(s.t.cx, |m, _| m.forget_place());
    s.t.cx.simulate_resize(size(px(1.), px(1.)));
    s.t.cx.run_until_parked();
    assert_eq!(s.t.page.read_with(s.t.cx, |m, _| m.place()), None);
    s.t.cx.simulate_resize(size(px(1280.), px(800.)));
    assert_eq!(s.place(), FIRST);
}

/// The smallest one still has everything, side by side.
#[gpui_kit::test]
fn nothing_overlaps_in_the_smallest(cx: &mut TestAppContext) {
    let mut s = open(cx, seen::osd());
    s.t.cx.simulate_resize(size(px(480.), px(300.)));
    s.show(|o| o.skip = Some(Skip { text: "Skip Intro".into(), serial: 1, lasts: Some(Duration::from_secs(8)) }));
    let r = s.place();
    assert_eq!((r.w, r.h, r.x + r.w), (240., 135., 464.));
    s.stir();
    s.after(200);
    let ids = ["mini-full", "mini-close", "mini-play", "mini-position", "mini-skip"];
    let all: Vec<_> = ids.iter().map(|id| (id, s.t.cx.update(|window, _| window.find(*id).bounds()))).collect();
    for (n, (a, first)) in all.iter().enumerate() {
        assert!(first.is_contained_within(&r.bounds()), "{a}: {first:?}");
        for (b, second) in &all[n + 1..] {
            assert!(!first.intersects(second), "{a} {b}: {first:?} {second:?}");
        }
    }
}

/// Another video with another shape stays in the corner.
#[gpui_kit::test]
fn it_takes_the_shape_of_the_next_video(cx: &mut TestAppContext) {
    let mut s = open(cx, seen::osd());
    s.t.page.update(s.t.cx, |m, cx| m.shape(2.4, cx));
    assert_eq!(s.place(), Rect { x: 784., y: 584., w: 480., h: 200. });
}
