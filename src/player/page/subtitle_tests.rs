//! Subtitles in the page: files that are added, and their times.

use std::path::PathBuf;
use std::time::Duration;

use essefin_engine::video::player::{FinderMark, FinderState, FinderView, PlayerEvent};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Focusable as _, TestAppContext};

use super::tests::{Watching, watch};
use crate::player::Ask;

/// A file with one long line, for one test alone.
pub fn file(name: &str) -> PathBuf {
    let file = std::env::current_exe().unwrap().with_file_name(name);
    std::fs::write(&file, "1\n00:00:00,000 --> 00:00:30,000\nHello\n").unwrap();
    file
}

impl Watching<'_> {
    /// Its times can be changed.
    fn with_a_file(&mut self, name: &str) {
        self.film(1);
        self.until("the tracks", |s| !s.tracks.subtitles.is_empty());
        let file = file(name);
        self.t.page.read_with(self.t.cx, |p, _| p.player.add_subtitles(vec![file.clone()]));
        self.until("the file", |s| s.delay.possible);
        _ = std::fs::remove_file(file);
    }
    fn heard(&mut self, event: PlayerEvent) {
        let page = self.t.page.clone();
        self.t.cx.update(|window, cx| page.update(cx, |p, cx| p.heard(event, window, cx)));
        self.t.cx.run_until_parked();
    }
}

#[gpui_kit::test]
fn the_subtitles_are_moved_by_hand(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.with_a_file("by hand.srt");
    w.t.cx.simulate_keystrokes("h");
    w.until("a tenth", |s| s.delay.open && (s.delay.secs - 0.1).abs() < 0.001);
    assert!(w.there("shift"));
    w.ask(Ask::Shift(2.5));
    w.until("more", |s| (s.delay.secs - 2.5).abs() < 0.001);
    // What is typed there is no key of the player's.
    w.t.cx.update(|window, cx| window.click("shift-text", cx));
    w.t.cx.simulate_keystrokes("ctrl-a");
    w.t.cx.simulate_input("m1");
    w.t.cx.simulate_keystrokes("space k");
    w.after(300);
    std::thread::sleep(Duration::from_millis(150));
    let s = w.state();
    assert!(!s.volume.muted && !s.paused && s.delay.secs == 2.5);
    // Escape closes it, and only it; the keys are the player's again.
    w.t.cx.simulate_keystrokes("escape");
    w.until("it to go", |s| !s.delay.open);
    assert!(!w.there("shift") && w.state().open);
    w.t.cx.simulate_keystrokes("m");
    w.until("silence", |s| s.volume.muted);
    w.t.cx.simulate_keystrokes("escape");
    w.closes();
}

#[gpui_kit::test]
fn the_rows_for_the_timing_do_what_they_say(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.with_a_file("rows.srt");
    w.t.cx.update(|window, cx| window.click("tracks", cx));
    w.t.cx.run_until_parked();
    let told = |w: &mut Watching| w.t.page.read_with(w.t.cx, |p, _| p.told.timing);
    assert!(!told(&mut w));
    w.t.cx.update(|window, cx| window.click("panel:timing", cx));
    w.after(50);
    assert!(told(&mut w), "how a match ends is said there");
    w.ask(Ask::Choose("panel:timing/later".into()));
    w.until("a tenth", |s| (s.delay.secs - 0.1).abs() < 0.001);
    w.ask(Ask::Choose("panel:timing/original".into()));
    w.until("nothing", |s| s.delay.secs == 0.);
    // By hand: the panel makes room for the other one.
    w.ask(Ask::Choose("panel:timing/by-hand".into()));
    w.until("the slider", |s| s.delay.open);
    assert!(w.there("shift") && !w.there("tracks-panel"));
}

/// The list stays open: one presses several times, and sees what comes of it.
#[gpui_kit::test]
fn size_and_height_are_chosen_in_the_panel(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.with_a_file("size.srt");
    w.t.cx.update(|window, cx| window.click("tracks", cx));
    w.t.cx.run_until_parked();
    w.t.cx.update(|window, cx| window.click("panel:size", cx));
    w.after(50);
    assert!(w.there("panel:size/larger"));
    assert!(!w.t.page.read_with(w.t.cx, |p, _| p.told.timing), "that is for the other list");
    w.t.cx.simulate_keystrokes("down down enter enter down enter");
    w.until("larger and higher", |s| s.subtitle_size.value == "120%, 2% higher");
    assert!(w.there("panel:size/larger"));
    w.t.cx.simulate_keystrokes("end enter");
    w.until("as it was", |s| s.subtitle_size.value == "Normal");
    // What does nothing now does nothing.
    let lower = w.state().subtitle_size.rows.iter().find(|r| r.id == "lower").map(|r| r.disabled);
    assert_eq!(lower, Some(true));
    w.ask(Ask::Choose("panel:size/lower".into()));
    w.after(50);
    assert_eq!(w.state().subtitle_size.value, "Normal");
}

