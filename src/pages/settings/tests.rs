use essefin_engine::dictionaries::Dictionary;
use essefin_engine::jellyfin::session::Session;
use essefin_engine::preferences::Kind;
use essefin_engine::runtime;
use essefin_engine::settings::ColorStyle;
use essefin_engine::settings::app::{AppSettings, PlayerControls, PlayerControlsSize, PlayerLeaving};
use essefin_engine::settings::desktop::DesktopSettings;
use essefin_engine::settings::user::HomeBanner;
use essefin_engine::updates::State;
use essefin_engine::video::player::Player;
use essefin_engine::video::player::config::{ConfigAnswer, ConfigTab};
use fake_server::Fake;
use gpui_kit::component::WindowExt as _;
use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{AppContext as _, Entity, KeyUpEvent, Keystroke, Modifiers, SharedString, TestAppContext, px, size};
use serde_json::json;
use std::path::PathBuf;
use std::sync::Arc;

mod home_screen;

use super::{SettingsPage, Tab};
use crate::look::pictures::Gallery;
use crate::player::PlayerPage;
use crate::trial::{self, Trial};

struct Pages<'a> {
    t: Trial<'a, SettingsPage>,
    app: AppSettings,
    settings: DesktopSettings,
    folder: PathBuf,
    session: Arc<Session>,
    player: Player,
    fake: Fake,
    /// The player lives as long as its page.
    _page: Entity<PlayerPage>,
}

/// The settings of somebody who is signed in, high enough to show each page whole.
fn open<'a>(cx: &'a mut TestAppContext, before: impl FnOnce(&crate::player::Desk)) -> Pages<'a> {
    let fake = trial::server();
    let session = trial::session(&fake);
    let desk = trial::desk(session.settings.app().clone());
    before(&desk);
    let (app, settings, folder) = (desk.app.clone(), desk.settings.clone(), desk.folder.clone());
    let (mut made, theirs) = (None, session.clone());
    let t = trial::page(cx, |window, cx| {
        let player = cx.new(|cx| PlayerPage::new(theirs, desk.clone(), window, cx));
        let dictionaries = trial::dictionaries(desk.app.clone(), true);
        let mut page = SettingsPage::new(desk.app, dictionaries, trial::updates(None), desk.settings, window, cx);
        page.follow(Some(&player.read(cx).engine()), window, cx);
        page.opened(cx);
        made = Some(player);
        page
    });
    let page = made.unwrap();
    let player = page.read_with(t.cx, |p, _| p.engine());
    let mut p = Pages { t, app, settings, folder, session, player, fake, _page: page };
    p.wide(1280., 3600.);
    p
}

impl Pages<'_> {
    fn wide(&mut self, wide: f32, high: f32) {
        self.t.cx.simulate_resize(size(px(wide), px(high)));
        self.t.cx.run_until_parked();
    }

    fn there(&mut self, id: impl Into<SharedString>) -> bool {
        let id = id.into();
        self.t.cx.update(|window, _| window.try_find((id.clone(), 0usize)).or_else(|| window.try_find(id)).is_some())
    }

    fn click(&mut self, id: impl Into<SharedString>) {
        let id = id.into();
        self.t.cx.update(|window, cx| window.click(id, cx));
        self.t.cx.run_until_parked();
    }

    fn pill(&mut self, id: &'static str, n: usize) {
        self.t.cx.update(|window, cx| window.click((id, n), cx));
        self.t.cx.run_until_parked();
    }

    fn tab(&mut self, tab: Tab) {
        let n = self.t.page.read_with(self.t.cx, |page, cx| page.tabs(cx).iter().position(|(t, _)| *t == tab)).expect("the tab");
        self.pill("settings-tab", n);
    }

    /// In a menu or a list, by what it says.
    fn pick(&mut self, label: &str) {
        let at = self.t.cx.update(|window, _| window.find_by_label(label).bounds().center());
        self.t.cx.simulate_click(at, Modifiers::default());
        self.t.cx.run_until_parked();
    }

    fn search(&mut self, text: &str) {
        self.click("settings-search");
        self.t.cx.simulate_keystrokes("ctrl-a backspace");
        self.t.cx.simulate_input(text);
        self.t.cx.run_until_parked();
    }
}

/// Material until somebody wants the other one.
#[gpui_kit::test]
fn the_look_of_the_player_can_be_chosen(cx: &mut TestAppContext) {
    let mut p = open(cx, |_| ());
    p.tab(Tab::Playback);
    assert_eq!(p.app.player_controls(), PlayerControls::Material);
    for (n, look) in [(1, PlayerControls::Minimal), (0, PlayerControls::Material)] {
        p.pill("playerControls", n);
        assert_eq!(p.app.player_controls(), look);
    }
}

