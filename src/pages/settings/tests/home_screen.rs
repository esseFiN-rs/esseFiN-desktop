use std::cell::RefCell;
use std::rc::Rc;

use essefin_engine::settings::home_screen::{HomeLayout, Shape, TabPlace};
use essefin_engine::settings::user::HomeBanner;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Modifiers, SharedString, TestAppContext, point, px, size};

use super::{Pages, open};
use crate::pages::settings::{Arrange, SettingsPage, Tab};
use crate::shell::Shell;
use crate::trial;

const ROWS: [&str; 7] = ["homeScreen", "tabPlace", "homeTabs", "homeLayout", "homeWidth", "homeSections", "homeScreenReset"];

/// With the libraries, which come a little later.
fn card<'a>(cx: &'a mut TestAppContext) -> Pages<'a> {
    let mut p = open(cx, |_| ());
    p.t.until("the libraries", |cx| cx.update(|window, _| window.try_find("homeTabs").is_some()));
    p
}

fn top(p: &mut Pages, id: &str) -> f32 {
    let id = SharedString::from(id.to_owned());
    p.t.cx.update(|window, _| window.try_find((id.clone(), 0usize)).unwrap_or_else(|| window.find(id)).bounds().top().into())
}

fn off(p: &mut Pages, id: &str) -> bool {
    let id = SharedString::from(id.to_owned());
    p.t.cx.update(|window, _| window.find(id).disabled() == Some(true))
}

/// The libraries that are tabs, as they stand in the card.
fn libraries(p: &mut Pages) -> Vec<String> {
    p.t.page.read_with(p.t.cx, |page, _| {
        let rows = page.shown.iter().flat_map(|page| &page.cards).flat_map(|card| &card.rows);
        let bars = rows.filter(|row| row.id == "homeTabs").filter_map(|row| if let super::Kind::Bars(all) = &row.kind { Some(all.clone()) } else { None });
        bars.flatten().map(|bar| bar.value).filter(|id| !["home", "favorites"].contains(&id.as_str())).collect()
    })
}

#[gpui_kit::test]
fn the_card_is_under_appearance(cx: &mut TestAppContext) {
    let mut p = card(cx);
    let cards: Vec<(Tab, usize)> = p.t.page.read_with(p.t.cx, |page, _| page.shown.iter().map(|page| (page.tab, page.cards.iter().filter(|card| card.rows.iter().any(|row| row.id == "homeScreen")).count())).collect());
    assert!(cards.iter().all(|(tab, many)| *many == usize::from(*tab == Tab::Appearance)), "{cards:?}");
    let tops: Vec<f32> = ROWS.iter().map(|id| top(&mut p, id)).collect();
    assert!(tops.is_sorted() && top(&mut p, "theme") < tops[0] && top(&mut p, "main.fullscreen") > tops[6], "{tops:?}");
}

/// Each is a picture to click, and the one that is chosen says so.
#[gpui_kit::test]
fn the_place_and_the_layout_are_chosen_by_pictures(cx: &mut TestAppContext) {
    let mut p = card(cx);
    let chosen = |p: &mut Pages, id: &'static str| p.t.cx.update(|window, _| (0..9usize).filter(|n| window.try_find((id, *n)).is_some_and(|one| one.checked() == Some(true))).collect::<Vec<_>>());
    assert_eq!((chosen(&mut p, "tabPlace"), chosen(&mut p, "homeLayout")), (vec![0], vec![0]));
    let places = [TabPlace::Groups, TabPlace::Slim, TabPlace::WideList, TabPlace::Top, TabPlace::Title, TabPlace::Dock, TabPlace::Rail];
    for (n, place) in [1, 2, 3, 4, 5, 6, 0].into_iter().zip(places) {
        p.pill("tabPlace", n);
        assert_eq!((p.app.tab_place(), chosen(&mut p, "tabPlace")), (place, vec![n]));
    }
    let layouts = [HomeLayout::BigPicture, HomeLayout::TwoColumns, HomeLayout::Tiles, HomeLayout::Compact, HomeLayout::Banner];
    for (n, layout) in [1, 2, 3, 4, 0].into_iter().zip(layouts) {
        p.pill("homeLayout", n);
        assert_eq!((p.app.home_layout(), chosen(&mut p, "homeLayout")), (layout, vec![n]));
    }
}

