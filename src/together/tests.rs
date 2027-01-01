//! The button in the title bar, in the whole window, with somebody else at the same server.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use essefin_engine::jellyfin::start::Start;
use essefin_engine::preferences::Kind;
use essefin_engine::runtime;
use essefin_engine::video::player::PlayOptions;
use fake_server::{Answer, Fake, Rule};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{KeyUpEvent, Keystroke, Role, TestAppContext};
use serde_json::Value;

use crate::look::wait::{self, Clicked};
use crate::shell::Shell;
use crate::trial::{self, Trial};

fn open<'a>(fake: &Fake, cx: &'a mut TestAppContext) -> Trial<'a, Shell> {
    let (storage, tokens) = trial::again(fake);
    let mut t = trial::open(storage, tokens, cx);
    until(&mut t, "home", "settings");
    t
}

fn there(t: &mut Trial<Shell>, id: &'static str) -> bool {
    t.cx.update(|window, _| window.try_find(id).is_some())
}

fn until(t: &mut Trial<Shell>, what: &str, id: &'static str) {
    t.until(what, |cx| cx.update(|window, _| window.try_find(id).is_some()));
}

fn click(t: &mut Trial<Shell>, id: &'static str) {
    t.cx.update(|window, cx| window.click(id, cx));
    t.cx.run_until_parked();
}

#[gpui_kit::test]
fn who_may_not_use_groups_has_no_button(cx: &mut TestAppContext) {
    for (access, button, create) in [("None", false, false), ("JoinGroups", true, false), ("CreateAndJoinGroups", true, true)] {
        let fake = trial::server();
        let mut user: Value = runtime::handle().block_on(async {
            let client = trial::session(&fake).client.clone();
            serde_json::to_value(client.get_current_user().await.unwrap()).unwrap()
        });
        user["Policy"]["SyncPlayAccess"] = access.into();
        fake.rule(Rule { path: "/Users/Me".into(), answer: Answer::Json(user), ..Default::default() });
        let mut t = open(&fake, cx);
        assert_eq!(there(&mut t, "together"), button, "{access}");
        if button {
            click(&mut t, "together");
            until(&mut t, "the panel", "no-groups");
            assert_eq!(there(&mut t, "group-create"), create, "{access}");
        }
    }
}

#[gpui_kit::test]
fn a_group_is_made_and_left(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = open(&fake, cx);
    assert!(!there(&mut t, "together-dot"));
    click(&mut t, "together");
    until(&mut t, "that there is none", "no-groups");
    click(&mut t, "group-create");
    until(&mut t, "the group", "group-here");
    assert!(there(&mut t, "together-dot") && there(&mut t, "group-hint") && there(&mut t, "group-leave"));
    assert!(!there(&mut t, "group-create") && !there(&mut t, "group-back"));
    assert_eq!(fake.group().unwrap().people, ["demo"]);
    // The switches are the program's.
    let app = t.page.read_with(t.cx, |shell, cx| shell.player().unwrap().read(cx).engine()).preferences();
    let on = move |id: &str| app.pages().iter().flat_map(|p| &p.cards).flat_map(|c| &c.rows).find(|r| r.id == id).map(|r| r.kind.clone());
    t.until("both of them in the settings", |_| ["groupSigns", "groupRejoins"].iter().all(|id| matches!(on(id), Some(Kind::Switch(true)))));
    click(&mut t, "group-leave");
    until(&mut t, "that it is over", "group-create");
    assert!(!there(&mut t, "together-dot"));
    // (The button tells it at once, and the server hears of it a moment later.)
    t.until("the server's word", |_| fake.group().is_none());
    t.cx.simulate_keystrokes("escape");
    t.cx.run_until_parked();
    assert!(!there(&mut t, "together-panel"));
}