#[gpui_kit::test]
fn each_kind_of_row_changes_its_setting(cx: &mut TestAppContext) {
    let mut p = open(cx, |desk| desk.settings.set("video", "frame_folder", json!("/tmp/frames")));
    // More than a few choices: a menu.
    p.tab(Tab::Playback);
    p.click("skipBackLength");
    p.pick("45 seconds");
    assert_eq!(p.session.settings.skip_back_length(), 45_000);
    let label = p.t.cx.update(|window, _| window.find("skipBackLength").label().map(str::to_owned));
    assert_eq!(label.as_deref(), Some("Skip back length: 45 seconds"));

    // Of the window: on the first page, also for somebody who is not signed in.
    p.tab(Tab::Appearance);
    p.click("main.fullscreen");
    assert!(p.settings.get_bool("main", "fullscreen"));

    p.tab(Tab::Video);
    assert!(!p.settings.get_bool("video", "deinterlace"));
    p.click("video.deinterlace");
    assert!(p.settings.get_bool("video", "deinterlace"));
    // No folder is the one in the pictures.
    p.click("video.frame_folder:none");
    assert_eq!(p.settings.get_string("video", "frame_folder"), "");
    assert!(!p.there("video.frame_folder:none") && p.there("video.frame_folder"));

    // Languages are looked for.
    p.tab(Tab::Audio);
    let lists = p.t.page.clone();
    p.t.until("the languages", |cx| lists.read_with(cx, |page, cx| page.choices("audioLanguage", cx)) > 3);
    p.click("audioLanguage");
    p.t.cx.simulate_input("fre");
    p.t.cx.executor().advance_clock(std::time::Duration::from_millis(200));
    p.t.cx.run_until_parked();
    p.pick("French");
    let account = p.session.account.clone();
    p.t.until("the language", |_| account.user().configuration.as_ref().unwrap().audio_language_preference.as_deref() == Some("fre"));

    // A slider is moved with the keys too, and what follows from it is there at once.
    p.tab(Tab::Subtitles);
    let look = |p: &Pages| p.session.settings.subtitle_appearance_settings(None).get("verticalPosition").cloned();
    let slider = p.t.cx.update(|window, _| window.find("verticalPosition").bounds());
    p.t.cx.simulate_click(gpui_kit::point(slider.right() - px(3.), slider.center().y), Modifiers::default());
    p.t.cx.run_until_parked();
    assert_eq!(look(&p), Some(json!("16")));
    p.t.cx.simulate_keystrokes("left");
    p.t.cx.run_until_parked();
    assert_eq!(look(&p), Some(json!("15")));
    // Changed somewhere else, it moves by itself.
    let mut other = p.session.settings.subtitle_appearance_settings(None);
    other.insert("verticalPosition".into(), json!("-7"));
    p.session.settings.set_subtitle_appearance_settings(&other, None);
    let page = p.t.page.clone();
    p.t.until("the other place", |cx| page.read_with(cx, |page, cx| page.slid("verticalPosition", cx)) == Some(-7.));

    // A colour is typed, or taken from a palette.
    p.click("textColor");
    let field = p.t.cx.update(|window, _| window.within("textColor").find("input-state").bounds().center());
    p.t.cx.simulate_click(field, Modifiers::default());
    p.t.cx.simulate_keystrokes("ctrl-a");
    p.t.cx.simulate_input("#ffff00");
    p.t.cx.simulate_keystrokes("enter");
    p.t.cx.run_until_parked();
    assert_eq!(p.session.settings.subtitle_appearance_settings(None)["textColor"], json!("#ffff00"));
}

/// Over the whole window as well, where they are in a video.
#[gpui_kit::test]
fn subtitles_are_shown_as_they_will_be(cx: &mut TestAppContext) {
    let mut p = open(cx, |_| ());
    p.wide(1280., 1600.);
    p.tab(Tab::Subtitles);
    assert!(p.there("previewBox") && !p.there("subtitles-over-all"));
    p.click("previewWhole");
    let all = p.t.cx.update(|window, _| window.find("subtitles-over-all").bounds());
    assert_eq!(all, gpui_kit::bounds(gpui_kit::point(px(0.), px(0.)), size(px(1280.), px(1600.))));
    // It takes no clicks from what is under it, and belongs to this tab.
    p.pill("textWeight", 1);
    assert_eq!(p.session.settings.subtitle_appearance_settings(None)["textWeight"], json!("bold"));
    p.tab(Tab::Audio);
    assert!(!p.there("subtitles-over-all"));

    // The options that stand over the choices go when somebody says so twice.
    p.tab(Tab::Subtitles);
    let extra = |p: &Pages| p.settings.get_string("other", "other_conf");
    for (answer, there) in [("cancel", true), ("ok", false)] {
        p.click("subtitlesOwn");
        assert!(extra(&p).contains("sub-font="));
        p.click(answer);
        p.t.until("the answer", |cx| cx.update(|window, _| window.try_find("subtitlesOwn").is_some() == there));
        assert_eq!(extra(&p).contains("sub-font="), there);
    }
}

