use std::sync::Arc;

use essefin_engine::settings::ColorStyle;
use essefin_engine::video::player::info::{Fact, Graph, GraphId, GraphKind, InfoState, Pair, Remedy, Row, Section, StateText, Tab, Table, Tone};
use gpui_kit::{Modifiers, ScrollDelta, ScrollEvent, TestAppContext, point, px, size};

use super::super::offers::Skip;
use super::super::osd::{Ask, Osd};
use super::super::seen::{Seen, open, osd};
use super::super::style::Style;
use super::Press;
use crate::look::material::on_video;

fn state(title: &str, problem: bool, remedy: Option<Remedy>) -> StateText {
    let icon = if problem { "warning" } else { "check_circle" };
    let remedy = remedy.map(|r| (r, if r == Remedy::ResetPlayer { "Reset player" } else { "Lower quality" }.to_owned()));
    StateText { icon, problem, title: title.into(), text: "Original file, nothing converted".into(), remedy }
}

fn graph(id: GraphId) -> Graph {
    Graph { id, title: format!("{id:?}"), value: "31 s".into(), y_top: "60".into(), y_bottom: "0".into(), ..Default::default() }
}

fn small() -> InfoState {
    let fact = |label: &str, value: &str, graph, tab| Fact { label: label.into(), value: value.into(), graph, tab };
    InfoState {
        open: true,
        tabs: Arc::new(Tab::ALL.iter().map(|tab| (*tab, format!("{tab:?}"))).collect()),
        states: Arc::new(vec![state("Playing smoothly", false, None)]),
        facts: Arc::new(vec![
            fact("Picture", "4K HDR10, 23.976 fps, shown in HDR", None, Tab::Picture),
            fact("Sound", "Dolby Digital 5.1, played as stereo", None, Tab::Sound),
            fact("Buffer", "31 s ahead", Some(GraphId::Buffer), Tab::Connection),
            fact("Dropped", "none", Some(GraphId::Frames), Tab::Summary),
            fact("Connection", "24 Mbps", Some(GraphId::Network), Tab::Connection),
        ]),
        graphs: Arc::new([GraphId::Buffer, GraphId::Frames, GraphId::Network].map(graph).to_vec()),
        ..Default::default()
    }
}

fn large(tab: Tab) -> InfoState {
    InfoState { large: true, tab, can_make_room: true, ..small() }
}

fn with(sections: Vec<Section>, tab: Tab) -> InfoState {
    InfoState { sections: Arc::new(sections), ..large(tab) }
}

/// More than fits.
fn long(tab: Tab) -> InfoState {
    let row = |n| Row { label: format!("Row {n}"), value: "value".into(), ..Default::default() };
    with(vec![Section { key: "long", name: "Long".into(), rows: (0..80).map(row).collect(), ..Default::default() }], tab)
}

fn show(s: &mut Seen, info: InfoState) {
    s.tell(|c, cx| c.show_info(info, cx));
    // It knows how high it is when it was drawn once.
    s.after(0);
}

fn asked(s: &mut Seen) -> Vec<Press> {
    s.asked().into_iter().map(|ask| if let Ask::Info(press) = ask { press } else { panic!("{ask:?}") }).collect()
}

fn wheel(s: &mut Seen, over: &'static str, dy: f32) {
    let position = s.t.cx.update(|window, _| gpui_kit::test::TestWindowExt::find(window, over).bounds().center());
    s.t.cx.simulate_event(ScrollEvent { position, delta: ScrollDelta::Pixels(point(px(0.), px(dy))), ..Default::default() });
    s.t.cx.run_until_parked();
}

