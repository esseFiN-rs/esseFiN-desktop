//! The whole window against the pretend server, for tests: nothing is drawn on a screen, and
//! neither the keychain nor a settings folder nor another computer is touched.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use essefin_engine::api::DeviceInfo;
use essefin_engine::api::models::{BaseItemDto, BaseItemKind, MediaType};
use essefin_engine::dictionaries::Dictionaries;
use essefin_engine::jellyfin::connection::{ConnectionMode, ServerInfo};
use essefin_engine::jellyfin::session::{Session, save_server};
use essefin_engine::jellyfin::sign_in::{Options, SignIn, SignInState};
use essefin_engine::jellyfin::tokens::{MemoryTokens, TokenStore};
use essefin_engine::runtime;
use essefin_engine::settings::app::AppSettings;
use essefin_engine::settings::desktop::DesktopSettings;
use essefin_engine::settings::storage::Storage;
use essefin_engine::updates::{self, Program, Updates};
use essefin_engine::video::player::{Options as PlayerOptions, Player};
use fake_server::film::Film;
use fake_server::{Answer, Fake, Rule, SERVER_ID, TOKEN, USER_ID};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{App, AppContext as _, Context, Entity, Render, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, Window, point, px, size};

use crate::look::material;
use crate::look::pictures::Gallery;
use crate::player::Desk;
use crate::shell::{self, Shell};
use crate::words::TEXTS;

const PATIENCE: Duration = Duration::from_secs(30);
const PAUSE: Duration = Duration::from_millis(5);

pub struct Trial<'a, V> {
    pub page: Entity<V>,
    pub cx: &'a mut VisualTestContext,
    _pictures: Folder,
}

/// For the pictures of one test. It is beside the program, among what is built: a picture that comes
/// late may write into it after the end.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let program = std::env::current_exe().unwrap();
        let folder = program.with_file_name("trials").join(NEXT.fetch_add(1, Ordering::Relaxed).to_string());
        _ = std::fs::remove_dir_all(&folder);
        Self(folder)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A keychain that waits for a password of its own, and nobody types it.
pub struct Asking;

impl TokenStore for Asking {
    fn get(&self, _: &str) -> Option<String> {
        loop {
            std::thread::park();
        }
    }
    fn set(&self, _: &str, _: &str) -> anyhow::Result<()> {
        Ok(())
    }
    fn remove(&self, _: &str) {}
}

/// A keychain that takes its time.
pub struct Slow(pub Arc<MemoryTokens>);

impl TokenStore for Slow {
    fn get(&self, id: &str) -> Option<String> {
        self.0.get(id)
    }
    fn set(&self, id: &str, token: &str) -> anyhow::Result<()> {
        std::thread::sleep(Duration::from_millis(300));
        self.0.set(id, token)
    }
    fn remove(&self, id: &str) {
        std::thread::sleep(Duration::from_millis(300));
        self.0.remove(id);
    }
}

pub fn server() -> Fake {
    runtime::handle().block_on(fake_server::start(0))
}

/// Somebody signed in to this server on an earlier day, and starts the program again.
pub fn again(fake: &Fake) -> (Storage, Arc<MemoryTokens>) {
    let (storage, tokens) = (Storage::in_memory(), Arc::new(MemoryTokens::default()));
    save_server(&storage, ServerInfo {
        id: SERVER_ID.into(),
        manual_address: Some(format!("http://{}", fake.addr)),
        last_connection_mode: Some(ConnectionMode::Manual),
        user_id: Some(USER_ID.into()),
        access_token: Some(TOKEN.into()),
        ..Default::default()
    });
    tokens.set(SERVER_ID, TOKEN).unwrap();
    (storage, tokens)
}

fn options() -> Options {
    Options { look_for_servers: false, quick_connect_every: Duration::from_millis(50), ..Options::default() }
}

fn device(id: &str) -> DeviceInfo {
    DeviceInfo { client: "esseFiN".into(), device: "test".into(), device_id: id.into(), version: "0".into() }
}

/// Somebody signed in, for a page on its own.
pub fn session(fake: &Fake) -> Arc<Session> {
    session_at(fake, "t")
}

/// Somebody else's player at the same server, for a group.
pub fn another(fake: &Fake, device_id: &str) -> Player {
    player(session_at(fake, device_id))
}