#[gpui_kit::test]
fn dictionaries_are_fetched_used_and_removed(cx: &mut TestAppContext) {
    let mut p = open(cx, |_| ());
    p.tab(Tab::Subtitles);
    p.click("dictionary:ipadic:get");
    p.t.until("the dictionary", |cx| cx.update(|window, _| window.try_find("dictionary:ipadic:remove").is_some()));
    assert_eq!(p.app.dictionaries().in_use, Some(Dictionary::Ipadic));
    p.click("dictionary:none:use");
    assert_eq!(p.app.dictionaries().in_use, None);
    p.click("dictionary:ipadic:use");
    assert_eq!(p.app.dictionaries().in_use, Some(Dictionary::Ipadic));
    p.click("dictionary:ipadic:remove");
    p.t.until("its end", |cx| cx.update(|window, _| window.try_find("dictionary:ipadic:get").is_some()));
    p.search("kanji");
    assert!(p.there("dictionary:sudachidict:get"));
}

#[gpui_kit::test]
fn settings_are_searched_for(cx: &mut TestAppContext) {
    let mut p = open(cx, |_| ());
    p.search("deinterlace");
    assert!(p.there("video.deinterlace") && !p.there("theme") && !p.there("settings-tab"));
    let ids = p.t.cx.update(|window, _| window.find_all("video.deinterlace").len());
    assert_eq!(ids, 1);
    // It is the row itself.
    p.click("video.deinterlace");
    assert!(p.settings.get_bool("video", "deinterlace"));
    // Of the other pages too.
    p.search("color style");
    assert!(p.there("colorStyle"));
    p.search("input.conf");
    let config = p.player.mpv_config();
    p.click("settings-mpv-keys");
    p.t.until("the page of the keys", |_| config.watch().borrow().open && config.watch().borrow().tab == ConfigTab::Bindings);
    config.close();
    p.search("no such thing");
    assert!(p.there("settings-none"));
    p.click("settings-search");
    p.t.cx.simulate_keystrokes("escape");
    p.t.cx.run_until_parked();
    assert!(p.there("theme") && !p.there("settings-none"));
}

/// What cannot be brought back is asked about.
#[gpui_kit::test]
fn a_button_asks_first(cx: &mut TestAppContext) {
    let mut p = open(cx, |_| ());
    let film = trial::film(&p.fake, 1, 20);
    p.player.play(vec![film], Default::default());
    let at = p.player.position();
    p.t.until("the film", |_| at.borrow().at > 0.);
    let file = p.folder.join("a.srt");
    std::fs::write(&file, "1\n00:00:01,000 --> 00:00:02,000\nHello\n").unwrap();
    p.player.add_subtitles(vec![file]);
    let memories = p.player.memories();
    p.t.until("the file", |_| memories.added_files().0 == 1);
    p.tab(Tab::Subtitles);
    p.t.page.update(p.t.cx, |page, cx| page.opened(cx));
    p.t.cx.run_until_parked();
    p.click("removeSubtitles");
    assert!(p.t.cx.update(|window, cx| window.has_active_dialog(cx)));
    p.click("cancel");
    assert_eq!(memories.added_files().0, 1);
    p.click("removeSubtitles");
    p.click("ok");
    p.t.until("no file", |_| memories.added_files().0 == 0);
}

/// Nothing is cut off in the smallest window, and every tab can be clicked.
#[gpui_kit::test]
fn it_fits_a_narrow_window(cx: &mut TestAppContext) {
    let mut p = open(cx, |_| ());
    p.wide(580., 3200.);
    let tabs = p.t.page.read_with(p.t.cx, |page, cx| page.tabs(cx));
    assert_eq!(tabs.iter().map(|(tab, _)| *tab).collect::<Vec<_>>(), [
        Tab::Appearance, Tab::Home, Tab::Library, Tab::Playback, Tab::Quality, Tab::Video, Tab::Audio, Tab::Subtitles, Tab::Mpv, Tab::About
    ]);
    for (n, (tab, name)) in tabs.iter().enumerate() {
        p.pill("settings-tab", n);
        assert_eq!(p.t.page.read_with(p.t.cx, |page, _| page.tab), *tab, "{name}");
        let ids: Vec<SharedString> = p.t.page.read_with(p.t.cx, |page, cx| page.ids(cx));
        for id in ids {
            let boxes = p.t.cx.update(|window, _| {
                let mut all = window.find_all(id.clone());
                all.extend((0..5usize).flat_map(|n| window.find_all((id.clone(), n))));
                all.into_iter().map(|e| e.bounds()).collect::<Vec<_>>()
            });
            assert!(!boxes.is_empty(), "{id} is not there");
            for b in boxes {
                assert!(b.left() >= px(20.) && b.right() <= px(560.) && b.size.width > px(20.), "{id}: {b:?}");
            }
        }
    }
}

