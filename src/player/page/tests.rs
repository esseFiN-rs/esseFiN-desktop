//! The page with a real mpv that shows and sounds nothing, and films of the pretend server.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use essefin_engine::settings::ColorStyle;
use essefin_engine::api::models::BaseItemDto;
use essefin_engine::jellyfin::start::Start;
use essefin_engine::settings::desktop::DesktopSettings;
use essefin_engine::video::player::PlayerState;
use fake_server::{Answer, Fake, Rule};
use gpui_kit::component::WindowExt as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, ExternalPaths, FileDropEvent, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, MouseButton, ScrollDelta, ScrollEvent, SharedString, TestAppContext, point, px, size};
use serde_json::json;

use super::{AGAIN, PlayerPage, Said, asks, dropped};
use crate::player::repeats::Repeats;
use crate::player::{Ask, Controls};
use crate::trial::{self, Trial};

pub struct Watching<'a> {
    pub t: Trial<'a, PlayerPage>,
    pub fake: Fake,
    pub said: Rc<RefCell<Vec<Said>>>,
}

pub fn watch(cx: &mut TestAppContext) -> Watching<'_> {
    watch_with(trial::desk(trial::settings()), cx)
}

pub fn watch_with(desk: super::Desk, cx: &mut TestAppContext) -> Watching<'_> {
    let fake = trial::server();
    let session = trial::session(&fake);
    let t = trial::page(cx, move |window, cx| PlayerPage::new(session, desk, window, cx));
    let said = Rc::new(RefCell::new(Vec::new()));
    let (page, heard) = (t.page.clone(), said.clone());
    t.cx.update(|_, cx| cx.subscribe(&page, move |_, said: &Said, _| heard.borrow_mut().push(said.clone())).detach());
    Watching { t, fake, said }
}

impl Watching<'_> {
    pub fn film(&mut self, n: u32) -> BaseItemDto {
        self.play(trial::film(&self.fake, n, 60))
    }
    pub fn play(&mut self, film: BaseItemDto) -> BaseItemDto {
        let start = Start::from(film.clone());
        let page = self.t.page.clone();
        self.t.cx.update(|window, cx| page.update(cx, |p, cx| p.play(start, window, cx)));
        self.until("the film", |s| s.cover.is_none() && s.playing.is_some());
        film
    }
    pub fn state(&mut self) -> PlayerState {
        self.t.page.read_with(self.t.cx, |p, _| p.state.clone())
    }
    pub fn until(&mut self, what: &str, is_so: impl Fn(&PlayerState) -> bool) {
        let page = self.t.page.clone();
        self.t.until(what, |cx| page.read_with(cx, |p, _| is_so(&p.state)));
    }
    pub fn controls(&mut self) -> Entity<Controls> {
        self.t.page.read_with(self.t.cx, |p, _| p.controls.clone())
    }
    pub fn ask(&mut self, ask: Ask) {
        self.controls().update(self.t.cx, |_, cx| cx.emit(ask));
        self.t.cx.run_until_parked();
    }
    pub fn after(&mut self, ms: u64) {
        self.t.cx.executor().advance_clock(Duration::from_millis(ms));
        self.t.cx.run_until_parked();
    }
    pub fn settings(&mut self) -> DesktopSettings {
        self.t.page.read_with(self.t.cx, |p, _| p.settings.clone())
    }

    pub fn full(&mut self) -> bool {
        self.t.cx.update(|window, _| window.is_fullscreen())
    }
    pub fn there(&mut self, id: &'static str) -> bool {
        self.t.cx.update(|window, _| window.try_find(id).is_some())
    }
    /// How many notes show.
    pub fn notes(&mut self) -> usize {
        self.t.cx.update(|window, cx| window.notifications(cx).len())
    }
    pub fn closes(&mut self) {
        self.until("the end", |s| !s.open);
        let said = self.said.clone();
        self.t.until("word of it", |_| said.borrow().iter().any(|s| matches!(s, Said::Closed { .. })));
    }
}

