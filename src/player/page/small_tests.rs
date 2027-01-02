//! The page and its small window: two windows that nobody sees.

use std::time::Duration;

use essefin_engine::jellyfin::start::Start;
use essefin_engine::settings::app::{PlayerLeaving, PlayerRightClick, PlayerWheel};
use essefin_engine::settings::desktop::SECTION_STATE;
use essefin_engine::video::player::{Asks, Level, PlayerEvent, Question};
use gpui_kit::prelude::*;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AnyWindowHandle, Bounds, Entity, MouseButton, NavigationDirection, TestAppContext, VisualTestContext, WindowBounds, WindowOptions, point, px, size};
use serde_json::json;

use super::Said;
use super::tests::{LATE, Watching, late_film, watch, watch_with};
use crate::player::Ask;
use crate::player::mini::{Does, Mini, Rect, Stay};
use crate::system::media::Command;
use crate::trial;

impl Watching<'_> {
    fn small(&mut self) -> Option<(Entity<Mini>, AnyWindowHandle)> {
        self.t.page.read_with(self.t.cx, |p, _| p.small.as_ref().filter(|s| s.there).map(|s| (s.view.clone(), s.window)))
    }
    fn windows(&mut self) -> usize {
        self.t.cx.run_until_parked();
        self.t.cx.update(|_, cx| cx.windows().len())
    }
    fn on_screen(&mut self) -> bool {
        self.t.page.read_with(self.t.cx, |p, _| p.open())
    }
    pub fn shrinks(&mut self) -> Entity<Mini> {
        self.t.cx.simulate_keystrokes("p");
        let page = self.t.page.clone();
        self.t.until("the small window", |cx| page.read_with(cx, |p, _| p.small.as_ref().is_some_and(|s| s.there)));
        self.fills_the_display();
        self.small().unwrap().0
    }
    /// The desktop tells a layer how large it is.
    fn fills_the_display(&mut self) {
        let (_, window) = self.small().unwrap();
        VisualTestContext::from_window(window, self.t.cx).simulate_resize(size(px(1920.), px(1080.)));
        self.t.cx.run_until_parked();
    }
    pub fn does(&mut self, does: Does) {
        let (view, _) = self.small().unwrap();
        view.update(self.t.cx, |_, cx| cx.emit(does));
        self.t.cx.run_until_parked();
    }
    fn hears(&mut self, event: PlayerEvent) {
        let page = self.t.page.clone();
        self.t.cx.update(|window, cx| page.update(cx, |p, cx| p.heard(event, window, cx)));
        self.t.cx.run_until_parked();
    }
    pub fn note(&mut self) -> String {
        let (view, _) = self.small().unwrap();
        view.read_with(self.t.cx, |m, _| m.shown_note().unwrap_or_default().to_string())
    }
    fn saved(&mut self) -> serde_json::Value {
        self.t.page.read_with(self.t.cx, |p, _| p.settings.get(SECTION_STATE, "miniPlayer"))
    }
}

/// The same stream goes on, and the pages are free.
#[gpui_kit::test]
fn p_takes_it_to_a_small_window_and_back(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.film(1);
    assert!(w.t.page.read_with(w.t.cx, |p, _| p.here.mini && p.told.mini));
    w.ask(Ask::Fullscreen);
    assert!(w.full());
    let view = w.shrinks();
    assert_eq!((w.windows(), w.on_screen(), w.full()), (2, false, false));
    assert!(!w.there("play") && w.state().open);
    assert_eq!(w.t.page.read_with(w.t.cx, |p, _| p.title()), None);
    let page = w.t.page.clone();
    let before = page.read_with(w.t.cx, |p, _| p.position.at);
    w.t.until("the time to run", |cx| page.read_with(cx, |p, _| p.position.at > before + 0.2));
    assert!(view.read_with(w.t.cx, |m, _| m.place().is_some_and(|r| r.w == 480.)));
    w.does(Does::Full);
    assert_eq!((w.windows(), w.on_screen()), (1, true));
    assert!(w.there("play") && !w.state().paused);
    assert_eq!(w.fake.seen().iter().filter(|s| s.path.ends_with("/PlaybackInfo")).count(), 1);
}

#[gpui_kit::test]
fn its_cross_ends_the_film(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.film(1);
    w.shrinks();
    w.does(Does::Ask(Ask::PlayPause));
    w.until("the pause", |s| s.paused);
    w.does(Does::Stop);
    w.closes();
    assert_eq!((w.windows(), w.on_screen()), (1, false));
}