/// The words and what belongs to them stay near each other, in the middle of a wide window.
#[gpui_kit::test]
fn it_keeps_a_width_that_can_be_read(cx: &mut TestAppContext) {
    let mut p = open(cx, |_| ());
    let sides = |p: &mut Pages, id: &'static str| {
        let b = p.t.cx.update(|window, _| window.try_find((id, 0usize)).unwrap_or_else(|| window.find(id)).bounds());
        (f32::from(b.left()), f32::from(b.right()))
    };
    for (wide, column) in [(960., 896.), (1280., 960.), (2560., 960.)] {
        p.wide(wide, 3600.);
        let (left, right) = ((wide - column) / 2., (wide + column) / 2.);
        let head = |p: &mut Pages| assert_eq!(sides(p, "settings-search").1, right, "{wide}");
        p.tab(Tab::Appearance);
        head(&mut p);
        let tab = sides(&mut p, "settings-tab").0;
        assert!((left..left + 8.).contains(&tab), "{wide}: {tab}");
        assert_eq!(sides(&mut p, "main.fullscreen").1, right - 20., "{wide}");
        // (These rows reach a little beyond the words above them.)
        p.tab(Tab::Mpv);
        head(&mut p);
        assert_eq!(sides(&mut p, "settings-tab").0, tab, "{wide}");
        assert_eq!(sides(&mut p, "settings-mpv-keys"), (left + 8., right - 8.), "{wide}");
        // The credits stand in the middle of the same column, under the same strip.
        p.tab(Tab::About);
        head(&mut p);
        assert_eq!(sides(&mut p, "settings-tab").0, tab, "{wide}");
        let (from, to) = (sides(&mut p, "about-source").0, sides(&mut p, "about-releases").1);
        assert!(((from + to) / 2. - wide / 2.).abs() < 1. && from > left && to < right, "{wide}: {from} to {to}");
        let who = sides(&mut p, "credit-CreditServer");
        assert!(who.0 > wide / 2. && who.1 <= right, "{wide}: {who:?}");
        p.search("deinterlace");
        head(&mut p);
        assert_eq!(sides(&mut p, "video.deinterlace").1, right - 20., "{wide}");
        p.search("no such thing");
        head(&mut p);
        p.click("settings-search");
        p.t.cx.simulate_keystrokes("escape");
        p.t.cx.run_until_parked();
    }
}

/// The sound for the evening, clearer voices, and when it comes, at every width.
#[gpui_kit::test]
fn the_sound_of_videos_has_its_rows(cx: &mut TestAppContext) {
    let mut p = open(cx, |_| ());
    p.tab(Tab::Audio);
    for wide in [960., 1280., 2560.] {
        p.wide(wide, 3600.);
        let side = ((wide - 960.) / 2.).max(32.);
        for id in ["audio.night", "audio.voices", "audio.device_delay", "video.audio_delay.24hz", "video.audio_delay.25hz", "video.audio_delay.50hz", "video.audio_delay.normal"] {
            let b = p.t.cx.update(|window, _| window.try_find((id, 0usize)).unwrap_or_else(|| window.find(id)).bounds());
            assert!(b.left() > px(side) && b.right() <= px(wide - side - 20.) && b.size.width > px(40.), "{id} at {wide}: {b:?}");
        }
    }
    let now = |p: &Pages, section: &str, key: &str| p.settings.get(section, key);
    assert_eq!((now(&p, "audio", "night"), now(&p, "audio", "voices")), (json!("off"), json!("mixed")));
    p.pill("audio.night", 1);
    p.pill("audio.voices", 1);
    assert_eq!((now(&p, "audio", "night"), now(&p, "audio", "voices")), (json!("light"), json!("clear")));
    // In steps of 10 ms. What the device gets is kept under its name.
    let ms = |p: &Pages, id: &str| match id {
        "audio.device_delay" => p.settings.get("audio", "device_delays").as_object().and_then(|all| all.values().next()?.as_f64()),
        _ => p.settings.get("video", "audio_delay.24hz").as_f64(),
    };
    for id in ["audio.device_delay", "video.audio_delay.24hz"] {
        let slider = p.t.cx.update(|window, _| window.find(id).bounds());
        p.t.cx.simulate_click(gpui_kit::point(slider.left() + slider.size.width * 0.75, slider.center().y), Modifiers::default());
        p.t.cx.run_until_parked();
        let before = ms(&p, id).unwrap();
        assert!(before > 0. && before % 10. == 0., "{id}: {before}");
        p.t.cx.simulate_keystrokes("right");
        p.t.cx.run_until_parked();
        assert_eq!(ms(&p, id), Some(before + 10.), "{id}");
    }
}

