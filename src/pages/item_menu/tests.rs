use core::prelude::v1::test;
use std::time::Duration;

use fake_server::{Answer, Fake, Rule, TOKEN};
use gpui_kit::component::WindowExt as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Modifiers, MouseButton, TestAppContext, point, px};

use crate::shell::Shell;
use crate::trial::{self, Trial};

const RESUME: &str = "resume";

/// Home, with one film that was begun.
fn home<'a>(fake: &Fake, cx: &'a mut TestAppContext) -> Trial<'a, Shell> {
    trial::begun(fake, trial::film(fake, 1, 60), 10);
    let (storage, tokens) = trial::again(fake);
    let mut t = trial::open(storage, tokens, cx);
    t.until("the film", |cx| cx.update(|window, _| window.try_find((RESUME, 0usize)).is_some()));
    t
}

/// The right button on the first card of "Continue watching".
fn open(t: &mut Trial<Shell>) {
    let at = t.cx.update(|window, _| window.find((RESUME, 0usize)).bounds().center());
    t.cx.simulate_mouse_move(at, None, Modifiers::default());
    t.cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    t.cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    t.until("the menu", |cx| offers(cx, "Play from beginning"));
}

/// The menu does not wait long for the server, so a busy machine may show it without this.
fn open_with(t: &mut Trial<Shell>, what: &str) {
    for _ in 0..20 {
        open(t);
        if offers(t.cx, what) {
            return;
        }
        t.cx.simulate_keystrokes("escape");
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("never offered: {what}");
}

fn there(cx: &mut gpui_kit::VisualTestContext, what: &'static str) -> bool {
    cx.update(|window, _| window.try_find(what).is_some())
}

/// The open menu has this line.
fn offers(cx: &mut gpui_kit::VisualTestContext, what: &str) -> bool {
    cx.update(|window, _| trial::line(window, what).is_some())
}

fn sent(fake: &Fake, method: &str, path: &str) -> usize {
    fake.seen().iter().filter(|r| r.method == method && r.path.starts_with(path)).count()
}

#[gpui_kit::test]
fn a_card_has_a_menu_that_marks(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = home(&fake, cx);
    open(&mut t);
    // What comes with a later stage is not offered.
    assert!(!offers(t.cx, "Add to playlist") && !offers(t.cx, "Edit metadata"));
    t.cx.update(|window, cx| trial::choose(window, "Mark played", cx));
    t.until("the mark", |_| sent(&fake, "POST", "/UserPlayedItems/") == 1);
    t.until("no menu", |cx| !offers(cx, "Play from beginning"));
}

#[gpui_kit::test]
fn escape_closes_the_menu_and_not_the_page(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = home(&fake, cx);
    t.cx.update(|window, cx| window.click("settings", cx));
    t.cx.simulate_keystrokes("escape");
    t.until("home again", |cx| there(cx, "banner-play"));
    open(&mut t);
    t.cx.simulate_keystrokes("escape");
    t.until("no menu", |cx| !offers(cx, "Play from beginning"));
    assert!(there(t.cx, "banner-play"));
    // The keys are the page's again.
    t.cx.simulate_keystrokes("f1");
    t.until("the sheet of keys", |cx| there(cx, "shortcut-0"));
}

/// KUR-025: also with the keyboard, on the card that has the focus.
#[gpui_kit::test]
fn a_key_opens_the_menu(cx: &mut TestAppContext) {
    let fake = trial::server();
    let t = home(&fake, cx);
    for _ in 0..40 {
        t.cx.simulate_keystrokes("tab shift-f10");
        // (As long as a menu may take: a late one must not come over the next.)
        std::thread::sleep(Duration::from_millis(170));
        t.cx.run_until_parked();
        if offers(t.cx, "Play from beginning") {
            return;
        }
        t.cx.simulate_keystrokes("escape");
    }
    panic!("no card got the focus");
}

/// The card of "Continue watching" that has the keys.
fn resumed(cx: &mut gpui_kit::VisualTestContext) -> bool {
    cx.update(|window, _| window.find((RESUME, 0usize)).focused() == Some(true))
}

/// The key for menus, where there is one. In the menu the arrows are its own, and in a field the text's.
#[gpui_kit::test]
fn the_arrows_lead_to_a_card_and_into_its_menu(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = home(&fake, cx);
    t.cx.simulate_keystrokes("down down");
    assert!(resumed(t.cx));
    t.cx.simulate_keystrokes("menu");
    t.until("the menu", |cx| offers(cx, "Play from beginning"));
    t.cx.simulate_keystrokes("down down right");
    assert!(!resumed(t.cx) && offers(t.cx, "Play from beginning"));
    t.cx.simulate_keystrokes("escape");
    t.until("no menu", |cx| !offers(cx, "Play from beginning"));
    assert!(resumed(t.cx), "it has them again");
    let search = t.page.read_with(t.cx, |shell, _| shell.search());
    t.cx.update(|window, cx| search.update(cx, |field, cx| field.focus(window, cx)));
    t.cx.simulate_keystrokes("up down left right home end");
    assert!(!resumed(t.cx));
    assert!(t.cx.update(|window, cx| gpui_kit::Focusable::focus_handle(&search, cx).is_focused(window)));
}

/// A library on Home has one as well, and it opens where the library is.
#[gpui_kit::test]
fn a_library_on_home_has_a_menu(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = home(&fake, cx);
    let tile = ("tile", 1usize);
    let at = t.cx.update(|window, _| window.find(tile).bounds());
    t.cx.update(|window, cx| window.right_click(tile, cx));
    t.until("the menu", |cx| there(cx, "popup-menu"));
    t.cx.simulate_keystrokes("escape");
    t.until("no menu", |cx| !there(cx, "popup-menu"));
    for _ in 0..40 {
        t.cx.simulate_keystrokes("tab shift-f10");
        // (As long as a menu may take.)
        std::thread::sleep(Duration::from_millis(170));
        t.cx.run_until_parked();
        let menu = t.cx.update(|window, _| window.try_find("popup-menu").map(|menu| menu.bounds()));
        t.cx.simulate_keystrokes("escape");
        if menu.is_some_and(|menu| at.contains(&menu.origin)) {
            // Enter opens it, as a click does.
            t.until("no menu", |cx| !there(cx, "popup-menu"));
            t.cx.update(|window, cx| window.press("enter", cx));
            return t.until("the library", |cx| cx.update(|window, _| window.try_find(("card", 0usize)).is_some()));
        }
    }
    panic!("no menu at the library");
}

/// KUR-028: what was taken out of the row can be put back for six seconds.
#[gpui_kit::test]
fn removing_from_continue_watching_can_be_undone(cx: &mut TestAppContext) {
    let fake = trial::server();
    let id = trial::film(&fake, 1, 60).id.unwrap();
    fake.rule(Rule { path: format!("/UserItems/{id}/UserData"), answer: Answer::Json(serde_json::json!({})), ..Default::default() });
    let mut t = home(&fake, cx);
    open(&mut t);
    t.cx.update(|window, cx| trial::choose(window, "Remove from continue watching", cx));
    t.until("the note", |cx| there(cx, "undo-mark"));
    let before = sent(&fake, "POST", "/UserItems/");
    t.cx.executor().advance_clock(Duration::from_secs(1));
    t.cx.update(|window, cx| window.click("undo-mark", cx));
    t.until("the position back", |_| sent(&fake, "POST", "/UserItems/") > before);
}

#[gpui_kit::test]
fn deleting_asks_first(cx: &mut TestAppContext) {
    let fake = trial::server();
    let film = trial::film(&fake, 1, 60);
    let id = film.id.clone().unwrap();
    let mut whole = serde_json::to_value(&film).unwrap();
    whole["CanDelete"] = true.into();
    whole["UserData"] = serde_json::json!({ "PlaybackPositionTicks": 100_000_000 });
    fake.rule(Rule { path: format!("/Items/{id}"), answer: Answer::Json(whole), ..Default::default() });
    let mut t = home(&fake, cx);
    let asks = |cx: &mut gpui_kit::VisualTestContext| cx.update(|window, cx| window.has_active_dialog(cx));
    open_with(&mut t, "Delete media");
    t.cx.update(|window, cx| trial::choose(window, "Delete media", cx));
    t.until("the question", asks);
    t.cx.simulate_keystrokes("escape");
    t.until("no question", |cx| !asks(cx));
    assert_eq!(sent(&fake, "DELETE", "/Items/"), 0);
    open_with(&mut t, "Delete media");
    t.cx.update(|window, cx| trial::choose(window, "Delete media", cx));
    t.until("the question once more", asks);
    t.cx.executor().advance_clock(Duration::from_secs(1));
    t.cx.update(|window, cx| window.click("ok", cx));
    t.until("the end of the film", |_| sent(&fake, "DELETE", "/Items/") == 1);
}

/// Who gives the address of a stream away gives away the sign-in, and hears that.
#[gpui_kit::test]
fn a_copied_stream_holds_the_sign_in(cx: &mut TestAppContext) {
    let fake = trial::server();
    let film = trial::film(&fake, 1, 60);
    let id = film.id.clone().unwrap();
    let mut whole = serde_json::to_value(&film).unwrap();
    whole["CanDownload"] = true.into();
    whole["UserData"] = serde_json::json!({ "PlaybackPositionTicks": 100_000_000 });
    fake.rule(Rule { path: format!("/Items/{id}"), answer: Answer::Json(whole), ..Default::default() });
    let mut t = home(&fake, cx);
    open_with(&mut t, "Copy stream URL");
    t.cx.update(|window, cx| trial::choose(window, "Copy stream URL", cx));
    t.until("the note", |cx| cx.update(|window, cx| crate::notes::shown(window, cx).len() == 1));
    let text = t.cx.update(|_, cx| cx.read_from_clipboard()).and_then(|it| it.text()).unwrap();
    assert!(text.contains(&id) && text.contains(TOKEN));
    // A link to the page of an item holds none.
    assert_eq!([true, false].map(super::copied), ["CopyStreamURLHoldsSignIn", "LinkCopied"]);
}

/// The buttons on the picture are there while the pointer is.
#[gpui_kit::test]
fn a_card_has_buttons_under_the_pointer(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut t = home(&fake, cx);
    let at = t.cx.update(|window, _| window.find((RESUME, 0usize)).bounds().center());
    t.cx.simulate_mouse_move(at, None, Modifiers::default());
    t.cx.run_until_parked();
    t.cx.update(|window, cx| window.within((RESUME, 0usize)).click("mark-favorite", cx));
    t.until("the favourite", |_| sent(&fake, "POST", "/UserFavoriteItems/") == 1);
    // It opened nothing.
    assert!(there(t.cx, "banner-play"));
    t.cx.update(|window, cx| window.within((RESUME, 0usize)).click("play-card", cx));
    t.until("the player", |cx| !there(cx, "banner-play"));
}

/// Without the pointer on it a card is only its picture, and a click opens it.
#[gpui_kit::test]
fn the_buttons_take_no_clicks_while_nobody_sees_them(cx: &mut TestAppContext) {
    let fake = trial::server();
    let t = home(&fake, cx);
    t.cx.simulate_mouse_move(point(px(1.), px(1.)), None, Modifiers::default());
    t.cx.run_until_parked();
    let seen = t.cx.update(|window, _| window.within((RESUME, 0usize)).try_find("play-card").is_some_and(|b| b.visible()));
    assert!(!seen);
}