#[gpui_kit::test]
fn the_card_says_how_it_is_doing(cx: &mut TestAppContext) {
    let mut s = open(cx, osd(), 1280., 720.);
    assert!(s.place("info").is_none());
    show(&mut s, small());
    let card = s.place("info").unwrap();
    assert_eq!((card.left(), card.top(), card.size.width), (px(24.), px(76.), px(440.)));
    assert!(card.size.height >= px(120.) && card.bottom() < px(400.), "{card:?}");
    assert_eq!(s.name("info-state-0"), "Playing smoothly");
    // The rows stand under each other, each with its value.
    let rows: Vec<_> = (0..5).map(|n| s.place(format!("info-fact-{n}")).unwrap()).collect();
    assert!(rows.windows(2).all(|two| two[1].top() == two[0].bottom()) && rows.iter().all(|r| r.size.height == px(28.)), "{rows:?}");
    // It reaches 8 px out on both sides.
    assert_eq!((rows[0].left(), rows[0].right()), (card.left() + px(1. + 14. - 8.), card.right() - px(1. + 4. + 10. - 8.)));
    assert_eq!(s.name("info-fact-2"), "Buffer: 31 s ahead");
    let spark = s.place("info-spark-Buffer").unwrap();
    assert_eq!((spark.size, spark.center().y), (size(px(132.), px(18.)), rows[2].center().y));
    assert!(s.place("info-spark-Frames").is_some());
    show(&mut s, InfoState { open: false, ..small() });
    assert!(s.place("info").is_none());
}

#[gpui_kit::test]
fn the_card_does_what_it_offers(cx: &mut TestAppContext) {
    let mut s = open(cx, osd(), 1280., 720.);
    show(&mut s, small());
    for (id, press) in [("info-size", Press::Size), ("info-close", Press::Close), ("info-fact-1", Press::Open(Tab::Sound)), ("info-fact-3", Press::Open(Tab::Summary))] {
        s.press(id);
        assert_eq!(asked(&mut s), [press], "{id}");
    }
    assert!(s.place("info-link").is_none() && s.place("info-remedy-0").is_none());
    let height = s.place("info").unwrap().size.height;
    // What happened last does not move anything.
    show(&mut s, InfoState { line: "12:31  Waited 3 s for data".into(), ..small() });
    assert_eq!(s.place("info").unwrap().size.height, height);
    assert_eq!(s.name("info-link"), "12:31  Waited 3 s for data");
    s.press("info-link");
    assert_eq!(asked(&mut s), [Press::Open(Tab::Summary)]);
    // A problem with a way out.
    show(&mut s, InfoState { states: Arc::new(vec![state("Waiting for data", true, Some(Remedy::LowerQuality))]), line: "and 1 more".into(), ..small() });
    let (button, link) = (s.place("info-remedy-0").unwrap(), s.place("info-link").unwrap());
    assert!(button.size.height == px(36.) && link.left() == button.right() + px(18. - 6.), "{button:?} {link:?}");
    s.press("info-remedy-0");
    assert_eq!(asked(&mut s), [Press::Remedy(Remedy::LowerQuality)]);
}

#[gpui_kit::test]
fn a_narrow_card_gives_a_value_two_lines(cx: &mut TestAppContext) {
    let mut s = open(cx, osd(), 400., 700.);
    show(&mut s, small());
    let heights: Vec<_> = (0..5).map(|n| s.place(format!("info-fact-{n}")).unwrap().size.height).collect();
    assert_eq!(heights, [42., 42., 28., 28., 28.].map(px));
    assert_eq!(s.place("info-spark-Buffer").unwrap().size.width, px(72.));
}

/// It is scrolled where the window is too low for it, and its head stays.
#[gpui_kit::test]
fn a_low_window_scrolls_the_card(cx: &mut TestAppContext) {
    let mut s = open(cx, osd(), 900., 340.);
    show(&mut s, small());
    let (card, head, row) = (s.place("info").unwrap(), s.place("info-close").unwrap(), s.place("info-fact-0").unwrap());
    assert_eq!(card.bottom(), s.place("seek").unwrap().top() - px(12.));
    wheel(&mut s, "info", -60.);
    assert!(s.place("info-fact-0").unwrap().top() < row.top());
    assert_eq!(s.place("info-close").unwrap(), head);
    assert_eq!(s.asked(), []);
}

