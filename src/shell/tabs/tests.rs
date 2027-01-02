use core::prelude::v1::test;

use essefin_engine::jellyfin::route::Route;
use essefin_engine::settings::app::AppSettings;
use essefin_engine::settings::home_screen::{FAVOURITES_TAB, HOME_TAB, TabPlace};
use fake_server::Fake;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Bounds, Modifiers, MouseButton, Pixels, Role, SharedString, TestAppContext, px, size};

use super::{Around, DOCK, DOCK_UNDER, FOOT, RAIL_GAP, RAIL_TAB, RAIL_TOP, SIDE, TITLE_BAR, Tab, Thing, fitted, fitting, in_a_line, places, words_in_a_line};
use crate::places::{FAVOURITES, HOME, SETTINGS};
use crate::shell::{Shell, Stage};
use crate::trial::{self, Trial};

const PLACES: [TabPlace; 7] = [TabPlace::Rail, TabPlace::Groups, TabPlace::Slim, TabPlace::WideList, TabPlace::Top, TabPlace::Title, TabPlace::Dock];

#[test]
fn the_rail_shows_the_libraries_it_has_room_for() {
    let fitting = |window: f32, libraries| fitting(places(window - TITLE_BAR - FOOT - RAIL_TOP, RAIL_TAB, RAIL_GAP), libraries, 2);
    // 800 high: 736 under the title bar, ten tabs of 55 with 16 between them.
    assert_eq!(fitting(800., 3), 3);
    assert_eq!(fitting(800., 8), 8);
    // One more, and one of the places is for More.
    assert_eq!(fitting(800., 9), 7);
    assert_eq!(fitting(600., 9), 4);
    assert_eq!(fitting(600., 5), 5);
    assert_eq!(fitting(100., 5), 0);
}

fn some(names: &[&str]) -> Vec<Tab> {
    let route = |name: &str| match name {
        "home" => HOME,
        "favorites" => FAVOURITES,
        "settings" => SETTINGS,
        other => Route::NotFound(other.to_owned()),
    };
    names.iter().map(|name| Tab { id: (*name).into(), name: SharedString::from((*name).to_owned()), icon: Lucide::Tv, route: route(name) }).collect()
}

/// What there is no room for goes into More, and neither Home nor the favorites ever do.
#[test]
fn what_does_not_fit_goes_into_more() {
    let of = |names: &[&str], places, last| {
        let name = |thing: &Thing| match thing {
            Thing::Tab(tab) => tab.name.to_string(),
            Thing::More(tabs) => format!("more({})", tabs.iter().map(|tab| tab.name.as_ref()).collect::<Vec<_>>().join(" ")),
        };
        fitted(some(names), places, last).iter().map(name).collect::<Vec<_>>().join(" ")
    };
    let all = ["home", "a", "b", "c", "favorites"];
    assert_eq!(of(&all, 5, true), "home a b c favorites");
    assert_eq!(of(&all, 4, true), "home a favorites more(b c)");
    // In groups it stands with the libraries.
    assert_eq!(of(&["home", "a", "b", "c", "favorites", "settings"], 5, false), "home a more(b c) favorites settings");
    assert_eq!(of(&["a", "b", "favorites", "home"], 3, true), "favorites home more(a b)");
    assert_eq!(of(&["home"], 0, true), "home");
}

#[test]
fn names_are_shown_as_far_as_there_is_room() {
    let names = [100., 80., 90.];
    assert_eq!(in_a_line(278., &names, Some(0), 44., 4.), (true, 3));
    // Then signs, and the open one keeps its name.
    assert_eq!(in_a_line(277., &names, Some(0), 44., 4.), (false, 4));
    assert_eq!(in_a_line(150., &names, Some(0), 44., 4.), (false, 2));
    assert_eq!(in_a_line(150., &names, None, 44., 4.), (false, 3));
    assert_eq!(words_in_a_line(326., &names, 50.), 3);
    assert_eq!(words_in_a_line(325., &names, 50.), 3, "two words, and one for the others");
    assert_eq!(words_in_a_line(200., &names, 50.), 2);
}

/// Shows and anime are both of the same kind.
#[test]
fn anime_has_a_sign_of_its_own() {
    let sign = |name: &str| some(&[name])[0].sign();
    assert!((sign("Anime"), sign("Shows")) == (Lucide::Sparkles, Lucide::Tv));
}

