//! A Japanese track in the page.

use essefin_engine::japanese::layout::RunKind;
use essefin_engine::japanese::shown::Readings;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{TestAppContext, px};

use super::tests::{Watching, watch};
use crate::player::Ask;
use crate::player::mini::Does;

impl Watching<'_> {
    fn with_lines(&mut self, name: &str) {
        self.film(1);
        self.until("the tracks", |s| !s.tracks.subtitles.is_empty());
        let file = std::env::current_exe().unwrap().with_file_name(name);
        std::fs::write(&file, "1\n00:00:00,000 --> 00:00:59,000\n始(はじめ)だな\n").unwrap();
        self.t.page.read_with(self.t.cx, |p, _| p.player.add_subtitles(vec![file.clone()]));
        self.until_reads("the line", "はじめ");
        _ = std::fs::remove_file(file);
    }
    fn reads(&mut self, kind: RunKind) -> String {
        self.t.page.read_with(self.t.cx, |p, cx| p.lines.read(cx).reads(kind).concat())
    }
    fn until_reads(&mut self, what: &str, ruby: &str) {
        let page = self.t.page.clone();
        self.t.until(what, |cx| page.read_with(cx, |p, cx| p.lines.read(cx).reads(RunKind::Ruby).concat() == ruby));
    }
    fn lower_edge(&mut self) -> f32 {
        self.t.page.read_with(self.t.cx, |p, cx| p.lines.read(cx).blocks().first().map_or(0., |b| b.y + b.laid.height))
    }
}

#[gpui_kit::test]
fn a_japanese_line_has_its_readings(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.with_lines("page.ja.srt");
    assert_eq!(w.reads(RunKind::Base), "始だな");
    // It stands over the controls.
    w.ask(Ask::Active);
    let page = w.t.page.clone();
    w.t.cx.update(|_, cx| page.update(cx, |p, cx| p.controls.update(cx, |c, cx| c.activity(cx))));
    let bar = w.t.cx.update(|window, _| window.find("seek").bounds().top());
    w.t.until("it to give way", |cx| page.read_with(cx, |p, cx| p.lines.read(cx).blocks().iter().all(|b| px(b.y + b.laid.height) < bar)));
    assert!(w.lower_edge() > 300.);
}

#[gpui_kit::test]
fn the_panel_and_the_key_choose_the_readings(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.with_lines("panel.ja.srt");
    w.ask(Ask::Choose("panel:furigana/off".into()));
    w.until("no readings", |s| s.furigana == Some(Readings::Off));
    w.until_reads("them to go", "");
    assert_eq!(w.reads(RunKind::Base), "始だな");
    w.t.cx.simulate_keystrokes("shift-f");
    w.until("all of them", |s| s.furigana == Some(Readings::All));
    w.until_reads("them to come", "はじめ");
}

/// There mpv draws the line.
#[gpui_kit::test]
fn the_small_player_has_plain_lines(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.with_lines("small.ja.srt");
    w.shrinks();
    w.until_reads("it to go", "");
    assert_eq!(w.reads(RunKind::Base), "");
    w.does(Does::Full);
    w.until_reads("it to come back", "はじめ");
}