#[gpui_kit::test]
fn a_film_plays_and_escape_leaves_it(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    let film = w.film(1);
    assert_eq!(w.state().playing.unwrap().item.id, film.id);
    let page = w.t.page.clone();
    w.t.until("the time to run", |cx| page.read_with(cx, |p, _| p.position.at > 0.2));
    assert!(w.there("play") && w.there("seek"));
    // Nobody had to click on it first.
    w.t.cx.simulate_keystrokes("escape");
    w.closes();
    assert!(!w.there("play"));
}

#[gpui_kit::test]
fn a_click_pauses_unless_it_becomes_two(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.film(1);
    let middle = point(px(640.), px(300.));
    w.t.cx.simulate_click(middle, Modifiers::default());
    w.after(200);
    assert!(!w.state().paused);
    w.after(60);
    w.until("the pause", |s| s.paused);
    // Two: full screen, and the pause stays as it is.
    for double in [false, true] {
        w.ask(Ask::Mouse { button: MouseButton::Left, double, keys: Modifiers::default() });
    }
    assert!(w.full());
    w.after(600);
    std::thread::sleep(Duration::from_millis(150));
    assert!(w.state().paused);
}

#[gpui_kit::test]
fn escape_goes_back_one_step_at_a_time(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.film(1);
    w.t.cx.simulate_keystrokes("f");
    w.t.until("full screen", |cx| cx.update(|window, _| window.is_fullscreen()));
    w.t.cx.update(|window, cx| window.click("settings", cx));
    w.t.until("the menu", |cx| cx.update(|window, _| window.try_find("menu").is_some()));
    w.t.cx.simulate_keystrokes("escape");
    assert!(!w.there("menu") && w.full());
    w.t.cx.simulate_keystrokes("escape");
    w.t.until("the window again", |cx| cx.update(|window, _| !window.is_fullscreen()));
    assert!(w.state().open);
    w.t.cx.simulate_keystrokes("escape");
    w.closes();
}

#[gpui_kit::test]
fn backspace_leaves_at_once_and_takes_full_screen_along(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.film(1);
    w.ask(Ask::Fullscreen);
    assert!(w.full());
    w.t.cx.simulate_keystrokes("backspace");
    w.closes();
    assert!(!w.full());
    // A window that was full before the film stays so.
    w.t.cx.update(|window, _| window.toggle_fullscreen());
    w.film(2);
    w.ask(Ask::Stop);
    w.closes();
    assert!(w.full());
}

#[gpui_kit::test]
fn keys_reach_the_player(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.film(1);
    w.t.cx.simulate_keystrokes("space");
    w.until("the pause", |s| s.paused);
    w.t.cx.simulate_keystrokes("m");
    w.until("silence", |s| s.volume.muted);
    w.t.cx.simulate_keystrokes(">");
    w.until("more speed", |s| s.speed == 1.25);
}

fn down(w: &mut Watching, key: &'static str, is_held: bool) {
    w.t.cx.simulate_event(KeyDownEvent { keystroke: Keystroke::parse(key).unwrap(), is_held, prefer_character_input: false });
}

fn up(w: &mut Watching, key: &'static str) {
    w.t.cx.simulate_event(KeyUpEvent { keystroke: Keystroke::parse(key).unwrap() });
}

/// A key goes down and comes again five times. X11 says of none of them that it is a repeat, and may
/// let the key go in between.
fn hold(w: &mut Watching, key: &'static str, x11: bool) {
    for n in 0..6 {
        if x11 && n == 3 {
            up(w, key);
        }
        down(w, key, n > 0 && !x11);
    }
    up(w, key);
    w.after(40);
}

#[gpui_kit::test]
fn a_held_key_does_not_go_back_and_forth(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.film(1);
    for (x11, speed) in [(false, 1.25), (true, 1.5)] {
        w.t.page.update(w.t.cx, |p, _| p.repeats = Repeats::new(!x11));
        let (paused, full) = (w.state().paused, w.full());
        hold(&mut w, "space", x11);
        hold(&mut w, "f", x11);
        // (What comes after them is done after them.)
        w.t.cx.simulate_keystrokes(">");
        w.until("more speed", |s| s.speed == speed && s.paused != paused);
        w.t.until("the other size", |cx| cx.update(|window, _| window.is_fullscreen() != full));
        std::thread::sleep(Duration::from_millis(150));
        w.t.cx.run_until_parked();
        assert!(w.state().paused != paused && w.full() != full, "x11: {x11}");
        up(&mut w, ">");
        w.after(40);
    }
}