/// Neither the video nor the volume hears of what is done on it, whether it can be scrolled or not.
#[gpui_kit::test]
fn it_keeps_clicks_and_the_wheel(cx: &mut TestAppContext) {
    let mut s = open(cx, osd(), 1280., 720.);
    for info in [small(), large(Tab::Summary), long(Tab::All)] {
        show(&mut s, info);
        for dy in [40., -40., 80.] {
            wheel(&mut s, "info", dy);
        }
        let edge = s.place("info").unwrap().origin + point(px(3.), px(30.));
        s.t.cx.simulate_click(edge, Modifiers::default());
        s.t.cx.run_until_parked();
        assert_eq!(s.asked(), []);
    }
    // The controls go, and it stays.
    s.after(4000);
    s.after(400);
    assert!(s.place("play").is_none() && s.place("info").is_some());
}

#[gpui_kit::test]
fn the_large_one_has_tabs(cx: &mut TestAppContext) {
    let mut s = open(cx, osd(), 1280., 720.);
    show(&mut s, large(Tab::Summary));
    let panel = s.place("info").unwrap();
    assert!((f32::from(panel.left()) - 820.8).abs() < 0.6 && panel.top() == px(76.) && panel.bottom() == px(634.), "{panel:?}");
    for (id, press) in [("info-copy", Press::Copy), ("info-size", Press::Size), ("info-close", Press::Close)] {
        s.press(id);
        assert_eq!(asked(&mut s), [press], "{id}");
    }
    let places = |s: &mut Seen| (0..5).map(|n| s.place(format!("info-tab-{n}")).unwrap()).collect::<Vec<_>>();
    let before = places(&mut s);
    assert!(before.iter().all(|t| t.size.height == px(44.)) && before[4].right() <= panel.right() - px(6.), "{before:?}");
    s.press("info-tab-2");
    assert_eq!(asked(&mut s), [Press::Select(Tab::Sound)]);
    // The bold name takes no more room than it had.
    show(&mut s, large(Tab::Sound));
    assert_eq!(places(&mut s), before);
    let on = |s: &mut Seen, n: usize| s.t.cx.update(|window, _| gpui_kit::test::TestWindowExt::find(window, format!("info-tab-{n}")).selected());
    assert_eq!((on(&mut s, 0), on(&mut s, 2)), (Some(false), Some(true)));
    // All of them have room in the narrowest window that shows it.
    s.resize(320., 480.);
    let (tabs, panel) = (places(&mut s), s.place("info").unwrap());
    assert!(tabs[4].right() <= panel.right() && tabs.windows(2).all(|two| two[1].left() >= two[0].right() - px(0.5)), "{tabs:?} in {panel:?}");
}

#[gpui_kit::test]
fn keys_walk_through_tabs_and_scroll(cx: &mut TestAppContext) {
    let mut s = open(cx, osd(), 1280., 720.);
    show(&mut s, long(Tab::Summary));
    let info = s.t.page.read_with(s.t.cx, |c, _| c.info_view());
    s.t.cx.update(|window, cx| info.update(cx, |info, cx| info.focus_tab(window, cx)));
    s.after(0);
    for (key, press) in [("right", Press::Step(1)), ("left", Press::Step(-1)), ("enter", Press::Select(Tab::Summary)), ("space", Press::Select(Tab::Summary))] {
        s.keys(key);
        assert_eq!(asked(&mut s), [press], "{key}");
    }
    let row = |s: &mut Seen| s.place("info-section-long").unwrap().top();
    let top = row(&mut s);
    for (key, at) in [("down", 80.), ("pagedown", 440.), ("up", 360.), ("pageup", 0.)] {
        s.keys(key);
        s.after(0);
        assert_eq!(row(&mut s), top - px(at), "{key}");
    }
    assert_eq!(s.asked(), []);
    // The keys go on with the next tab.
    show(&mut s, long(Tab::Sound));
    s.keys("enter");
    assert_eq!(asked(&mut s), [Press::Select(Tab::Sound)]);
}

