use core::prelude::v1::test;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use essefin_engine::jellyfin::route::{DetailsTarget, Route};
use fake_server::{Answer, Fake, Rule};
use gpui_kit::component::WindowExt as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Bounds, ElementId, Modifiers, Pixels, TestAppContext, VisualTestContext, Window, point, px, size};
use serde_json::{Value, json};

use super::DetailsPage;
use crate::look::wait::{self, Clicked};
use crate::pages::Said;
use crate::trial::{self, Trial};

const HARBOR: u32 = 7000;
const LONG: u32 = 202;
const SEASON_1: u32 = 2021;
const SEASON_2: u32 = 2022;
/// The episodes of the first season follow it.
const EPISODES: u32 = 5000;
const PLAYLIST: u32 = 6001;
const COLLECTION: u32 = 6002;
const PERSON: u32 = 9001;

fn id(n: u32) -> String {
    format!("{n:032x}")
}

struct Stage<'a> {
    fake: Fake,
    t: Trial<'a, DetailsPage>,
    heard: Rc<RefCell<Vec<String>>>,
}

fn open(fake: Fake, n: u32, cx: &mut TestAppContext) -> Stage<'_> {
    let session = trial::session(&fake);
    let player = trial::player(session.clone());
    let target = DetailsTarget::item(id(n), None);
    let t = trial::page(cx, |window, cx| DetailsPage::new(session, player, target, window, cx));
    let heard = Rc::<RefCell<Vec<String>>>::default();
    let into = heard.clone();
    t.cx.update(|_, cx| {
        cx.subscribe(&t.page, move |_, said: &Said, _| {
            into.borrow_mut().push(match said {
                Said::Open(route) => format!("open {}", route.to_path()),
                Said::Became(route) => format!("became {}", route.to_path()),
                Said::Instead(route) => format!("instead {}", route.to_path()),
                Said::Asks => return,
                Said::Play(start, _) => format!(
                    "play {} of {} at {:?} audio {:?} subtitle {:?}",
                    start.items.get(start.index).and_then(|i| i.name.clone()).unwrap_or_default(),
                    start.items.len(),
                    start.at.map(|t| t / 10_000_000),
                    start.audio,
                    start.subtitle
                ),
                Said::Queue(items) => format!("queue {}", items.len()),
                Said::Mix(id) => format!("mix {id}"),
                Said::Add(what) => format!("add {} to {:?}", what.adding.count(), what.adding.to),
                Said::Menu(asked) => format!("menu {}", asked.item.name.clone().unwrap_or_default()),
                Said::Colour(_) => return,
            });
        })
        .detach();
    });
    let mut stage = Stage { fake, t, heard };
    stage.t.until("the page", |cx| there(cx, "details-title") || there(cx, "again"));
    stage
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

    fn hears(&mut self, what: &str) {
        let heard = self.heard.clone();
        self.t.until(what, |_| heard.borrow().iter().any(|said| said.contains(what)));
    }

    /// Scrolls from the top until this is on the screen.
    fn show(&mut self, what: impl Into<ElementId> + Clone) {
        let page = self.t.page.clone();
        self.t.until("everything", |cx| page.read_with(cx, |page, _| !page.state.loading));
        let mut down = 0.;
        for _ in 0..100 {
            let id = what.clone().into();
            if self.t.cx.update(|window, _| window.try_find(id).is_some_and(|it| it.visible() && it.bounds().center().y < px(790.))) {
                return;
            }
            let end = page.update(self.t.cx, |page, cx| {
                let end = f32::from(page.scroll.max_offset().y);
                down = if down >= end { 0. } else { (down + 200f32).min(end) };
                page.scroll.set_offset(point(px(0.), px(-down)));
                cx.notify();
                end
            });
            self.t.cx.run_until_parked();
            if down >= end {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        panic!("never seen: {:?}", what.into());
    }
}

fn long(cx: &mut TestAppContext, n: u32) -> Stage<'_> {
    let fake = trial::server();
    fake.more(24);
    open(fake, n, cx)
}

fn harbor(cx: &mut TestAppContext) -> Stage<'_> {
    let fake = trial::server();
    fake.harbor();
    open(fake, HARBOR, cx)
}