fn session_at(fake: &Fake, device_id: &str) -> Arc<Session> {
    let (storage, tokens) = again(fake);
    let sign_in = SignIn::with(storage, tokens, device(device_id), options());
    sign_in.start();
    let end = Instant::now() + PATIENCE;
    loop {
        if let SignInState::SignedIn(session) = &*sign_in.watch().borrow() {
            return session.clone();
        }
        assert!(Instant::now() < end, "waited for the sign-in");
        std::thread::sleep(PAUSE);
    }
}

/// A player that shows and sounds nothing.
pub fn desk(app: AppSettings) -> Desk {
    let folder = Folder::new();
    std::fs::create_dir_all(folder.0.join("mpv")).unwrap();
    let (here, cache) = (folder.0.clone(), folder.0.join("cache"));
    // It may still write when the test is over; the next run begins with an empty one.
    std::mem::forget(folder);
    let mpv = [("vo", "null"), ("ao", "null")].map(|(k, v)| (k.to_owned(), v.to_owned())).to_vec();
    let dictionaries = dictionaries(app.clone(), false);
    Desk { app, settings: DesktopSettings::in_memory(), config: here.clone(), folder: here, cache, dictionaries, pictures: None, drawn: false, mpv, bus: None }
}

/// Such a player without anything around it.
pub fn player(session: Arc<Session>) -> Player {
    let Desk { settings, folder, cache, mpv, .. } = desk(session.settings.app().clone());
    Player::new(session, PlayerOptions { settings, folder, cache, dictionaries: None, pictures: None, texts: &TEXTS, drawn: false, display: None, name: crate::NAME.into(), mpv })
}

/// A film of so many seconds on this server, with two sound tracks and two of subtitles.
pub fn film(fake: &Fake, n: u32, secs: usize) -> BaseItemDto {
    let id = format!("{n:032x}");
    source(fake, &id, secs);
    BaseItemDto {
        id: Some(id),
        name: Some(format!("Film {n}")),
        r#type: Some(BaseItemKind::Movie),
        media_type: Some(MediaType::Video),
        production_year: Some(2020),
        run_time_ticks: Some(secs as i64 * 10_000_000),
        ..Default::default()
    }
}

/// The same film, also for who asks for it by its id, as a group does.
pub fn film_by_id(fake: &Fake, n: u32, secs: usize) -> BaseItemDto {
    let film = BaseItemDto { user_data: Some(Default::default()), ..film(fake, n, secs) };
    let answer = |path: String, json| fake.rule(Rule { path, answer: Answer::Json(json), ..Default::default() });
    answer(format!("/Items/{n:032x}"), serde_json::to_value(&film).unwrap());
    // (The later rule wins where both fit.)
    source(fake, film.id.as_deref().unwrap(), secs);
    film
}

/// The same as what is played of this item.
pub fn source(fake: &Fake, id: &str, secs: usize) {
    let film = Film::with_sound(secs);
    let stream = |index, kind: &str, codec: &str, title: &str| serde_json::json!({ "Index": index, "Type": kind, "Codec": codec, "DisplayTitle": title });
    let source = serde_json::json!({
        "Id": id, "Protocol": "Http", "IsRemote": true, "Path": film.url, "Container": "avi", "Name": "Film",
        "SupportsDirectPlay": true, "SupportsDirectStream": true, "SupportsTranscoding": true,
        "DefaultAudioStreamIndex": 1, "DefaultSubtitleStreamIndex": -1,
        "MediaStreams": [
            stream(0, "Video", "rawvideo", "Video"), stream(1, "Audio", "pcm_s16le", "English"), stream(2, "Audio", "pcm_s16le", "French"),
            stream(3, "Subtitle", "srt", "English"), stream(4, "Subtitle", "srt", "German"),
        ]
    });
    let answer = Answer::Json(serde_json::json!({ "MediaSources": [source], "PlaySessionId": "s" }));
    fake.rule(Rule { path: format!("/Items/{id}/PlaybackInfo"), answer, ..Default::default() });
}

/// The only thing to go on watching: so many seconds of this film were seen.
pub fn begun(fake: &Fake, film: BaseItemDto, secs: i64) {
    let mut film = serde_json::to_value(film).unwrap();
    film["UserData"] = serde_json::json!({ "PlaybackPositionTicks": secs * 10_000_000, "PlayedPercentage": 16.0 });
    let answer = Answer::Json(serde_json::json!({ "Items": [film], "TotalRecordCount": 1 }));
    fake.rule(Rule { path: "/UserItems/Resume".into(), answer, ..Default::default() });
}

