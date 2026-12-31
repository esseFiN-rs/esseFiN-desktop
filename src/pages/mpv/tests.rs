//! The pages with a real mpv that shows and sounds nothing, and files of their own.

use std::path::PathBuf;
use std::time::Duration;

use essefin_engine::video::player::ConfigState;
use essefin_engine::video::player::config::{ConfigAnswer, ConfigTab, Pressed};
use fake_server::Fake;
use gpui_kit::component::WindowExt as _;
use gpui_kit::test::{ClickOptions, TestWindowExt as _};
use gpui_kit::{Entity, Modifiers, MouseButton, SharedString, TestAppContext, point, px, size};

use super::MpvPage;
use crate::player::PlayerPage;
use crate::trial::{self, Trial};

struct Pages<'a> {
    t: Trial<'a, MpvPage>,
    _player: Entity<PlayerPage>,
    _fake: Fake,
    folder: PathBuf,
}

fn open<'a>(cx: &'a mut TestAppContext, files: &[(&str, &str)], tab: ConfigTab) -> Pages<'a> {
    let fake = trial::server();
    let (session, desk) = (trial::session(&fake), trial::desk(trial::settings()));
    let folder = desk.config.join("mpv");
    for (name, text) in files {
        let file = folder.join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
    let mut player = None;
    let t = trial::page(cx, |window, cx| {
        let made = cx.new(|cx| PlayerPage::new(session, desk, window, cx));
        let page = MpvPage::new(&made.read(cx).engine(), window, cx);
        player = Some(made);
        page
    });
    let mut p = Pages { t, _player: player.unwrap(), _fake: fake, folder };
    p.t.page.read_with(p.t.cx, |page, _| page.config().open(tab));
    p.until("the page", |s| s.open);
    p
}

use gpui_kit::AppContext as _;

impl Pages<'_> {
    fn state(&mut self) -> ConfigState {
        self.t.page.read_with(self.t.cx, |p, _| p.state.clone())
    }
    fn until(&mut self, what: &str, is_so: impl Fn(&ConfigState) -> bool) {
        let page = self.t.page.clone();
        self.t.until(what, |cx| page.read_with(cx, |p, _| is_so(&p.state)));
    }
    /// Until this is on the screen.
    fn comes(&mut self, id: impl Into<SharedString>) {
        let id = id.into();
        self.t.until(&id.clone(), |cx| cx.update(|window, _| window.try_find(id.clone()).is_some()));
    }
    fn there(&mut self, id: impl Into<SharedString>) -> bool {
        let id = id.into();
        self.t.cx.run_until_parked();
        self.t.cx.update(|window, _| window.try_find(id).is_some())
    }
    fn click(&mut self, id: impl Into<SharedString>) {
        let id = id.into();
        // (The word of a change comes a moment after it.)
        self.t.until(&id.clone(), |cx| cx.update(|window, _| window.try_find(id.clone()).is_some_and(|e| e.disabled() != Some(true))));
        self.t.cx.update(|window, cx| window.click(id, cx));
        self.t.cx.run_until_parked();
    }
    /// The one of a few beside each other.
    fn pill(&mut self, id: &'static str, n: usize) {
        self.t.cx.update(|window, cx| window.click((id, n), cx));
        self.t.cx.run_until_parked();
    }
    fn top(&mut self, id: impl Into<SharedString>) -> f32 {
        let id = id.into();
        self.t.cx.run_until_parked();
        self.t.cx.update(|window, _| f32::from(window.find(id).bounds().top()))
    }
    /// In place of what stands in this field.
    fn fill(&mut self, id: impl Into<SharedString>, text: &str) {
        self.click(id);
        self.t.cx.simulate_keystrokes("ctrl-a backspace");
        self.t.cx.simulate_input(text);
        self.t.cx.run_until_parked();
    }
    fn keys(&mut self, keys: &str) {
        self.t.cx.simulate_keystrokes(keys);
        self.t.cx.run_until_parked();
    }
    fn file(&self, name: &str) -> String {
        std::fs::read_to_string(self.folder.join(name)).unwrap_or_default()
    }
    fn saves(&mut self) {
        self.keys("ctrl-s");
        self.until("it to be saved", |s| !s.dirty && s.status.starts_with("Saved"));
    }
    fn wide(&mut self, wide: f32, high: f32) {
        self.t.cx.simulate_resize(size(px(wide), px(high)));
        self.t.cx.run_until_parked();
    }
}

const TOP: ConfigTab = ConfigTab::Options;