/// The player moved them by itself, and that can be taken back, for a while.
#[gpui_kit::test]
fn what_was_moved_can_be_undone(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.film(1);
    let moved = PlayerEvent::SubtitlesMoved { text: "Subtitles moved by +2 s".into(), undo: "Undo".into(), for_time: Duration::from_secs(8) };
    let forgotten = PlayerEvent::Forgotten { text: "Forgotten.".into(), undo: "Undo".into(), for_time: Duration::from_secs(8) };
    for event in [moved, forgotten] {
        w.heard(event.clone());
        assert_eq!((w.notes(), w.there("undo")), (1, true));
        w.t.cx.update(|window, cx| window.click("undo", cx));
        w.after(1000);
        assert_eq!(w.notes(), 0);
        w.heard(event);
        w.after(7000);
        assert_eq!(w.notes(), 1);
        w.after(1000);
        w.after(1000);
        assert_eq!(w.notes(), 0);
    }
}

/// The pages have their colours again, also when the player goes while something is typed over it.
#[gpui_kit::test]
fn it_leaves_nothing_behind(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    let caret = |w: &mut Watching| w.t.cx.update(|_, cx| cx.theme().caret);
    let before = caret(&mut w);
    w.with_a_file("behind.srt");
    w.ask(Ask::Choose("panel:timing/by-hand".into()));
    w.until("the slider", |s| s.delay.open);
    assert_ne!(caret(&mut w), before);
    w.ask(Ask::Stop);
    w.closes();
    w.after(0);
    assert_eq!(caret(&mut w), before);
}

impl Watching<'_> {
    fn finds(&mut self, what: &str, is_so: impl Fn(&FinderState) -> bool) -> FinderState {
        let controls = self.controls();
        let state = |cx: &gpui_kit::App| controls.read(cx).finder_view().read(cx).state.clone();
        self.t.until(what, |cx| cx.read(|cx| is_so(&state(cx))));
        self.t.cx.read(state)
    }
}

/// The pretend server has subtitles for this one.
const KNOWN: u32 = 301;

#[gpui_kit::test]
fn a_subtitle_is_found_and_taken(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.film(KNOWN);
    // From the panel, which makes room.
    w.t.cx.update(|window, cx| window.click("tracks", cx));
    w.t.cx.run_until_parked();
    w.ask(Ask::Choose("panel:find".into()));
    w.finds("results", |f| f.rows.len() == 3);
    assert!(w.there("finder") && !w.there("tracks-panel"));
    // Choosing keeps it open.
    w.t.cx.simulate_keystrokes("down down enter");
    let found = w.finds("the file", |f| f.rows.iter().any(|r| r.id == "s:0" && r.state == FinderMark::On));
    assert!(found.open);
    w.until("the track", |s| s.tracks.subtitles_on());
    // The menu of what was added.
    w.t.cx.simulate_keystrokes("end right enter");
    w.t.until("its menu", |cx| cx.update(|window, _| window.try_find("finder-menu").is_some()));
    w.t.cx.simulate_keystrokes("up enter");
    w.finds("one less", |f| !f.rows.iter().any(|r| r.more));
    // Keys that are not its own are the player's.
    w.t.cx.simulate_keystrokes("m");
    w.until("silence", |s| s.volume.muted);
    w.t.cx.simulate_keystrokes("u");
    w.finds("it to go", |f| !f.open);
    assert!(!w.there("finder") && w.state().open);
}

#[gpui_kit::test]
fn the_finder_closes_step_by_step(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.film(KNOWN);
    w.t.cx.simulate_keystrokes("f u");
    w.finds("results", |f| f.rows.len() == 3);
    w.t.cx.simulate_keystrokes("down enter");
    w.finds("the languages", |f| f.view == FinderView::Language && f.rows.len() == 3);
    // What is typed there is no key of the player's.
    w.t.cx.update(|window, cx| window.click("finder-text", cx));
    w.t.cx.simulate_input("fm");
    w.finds("nothing", |f| f.rows.is_empty());
    assert!(!w.state().volume.muted && w.full());
    w.t.cx.simulate_keystrokes("escape");
    w.t.cx.simulate_keystrokes("escape");
    w.finds("the results", |f| f.view == FinderView::Results);
    // Also with the keys on the picture, and before full screen ends.
    let focus = w.controls();
    w.t.cx.update(|window, cx| window.focus(&focus.focus_handle(cx), cx));
    w.t.cx.simulate_keystrokes("escape");
    w.finds("it to go", |f| !f.open);
    assert!(w.full() && w.state().open);
    // The small window has no place for it.
    w.t.cx.simulate_keystrokes("u");
    w.finds("results", |f| f.rows.len() == 3);
    w.ask(Ask::Mini);
    w.finds("it to go", |f| !f.open);
}