/// How much there is of each, the ways to it, and the last options of all.
#[gpui_kit::test]
fn mpvs_own_settings_are_counted_and_opened(cx: &mut TestAppContext) {
    let mut p = open(cx, |desk| std::fs::write(desk.folder.join("mpv/mpv.conf"), "contrast=7\n").unwrap());
    let (config, file) = (p.player.mpv_config(), p.folder.join("mpv/mpv.conf"));
    p.tab(Tab::Mpv);
    let page = p.t.page.clone();
    let options = |cx: &mut gpui_kit::VisualTestContext| {
        page.read_with(cx, |page, cx| page.mpv.as_ref().unwrap().read(cx).counts.as_ref().map(|c| c.options.clone())).unwrap_or_default()
    };
    p.t.until("the count", |cx| options(cx).starts_with('1'));
    // The files can change without this program.
    std::fs::write(file, "contrast=7\ngamma=2\n").unwrap();
    p.tab(Tab::Appearance);
    p.tab(Tab::Mpv);
    p.t.until("the new count", |cx| options(cx).starts_with('2'));
    for (id, tab) in [("options", ConfigTab::Options), ("keys", ConfigTab::Bindings), ("scripts", ConfigTab::Scripts), ("profiles", ConfigTab::Profiles)] {
        p.click(format!("settings-mpv-{id}"));
        p.t.until("its page", |_| config.watch().borrow().open && config.watch().borrow().tab == tab);
        config.close();
        p.t.until("the end", |_| !config.watch().borrow().open);
    }
    p.click("settings-mpv-reset");
    p.t.until("the question", |_| config.watch().borrow().question.is_some());
    config.answer(ConfigAnswer::Yes(String::new()));
    p.t.until("no options", |cx| !options(cx).starts_with('2'));

    // Kept after a rest, and at the latest when it is left.
    p.click("settings-mpv-extra");
    p.t.cx.simulate_keystrokes("ctrl-a backspace");
    p.t.cx.simulate_input("sub-pos=90");
    assert_ne!(p.settings.get_string("other", "other_conf"), "sub-pos=90");
    p.t.cx.executor().advance_clock(super::mpv::REST);
    p.t.cx.run_until_parked();
    assert_eq!(p.settings.get_string("other", "other_conf"), "sub-pos=90");
    p.t.cx.simulate_input("5");
    p.t.page.update_in(p.t.cx, |page, window, cx| page.follow(None, window, cx));
    p.t.cx.run_until_parked();
    assert_eq!(p.settings.get_string("other", "other_conf"), "sub-pos=905");
}

/// Libraries are moved with buttons, which keep the keys while the row moves.
#[gpui_kit::test]
fn libraries_can_be_put_in_another_order(cx: &mut TestAppContext) {
    let mut p = open(cx, |_| ());
    p.tab(Tab::Home);
    p.t.until("the libraries", |cx| cx.update(|window, _| window.try_find("viewOrder").is_some()));
    let films = format!("{:032x}", 10);
    let shows = format!("{:032x}", 11);
    let high = |p: &mut Pages, id: &str| {
        let id = SharedString::from(format!("viewOrder:{id}"));
        p.t.cx.update(|window, _| window.within("viewOrder").find(id).bounds().top())
    };
    assert!(high(&mut p, &films) < high(&mut p, &shows));
    let press = |p: &mut Pages, id: &str, way: &'static str| {
        let id = SharedString::from(format!("viewOrder:{id}"));
        p.t.cx.update(|window, cx| window.within(id).click(way, cx));
        p.t.cx.run_until_parked();
    };
    let disabled = |p: &mut Pages, id: &str, way: &'static str| {
        let id = SharedString::from(format!("viewOrder:{id}"));
        p.t.cx.update(|window, _| window.within(id).find(way).disabled() == Some(true))
    };
    assert_eq!((disabled(&mut p, &films, "up"), disabled(&mut p, &films, "down")), (true, false));
    press(&mut p, &shows, "up");
    assert!(high(&mut p, &films) > high(&mut p, &shows));
    let order = p.session.configuration().ordered_views.unwrap();
    assert_eq!(order[..2], [shows.clone(), films.clone()]);
    press(&mut p, &shows, "down");
    assert!(high(&mut p, &films) < high(&mut p, &shows));
}