#[gpui_kit::test]
fn an_option_is_set_and_saved(cx: &mut TestAppContext) {
    let mut p = open(cx, &[("mpv.conf", "# mine\ncontrast=7\ndeband=yes\n")], TOP);
    p.comes("mpv:yours contrast");
    assert!(!p.there("mpv-back-nowhere") && p.there("mpv-set:yours contrast") && p.there("mpv-slide:yours contrast"));
    // Nothing to save, nothing to revert.
    let usable = |p: &mut Pages, id: &'static str| p.t.cx.update(|window, _| window.find(id).disabled() != Some(true));
    assert!(!usable(&mut p, "mpv-save") && !usable(&mut p, "mpv-revert"));
    p.fill("mpv-set:yours contrast", "9");
    p.until("the change", |s| s.dirty && s.can_save);
    p.t.cx.run_until_parked();
    assert!(usable(&mut p, "mpv-save") && usable(&mut p, "mpv-revert"));
    assert_eq!(p.file("mpv.conf"), "# mine\ncontrast=7\ndeband=yes\n");
    p.saves();
    assert_eq!(p.file("mpv.conf"), "# mine\ncontrast=9\ndeband=yes\n");
    // A switch.
    p.click("mpv-set:yours deband");
    p.click("mpv-save");
    p.until("it to be saved", |s| !s.dirty);
    assert_eq!(p.file("mpv.conf"), "# mine\ncontrast=9\ndeband=no\n");
    // The slider, by its keys.
    p.click("mpv-slide:yours contrast");
    p.until("the slider", |s| s.dirty);
    p.click("mpv-revert");
    p.until("the file again", |s| !s.dirty);
    // Out of the file.
    p.click("mpv-unset:yours deband");
    p.saves();
    assert_eq!(p.file("mpv.conf"), "# mine\ncontrast=9\n");
}

#[gpui_kit::test]
fn a_mistake_is_said_and_not_saved(cx: &mut TestAppContext) {
    let mut p = open(cx, &[("mpv.conf", "contrast=7\n")], TOP);
    p.fill("mpv-set:yours contrast", "much");
    p.until("the mistake", |s| s.warns && !s.can_save);
    p.keys("ctrl-s");
    std::thread::sleep(Duration::from_millis(100));
    p.t.cx.run_until_parked();
    assert_eq!(p.file("mpv.conf"), "contrast=7\n");
    assert!(p.state().dirty);
}

/// What is above it gets a row more, and the row somebody types in stays under his eyes.
#[gpui_kit::test]
fn the_row_in_hand_stays_where_it_is(cx: &mut TestAppContext) {
    let mut p = open(cx, &[("mpv.conf", "contrast=7\ngamma=2\n")], TOP);
    p.comes("mpv:group audio");
    p.click("mpv:group audio");
    p.until("the group", |s| s.rows.iter().any(|r| r.id().starts_with("option ")));
    let id = p.state().rows.iter().map(|r| r.id()).find(|id| id.starts_with("option ")).unwrap();
    let row = p.state().rows.iter().position(|r| r.id() == id).unwrap();
    p.t.page.update(p.t.cx, |page, cx| page.scroll_to_row(row - 2, cx));
    p.comes(format!("mpv-more:{id}"));
    let before = p.top(format!("mpv:{id}"));
    let rows = p.state().rows.len();
    let name = id.strip_prefix("option ").unwrap().to_owned();
    p.t.page.read_with(p.t.cx, |page, _| page.config().set(essefin_engine::video::player::config::Place { name, ..Default::default() }, "1".into()));
    p.t.page.update(p.t.cx, |page, _| page.touches(&id));
    p.until("a row more", |s| s.rows.len() > rows);
    assert!((p.top(format!("mpv:{id}")) - before).abs() < 1.);
}

#[gpui_kit::test]
fn options_are_searched_for(cx: &mut TestAppContext) {
    let mut p = open(cx, &[], TOP);
    p.keys("/");
    p.t.cx.simulate_input("deband-iter");
    p.until("the hit", |s| s.rows.iter().any(|r| r.id() == "option deband-iterations"));
    p.comes("mpv:option deband-iterations");
    // A slash is a letter there.
    p.t.cx.simulate_input("/");
    p.until("nothing", |s| s.search == "deband-iter/");
    // Escape empties it before it leaves the page.
    p.keys("escape");
    p.until("all of them", |s| s.search.is_empty() && s.open);
    p.keys("escape");
    p.until("the end", |s| !s.open);
}

