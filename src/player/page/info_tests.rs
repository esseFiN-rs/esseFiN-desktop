//! Playback info with a real mpv: what keys and buttons do, and what the engine is told.

use std::time::Duration;

use essefin_engine::video::player::info::{InfoState, Tab};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::WindowExt as _;
use gpui_kit::{TestAppContext, px};

use super::tests::{Watching, watch};
use crate::player::Ask;
use crate::player::info::Press;

impl Watching<'_> {
    fn info(&mut self) -> InfoState {
        self.controls().read_with(self.t.cx, |c, cx| c.info_view().read(cx).state.clone())
    }
    fn until_info(&mut self, what: &str, is_so: impl Fn(&InfoState) -> bool) {
        let controls = self.controls();
        self.t.until(what, |cx| controls.read_with(cx, |c, cx| is_so(&c.info_view().read(cx).state)));
    }
    fn notes(&mut self) -> usize {
        self.t.cx.update(|window, cx| window.notifications(cx).len())
    }
}

#[gpui_kit::test]
fn keys_open_it_and_turn_its_pages(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.film(1);
    w.t.cx.simulate_keystrokes("i");
    w.until_info("the card", |s| s.open && !s.large && s.facts.len() == 5);
    assert!(w.there("info") && w.there("info-fact-0"));
    // The engine reads for what shows, and it says that this is the card.
    w.t.cx.simulate_keystrokes("shift-i");
    w.until_info("the large one", |s| s.large && !s.sections.is_empty());
    // The window has room for the picture beside it: so the engine knows how wide both are.
    w.until_info("the switch", |s| s.can_make_room);
    w.t.cx.simulate_keystrokes("]");
    w.until_info("the next tab", |s| s.tab == Tab::Picture);
    w.t.cx.simulate_keystrokes("[");
    w.until_info("the first tab", |s| s.tab == Tab::Summary);
    w.t.cx.simulate_keystrokes("i");
    w.until_info("the end of it", |s| !s.open);
    assert!(!w.there("info"));
}

#[gpui_kit::test]
fn its_buttons_reach_the_engine(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.film(1);
    w.ask(Ask::Info(Press::Size));
    w.until_info("the large one", |s| s.open && s.large);
    w.ask(Ask::Info(Press::Select(Tab::All)));
    w.until_info("all of it", |s| s.tab == Tab::All && s.sections.iter().any(|s| s.heading));
    let (key, folded) = w.info().sections.iter().find(|s| s.heading).map(|s| (s.key, s.collapsed)).unwrap();
    w.ask(Ask::Info(Press::Fold(key)));
    w.until_info("the section", |s| s.sections.iter().any(|s| s.key == key && s.collapsed != folded));
    w.ask(Ask::Info(Press::Step(-1)));
    w.until_info("the tab before", |s| s.tab == Tab::Connection);
    w.ask(Ask::Info(Press::Pin));
    w.until_info("the pin", |s| s.pinned);
    w.ask(Ask::Info(Press::MakeRoom));
    w.until_info("the room", |s| s.make_room);
    w.ask(Ask::Info(Press::Size));
    w.until_info("the card", |s| !s.large);
    w.ask(Ask::Info(Press::Open(Tab::Sound)));
    w.until_info("the sound", |s| s.large && s.tab == Tab::Sound);
    w.ask(Ask::Info(Press::Close));
    w.until_info("the end of it", |s| !s.open);
}

/// Escape closes it before it leaves, and not at all while it is pinned.
#[gpui_kit::test]
fn escape_closes_it_first(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.film(1);
    w.ask(Ask::Info(Press::Size));
    w.until_info("it", |s| s.open);
    w.t.cx.simulate_keystrokes("escape");
    w.until_info("the end of it", |s| !s.open);
    assert!(w.state().open);
    w.ask(Ask::Info(Press::Size));
    w.until_info("it again", |s| s.open);
    w.ask(Ask::Info(Press::Pin));
    w.until_info("the pin", |s| s.pinned);
    w.t.cx.simulate_keystrokes("escape");
    w.closes();
}

