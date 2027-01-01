use core::prelude::v1::test;
use std::cell::RefCell;
use std::rc::Rc;

use essefin_engine::jellyfin::search::Scope;
use fake_server::{Answer, Fake, Rule};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{ElementId, TestAppContext, VisualTestContext, point, px, size};
use serde_json::json;

use super::SearchPage;
use crate::look::cards::Cards as _;
use crate::pages::Said;
use crate::trial::{self, Trial};

struct Stage<'a> {
    fake: Fake,
    t: Trial<'a, SearchPage>,
    heard: Rc<RefCell<Vec<String>>>,
}

fn open<'a>(fake: Fake, scope: Scope, text: &'static str, cx: &'a mut TestAppContext) -> Stage<'a> {
    let session = trial::session(&fake);
    let name = scope.parent_id.is_some().then(|| "Movies".into());
    let t = trial::page(cx, |window, cx| SearchPage::new(session, scope, name, text, window, cx));
    let heard = Rc::<RefCell<Vec<String>>>::default();
    let into = heard.clone();
    t.cx.update(|_, cx| {
        cx.subscribe(&t.page, move |_, said: &Said, _| {
            into.borrow_mut().push(match said {
                Said::Open(route) => format!("open {}", route.to_path()),
                Said::Became(route) => format!("became {}", route.to_path()),
                Said::Play(start, _) => format!("play {}", start.items[start.index].name.clone().unwrap_or_default()),
                _ => return,
            });
        })
        .detach();
    });
    Stage { fake, t, heard }
}

fn there(cx: &mut VisualTestContext, what: impl Into<ElementId>) -> bool {
    let what = what.into();
    cx.update(|window, _| window.try_find(what).is_some())
}

fn label(cx: &mut VisualTestContext, what: impl Into<ElementId>) -> String {
    let what = what.into();
    cx.update(|window, _| window.try_find(what).and_then(|it| it.label().map(str::to_owned)).unwrap_or_default())
}

impl Stage<'_> {
    fn click(&mut self, what: impl Into<ElementId>) {
        let what = what.into();
        self.t.cx.update(|window, cx| window.click(what, cx));
        self.t.cx.run_until_parked();
    }

    /// The words under its picture: a click there opens it.
    fn open_card(&mut self, of: &'static str, n: usize) {
        self.t.cx.update(|window, cx| {
            let high = window.find((of, n)).bounds().size.height;
            window.click_at((of, n), point(px(60.), high - px(16.)), cx);
        });
        self.t.cx.run_until_parked();
    }

    fn types(&mut self, text: &str) {
        self.t.page.update(self.t.cx, |page, cx| page.typed(text, false, cx));
        self.t.cx.run_until_parked();
    }

    fn last(&self) -> String {
        self.heard.borrow().last().cloned().unwrap_or_default()
    }
}

#[gpui_kit::test]
fn what_is_typed_is_found_in_groups(cx: &mut TestAppContext) {
    let fake = trial::server();
    fake.more(8);
    let mut s = open(fake, Scope::default(), "", cx);
    s.types("aur");
    s.t.until("the film", |cx| label(cx, ("Movies", 0usize)).contains("Aurora"));
    assert_eq!(s.last(), "became /search?query=aur");
    s.types("alex");
    s.t.until("the person", |cx| there(cx, ("People", 0usize)));
    assert!(!there(s.t.cx, ("Movies", 0usize)));
    s.open_card("People", 0);
    assert!(s.last().starts_with("open /details?id="), "{}", s.last());
}

#[gpui_kit::test]
fn a_word_is_not_searched_for_before_it_is_written(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut s = open(fake, Scope::default(), "", cx);
    s.t.page.update(s.t.cx, |page, cx| page.typed("a", true, cx));
    std::thread::sleep(std::time::Duration::from_millis(400));
    s.t.cx.run_until_parked();
    assert!(!s.fake.seen().iter().any(|r| r.query.contains("searchTerm")), "an input method is still at it");
    s.types("aur");
    s.t.until("the film", |cx| there(cx, ("Movies", 0usize)));
}