fn answers(fake: &Fake, path: &str, answer: Value) {
    fake.rule(Rule { path: path.into(), answer: Answer::Json(answer), ..Default::default() });
}

// ------------------------------------------------------------ title and buttons

#[gpui_kit::test]
fn a_film_has_its_title_and_what_can_be_done(cx: &mut TestAppContext) {
    let mut s = harbor(cx);
    assert_eq!(label(s.t.cx, "details-title"), "Harbor");
    for button in ["play", "trailer", "played", "favorite", "more"] {
        assert!(there(s.t.cx, button), "{button}");
    }
    assert!(!there(s.t.cx, "from-beginning"), "it was not begun");
    s.click("play");
    s.hears("play Harbor of 1");
    s.click("more");
    s.hears("menu Harbor");
}

#[gpui_kit::test]
fn a_series_plays_the_episode_one_is_at(cx: &mut TestAppContext) {
    let mut s = long(cx, LONG);
    s.t.until("the next episode", |cx| label(cx, "play").contains("E4"));
    s.click("play");
    s.hears("play Secret title 1x4");
}

#[gpui_kit::test]
fn a_film_that_was_begun_can_start_over(cx: &mut TestAppContext) {
    let fake = trial::server();
    // (The second film of the server was begun.)
    let begun = (100..106).find(|n| *n == 101).unwrap();
    let mut s = open(fake, begun, cx);
    s.t.until("the way back to its beginning", |cx| there(cx, "from-beginning"));
    s.click("play");
    s.hears("at Some(");
    assert!(!s.heard.borrow()[0].contains("at Some(0)"), "from where one was");
    s.heard.borrow_mut().clear();
    s.click("from-beginning");
    s.hears("at Some(0)");
}

#[gpui_kit::test]
fn a_mark_shows_at_once(cx: &mut TestAppContext) {
    let mut s = harbor(cx);
    let on = |cx: &mut VisualTestContext| label(cx, "favorite");
    let before = on(s.t.cx);
    s.fake.rule(Rule { path: "/UserFavoriteItems".into(), delay: Duration::from_millis(400), answer: Answer::Normal, ..Default::default() });
    s.click("favorite");
    s.t.until("the heart", |cx| on(cx) != before);
}

#[gpui_kit::test]
fn a_person_has_no_play_button(cx: &mut TestAppContext) {
    let s = long(cx, PERSON);
    assert_eq!(label(s.t.cx, "details-title"), "Alex Actor");
    assert!(!there(s.t.cx, "play"));
    assert!(there(s.t.cx, "favorite"));
}

#[gpui_kit::test]
fn what_does_not_come_can_be_asked_for_again(cx: &mut TestAppContext) {
    let fake = trial::server();
    fake.rule(Rule { path: format!("/Items/{}", id(100)), answer: Answer::Status(500), ..Default::default() });
    let mut s = open(fake, 100, cx);
    assert!(!there(s.t.cx, "details-title"));
    s.fake.clear();
    s.click("again");
    s.t.until("the film", |cx| there(cx, "details-title"));
}

#[gpui_kit::test]
fn the_page_of_a_deleted_item_is_left(cx: &mut TestAppContext) {
    let mut s = harbor(cx);
    let fake = s.fake.clone();
    s.t.until("the socket", |_| fake.sockets() > 0);
    s.fake.push(json!({ "MessageType": "LibraryChanged", "Data": { "ItemsRemoved": [id(HARBOR)], "ItemsAdded": [], "ItemsUpdated": [], "FoldersAddedTo": [], "FoldersRemovedFrom": [] } }));
    s.hears("instead ");
}

/// Two hundred letters without a gap, in the smallest window.
#[gpui_kit::test]
fn a_very_long_name_stays_inside(cx: &mut TestAppContext) {
    let fake = trial::server();
    let name = "W".repeat(200);
    answers(&fake, &format!("/Items/{}", id(100)), json!({ "Id": id(100), "Name": name, "Type": "Movie", "MediaType": "Video", "UserData": {}, "RunTimeTicks": 60_000_000_000i64 }));
    let s = open(fake, 100, cx);
    s.t.cx.simulate_resize(size(px(960.), px(600.)));
    s.t.cx.run_until_parked();
    s.t.cx.update(|window, _| {
        assert!(window.find("details-title").bounds().right() <= px(960.));
        assert!(window.find("more").bounds().right() <= px(960.));
        assert!(window.find("play").visible());
    });
}