#[gpui_kit::test]
fn home_and_libraries_have_pages_of_their_own(cx: &mut TestAppContext) {
    let mut p = open(cx, |_| ());
    p.tab(Tab::Home);
    p.pill("homeBanner", 1);
    assert_eq!(p.session.settings.home_banner(), HomeBanner::Newest);
    p.tab(Tab::Library);
    p.click("hideSpoilers");
    assert!(p.session.settings.hide_spoilers());
    p.click("libraryPageSize");
    p.pick("50");
    assert_eq!(p.session.settings.library_page_size(), 50);
}

/// Every state in the words of its row, with what can be done.
#[gpui_kit::test]
fn the_version_and_a_newer_one(cx: &mut TestAppContext) {
    let github = trial::server();
    let updates = trial::updates(Some(&github));
    let fake = trial::server();
    let app = trial::session(&fake).settings.app().clone();
    let settings = DesktopSettings::in_memory();
    let (theirs, own) = (updates.clone(), settings.clone());
    let mut t = trial::page(cx, |window, cx| SettingsPage::new(app.clone(), trial::dictionaries(app, true), theirs, own, window, cx));
    t.cx.simulate_resize(size(px(1280.), px(2400.)));
    let there = |cx: &mut gpui_kit::VisualTestContext, id: &'static str| cx.update(|window, _| window.try_find(id).is_some());
    t.until("the row", |cx| there(cx, "update"));
    // Off, and on again: that looks at once.
    for on in [false, true] {
        assert_eq!(updates.state(), State::Unknown);
        t.cx.update(|window, cx| window.click("main.checkForUpdates", cx));
        t.cx.run_until_parked();
        assert_eq!(settings.get_bool("main", "checkForUpdates"), on);
    }
    t.until("the download", |cx| cx.update(|window, _| window.find("update").label() == Some("esseFiN 1.0.0: 0 %")));
    t.until("the button", |cx| there(cx, "update:restart"));
    let asked = std::rc::Rc::new(std::cell::Cell::new(false));
    let (page, heard) = (t.page.clone(), asked.clone());
    t.cx.update(|_, cx| cx.subscribe(&page, move |_, _: &super::Restart, _| heard.set(true)).detach());
    t.cx.update(|window, cx| window.click("update:restart", cx));
    t.cx.run_until_parked();
    assert!(asked.get());
}

/// The last tab, also for somebody who is not signed in.
#[gpui_kit::test]
fn what_the_program_is_stands_on_the_last_page(cx: &mut TestAppContext) {
    let mut p = open(cx, |_| ());
    let last = |p: &mut Pages| p.t.page.read_with(p.t.cx, |page, cx| page.tabs(cx).last().cloned()).unwrap();
    assert_eq!(last(&mut p), (Tab::About, "About".into()));
    p.t.cx.update(|window, cx| p.t.page.update(cx, |page, cx| page.follow(None, window, cx)));
    p.t.cx.run_until_parked();
    assert_eq!(last(&mut p), (Tab::About, "About".into()));

    assert!(!p.there("about-source"));
    p.tab(Tab::About);
    let own = "https://github.com/esseFiN-rs/esseFiN-desktop";
    for (button, page) in [("source", ""), ("releases", "/releases"), ("licence", "/blob/main/LICENSE"), ("notices", "/blob/main/licenses.txt")] {
        p.click(format!("about-{button}"));
        assert_eq!(p.t.cx.opened_url(), Some(format!("{own}{page}")), "{button}");
    }
}

/// Side by side, and one below the other where there is less room.
#[gpui_kit::test]
fn each_credit_opens_its_page(cx: &mut TestAppContext) {
    let mut p = open(cx, |_| ());
    p.tab(Tab::About);
    for wide in [1280., 960., 420.] {
        p.wide(wide, 3600.);
        for (credit, page) in super::about::tests::links() {
            let id = SharedString::from(format!("credit-{credit}"));
            let bounds = p.t.cx.update(|window, _| window.find(id.clone()).bounds());
            assert!(bounds.left() >= px(0.) && bounds.right() <= px(wide), "{credit} in {wide}: {bounds:?}");
            p.t.cx.simulate_click(bounds.center(), Modifiers::default());
            p.t.cx.run_until_parked();
            assert_eq!(p.t.cx.opened_url().as_deref(), Some(page), "{credit} in {wide}");
        }
    }
}

