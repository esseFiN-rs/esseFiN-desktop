use core::prelude::v1::test;
use std::time::Duration;

use essefin_engine::jellyfin::library::Library;
use essefin_engine::jellyfin::route::{LibraryKind, Route};
use essefin_engine::rules::problem::LoadProblem;
use essefin_engine::settings::app::PictureSize;
use fake_server::{Answer, Fake, Rule};
use gpui_kit::component::WindowExt as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, Modifiers, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, point, px, size};

use super::LibraryPage;
use crate::look::wait::{self, Clicked};
use crate::pages::Said;
use crate::trial::{self, Trial};

const FILMS: u32 = 15;
/// The tab of a library of films.
const GENRES: u8 = 4;

fn id(n: u32) -> String {
    format!("{n:032x}")
}

fn library(kind: LibraryKind, n: u32, tab: u8) -> Route {
    Route::Library { kind, parent_id: Some(id(n)), collection_type: None, tab: Some(tab) }
}

fn open<'a>(fake: &Fake, route: Route, cx: &'a mut TestAppContext) -> Trial<'a, LibraryPage> {
    let session = trial::session(fake);
    let library = Library::open(session.clone(), &route).expect("a library");
    trial::page(cx, |window, cx| LibraryPage::new(session, library, window, cx))
}

/// So many films in a library, all of them told of.
fn films<'a>(fake: &Fake, many: u32, cx: &'a mut TestAppContext) -> Trial<'a, LibraryPage> {
    fake.many(many);
    let mut t = open(fake, library(LibraryKind::Movies, FILMS, 0), cx);
    t.until("the first films", |cx| shows(cx, 0));
    t
}

/// On the words under the picture: over it are buttons.
fn click_words(cx: &mut VisualTestContext, card: impl Into<gpui_kit::ElementId>) {
    let card = card.into();
    cx.update(|window, cx| {
        let high = window.find(card.clone()).bounds().size.height;
        window.click_at(card, gpui_kit::point(px(30.), high - px(20.)), cx);
    });
}

/// Card `n` is on the screen.
fn shows(cx: &mut VisualTestContext, n: usize) -> bool {
    cx.update(|window, _| window.try_find(("card", n)).is_some_and(|card| card.visible()))
}

fn there(cx: &mut VisualTestContext, what: impl Into<gpui_kit::ElementId>) -> bool {
    cx.update(|window, _| window.try_find(what).is_some())
}

fn said(page: &Entity<LibraryPage>, cx: &mut VisualTestContext) -> std::rc::Rc<std::cell::RefCell<Vec<String>>> {
    let heard = std::rc::Rc::<std::cell::RefCell<Vec<String>>>::default();
    let into = heard.clone();
    cx.update(|_, cx| {
        cx.subscribe(page, move |_, said: &Said, _| {
            into.borrow_mut().push(match said {
                Said::Open(route) => route.to_path(),
                Said::Asks => return,
                Said::Play(start, _) => format!("play {} from {}", start.items.len(), start.index),
                Said::Queue(items) => format!("queue {}", items.len()),
                Said::Mix(id) => format!("mix {id}"),
                Said::Add(what) => format!("add {} to {:?}", what.adding.count(), what.adding.to),
                Said::Menu(asked) => format!("menu {}", asked.item.name.clone().unwrap_or_default()),
                Said::Colour(_) => "colour".into(),
                Said::Became(_) | Said::Instead(_) => "another page".into(),
            });
        })
        .detach();
    });
    heard
}

fn name(page: &LibraryPage, n: usize) -> String {
    page.state.items.get(n).and_then(|i| i.name.clone()).unwrap_or_default()
}

/// LIB-004: for those who want it.
#[gpui_kit::test]
fn pictures_behind_the_page_take_turns(cx: &mut TestAppContext) {
    let fake = trial::server();
    let session = trial::session(&fake);
    session.settings.set_enable_backdrops(true);
    let library = Library::open(session.clone(), &library(LibraryKind::Movies, 10, 0)).unwrap();
    let mut t = trial::page(cx, |window, cx| LibraryPage::new(session, library, window, cx));
    t.until("a picture", |cx| there(cx, "behind"));
    let page = t.page.clone();
    let turn = page.read_with(t.cx, |page, _| page.behind.at());
    t.cx.executor().advance_clock(Duration::from_secs(10));
    t.until("the next one", |cx| page.read_with(cx, |page, _| page.behind.at()) == turn + 1);
}

// ---------------------------------------------------------------- the grid

#[gpui_kit::test]
fn the_last_of_many_films_can_be_reached(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = films(&fake, 500, cx);
    assert!(!shows(t.cx, 499), "only what is on the screen is drawn");
    let page = t.page.clone();
    assert_eq!(page.read_with(t.cx, |page, _| page.state.items.len()), 500);
    page.update(t.cx, |page, cx| page.scroll_to(499, cx));
    t.until("the last film", |cx| shows(cx, 499));
}

#[gpui_kit::test]
fn a_card_opens_its_film(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = films(&fake, 3, cx);
    let heard = said(&t.page, t.cx);
    click_words(t.cx, ("card", 1usize));
    t.until("the route", |_| !heard.borrow().is_empty());
    assert!(heard.borrow()[0].contains("details"), "{heard:?}");
}

#[gpui_kit::test]
fn a_failure_is_shown_and_can_be_asked_again(cx: &mut TestAppContext) {
    let fake = trial::server();
    fake.many(5);
    fake.rule(Rule { path: "/Items".into(), answer: Answer::Status(500), ..Default::default() });
    let mut t = open(&fake, library(LibraryKind::Movies, FILMS, 0), cx);
    t.until("the problem", |cx| there(cx, "again"));
    // There is nothing to put in order.
    let ways = ["sort", "filter", "look"];
    assert!(ways.iter().all(|way| !there(t.cx, *way)));
    fake.clear();
    t.cx.update(|window, cx| window.click("again", cx));
    t.until("the films", |cx| shows(cx, 4) && !there(cx, "again"));
    assert!(ways.iter().all(|way| there(t.cx, *way)));
    // Something new did not come, and the films are still there.
    t.page.update(t.cx, |page, cx| {
        page.state.problem = Some(LoadProblem::NoAnswer);
        cx.notify();
    });
    t.cx.run_until_parked();
    assert!(there(t.cx, "again") && ways.iter().all(|way| there(t.cx, *way)));
}

