use std::sync::Arc;

use essefin_engine::video::player::{FinderMark, FinderQuestion, FinderRow, FinderState, FinderView};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, MouseButton, ScrollDelta, ScrollEvent, TestAppContext, point, px};

use super::super::menu::Row;
use super::super::offers::Skip;
use super::super::osd::{Ask, Osd};
use super::super::repeats::Repeats;
use super::super::seen::{Seen, open, osd};
use super::super::style::Style;
use super::Press;
use crate::look::material::on_video;

fn row(id: &str, group: &str, title: &str, detail: &str) -> FinderRow {
    FinderRow { id: id.into(), group: group.into(), title: title.into(), detail: detail.into(), ..Default::default() }
}

fn results() -> FinderState {
    FinderState {
        open: true,
        heading: "Find subtitles".into(),
        item_line: "Halls · S1:E4".into(),
        tabs: vec!["Jellyfin"],
        rows: vec![
            FinderRow { opens: true, ..row("change", "", "English", "Change language") },
            FinderRow { badge: "Perfect match".into(), ..row("s:0", "Open", "Halls.S01E04.srt", "SRT · 1,204 downloads") },
            FinderRow { state: FinderMark::Busy, ..row("s:1", "Open", "Halls.S01E04.other.srt", "SRT") },
            FinderRow { state: FinderMark::On, more: true, ..row("own:7", "Added here", "mine.ass", "ASS · file") },
        ],
        ..Default::default()
    }
}

fn languages() -> FinderState {
    let rows = ["English", "French", "Japanese"].map(|name| row(&format!("l:{name}"), "", name, "")).to_vec();
    FinderState { view: FinderView::Language, heading: "Language".into(), deeper: true, filter: Some(String::new()), rows, ..results() }
}

impl Seen<'_> {
    fn finds(&mut self, state: FinderState) {
        self.tell(|c, cx| c.show_finder(state, cx));
        self.after(0);
    }
    fn wants(&self) -> Vec<Press> {
        self.asked().into_iter().filter_map(|a| if let Ask::Finder(press) = a { Some(press) } else { None }).collect()
    }
    fn edges(&mut self, id: &'static str) -> [f32; 4] {
        let b = self.place(id).unwrap_or_else(|| panic!("no {id}"));
        [b.left(), b.top(), b.right(), b.bottom()].map(f32::from)
    }
    fn marked(&mut self) -> Option<String> {
        let ids: Vec<_> = ["change", "s:0", "s:1", "own:7", "l:English", "l:French", "l:Japanese"].iter().map(|id| format!("finder:{id}")).collect();
        self.lit(&ids)
    }
    fn finder_has_keys(&mut self) -> bool {
        let page = self.t.page.clone();
        self.t.cx.update(|window, cx| page.read(cx).finder_view().read(cx).has_keys(window, cx))
    }
}

fn choose(id: &str) -> Press {
    Press::Choose(id.into())
}

#[gpui_kit::test]
fn it_is_a_drawer_at_the_right_and_a_sheet_in_a_narrow_window(cx: &mut TestAppContext) {
    let mut s = open(cx, osd(), 1280., 720.);
    assert!(s.place("finder").is_none());
    s.finds(results());
    assert_eq!(s.edges("finder"), [896., 64., 1280., 638.]);
    s.resize(1000., 700.);
    assert_eq!(s.edges("finder")[0], 660., "never under 340");
    s.resize(2560., 1440.);
    assert_eq!(s.edges("finder")[0], 1856., "440 at most, and as large as the controls");
    s.resize(690., 500.);
    assert_eq!(s.edges("finder"), [0., 200., 690., 500.]);
    s.finds(FinderState::default());
    assert!(s.place("finder").is_none());
}

/// Material's panels float.
#[gpui_kit::test]
fn in_material_it_keeps_away_from_the_edge(cx: &mut TestAppContext) {
    let mut s = open(cx, osd(), 1280., 720.);
    s.tell(|c, cx| c.dress(Style::material(&on_video(0x4060a0, Default::default())), cx));
    s.finds(results());
    let [left, _, right, bottom] = s.edges("finder");
    assert_eq!((left, right), (880., 1264.));
    let controls = s.place("controls").unwrap();
    assert!(px(bottom) < controls.top(), "{bottom} {controls:?}");
}