#[gpui_kit::test]
fn everything_about_an_option(cx: &mut TestAppContext) {
    let mut p = open(cx, &[("mpv.conf", "slang=ja\ntone-mapping=hable\nscript-opts=a=1\n")], TOP);
    // By its name, which leads there from anywhere in the row.
    p.click("mpv-more:yours slang");
    p.until("the sheet", |s| s.option.is_some());
    assert!(p.there("mpv-option") && p.there("mpv-item:0"));
    p.click("mpv-new-item");
    p.t.cx.simulate_input("en");
    p.keys("enter");
    p.until("two of them", |s| s.option.as_ref().is_some_and(|o| o.items == ["ja", "en"]));
    p.click("mpv-item-gone:0");
    p.until("one", |s| s.option.as_ref().is_some_and(|o| o.items == ["en"]));
    // The keys stay with it: Tab goes round.
    for _ in 0..12 {
        p.keys("tab");
        assert!(p.t.cx.update(|window, cx| window.focused(cx).is_some()));
    }
    p.keys("escape");
    p.until("it to go", |s| s.option.is_none() && s.open);

    // Names with values.
    p.click("mpv-set:yours script-opts");
    p.until("the pairs", |s| s.option.as_ref().is_some_and(|o| o.pairs.len() == 1));
    p.click("mpv-add-pair");
    p.click("mpv-name:1");
    p.t.cx.simulate_input("b");
    p.click("mpv-value:1");
    p.t.cx.simulate_input("2");
    p.keys("enter");
    p.until("both", |s| s.option.as_ref().is_some_and(|o| o.pairs == [("a".into(), "1".into()), ("b".into(), "2".into())]));
    p.click("mpv-pair-gone:0");
    p.until("the other one", |s| s.option.as_ref().is_some_and(|o| o.pairs == [("b".into(), "2".into())]));
    p.click("mpv-option-done");
    p.until("it to go", |s| s.option.is_none());

    // One of a list, with its own search.
    p.click("mpv-set:yours tone-mapping");
    p.until("the list", |s| s.picker.is_some());
    p.t.cx.simulate_input("mobi");
    p.until("the hit", |s| s.picker.as_ref().is_some_and(|l| l.items.iter().any(|i| i.id == "mobius")));
    p.click("mpv-pick:mobius");
    p.until("the choice", |s| s.picker.is_none() && s.rows.iter().any(|r| matches!(r, essefin_engine::video::player::config::ConfigRow::Option(o) if o.at.name == "tone-mapping" && o.value == "mobius")));
    p.saves();
    assert_eq!(p.file("mpv.conf"), "slang=en\ntone-mapping=mobius\nscript-opts=b=2\n");
}

/// Enter takes the marked one, and the arrows move the mark while somebody types.
#[gpui_kit::test]
fn a_list_goes_by_its_keys(cx: &mut TestAppContext) {
    let mut p = open(cx, &[("mpv.conf", "tone-mapping=hable\n")], TOP);
    p.click("mpv-set:yours tone-mapping");
    p.until("the list", |s| s.picker.as_ref().is_some_and(|l| l.items.len() > 3));
    p.t.cx.run_until_parked();
    // From the one that holds.
    let items = p.state().picker.unwrap().items.clone();
    let now = items.iter().position(|i| i.chosen).unwrap();
    let other = items[now + 2].id.clone();
    p.keys("down down down up enter");
    p.until("the choice", |s| s.picker.is_none() && s.dirty);
    p.saves();
    assert_eq!(p.file("mpv.conf"), format!("tone-mapping={other}\n"));
    // Escape and a click beside it take nothing.
    for escape in [true, false] {
        p.click("mpv-set:yours tone-mapping");
        p.comes("mpv-picker");
        if escape {
            p.keys("escape");
        } else {
            let card = p.t.cx.update(|window, _| window.find("mpv-picker").bounds());
            p.t.cx.simulate_click(point(card.left() - px(30.), card.center().y), Modifiers::default());
        }
        p.until("it to go", |s| s.picker.is_none() && s.open && !s.dirty);
    }
}