#[gpui_kit::test]
fn an_empty_library_says_so(cx: &mut TestAppContext) {
    let fake = trial::server();
    fake.many(1);
    fake.rule(Rule { path: "/Items".into(), answer: Answer::Json(serde_json::json!({ "Items": [], "TotalRecordCount": 0, "StartIndex": 0 })), ..Default::default() });
    let mut t = open(&fake, library(LibraryKind::Movies, FILMS, 0), cx);
    t.until("the words", |cx| there(cx, "nothing"));
    assert!(!there(t.cx, "show-all"));
}

/// It is not empty: the filters leave nothing of it.
#[gpui_kit::test]
fn filters_that_leave_nothing_can_be_reset_there(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = films(&fake, 5, cx);
    let page = t.page.clone();
    let none = Answer::Json(serde_json::json!({ "Items": [], "TotalRecordCount": 0, "StartIndex": 0 }));
    fake.rule(Rule { path: "/Items".into(), answer: none, ..Default::default() });
    page.update(t.cx, |page, _| page.library.pick_filter(&page.state.filters.groups[0].choices[0].id));
    t.until("the words", |cx| there(cx, "nothing") && there(cx, "show-all"));
    let text = page.read_with(t.cx, |page, _| page.state.nothing.unwrap().1);
    assert_eq!(text, "MessageNothingMatches");
    fake.clear();
    t.cx.update(|window, cx| window.click("show-all", cx));
    t.until("the films", |cx| shows(cx, 4) && !there(cx, "show-all"));
    assert!(!page.read_with(t.cx, |page, _| page.state.buttons.reset));
}

/// A name of 200 letters, one film, and a small window.
#[gpui_kit::test]
fn the_buttons_stay_in_a_narrow_window(cx: &mut TestAppContext) {
    let fake = trial::server();
    let t = films(&fake, 40, cx);
    t.page.update(t.cx, |page, cx| {
        page.state.title = essefin_engine::jellyfin::rows::Title::Text("A very long name ".repeat(12));
        cx.notify();
    });
    t.cx.simulate_resize(size(px(700.), px(500.)));
    t.cx.run_until_parked();
    let right = t.cx.update(|window, _| window.find("look").bounds().right());
    assert!(right <= px(700. - 24.), "{right:?}");
}

// ------------------------------------------------------------- the toolbar

#[gpui_kit::test]
fn another_order_shows_other_films_first(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = films(&fake, 60, cx);
    let page = t.page.clone();
    let before = page.read_with(t.cx, |page, _| name(page, 0));
    t.cx.update(|window, cx| window.click("sort", cx));
    t.until("the orders", |cx| there(cx, "sort-menu"));
    t.cx.update(|window, cx| window.within("sort-menu").click("sort:0", cx));
    t.until("the last one first", |cx| page.read_with(cx, |page, _| !page.state.loading && name(page, 0) != before));
}

#[gpui_kit::test]
fn several_filters_are_picked_in_one_go(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = films(&fake, 60, cx);
    let page = t.page.clone();
    assert!(!there(t.cx, "reset-filters"));
    t.cx.update(|window, cx| window.click("filter", cx));
    t.until("the filters", |cx| there(cx, "filter-menu"));
    let choice = |page: &LibraryPage, n: usize| page.state.filters.groups[0].choices[n].id.clone();
    let (played, favourite) = page.read_with(t.cx, |page, _| (choice(page, 0), choice(page, 2)));
    t.cx.update(|window, cx| window.within("filter-menu").click(gpui_kit::ElementId::from(gpui_kit::SharedString::from(played)), cx));
    t.until("six films", |cx| page.read_with(cx, |page, _| page.state.total == Some(6)));
    assert!(there(t.cx, "filter-menu"), "it stays open for the next one");
    t.cx.update(|window, cx| window.within("filter-menu").click(gpui_kit::ElementId::from(gpui_kit::SharedString::from(favourite)), cx));
    t.until("three of them", |cx| page.read_with(cx, |page, _| page.state.total == Some(3)));
    t.cx.update(|window, cx| window.press("escape", cx));
    t.until("the button", |cx| !there(cx, "filter-menu") && there(cx, "reset-filters"));
    t.cx.update(|window, cx| window.click("reset-filters", cx));
    t.until("all", |cx| page.read_with(cx, |page, _| page.state.total == Some(60)));
}

#[gpui_kit::test]
fn another_tab_and_back_to_the_same_place(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = films(&fake, 300, cx);
    let page = t.page.clone();
    page.update(t.cx, |page, cx| page.scroll_to(200, cx));
    t.until("film 200", |cx| shows(cx, 200));
    t.cx.update(|window, cx| window.click(("library-tab", 2usize), cx));
    t.until("the favourites", |cx| page.read_with(cx, |page, _| page.state.tab == 2 && !page.state.loading));
    assert!(!shows(t.cx, 200));
    t.cx.update(|window, cx| window.click(("library-tab", 0usize), cx));
    t.until("film 200 again", |cx| shows(cx, 200));
}

#[gpui_kit::test]
fn all_of_it_is_played_or_shuffled(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = films(&fake, 30, cx);
    let heard = said(&t.page, t.cx);
    t.cx.update(|window, cx| window.click("play-all", cx));
    t.until("it plays", |_| heard.borrow().iter().any(|s| s.starts_with("play")));
    heard.borrow_mut().clear();
    t.cx.update(|window, cx| window.click("shuffle-all", cx));
    t.until("it is shuffled", |_| heard.borrow().iter().any(|s| s.starts_with("play")));
}

// ------------------------------------------------- letters, pages and typing