#[gpui_kit::test]
fn its_rows_say_what_they_are(cx: &mut TestAppContext) {
    let mut s = open(cx, osd(), 1280., 720.);
    s.finds(results());
    assert_eq!(s.name("finder"), "Find subtitles");
    assert_eq!(s.name("finder:change"), "English, Change language");
    assert_eq!(s.name("finder:s:0"), "Halls.S01E04.srt, SRT · 1,204 downloads, Perfect match");
    assert!(s.on("finder:own:7") && !s.on("finder:s:0"));
    assert!(s.place("finder-busy:s:1").is_some() && s.place("finder-busy:s:0").is_none());
    assert!(s.place("finder-more:own:7").is_some() && s.place("finder-more:s:0").is_none());
    // Each group has its name once.
    assert!(s.place("finder-group:1").is_some() && s.place("finder-group:3").is_some());
    assert!(s.place("finder-group:0").is_none() && s.place("finder-group:2").is_none());
    let rows = ["finder:change", "finder:s:0", "finder:s:1", "finder:own:7"].map(|id| s.edges(id));
    assert!(rows.iter().all(|[_, top, _, bottom]| bottom - top >= 44.));
    assert!(rows.windows(2).all(|two| two[0][3] <= two[1][1]));
}

#[gpui_kit::test]
fn the_pointer_chooses(cx: &mut TestAppContext) {
    let mut s = open(cx, osd(), 1280., 720.);
    s.finds(results());
    s.press("finder:s:0");
    assert_eq!(s.wants(), [choose("s:0")]);
    s.press("finder-close");
    assert_eq!(s.wants(), [Press::Close]);
    assert!(s.place("finder-back").is_none());
    s.finds(languages());
    s.press("finder-back");
    assert_eq!(s.wants(), [Press::Back]);
    // Neither a click beside the rows nor the wheel is meant for the video.
    let at = s.edges("finder");
    let at = point(px(at[0] + 200.), px(at[3] - 20.));
    s.t.cx.simulate_click(at, Modifiers::default());
    s.t.cx.simulate_event(ScrollEvent { position: at, delta: ScrollDelta::Pixels(point(px(0.), px(-80.))), ..Default::default() });
    assert!(s.asked().is_empty());
}

#[gpui_kit::test]
fn the_keys_walk_through_all_of_it(cx: &mut TestAppContext) {
    let mut s = open(cx, osd(), 1280., 720.);
    s.finds(results());
    assert!(s.finder_has_keys());
    assert_eq!(s.marked(), None);
    // The first one shows where they are.
    s.keys("down");
    assert_eq!(s.marked().as_deref(), Some("finder:change"));
    s.keys("down enter");
    assert_eq!((s.marked().as_deref(), s.wants()), (Some("finder:s:0"), vec![choose("s:0")]));
    s.keys("pagedown space");
    assert_eq!(s.wants(), [choose("own:7")]);
    s.keys("home");
    assert_eq!(s.marked().as_deref(), Some("finder:change"));
    // Over the rows is only what closes it.
    s.keys("up");
    assert_eq!(s.marked(), None);
    s.keys("enter");
    assert_eq!(s.wants(), [Press::Close]);
    s.keys("end");
    assert_eq!(s.marked().as_deref(), Some("finder:own:7"));
    for key in ["escape", "backspace"] {
        s.keys(key);
        assert_eq!(s.wants(), [Press::Back]);
    }
}

/// What it has no use for is the player's.
#[gpui_kit::test]
fn other_keys_are_not_its_own(cx: &mut TestAppContext) {
    let mut s = open(cx, osd(), 1280., 720.);
    s.finds(results());
    s.keys("m space enter left");
    assert!(s.asked().is_empty(), "no row has them yet");
    let page = s.t.page.clone();
    assert!(!s.t.cx.update(|window, cx| page.read(cx).types(window, cx)));
}

#[gpui_kit::test]
fn a_field_filters(cx: &mut TestAppContext) {
    let mut s = open(cx, osd(), 1280., 720.);
    s.finds(results());
    assert!(s.place("finder-text").is_none());
    s.finds(languages());
    let page = s.t.page.clone();
    let types = |s: &mut Seen| s.t.cx.update(|window, cx| page.read(cx).types(window, cx));
    assert!(!types(&mut s));
    s.press("finder-text");
    assert!(types(&mut s));
    s.t.cx.simulate_input("fr");
    assert_eq!(s.wants(), [Press::Filter("f".into()), Press::Filter("fr".into())]);
    let typed = |s: &mut Seen| s.t.cx.update(|window, _| window.find("finder-text").value().unwrap_or_default().to_owned());
    // The answer to the first letter comes late, and takes nothing away.
    s.finds(FinderState { filter: Some("f".into()), ..languages() });
    assert_eq!(typed(&mut s), "fr");
    s.finds(FinderState { filter: Some("fr".into()), rows: languages().rows[1..2].to_vec(), ..languages() });
    assert_eq!(typed(&mut s), "fr");
    // Down and Enter go on to the rows, Escape gives the keys back.
    s.keys("down");
    assert!(!types(&mut s) && s.finder_has_keys());
    assert_eq!(s.marked().as_deref(), Some("finder:l:French"));
    s.keys("up");
    assert!(types(&mut s));
    s.keys("enter");
    assert_eq!(s.marked().as_deref(), Some("finder:l:French"));
    s.keys("up escape");
    assert!(!types(&mut s) && s.finder_has_keys() && s.wants().is_empty());
    // Another list begins with nothing in it.
    s.finds(results());
    s.finds(languages());
    assert_eq!(typed(&mut s), "");
}