/// mpv repeats the user's own keys itself: it has to hear of all that X11 does with them.
#[gpui_kit::test]
fn a_held_key_of_mpv_goes_on(cx: &mut TestAppContext) {
    let desk = trial::desk(trial::settings());
    std::fs::write(desk.folder.join("mpv/input.conf"), "y add speed 0.25\n").unwrap();
    let mut w = watch_with(desk, cx);
    w.film(1);
    w.t.page.update(w.t.cx, |p, _| p.repeats = Repeats::new(false));
    // (It is not known at once which keys are mpv's.)
    for _ in 0..40 {
        down(&mut w, "y", false);
        up(&mut w, "y");
        w.after(40);
        std::thread::sleep(Duration::from_millis(50));
        if w.t.page.read_with(w.t.cx, |p, _| p.let_go.is_some()) {
            break;
        }
    }
    w.until("the first step", |s| s.speed > 1.);
    std::thread::sleep(Duration::from_millis(150));
    w.t.cx.run_until_parked();
    let speed = w.state().speed;
    for _ in 0..2 {
        down(&mut w, "y", false);
        up(&mut w, "y");
    }
    w.until("two steps", |s| s.speed == speed + 0.5);
    // Letting it go says nothing of another key, which is held by then.
    for x11 in [false, true] {
        w.t.page.update(w.t.cx, |p, _| p.repeats = Repeats::new(!x11));
        let (paused, speed) = (w.state().paused, w.state().speed);
        down(&mut w, "y", false);
        down(&mut w, "space", false);
        up(&mut w, "y");
        for _ in 0..3 {
            down(&mut w, "space", !x11);
        }
        up(&mut w, "space");
        w.until("another step", |s| s.speed > speed);
        std::thread::sleep(Duration::from_millis(150));
        w.t.cx.run_until_parked();
        assert!(w.state().paused != paused, "x11: {x11}");
        w.after(40);
    }
}

/// It opens a row of the menu, and does not choose from what that shows.
#[gpui_kit::test]
fn a_held_key_in_a_menu(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.film(1);
    for x11 in [false, true] {
        w.t.page.update(w.t.cx, |p, _| p.repeats = Repeats::new(!x11));
        w.t.cx.update(|window, cx| window.click("settings", cx));
        w.t.until("the menu", |cx| cx.update(|window, _| window.try_find("menu").is_some()));
        // (The first row has rows of its own.)
        w.t.cx.simulate_keystrokes("down");
        up(&mut w, "down");
        hold(&mut w, "enter", x11);
        assert!(w.there("menu") && w.there("menu-back"), "x11: {x11}");
        for _ in 0..2 {
            w.t.cx.simulate_keystrokes("escape");
            up(&mut w, "escape");
            w.after(40);
        }
        assert!(!w.there("menu"));
    }
}

/// The bars have keys of their own.
#[gpui_kit::test]
fn a_held_key_on_the_seek_bar(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.film(1);
    let (controls, asked) = (w.controls(), Rc::new(RefCell::new(Vec::new())));
    let heard = asked.clone();
    w.t.cx.update(|_, cx| cx.subscribe(&controls, move |_, ask: &Ask, _| heard.borrow_mut().push(ask.clone())).detach());
    for (repeats, x11, skips) in [(true, false, 6), (true, true, 6), (false, false, 1), (false, true, 1)] {
        w.t.page.update(w.t.cx, |p, _| {
            p.repeats = Repeats::new(!x11);
            p.settings.set("main", "enableInputRepeat", json!(repeats));
        });
        w.t.cx.update(|window, cx| controls.update(cx, |c, cx| {
            c.activity(cx);
            window.focus(&c.handle("seek", cx), cx);
        }));
        w.t.cx.run_until_parked();
        asked.borrow_mut().clear();
        hold(&mut w, "left", x11);
        hold(&mut w, "space", x11);
        let count = |which: fn(&Ask) -> bool| asked.borrow().iter().filter(|ask| which(ask)).count();
        let did = (count(|ask| matches!(ask, Ask::Skip(_))), count(|ask| matches!(ask, Ask::PlayPause)));
        assert_eq!(did, (skips, 1), "repeats: {repeats}, x11: {x11}");
    }
}