#[gpui_kit::test]
fn a_letter_shows_what_begins_with_it(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = films(&fake, 52, cx);
    let page = t.page.clone();
    t.cx.update(|window, cx| window.click(("letter", 18usize), cx));
    t.until("what begins with R", |cx| page.read_with(cx, |page, _| page.state.total == Some(2) && name(page, 0).starts_with('R')));
    t.cx.update(|window, cx| window.click(("letter", 18usize), cx));
    t.until("all", |cx| page.read_with(cx, |page, _| page.state.total == Some(52)));
    t.cx.simulate_resize(size(px(1280.), px(440.)));
    t.cx.run_until_parked();
    assert!(t.cx.update(|window, _| window.try_find(("letter", 0usize)).is_none()), "too low for them");
}

#[gpui_kit::test]
fn typing_a_name_goes_there(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = films(&fake, 500, cx);
    assert!(!shows(t.cx, 498));
    let place = t.page.read_with(t.cx, |page, _| page.focus.clone());
    t.cx.update(|window, cx| place.focus(window, cx));
    t.cx.simulate_keystrokes("t");
    assert!(there(t.cx, "typed"));
    t.cx.executor().advance_clock(Duration::from_millis(2100));
    let page = t.page.clone();
    t.until("what begins with T", |cx| page.read_with(cx, |page, _| (0..500).any(|n| name(page, n).starts_with("T "))) && {
        let first = page.read_with(cx, |page, _| (0..500).find(|n| name(page, *n).starts_with("T ")).unwrap());
        shows(cx, first)
    });
    assert!(!there(t.cx, "typed"));
}

#[gpui_kit::test]
fn who_wants_pages_turns_them(cx: &mut TestAppContext) {
    let fake = trial::server();
    fake.many(50);
    let session = trial::session(&fake);
    session.settings.set("libraryPageSize", Some("20"), false);
    let route = library(LibraryKind::Movies, FILMS, 0);
    let library = Library::open(session.clone(), &route).unwrap();
    let mut t = trial::page(cx, |window, cx| LibraryPage::new(session, library, window, cx));
    t.until("the first page", |cx| shows(cx, 0) && there(cx, "page-on"));
    let page = t.page.clone();
    let first = page.read_with(t.cx, |page, _| name(page, 0));
    t.cx.update(|window, cx| window.click("page-on", cx));
    t.until("the second page", |cx| page.read_with(cx, |page, _| !page.state.loading && !name(page, 0).is_empty() && name(page, 0) != first));
    t.cx.update(|window, cx| window.click("page-back", cx));
    t.until("the first page again", |cx| page.read_with(cx, |page, _| !page.state.loading && name(page, 0) == first));
}

// ------------------------------------------------------- a list, and shelves

#[gpui_kit::test]
fn it_can_be_a_list(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = films(&fake, 300, cx);
    t.cx.update(|window, cx| window.click("look", cx));
    t.until("the looks", |cx| there(cx, "look-menu"));
    let list = t.page.read_with(t.cx, |page, _| page.state.looks.choices().nth(1).unwrap().id.clone());
    t.cx.update(|window, cx| window.within("look-menu").click(gpui_kit::ElementId::from(gpui_kit::SharedString::from(list)), cx));
    t.until("rows", |cx| cx.update(|window, _| window.try_find(("row", 0usize)).is_some()) && !shows(cx, 0));
    let heard = said(&t.page, t.cx);
    t.cx.update(|window, cx| {
        window.press("escape", cx);
        window.click(("row", 1usize), cx);
    });
    t.until("the route", |_| heard.borrow().iter().any(|s| s.contains("details")));
}

/// The buttons of a row come after it, for as long as the keys are there. With the mouse nothing
/// is different.
#[gpui_kit::test]
fn tab_goes_through_the_buttons_of_a_row(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = films(&fake, 300, cx);
    t.page.update(t.cx, |page, _| page.library.pick_look("mode:list"));
    t.until("rows", |cx| there(cx, ("row", 0usize)) && !shows(cx, 0));
    let on = |cx: &mut VisualTestContext, n: usize| cx.update(|window, _| window.find(("row", n)).focused() == Some(true));
    let marks = |cx: &mut VisualTestContext, n: usize| cx.update(|window, _| window.within(("row", n)).find("row-more").visible());
    t.cx.update(|window, cx| window.hover(("row", 3usize), cx));
    for _ in 0..40 {
        if on(t.cx, 0) {
            break;
        }
        assert!(!marks(t.cx, 0));
        t.cx.simulate_keystrokes("tab");
    }
    let (name, role) = t.cx.update(|window, _| {
        let row = window.find(("row", 0usize));
        (row.label().unwrap_or_default().to_owned(), row.role())
    });
    assert_eq!(name, t.page.read_with(t.cx, |page, _| self::name(page, 0)));
    assert_eq!(role, Some(gpui_kit::Role::ListItem));
    assert!(marks(t.cx, 0) && !marks(t.cx, 1));
    // Seen, a favourite, and the menu: Enter does what a click does.
    t.cx.simulate_keystrokes("tab tab");
    assert!(on(t.cx, 0) && marks(t.cx, 0));
    let sent = || fake.seen().iter().filter(|r| r.method == "POST" && r.path.starts_with("/UserFavoriteItems/")).count();
    t.cx.update(|window, cx| window.press("enter", cx));
    t.until("the mark", |_| sent() == 1);
    assert!(on(t.cx, 0));
    t.cx.simulate_keystrokes("tab tab");
    assert!(!on(t.cx, 0) && on(t.cx, 1) && !marks(t.cx, 0) && marks(t.cx, 1));
    // Letters still go to a title.
    t.cx.simulate_keystrokes("t");
    assert!(there(t.cx, "typed"));
    let heard = said(&t.page, t.cx);
    t.cx.update(|window, cx| window.press("enter", cx));
    t.until("the film", |_| heard.borrow().iter().any(|s| s.contains("details")));
    t.cx.update(|window, cx| window.hover(("row", 3usize), cx));
    assert!(!marks(t.cx, 1));
}