/// The one who is signed in is no administrator.
pub fn plain_user(fake: &Fake) {
    let user = serde_json::json!({ "Id": USER_ID, "Name": "demo", "Policy": { "IsAdministrator": false, "EnableMediaPlayback": true }, "Configuration": {} });
    fake.rule(Rule { path: "/Users/Me".into(), answer: Answer::Json(user), ..Default::default() });
}

/// The server says that an item is gone.
pub fn remove(fake: &Fake, n: u32) {
    let gone = format!("{n:032x}");
    fake.push(serde_json::json!({ "MessageType": "LibraryChanged", "Data": { "ItemsRemoved": [gone], "ItemsAdded": [], "ItemsUpdated": [], "FoldersAddedTo": [], "FoldersRemovedFrom": [] } }));
}

/// Settings that nobody changed yet.
pub fn settings() -> AppSettings {
    AppSettings::new(Storage::in_memory())
}

/// What every page needs from the program: the toolkit, colours and pictures.
fn set_up(settings: &AppSettings, cx: &mut TestAppContext) -> Folder {
    // The engine works on threads of its own.
    cx.executor().allow_parking();
    let pictures = Folder::new();
    cx.update(|cx| {
        gpui_kit::init(cx);
        shell::bind_keys(cx);
        Gallery::open(&pictures.0, settings.picture_store_mb(), cx);
        material::set_source(material::Source::Palette(settings.palette().1), settings.color_style(), settings.theme(), None, cx);
    });
    pictures
}

/// One page in a window of its own.
pub fn page<'a, V: Render>(cx: &'a mut TestAppContext, build: impl FnOnce(&mut Window, &mut Context<V>) -> V) -> Trial<'a, V> {
    let _pictures = set_up(&settings(), cx);
    show(_pictures, cx, build)
}

fn show<'a, V: Render>(_pictures: Folder, cx: &'a mut TestAppContext, build: impl FnOnce(&mut Window, &mut Context<V>) -> V) -> Trial<'a, V> {
    let mut page = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let shown = cx.new(|cx| build(window, cx));
        page = Some(shown.clone());
        let shown = crate::notes::over(shown, window, cx);
        gpui_kit::component::Root::new(shown, window, cx)
    });
    cx.simulate_resize(size(px(1280.), px(800.)));
    cx.run_until_parked();
    Trial { page: page.unwrap(), cx, _pictures }
}

/// The whole window, as the program opens it.
pub fn open(storage: Storage, tokens: Arc<dyn TokenStore>, cx: &mut TestAppContext) -> Trial<'_, Shell> {
    AppSettings::new(storage.clone()).set_welcomed(true);
    open_with(storage, tokens, updates(None), cx)
}

/// With releases to update from.
pub fn open_with(storage: Storage, tokens: Arc<dyn TokenStore>, updates: Updates, cx: &mut TestAppContext) -> Trial<'_, Shell> {
    AppSettings::new(storage.clone()).set_welcomed(true);
    let dictionaries = dictionaries(AppSettings::new(storage.clone()), true);
    start(storage, tokens, dictionaries, updates, cx)
}

/// Version 9.0.0 in the releases on this server, or none at all. The program that is updated is a
/// script; the new one writes a file `started` beside itself.
pub fn updates(github: Option<&Fake>) -> Updates {
    let folder = Folder::new();
    let here = folder.0.clone();
    // (As in `desk`.)
    std::mem::forget(folder);
    let exe = here.join("essefin");
    let program = |releases| Program { releases, name: crate::NAME.into(), version: "1.0.0".into(), file: Some("essefin-test"), folder: here.join("update") };
    let Some(github) = github else { return Updates::new(program("http://127.0.0.1:9/".into()), None) };
    std::fs::create_dir_all(&here).unwrap();
    std::fs::write(&exe, "old").unwrap();
    let mut new = format!("#!/bin/sh\n[ \"$1\" = --version ] || : > '{}'\nexit 0\n#", here.join("started").display()).into_bytes();
    new.resize(5_000_000, b'.');
    let sums = format!("{}  essefin-test\n", updates::sum(&new));
    let address = |name: &str| format!("http://{}/{name}", github.addr);
    let asset = |name: &str, size: usize| serde_json::json!({ "name": name, "size": size, "browser_download_url": address(name) });
    let list = serde_json::json!([{ "tag_name": "v9.0.0", "assets": [asset("essefin-test", new.len()), asset("SHA256SUMS", sums.len())] }]);
    github.rule(Rule { path: "/releases".into(), answer: Answer::Json(list), ..Default::default() });
    github.rule(Rule { path: "/SHA256SUMS".into(), answer: Answer::Bytes(sums.into_bytes()), ..Default::default() });
    github.rule(Rule { path: "/essefin-test".into(), answer: Answer::Bytes(new), delay: Duration::from_millis(700), ..Default::default() });
    Updates::new(program(address("releases")), Some(exe))
}