/// What had the keys is not there any more: the tab has them, or on the card the button that makes it
/// large.
#[gpui_kit::test]
fn keys_stay_in_it(cx: &mut TestAppContext) {
    let mut s = open(cx, osd(), 1280., 720.);
    let fold = Section { key: "fold", name: "Fold".into(), collapsible: true, ..Default::default() };
    show(&mut s, with(vec![fold], Tab::All));
    let info = s.t.page.read_with(s.t.cx, |c, _| c.info_view());
    let focus = |s: &mut Seen, id: &'static str| {
        s.t.cx.update(|window, cx| {
            let handle = info.read(cx).handle(&id.into(), cx);
            window.focus(&handle, cx);
        });
        s.after(0);
    };
    focus(&mut s, "info-fold-fold");
    s.keys("enter");
    assert_eq!(asked(&mut s), [Press::Fold("fold")]);
    show(&mut s, large(Tab::Picture));
    s.after(0);
    s.keys("enter");
    assert_eq!(asked(&mut s), [Press::Select(Tab::Picture)]);
    show(&mut s, small());
    s.after(0);
    s.keys("enter");
    assert_eq!(asked(&mut s), [Press::Size]);
}

#[gpui_kit::test]
fn every_tab_stays_where_it_was_scrolled_to(cx: &mut TestAppContext) {
    let mut s = open(cx, osd(), 1280., 720.);
    let row = |s: &mut Seen| s.place("info-section-long").unwrap().top();
    show(&mut s, long(Tab::Picture));
    let top = row(&mut s);
    wheel(&mut s, "info", -100.);
    let there = row(&mut s);
    assert!(there < top);
    show(&mut s, long(Tab::All));
    assert_eq!(row(&mut s), top);
    show(&mut s, long(Tab::Picture));
    assert_eq!(row(&mut s), there);
    // Another video begins at the top, and so does a panel that was closed.
    s.tell(|c, cx| c.info_view().update(cx, |info, _| info.begin()));
    s.after(0);
    assert_eq!(row(&mut s), top);
    wheel(&mut s, "info", -100.);
    show(&mut s, InfoState::default());
    show(&mut s, long(Tab::Picture));
    assert_eq!(row(&mut s), top);
}