/// Tab brings what it gets to into view.
#[gpui_kit::test]
fn tab_scrolls_to_the_card(cx: &mut TestAppContext) {
    let fake = trial::server();
    let t = films(&fake, 300, cx);
    assert!(!shows(t.cx, 60));
    for _ in 0..90 {
        t.cx.simulate_keystrokes("tab");
    }
    assert!(!shows(t.cx, 0));
}

#[gpui_kit::test]
fn what_takes_the_keys_has_a_name(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = films(&fake, 300, cx);
    let nameless = |t: &mut Trial<LibraryPage>| t.cx.update(|window, _| trial::nameless(window));
    assert_eq!(nameless(&mut t), Vec::<String>::new());
    t.cx.update(|window, cx| window.click("look", cx));
    t.until("the looks", |cx| there(cx, "look-menu"));
    assert_eq!(nameless(&mut t), Vec::<String>::new());
    t.cx.simulate_keystrokes("escape");
    t.page.update(t.cx, |page, _| page.library.pick_look("mode:list"));
    t.until("rows", |cx| there(cx, ("row", 0usize)) && !shows(cx, 0));
    assert_eq!(nameless(&mut t), Vec::<String>::new());
}

/// Also when it lies further down: not just so far that it can be seen.
#[gpui_kit::test]
fn a_place_is_put_at_the_top(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = films(&fake, 500, cx);
    let page = t.page.clone();
    let first = t.cx.update(|window, _| window.find(("card", 0usize)).bounds().top());
    page.update(t.cx, |page, cx| page.scroll_to(300, cx));
    t.until("film 300", |cx| shows(cx, 300));
    let top = t.cx.update(|window, _| window.find(("card", 300usize)).bounds().top());
    assert!((top - first).abs() < px(2.), "{top:?} instead of {first:?}");
}

/// Another look, or a window of another width: the same films are in view.
#[gpui_kit::test]
fn what_is_looked_at_stays_in_view(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = films(&fake, 500, cx);
    let page = t.page.clone();
    page.update(t.cx, |page, cx| page.scroll_to(300, cx));
    t.until("film 300", |cx| shows(cx, 300));
    t.cx.simulate_resize(size(px(700.), px(800.)));
    t.until("film 300 in a narrow window", |cx| shows(cx, 300));
    t.cx.simulate_resize(size(px(1280.), px(800.)));
    t.until("film 300 again", |cx| shows(cx, 300));
    page.update(t.cx, |page, _| page.library.pick_look("mode:list"));
    t.until("its row", |cx| cx.update(|window, _| window.try_find(("row", 300usize)).is_some_and(|row| row.visible())));
    page.update(t.cx, |page, _| page.library.pick_look("mode:grid"));
    t.until("its card", |cx| shows(cx, 300));
}

/// Larger or smaller pictures: the same films are in view, and the server is asked for pictures that
/// are as large as they are drawn.
#[gpui_kit::test]
fn pictures_of_another_size_stay_at_the_same_film(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = films(&fake, 500, cx);
    let page = t.page.clone();
    page.update(t.cx, |page, cx| page.scroll_to(300, cx));
    t.until("film 300", |cx| shows(cx, 300));
    let usual = (columns(&t), page.read_with(t.cx, |page, _| page.frame.picture));
    for (pictures, fewer) in [(PictureSize::VeryLarge, true), (PictureSize::Small, false), (PictureSize::Normal, false)] {
        page.update(t.cx, |page, cx| {
            page.session.settings.app().set_picture_size(pictures);
            cx.notify();
        });
        t.until("film 300", |cx| shows(cx, 300));
        let (now, picture) = (columns(&t), page.read_with(t.cx, |page, _| page.frame.picture));
        match pictures {
            PictureSize::Normal => assert_eq!((now, picture), usual),
            _ => assert_eq!((now < usual.0, now > usual.0, picture.width > usual.1.width), (fewer, !fewer, fewer), "{pictures:?}"),
        }
        let url = page.read_with(t.cx, |page, _| super::drawn(picture.width, 2., |draw| page.state.card(&page.session, 300, draw)).unwrap().image_url.unwrap());
        assert!(url.contains(&format!("={}&", (picture.width * 2.).round())) || url.contains(&format!("={}&", (picture.width * 2.).ceil())), "{url} for {picture:?}");
    }
}

/// Rows of them too, also those that are there already.
#[gpui_kit::test]
fn rows_get_pictures_of_another_size(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = open(&fake, library(LibraryKind::Movies, 1, 1), cx);
    let page = t.page.clone();
    t.until("the rows", |cx| page.read_with(cx, |page, _| !page.shelves.shelves.is_empty() && !page.state.loading));
    let first = page.read_with(t.cx, |page, _| page.shelves.shelves[0].id.clone());
    let card = |t: &mut Trial<LibraryPage>| {
        page.update(t.cx, |_, cx| cx.notify());
        t.cx.run_until_parked();
        t.cx.update(|window, _| window.find((first.clone(), 0usize)).bounds().size.width)
    };
    let before = card(&mut t);
    page.read_with(t.cx, |page, _| page.session.settings.app().set_picture_size(PictureSize::Large));
    let wide = (f32::from(before) - 2. * super::RIM) * 1.25 + 2. * super::RIM;
    assert_eq!(card(&mut t), px(wide.round()));
}

#[gpui_kit::test]
fn suggestions_are_rows_of_cards(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = open(&fake, library(LibraryKind::Movies, 1, 1), cx);
    let page = t.page.clone();
    t.until("the rows", |cx| page.read_with(cx, |page, _| !page.shelves.shelves.is_empty()));
    let first = page.read_with(t.cx, |page, _| page.shelves.shelves[0].id.clone());
    let heard = said(&page, t.cx);
    click_words(t.cx, (first, 0usize));
    t.until("the route", |_| heard.borrow().iter().any(|s| s.contains("details")));
}