// ------------------------------------------------------------------ in the window

fn open<'a>(fake: &Fake, cx: &'a mut TestAppContext) -> (Trial<'a, Shell>, AppSettings) {
    fake.more(60);
    let (storage, tokens) = trial::again(fake);
    let mut t = trial::open(storage, tokens, cx);
    let shell = t.page.clone();
    t.until("the libraries", |cx| cx.update(|window, _| window.try_find("banner").is_some()) && shell.read_with(cx, |shell, cx| shell.libraries(cx).len() > 2));
    let app = shell.read_with(t.cx, |shell, _| shell.settings.clone());
    (t, app)
}

fn show(t: &mut Trial<Shell>, wide: f32) {
    t.cx.simulate_resize(size(px(wide), px(800.)));
    t.page.update(t.cx, |_, cx| cx.notify());
    t.cx.run_until_parked();
}

/// The tabs, by name, and where each is.
fn seen(t: &mut Trial<Shell>) -> Vec<(String, Bounds<Pixels>)> {
    t.cx.update(|window, _| (0..20usize).filter_map(|n| window.try_find(("tab", n))).map(|tab| (tab.label().unwrap_or_default().to_owned(), tab.bounds())).collect())
}

fn names(t: &mut Trial<Shell>) -> Vec<String> {
    seen(t).into_iter().map(|(name, _)| name).collect()
}

fn drag(t: &mut Trial<Shell>, from: gpui_kit::Point<Pixels>, to: gpui_kit::Point<Pixels>) {
    t.cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    for part in [0.1, 0.5, 1.] {
        t.cx.simulate_mouse_move(from + (to - from) * part, MouseButton::Left, Modifiers::default());
        t.cx.run_until_parked();
    }
    t.cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    t.cx.run_until_parked();
}

/// In every place all of them can be reached, none lies over another one or over the edge of the window, and the
/// page has all the room that they leave.
#[gpui_kit::test]
fn the_tabs_can_be_in_seven_places(cx: &mut TestAppContext) {
    let fake = trial::server();
    let (mut t, app) = open(&fake, cx);
    assert_eq!(app.tab_place(), TabPlace::Rail);
    let all = names(&mut t);
    assert_eq!((all.first().unwrap().as_str(), all.last().unwrap().as_str()), ("Home", "Favorites"));
    for place in PLACES {
        app.set_tab_place(place);
        for wide in [960., 1280., 2560.] {
            show(&mut t, wide);
            let tabs = seen(&mut t);
            assert!(tabs.iter().all(|(name, _)| all.contains(name)) && tabs.len() > 3, "{place:?} {wide}: {tabs:?}");
            for (n, (name, at)) in tabs.iter().enumerate() {
                assert!(at.left() >= px(0.) && at.right() <= px(wide) && at.top() >= px(0.) && at.bottom() <= px(800.), "{place:?} {wide}: {name} at {at:?}");
                assert!(tabs[n + 1..].iter().all(|(_, other)| !other.intersects(at)), "{place:?} {wide}: {name}");
            }
            let (search, account, gear, banner) = t.cx.update(|window, _| ["search-field", "account", "settings", "banner"].map(|id| window.find(id).bounds())).into();
            assert!(tabs.iter().all(|(_, at)| !at.intersects(&search) && !at.intersects(&account) && !at.intersects(&gear)), "{place:?} {wide}");
            assert!(!search.intersects(&account) && !search.intersects(&gear), "{place:?} {wide}");
            // (Home is in the middle of what it has.)
            let around = Around::of(place);
            let middle = (px(around.side) + px(wide - SIDE)) / 2.;
            assert!((banner.center().x - middle).abs() <= px(1.), "{place:?} {wide}: {banner:?}");
        }
    }
}