/// Tab goes from each to the next and brings it into view, and Enter opens it. In the whole window:
/// a page alone is as high as what is on it, and never scrolls.
#[gpui_kit::test]
fn the_credits_are_there_for_the_keyboard(cx: &mut TestAppContext) {
    let fake = trial::server();
    let (storage, tokens) = trial::again(&fake);
    let mut t = trial::open(storage, tokens, cx);
    t.cx.simulate_resize(size(px(960.), px(3600.)));
    t.until("home", |cx| cx.update(|window, _| window.try_find("settings").is_some()));
    t.cx.update(|window, cx| window.click("settings", cx));
    t.cx.run_until_parked();
    t.cx.update(|window, cx| window.click(("settings-tab", 9usize), cx));
    t.cx.run_until_parked();
    let links = super::about::tests::links();
    let place = |t: &mut Trial<_>, credit: &str| t.cx.update(|window, _| window.find(SharedString::from(format!("credit-{credit}"))).bounds());
    // Whoever is clicked has the keyboard from then on.
    let first = place(&mut t, links[0].0).center();
    t.cx.simulate_click(first, Modifiers::default());
    let high = 600.;
    t.cx.simulate_resize(size(px(960.), px(high)));
    t.cx.run_until_parked();
    for (credit, page) in &links[1..] {
        // (One key after the other: the page does not follow when they come at once.)
        t.cx.simulate_keystrokes("tab");
        t.cx.simulate_keystrokes("enter");
        // (It counts when it is let go.)
        t.cx.simulate_event(KeyUpEvent { keystroke: Keystroke::parse("enter").unwrap() });
        t.cx.run_until_parked();
        assert_eq!(t.cx.opened_url().as_deref(), Some(*page), "{credit}");
        let bounds = place(&mut t, credit);
        assert!(bounds.top() >= px(0.) && bounds.bottom() <= px(high), "{credit} is out of sight: {bounds:?}");
    }
}

/// The colour of the whole program, seen at once. Without colours there is nothing to choose.
#[gpui_kit::test]
fn the_colour_is_chosen_by_seeing_it(cx: &mut TestAppContext) {
    let mut p = open(cx, |_| ());
    p.tab(Tab::Appearance);
    let dot = |p: &mut Pages, n: usize| p.t.cx.update(|window, _| (window.find(("palette", n)).label().map(str::to_owned), window.find(("palette", n)).checked()));
    assert_eq!(dot(&mut p, 0), (Some("Purple".into()), Some(true)));
    assert_eq!(p.app.color_style(), ColorStyle::Mono);
    p.pill("palette", 2);
    p.click("pictureColours");
    assert_eq!((p.app.palette().0, p.app.picture_colours()), ("Purple", true), "they do nothing now");
    p.app.set_color_style(ColorStyle::Tonal);
    p.search("color");
    p.pill("palette", 2);
    p.click("pictureColours");
    assert_eq!((p.app.palette().0, p.app.picture_colours()), ("Teal", false));
    assert_eq!((dot(&mut p, 0).1, dot(&mut p, 2).1), (Some(false), Some(true)));
}

/// What they take is counted when the page opens, and both rows hold at once.
#[gpui_kit::test]
fn kept_pictures_have_a_limit_and_can_go(cx: &mut TestAppContext) {
    let mut p = open(cx, |_| ());
    let store = p.t.cx.update(|_, cx| Gallery::store(cx));
    let (client, url) = (p.session.client.clone(), format!("http://{}/Items/{:032x}/Images/Primary?tag=a", p.fake.addr, 1));
    let load = |width| runtime::handle().block_on(store.file(client.clone(), url.clone(), width));
    let kept = [100, 200].map(|width| load(width).expect("a file"));
    let foreign = kept[0].with_file_name("holiday.jpg");
    std::fs::write(&foreign, "mine").unwrap();
    let says = |p: &mut Pages, what: &'static str| {
        let page = p.t.page.clone();
        p.t.until(what, |cx| page.read_with(cx, |page, _| {
            let mut rows = page.shown.iter().flat_map(|page| &page.cards).flat_map(|card| &card.rows);
            rows.any(|row| matches!(&row.kind, Kind::Actions { now, .. } if row.id == "clearPictures" && now.contains(what)))
        }));
    };
    p.t.page.update(p.t.cx, |page, cx| page.opened(cx));
    says(&mut p, "1 MB in use");
    p.search("kept pictures");
    p.click("clearPictures:clear");
    says(&mut p, "1 MB freed");
    assert_eq!((kept.each_ref().map(|file| file.exists()), foreign.exists()), ([false; 2], true));

    assert_eq!(p.app.picture_store_mb(), 1024);
    p.search("room for pictures");
    p.click("pictureStore");
    p.pick("Keep none");
    assert_eq!(p.app.picture_store_mb(), 0);
    assert_eq!(load(300), None);
    p.click("pictureStore");
    p.pick("2 GB");
    assert_eq!(p.app.picture_store_mb(), 2048);
    assert!(load(300).is_some());
}