#[gpui_kit::test]
fn the_summary_tells_what_happened(cx: &mut TestAppContext) {
    let mut s = open(cx, osd(), 1280., 800.);
    let card = Section { key: "summary", graphs: vec![GraphId::Buffer, GraphId::Frames], one_card: true, ..Default::default() };
    let calm = with(vec![card], Tab::Summary);
    show(&mut s, calm.clone());
    let tops = |s: &mut Seen, ids: &[&'static str]| ids.iter().map(|id| f32::from(s.place(*id).unwrap_or_else(|| panic!("no {id}")).top())).collect::<Vec<_>>();
    // Nothing went wrong: that stands under the graphs.
    let order = tops(&mut s, &["info-state-0", "info-section-summary", "info-happened", "info-pin", "info-room"]);
    assert!(order.is_sorted(), "{order:?}");
    assert_eq!(s.name("info-happened"), "Nothing went wrong so far.");
    let happened = Arc::new(vec![("12:31".to_owned(), "Waited 3 s for data".to_owned()), ("2:10".into(), "14 frames dropped".into())]);
    let states = Arc::new(vec![state("Waiting for data", true, Some(Remedy::LowerQuality)), state("Converted by the server", false, None)]);
    show(&mut s, InfoState { happened, happened_more: "Show all 9".into(), states, ..calm.clone() });
    let order = tops(&mut s, &["info-state-0", "info-remedy-0", "info-state-1", "info-happened", "info-all", "info-section-summary", "info-pin"]);
    assert!(order.is_sorted(), "{order:?}");
    for (id, press) in [("info-remedy-0", Press::Remedy(Remedy::LowerQuality)), ("info-all", Press::All), ("info-pin", Press::Pin), ("info-room", Press::MakeRoom)] {
        s.press(id);
        assert_eq!(asked(&mut s), [press], "{id}");
    }
    assert!(!s.on("info-pin"));
    show(&mut s, InfoState { pinned: true, can_make_room: false, states: Arc::new(vec![state("No sound", true, None)]), ..calm });
    assert!(s.on("info-pin") && s.place("info-room").is_none());
    assert_eq!(s.name("info-happened"), "Nothing else so far.");
}

#[gpui_kit::test]
fn sections_show_what_they_have(cx: &mut TestAppContext) {
    let mut s = open(cx, osd(), 1280., 1000.);
    let pair = |label: &str, same| Pair { label: label.into(), left: "3840 × 2160".into(), right: "2560 × 1440".into(), same };
    let table = Table {
        columns: vec!["Source".into(), "Target".into()],
        rows: vec![("Primaries".into(), vec![("bt.2020".into(), Tone::Normal), ("bt.709".into(), Tone::Dim)])],
        ..Default::default()
    };
    let sections = vec![
        Section { key: "pairs", left_title: "In the file".into(), right_title: "On the screen".into(), pairs: vec![pair("Size", false), pair("HDR", true)], ..Default::default() },
        Section { key: "group-video", heading: true, collapsible: true, name: "Video".into(), ..Default::default() },
        Section { key: "video-display", name: "Display".into(), collapsible: true, collapsed: true, rows: vec![Row { label: "Hidden".into(), value: "x".into(), ..Default::default() }], ..Default::default() },
        Section { key: "graphics-passes", name: "Passes".into(), table: Some(table), graphs_toggle: Some(false), note: "Only what mpv reports".into(), ..Default::default() },
        Section { key: "gone", name: "Transcode".into(), empty: "Only while the server transcodes".into(), ..Default::default() },
    ];
    show(&mut s, with(sections, Tab::All));
    assert_eq!((s.name("info-pair-0"), s.name("info-pair-1")), ("Size: 3840 × 2160 / 2560 × 1440".into(), "HDR: 3840 × 2160".into()));
    assert_eq!((s.place("info-fold-group-video").unwrap().size.height, s.place("info-fold-video-display").unwrap().size.height), (px(44.), px(40.)));
    let folded = |s: &mut Seen, id: &'static str| s.t.cx.update(|window, _| gpui_kit::test::TestWindowExt::find(window, id).expanded()) == Some(false);
    assert!(folded(&mut s, "info-fold-video-display") && !folded(&mut s, "info-fold-group-video"));
    // What is folded shows its name only.
    assert_eq!(s.place("info-section-video-display").unwrap().size.height, px(40. + 4. + 6.));
    assert!(s.place("info-table").is_some());
    for (id, key) in [("info-fold-group-video", "group-video"), ("info-fold-video-display", "video-display"), ("info-pass-graphs", "graphics-pass-graphs")] {
        s.press(id);
        assert_eq!(asked(&mut s), [Press::Fold(key)], "{id}");
    }
    assert_eq!(s.name("info-pass-graphs"), "Show pass graphs");
}

#[gpui_kit::test]
fn every_kind_of_graph_has_its_card(cx: &mut TestAppContext) {
    let mut s = open(cx, osd(), 1700., 1400.);
    let kinds = [
        (GraphId::Buffer, GraphKind::Line),
        (GraphId::Frames, GraphKind::Bars),
        (GraphId::Seekable, GraphKind::Range),
        (GraphId::Passes, GraphKind::Stacked),
        (GraphId::Gamut, GraphKind::Gamut),
        (GraphId::Cpu, GraphKind::None),
    ];
    let bars = vec![("scale".to_owned(), 0.7, "1.2 ms".to_owned()), ("output".into(), 0.3, "0.5 ms".into())];
    let graphs = kinds.map(|(id, kind)| Graph { kind, bars: bars.clone(), desc: "It is full".into(), ..graph(id) });
    let all = Section { key: "all", graphs: kinds.map(|(id, _)| id).to_vec(), ..Default::default() };
    let info = InfoState { graphs: Arc::new(graphs.to_vec()), ..with(vec![all], Tab::Connection) };
    show(&mut s, info.clone());
    let plot = |s: &mut Seen, id| s.place(format!("info-plot-{id:?}")).map(|b| f32::from(b.size.height));
    assert_eq!(kinds.map(|(id, _)| plot(&mut s, id)), [Some(64.), Some(64.), Some(14.), None, Some(168.), None]);
    assert_eq!(s.name("info-graph-Buffer"), "Buffer");
    // Lower on the first tab, and in a narrow panel.
    show(&mut s, InfoState { tab: Tab::Summary, ..info.clone() });
    assert_eq!(plot(&mut s, GraphId::Buffer), Some(40.));
    s.resize(1280., 1400.);
    show(&mut s, info);
    assert_eq!(plot(&mut s, GraphId::Buffer), Some(48.));
}

/// The rest of the controls makes room for it.
#[gpui_kit::test]
fn the_others_stand_beside_it(cx: &mut TestAppContext) {
    let offered = Osd { skip: Some(Skip { text: "Skip Intro".into(), serial: 1, lasts: None }), buffering: true, ..osd() };
    let mut s = open(cx, offered, 1280., 720.);
    s.after(1000);
    s.after(1000);
    assert_eq!(s.place("buffering").unwrap().center().x, px(640.));
    show(&mut s, large(Tab::Summary));
    s.after(300);
    let left = s.place("info").unwrap().left();
    assert!((s.place("skip-now").unwrap().right() - (left - px(16.))).abs() < px(0.6));
    assert!((f32::from(s.place("buffering").unwrap().center().x) - 422.4).abs() < 0.6);
    show(&mut s, small());
    assert_eq!((s.place("skip-now").unwrap().right(), s.place("buffering").unwrap().center().x), (px(1256.), px(880.)));
    // The tracks begin beside the card, and the large panel becomes one for them.
    show(&mut s, large(Tab::Summary));
    s.tell(|c, cx| cx.emit(Ask::Tracks(c.edge("tracks").get())));
    let page = s.t.page.clone();
    s.t.cx.update(|window, cx| page.update(cx, |c, cx| c.open_tracks(300., window, cx)));
    s.after(0);
    assert_eq!(s.place("info").unwrap().left(), px(24.));
    assert!(s.place("tracks-panel").unwrap().left() >= px(480.));
}

#[gpui_kit::test]
fn buttons_tell_their_keys(cx: &mut TestAppContext) {
    let mut s = open(cx, osd(), 1280., 720.);
    for (info, id, name) in [
        (small(), "info-size", "Expand (Shift+I)"),
        (small(), "info-close", "Close (I)"),
        (large(Tab::All), "info-size", "Collapse (Shift+I)"),
        (large(Tab::All), "info-copy", "Copy playback info (Ctrl+C)"),
    ] {
        show(&mut s, info);
        assert_eq!(s.name(id), name);
        let at = s.at(id, 0.5);
        s.to(at, false);
        assert!(s.place("tip").is_none());
        s.after(510);
        s.after(0);
        let (tip, button) = (s.place("tip").expect("its name"), s.place(id).unwrap());
        assert!(tip.top() >= button.bottom() && tip.right() <= px(1272.5), "{tip:?} under {button:?}");
        s.to(point(px(640.), px(500.)), false);
        assert!(s.place("tip").is_none());
    }
}

/// Every size and look: nothing leaves the panel, and the panel not the window.
#[gpui_kit::test]
fn it_fits_every_window(cx: &mut TestAppContext) {
    let mut s = open(cx, osd(), 1280., 720.);
    let looks = [Style::minimal(), Style::material(&on_video(0x6750a4, ColorStyle::default()))];
    for (w, h) in [(320., 480.), (640., 360.), (899., 600.), (900., 600.), (1920., 1080.), (2560., 1440.)] {
        for look in looks {
            s.tell(|c, cx| c.dress(look, cx));
            for info in [small(), large(Tab::Summary), long(Tab::All)] {
                s.resize(w, h);
                show(&mut s, info);
                let b = s.place("info").unwrap();
                assert!(b.left() >= px(15.5) && b.right() <= px(w - 15.5) && b.bottom() <= px(h), "{w} × {h}: {b:?}");
                for id in ["info-size", "info-close"] {
                    let button = s.place(id).unwrap();
                    assert!(button.right() <= b.right() && button.left() >= b.left(), "{id} at {w} × {h}: {button:?} in {b:?}");
                }
            }
        }
    }
}