#[gpui_kit::test]
fn what_is_open_is_marked_in_every_place(cx: &mut TestAppContext) {
    let fake = trial::server();
    let (mut t, app) = open(&fake, cx);
    for place in PLACES {
        app.set_tab_place(place);
        show(&mut t, 1280.);
        let film = t.cx.update(|window, _| (0..20usize).find(|n| window.try_find(("tab", *n)).is_some_and(|tab| tab.label() == Some("Movies")))).unwrap();
        t.cx.update(|window, cx| window.click(("tab", film), cx));
        t.cx.run_until_parked();
        t.cx.update(|window, _| {
            let (tab, home) = (window.find(("tab", film)), window.find(("tab", 0usize)));
            assert_eq!((tab.role(), tab.selected(), home.selected()), (Some(Role::Tab), Some(true), Some(false)), "{place:?}");
        });
        t.cx.update(|window, cx| window.click(("tab", 0usize), cx));
        t.cx.run_until_parked();
        assert!(t.page.read_with(t.cx, |shell, _| *shell.places.now() == HOME), "{place:?}");
    }
}

/// The gear is at the foot of the groups, and nowhere else twice.
#[gpui_kit::test]
fn groups_have_the_settings_at_their_foot(cx: &mut TestAppContext) {
    let fake = trial::server();
    let (mut t, app) = open(&fake, cx);
    let gear = |t: &mut Trial<Shell>| t.cx.update(|window, _| window.find("settings").bounds());
    assert!(gear(&mut t).bottom() < px(TITLE_BAR));
    app.set_tab_place(TabPlace::Groups);
    show(&mut t, 1280.);
    let (at, tabs) = (gear(&mut t), seen(&mut t));
    let favourites = tabs.iter().find(|(name, _)| name == "Favorites").unwrap().1;
    assert!(at.left() < px(88.) && at.top() > favourites.bottom() && at.bottom() > px(760.), "{at:?}");
    let library = tabs[1].1;
    assert!(favourites.top() - library.bottom() > px(100.) && library.top() - tabs[0].1.bottom() > px(super::RAIL_GAP), "the lines are between them");
    t.cx.update(|window, cx| window.click("settings", cx));
    t.cx.run_until_parked();
    assert!(t.page.read_with(t.cx, |shell, _| *shell.places.now() == SETTINGS));
}

/// Nothing stays under the bar that floats.
#[gpui_kit::test]
fn the_dock_leaves_room_under_the_last_row(cx: &mut TestAppContext) {
    let fake = trial::server();
    let (mut t, app) = open(&fake, cx);
    app.set_tab_place(TabPlace::Dock);
    show(&mut t, 1280.);
    let home = t.page.read_with(t.cx, |shell, _| shell.home()).unwrap();
    home.update(t.cx, |home, cx| home.to_the_end(cx));
    t.cx.run_until_parked();
    let last = home.read_with(t.cx, |home, _| home.last_row());
    let (row, dock) = (t.cx.update(|window, _| window.find(last).bounds()), seen(&mut t)[0].1);
    assert!(row.bottom() <= dock.top() && row.bottom() > dock.top() - px(80.), "{row:?} {dock:?}");
    assert_eq!(Around::of(TabPlace::Dock).foot, DOCK + 2. * DOCK_UNDER);
}

/// The names stand over the page: it does not say them again.
#[gpui_kit::test]
fn the_words_take_the_place_of_the_headline(cx: &mut TestAppContext) {
    let fake = trial::server();
    let (mut t, app) = open(&fake, cx);
    let banner = |t: &mut Trial<Shell>| t.cx.update(|window, _| window.find("banner").bounds().top());
    show(&mut t, 1280.);
    let before = banner(&mut t);
    app.set_tab_place(TabPlace::Title);
    show(&mut t, 1280.);
    let (now, tabs) = (banner(&mut t), seen(&mut t));
    assert!(now < before + px(60.), "{now:?}");
    assert!(tabs[0].1.size.height > px(40.) && tabs[0].1.bottom() < now);
    assert_eq!(tabs[0].1.left(), t.cx.update(|window, _| window.find("banner").bounds().left()));
}

