//! The page as the desktop sees it: over a bus that only the test is on.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use essefin_engine::api::models::BaseItemDto;
use essefin_engine::runtime;
use essefin_engine::video::player::PlayerEvent;
use fake_server::{Fake, TOKEN};
use gpui_kit::TestAppContext;
use zbus::{Connection, OwnedVariant, Variant};

use super::Desk;
use super::tests::{Watching, watch, watch_with};
use crate::look::pictures::Gallery;
use crate::player::Ask;
use crate::system::bus::pair::{self, Ends, Saver};
use crate::system::media::Command;
use crate::trial;

const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

struct Panel(Connection);

impl Panel {
    fn does(&self, method: &str) {
        runtime::handle().block_on(self.0.call_method(None::<&str>, PATH, Some(PLAYER), method, &())).unwrap();
    }
    fn set(&self, interface: &str, name: &str, value: Variant<'_>) {
        runtime::handle().block_on(self.0.call_method(None::<&str>, PATH, Some(PROPERTIES), "Set", &(interface, name, value))).unwrap();
    }
    fn get(&self, name: &str) -> OwnedVariant {
        let answer = runtime::handle().block_on(self.0.call_method(None::<&str>, PATH, Some(PROPERTIES), "Get", &(PLAYER, name))).unwrap();
        answer.body().deserialize().unwrap()
    }
    fn status(&self) -> String {
        self.get("PlaybackStatus").downcast_ref::<&str>().unwrap().to_owned()
    }
    fn about(&self) -> HashMap<String, OwnedVariant> {
        self.get("Metadata").try_into().unwrap()
    }
}

fn on_a_desktop(cx: &mut TestAppContext) -> (Watching<'_>, Panel, Ends) {
    let (bus, ends) = pair::bus();
    let w = watch_with(Desk { bus: Some(bus), ..trial::desk(trial::settings()) }, cx);
    let panel = Panel(ends.next(|b| b).expect("the player is on the bus"));
    (w, panel, ends)
}

#[gpui_kit::test]
fn the_desktop_shows_and_commands_the_film(cx: &mut TestAppContext) {
    let (mut w, panel, _ends) = on_a_desktop(cx);
    assert_eq!(panel.status(), "Stopped");
    w.film(1);
    assert_eq!(panel.status(), "Playing");
    assert_eq!(panel.about()["xesam:title"].downcast_ref::<&str>().unwrap(), "Film 1");
    // Only pauses, and only plays.
    for (method, paused) in [("Pause", true), ("Pause", true), ("Play", false), ("Play", false), ("PlayPause", true)] {
        panel.does(method);
        w.until(method, |s| s.paused == paused);
        // (The player is another thread: what would still change needs a moment.)
        std::thread::sleep(Duration::from_millis(100));
        w.after(0);
        assert_eq!(w.state().paused, paused, "{method}");
    }
    w.t.until("the word of it", |_| panel.status() == "Paused");
    panel.set(PLAYER, "Volume", 0.3.into());
    w.until("the volume", |s| s.volume.percent == 30.);
    panel.set(PLAYER, "Rate", 1.5.into());
    w.until("the speed", |s| s.speed == 1.5);
    panel.set("org.mpris.MediaPlayer2", "Fullscreen", true.into());
    w.t.until("full screen", |cx| cx.update(|window, _| window.is_fullscreen()));
    panel.set("org.mpris.MediaPlayer2", "Fullscreen", true.into());
    w.after(50);
    assert!(w.full());
    // One film in full screen is not the program in full screen.
    assert!(!w.settings().get_bool("main", "fullscreen"));
    panel.does("Stop");
    w.closes();
    w.t.until("the word that it is over", |_| panel.status() == "Stopped");
}

#[gpui_kit::test]
fn a_panel_moves_the_film(cx: &mut TestAppContext) {
    let (mut w, panel, _ends) = on_a_desktop(cx);
    w.film(1);
    runtime::handle().block_on(panel.0.call_method(None::<&str>, PATH, Some(PLAYER), "Seek", &(30_000_000_i64,))).unwrap();
    let page = w.t.page.clone();
    w.t.until("the place", |cx| page.read_with(cx, |p, _| p.position.at >= 29.));
    let at = || panel.get("Position").downcast_ref::<i64>().unwrap();
    w.t.until("the word of it", |_| at() >= 29_000_000);
}