#[gpui_kit::test]
fn the_gears_menu_changes_things(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.film(1);
    w.t.cx.update(|window, cx| window.click("settings", cx));
    w.t.until("the menu", |cx| cx.update(|window, _| window.try_find("menu").is_some()));
    w.ask(Ask::Choose("speed/2".into()));
    w.until("the speed", |s| s.speed == 2.);
}

fn opens_the_gear(w: &mut Watching) {
    w.t.cx.update(|window, cx| window.click("settings", cx));
    w.t.until("the menu", |cx| cx.update(|window, _| window.try_find("menu").is_some()));
}

/// The menu is longer than a low window is high.
#[gpui_kit::test]
fn the_last_row_of_the_gears_menu_can_be_reached(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.film(1);
    for (wide, high) in [(960., 600.), (1280., 720.), (2560., 720.)] {
        w.t.cx.simulate_resize(size(px(wide), px(high)));
        w.t.cx.run_until_parked();
        let seen = |w: &mut Watching| {
            let (menu, row) = w.t.cx.update(|window, _| (window.find("menu").bounds(), window.within("menu").find("reset").bounds()));
            assert!(menu.top() >= px(0.) && menu.bottom() <= px(high), "{wide} × {high}: {menu:?}");
            row.bottom() <= menu.bottom()
        };
        opens_the_gear(&mut w);
        for id in ["device", "audiodelay", "night", "voices"] {
            assert!(w.there(id), "{id}");
        }
        assert!(!seen(&mut w), "{wide} × {high}");
        w.t.wheel_to("menu", "reset");
        w.t.cx.simulate_keystrokes("escape");
        up(&mut w, "escape");
        opens_the_gear(&mut w);
        assert!(!seen(&mut w));
        for _ in 0..30 {
            w.t.cx.simulate_keystrokes("down");
            up(&mut w, "down");
        }
        assert!(seen(&mut w) && w.t.cx.update(|window, _| window.within("menu").find("reset").selected()) == Some(true));
        w.t.cx.simulate_keystrokes("escape");
        up(&mut w, "escape");
        w.after(40);
    }
}

/// "A little later" again and again, by the pointer and by key: the menu stays, and says what holds.
#[gpui_kit::test]
fn the_sound_is_moved_step_by_step(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.film(1);
    opens_the_gear(&mut w);
    w.t.wheel_to("menu", "audiodelay");
    w.t.cx.update(|window, cx| window.click("audiodelay", cx));
    w.t.cx.run_until_parked();
    let later = |w: &mut Watching| w.t.cx.update(|window, _| window.find("audiodelay/later").bounds());
    let (row, chosen) = (later(&mut w), |cx: &mut gpui_kit::VisualTestContext, ms: i32| cx.update(|window, _| window.try_find(SharedString::from(format!("audiodelay/{ms}"))).is_some()));
    // (What came under the pointer waits until it moves.)
    w.t.cx.simulate_mouse_move(row.center() + point(px(20.), px(0.)), None, Modifiers::default());
    for ms in [10, 20, 30] {
        w.t.cx.simulate_click(row.center(), Modifiers::default());
        w.t.until("the step", |cx| chosen(cx, ms));
        assert_eq!(later(&mut w), row, "{ms} ms");
    }
    for ms in [40, 50] {
        w.t.cx.simulate_keystrokes("enter");
        up(&mut w, "enter");
        w.after(40);
        w.t.until("the step", |cx| chosen(cx, ms) && !chosen(cx, ms - 10));
    }
    // The look of the controls is among the fresh rows, too.
    assert!(w.controls().read_with(w.t.cx, |c, _| c.menu_ids()).iter().any(|id| id == "look/minimal"));
    w.t.cx.update(|window, cx| window.click("audiodelay/-50", cx));
    w.t.cx.run_until_parked();
    assert!(!w.there("menu"));
}