/// The arrows depend on how wide the row turned out, which is only known once it stands there.
#[gpui_kit::test]
fn a_row_that_became_too_long_has_arrows(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = open(&fake, library(LibraryKind::Movies, 1, 1), cx);
    let page = t.page.clone();
    t.cx.simulate_resize(size(px(4000.), px(800.)));
    t.until("the rows", |cx| page.read_with(cx, |page, _| !page.shelves.shelves.is_empty()));
    t.until("room for all", |cx| !there(cx, ("on", 0usize)));
    t.cx.simulate_resize(size(px(960.), px(600.)));
    t.cx.run_until_parked();
    assert!(there(t.cx, ("on", 0usize)));
    t.cx.simulate_resize(size(px(4000.), px(800.)));
    t.cx.run_until_parked();
    assert!(!there(t.cx, ("on", 0usize)));
}

/// The server is asked for all of them first. The sign is in the place of the icon, and what was
/// clicked last is what plays.
#[gpui_kit::test]
fn playing_all_says_that_it_takes_long(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = films(&fake, 40, cx);
    let page = t.page.clone();
    let heard = said(&page, t.cx);
    fake.rule(Rule { path: "/Items?limit=300".into(), delay: Duration::from_secs(3), ..Default::default() });
    let buttons = ["play-all", "shuffle-all"];
    let waits = |cx: &mut VisualTestContext| buttons.map(|id| cx.update(|_, cx| wait::is_on(&Clicked::Button(page.entity_id(), id), cx)));
    let places = |cx: &mut VisualTestContext| ["play-all", "shuffle-all", "look"].map(|id| cx.update(|window, _| window.find(id).bounds()));
    let before = places(t.cx);
    for (id, now) in [("play-all", [true, false]), ("shuffle-all", [false, true])] {
        t.cx.update(|window, cx| window.click(id, cx));
        t.cx.executor().advance_clock(Duration::from_millis(250));
        t.cx.run_until_parked();
        assert_eq!(waits(t.cx), [false; 2], "{id}");
        t.cx.executor().advance_clock(Duration::from_millis(100));
        t.cx.run_until_parked();
        assert_eq!((waits(t.cx), places(t.cx)), (now, before), "{id}");
    }
    t.until("the films", |_| heard.borrow().iter().any(|said| said.starts_with("play")));
    assert_eq!(waits(t.cx), [false; 2]);
    std::thread::sleep(Duration::from_millis(500));
    t.cx.run_until_parked();
    assert_eq!(heard.borrow().iter().filter(|said| said.starts_with("play")).count(), 1, "{:?}", heard.borrow());
}

// --------------------------------------------------------------- selecting

#[gpui_kit::test]
fn several_are_marked_at_once(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = films(&fake, 9, cx);
    let page = t.page.clone();
    let heard = said(&page, t.cx);
    t.cx.update(|window, cx| {
        window.click_with_modifiers(("card", 1usize), Modifiers::secondary_key(cx), cx);
    });
    t.until("the bar", |cx| there(cx, "selection"));
    // From now on a click selects.
    t.cx.update(|window, cx| window.click(("card", 2usize), cx));
    t.until("two", |cx| page.read_with(cx, |page, _| page.state.selection.count() == 2));
    assert!(heard.borrow().is_empty(), "{heard:?}");
    t.cx.update(|window, cx| window.click("markplayed", cx));
    let sent = |fake: &Fake| fake.seen().iter().filter(|r| r.method == "POST" && r.path.contains("/UserPlayedItems")).count();
    t.until("both sent", |_| sent(&fake) == 2);
    assert!(!there(t.cx, "selection"));
}

/// It lies over the foot of the list. Nothing moves when it comes or goes, and the last films can be
/// brought out from under it.
#[gpui_kit::test]
fn the_bar_leaves_room_for_the_last_films(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = films(&fake, 60, cx);
    let page = t.page.clone();
    let offset = |t: &Trial<LibraryPage>| page.read_with(t.cx, |page, _| page.scroll.offset().y);
    let to_the_end = |t: &mut Trial<LibraryPage>| {
        let position = page.read_with(t.cx, |page, _| page.scroll.bounds().center());
        t.cx.simulate_event(ScrollEvent { position, delta: ScrollDelta::Pixels(point(px(0.), px(-20_000.))), ..Default::default() });
        t.cx.run_until_parked();
    };
    for (look, film) in [("mode:grid", "card"), ("mode:list", "row")] {
        page.update(t.cx, |page, _| page.library.pick_look(look));
        t.until(look, |cx| cx.update(|window, _| window.try_find((film, 0usize)).is_some() || window.try_find((film, 59usize)).is_some()));
        to_the_end(&mut t);
        let before = offset(&t);
        page.update(t.cx, |page, _| page.library.select(59));
        t.until("the bar", |cx| there(cx, "selection"));
        assert_eq!(offset(&t), before, "{look}");
        to_the_end(&mut t);
        let (last, bar) = t.cx.update(|window, _| (window.find((film, 59usize)).bounds().bottom(), window.find("selection").bounds().top()));
        assert!(last <= bar, "{look}: {last:?} is under {bar:?}");
        page.update(t.cx, |page, _| page.library.stop_selecting());
        t.until("no bar", |cx| !there(cx, "selection"));
        assert_eq!(offset(&t), before, "{look}");
    }
}

/// Far down in a large library the server is asked once for what is there, however often the page is
/// drawn until it answers.
#[gpui_kit::test]
fn what_is_looked_at_is_asked_for_once(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = films(&fake, 500, cx);
    let page = t.page.clone();
    for (look, film) in [("mode:grid", "card"), ("mode:list", "row")] {
        page.update(t.cx, |page, _| page.library.pick_look(look));
        t.until(look, |cx| cx.update(|window, _| window.try_find((film, 0usize)).is_some() || window.try_find((film, 250usize)).is_some()));
        fake.clear();
        fake.rule(Rule { path: "/Items".into(), delay: Duration::from_millis(400), ..Default::default() });
        let n = if look == "mode:grid" { 250 } else { 450 };
        page.update(t.cx, |page, cx| page.scroll_to(n, cx));
        let redrawn = page.clone();
        t.until("that film", |cx| {
            redrawn.update(cx, |_, cx| cx.notify());
            cx.update(|window, _| window.try_find((film, n)).is_some())
        });
        let mut asked: Vec<_> = fake.seen().iter().filter(|r| r.path == "/Items").map(|r| r.query.clone()).collect();
        let all = asked.len();
        asked.sort();
        asked.dedup();
        assert_eq!(asked.len(), all, "{look}");
    }
}