#[gpui_kit::test]
fn the_last_searches_can_be_had_again(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut s = open(fake, Scope::default(), "aurora", cx);
    s.t.until("the film", |cx| there(cx, ("Movies", 0usize)));
    s.open_card("Movies", 0);
    s.types("cinder");
    s.t.until("the other film", |cx| label(cx, ("Movies", 0usize)).contains("Cinder"));
    s.open_card("Movies", 0);
    s.types("");
    s.t.until("both", |cx| label(cx, ("recent", 0usize)) == "cinder" && label(cx, ("recent", 1usize)) == "aurora");
    s.click(("recent", 1usize));
    assert_eq!(s.last(), "became /search?query=aurora");
    s.t.until("the film again", |cx| label(cx, ("Movies", 0usize)).contains("Aurora"));
    // One is taken out, then all of them.
    s.types("");
    s.t.cx.update(|window, cx| window.within(("recent", 0usize)).click("forget", cx));
    s.t.until("the other one", |cx| label(cx, ("recent", 0usize)) == "aurora" && !there(cx, ("recent", 1usize)));
    s.click("recent-clear");
    s.t.until("none", |cx| !there(cx, ("recent", 0usize)) && !there(cx, "recent-clear"));
}

#[gpui_kit::test]
fn an_empty_field_has_suggestions(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut s = open(fake, Scope::default(), "", cx);
    s.t.until("one", |cx| there(cx, ("suggestion", 0usize)));
    s.click(("suggestion", 0usize));
    assert!(s.last().starts_with("open /details?id="), "{}", s.last());
}

#[gpui_kit::test]
fn all_of_a_group_is_a_grid(cx: &mut TestAppContext) {
    let fake = trial::server();
    fake.many(200);
    let mut s = open(fake, Scope::default(), "Film", cx);
    s.t.until("the films", |cx| there(cx, ("Movies", 0usize)) && there(cx, ("see-all", 0usize)));
    let line = |cx: &mut VisualTestContext, n: usize| cx.update(|window, _| window.try_find(("Movies", n)).map(|c| c.bounds().top()));
    s.click(("see-all", 0usize));
    // Seven or fewer stand beside each other at this width.
    s.t.until("a second line", |cx| line(cx, 9) > line(cx, 0) && line(cx, 0).is_some());
    assert!(!there(s.t.cx, ("see-all", 0usize)) && !there(s.t.cx, ("Movies", 90usize)));
}

/// What the grid says stays as it was drawn, until dates are written in another way.
#[gpui_kit::test]
fn all_of_a_group_has_the_dates_that_were_chosen(cx: &mut TestAppContext) {
    let fake = trial::server();
    fake.many(200);
    let mut s = open(fake, Scope::default(), "Film", cx);
    s.t.until("the films", |cx| there(cx, ("Movies", 0usize)) && there(cx, ("see-all", 0usize)));
    s.click(("see-all", 0usize));
    let page = s.t.page.clone();
    s.t.until("all of them", |cx| page.read_with(cx, |page, _| page.grids.iter().any(Option::is_some)));
    let n = page.read_with(s.t.cx, |page, _| page.grids.iter().position(Option::is_some)).unwrap();
    let mut again = |locale: Option<&str>| {
        page.update_in(s.t.cx, |page, window, cx| {
            page.grids[n].as_mut().unwrap().1.cards[0].lines = vec!["as it was".into()];
            if let Some(locale) = locale {
                page.rows.locale = locale.into();
            }
            page.make(window, cx);
            page.grids[n].as_ref().unwrap().1.cards[0].lines[0].clone()
        })
    };
    assert_eq!(again(None), "as it was");
    assert_ne!(again(Some("de")), "as it was");
}

/// The arrow down in the field gives the keys to what was found, and the others go on there.
#[gpui_kit::test]
fn the_arrows_go_through_what_was_found(cx: &mut TestAppContext) {
    let fake = trial::server();
    fake.many(200);
    let mut s = open(fake, Scope::default(), "Film", cx);
    s.t.until("the films", |cx| there(cx, ("Movies", 0usize)) && there(cx, ("see-all", 0usize)));
    let on = |cx: &mut VisualTestContext| cx.update(|window, _| (0..200usize).find(|n| window.try_find(("Movies", *n)).is_some_and(|card| card.focused() == Some(true) && card.visible())));
    let page = s.t.page.clone();
    page.update_in(s.t.cx, |page, window, cx| page.take_keys(window, cx));
    s.t.cx.run_until_parked();
    assert_eq!(on(s.t.cx), Some(0));
    s.t.cx.simulate_keystrokes("right right right right right right right right right left");
    assert_eq!(on(s.t.cx), Some(8));
    // All of them in lines.
    s.click(("see-all", 0usize));
    s.t.until("the grid", |cx| !there(cx, ("see-all", 0usize)));
    page.update_in(s.t.cx, |page, window, cx| page.take_keys(window, cx));
    s.t.cx.simulate_keystrokes("down right");
    let line = page.read_with(s.t.cx, |page, _| page.part(0).unwrap().columns);
    assert_eq!(on(s.t.cx), Some(line + 1));
    for width in [960., 2560.] {
        s.t.cx.simulate_resize(size(px(width), px(800.)));
        s.t.cx.run_until_parked();
        assert_eq!(on(s.t.cx), Some(line + 1), "{width}");
    }
}