#[gpui_kit::test]
fn arrows_go_along_the_bar(cx: &mut TestAppContext) {
    let fake = trial::server();
    let (mut t, app) = open(&fake, cx);
    let lit = |t: &mut Trial<Shell>| t.cx.update(|window, _| (0..20usize).find(|n| window.try_find(("tab", *n)).is_some_and(|tab| tab.focused() == Some(true))));
    for (place, keys) in [(TabPlace::Slim, "down"), (TabPlace::WideList, "down"), (TabPlace::Top, "right"), (TabPlace::Title, "right"), (TabPlace::Dock, "right")] {
        app.set_tab_place(place);
        show(&mut t, 1280.);
        t.cx.update(|window, cx| window.blur(cx));
        for _ in 0..40 {
            if lit(&mut t).is_some() {
                break;
            }
            t.cx.simulate_keystrokes("tab");
        }
        assert_eq!(lit(&mut t), Some(0), "{place:?}");
        t.cx.simulate_keystrokes(keys);
        assert_eq!(lit(&mut t), Some(1), "{place:?}");
        t.cx.simulate_keystrokes("end");
        assert!(lit(&mut t).is_none_or(|n| n > 2), "{place:?}");
        t.cx.simulate_keystrokes("home");
        assert_eq!(lit(&mut t), Some(0), "{place:?}");
    }
}

/// Which there are and in which order is followed at once. What is hidden is a page like any other, with
/// a way back.
#[gpui_kit::test]
fn tabs_can_be_hidden_and_moved(cx: &mut TestAppContext) {
    let fake = trial::server();
    let (mut t, app) = open(&fake, cx);
    let (all, libraries) = (names(&mut t), t.page.read_with(t.cx, |shell, cx| shell.libraries(cx)));
    app.set_tab_shown(&libraries[0].id, false);
    app.set_tab_ends((1, 0));
    show(&mut t, 1280.);
    let mut left = all.clone();
    left.retain(|name| *name != libraries[0].name.as_ref());
    assert_eq!(names(&mut t), left, "what stood before Home is hidden");
    app.set_tab_shown(&libraries[0].id, true);
    show(&mut t, 1280.);
    assert_eq!(names(&mut t)[..2], [all[1].clone(), all[0].clone()]);
    app.set_tab_shown(&libraries[0].id, false);
    app.set_tab_shown(FAVOURITES_TAB, false);
    show(&mut t, 1280.);
    assert!(!names(&mut t).contains(&"Favorites".to_owned()));
    let route = libraries[0].route.clone();
    t.page.update_in(t.cx, |shell, window, cx| shell.open(route, window, cx));
    t.until("the library with a way back", |cx| cx.update(|window, _| window.try_find("back").is_some()));
}

/// While Home is arranged a tab is dragged to another place; otherwise it stays.
#[gpui_kit::test]
fn a_tab_is_dragged_while_home_is_arranged(cx: &mut TestAppContext) {
    let fake = trial::server();
    let (mut t, app) = open(&fake, cx);
    for place in [TabPlace::Rail, TabPlace::Top, TabPlace::Title, TabPlace::Dock] {
        app.set_tab_place(place);
        show(&mut t, 1280.);
        let before = seen(&mut t);
        drag(&mut t, before[2].1.center(), before[1].1.center());
        assert_eq!(seen(&mut t), before, "{place:?}");
        let home = t.page.read_with(t.cx, |shell, _| shell.home()).unwrap();
        home.update_in(t.cx, |home, window, cx| home.arrange_it(window, cx));
        t.cx.run_until_parked();
        let before = seen(&mut t);
        drag(&mut t, before[2].1.center(), before[1].1.center());
        let after = names(&mut t);
        assert_eq!([&after[1], &after[2]], [&before[2].0, &before[1].0], "{place:?}");
        // Home as well.
        let at = seen(&mut t);
        drag(&mut t, at[0].1.center(), at[1].1.center());
        assert_eq!(names(&mut t)[1], "Home", "{place:?}");
        assert!(app.tab_ends() == (1, 0) && t.page.read_with(t.cx, |shell, _| *shell.places.now() == HOME));
        let at = seen(&mut t);
        drag(&mut t, at[1].1.center(), at[0].1.center());
        assert_eq!(names(&mut t)[0], "Home", "{place:?}");
        home.update_in(t.cx, |home, window, cx| home.leave_it(window, cx));
        t.cx.run_until_parked();
    }
    let session = t.page.read_with(t.cx, |shell, _| match &shell.stage {
        Stage::SignedIn(session, _) => session.clone(),
        _ => unreachable!(),
    });
    assert!(session.configuration().ordered_views.is_some_and(|order| order.len() > 1 && !order.contains(&HOME_TAB.to_owned())));
}