/// There may be thousands of them, and the list has them too.
#[gpui_kit::test]
fn the_heights_are_not_copied_for_every_picture(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = films(&fake, 60, cx);
    let page = t.page.clone();
    for selects in [false, true] {
        if selects {
            page.update(t.cx, |page, _| page.library.select(0));
            t.until("the bar", |cx| there(cx, "selection"));
        }
        let heights = |t: &Trial<LibraryPage>| page.read_with(t.cx, |page, _| page.frame.sizes.as_ptr());
        let before = heights(&t);
        for _ in 0..3 {
            page.update(t.cx, |_, cx| cx.notify());
            t.cx.run_until_parked();
        }
        assert_eq!(heights(&t), before, "{selects}");
    }
}

#[gpui_kit::test]
fn deleting_asks_first_and_escape_keeps_them(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = films(&fake, 9, cx);
    t.cx.update(|window, cx| window.click_with_modifiers(("card", 1usize), Modifiers::secondary_key(cx), cx));
    t.until("the bar", |cx| there(cx, "delete"));
    t.cx.update(|window, cx| window.click("delete", cx));
    t.until("the question", |cx| cx.update(|window, cx| window.has_active_dialog(cx)));
    t.cx.update(|window, cx| window.press("escape", cx));
    t.until("no question", |cx| cx.update(|window, cx| !window.has_active_dialog(cx)));
    assert!(there(t.cx, "selection"), "they are still selected");
    let page = t.page.read_with(t.cx, |page, _| page.focus.clone());
    t.cx.update(|window, cx| {
        page.focus(window, cx);
        window.dispatch_action(Box::new(crate::shell::GoBack), cx);
    });
    t.until("no bar", |cx| !there(cx, "selection"));
    assert!(!fake.seen().iter().any(|r| r.method == "DELETE"));
}

#[gpui_kit::test]
fn an_old_list_never_shows_in_the_new_one(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = films(&fake, 300, cx);
    let page = t.page.clone();
    page.update(t.cx, |page, cx| page.scroll_to(250, cx));
    fake.rule(Rule { path: "/Items".into(), delay: Duration::from_millis(80), ..Default::default() });
    page.update(t.cx, |page, _| {
        page.library.pick_letter("B");
        page.library.pick_letter("C");
    });
    t.until("what begins with C", |cx| page.read_with(cx, |page, _| !page.state.loading && name(page, 0).starts_with('C')));
    let all = page.read_with(t.cx, |page, _| page.state.items.iter().all(|(_, i)| i.name.as_deref().unwrap().starts_with('C')));
    assert!(all);
    t.until("it begins at the top", |cx| shows(cx, 0));
}

// ---------------------------------------------------------- the arrow keys

/// The page has the keys, and gets them back when what had them is not drawn any more, as the window
/// gives them.
fn give_keys(t: &mut Trial<LibraryPage>) {
    t.page.update_in(t.cx, |page, window, cx| {
        page.focus.focus(window, cx);
        cx.on_focus_lost(window, |page, window, cx| page.focus.focus(window, cx)).detach();
    });
}

fn with_keys<'a>(fake: &Fake, many: u32, cx: &'a mut TestAppContext) -> Trial<'a, LibraryPage> {
    let mut t = films(fake, many, cx);
    give_keys(&mut t);
    t
}

/// The card, or the row of a list, that has the keys and can be seen as a whole. (What was not loaded
/// yet may take a moment.)
fn lit(t: &mut Trial<LibraryPage>) -> Option<usize> {
    let page = t.page.clone();
    t.until("a card with the keys", |cx| cx.update(|window, cx| !page.read(cx).focus.is_focused(window)));
    let (list, many) = t.page.read_with(t.cx, |page, _| (page.scroll.bounds(), page.many()));
    t.cx.update(|window, _| {
        (0..many).find(|n| {
            let found = window.try_find(("card", *n)).or_else(|| window.try_find(("row", *n)));
            found.is_some_and(|card| card.focused() == Some(true) && card.bounds().top() >= list.top() && card.bounds().bottom() <= list.bottom())
        })
    })
}

fn after(t: &mut Trial<LibraryPage>, keys: &str) -> Option<usize> {
    t.cx.simulate_keystrokes(keys);
    lit(t)
}

fn columns(t: &Trial<LibraryPage>) -> usize {
    t.page.read_with(t.cx, |page, _| page.frame.columns)
}

#[gpui_kit::test]
fn the_arrows_go_from_card_to_card(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = with_keys(&fake, 500, cx);
    let line = columns(&t);
    assert!(line > 3);
    // The first one only says where one is.
    assert_eq!([after(&mut t, "down"), after(&mut t, "right"), after(&mut t, "down")], [Some(0), Some(1), Some(line + 1)]);
    assert_eq!([after(&mut t, "up"), after(&mut t, "left"), after(&mut t, "left"), after(&mut t, "up")], [Some(1), Some(0), Some(0), Some(0)]);
    // Over the end of a line, and into view.
    for n in 1..=line * 5 {
        assert_eq!(after(&mut t, "right"), Some(n));
    }
    let next = after(&mut t, "pagedown").unwrap();
    assert!(next > line * 5 && next.is_multiple_of(line), "{next}");
    assert_eq!(after(&mut t, "pageup"), Some(line * 5));
    // The last line has a few.
    assert_eq!(after(&mut t, "end"), Some(499));
    assert_eq!([after(&mut t, "right"), after(&mut t, "down")], [Some(499); 2]);
    assert_eq!([after(&mut t, "up"), after(&mut t, "down")], [Some(499 - line), Some(499)]);
    assert_eq!(after(&mut t, "home"), Some(0));
    assert_eq!(t.page.read_with(t.cx, |page, _| page.scroll.offset().y), px(0.), "with all that is above it");
}