#[gpui_kit::test]
fn a_key_binding_is_made(cx: &mut TestAppContext) {
    let mut p = open(cx, &[("input.conf", "")], ConfigTab::Bindings);
    assert!(p.there("mpv-no-bindings") && p.there("mpv-app-keys"));
    p.click("mpv-add-binding");
    p.until("the sheet", |s| s.binding.is_some());
    // The key by pressing it, also one that does something in this window.
    p.click("mpv-press");
    p.keys("ctrl-shift-d");
    p.until("the key", |s| s.binding.as_ref().is_some_and(|b| b.key == "Ctrl+Shift+d" || b.key == "Ctrl+D"));
    p.click("mpv-press");
    p.keys("escape");
    p.until("escape", |s| s.binding.as_ref().is_some_and(|b| b.key == "ESC"));
    // A button of the mouse.
    p.click("mpv-press");
    p.t.cx.update(|window, cx| window.click_with_options("mpv-press", ClickOptions::new().with_button(MouseButton::Middle), cx));
    p.until("the button", |s| s.binding.as_ref().is_some_and(|b| b.key == "MBTN_MID"));
    // And by hand.
    p.fill("mpv-bind-key", "y");
    p.click("mpv-bind-command");
    p.until("the commands", |s| s.picker.is_some());
    p.t.cx.simulate_input("cycle");
    p.until("the hit", |s| s.picker.as_ref().is_some_and(|l| l.items.first().is_some_and(|i| i.title == "cycle")));
    p.keys("enter");
    p.until("its fields", |s| s.binding.as_ref().is_some_and(|b| b.command.starts_with("cycle") && !b.arguments.is_empty()));
    p.fill("mpv-bind-text", "set contrast 8");
    p.until("the command", |s| s.binding.as_ref().is_some_and(|b| b.can_save && b.command == "set contrast 8" && b.arguments.len() == 2));
    p.fill("mpv-bind-comment", "bright");
    p.click("mpv-bind-ok");
    p.until("the row", |s| s.binding.is_none() && s.bindings.len() == 1);
    p.saves();
    assert_eq!(p.file("input.conf").trim(), "y set contrast 8 # bright");
    // Changed by a click on it, taken away by its button.
    p.click("mpv-key:0");
    p.until("the sheet", |s| s.binding.as_ref().is_some_and(|b| !b.new && b.key == "y"));
    assert!(p.there("mpv-bind-delete"));
    p.keys("escape");
    p.until("it to go", |s| s.binding.is_none());
    p.click("mpv-key-gone:0");
    p.until("nothing", |s| s.bindings.is_empty() && s.dirty);
}

#[gpui_kit::test]
fn an_example_fills_the_sheet(cx: &mut TestAppContext) {
    let mut p = open(cx, &[], ConfigTab::Bindings);
    p.click("mpv-add-binding");
    p.until("the sheet", |s| s.binding.is_some());
    p.fill("mpv-bind-key", "x");
    let id = p.state().binding.unwrap().examples[0].0;
    p.click(format!("mpv-example:{id}"));
    p.until("the command", |s| s.binding.as_ref().is_some_and(|b| !b.command.is_empty() && b.can_save));
    p.t.cx.run_until_parked();
    // The field shows it.
    let command = p.state().binding.unwrap().command.clone();
    assert_eq!(p.t.page.read_with(p.t.cx, |page, cx| page.typed("bind text", cx)), Some(command.into()));
}

#[gpui_kit::test]
fn scripts_are_switched_and_removed(cx: &mut TestAppContext) {
    let mut p = open(cx, &[("scripts/one.lua", ""), ("scripts/two.lua", ""), ("script-opts/one.conf", "size=3\n")], ConfigTab::Scripts);
    assert_eq!(p.state().scripts.len(), 2);
    p.click("mpv-script-on:one");
    p.until("it off", |s| s.scripts.iter().any(|s| s.name == "one" && !s.on));
    p.click("mpv-script-gone:two.lua");
    p.until("the way back", |s| s.undo.is_some() && s.scripts.len() == 1);
    p.click("mpv-script-undo");
    p.until("both", |s| s.undo.is_none() && s.scripts.len() == 2);
    // Its options, and the arrow back to the list.
    p.click("mpv-script-options:one");
    p.until("the options", |s| s.script.as_deref() == Some("one"));
    p.fill("mpv-set:yours one:size", "4");
    p.click("mpv-script-back");
    p.until("the list", |s| s.script.is_none());
    p.saves_quietly();
    assert_eq!(p.file("script-opts/one.conf"), "size=4\n");
}

