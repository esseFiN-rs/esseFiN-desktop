//! A film for a group: the button over the video, its menu, and what it says.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use essefin_engine::jellyfin::start::Start;
use essefin_engine::runtime;
use essefin_engine::settings::app::{PlayerControls, PlayerRightClick, PlayerWheel};
use essefin_engine::video::player::{GroupSigns, PlayOptions, Player, PlayerState};
use fake_server::{Answer, Rule};
use gpui_kit::{KeyUpEvent, Keystroke, Role, ScrollDelta, ScrollEvent, SharedString, TestAppContext, point, px};
use gpui_kit::test::TestWindowExt as _;

use super::tests::{LATE, Watching, late_film, right_click, watch};
use crate::look::wait::{self, Clicked};
use crate::player::Ask;
use crate::trial;

/// Both are in one group, and nothing plays.
fn with_ben(w: &mut Watching) -> Player {
    let ben = trial::another(&w.fake, "ben");
    let mine = w.t.page.read_with(w.t.cx, |p, _| p.engine());
    runtime::handle().block_on(async {
        ben.together().create("Evening".into()).await.unwrap();
        let id = ben.together().groups().await.unwrap().remove(0).id;
        mine.together().join(id).await.unwrap();
    });
    let page = w.t.page.clone();
    w.t.until("the group", |cx| page.read_with(cx, |p, _| p.group.group.as_ref().is_some_and(|g| g.people.len() == 2)));
    ben
}

fn starts(w: &mut Watching, by: &Player, n: u32) {
    let film = trial::film_by_id(&w.fake, n, 60);
    by.play(Start::from(film).items, PlayOptions::default());
}

#[track_caller]
fn until_it_plays(w: &mut Watching, n: u32) {
    let id = format!("{n:032x}");
    w.until("the film of the group", |s| {
        let this = s.playing.as_ref().is_some_and(|p| p.item.id.as_ref() == Some(&id));
        this && s.open && s.cover.is_none() && s.group.is_some() && !s.paused
    });
}

fn menu(w: &mut Watching) -> Vec<String> {
    w.controls().read_with(w.t.cx, |c, _| c.menu_ids())
}

fn said(w: &mut Watching) -> Vec<String> {
    w.t.cx.update(|window, cx| crate::notes::shown(window, cx).iter().map(|n| n.to_string()).collect())
}

fn click(w: &mut Watching, id: &'static str) {
    w.t.cx.update(|window, cx| window.click(id, cx));
    w.t.cx.run_until_parked();
}

#[gpui_kit::test]
fn the_button_is_there_in_a_group(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.film(1);
    assert!(w.there("go-back") && !w.there("together"));
    let ben = with_ben(&mut w);
    starts(&mut w, &ben, 2);
    until_it_plays(&mut w, 2);
    w.ask(Ask::Active);
    w.t.until("the button", |cx| cx.update(|window, _| window.try_find("together").is_some()));
    let app = w.t.page.read_with(w.t.cx, |p, _| p.app.clone());
    // Right of the heart in both looks. At the foot its menu stands over it, at the top it hangs.
    for (look, gap) in [(PlayerControls::Minimal, 4.), (PlayerControls::Material, 14.)] {
        app.set_player_controls(look);
        w.t.page.update(w.t.cx, |p, cx| p.dress(cx));
        w.ask(Ask::Active);
        let [heart, button] = ["favourite", "together"].map(|id| w.t.cx.update(|window, _| window.find(id).bounds()));
        assert_eq!((heart.right() + px(gap), heart.top()), (button.left(), button.top()));
        click(&mut w, "together");
        let all = ["people", "leave", "rejoin", "signs"].map(|id| format!("panel:group/{id}"));
        assert_eq!(menu(&mut w), all);
        let menu = w.t.cx.update(|window, _| window.find("menu").bounds());
        let apart = if look == PlayerControls::Minimal { menu.top() - button.bottom() } else { button.top() - menu.bottom() };
        assert!(apart >= px(0.) && apart < px(40.), "{menu:?} at {button:?}");
        if look == PlayerControls::Minimal {
            w.t.cx.simulate_keystrokes("escape");
            w.t.cx.run_until_parked();
        }
    }
    // Somebody goes while it is open.
    ben.together().leave();
    let controls = w.controls();
    w.t.until("the news", |cx| controls.read_with(cx, |c, _| c.menu_names().first().is_some_and(|n| !n.contains(", "))));

    click(&mut w, "panel:group/signs");
    assert!(!app.group_signs() && app.group_rejoins() && menu(&mut w).is_empty());
    click(&mut w, "together");
    click(&mut w, "panel:group/leave");
    w.until("its own", |s| s.group.is_none());
    w.t.until("no button", |cx| cx.update(|window, _| window.try_find("together").is_none()));
    assert!(w.state().open && !w.state().paused);
}