/// The server gives pictures only to whoever is signed in. The desktop gets a file, and never the
/// word that opens the server.
#[gpui_kit::test]
fn the_picture_is_a_file(cx: &mut TestAppContext) {
    let (mut w, panel, _ends) = on_a_desktop(cx);
    let tags = HashMap::from([("Primary".to_owned(), "p1".to_owned())]);
    let film = trial::film(&w.fake, 1, 60);
    w.play(BaseItemDto { image_tags: Some(tags), ..film });
    w.t.until("the picture", |_| panel.about().contains_key("mpris:artUrl"));
    let about = panel.about();
    let address = about["mpris:artUrl"].downcast_ref::<&str>().unwrap();
    assert!(std::path::Path::new(address.strip_prefix("file://").unwrap()).is_file(), "{address}");
    assert!(!format!("{about:?}").contains(TOKEN));
}

/// Nothing is kept on the disk, so there is no file: the desktop shows the film without a picture.
#[gpui_kit::test]
fn without_kept_pictures_the_desktop_has_the_rest(cx: &mut TestAppContext) {
    let (mut w, panel, _ends) = on_a_desktop(cx);
    w.t.cx.update(|_, cx| Gallery::store(cx).set_limit(0));
    let asked = |fake: &Fake| fake.seen().iter().filter(|r| r.path.ends_with("/Images/Primary")).count();
    for n in 1..=2 {
        let tags = HashMap::from([("Primary".to_owned(), "p1".to_owned())]);
        let film = trial::film(&w.fake, n, 60);
        let before = asked(&w.fake);
        w.play(BaseItemDto { image_tags: Some(tags), ..film });
        w.t.until("the question for the picture", |_| asked(&w.fake) > before);
        std::thread::sleep(Duration::from_millis(300));
        w.after(100);
        let about = panel.about();
        assert_eq!(about["xesam:title"].downcast_ref::<&str>().unwrap(), format!("Film {n}"));
        assert!(!about.contains_key("mpris:artUrl"), "{about:?}");
        // And it is not asked for again and again.
        let before = asked(&w.fake);
        std::thread::sleep(Duration::from_millis(300));
        w.after(1000);
        assert_eq!((asked(&w.fake), panel.status()), (before, "Playing".into()));
    }
}

/// What the screen saver hears next, while the window goes on.
fn hears(w: &mut Watching, heard: &Receiver<String>) -> String {
    let word = std::cell::RefCell::new(None);
    w.t.until("a word to the screen saver", |_| {
        word.replace(heard.try_recv().ok());
        word.borrow().is_some()
    });
    word.take().unwrap()
}

#[gpui_kit::test]
fn the_screen_stays_on_while_it_plays_and_not_while_it_is_paused(cx: &mut TestAppContext) {
    let (mut w, _panel, ends) = on_a_desktop(cx);
    let (tell, heard) = channel();
    w.film(1);
    let saver = |tell: &std::sync::mpsc::Sender<String>| {
        let saver = Saver(tell.clone());
        ends.next(|b| b.serve_at("/org/freedesktop/ScreenSaver", saver)).expect("the screen saver is asked")
    };
    let _first = saver(&tell);
    assert_eq!(hears(&mut w, &heard), "esseFiN playing");
    w.ask(Ask::PlayPause);
    w.until("the pause", |s| s.paused);
    assert_eq!(hears(&mut w, &heard), "over 7");
    w.ask(Ask::PlayPause);
    w.until("the film", |s| !s.paused);
    let _second = saver(&tell);
    assert_eq!(hears(&mut w, &heard), "esseFiN playing");
    w.ask(Ask::Stop);
    w.closes();
    assert_eq!(hears(&mut w, &heard), "over 7");
}

/// Without a desktop that has them, the keys of the keyboard come to the window.
#[gpui_kit::test]
fn forward_and_rewind_skip(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.film(1);
    let page = w.t.page.clone();
    let mut command = |command, there: fn(f64) -> bool| {
        w.t.cx.update(|window, cx| page.update(cx, |p, cx| p.commanded(command, window, cx)));
        w.t.until("the place", |cx| page.read_with(cx, |p, _| there(p.position.at)));
    };
    command(Command::SeekTo(20.), |at| (20. ..25.).contains(&at));
    command(Command::Forward, |at| at >= 30.);
    command(Command::Rewind, |at| at < 30.);
}

#[gpui_kit::test]
fn a_saved_frame_can_be_looked_at_in_its_folder(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.film(1);
    let page = w.t.page.clone();
    let saved = PlayerEvent::FrameSaved { text: "Frame saved".into(), file: "/pictures/film.png".into() };
    w.t.cx.update(|window, cx| page.update(cx, |p, cx| p.heard(saved, window, cx)));
    w.t.cx.run_until_parked();
    assert!(w.there("show-in-folder"));
    w.after(5000);
    w.after(1000);
    assert!(w.t.cx.update(|window, cx| crate::notes::shown(window, cx).is_empty()));
}