#[gpui_kit::test]
fn it_opens_where_it_was_let_go(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.film(1);
    let view = w.shrinks();
    let free = view.read_with(w.t.cx, |m, _| m.place()).unwrap();
    // (This film is a square; and the second window of a test is lower than the first.)
    let r = Rect { x: free.x - 200., y: free.y - 300., w: 320., h: 320. };
    view.update(w.t.cx, |m, _| m.stand(r));
    w.does(Does::Moved(r));
    let saved = w.saved();
    assert_eq!((&saved["x"], &saved["y"], &saved["w"]), (&json!(r.x), &json!(r.y), &json!(320.)));
    w.does(Does::Full);
    let view = w.shrinks();
    assert_eq!(view.read_with(w.t.cx, |m, _| m.place()), Some(r));
}

#[gpui_kit::test]
fn another_title_plays_in_the_large_player(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.film(1);
    w.shrinks();
    let next = trial::film(&w.fake, 2, 60);
    let (page, start) = (w.t.page.clone(), Start::from(next.clone()));
    w.t.cx.update(|window, cx| page.update(cx, |p, cx| p.play(start, window, cx)));
    w.until("the next film", |s| s.playing.as_ref().is_some_and(|p| p.item.id == next.id) && s.cover.is_none());
    assert_eq!((w.windows(), w.on_screen()), (1, true));
    assert!(!w.said.borrow().iter().any(|s| matches!(s, Said::Closed { .. })));
}

/// "Still watching?" can be answered there, and nothing else.
#[gpui_kit::test]
fn a_question_needs_the_large_player(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.film(1);
    w.shrinks();
    let ask = |w: &mut Watching, asks| {
        let mut state = w.state();
        state.question = Some(Question { id: 1, asks, title: None, text: "?".into(), yes: "Yes".into(), no: None }.into());
        let page = w.t.page.clone();
        w.t.cx.update(|window, cx| page.update(cx, |p, cx| p.follow(state, window, cx)));
        w.t.cx.run_until_parked();
    };
    ask(&mut w, Asks::StillWatching);
    assert!(!w.on_screen());
    ask(&mut w, Asks::TryAgain);
    assert_eq!((w.windows(), w.on_screen()), (1, true));
}

#[gpui_kit::test]
fn a_window_the_desktop_closes_gives_the_video_back(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.film(1);
    w.shrinks();
    let (_, window) = w.small().unwrap();
    VisualTestContext::from_window(window, w.t.cx).update(|window, _| window.remove_window());
    assert_eq!((w.windows(), w.on_screen()), (1, true));
    assert!(!w.state().paused);
}

#[gpui_kit::test]
fn what_happens_is_said_in_it(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.film(1);
    w.shrinks();
    let level = |percent, dimmed| PlayerEvent::Level(Level { icon: "volume_up", percent, slider: 0.6, mark: -1., dimmed });
    w.hears(level(65., false));
    assert_eq!(w.note(), "Volume 65 %");
    w.hears(level(65., true));
    assert_eq!(w.note(), "Volume 0 %");
    w.hears(level(70., true));
    assert_eq!(w.note(), "Volume 70 %");
    // The next time too, and another level in between changes nothing.
    w.hears(level(70., false));
    w.hears(level(70., true));
    assert_eq!(w.note(), "Volume 0 %");
    w.hears(PlayerEvent::Level(Level { icon: "brightness_6", percent: 50., slider: 0.5, mark: -1., dimmed: false }));
    w.hears(level(75., true));
    assert_eq!(w.note(), "Volume 75 %");
    w.after(1600);
    assert_eq!(w.note(), "");
    w.hears(PlayerEvent::Say("Saved".into()));
    w.after(2900);
    assert_eq!(w.note(), "Saved");
}

/// The settings can be open beside it: they hold at once, and in the large player after it.
#[gpui_kit::test]
fn the_mouse_does_there_what_the_settings_say(cx: &mut TestAppContext) {
    let app = trial::settings();
    let mut w = watch_with(trial::desk(app.clone()), cx);
    w.film(1);
    let view = w.shrinks();
    let loud = w.state().volume.percent;
    w.does(Does::RightClick);
    w.does(Does::Notch(false));
    w.until("less", |s| s.volume.percent < loud);
    assert!(!w.state().paused);
    app.set_player_right_click(PlayerRightClick::PlayPause);
    app.set_player_wheel(PlayerWheel::Skip);
    app.set_player_controls_stay_secs(10);
    w.does(Does::RightClick);
    w.until("the pause", |s| s.paused);
    w.does(Does::Notch(true));
    let page = w.t.page.clone();
    w.t.until("the way on", |cx| page.read_with(cx, |p, _| p.position.at > 9.));
    w.does(Does::Stirred);
    let stay = Duration::from_secs(10);
    assert_eq!(view.read_with(w.t.cx, |m, _| m.stays_for()), stay);
    // Without a movement over it, too.
    app.set_player_controls_stay_secs(5);
    w.does(Does::Full);
    assert_eq!(w.controls().read_with(w.t.cx, |c, _| c.stays_for()), stay / 2);
}

