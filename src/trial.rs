//! The whole window against the pretend server, for tests: nothing is drawn on a screen, and
//! neither the keychain nor a settings folder nor another computer is touched.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use essefin_engine::api::DeviceInfo;
use essefin_engine::jellyfin::connection::{ConnectionMode, ServerInfo};
use essefin_engine::jellyfin::session::{Session, save_server};
use essefin_engine::jellyfin::sign_in::{Options, SignIn, SignInState};
use essefin_engine::jellyfin::tokens::{MemoryTokens, TokenStore};
use essefin_engine::runtime;
use essefin_engine::settings::app::AppSettings;
use essefin_engine::settings::storage::Storage;
use fake_server::{Fake, SERVER_ID, TOKEN, USER_ID};
use gpui_kit::{AppContext as _, Context, Entity, Render, TestAppContext, VisualTestContext, Window, px, size};

use crate::look::material;
use crate::look::pictures::Gallery;
use crate::shell::{self, Shell};

const PATIENCE: Duration = Duration::from_secs(5);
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

fn device() -> DeviceInfo {
    DeviceInfo { client: "esseFiN".into(), device: "test".into(), device_id: "t".into(), version: "0".into() }
}

/// Somebody signed in, for a page on its own.
pub fn session(fake: &Fake) -> Arc<Session> {
    let (storage, tokens) = again(fake);
    let sign_in = SignIn::with(storage, tokens, device(), options());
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

/// What every page needs from the program: the toolkit, colours and pictures.
fn set_up(settings: &AppSettings, cx: &mut TestAppContext) -> Folder {
    // The engine works on threads of its own.
    cx.executor().allow_parking();
    let pictures = Folder::new();
    cx.update(|cx| {
        gpui_kit::init(cx);
        shell::bind_keys(cx);
        Gallery::open(&pictures.0, cx);
        material::set_source(material::PALETTES[0].1, settings.color_style(), settings.theme(), None, cx);
    });
    pictures
}

/// One page in a window of its own.
pub fn page<'a, V: Render>(cx: &'a mut TestAppContext, build: impl FnOnce(&mut Window, &mut Context<V>) -> V) -> Trial<'a, V> {
    let _pictures = set_up(&AppSettings::new(Storage::in_memory()), cx);
    show(_pictures, cx, build)
}

fn show<'a, V: Render>(_pictures: Folder, cx: &'a mut TestAppContext, build: impl FnOnce(&mut Window, &mut Context<V>) -> V) -> Trial<'a, V> {
    let mut page = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let shown = cx.new(|cx| build(window, cx));
        page = Some(shown.clone());
        gpui_kit::component::Root::new(shown, window, cx)
    });
    cx.simulate_resize(size(px(1280.), px(800.)));
    cx.run_until_parked();
    Trial { page: page.unwrap(), cx, _pictures }
}

/// The whole window, as the program opens it.
pub fn open(storage: Storage, tokens: Arc<dyn TokenStore>, cx: &mut TestAppContext) -> Trial<'_, Shell> {
    let settings = AppSettings::new(storage.clone());
    let _pictures = set_up(&settings, cx);
    let sign_in = SignIn::with(storage, tokens, device(), options());
    cx.update(|cx| shell::finish_at_the_end(sign_in.clone(), cx));
    show(_pictures, cx, |window, cx| Shell::new(settings, sign_in, window, cx))
}

impl<V> Trial<'_, V> {
    /// Waits for something, five seconds at most.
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
}