/// Both hold in the player, and are found by what they are about.
#[gpui_kit::test]
fn leaving_and_the_size_of_the_controls_have_rows(cx: &mut TestAppContext) {
    let mut p = open(cx, |_| ());
    p.tab(Tab::Playback);
    assert!(p.there("playerLeaving") && p.there("playerControlsSize"));
    p.search("leave the player");
    p.pill("playerLeaving", 1);
    assert_eq!(p.app.player_leaving(), PlayerLeaving::Small);
    p.search("size of the controls");
    p.pill("playerControlsSize", 2);
    assert_eq!(p.app.player_controls_size(), PlayerControlsSize::Largest);
    p.pill("playerControlsSize", 0);
    assert_eq!(p.app.player_controls_size(), PlayerControlsSize::Normal);
}

/// Ten sliders under a switch, each with its name and value beside it, and curves that move them all.
#[gpui_kit::test]
fn the_equalizer_has_its_rows_at_every_width(cx: &mut TestAppContext) {
    let mut p = open(cx, |_| ());
    p.tab(Tab::Audio);
    let bands = ["31", "62", "125", "250", "500", "1000", "2000", "4000", "8000", "16000"].map(|hz| format!("audio.eq.{hz}"));
    assert!(p.there("audio.mono") && p.there("audio.balance") && p.there("audio.keep_pitch"));
    assert!(bands.iter().all(|id| !p.there(id.clone())));
    p.click("audio.eq_on");
    for wide in [960., 1280., 2560.] {
        p.wide(wide, 3600.);
        let mut before = px(0.);
        for id in &bands {
            let slider = p.t.cx.update(|window, _| window.find(SharedString::from(id.clone())).bounds());
            assert!(slider.top() >= before && slider.size.width >= px(100.) && slider.right() <= px(wide), "{id} in {wide}: {slider:?}");
            before = slider.bottom();
        }
    }
    let levels = |p: &mut Pages| p.t.page.read_with(p.t.cx, |page, cx| bands.each_ref().map(|id| page.slid(id, cx)));
    assert_eq!(levels(&mut p), [Some(0.); 10]);
    p.pill("audio.eq_curve", 1);
    p.wide(1280., 3600.);
    let bass = levels(&mut p);
    assert!(bass[0] > Some(0.) && bass[9] <= Some(0.), "{bass:?}");
    p.pill("audio.eq_curve", 0);
    p.wide(1290., 3600.);
    assert_eq!(levels(&mut p), [Some(0.); 10]);
}

/// Each switch for a forced conversion and the preferred codec are in the next question to the server.
#[gpui_kit::test]
fn a_forced_conversion_is_asked_for(cx: &mut TestAppContext) {
    let mut p = open(cx, |_| ());
    p.tab(Tab::Quality);
    let mut n = 0;
    let mut asked = |p: &mut Pages| {
        n += 1;
        let film = trial::film(&p.fake, n, 60);
        let path = format!("/Items/{n:032x}/PlaybackInfo");
        let page = p._page.clone();
        p.t.cx.update(|window, cx| page.update(cx, |page, cx| page.play(film.into(), window, cx)));
        let fake = p.fake.clone();
        p.t.until("the question", |_| fake.seen().iter().any(|r| r.path == path));
        let body = p.fake.seen().iter().rfind(|r| r.path == path).unwrap().body.clone();
        serde_json::from_str::<serde_json::Value>(&body).unwrap()["DeviceProfile"].clone()
    };
    let plays_videos = |profile: &serde_json::Value| profile["DirectPlayProfiles"].as_array().unwrap().iter().any(|d| d["Type"] == "Video");
    assert!(plays_videos(&asked(&mut p)));
    for key in ["force_transcode_hevc", "force_transcode_av1", "force_transcode_hdr", "force_transcode_hi10p", "force_transcode_4k"] {
        let before = asked(&mut p)["CodecProfiles"].as_array().unwrap().len();
        p.click(format!("video.{key}"));
        let after = asked(&mut p)["CodecProfiles"].as_array().unwrap().len();
        assert!(after > before, "{key}: {before} and {after}");
    }
    p.click("video.always_force_transcode");
    p.pill("preferredTranscodeVideoCodec", 3);
    let profile = asked(&mut p);
    assert!(!plays_videos(&profile), "{profile}");
    assert_eq!((&profile["TranscodingProfiles"][1]["VideoCodec"], &profile["TranscodingProfiles"][1]["Container"]), (&json!("av1,h264,mpeg4,mpeg2video"), &json!("mp4")));
}