/// The rows are others: with the keys the first one is meant again.
#[gpui_kit::test]
fn another_list_begins_at_its_top(cx: &mut TestAppContext) {
    let mut s = open(cx, osd(), 1280., 720.);
    s.finds(results());
    s.press("finder:change");
    s.finds(languages());
    assert_eq!(s.marked(), None);
    s.keys("down down down");
    assert_eq!(s.marked().as_deref(), Some("finder:l:Japanese"));
    s.finds(results());
    assert_eq!(s.marked().as_deref(), Some("finder:change"));
}

#[gpui_kit::test]
fn a_file_has_a_menu(cx: &mut TestAppContext) {
    let mut s = open(cx, osd(), 1280., 720.);
    s.finds(results());
    let rows = || ["save:7", "remove:7"].map(|id| Row { id: id.into(), name: id.into(), icon: "delete", ..Default::default() }).to_vec();
    let more = |s: &mut Seen| {
        assert_eq!(s.wants(), [Press::More("own:7".into())]);
        s.tell(|c, cx| c.finder_view().update(cx, |finder, cx| finder.show_more("own:7".into(), rows(), cx)));
        s.after(0);
    };
    s.press("finder-more:own:7");
    more(&mut s);
    let (menu, own, all) = (s.edges("finder-menu"), s.edges("finder:own:7"), s.edges("finder"));
    assert!(menu[1] >= own[3] - 1. && menu[2] <= all[2] && menu[3] <= all[3], "{menu:?} under {own:?}, in {all:?}");
    s.press("finder-do:remove:7");
    assert_eq!(s.wants(), [choose("remove:7")]);
    assert!(s.place("finder-menu").is_none());
    // The right button on its row, and Escape closes the menu alone.
    let at = s.at("finder:own:7", 0.3);
    s.t.cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    s.t.cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    more(&mut s);
    s.keys("escape");
    assert!(s.place("finder-menu").is_none() && s.wants().is_empty());
    // With the keys: the dots stand at the end of the row.
    s.keys("end right enter");
    more(&mut s);
    s.keys("down enter");
    assert_eq!(s.wants(), [choose("remove:7")]);
    s.keys("end shift-f10");
    more(&mut s);
    s.keys("enter");
    assert_eq!(s.wants(), [choose("save:7")]);
    // A menu that comes too late is for nobody.
    s.finds(languages());
    s.tell(|c, cx| c.finder_view().update(cx, |finder, cx| finder.show_more("own:7".into(), rows(), cx)));
    assert!(s.place("finder-menu").is_none());
}

#[gpui_kit::test]
fn what_went_wrong_can_be_tried_again(cx: &mut TestAppContext) {
    let mut s = open(cx, osd(), 1280., 720.);
    let state = FinderState { message: Some("The server did not answer.".into()), action: Some("Try again".into()), rows: Vec::new(), ..results() };
    s.finds(state.clone());
    assert_eq!(s.name("finder-message"), "The server did not answer.");
    s.press("finder-action");
    assert_eq!(s.wants(), [Press::Retry]);
    s.keys("down enter");
    assert_eq!(s.wants(), [Press::Retry]);
    // Nothing found: words alone.
    s.finds(FinderState { action: None, ..state });
    assert!(s.place("finder-action").is_none());
}

#[gpui_kit::test]
fn it_asks_before_it_saves(cx: &mut TestAppContext) {
    let mut s = open(cx, osd(), 1280., 720.);
    let question = FinderQuestion { title: "Save these subtitles?".into(), text: "Everyone will see them.".into(), yes: "Save".into(), no: "Cancel".into() };
    let asks = FinderState { question: Some(Arc::new(question)), ..results() };
    s.finds(asks.clone());
    assert_eq!(s.name("finder-question"), "Save these subtitles?");
    s.press("finder-yes");
    s.press("finder-no");
    assert_eq!(s.wants(), [Press::Answer(true), Press::Answer(false)]);
    s.keys("enter escape");
    assert_eq!(s.wants(), [Press::Answer(true), Press::Answer(false)]);
    s.keys("left enter right enter");
    assert_eq!(s.wants(), [Press::Answer(false), Press::Answer(true)]);
    // Nothing under it can be reached.
    s.keys("down");
    assert_eq!(s.marked(), None);
    s.finds(results());
    assert!(s.place("finder-question").is_none());
}