#[gpui_kit::test]
fn what_another_plays_opens_here(cx: &mut TestAppContext) {
    let fake = trial::server();
    let ben = trial::another(&fake, "ben");
    runtime::handle().block_on(ben.together().create("Evening".into())).unwrap();
    let mut t = open(&fake, cx);
    click(&mut t, "together");
    t.until("the group", |cx| cx.update(|window, _| window.try_find(("group-join", 0usize)).is_some()));
    t.cx.update(|window, cx| window.click(("group-join", 0usize), cx));
    until(&mut t, "that it is in", "group-here");
    assert_eq!(fake.group().unwrap().people.len(), 2);

    let film = trial::film_by_id(&fake, 1, 60);
    ben.play(Start::from(film).items, PlayOptions::default());
    let shell = t.page.clone();
    let open = move |cx: &mut gpui_kit::VisualTestContext| shell.read_with(cx, |shell, cx| shell.player().unwrap().read(cx).open());
    t.until("the film", open.clone());
    t.cx.run_until_parked();
    assert!(!there(&mut t, "together-panel"), "it went away");

    // Who closes the player gets back from the panel.
    let player = t.page.read_with(t.cx, |shell, cx| shell.player().unwrap().read(cx).engine());
    player.leave();
    t.until("the end here", |cx| !open(cx));
    click(&mut t, "together");
    until(&mut t, "the way back", "group-back");
    click(&mut t, "group-back");
    t.until("the film again", open);
    assert!(!there(&mut t, "together-panel"));
}

fn focused(t: &mut Trial<Shell>, id: &'static str) -> bool {
    t.cx.update(|window, _| window.try_find(id).is_some_and(|it| it.focused() == Some(true)))
}

/// Pressed and let go.
fn key(t: &mut Trial<Shell>, key: &'static str) {
    t.cx.simulate_keystrokes(key);
    t.cx.simulate_event(KeyUpEvent { keystroke: Keystroke::parse(key).unwrap() });
    t.cx.run_until_parked();
}

fn tab_to(t: &mut Trial<Shell>, id: &'static str) {
    for _ in 0..30 {
        if focused(t, id) {
            return;
        }
        key(t, "tab");
    }
    panic!("Tab does not get to {id}");
}

/// Tab gets to the button as to its neighbours, and what opens keeps the keys until Escape.
#[gpui_kit::test]
fn the_keyboard_opens_it_and_gets_back(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = open(&fake, cx);
    until(&mut t, "the cards", "banner-play");
    tab_to(&mut t, "together");
    t.cx.update(|window, _| {
        let button = window.find("together");
        assert_eq!((button.role(), button.label()), (Some(Role::Button), Some("Watch together")));
    });
    key(&mut t, "enter");
    until(&mut t, "the panel", "no-groups");
    // The arrows do not go from card to card behind it.
    for way in ["down", "right", "up"] {
        key(&mut t, way);
    }
    let card = |cx: &mut gpui_kit::VisualTestContext| cx.update(|window, _| (0..9usize).any(|n| window.try_find(("tile", n)).is_some_and(|tile| tile.focused() == Some(true))));
    assert!(there(&mut t, "together-panel") && !card(t.cx));
    tab_to(&mut t, "group-create");
    assert!(there(&mut t, "together-panel"));
    assert_eq!(t.cx.update(|window, _| trial::nameless(window)), Vec::<String>::new());
    key(&mut t, "enter");
    until(&mut t, "the group", "group-here");
    t.cx.update(|window, _| {
        assert_eq!(window.find("together").label(), Some("Watching together in demo's group"));
        assert_eq!((window.find("group-here").role(), window.find("group-here").label()), (Some(Role::Group), Some("demo's group, demo")));
        assert_eq!(trial::nameless(window), Vec::<String>::new());
    });
    tab_to(&mut t, "group-leave");
    key(&mut t, "enter");
    until(&mut t, "that it is over", "group-create");
    key(&mut t, "tab");
    assert!(focused(&mut t, "group-create"));
    key(&mut t, "escape");
    assert!(!there(&mut t, "together-panel") && focused(&mut t, "together"));
}