#[gpui_kit::test]
fn the_first_arrow_goes_to_what_is_seen(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = with_keys(&fake, 500, cx);
    let page = t.page.clone();
    page.update(t.cx, |page, cx| page.scroll_to(300, cx));
    t.until("film 300", |cx| shows(cx, 300));
    let line = columns(&t);
    assert_eq!(after(&mut t, "up"), Some(300 / line * line));
    // Typed letters still lead elsewhere, and the arrows go on from there.
    t.cx.simulate_keystrokes("t");
    assert!(there(t.cx, "typed"));
    t.cx.executor().advance_clock(Duration::from_millis(2100));
    t.until("what begins with T", |cx| !there(cx, "typed") && !shows(cx, 300) && page.read_with(cx, |page, _| page.state.items.get(450).is_some()));
    let first = page.read_with(t.cx, |page, _| (0..500).find(|n| name(page, *n).starts_with("T ")).unwrap());
    assert_eq!(after(&mut t, "down"), Some(first / line * line));
}

/// The card that had the keys is another film there.
#[gpui_kit::test]
fn in_another_list_the_arrows_begin_anew(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = with_keys(&fake, 60, cx);
    let page = t.page.clone();
    assert_eq!(after(&mut t, "down right right"), Some(2));
    give_keys(&mut t);
    assert_eq!(after(&mut t, "down"), Some(2), "it is still the same list");
    give_keys(&mut t);
    let before = page.read_with(t.cx, |page, _| name(page, 0));
    t.cx.update(|window, cx| window.click("sort", cx));
    t.until("the orders", |cx| there(cx, "sort-menu"));
    t.cx.update(|window, cx| window.within("sort-menu").click("sort:0", cx));
    t.until("the last one first", |cx| page.read_with(cx, |page, _| !page.state.loading && name(page, 0) != before));
    // (The menu stays open for a second choice.)
    assert_eq!(after(&mut t, "escape down"), Some(0));
}

/// Whatever the look or the width of the window: it is the same film.
#[gpui_kit::test]
fn the_same_film_keeps_the_keys(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = with_keys(&fake, 500, cx);
    let page = t.page.clone();
    let at = after(&mut t, "end pageup left").expect("a film");
    let wide = columns(&t);
    for width in [700., 1280., 2560., 960.] {
        t.cx.simulate_resize(size(px(width), px(800.)));
        t.cx.run_until_parked();
        assert_eq!(lit(&mut t), Some(at), "{width}");
    }
    assert_ne!(columns(&t), wide);
    for look in ["mode:list", "mode:grid"] {
        page.update(t.cx, |page, _| page.library.pick_look(look));
        t.until(look, |cx| page.read_with(cx, |page, _| page.is_list()) == (look == "mode:list"));
        t.cx.run_until_parked();
        assert_eq!(lit(&mut t), Some(at), "{look}");
    }
}

/// A list stands at whole dots of the screen, and so a line is not as high as it was asked to be. Far
/// down that adds up.
#[gpui_kit::test]
fn the_arrows_find_the_cards_at_any_scale(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = with_keys(&fake, 3000, cx);
    let page = t.page.clone();
    for (look, scale, width) in [("mode:grid", 1.25, 960.), ("mode:grid", 1.5, 1280.), ("mode:grid", 1.75, 2560.), ("mode:list", 1.1, 1280.)] {
        page.update(t.cx, |page, _| page.library.pick_look(look));
        t.until(look, |cx| page.read_with(cx, |page, _| page.is_list()) == (look == "mode:list"));
        t.cx.simulate_scale_factor_change(scale);
        t.cx.simulate_resize(size(px(width), px(800.)));
        t.cx.run_until_parked();
        page.update(t.cx, |page, cx| page.scroll_to(2000, cx));
        t.until("film 2000", |cx| page.read_with(cx, |page, _| page.state.items.get(2000).is_some()));
        give_keys(&mut t);
        page.read_with(t.cx, |page, _| page.walk.forget());
        let line = columns(&t);
        assert_eq!([after(&mut t, "down"), after(&mut t, "down")], [Some(2000 / line * line), Some((2000 / line + 1) * line)], "{look}, {width} at {scale}");
    }
}

#[gpui_kit::test]
fn a_list_is_walked_too(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = with_keys(&fake, 300, cx);
    let page = t.page.clone();
    page.update(t.cx, |page, _| page.library.pick_look("mode:list"));
    t.until("rows", |cx| there(cx, ("row", 0usize)) && !shows(cx, 0));
    assert_eq!([after(&mut t, "down"), after(&mut t, "down"), after(&mut t, "right"), after(&mut t, "up")], [Some(0), Some(1), Some(2), Some(1)]);
    assert!(after(&mut t, "pagedown").is_some_and(|n| n > 5));
    assert_eq!([after(&mut t, "end"), after(&mut t, "home")], [Some(299), Some(0)]);
}

#[gpui_kit::test]
fn enter_opens_and_space_selects_where_others_are_selected(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = with_keys(&fake, 9, cx);
    let page = t.page.clone();
    let heard = said(&page, t.cx);
    t.cx.simulate_keystrokes("down right");
    t.cx.update(|window, cx| window.press("enter", cx));
    t.until("its page", |_| heard.borrow().len() == 1);
    assert!(heard.borrow()[0].contains("details"), "{heard:?}");
    t.cx.update(|window, cx| window.click_with_modifiers(("card", 3usize), Modifiers::secondary_key(cx), cx));
    t.until("the bar", |cx| there(cx, "selection"));
    t.cx.simulate_keystrokes("right");
    let at = lit(&mut t).expect("a film");
    t.cx.update(|window, cx| window.press("space", cx));
    t.until("two", |cx| page.read_with(cx, |page, _| page.state.selection.count() == 2 && page.state.is_selected(at)));
    assert_eq!(heard.borrow().len(), 1);
}

/// The server takes its time, and there is no card before it has told of the film.
#[gpui_kit::test]
fn a_film_that_comes_late_gets_the_keys_then(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = with_keys(&fake, 500, cx);
    assert!(t.page.read_with(t.cx, |page, _| page.state.items.get(499).is_none()));
    fake.rule(Rule { path: "/Items".into(), delay: Duration::from_millis(300), ..Default::default() });
    t.cx.simulate_keystrokes("down end");
    assert!(!there(t.cx, ("card", 0usize)) && !there(t.cx, ("card", 499usize)));
    assert_eq!(after(&mut t, "left"), Some(498));
}

