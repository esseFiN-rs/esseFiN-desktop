//! When the controls show, who has the keys, and what the pointer does on the picture
//! (PLY-215 to 246).

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use gpui_kit::prelude::*;
use gpui_kit::*;

use super::controls::Controls;
use super::fit::Fit;
use super::glide::Glide;
use super::offers::OFFER;
use super::osd::{Ask, Side};
use super::over::What;
use super::shift;

actions!(player, [NextControl, PreviousControl]);

/// They go after this long without a movement or a key, until the page says what the user wants.
pub(super) const GO_AFTER: Duration = Duration::from_secs(3);
/// How far the pointer moves to bring them, and to keep them.
const COMES: f32 = 10.;
const KEEPS: f32 = 2.;
/// A touchpad has to go this far for one step of the volume, without a longer rest.
const STEP: f32 = 40.;
const REST: Duration = Duration::from_millis(400);

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("tab", NextControl, Some("Player")), KeyBinding::new("shift-tab", PreviousControl, Some("Player"))]);
}

/// Counts the wheel in steps.
#[derive(Default)]
pub(super) struct Steps {
    sum: f32,
    last: Option<Instant>,
}

impl Steps {
    /// How many this is: one for a notch of a wheel; small ones add up.
    pub fn count(&mut self, delta: ScrollDelta, now: Instant) -> i32 {
        let y = match delta {
            ScrollDelta::Lines(lines) if lines.y.abs() >= 1. => {
                self.sum = 0.;
                return (lines.y / 3.).round().abs().max(1.) as i32 * lines.y.signum() as i32;
            }
            ScrollDelta::Lines(lines) => lines.y / 3. * STEP,
            ScrollDelta::Pages(pages) => pages.y * STEP,
            ScrollDelta::Pixels(pixels) => f32::from(pixels.y),
        };
        if y * self.sum < 0. || self.last.is_none_or(|last| now.saturating_duration_since(last) >= REST) {
            self.sum = 0.;
        }
        self.last = Some(now);
        self.sum += y;
        let steps = (self.sum / STEP).trunc();
        self.sum -= steps * STEP;
        steps as i32
    }
}

pub(super) struct Presence {
    /// Somebody was there a moment ago.
    awake: bool,
    foot: Glide,
    top: Glide,
    /// The picture has the keys.
    pub focus: FocusHandle,
    handles: RefCell<HashMap<&'static str, FocusHandle>>,
    /// The control that has the keys.
    focused: Option<&'static str>,
    /// Where the pointer was when it last counted.
    at: Option<Point<Pixels>>,
    pub over: bool,
    /// It is on a card over the video.
    pub on_card: bool,
    /// A button of the mouse is down.
    down: bool,
    wheel: Steps,
    /// The pointer was hidden with them.
    alone: bool,
    goes_after: Duration,
    _goes: Task<()>,
}

impl Presence {
    /// `loads`: only the top bar is there.
    pub fn new(loads: bool, cx: &mut Context<Controls>) -> Self {
        let glide = |on| Glide::new(Duration::from_millis(200)).starts(on);
        Self {
            awake: true,
            foot: glide(!loads),
            top: glide(true),
            focus: cx.focus_handle(),
            handles: RefCell::default(),
            focused: None,
            at: None,
            over: false,
            on_card: false,
            down: false,
            wheel: Steps::default(),
            alone: false,
            goes_after: GO_AFTER,
            _goes: goes(GO_AFTER, cx),
        }
    }

    /// How much of the top bar and of the controls shows.
    pub fn at(&self, now: Instant) -> (f32, f32) {
        (self.top.at(now), self.foot.at(now))
    }
}

/// Hides the pointer until it moves. The toolkit does that for somebody who types, and offers no
/// other way: so this is a key that types nothing.
fn hide_pointer(window: &mut Window, cx: &mut App) {
    window.defer(cx, |window, cx| {
        let keystroke = Keystroke { key_char: Some(String::new()), ..Default::default() };
        window.dispatch_event(PlatformInput::KeyDown(KeyDownEvent { keystroke, is_held: false, prefer_character_input: false }), cx);
    });
}