#[gpui_kit::test]
fn always_full_screen_has_no_small_window(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.t.page.read_with(w.t.cx, |p, _| p.settings.set("main", "forceAlwaysFS", json!(true)));
    w.film(1);
    assert!(!w.t.page.read_with(w.t.cx, |p, _| p.here.mini));
    w.t.cx.simulate_keystrokes("p");
    w.after(300);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!((w.windows(), w.on_screen()), (1, true));
}

/// Without layers it is a window as others are, and the desktop knows where that stands.
#[gpui_kit::test]
fn an_ordinary_window_is_remembered_where_it_stands(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.film(1);
    let page = w.t.page.clone();
    let bounds = Bounds::new(point(px(300.), px(200.)), size(px(400.), px(225.)));
    let made = w.t.cx.update(|window, cx| {
        let (osd, style, repeats) = page.read_with(cx, |p, _| (crate::player::shown::osd(&p.state, &p.position, &p.here), p.style, p.repeats.clone()));
        let view = cx.new(|cx| Mini::new(osd, style, Stay::Window, 16. / 9., None, repeats, cx));
        let shown = view.clone();
        let options = WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..Default::default() };
        let (page, main) = (page.clone(), window.window_handle());
        let opened = cx.open_window(options, move |_, _| shown);
        cx.spawn(async move |cx| {
            let into = opened.await.unwrap();
            main.update(cx, |_, window, cx| page.update(cx, |p, cx| p.follow_into(into.into(), view, window.display(cx), window, cx)))
        })
    });
    made.detach();
    w.t.until("the small window", |cx| page.read_with(cx, |p, _| p.small.as_ref().is_some_and(|s| s.there)));
    w.does(Does::Full);
    let saved = w.saved();
    assert_eq!((&saved["x"], &saved["y"], &saved["w"]), (&json!(300.), &json!(200.), &json!(400.)));
}

/// A click is still on its way when the next one comes: it does not take the place of what plays there.
#[gpui_kit::test]
fn what_is_still_fetched_is_taken_back_beside_it(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    let film = w.film(1);
    w.shrinks();
    late_film(&mut w, 2);
    let page = w.t.page.clone();
    page.read_with(w.t.cx, |p, _| p.engine().play_id(format!("{:032x}", 2), Default::default()));
    w.until("the sign", |s| s.loading.is_some());
    page.read_with(w.t.cx, |p, _| p.asks_anew());
    w.until("no sign", |s| s.loading.is_none());
    std::thread::sleep(LATE + Duration::from_millis(300));
    w.after(50);
    assert_eq!(w.state().playing.unwrap().item.id, film.id);
    assert_eq!((w.windows(), w.on_screen(), w.state().paused), (2, false, false));
}

/// Whoever wants the video to go on small when they leave it.
fn watch_small(cx: &mut TestAppContext) -> Watching<'_> {
    let app = trial::settings();
    assert_eq!(app.player_leaving(), PlayerLeaving::Stop);
    app.set_player_leaving(PlayerLeaving::Small);
    watch_with(trial::desk(app), cx)
}

type Way = fn(&mut Watching);

fn goes_small(w: &mut Watching) {
    let page = w.t.page.clone();
    w.t.until("the small window", |cx| page.read_with(cx, |p, _| p.is_small()));
    w.fills_the_display();
    assert_eq!((w.windows(), w.on_screen(), w.full(), w.state().paused), (2, false, false, false));
}

#[gpui_kit::test]
fn who_leaves_the_player_can_keep_it_small(cx: &mut TestAppContext) {
    let ways: [(&str, Way); 4] = [
        ("escape", |w| w.t.cx.simulate_keystrokes("escape")),
        ("backspace", |w| w.t.cx.simulate_keystrokes("backspace")),
        ("the button", |w| w.t.cx.update(|window, cx| window.click("go-back", cx))),
        ("the mouse", |w| w.ask(Ask::Mouse { button: MouseButton::Navigate(NavigationDirection::Back), double: false, keys: Default::default() })),
    ];
    let stops: [(&str, Way); 2] = [
        ("stop", |w| w.ask(Ask::Stop)),
        ("the media key", |w| {
            let page = w.t.page.clone();
            w.t.cx.update(|window, cx| page.update(cx, |p, cx| p.commanded(Command::Stop, window, cx)));
        }),
    ];
    let mut w = watch_small(cx);
    let app = w.t.page.read_with(w.t.cx, |p, _| p.app.clone());
    for (n, (name, leaves)) in ways.into_iter().enumerate() {
        w.film(1 + n as u32);
        leaves(&mut w);
        goes_small(&mut w);
        // Its way back is as ever, and its cross ends it.
        w.does(Does::Full);
        assert_eq!((w.windows(), w.on_screen()), (1, true), "{name}");
        w.shrinks();
        w.does(Does::Stop);
        w.until("the end", |s| !s.open);
        assert_eq!(w.windows(), 1, "{name}");
    }
    for (name, stop) in stops {
        w.film(1);
        stop(&mut w);
        w.until("the end", |s| !s.open);
        assert_eq!(w.windows(), 1, "{name}");
    }
    app.set_player_leaving(PlayerLeaving::Stop);
    for (name, leaves) in ways {
        w.film(1);
        leaves(&mut w);
        w.until("the end", |s| !s.open);
        assert_eq!(w.windows(), 1, "{name}");
    }
}