// ------------------------------------------------------------ versions, tracks, seasons

#[gpui_kit::test]
fn what_is_picked_is_what_plays(cx: &mut TestAppContext) {
    let mut s = harbor(cx);
    s.t.until("the tracks", |cx| there(cx, "pick-audio") && there(cx, "pick-version") && there(cx, "pick-subtitle"));
    let tracks = |cx: &mut VisualTestContext| label(cx, "pick-audio");
    let before = tracks(s.t.cx);
    s.click("pick-audio");
    let other = s.t.cx.update(|window, _| {
        let menu = window.within("popup-menu");
        (0..10usize).filter_map(|n| menu.try_find(n)).filter_map(|l| l.label().map(str::to_owned)).find(|l| !before.contains(l.as_str()) && !l.is_empty())
    });
    let other = other.expect("another sound track");
    s.t.cx.update(|window, cx| trial::choose(window, &other, cx));
    s.t.until("the other track", |cx| tracks(cx) != before);
    s.click("play");
    s.hears("audio Some(");
}

#[gpui_kit::test]
fn another_version_has_its_own_tracks(cx: &mut TestAppContext) {
    let mut s = harbor(cx);
    s.t.until("the versions", |cx| there(cx, "pick-version"));
    let before = label(s.t.cx, "pick-version");
    s.click("pick-version");
    let other = s.t.cx.update(|window, _| {
        let menu = window.within("popup-menu");
        (0..10usize).filter_map(|n| menu.try_find(n)).filter_map(|l| l.label().map(str::to_owned)).find(|l| !before.contains(l.as_str()) && !l.is_empty())
    });
    let other = other.expect("another version");
    s.t.cx.update(|window, cx| trial::choose(window, &other, cx));
    s.t.until("the other version", |cx| label(cx, "pick-version") != before);
}

#[gpui_kit::test]
fn from_season_to_season_in_the_same_place(cx: &mut TestAppContext) {
    let mut s = long(cx, SEASON_1);
    s.t.until("the seasons", |cx| there(cx, "season-after"));
    assert!(there(s.t.cx, "season-before"));
    s.click("season-after");
    s.hears(&format!("became {}", Route::Details(DetailsTarget::item(id(SEASON_2), None)).to_path()));
    s.t.until("the second season", |cx| label(cx, "pick-season").contains("Season 2"));
    // The keys lead back, and the list of seasons has both.
    s.t.cx.update(|window, cx| {
        let focus = s.t.page.read(cx).focus.clone();
        focus.focus(window, cx);
    });
    s.t.cx.simulate_keystrokes("alt-pageup");
    s.t.until("the first season", |cx| label(cx, "pick-season").contains("Season 1"));
    s.click("pick-season");
    s.t.cx.update(|window, cx| {
        assert!(trial::line(window, "Season 1").is_some());
        trial::choose(window, "Season 2", cx);
    });
    s.t.until("the second season again", |cx| label(cx, "pick-season").contains("Season 2"));
}

// ------------------------------------------------------------ about it

#[gpui_kit::test]
fn a_long_description_folds(cx: &mut TestAppContext) {
    let fake = trial::server();
    let text = "This is a sentence of a very long description. ".repeat(60);
    let film = |overview: &str| json!({ "Id": id(100), "Name": "Film", "Type": "Movie", "MediaType": "Video", "UserData": {}, "Overview": overview });
    answers(&fake, &format!("/Items/{}", id(100)), film(&text));
    let mut s = open(fake, 100, cx);
    let high = |cx: &mut VisualTestContext| cx.update(|window, _| window.find("overview").bounds().size.height);
    s.t.until("the button", |cx| there(cx, "overview-more"));
    let folded = high(s.t.cx);
    s.click("overview-more");
    s.t.until("all of it", |cx| high(cx) > folded * 1.5);
    s.show("overview-more");
    s.click("overview-more");
    s.t.until("less of it", |cx| high(cx) == folded);
    // A short one has no such button.
    s.fake.clear();
    answers(&s.fake, &format!("/Items/{}", id(100)), film("Short."));
    s.t.page.update(s.t.cx, |page, _| page.details.refresh());
    s.t.until("the short one", |cx| !there(cx, "overview-more") && there(cx, "overview"));
}

