//! Subtitles in the page: files that are added, and their times.

use std::path::PathBuf;
use std::time::Duration;

use essefin_engine::video::player::PlayerEvent;
use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt as _;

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