/// What is open closes first, then full screen ends. Twice at once is no more than once.
#[gpui_kit::test]
fn it_is_left_one_step_at_a_time(cx: &mut TestAppContext) {
    let mut w = watch_small(cx);
    w.film(1);
    w.ask(Ask::Fullscreen);
    w.t.cx.update(|window, cx| window.click("tracks", cx));
    assert!(w.there("tracks-panel"));
    w.t.cx.simulate_keystrokes("escape");
    assert!(!w.there("tracks-panel") && w.full());
    w.t.cx.simulate_keystrokes("escape");
    w.t.until("the window again", |cx| cx.update(|window, _| !window.is_fullscreen()));
    assert!(w.on_screen());
    let page = w.t.page.clone();
    w.t.cx.update(|window, cx| page.update(cx, |p, cx| (0..2).for_each(|_| p.back(false, window, cx))));
    goes_small(&mut w);
}

/// Its first picture is not there yet: it goes on loading there, and nobody looks at an empty page.
#[gpui_kit::test]
fn it_can_be_left_while_it_loads(cx: &mut TestAppContext) {
    let mut w = watch_small(cx);
    let (film, page) = (trial::film(&w.fake, 1, 60), w.t.page.clone());
    let start = Start::from(film);
    w.t.cx.update(|window, cx| page.update(cx, |p, cx| p.play(start, window, cx)));
    w.until("the cover", |s| s.open);
    w.t.cx.update(|window, cx| page.update(cx, |p, cx| p.back(false, window, cx)));
    w.t.until("the pages", |cx| page.read_with(cx, |p, _| !p.open()));
    if w.state().open {
        w.until("the film", |s| s.cover.is_none() && s.playing.is_some());
        assert_eq!((w.windows(), w.on_screen()), (2, false));
    } else {
        assert_eq!(w.windows(), 1);
    }
}

/// Escape comes while the picture is still on its way back to the large player.
#[gpui_kit::test]
fn who_leaves_too_soon_ends_nothing(cx: &mut TestAppContext) {
    let mut w = watch_small(cx);
    w.film(1);
    w.shrinks();
    let page = w.t.page.clone();
    w.t.cx.update(|window, cx| page.update(cx, |p, cx| {
        p.small.as_mut().unwrap().there = false;
        p.back(false, window, cx);
    }));
    std::thread::sleep(Duration::from_millis(150));
    w.after(0);
    assert!(w.on_screen() && w.state().open);
    // It is there: now it can go.
    w.t.cx.update(|window, cx| page.update(cx, |p, cx| {
        p.close_small(cx);
        p.back(false, window, cx);
    }));
    goes_small(&mut w);
}

/// Where it cannot be small, leaving is the end as ever.
#[gpui_kit::test]
fn what_cannot_be_small_ends(cx: &mut TestAppContext) {
    let mut w = watch_small(cx);
    w.film(1);
    let page = w.t.page.clone();
    // No window for it.
    w.t.cx.update(|window, cx| page.update(cx, |p, cx| {
        (p.shrinks, p.leaves) = (true, true);
        p.not_arrived(None, &anyhow::anyhow!("no window"), window, cx);
    }));
    w.until("the end", |s| !s.open);
    // Somebody only wanted it small, and that is no reason to end it.
    w.film(2);
    w.t.cx.update(|window, cx| page.update(cx, |p, cx| {
        p.shrinks = true;
        p.not_arrived(None, &anyhow::anyhow!("no window"), window, cx);
    }));
    std::thread::sleep(Duration::from_millis(150));
    w.after(0);
    assert!(w.on_screen());
    w.settings().set("main", "forceAlwaysFS", json!(true));
    w.ask(Ask::Stop);
    w.until("the end", |s| !s.open);
    w.film(3);
    w.t.cx.simulate_keystrokes("backspace");
    w.until("the end", |s| !s.open);
    assert_eq!(w.windows(), 1);
}