#[gpui_kit::test]
fn an_episode_that_was_not_seen_gives_nothing_away(cx: &mut TestAppContext) {
    let fake = trial::server();
    fake.more(24);
    let mut s = open(fake, EPISODES + 10, cx);
    s.t.page.update(s.t.cx, |page, _| page.session.settings.set_hide_spoilers(true));
    let subtitle = |cx: &mut VisualTestContext| label(cx, "details-subtitle");
    s.t.until("the cover", |cx| there(cx, "reveal") && !subtitle(cx).contains("Secret"));
    s.click("reveal");
    s.t.until("the title", |cx| subtitle(cx).contains("Secret") && !there(cx, "reveal"));
}

// ------------------------------------------------------------ lists

#[gpui_kit::test]
fn the_episodes_of_a_season(cx: &mut TestAppContext) {
    let mut s = long(cx, SEASON_1);
    s.show(("List0", 0usize));
    // The picture plays, the words open.
    s.t.cx.update(|window, cx| window.within(("List0", 0usize)).click("play-line", cx));
    s.hears("play Secret title 1x1");
    s.t.cx.update(|window, cx| {
        let line = window.find(("List0", 0usize)).bounds().size;
        window.click_at(("List0", 0usize), point(line.width / 2., line.height / 2.), cx);
    });
    s.hears(&format!("open {}", Route::Details(DetailsTarget::item(id(EPISODES + 1), None)).to_path()));
    // Only those in view are there, and the last one can be reached.
    assert!(!there(s.t.cx, ("List0", 23usize)));
    s.show(("List0", 23usize));
    // Its marks are on the line.
    let seen = |cx: &mut VisualTestContext| cx.update(|window, _| window.within(("List0", 23usize)).find("mark-played").label().map(str::to_owned));
    let before = seen(s.t.cx);
    s.t.cx.update(|window, cx| {
        // (The button comes with the pointer.)
        window.hover(("List0", 23usize), cx);
    });
    s.t.cx.update(|window, cx| window.within(("List0", 23usize)).click("mark-played", cx));
    s.t.until("the tick", |cx| seen(cx) != before);
}

/// Tab goes from a line to its marks, and only to those of the line it is on.
#[gpui_kit::test]
fn the_marks_of_a_line_are_reached_by_tab(cx: &mut TestAppContext) {
    let mut s = long(cx, SEASON_1);
    s.show(("List0", 0usize));
    let on = |cx: &mut VisualTestContext, n: usize| cx.update(|window, _| window.try_find(("List0", n)).is_some_and(|line| line.focused() == Some(true)));
    let marks = |cx: &mut VisualTestContext, n: usize| cx.update(|window, _| window.within(("List0", n)).find("row-more").visible());
    for _ in 0..60 {
        if on(s.t.cx, 0) {
            break;
        }
        s.t.cx.simulate_keystrokes("tab");
    }
    assert!(marks(s.t.cx, 0) && !marks(s.t.cx, 1));
    s.t.cx.simulate_keystrokes("tab tab tab");
    assert!(on(s.t.cx, 0));
    s.t.cx.simulate_keystrokes("tab");
    assert!(!on(s.t.cx, 0) && on(s.t.cx, 1) && !marks(s.t.cx, 0) && marks(s.t.cx, 1));
    assert_eq!(s.t.cx.update(|window, _| trial::nameless(window)), Vec::<String>::new());
}