/// What was in it had the keys: the player has them again.
#[gpui_kit::test]
fn keys_go_on_when_it_is_gone(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.film(1);
    w.ask(Ask::Info(Press::Size));
    w.until_info("it", |s| s.open && s.large);
    let info = w.controls().read_with(w.t.cx, |c, _| c.info_view());
    info.update(w.t.cx, |info, cx| {
        info.focus_tab();
        cx.notify();
    });
    w.t.cx.run_until_parked();
    assert!(w.t.cx.update(|window, cx| info.read(cx).has_keys(window)));
    w.ask(Ask::Info(Press::Close));
    w.until_info("the end of it", |s| !s.open);
    w.t.cx.simulate_keystrokes("space");
    w.until("the pause", |s| s.paused);
}

#[gpui_kit::test]
fn the_report_goes_to_the_clipboard(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.film(1);
    // While it is closed the keys are nobody's.
    w.t.cx.simulate_keystrokes("ctrl-c");
    std::thread::sleep(Duration::from_millis(50));
    w.t.cx.run_until_parked();
    assert_eq!(w.notes(), 0);
    w.t.cx.simulate_keystrokes("i");
    w.until_info("the card", |s| s.open);
    w.t.cx.simulate_keystrokes("ctrl-c");
    w.t.until("the note", |cx| cx.update(|window, cx| window.notifications(cx).len() == 1));
    let text = w.t.cx.read_from_clipboard().and_then(|c| c.text()).unwrap();
    assert!(text.starts_with("esseFiN") && text.contains("Toolkit: GPUI") && text.contains("UI 1280×800"), "{text}");
    assert!(!text.contains(fake_server::TOKEN));
}

#[gpui_kit::test]
fn what_can_help_is_done(cx: &mut TestAppContext) {
    use essefin_engine::video::player::info::Remedy;
    let mut w = watch(cx);
    w.film(1);
    w.ask(Ask::Info(Press::Size));
    w.until_info("it", |s| s.open && s.large);
    w.ask(Ask::Info(Press::Remedy(Remedy::LowerQuality)));
    w.t.until("the list", |cx| cx.update(|window, _| gpui_kit::test::TestWindowExt::try_find(window, "menu").is_some()));
    // Its choices stand there at once, at the side of the panel.
    let ids = w.controls().read_with(w.t.cx, |c, _| c.menu_ids());
    assert!(ids.len() > 3 && ids.iter().all(|id| id.starts_with("quality/")), "{ids:?}");
    let menu = w.t.cx.update(|window, _| gpui_kit::test::TestWindowExt::find(window, "menu").bounds());
    assert_eq!(menu.right(), px(1280. - 24.));
    w.t.cx.simulate_keystrokes("escape");
    assert!(!w.there("menu") && w.info().open);
    let before = w.state().playing.unwrap().item.id.clone();
    w.ask(Ask::Info(Press::Remedy(Remedy::ResetPlayer)));
    w.until("the film again", |s| s.cover.is_none() && s.playing.as_ref().is_some_and(|p| p.item.id == before));
}

/// Notes stand at the left, clear of the controls and of the lines of the subtitles.
#[gpui_kit::test]
fn notes_stand_clear_of_the_controls(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    w.film(1);
    w.t.cx.simulate_keystrokes("i");
    w.until_info("the card", |s| s.open);
    let margins = |w: &mut Watching| w.t.cx.update(|_, cx| cx.theme().notification.margins.clone());
    let taken = w.controls().read_with(w.t.cx, |c, _| c.clearance().0) as f32;
    assert!(taken > 50.);
    let at = margins(&mut w);
    assert_eq!((at.left, at.bottom), (px(24.), px(taken + 12.)));
    // Lower when the controls are gone, but not while one shows.
    w.after(3100);
    w.after(400);
    assert_eq!(margins(&mut w).bottom, px(24.));
}