#[gpui_kit::test]
fn the_width_ends_with_the_whole_window(cx: &mut TestAppContext) {
    let p = card(cx);
    assert_eq!(p.app.home_width(), Some(1320));
    let slider = p.t.cx.update(|window, _| window.find("homeWidth").bounds());
    for (at, width) in [(slider.left() + px(1.), Some(800)), (slider.right() - px(1.), None)] {
        p.t.cx.simulate_click(point(at, slider.center().y), Modifiers::default());
        p.t.cx.run_until_parked();
        assert_eq!(p.app.home_width(), width);
    }
    p.t.cx.simulate_keystrokes("left");
    p.t.cx.run_until_parked();
    assert_eq!(p.app.home_width(), Some(2400));
}

#[gpui_kit::test]
fn a_bar_moves_and_hides_its_tab(cx: &mut TestAppContext) {
    let mut p = card(cx);
    let all = libraries(&mut p);
    assert!(all.len() > 1);
    // Home is the first one, and is never hidden.
    assert!(off(&mut p, "up:home") && off(&mut p, "down:favorites") && !p.there("homeTabs:home"));
    p.click(format!("down:{}", all[0]));
    assert_eq!(libraries(&mut p)[..2], [all[1].clone(), all[0].clone()]);
    let (account, order) = (p.session.account.clone(), vec![all[1].clone(), all[0].clone()]);
    p.t.until("the account", |_| account.user().configuration.as_ref().unwrap().ordered_views.as_ref().is_some_and(|views| views.starts_with(&order)));
    p.click("down:home");
    assert_eq!(p.app.tab_ends(), (1, 0));
    assert!(top(&mut p, "bar:home") > top(&mut p, &format!("bar:{}", all[1])));
    p.click(format!("homeTabs:{}", all[0]));
    assert_eq!(p.app.tabs_off(), vec![all[0].clone()]);
    p.click(format!("homeTabs:{}", all[0]));
    assert!(p.app.tabs_off().is_empty());
}

#[gpui_kit::test]
fn a_bar_moves_hides_and_shapes_its_section(cx: &mut TestAppContext) {
    let mut p = card(cx);
    let parts = |p: &Pages| p.session.settings.home_parts();
    let before = parts(&p);
    assert!(!p.there("up:banner") && top(&mut p, "bar:banner") < top(&mut p, &format!("bar:{}", before[0])));
    p.click(format!("down:{}", before[0]));
    assert_eq!(parts(&p)[..2], [before[1].clone(), before[0].clone()]);
    p.click("list:resume");
    assert_eq!(p.app.home_shape("resume"), Some(Shape::List));
    p.click("homeSections:resume");
    assert!(!parts(&p).contains(&"resume".to_owned()) && !p.there("up:resume"));
    // It is under those that are shown, and comes back as the last of them.
    let last = format!("bar:{}", parts(&p).last().unwrap());
    assert!(top(&mut p, "bar:resume") > top(&mut p, &last));
    p.click("homeSections:resume");
    assert_eq!(parts(&p).last().unwrap(), "resume");
    p.click("homeSections:banner");
    assert_eq!(p.session.settings.home_banner(), HomeBanner::Off);
    p.click("homeSections:banner");
    assert_eq!(p.session.settings.home_banner(), HomeBanner::Continue);
}

#[gpui_kit::test]
fn all_of_it_goes_back_to_how_it_was(cx: &mut TestAppContext) {
    let mut p = card(cx);
    let (all, parts) = (libraries(&mut p), p.session.settings.home_parts());
    p.pill("tabPlace", 6);
    p.pill("homeLayout", 3);
    p.click(format!("down:{}", all[0]));
    p.click("homeTabs:favorites");
    p.click("homeSections:nextup");
    p.click("homeScreenReset");
    p.click("cancel");
    assert_eq!(p.app.tab_place(), TabPlace::Dock);
    p.click("homeScreenReset");
    p.click("ok");
    assert_eq!((p.app.tab_place(), p.app.home_layout(), p.app.tabs_off(), p.session.settings.home_parts()), (TabPlace::Rail, HomeLayout::Banner, Vec::new(), parts));
    assert_eq!(libraries(&mut p), all);
}