/// The head of a page is higher than a low window: it is seen again, and the way down begins with
/// the card that is under it.
#[gpui_kit::test]
fn up_on_the_first_card_shows_the_head(cx: &mut TestAppContext) {
    let fake = trial::server();
    fake.more(24);
    let mut s = open(fake, SEASON_1, cx);
    let page = s.t.page.clone();
    s.t.cx.simulate_resize(size(px(960.), px(360.)));
    s.t.until("the episodes", |cx| page.read_with(cx, |page, _| !page.state.loading && page.lists.iter().any(|list| list.part().many > 0)));
    s.t.cx.run_until_parked();
    page.update_in(s.t.cx, |page, window, cx| page.focus.focus(window, cx));
    // The line with the keys, and whether it is seen as a whole.
    let lit = |cx: &mut VisualTestContext| {
        let view = page.read_with(cx, |page, _| page.scroll.bounds());
        cx.update(|window, _| {
            let line = (0..6usize).find(|n| window.try_find(("List0", *n)).is_some_and(|line| line.focused() == Some(true)))?;
            let at = window.find(("List0", line)).bounds();
            Some((line, at.top() >= view.top() && at.bottom() <= view.bottom()))
        })
    };
    let offset = |cx: &VisualTestContext| page.read_with(cx, |page, _| page.scroll.offset().y);
    s.t.cx.simulate_keystrokes("down down up");
    assert_eq!(lit(s.t.cx), Some((0, true)));
    assert!(offset(s.t.cx) < px(0.));
    s.t.cx.simulate_keystrokes("up");
    s.t.cx.run_until_parked();
    assert_eq!(offset(s.t.cx), px(0.));
    assert_ne!(lit(s.t.cx), Some((0, true)), "the head fills the window");
    for line in [0, 1] {
        s.t.cx.simulate_keystrokes("down");
        assert_eq!(lit(s.t.cx), Some((line, true)));
    }
}

/// Through lines, lines with headings, shelves and grids, and back.
#[gpui_kit::test]
fn the_arrows_go_through_all_lists(cx: &mut TestAppContext) {
    let fake = trial::server();
    fake.more(24);
    fake.harbor();
    for (n, lines) in [(SEASON_1, 24), (PLAYLIST, 3), (HARBOR, 0), (COLLECTION, 0), (LONG, 0)] {
        let mut s = open(fake.clone(), n, cx);
        let page = s.t.page.clone();
        s.t.until(&format!("all of {n}"), |cx| page.read_with(cx, |page, _| !page.state.loading && page.lists.iter().any(|list| list.part().many > 0)));
        s.t.cx.run_until_parked();
        page.update_in(s.t.cx, |page, window, cx| page.focus.focus(window, cx));
        let ids: Vec<_> = page.read_with(s.t.cx, |page, _| page.lists.iter().map(|list| (list.section.row.id.clone(), list.part().many)).collect());
        let mut press = |key: &str| {
            s.t.cx.simulate_keystrokes(key);
            let view = page.read_with(s.t.cx, |page, _| page.scroll.bounds());
            s.t.cx.update(|window, _| {
                let whole = |(id, n): &(String, usize)| {
                    let card = window.try_find((gpui_kit::SharedString::from(id.clone()), *n));
                    card.is_some_and(|card| card.focused() == Some(true) && card.bounds().top() >= view.top() && card.bounds().bottom() <= view.bottom())
                };
                ids.iter().flat_map(|(id, many)| (0..*many).map(move |n| (id.clone(), n))).find(whole)
            })
        };
        let mut seen: Vec<_> = vec![press("down").expect("a card")];
        loop {
            let next = press("down").unwrap_or_else(|| panic!("none after {seen:?}"));
            if seen.last() == Some(&next) {
                break;
            }
            seen.push(next);
        }
        let mut lists: Vec<_> = seen.iter().map(|(id, _)| id.clone()).collect();
        lists.dedup();
        let all: Vec<_> = ids.iter().filter(|(_, many)| *many > 0).map(|(id, _)| id.clone()).collect();
        assert_eq!(lists, all);
        assert!((0..lines).all(|n| seen.contains(&("List0".to_owned(), n))), "{seen:?}");
        let back: Vec<_> = (1..seen.len()).map(|_| press("up").expect("a card").0).collect();
        assert!(back.iter().rev().eq(seen[..seen.len() - 1].iter().map(|(id, _)| id)), "{back:?} after {seen:?}");
    }
}