/// Somebody never has the film ready.
#[gpui_kit::test]
fn who_waits_is_told_and_can_go_on(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    let ben = with_ben(&mut w);
    starts(&mut w, &ben, 1);
    until_it_plays(&mut w, 1);
    w.fake.rule(Rule { path: "/SyncPlay/Ready".into(), answer: Answer::Status(500), ..Default::default() });
    let mine = w.t.page.read_with(w.t.cx, |p, _| p.engine());
    mine.seek(30.);
    w.until("that it waits", |s| s.paused && s.group.is_some_and(|g| g.waiting));
    assert!(!w.there("note"), "not at once");
    w.after(900);
    assert!(w.there("note") && !w.there("note-button"));
    // The engine offers it after some time.
    let page = w.t.page.clone();
    let offers = |w: &mut Watching| {
        w.t.cx.update(|window, cx| page.update(cx, |p, cx| {
            let state = PlayerState { group: Some(GroupSigns { waiting: true, can_play_anyway: true }), ..p.state.clone() };
            p.follow(state, window, cx);
        }));
    };
    offers(&mut w);
    w.fake.clear();
    click(&mut w, "note-button");
    until_it_plays(&mut w, 1);
    w.t.until("no words", |cx| cx.update(|window, _| window.try_find("note").is_none()));
    assert!(w.fake.seen().iter().any(|r| r.path == "/SyncPlay/Unpause"));
    // Only when such signs are wanted.
    page.read_with(w.t.cx, |p, _| p.app.set_group_signs(false));
    offers(&mut w);
    w.after(900);
    assert!(!w.there("note"));
}

#[gpui_kit::test]
fn what_another_starts_can_be_joined(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    let ben = with_ben(&mut w);
    starts(&mut w, &ben, 1);
    until_it_plays(&mut w, 1);
    w.ask(Ask::Stop);
    w.closes();
    starts(&mut w, &ben, 2);
    w.t.until("the message", |cx| cx.update(|window, _| window.try_find("group-started-join").is_some()));
    assert!(said(&mut w).contains(&"Film 2 (2020) started in your group".to_owned()), "{:?}", said(&mut w));
    assert!(!w.state().open);
    click(&mut w, "group-started-join");
    until_it_plays(&mut w, 2);
}

/// Pressed and let go.
fn key(w: &mut Watching, key: &'static str) {
    w.t.cx.simulate_keystrokes(key);
    w.t.cx.simulate_event(KeyUpEvent { keystroke: Keystroke::parse(key).unwrap() });
    w.t.cx.run_until_parked();
}

fn focused(w: &mut Watching, id: &'static str) -> bool {
    w.t.cx.update(|window, _| window.try_find(id).is_some_and(|it| it.focused() == Some(true)))
}