/// The tab that was clicked on has the keys.
#[gpui_kit::test]
fn from_the_tabs_the_arrow_leads_to_the_cards(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = open(&fake, library(LibraryKind::Movies, 10, 0), cx);
    t.until("the films", |cx| shows(cx, 0));
    let page = t.page.clone();
    t.cx.update(|window, cx| window.click(("library-tab", 1usize), cx));
    t.until("the rows", |cx| page.read_with(cx, |page, _| !page.shelves.shelves.is_empty() && !page.state.loading));
    t.cx.simulate_keystrokes("right down right");
    let first = page.read_with(t.cx, |page, _| page.shelves.shelves[0].id.clone());
    assert!(t.cx.update(|window, _| window.find((first, 1usize)).focused() == Some(true)));
}

/// Who wants the next row at the end of them gets it as soon as it is there.
#[gpui_kit::test]
fn rows_go_on_when_there_are_more(cx: &mut TestAppContext) {
    let fake = trial::server();
    let genres = |from: u32, many: u32| {
        let genres: Vec<_> = (from..from + many).map(|n| serde_json::json!({ "Name": format!("Genre {n:02}"), "Id": id(9300 + n), "Type": "Genre" })).collect();
        Answer::Json(serde_json::json!({ "Items": genres, "TotalRecordCount": 13 }))
    };
    fake.rule(Rule { path: "/Genres?startIndex=0".into(), answer: genres(0, 10), ..Default::default() });
    fake.rule(Rule { path: "/Genres?startIndex=10".into(), answer: genres(10, 3), delay: Duration::from_millis(300), ..Default::default() });
    let mut t = open(&fake, library(LibraryKind::Movies, 10, GENRES), cx);
    let page = t.page.clone();
    t.until("the rows", |cx| page.read_with(cx, |page, _| page.shelves.shelves.len() == 10 && page.state.more_rows));
    give_keys(&mut t);
    let on = |cx: &mut VisualTestContext| {
        cx.update(|window, _| (0..13usize).find(|n| window.try_find((gpui_kit::SharedString::from(format!("genre-{}", id(9300 + *n as u32))), 1usize)).is_some_and(|card| card.focused() == Some(true) && card.visible())))
    };
    t.cx.simulate_keystrokes("down right");
    assert_eq!(on(t.cx), Some(0));
    for n in 1..10 {
        t.cx.simulate_keystrokes("down");
        assert_eq!(on(t.cx), Some(n));
    }
    t.cx.simulate_keystrokes("down");
    t.until("the next row", |cx| on(cx) == Some(10));
    t.cx.simulate_keystrokes("down down down up");
    assert_eq!(on(t.cx), Some(11));
}

// ---------------------------------------------------------------- collections and playlists

/// The bar of a selection, and all its buttons, in a narrow window too.
#[gpui_kit::test]
fn what_is_selected_can_be_added(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = films(&fake, 5, cx);
    let heard = said(&t.page, t.cx);
    let page = t.page.clone();
    page.read_with(t.cx, |page, _| [0, 2].map(|n| page.library.select(n)));
    t.until("the bar", |cx| there(cx, "add-to-collection") && there(cx, "add-to-playlist"));
    for wide in [960., 1280., 2560.] {
        t.cx.simulate_resize(size(px(wide), px(800.)));
        t.cx.run_until_parked();
        let (bar, last) = t.cx.update(|window, _| (window.find("selection").bounds(), window.find("add-to-playlist").bounds()));
        // (The rail stands beside the page in the whole window.)
        assert!(bar.size.width <= px(wide - 100.) && last.right() <= bar.right(), "{wide}: {last:?} in {bar:?}");
    }
    t.cx.update(|window, cx| window.click("add-to-playlist", cx));
    assert_eq!(*heard.borrow(), ["add 2 to Playlist"]);
    assert!(page.read_with(t.cx, |page, _| page.state.selection.active()), "until it is there");
}

/// The text of an empty one names the button, which is there only for who may use it.
#[gpui_kit::test]
fn an_empty_library_of_collections_says_how_to_begin(cx: &mut TestAppContext) {
    let fake = trial::server();
    fake.more(1);
    fake.rule(Rule { path: "/Items".into(), answer: Answer::Json(serde_json::json!({ "Items": [], "TotalRecordCount": 0 })), ..Default::default() });
    let mut t = open(&fake, library(LibraryKind::Movies, FILMS, 3), cx);
    t.until("nothing", |cx| there(cx, "nothing"));
    let text = |page: &Entity<LibraryPage>, cx: &mut VisualTestContext| page.read_with(cx, |page, _| page.state.nothing_with_new().unwrap().1);
    assert!(there(t.cx, "new-place"));
    assert_eq!(text(&t.page.clone(), t.cx), "MessageNoCollectionsAvailable");
    trial::plain_user(&fake);
    let mut t = open(&fake, library(LibraryKind::Movies, FILMS, 3), &mut *t.cx);
    t.until("nothing", |cx| there(cx, "nothing"));
    assert!(!there(t.cx, "new-place"));
    assert_eq!(text(&t.page.clone(), t.cx), "MessageNoCollectionsYet");
}

/// Where the library did not come there is only the button to try again.
#[gpui_kit::test]
fn nothing_new_is_made_in_a_library_that_did_not_come(cx: &mut TestAppContext) {
    let fake = trial::server();
    fake.more(1);
    fake.rule(Rule { path: "/Items".into(), answer: Answer::Status(500), ..Default::default() });
    let mut t = open(&fake, library(LibraryKind::Movies, FILMS, 3), cx);
    t.until("the problem", |cx| there(cx, "again"));
    assert!(!there(t.cx, "new-place"));
    fake.clear();
    t.cx.update(|window, cx| window.click("again", cx));
    t.until("the button", |cx| !there(cx, "again") && there(cx, "new-place"));
}