#[gpui_kit::test]
fn people_and_similar_films_open(cx: &mut TestAppContext) {
    let mut s = harbor(cx);
    s.show(("Cast0", 0usize));
    s.t.cx.update(|window, cx| {
        let high = window.find(("Cast0", 0usize)).bounds().size.height;
        window.click_at(("Cast0", 0usize), point(px(60.), high - px(16.)), cx);
    });
    s.hears("open /details?id=");
    s.show(("Similar0", 0usize));
}

#[gpui_kit::test]
fn a_playlist_is_put_in_order(cx: &mut TestAppContext) {
    let fake = trial::server();
    fake.more(24);
    answers(&fake, &format!("/Playlists/{}/Users", id(PLAYLIST)), json!({ "UserId": "u", "CanEdit": true }));
    fake.rule(Rule { method: "POST", path: format!("/Playlists/{}/Items/", id(PLAYLIST)), answer: Answer::Status(204), delay: Duration::from_millis(300), ..Default::default() });
    let mut s = open(fake, PLAYLIST, cx);
    s.show(("List0", 2usize));
    let name = |cx: &mut VisualTestContext, n: usize| label(cx, ("List0", n));
    let (first, second) = (name(s.t.cx, 0), name(s.t.cx, 1));
    // With the pointer: the first one goes under the second.
    let (from, to) = s.t.cx.update(|window, _| {
        let grip = window.within(("List0", 0usize)).find("grip").bounds().center();
        let under = window.find(("List0", 1usize)).bounds();
        (grip, point(under.center().x, under.bottom() - px(8.)))
    });
    s.t.cx.simulate_mouse_move(from, None, Modifiers::default());
    s.t.cx.simulate_mouse_down(from, gpui_kit::MouseButton::Left, Modifiers::default());
    for step in 1..=8 {
        let at = from + (to - from) * (step as f32 / 8.);
        s.t.cx.simulate_mouse_move(at, gpui_kit::MouseButton::Left, Modifiers::default());
    }
    s.t.cx.simulate_mouse_up(to, gpui_kit::MouseButton::Left, Modifiers::default());
    s.t.until("the new order", |cx| name(cx, 0) == second && name(cx, 1) == first);
    let moved = |fake: &Fake| fake.seen().iter().filter(|r| r.path.contains("/Move/")).count();
    let fake = s.fake.clone();
    s.t.until("the request", |_| moved(&fake) == 1);
    // With the keys: back again.
    s.t.cx.update(|window, cx| window.within(("List0", 1usize)).click("grip", cx));
    s.t.cx.simulate_keystrokes("alt-up");
    s.t.until("the old order", |cx| name(cx, 0) == first);
}

#[gpui_kit::test]
fn a_part_that_did_not_come_says_so(cx: &mut TestAppContext) {
    let fake = trial::server();
    fake.more(24);
    fake.rule(Rule { path: format!("/Shows/{}/Episodes", id(LONG)), answer: Answer::Status(500), ..Default::default() });
    let mut s = open(fake, SEASON_1, cx);
    s.show("part-again");
    assert!(!there(s.t.cx, "again"), "said once");
    s.fake.clear();
    s.click("part-again");
    s.t.until("the episodes", |cx| !there(cx, "part-again"));
    s.show(("List0", 0usize));
}

#[gpui_kit::test]
fn scenes_start_where_they_are(cx: &mut TestAppContext) {
    let fake = trial::server();
    let film = json!({ "Id": id(100), "Name": "Film", "Type": "Movie", "MediaType": "Video", "UserData": {}, "RunTimeTicks": 60_000_000_000i64,
        "Chapters": [{ "StartPositionTicks": 0, "Name": "One", "ImageTag": "a" }, { "StartPositionTicks": 900_000_000, "Name": "Two", "ImageTag": "b" }] });
    answers(&fake, &format!("/Items/{}", id(100)), film);
    let mut s = open(fake, 100, cx);
    s.show(("Scenes0", 1usize));
    s.t.cx.update(|window, cx| {
        let high = window.find(("Scenes0", 1usize)).bounds().size.height;
        window.click_at(("Scenes0", 1usize), point(px(60.), high - px(16.)), cx);
    });
    s.hears("at Some(90)");
    // Should that take long, this scene says so: not the other, nor the button far above it.
    starts_slowly(&mut s);
    let (_, before) = signs(s.t.cx, "Scenes0", 2);
    s.click(("Scenes0", 1usize));
    assert_eq!(signs(s.t.cx, "Scenes0", 2), (vec![false, true], before));
    assert!(!s.t.cx.update(|_, cx| wait::is_on(&Clicked::Item(id(100)), cx)));
}