/// They go when nobody was there for a while, and nothing holds them.
fn goes(after: Duration, cx: &mut Context<Controls>) -> Task<()> {
    cx.spawn(async move |this, cx| {
        loop {
            cx.background_executor().timer(after).await;
            let gone = this.update(cx, |this, cx| {
                let held = this.has_menu() || this.osd.question.is_some() || this.presence.down || this.over_controls() || this.holds();
                if !held {
                    this.sleep(cx);
                }
                !held
            });
            if gone.unwrap_or(true) {
                break;
            }
        }
    })
}

impl Controls {
    /// They are on the screen, or on their way there.
    pub fn shown(&self) -> bool {
        self.osd.cover.is_none() && (self.presence.awake || self.osd.paused || self.has_menu())
    }

    /// Somebody is there: they show, and go again after a while.
    pub fn activity(&mut self, cx: &mut Context<Self>) {
        self.presence._goes = goes(self.presence.goes_after, cx);
        if !self.presence.awake {
            self.presence.awake = true;
            cx.notify();
        }
    }

    /// How long they stay from the next movement on.
    pub fn go_after(&mut self, stay: Duration) {
        self.presence.goes_after = stay;
    }

    #[cfg(test)]
    pub fn stays_for(&self) -> Duration {
        self.presence.goes_after
    }

    /// They go now.
    pub(super) fn sleep(&mut self, cx: &mut Context<Self>) {
        self.presence.awake = false;
        cx.notify();
    }

    /// The pointer is on them.
    pub(super) fn over_controls(&self) -> bool {
        (self.presence.over || self.presence.on_card && self.shift.is_some()) && self.shown()
    }

    /// Closes what is open over the video, one thing at a time. False: nothing was.
    pub fn step_back(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if let Some(question) = &self.osd.question {
            cx.emit(Ask::Answer(question.id, false));
            return true;
        }
        if self.over_all.is_none() {
            return self.finder.update(cx, |finder, cx| finder.step_back(cx));
        }
        let Some(over) = &mut self.over_all else { return false };
        let went = match &mut over.what {
            What::Menu(menu) => menu.back(None),
            What::Tracks(panel) => panel.back(&self.osd.tracks, None),
        };
        if !went {
            self.close_menu(window, cx);
        }
        cx.notify();
        true
    }

    /// What this control is given the keys with.
    pub(super) fn handle(&self, id: &'static str, cx: &App) -> FocusHandle {
        self.presence.handles.borrow_mut().entry(id).or_insert_with(|| cx.focus_handle().tab_index(0).tab_stop(true)).clone()
    }

    /// It is one of theirs.
    pub(super) fn has_handle(&self, handle: &FocusHandle) -> bool {
        self.presence.handles.borrow().values().any(|own| own == handle)
    }