/// Neither once more, nor for what comes up meanwhile. X11 does not say that it is only held.
#[gpui_kit::test]
fn a_held_key_presses_once(cx: &mut TestAppContext) {
    let mut s = open(cx, osd(), 1280., 720.);
    let question = FinderQuestion { title: "Remove these subtitles?".into(), text: String::new(), yes: "Remove".into(), no: "Cancel".into() };
    for x11 in [false, true] {
        s.finds(results());
        s.tell(|c, cx| c.finder_view().update(cx, |finder, _| finder.repeats = Repeats::new(!x11)));
        s.keys("home down down enter");
        assert_eq!(s.wants(), [choose("s:1")]);
        s.after(40);
        let held = KeyDownEvent { keystroke: Keystroke::parse("enter").unwrap(), is_held: !x11, prefer_character_input: false };
        s.t.cx.simulate_event(KeyDownEvent { is_held: false, ..held.clone() });
        s.t.cx.simulate_event(held.clone());
        assert_eq!(s.wants(), [choose("s:1")]);
        s.finds(FinderState { question: Some(Arc::new(question.clone())), ..results() });
        s.t.cx.simulate_event(held);
        assert!(s.wants().is_empty(), "x11: {x11}");
        s.t.cx.simulate_event(KeyUpEvent { keystroke: Keystroke::parse("enter").unwrap() });
        s.after(40);
        s.keys("enter");
        assert_eq!(s.wants(), [Press::Answer(true)], "pressed anew");
    }
}

/// Everything else keeps to what is left of the window.
#[gpui_kit::test]
fn the_rest_makes_room(cx: &mut TestAppContext) {
    let skip = Skip { text: "Skip intro".into(), ..Default::default() };
    let mut s = open(cx, Osd { skip: Some(skip), ..osd() }, 1280., 720.);
    s.after(300);
    let right = |s: &mut Seen| s.place("skip-now").unwrap().right();
    assert_eq!(right(&mut s), px(1256.));
    s.finds(results());
    assert_eq!(right(&mut s), px(872.));
    let middle = |s: &mut Seen| {
        s.tell(|c, cx| c.flash("play_arrow", "".into(), std::time::Duration::from_secs(1), cx));
        s.after(100);
        s.place("flash").unwrap().center()
    };
    assert_eq!(middle(&mut s).x, px(448.));
    // A sheet: over it.
    s.resize(690., 500.);
    s.after(300);
    assert!(s.place("skip-now").unwrap().bottom() <= px(200. - 11.));
    assert_eq!(middle(&mut s), point(px(345.), px(100.)));
    let (taken, _) = s.t.page.read_with(s.t.cx, |c, _| c.clearance());
    assert!(taken >= 300. + 12., "the subtitles too: {taken}");
}

/// The keys go back to where they were, and to the picture where that is gone.
#[gpui_kit::test]
fn the_keys_come_and_go(cx: &mut TestAppContext) {
    let mut s = open(cx, osd(), 1280., 720.);
    s.keys("tab tab");
    let page = s.t.page.clone();
    let focused = |s: &mut Seen| s.t.cx.update(|window, cx| page.read(cx).focused(window));
    let before = focused(&mut s);
    assert!(before.is_some());
    s.finds(results());
    assert_eq!(focused(&mut s), None);
    s.finds(FinderState::default());
    assert_eq!(focused(&mut s), before);
    s.finds(results());
    // It stays open and keeps them while the controls go.
    s.after(3000);
    s.after(300);
    assert!(s.place("play").is_none() && s.place("finder").is_some() && s.finder_has_keys());
    s.finds(FinderState::default());
    let picture = s.t.cx.update(|window, cx| page.read(cx).presence.focus.is_focused(window));
    assert!(picture);
}

/// Far more than fits, with names that have no spaces.
#[gpui_kit::test]
fn long_lists_scroll_with_the_keys(cx: &mut TestAppContext) {
    let mut s = open(cx, osd(), 1280., 720.);
    let name = "Halls.Of.Something.S01E04.1080p.WEB-DL.DDP5.1.H.264-GROUP.Closed.Captions.For.The.Hard.Of.Hearing.en";
    let rows = (0..60).map(|n| row(&format!("f:{n}"), "", name, "SRT")).collect();
    s.finds(FinderState { rows, ..results() });
    let all = s.edges("finder");
    let first = s.edges("finder:f:0");
    assert!(first[0] >= all[0] && first[2] <= all[2] && first[3] - first[1] > 60., "the name takes several lines: {first:?}");
    s.keys("end");
    s.after(0);
    let last = s.edges("finder:f:59");
    assert!(last[3] <= all[3] && last[1] > all[1], "{last:?} in {all:?}");
}