#[gpui_kit::test]
fn a_profile_is_made_and_goes(cx: &mut TestAppContext) {
    let mut p = open(cx, &[], ConfigTab::Profiles);
    p.click("mpv-new-profile");
    p.until("the question", |s| s.question.as_ref().is_some_and(|q| q.field.is_some()));
    p.t.cx.run_until_parked();
    p.t.cx.simulate_input("night");
    p.keys("enter");
    p.until("the profile", |s| s.question.is_none() && s.rows.iter().any(|r| r.id() == "profile night"));
    p.fill("mpv-profile-when:night", "width >= 3840");
    p.fill("mpv-profile-about:night", "dark");
    p.until("it by itself", |s| s.dirty && s.rows.iter().any(|r| matches!(r, essefin_engine::video::player::config::ConfigRow::Profile(p) if p.automatic && p.description == "dark")));
    p.click("mpv:add [night]");
    p.until("the options", |s| s.picker.is_some());
    p.t.cx.simulate_input("gamma");
    p.until("the hit", |s| s.picker.as_ref().is_some_and(|l| l.items.first().is_some_and(|i| i.id == "gamma")));
    p.keys("enter");
    p.comes("mpv-set:yours [night]gamma");
    p.saves();
    let text = p.file("mpv.conf");
    assert!(text.contains("[night]") && text.contains("profile-cond=width >= 3840") && text.contains("gamma="), "{text}");
    // Nothing plays: it says so.
    p.click("mpv-profile-apply:night");
    p.t.until("a note", |cx| cx.update(|window, cx| window.notifications(cx).len() == 1));
    p.click("mpv-profile-gone:night");
    p.until("the question", |s| s.question.as_ref().is_some_and(|q| q.deletes));
    p.click("mpv-no");
    p.until("no", |s| s.question.is_none());
    p.click("mpv-profile-gone:night");
    p.click("mpv-yes");
    p.until("it to go", |s| s.question.is_none() && !s.rows.iter().any(|r| r.id() == "profile night"));
}

#[gpui_kit::test]
fn a_file_is_edited_as_text(cx: &mut TestAppContext) {
    let lines: String = (0..120).map(|n| format!("# line {n}\n")).collect();
    let mut p = open(cx, &[("mpv.conf", &format!("{lines}contrast=7\ngamma=lots\n"))], TOP);
    p.pill("mpv-side", 1);
    p.until("the text", |s| s.text && s.editor.is_some());
    p.comes("mpv-text");
    assert!(p.there("mpv-problem:0"));
    // A click on a problem goes to its line.
    p.click("mpv-problem:0");
    assert_eq!(p.t.page.read_with(p.t.cx, |page, cx| page.cursor(cx)), Some(121));
    p.keys("end backspace backspace backspace backspace");
    p.t.cx.simulate_input("3");
    p.until("no problem", |s| s.dirty && s.editor.as_ref().is_some_and(|e| e.problems.is_empty()));
    p.keys("ctrl-s");
    p.until("it to be saved", |s| !s.dirty);
    assert_eq!(p.file("mpv.conf"), format!("{lines}contrast=7\ngamma=3\n"));
    // A slash is one there.
    p.t.cx.simulate_input("/");
    p.until("the letter", |s| s.dirty && s.text);
    // Reverting shows the file.
    p.click("mpv-revert");
    p.until("the file", |s| !s.dirty);
    p.t.cx.run_until_parked();
    assert_eq!(p.t.page.read_with(p.t.cx, |page, cx| page.text(cx)), format!("{lines}contrast=7\ngamma=3\n"));
    // The other side, and it is remembered with its tab.
    p.pill("mpv-tab", 1);
    p.until("the keys", |s| !s.text && s.tab == ConfigTab::Bindings);
    p.pill("mpv-tab", 0);
    p.until("the text", |s| s.text);
    p.pill("mpv-side", 0);
    p.until("the controls", |s| !s.text);
}

/// The other side opens at the same place.
#[gpui_kit::test]
fn the_place_is_kept_from_side_to_side(cx: &mut TestAppContext) {
    let text: String = (0..60).map(|n| format!("glsl-shader=/s/{n}.glsl\n")).collect();
    let mut p = open(cx, &[("mpv.conf", &text)], TOP);
    p.t.page.update(p.t.cx, |page, cx| page.scroll_to_row(31, cx));
    p.t.cx.run_until_parked();
    p.pill("mpv-side", 1);
    p.until("the text", |s| s.text);
    p.t.cx.run_until_parked();
    p.t.cx.update(|window, cx| window.draw(cx).clear(cx));
    let top = p.t.page.read_with(p.t.cx, |page, cx| page.top_line(cx)).unwrap();
    assert!((28..=31).contains(&top), "{top}");
    p.pill("mpv-side", 0);
    p.until("the controls", |s| !s.text);
    p.t.cx.run_until_parked();
    let first = p.t.page.read_with(p.t.cx, |page, cx| page.top_line(cx)).unwrap();
    assert!((28..=32).contains(&first), "{first}");
}