#[gpui_kit::test]
fn tracks_are_chosen_in_their_panel(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.film(1);
    w.until("the tracks", |s| s.tracks.audio.len() == 2);
    w.t.cx.update(|window, cx| window.click("tracks", cx));
    assert!(w.controls().read_with(w.t.cx, |c, _| c.has_menu()));
    w.ask(Ask::Choose("panel:audio/2".into()));
    w.until("the other sound", |s| s.tracks.audio[1].chosen);
}

#[gpui_kit::test]
fn the_wheel_turns_the_volume(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.film(1);
    let before = w.state().volume.percent;
    let down = ScrollDelta::Lines(point(0., -3.));
    w.t.cx.simulate_event(ScrollEvent { position: point(px(640.), px(300.)), delta: down, ..Default::default() });
    w.until("less", |s| s.volume.percent < before);
}

/// Nothing is drawn anew for a time that nobody sees.
#[gpui_kit::test]
fn hidden_controls_rest(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.film(1);
    w.after(3100);
    let (controls, told) = (w.controls(), Rc::new(RefCell::new(0)));
    assert!(!controls.read_with(w.t.cx, |c, _| c.shown()));
    let count = told.clone();
    w.t.cx.update(|_, cx| cx.observe(&controls, move |_, _| *count.borrow_mut() += 1).detach());
    let (page, from) = (w.t.page.clone(), w.t.page.read_with(w.t.cx, |p, _| p.position.at));
    w.t.until("time to pass", |cx| page.read_with(cx, |p, _| p.position.at > from + 0.6));
    assert_eq!(*told.borrow(), 0);
    // And they are right when they come.
    w.t.cx.simulate_keystrokes("enter");
    w.t.until("the controls", |cx| cx.update(|window, _| window.try_find("time").is_some()));
    let (at, shown) = page.read_with(w.t.cx, |p, cx| (p.position.time.clone(), p.controls.read(cx).osd.position.clone()));
    assert_eq!(shown, at);
}

#[gpui_kit::test]
fn a_dropped_file_becomes_the_subtitles(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.film(1);
    w.until("the tracks", |s| !s.tracks.subtitles.is_empty());
    let file = std::env::current_exe().unwrap().with_file_name("dropped here.srt");
    std::fs::write(&file, "1\n00:00:00,000 --> 00:00:30,000\nHello\n").unwrap();
    let position = point(px(640.), px(300.));
    w.t.cx.simulate_event(FileDropEvent::Entered { position, paths: ExternalPaths(vec![file.clone()].into()) });
    w.t.cx.simulate_event(FileDropEvent::Pending { position });
    assert!(w.there("drop"));
    w.t.cx.simulate_event(FileDropEvent::Submit { position });
    w.until("the subtitles", |s| s.tracks.subtitles.iter().any(|t| t.chosen && t.detail == "dropped here.srt"));
    assert!(!w.there("drop"));
    _ = std::fs::remove_file(file);
}

#[test]
fn only_subtitles_can_be_dropped() {
    let files = |names: &[&str]| dropped(&names.iter().map(PathBuf::from).collect::<Vec<_>>()).usable;
    assert!(files(&["a.srt"]) && files(&["b.jpg", "a.ass"]));
    assert!(!files(&["b.jpg"]) && !files(&[]));
}