/// The sheet of all keys lies over everything else, and the page has the keys after it.
#[gpui_kit::test]
fn the_sheet_of_the_keys_takes_its_place(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = open(&fake, cx);
    click(&mut t, "together");
    until(&mut t, "the panel", "no-groups");
    key(&mut t, "f1");
    assert!(there(&mut t, "shortcuts") && !there(&mut t, "together-panel"));
    key(&mut t, "escape");
    assert!(!there(&mut t, "shortcuts") && !there(&mut t, "together-panel"));
    key(&mut t, "f1");
    assert!(there(&mut t, "shortcuts"), "the keys are somewhere");
}

/// Opened with the mouse, the keys go on in the panel too.
#[gpui_kit::test]
fn the_mouse_opens_it_for_the_keys_too(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = open(&fake, cx);
    until(&mut t, "the cards", "banner-play");
    click(&mut t, "together");
    until(&mut t, "the panel", "no-groups");
    key(&mut t, "tab");
    assert!(there(&mut t, "together-panel") && focused(&mut t, "group-create"));
    key(&mut t, "escape");
    assert!(!there(&mut t, "together-panel"));
}

/// A page still asked what to play when somebody joins: that does not break into the film of the group.
#[gpui_kit::test]
fn who_joins_takes_back_what_was_clicked(cx: &mut TestAppContext) {
    let fake = trial::server();
    let ben = trial::another(&fake, "ben");
    runtime::handle().block_on(ben.together().create("Evening".into())).unwrap();
    let mut t = open(&fake, cx);
    click(&mut t, "together");
    t.until("the group", |cx| cx.update(|window, _| window.try_find(("group-join", 0usize)).is_some()));
    let answered = Rc::<Cell<bool>>::default();
    let done = answered.clone();
    t.cx.update(|window, cx| {
        let question = cx.spawn(async move |cx| {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            done.set(true);
        });
        wait::asks(Clicked::Item("another".into()), question, cx);
        window.click(("group-join", 0usize), cx);
    });
    until(&mut t, "that it is in", "group-here");
    t.cx.executor().advance_clock(Duration::from_millis(1100));
    t.cx.run_until_parked();
    assert!(!answered.get());
}

/// The panel goes when the film comes, and the player has the keys from then on.
#[gpui_kit::test]
fn the_film_takes_the_keys_from_the_panel(cx: &mut TestAppContext) {
    for by_key in [false, true] {
        let fake = trial::server();
        let ben = trial::another(&fake, "ben");
        runtime::handle().block_on(ben.together().create("Evening".into())).unwrap();
        let mut t = open(&fake, cx);
        if by_key {
            until(&mut t, "the cards", "banner-play");
            tab_to(&mut t, "together");
            key(&mut t, "enter");
        } else {
            click(&mut t, "together");
        }
        t.until("the group", |cx| cx.update(|window, _| window.try_find(("group-join", 0usize)).is_some()));
        t.cx.update(|window, cx| window.click(("group-join", 0usize), cx));
        until(&mut t, "that it is in", "group-here");
        let film = trial::film_by_id(&fake, 1, 60);
        ben.play(Start::from(film).items, PlayOptions::default());
        let player = t.page.read_with(t.cx, |shell, cx| shell.player().unwrap().read(cx).engine());
        let now = || player.watch().borrow().clone();
        t.until("the film", |_| now().open && now().cover.is_none() && !now().paused);
        t.cx.run_until_parked();
        key(&mut t, "space");
        t.until("the pause", |_| now().paused);
        key(&mut t, "escape");
        t.until("the end here", |_| !now().open);
        t.cx.run_until_parked();
        key(&mut t, "down");
        key(&mut t, "f1");
        assert!(there(&mut t, "shortcuts"), "{by_key}: the keys are somewhere");
    }
}