/// Nobody is signed in: what belongs to an account is not asked for, and the rest is there.
#[gpui_kit::test]
fn nobody_has_to_be_signed_in(cx: &mut TestAppContext) {
    let mut p = card(cx);
    p.t.page.update_in(p.t.cx, |page, window, cx| page.follow(None, window, cx));
    p.t.cx.run_until_parked();
    let there: Vec<&str> = ROWS.into_iter().filter(|id| p.there(*id)).collect();
    assert_eq!(there, ["homeScreen", "tabPlace", "homeLayout", "homeWidth", "homeScreenReset"]);
    assert!(!p.there("homeScreen:edit"));
    p.pill("tabPlace", 4);
    p.pill("homeLayout", 4);
    assert_eq!((p.app.tab_place(), p.app.home_layout()), (TabPlace::Top, HomeLayout::Compact));
    p.click("homeScreenReset");
    p.click("ok");
    assert_eq!((p.app.tab_place(), p.app.home_layout()), (TabPlace::Rail, HomeLayout::Banner));
}

#[gpui_kit::test]
fn every_row_of_the_card_is_found(cx: &mut TestAppContext) {
    let mut p = card(cx);
    for (text, id) in [("dock", "tabPlace"), ("favorites", "homeTabs"), ("big picture", "homeLayout"), ("widest", "homeWidth"), ("next up", "homeSections"), ("advanced edit", "homeScreen")] {
        p.search(text);
        assert!(p.there(id), "{text}");
    }
    // It is the row itself.
    p.search("dock");
    p.pill("tabPlace", 6);
    assert_eq!(p.app.tab_place(), TabPlace::Dock);
}

/// The small window is as wide as there is room for, and as high as a window is.
#[gpui_kit::test]
fn the_small_window_fits(cx: &mut TestAppContext) {
    let mut p = card(cx);
    for wide in [580., 960., 1280., 2560.] {
        p.wide(wide, 6000.);
        let small = p.t.cx.update(|window, _| window.find("home-preview").bounds().size);
        assert!(small.width <= px(460.) && small.width >= px(370.) && (small.width / small.height - 460. / 300.).abs() < 0.02, "{wide}: {small:?}");
        for place in 0..7 {
            p.pill("tabPlace", place);
            for layout in 0..5 {
                p.pill("homeLayout", layout);
            }
        }
        p.pill("tabPlace", 0);
    }
}

/// The button leads to Home, which is arranged there.
#[gpui_kit::test]
fn advanced_edit_opens_home(cx: &mut TestAppContext) {
    let mut p = card(cx);
    let asked = Rc::new(RefCell::new(0));
    let (page, count) = (p.t.page.clone(), asked.clone());
    p.t.cx.update(|_, cx| cx.subscribe(&page, move |_: gpui_kit::Entity<SettingsPage>, _: &Arrange, _| *count.borrow_mut() += 1).detach());
    p.click("homeScreen:edit");
    assert_eq!(*asked.borrow(), 1);
}

#[gpui_kit::test]
fn advanced_edit_arranges_home_in_the_window(cx: &mut TestAppContext) {
    let fake = trial::server();
    let (storage, tokens) = trial::again(&fake);
    let mut t = trial::open(storage, tokens, cx);
    t.cx.simulate_resize(size(px(1280.), px(3000.)));
    t.until("home", |cx| cx.update(|window, _| window.try_find("banner").is_some()));
    t.cx.update(|window, cx| window.click("settings", cx));
    t.until("the card", |cx| cx.update(|window, _| window.try_find("homeScreen:edit").is_some()));
    t.cx.update(|window, cx| window.click("homeScreen:edit", cx));
    t.cx.run_until_parked();
    let arranging = |t: &mut trial::Trial<Shell>| t.cx.update(|window, _| window.try_find("arranging").is_some());
    assert!(arranging(&mut t));
    t.cx.simulate_keystrokes("escape");
    t.cx.run_until_parked();
    assert!(!arranging(&mut t) && t.cx.update(|window, _| window.try_find("banner-play").is_some()));
}
