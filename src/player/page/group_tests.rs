//! A film for a group: the button over the video, its menu, and what it says.

use essefin_engine::jellyfin::start::Start;
use essefin_engine::runtime;
use essefin_engine::settings::app::PlayerControls;
use essefin_engine::video::player::{GroupSigns, PlayOptions, Player, PlayerState};
use fake_server::{Answer, Rule};
use gpui_kit::{TestAppContext, px};
use gpui_kit::test::TestWindowExt as _;

use super::tests::{Watching, watch};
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