    /// Which control has the keys.
    pub(super) fn focused(&self, window: &Window) -> Option<&'static str> {
        self.presence.handles.borrow().iter().find(|(_, h)| h.is_focused(window)).map(|(id, _)| *id)
    }

    /// Before each frame. True: something moves.
    pub(super) fn follow_presence(&mut self, now: Instant, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let shown = self.shown();
        self.presence.foot.turn(shown, now);
        self.presence.top.turn(shown || self.osd.cover.is_some(), now);
        // What is offered is there without them.
        let focused = self.focused(window).filter(|id| !matches!(*id, OFFER | "hide-next" | "stop-after" | "note-button" | "answer-yes" | "answer-no"));
        if !shown && self.osd.cover.is_none() && !std::mem::replace(&mut self.presence.alone, true) {
            hide_pointer(window, cx);
        }
        self.presence.alone &= !shown;
        if !shown {
            if focused.is_some() {
                let focus = self.presence.focus.clone();
                window.focus(&focus, cx);
            }
            if self.over.is_some() || self.over_bar.is_some() {
                self.leave_bars(cx);
            }
        }
        let focused = focused.filter(|_| shown);
        if focused != self.presence.focused {
            let before = std::mem::replace(&mut self.presence.focused, focused);
            match (focused, before) {
                (Some(id), _) => self.hover(id, true, cx),
                (None, Some(id)) => self.hover(id, false, cx),
                (None, None) => {}
            }
        }
        self.keys_on_volume(matches!(focused, Some("volume-button" | "volume-slider")), cx);
        self.presence.foot.moves(now) || self.presence.top.moves(now)
    }

    fn pointer(&mut self, at: Point<Pixels>, held: bool, fit: &Fit, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self.shown();
        let y = f32::from(at.y);
        self.presence.over = y < fit.top_bar() || y >= fit.controls_top();
        self.presence.down &= held;
        let Some(before) = self.presence.at else {
            self.presence.at = Some(at);
            return;
        };
        let way = f32::from((at.x - before.x).abs() + (at.y - before.y).abs());
        if way >= if shown { KEEPS } else { COMES } {
            self.presence.at = Some(at);
            self.activity(cx);
        } else if !shown && self.osd.cover.is_none() {
            // The least movement brought it back.
            hide_pointer(window, cx);
        }
    }

    pub(super) fn steps(&mut self, delta: ScrollDelta, cx: &App) -> i32 {
        self.presence.wheel.count(delta, cx.background_executor().now())
    }

    /// Sees every movement of the pointer, whatever lies under it.
    fn watcher(&self, fit: Fit, cx: &Context<Self>) -> impl IntoElement + use<> {
        let page = cx.entity().downgrade();
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let this = page.clone();
                window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture && bounds.contains(&e.position) {
                        let at = e.position - bounds.origin;
                        _ = this.update(cx, |this, cx| this.pointer(point(at.x, at.y), e.pressed_button.is_some(), &fit, window, cx));
                    }
                });
                let this = page.clone();
                window.on_mouse_event(move |e: &MouseDownEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture && bounds.contains(&e.position) {
                        _ = this.update(cx, |this, cx| {
                            this.presence.down = true;
                            this.activity(cx);
                        });
                    }
                });
                let this = page.clone();
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        _ = this.update(cx, |this, _| this.presence.down = false);
                    }
                });
                window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        _ = page.update(cx, |this, _| this.presence.over = false);
                    }
                });
            },
        )
        .absolute()
        .size_full()
    }

    /// Whether a key that is held has done its work. Enter and Space would go back and forth, or
    /// choose again from what the first time brought up. `repeats`: the user wants the keys of the
    /// bars to go on.
    pub(super) fn has_enough(&self, key: &str, repeats: bool, window: &Window, cx: &App) -> bool {
        match key {
            "enter" | "space" => !self.types(window, cx),
            _ => !repeats && matches!(self.focused(window), Some("seek" | "volume-slider" | "shift-slider")),
        }
    }

    fn key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = e.keystroke.key.as_str();
        if e.keystroke.modifiers.modified() {
            return;
        }
        let Some(focused) = self.focused(window) else { return };
        let step = match (focused, key) {
            // It pauses, also while something is offered.
            (OFFER, "space") => return,
            // It does what it does without them.
            (OFFER, "enter") => return cx.stop_propagation(),
            ("seek", "left") => Ask::Skip(Side::Back),
            ("seek", "right") => Ask::Skip(Side::Forward),
            ("seek", "enter" | "space") => Ask::PlayPause,
            ("seek", "up" | "down") => {
                let to = if key == "up" { self.presence.focus.clone() } else { self.handle("play", cx) };
                window.focus(&to, cx);
                self.activity(cx);
                return cx.stop_propagation();
            }
            ("volume-slider", "right" | "up") => Ask::Louder(true),
            ("volume-slider", "left" | "down") => Ask::Louder(false),
            ("shift-slider", "right" | "up") => self.shift_by(shift::STEP).map_or(Ask::Active, Ask::Shift),
            ("shift-slider", "left" | "down") => self.shift_by(-shift::STEP).map_or(Ask::Active, Ask::Shift),
            // They belong to the button that has the keys.
            (_, "enter" | "space") => {
                self.activity(cx);
                return cx.stop_propagation();
            }
            _ => return,
        };
        self.activity(cx);
        cx.emit(step);
        cx.stop_propagation();
    }

    fn walk(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.has_menu() || self.finder.update(cx, |finder, cx| finder.walks(window, cx)) {
            return;
        }
        if let Some(question) = &self.osd.question {
            let no = !question.no.is_empty() && self.focused(window) != Some("answer-no");
            let to = self.handle(if no { "answer-no" } else { "answer-yes" }, cx);
            return window.focus(&to, cx);
        }
        let before = window.focused(cx);
        if !self.presence.focus.is_focused(window) {
            if on { window.focus_next(cx) } else { window.focus_prev(cx) }
        }
        // From the picture the first one is Play, and there may be no other yet: they only come.
        if self.presence.focus.is_focused(window) || window.focused(cx) == before {
            let play = self.handle("play", cx);
            window.focus(&play, cx);
        }
        self.activity(cx);
    }

    /// The picture with everything on it: what falls beside the controls is meant for the video.
    pub(super) fn surface(&self, fit: Fit, all: AnyElement, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mouse = |button: MouseButton| {
            cx.listener(move |_, e: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                cx.emit(Ask::Mouse { button, double: e.click_count > 1 && e.click_count.is_multiple_of(2), keys: e.modifiers });
            })
        };
        let others = [
            MouseButton::Right,
            MouseButton::Middle,
            MouseButton::Navigate(NavigationDirection::Back),
            MouseButton::Navigate(NavigationDirection::Forward),
        ];
        let surface = div()
            .id("player")
            .key_context("Player")
            .track_focus(&self.presence.focus)
            .relative()
            .size_full()
            .on_action(cx.listener(|this, _: &NextControl, window, cx| this.walk(true, window, cx)))
            .on_action(cx.listener(|this, _: &PreviousControl, window, cx| this.walk(false, window, cx)))
            .capture_key_down(cx.listener(|this, e: &KeyDownEvent, window, _| {
                // Else its button would take it.
                if e.keystroke.key == "space" && this.focused(window) == Some(OFFER) {
                    window.prevent_default();
                }
            }))
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| this.key(e, window, cx)))
            .on_click(cx.listener(|_, e: &ClickEvent, _, cx| {
                if let ClickEvent::Mouse(e) = e {
                    let double = e.up.click_count > 1 && e.up.click_count.is_multiple_of(2);
                    cx.emit(Ask::Mouse { button: MouseButton::Left, double, keys: e.up.modifiers });
                }
            }))
            .on_scroll(cx.listener(|this, e: &ScrollEvent, _, cx| {
                let way = e.delta.pixel_delta(px(20.));
                let steps = if way.y == px(0.) { 0 } else { this.steps(e.delta, cx) };
                this.activity(cx);
                cx.emit(Ask::Wheel { x: f32::from(way.x), y: f32::from(way.y), steps, keys: e.modifiers });
                cx.stop_propagation();
            }));
        others.into_iter().fold(surface, |d, button| d.on_mouse_down(button, mouse(button))).child(self.watcher(fit, cx)).child(all)
    }
}

