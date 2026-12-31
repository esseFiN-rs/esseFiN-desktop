//! The page with a real mpv that shows and sounds nothing, and films of the pretend server.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use essefin_engine::settings::ColorStyle;
use essefin_engine::api::models::BaseItemDto;
use essefin_engine::jellyfin::start::Start;
use essefin_engine::settings::desktop::DesktopSettings;
use essefin_engine::video::player::PlayerState;
use fake_server::Fake;
use gpui_kit::component::WindowExt as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, ExternalPaths, FileDropEvent, Modifiers, MouseButton, ScrollDelta, ScrollEvent, TestAppContext, point, px};

use super::{PlayerPage, Said, dropped};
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

#[gpui_kit::test]
fn the_gears_menu_changes_things(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.film(1);
    w.t.cx.update(|window, cx| window.click("settings", cx));
    w.t.until("the menu", |cx| cx.update(|window, _| window.try_find("menu").is_some()));
    w.ask(Ask::Choose("speed/2".into()));
    w.until("the speed", |s| s.speed == 2.);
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