#[gpui_kit::test]
fn nothing_found_in_a_library_is_looked_for_everywhere(cx: &mut TestAppContext) {
    let fake = trial::server();
    fake.more(8);
    let scope = Scope { parent_id: Some(format!("{:032x}", 10)), collection_type: Some("movies".into()) };
    let mut s = open(fake, scope, "alex", cx);
    assert!(there(s.t.cx, "scope"));
    let page = s.t.page.clone();
    s.t.until("an answer", |cx| page.read_with(cx, |page, _| page.state.found_for.is_some() && !page.state.loading));
    if there(s.t.cx, "nothing") {
        s.click("everywhere");
    } else {
        s.click("scope");
    }
    assert_eq!(s.last(), "became /search?query=alex");
    s.t.until("the person", |cx| there(cx, ("People", 0usize)));
    assert!(!there(s.t.cx, "scope"));
    // (The pretend server finds some of these for every text.)
    for path in ["/Studios", "/Persons?personTypes=", "/Items?mediaTypes=Video"] {
        s.fake.rule(Rule { path: path.into(), answer: Answer::Json(json!({ "Items": [] })), ..Default::default() });
    }
    s.types("nowhere to be found");
    s.t.until("the words for it", |cx| there(cx, "nothing"));
    assert!(!there(s.t.cx, "everywhere"));
}

#[gpui_kit::test]
fn a_part_that_did_not_come_is_said(cx: &mut TestAppContext) {
    let fake = trial::server();
    fake.rule(Rule { path: "/Persons".into(), answer: Answer::Status(500), ..Default::default() });
    let mut s = open(fake, Scope::default(), "aur", cx);
    s.t.until("the film and the notice", |cx| there(cx, ("Movies", 0usize)) && there(cx, "again"));
    s.fake.clear();
    s.click("again");
    s.t.until("no notice", |cx| !there(cx, "again") && there(cx, ("Movies", 0usize)));
}

/// Whoever looks for an episode by its name knows it (KUR-036).
#[gpui_kit::test]
fn what_was_not_watched_has_its_name_here(cx: &mut TestAppContext) {
    let fake = trial::server();
    let episode = json!({ "Id": "e", "Name": "The End", "Type": "Episode", "MediaType": "Video", "SeriesName": "Show", "SeriesId": "s", "IndexNumber": 3, "ParentIndexNumber": 1, "UserData": { "Played": false } });
    fake.rule(Rule { path: "/Items?".into(), answer: Answer::Json(json!({ "Items": [episode], "TotalRecordCount": 1, "StartIndex": 0 })), ..Default::default() });
    let mut s = open(fake, Scope::default(), "", cx);
    s.t.page.update(s.t.cx, |page, _| page.session.settings.set_hide_spoilers(true));
    s.types("end");
    s.t.until("the episode", |cx| label(cx, ("Episodes", 0usize)).contains("The End"));
}

/// The field was emptied, and what was found before is not taken off at once.
#[gpui_kit::test]
fn an_arrow_from_an_empty_field_leads_to_the_last_searches(cx: &mut TestAppContext) {
    let fake = trial::server();
    fake.many(200);
    let mut s = open(fake, Scope::default(), "Film", cx);
    s.t.until("the films", |cx| there(cx, ("Movies", 0usize)));
    s.open_card("Movies", 0);
    let page = s.t.page.clone();
    s.types("");
    page.update_in(s.t.cx, |page, window, cx| page.take_keys(window, cx));
    s.t.cx.run_until_parked();
    assert!(s.t.cx.update(|window, cx| !page.read(cx).focus.is_focused(window) && window.find("recent-clear").focused() == Some(true)));
}