impl Focusable for Controls {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.presence.focus.clone()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use gpui_kit::{Modifiers, MouseButton, MouseExitEvent, NavigationDirection, ScrollDelta, ScrollEvent, TestAppContext, point, px};

    use super::super::offers::{Skip, UpNext};
    use super::super::osd::{Ask, Osd, Side};
    use super::super::seen::{Seen, open, osd};
    use super::super::signs::{Cover, Level};

    fn there(s: &mut Seen) -> bool {
        let (shown, drawn) = (s.t.page.read_with(s.t.cx, |c, _| c.shown()), s.place("play").is_some());
        assert_eq!(shown, drawn);
        drawn
    }

    /// The timer's moment, and the fade after it.
    fn later(s: &mut Seen, ms: u64) {
        s.after(ms);
        s.after(210);
        s.after(0);
    }

    fn moved(s: &mut Seen, x: f32, y: f32) {
        s.to(point(px(x), px(y)), false);
        s.after(0);
    }

    /// In the middle of the picture, with the controls gone.
    fn gone(cx: &mut TestAppContext, osd: Osd) -> Seen<'_> {
        let mut s = open(cx, osd, 1280., 720.);
        moved(&mut s, 640., 300.);
        later(&mut s, 3000);
        assert!(!there(&mut s));
        s.asked();
        s
    }

    #[gpui_kit::test]
    fn they_go_after_three_seconds_and_come_with_the_pointer(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 1280., 720.);
        moved(&mut s, 640., 300.);
        s.after(2900);
        moved(&mut s, 640., 310.);
        s.after(2900);
        assert!(there(&mut s));
        later(&mut s, 100);
        assert!(!there(&mut s) && s.place("go-back").is_none());
        // A nudge is not meant for them.
        moved(&mut s, 644., 313.);
        assert!(!there(&mut s));
        moved(&mut s, 648., 314.);
        s.after(210);
        assert!(there(&mut s) && s.place("go-back").is_some());
    }

    #[gpui_kit::test]
    fn they_stay_as_long_as_the_user_wants(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 1280., 720.);
        moved(&mut s, 640., 300.);
        for (n, secs) in [2, 5, 10].into_iter().enumerate() {
            s.tell(|c, _| c.go_after(Duration::from_secs(secs)));
            moved(&mut s, 640., 320. + 20. * n as f32);
            s.after(secs * 1000 - 100);
            assert!(there(&mut s), "{secs}");
            later(&mut s, 100);
            assert!(!there(&mut s), "{secs}");
        }
        // Whatever is set: not while the pointer is on them, and not while a menu is open.
        s.tell(|c, _| c.go_after(Duration::from_secs(2)));
        moved(&mut s, 640., 300.);
        s.after(210);
        let row = s.at("time", 0.5);
        s.to(row, false);
        later(&mut s, 7000);
        assert!(there(&mut s));
        s.menu();
        moved(&mut s, 640., 300.);
        later(&mut s, 7000);
        assert!(there(&mut s) && s.has_menu());
        s.keys("escape");
        later(&mut s, 2000);
        assert!(!there(&mut s));
    }

    /// The toolkit hides it for whoever types: it is given a key without a name.
    #[gpui_kit::test]
    fn the_pointer_goes_with_them(cx: &mut TestAppContext) {
        let hidden = std::rc::Rc::new(std::cell::Cell::new(0));
        let mut s = open(cx, osd(), 1280., 720.);
        let count = hidden.clone();
        let _watch = s.t.cx.update(|_, cx| {
            cx.intercept_keystrokes(move |e, _, _| {
                if e.keystroke.key.is_empty() {
                    count.set(count.get() + 1);
                }
            })
        });
        moved(&mut s, 640., 300.);
        s.after(2900);
        assert_eq!(hidden.take(), 0);
        later(&mut s, 100);
        assert_eq!(hidden.take(), 1);
        moved(&mut s, 642., 300.);
        assert_eq!(hidden.take(), 1);
        moved(&mut s, 660., 300.);
        later(&mut s, 1000);
        assert_eq!(hidden.take(), 0);
        assert_eq!(s.asked(), []);
    }

    /// A window that opens under a resting pointer, or a system that puts it there.
    #[gpui_kit::test]
    fn the_first_place_of_the_pointer_shows_nothing(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 1280., 720.);
        later(&mut s, 3000);
        assert!(!there(&mut s));
        moved(&mut s, 900., 300.);
        assert!(!there(&mut s));
        moved(&mut s, 900., 320.);
        s.after(210);
        assert!(there(&mut s));
    }

    #[gpui_kit::test]
    fn they_stay_while_somebody_uses_them(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 1280., 720.);
        let row = s.at("time", 0.5);
        // The pointer rests on them.
        s.to(row, false);
        later(&mut s, 7000);
        assert!(there(&mut s));
        // It leaves the window.
        s.t.cx.simulate_event(MouseExitEvent { position: point(px(-1.), row.y), pressed_button: None, modifiers: Modifiers::default() });
        later(&mut s, 3000);
        assert!(!there(&mut s));
        // A button of the mouse is down.
        moved(&mut s, 640., 300.);
        moved(&mut s, 640., 330.);
        s.t.cx.simulate_mouse_down(point(px(640.), px(330.)), MouseButton::Right, Modifiers::default());
        later(&mut s, 7000);
        assert!(there(&mut s));
        s.t.cx.simulate_mouse_up(point(px(640.), px(330.)), MouseButton::Right, Modifiers::default());
        later(&mut s, 3000);
        assert!(!there(&mut s));
        // A menu is open.
        s.tell(|c, cx| c.activity(cx));
        s.after(210);
        s.menu();
        later(&mut s, 7000);
        assert!(there(&mut s));
        s.keys("escape");
        later(&mut s, 3000);
        assert!(!there(&mut s));
        // The video is paused.
        s.show(Osd { paused: true, ..osd() });
        later(&mut s, 7000);
        assert!(there(&mut s));
        s.show(osd());
        later(&mut s, 10);
        assert!(!there(&mut s));
    }

    #[gpui_kit::test]
    fn while_a_title_loads_there_is_only_the_top_bar(cx: &mut TestAppContext) {
        let mut s = open(cx, Osd { cover: Some(Cover::default()), ..osd() }, 1280., 720.);
        later(&mut s, 5000);
        assert!(!there(&mut s) && s.place("go-back").is_some());
    }

    #[gpui_kit::test]
    fn hidden_controls_take_no_clicks(cx: &mut TestAppContext) {
        let s = gone(cx, osd());
        s.t.cx.simulate_click(point(px(29.), px(690.)), Modifiers::default());
        let asked = s.asked();
        assert_eq!(asked, [Ask::Mouse { button: MouseButton::Left, double: false, keys: Modifiers::default() }]);
    }

    #[gpui_kit::test]
    fn the_next_title_hides_them_once(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 1280., 720.);
        moved(&mut s, 640., 300.);
        let next = || Osd { up_next: Some(UpNext { title: "Two".into(), progress: Some(0.1), ..Default::default() }), ..osd() };
        s.show(next());
        later(&mut s, 10);
        assert!(!there(&mut s) && s.place("up-next").is_some());
        moved(&mut s, 640., 330.);
        s.show(next());
        later(&mut s, 10);
        assert!(there(&mut s));
        // Enter plays it, and Tab goes on from it. Space is for the video.
        s.keys("space enter");
        assert_eq!(s.asked(), [Ask::PlayNext]);
        s.keys("tab enter");
        assert_eq!(s.asked(), [Ask::HideNext]);
        s.show(osd());
        s.after(210);
        s.keys("enter");
        assert_eq!(s.asked(), []);
    }

    #[gpui_kit::test]
    fn an_intro_is_skipped_with_enter(cx: &mut TestAppContext) {
        let skip = |lasts: Option<u64>| Osd { skip: Some(Skip { text: "Skip Intro".into(), serial: 1, lasts: lasts.map(Duration::from_secs) }), ..osd() };
        let mut s = gone(cx, osd());
        s.show(skip(Some(8)));
        s.after(210);
        assert!(s.place("skip-now").is_some() && !there(&mut s));
        s.keys("enter");
        assert_eq!(s.asked(), [Ask::SkipSegment]);
        // Its time is over: it comes and goes with the controls.
        s.show(skip(None));
        later(&mut s, 10);
        s.after(0);
        assert!(s.place("skip-now").is_none());
        s.keys("enter");
        assert_eq!(s.asked(), []);
        s.tell(|c, cx| c.activity(cx));
        s.after(210);
        assert!(s.place("skip-now").is_some());
    }

    /// The first Tab goes to Play, and hiding gives the keys back to the picture.
    #[gpui_kit::test]
    fn tab_walks_through_the_controls(cx: &mut TestAppContext) {
        let mut s = gone(cx, osd());
        s.keys("tab");
        s.after(210);
        assert!(there(&mut s));
        s.keys("enter");
        assert_eq!(s.asked(), [Ask::PlayPause]);
        s.keys("tab");
        s.keys("space");
        assert_eq!(s.asked(), [Ask::Skip(Side::Back)]);
        s.keys("shift-tab");
        s.keys("enter");
        assert_eq!(s.asked(), [Ask::PlayPause]);
        s.keys("tab");
        // Its name comes for the keyboard too.
        s.after(500);
        assert!(s.place("tip").is_some());
        later(&mut s, 3000);
        assert!(!there(&mut s) && s.place("tip").is_none());
        s.keys("enter");
        assert_eq!(s.asked(), []);
        s.keys("tab");
        s.after(210);
        s.keys("enter");
        assert_eq!(s.asked(), [Ask::PlayPause]);
    }

    #[gpui_kit::test]
    fn arrows_move_what_has_the_keys(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 1280., 720.);
        s.keys("tab shift-tab");
        s.keys("left right");
        assert_eq!(s.asked(), [Ask::Skip(Side::Back), Ask::Skip(Side::Forward)]);
        s.keys("enter");
        assert_eq!(s.asked(), [Ask::PlayPause]);
        // Down to the buttons.
        s.keys("down enter");
        assert_eq!(s.asked(), [Ask::PlayPause]);
        // Play, two skips, two titles, and the volume with its slider.
        s.keys("tab tab tab tab tab");
        s.after(0);
        s.after(250);
        assert!(s.place("volume-slider").is_some());
        s.keys("tab");
        s.keys("right up left down");
        assert_eq!(s.asked(), [true, true, false, false].map(Ask::Louder));
    }

    #[gpui_kit::test]
    fn the_volume_shows_in_one_place(cx: &mut TestAppContext) {
        let level = Level { icon: "volume_up", percent: 65., at: 0.65, mark: None, dimmed: false };
        let mut s = open(cx, osd(), 1280., 720.);
        let row = s.at("time", 0.5);
        s.to(row, false);
        s.tell(|c, cx| c.level(level, cx));
        assert!(s.place("level").is_none());
        moved(&mut s, 640., 300.);
        s.tell(|c, cx| c.level(level, cx));
        assert!(s.place("level").is_some());
    }

    #[gpui_kit::test]
    fn the_mouse_on_the_picture_is_told(cx: &mut TestAppContext) {
        let s = open(cx, osd(), 1280., 720.);
        let at = point(px(640.), px(300.));
        let mouse = |button, double| Ask::Mouse { button, double, keys: Modifiers::default() };
        s.t.cx.simulate_click(at, Modifiers::default());
        assert_eq!(s.asked(), [mouse(MouseButton::Left, false)]);
        for button in [MouseButton::Right, MouseButton::Middle, MouseButton::Navigate(NavigationDirection::Back)] {
            s.t.cx.simulate_mouse_down(at, button, Modifiers::default());
            s.t.cx.simulate_mouse_up(at, button, Modifiers::default());
            assert_eq!(s.asked(), [mouse(button, false)]);
        }
        // Not where the controls are, also beside their buttons.
        s.t.cx.simulate_click(point(px(700.), px(690.)), Modifiers::default());
        s.t.cx.simulate_click(point(px(700.), px(20.)), Modifiers::default());
        for (x, y) in [(29., 690.), (700., 690.), (640., 656.), (32., 32.), (700., 20.)] {
            s.t.cx.simulate_mouse_down(point(px(x), px(y)), MouseButton::Right, Modifiers::default());
            s.t.cx.simulate_mouse_up(point(px(x), px(y)), MouseButton::Right, Modifiers::default());
        }
        assert_eq!(s.asked(), []);
    }

    /// A notch is a step. A touchpad's small ones add up.
    #[gpui_kit::test]
    fn the_wheel_on_the_picture_is_told(cx: &mut TestAppContext) {
        let s = open(cx, osd(), 1280., 720.);
        let mut turn = |delta| {
            s.t.cx.simulate_event(ScrollEvent { position: point(px(640.), px(300.)), delta, ..Default::default() });
            s.asked().into_iter().map(|a| if let Ask::Wheel { steps, .. } = a { steps } else { panic!("{a:?}") }).collect::<Vec<_>>()
        };
        assert_eq!(turn(ScrollDelta::Lines(point(0., 3.))), [1]);
        assert_eq!(turn(ScrollDelta::Lines(point(0., -1.))), [-1]);
        assert_eq!(turn(ScrollDelta::Lines(point(3., 0.))), [0]);
        let steps: Vec<_> = (0..8).flat_map(|_| turn(ScrollDelta::Pixels(point(px(0.), px(10.))))).collect();
        assert_eq!(steps, [0, 0, 0, 1, 0, 0, 0, 1]);
    }

    #[gpui_kit::test]
    fn a_step_back_closes_one_thing(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 1280., 720.);
        let back = |s: &mut Seen| {
            let page = s.t.page.clone();
            s.t.cx.update(|window, cx| page.update(cx, |c, cx| c.step_back(window, cx)))
        };
        assert!(!back(&mut s));
        s.menu();
        s.press("speed");
        assert!(back(&mut s) && s.has_menu());
        assert!(back(&mut s) && !s.has_menu());
        assert!(!back(&mut s));
    }
}