/// Nothing plays yet: the engine waits for the server with whatever is clicked.
fn starts_slowly(s: &mut Stage) {
    let page = s.t.page.clone();
    s.t.cx.update(|_, cx| {
        let told = cx.subscribe(&page, |_, said: &Said, cx| {
            if let Said::Play(start, clicked) = said {
                let id = start.items[start.index].id.clone();
                wait::plays(clicked, id.as_deref(), cx);
                wait::loads(id.as_deref(), cx);
            }
        });
        told.detach();
    });
}

/// Whether each of these has the sign, and where they and the names in them are.
fn signs(cx: &mut VisualTestContext, list: &'static str, many: usize) -> (Vec<bool>, Vec<Bounds<Pixels>>) {
    let all = |window: &mut Window| (0..many).map(|n| (window.within((list, n)).try_find("waits").is_some(), window.find((list, n)).bounds())).unzip();
    cx.update(|window, _| all(window))
}

/// The lines of a playlist have no picture, and its films can take as long as others.
#[gpui_kit::test]
fn a_line_says_that_its_start_takes_long(cx: &mut TestAppContext) {
    let fake = trial::server();
    fake.more(24);
    answers(&fake, &format!("/Playlists/{}/Users", id(PLAYLIST)), json!({ "UserId": "u", "CanEdit": true }));
    for handles in [true, false] {
        if !handles {
            answers(&fake, &format!("/Playlists/{}/Users", id(PLAYLIST)), json!({ "UserId": "u", "CanEdit": false }));
        }
        let mut s = open(fake.clone(), PLAYLIST, cx);
        s.show(("List0", 2usize));
        let grip = |cx: &mut VisualTestContext| cx.update(|window, _| window.within(("List0", 1usize)).try_find("grip").is_some());
        s.t.until("the handles", |cx| grip(cx) == handles);
        starts_slowly(&mut s);
        let (none, before) = signs(s.t.cx, "List0", 3);
        assert_eq!(none, [false; 3]);
        s.click(("List0", 1usize));
        assert_eq!(signs(s.t.cx, "List0", 3), (vec![false, true, false], before), "{handles}");
        // Over the button that shows only under the pointer: it covers no number and no time.
        let centers = s.t.cx.update(|window, _| ["waits", "row-more"].map(|id| window.within(("List0", 1usize)).find(id).bounds().center()));
        assert_eq!(centers[0], centers[1]);
        s.t.cx.update(|_, cx| wait::loads(None, cx));
        s.t.cx.run_until_parked();
        assert_eq!(signs(s.t.cx, "List0", 3).0, [false; 3]);
    }
}

#[gpui_kit::test]
fn subtitles_are_looked_for_in_a_dialog(cx: &mut TestAppContext) {
    let mut s = harbor(cx);
    s.t.until("the subtitles", |cx| there(cx, "pick-subtitle"));
    s.click("pick-subtitle");
    s.t.cx.update(|window, cx| trial::choose(window, "Find subtitles…", cx));
    s.t.until("the finder", |cx| there(cx, "finder") && cx.update(|window, cx| window.has_active_dialog(cx)));
    s.t.cx.simulate_keystrokes("escape");
    s.t.until("the end of it", |cx| cx.update(|window, cx| !window.has_active_dialog(cx)));
}

#[gpui_kit::test]
fn the_picture_at_the_top_goes_when_nobody_wants_it(cx: &mut TestAppContext) {
    let mut s = harbor(cx);
    let page = s.t.page.clone();
    let shown = |cx: &mut VisualTestContext| page.read_with(cx, |page, _| page.head.as_ref().is_some_and(|h| h.pictures.backdrop.shown && !h.pictures.backdrops.is_empty()));
    s.t.until("the picture", shown);
    s.t.page.update(s.t.cx, |page, _| page.session.settings.set_details_banner(false));
    s.t.until("no picture", |cx| !shown(cx));
}