#[gpui_kit::test]
fn leaving_asks_what_becomes_of_the_changes(cx: &mut TestAppContext) {
    let mut p = open(cx, &[("mpv.conf", "contrast=7\n")], TOP);
    p.fill("mpv-set:yours contrast", "8");
    p.until("the change", |s| s.dirty);
    p.click("mpv-back");
    p.until("the question", |s| s.question.is_some());
    assert!(p.there("mpv-question") && p.there("mpv-yes") && p.there("mpv-no") && p.there("mpv-other"));
    // Escape stays.
    p.keys("escape");
    p.until("the page", |s| s.question.is_none() && s.open && s.dirty);
    p.click("mpv-back");
    p.click("mpv-yes");
    p.until("the end", |s| !s.open);
    assert_eq!(p.file("mpv.conf"), "contrast=8\n");
    p.t.page.read_with(p.t.cx, |page, _| page.config().open(TOP));
    p.until("the page", |s| s.open);
    p.fill("mpv-set:yours contrast", "9");
    p.until("the change", |s| s.dirty);
    p.click("mpv-back");
    p.click("mpv-other");
    p.until("the end", |s| !s.open);
    assert_eq!(p.file("mpv.conf"), "contrast=8\n");
}

/// Asked from the settings, over them.
#[gpui_kit::test]
fn a_reset_asks_without_the_page(cx: &mut TestAppContext) {
    let mut p = open(cx, &[("mpv.conf", "contrast=7\n")], TOP);
    p.t.page.read_with(p.t.cx, |page, _| page.config().close());
    p.until("the end", |s| !s.open);
    assert!(!p.there("mpv"));
    p.t.page.read_with(p.t.cx, |page, _| page.config().reset());
    p.comes("mpv-question");
    p.click("mpv-yes");
    p.t.until("a note", |cx| cx.update(|window, cx| window.notifications(cx).len() == 1));
    assert_eq!((p.file("mpv.conf").as_str(), p.file("mpv.conf.bak").as_str()), ("", "contrast=7\n"));
}

/// Everything fits, and a sheet takes the whole of a small window.
#[gpui_kit::test]
fn it_fits_a_small_window(cx: &mut TestAppContext) {
    let mut p = open(cx, &[("mpv.conf", "contrast=7\n[night]\ngamma=2\n"), ("input.conf", "x cycle pause\n"), ("scripts/one.lua", "")], TOP);
    for (wide, high) in [(500., 420.), (660., 440.), (760., 600.), (1280., 800.)] {
        p.wide(wide, high);
        for (n, id) in [(0, "mpv-set:yours contrast"), (1, "mpv-key:0"), (2, "mpv-script-gone:one.lua"), (3, "mpv-profile-gone:night")] {
            p.pill("mpv-tab", n);
            p.comes(id);
            for id in [id, "mpv-save", "mpv-back"] {
                let at = p.t.cx.update(|window, _| window.find(id).bounds());
                assert!(at.left() >= px(0.) && at.right() <= px(wide) && at.bottom() <= px(high), "{id} at {wide}: {at:?}");
            }
        }
        p.pill("mpv-tab", 0);
        p.click("mpv-more:yours contrast");
        p.comes("mpv-option");
        let card = p.t.cx.update(|window, _| window.find("mpv-option").bounds());
        assert_eq!(card.size.width == px(wide), wide < 640., "{wide}: {card:?}");
        p.keys("escape");
        p.until("it to go", |s| s.option.is_none());
    }
}

/// What the engine is told does not depend on what is drawn.
#[gpui_kit::test]
fn a_wheel_is_a_key_too(cx: &mut TestAppContext) {
    let mut p = open(cx, &[], ConfigTab::Bindings);
    p.click("mpv-add-binding");
    p.click("mpv-press");
    p.t.cx.update(|window, cx| window.scroll("mpv-press", gpui_kit::ScrollDelta::Lines(point(0., 1.)), cx));
    p.until("the wheel", |s| s.binding.as_ref().is_some_and(|b| b.key == "WHEEL_UP"));
    let _ = (ConfigAnswer::No, Pressed::Key("a".into()));
}

impl Pages<'_> {
    fn saves_quietly(&mut self) {
        self.keys("ctrl-s");
        self.until("it to be saved", |s| !s.dirty);
    }
}