/// The button is one of the others for Tab, and nothing gets through its menu to the film of all.
#[gpui_kit::test]
fn keys_and_mouse_stay_with_the_menu_of_the_group(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    let app = w.t.page.read_with(w.t.cx, |p, _| p.app.clone());
    app.set_player_right_click(PlayerRightClick::Menu);
    app.set_player_wheel(PlayerWheel::Skip);
    let ben = with_ben(&mut w);
    starts(&mut w, &ben, 1);
    until_it_plays(&mut w, 1);
    w.ask(Ask::Active);
    w.t.until("the button", |cx| cx.update(|window, _| window.try_find("together").is_some()));
    for _ in 0..30 {
        if focused(&mut w, "together") {
            break;
        }
        key(&mut w, "tab");
    }
    assert!(focused(&mut w, "together"));
    w.t.cx.update(|window, _| {
        let button = window.find("together");
        assert_eq!((button.role(), button.label()), (Some(Role::Button), Some("Watch together")));
    });
    key(&mut w, "enter");
    let lit = |w: &mut Watching, id: &str| {
        let id = SharedString::from(format!("panel:group/{id}"));
        w.t.cx.update(|window, _| window.find(id).selected() == Some(true))
    };
    // (Who is in it is only to be read.)
    key(&mut w, "down");
    assert!(lit(&mut w, "leave") && !lit(&mut w, "people"));
    let asked = |w: &Watching| w.fake.seen().iter().filter(|r| r.path == "/SyncPlay/Seek" || r.path == "/SyncPlay/Pause").count();
    let (before, loud) = (asked(&w), w.state().volume.percent);
    for it in ["left", "right", "pagedown", "home"] {
        key(&mut w, it);
    }
    w.t.cx.simulate_event(ScrollEvent { position: point(px(300.), px(400.)), delta: ScrollDelta::Lines(point(0., 3.)), ..Default::default() });
    right_click(&mut w, 300., 400.);
    std::thread::sleep(Duration::from_millis(150));
    w.t.cx.run_until_parked();
    let now = w.controls().read_with(w.t.cx, |c, _| c.menu_of());
    assert_eq!((now, asked(&w), w.state().volume.percent, w.state().paused), (Some("together"), before, loud, false));
    // The controls stay while it is open, whatever time they have.
    let controls = w.controls();
    w.after(20_000);
    assert!(w.there("menu") && controls.read_with(w.t.cx, |c, _| c.shown()));
    key(&mut w, "escape");
    assert!(!w.there("menu") && w.state().open && focused(&mut w, "together"));
}

/// A page still asked the server what to play. That was for the group, or is not wanted any more.
#[gpui_kit::test]
fn who_leaves_or_returns_takes_back_what_was_clicked(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    with_ben(&mut w);
    for what in ["back", "leave"] {
        let answered = Rc::<Cell<bool>>::default();
        let (done, page) = (answered.clone(), w.t.page.clone());
        page.update(w.t.cx, |p, cx| {
            let question = cx.spawn(async move |_, cx| {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                done.set(true);
            });
            wait::asks(Clicked::Item("another".into()), question, cx);
            p.group_chosen(what, cx);
        });
        w.after(1100);
        assert!(!answered.get(), "{what}");
    }
}

/// Nothing plays there yet, and what was clicked first does not come before what was clicked last.
#[gpui_kit::test]
fn what_is_still_fetched_is_taken_back_in_a_group(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    let ben = with_ben(&mut w);
    late_film(&mut w, 2);
    let page = w.t.page.clone();
    page.read_with(w.t.cx, |p, _| p.engine().play_id(format!("{:032x}", 2), PlayOptions::default()));
    w.until("the sign", |s| s.loading.is_some());
    page.read_with(w.t.cx, |p, _| p.asks_anew());
    std::thread::sleep(LATE + Duration::from_millis(300));
    w.after(50);
    assert!(!w.state().open && w.state().loading.is_none());
    // What the others play comes all the same.
    starts(&mut w, &ben, 1);
    page.read_with(w.t.cx, |p, _| p.asks_anew());
    until_it_plays(&mut w, 1);
}