/// The panel is what everybody gets first; the gear changes it at once, and it stays.
#[gpui_kit::test]
fn the_look_is_changed_in_the_gears_menu(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.film(1);
    let material = |w: &mut Watching| w.controls().read_with(w.t.cx, |c, _| c.style.material);
    assert!(material(&mut w));
    w.t.cx.update(|window, cx| window.click("settings", cx));
    w.t.until("the row", |cx| cx.update(|window, _| window.try_find("look").is_some()));
    w.t.cx.update(|window, cx| window.click("look", cx));
    w.t.cx.run_until_parked();
    w.after(500);
    w.t.cx.update(|window, cx| window.click("look/minimal", cx));
    w.t.cx.run_until_parked();
    assert!(!material(&mut w));
    // The next film has it too.
    w.ask(Ask::Stop);
    w.closes();
    w.film(2);
    assert!(!material(&mut w));
    w.ask(Ask::Choose("look/material".into()));
    assert!(material(&mut w));
}

#[gpui_kit::test]
fn the_panel_takes_the_colours_of_the_video(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.t.page.read_with(w.t.cx, |page, _| page.app.set_color_style(ColorStyle::Faithful));
    let plain = w.controls().read_with(w.t.cx, |c, _| c.style);
    let film = BaseItemDto { backdrop_image_tags: Some(vec!["behind".into()]), ..trial::film(&w.fake, 1, 60) };
    w.play(film);
    let controls = w.controls();
    w.t.until("the colours", |cx| controls.read_with(cx, |c, _| c.style.material && c.style.accent != plain.accent));
}

// ------------------------------------------------------------- pictures over the seek bar

/// A minute with ten small pictures a second, a hundred to a sheet.
fn with_sheets(w: &Watching, answer: Answer) -> BaseItemDto {
    let film = trial::film(&w.fake, 1, 60);
    let id = film.id.clone().unwrap();
    w.fake.rule(Rule { path: format!("/Videos/{id}/Trickplay/"), answer, ..Default::default() });
    let info = json!({ "Width": 320, "Height": 180, "TileWidth": 10, "TileHeight": 10, "ThumbnailCount": 600, "Interval": 100, "Bandwidth": 1 });
    BaseItemDto { trickplay: serde_json::from_value(json!({ &id: { "320": info } })).unwrap(), ..film }
}

fn sheets_asked(fake: &Fake) -> usize {
    fake.seen().iter().filter(|s| s.path.contains("/Trickplay/")).count()
}

#[test]
fn a_sheet_is_asked_for_once() {
    let now = Instant::now();
    assert!(asks("a", None, None, now));
    assert!(!asks("a", Some("a"), None, now), "it is on its way");
    assert!(asks("b", Some("a"), None, now));
    assert!(!asks("a", None, Some(now), now + AGAIN / 2), "it failed just now");
    assert!(asks("a", None, Some(now), now + AGAIN));
}

#[gpui_kit::test]
fn small_pictures_come_while_the_pointer_moves(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    let mut sheet = std::io::Cursor::new(Vec::new());
    image::RgbImage::new(3200, 1800).write_to(&mut sheet, image::ImageFormat::Png).unwrap();
    let film = with_sheets(&w, Answer::Bytes(sheet.into_inner()));
    w.play(film);
    let (page, steps) = (w.t.page.clone(), Cell::new(0));
    // Each sheet is a sixth of the bar. The first one again is there at once.
    for (from, asked) in [(0., 1), (0.2, 2), (0., 2)] {
        w.t.until("the picture", |cx| {
            steps.set(steps.get() + 1);
            let at = from + 0.001 * (steps.get() % 100) as f32;
            page.update(cx, |p, cx| p.look(Some(at), cx));
            page.read_with(cx, |p, _| p.here.sheet.is_some())
        });
        assert_eq!(sheets_asked(&w.fake), asked);
    }
}

#[gpui_kit::test]
fn a_missing_sheet_is_not_asked_for_with_every_step(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    let film = with_sheets(&w, Answer::Status(404));
    let moves = |w: &mut Watching| {
        for step in 0..20 {
            w.ask(Ask::Look(Some(0.001 * step as f32)));
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    w.play(film.clone());
    moves(&mut w);
    assert_eq!(sheets_asked(&w.fake), 1);
    // Whoever starts the film again wants to know it anew.
    w.ask(Ask::Stop);
    w.closes();
    w.play(film);
    moves(&mut w);
    assert_eq!(sheets_asked(&w.fake), 2);
}