/// Dictionaries that come at once, or never.
pub fn dictionaries(app: AppSettings, come: bool) -> Dictionaries {
    let folder = Folder::new();
    let root = folder.0.clone();
    // (As in `desk`.)
    std::mem::forget(folder);
    let there = root.clone();
    Dictionaries::with(app, root, move |dictionary, _, _| {
        if !come {
            return Err(std::io::Error::other("no line").into());
        }
        let folder = there.join(dictionary.pin().folder);
        std::fs::create_dir_all(&folder)?;
        Ok(std::fs::write(folder.join("metadata.json"), "{}")?)
    })
}

/// The program as it is at its very first start.
pub fn first(storage: Storage, tokens: Arc<dyn TokenStore>, dictionaries: Dictionaries, cx: &mut TestAppContext) -> Trial<'_, Shell> {
    start(storage, tokens, dictionaries, updates(None), cx)
}

fn start(storage: Storage, tokens: Arc<dyn TokenStore>, dictionaries: Dictionaries, updates: Updates, cx: &mut TestAppContext) -> Trial<'_, Shell> {
    let settings = AppSettings::new(storage.clone());
    let _pictures = set_up(&settings, cx);
    let sign_in = SignIn::with(storage, tokens, device("t"), options());
    cx.update(|cx| shell::finish_at_the_end(sign_in.clone(), cx));
    show(_pictures, cx, |window, cx| Shell::new(settings.clone(), dictionaries, updates, sign_in, desk(settings), window, cx))
}

impl<V> Trial<'_, V> {
    /// Where its pictures are kept.
    pub fn pictures(&self) -> PathBuf {
        self._pictures.0.clone()
    }

    /// The program ends. (Its window's own context is let go by then, and cannot be the one to ask.)
    pub fn quit(self) {
        TestAppContext::clone(self.cx).quit();
    }

    /// Waits for something, and gives up only when even a busy machine had done it.
    #[track_caller]
    pub fn until(&mut self, what: &str, is_so: impl Fn(&mut VisualTestContext) -> bool) {
        let end = Instant::now() + PATIENCE;
        loop {
            self.cx.run_until_parked();
            if is_so(self.cx) {
                return;
            }
            assert!(Instant::now() < end, "waited for {what}");
            std::thread::sleep(PAUSE);
        }
    }

    /// Turns the wheel over this list until the row is in it.
    pub fn wheel_to(&mut self, list: &'static str, row: &'static str) {
        let delta = ScrollDelta::Pixels(point(px(0.), px(-40.)));
        for _ in 0..60 {
            let (list, row) = self.cx.update(|window, _| (window.find(list).bounds(), window.within(list).find(row).bounds()));
            if row.bottom() <= list.bottom() {
                return;
            }
            self.cx.simulate_event(ScrollEvent { position: list.center(), delta, ..Default::default() });
            self.cx.run_until_parked();
        }
        panic!("the wheel does not bring {row}");
    }
}

/// What can take the keys and has no name.
pub fn nameless(window: &Window) -> Vec<String> {
    use gpui_kit::test::ElementSnapshot;
    let takes_keys = |it: &ElementSnapshot| !matches!(it.try_focused(), Ok(None));
    let bare = |it: &ElementSnapshot| it.label().is_none_or(|name| name.trim().is_empty());
    // (A field has its name from the kit, further inside than is seen here.)
    let field = |it: &ElementSnapshot| matches!(it.path().last(), Some(gpui_kit::ElementId::NamedInteger(name, _)) if name == "input");
    let all = gpui_kit::base::test_support::snapshots(window);
    all.iter().filter(|it| takes_keys(it) && bare(it) && !field(it)).map(|it| format!("{:?}", it.path())).collect()
}

/// Which line of the open menu is called so.
pub fn line(window: &mut Window, name: &str) -> Option<usize> {
    window.try_find("popup-menu")?;
    let menu = window.within("popup-menu");
    (0..80usize).find(|n| menu.try_find(*n).is_some_and(|line| line.label() == Some(name)))
}

/// Clicks on that line.
pub fn choose(window: &mut Window, name: &str, cx: &mut App) {
    let line = line(window, name).unwrap_or_else(|| panic!("no line \"{name}\""));
    window.within("popup-menu").click(line, cx);
}
