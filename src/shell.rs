//! The window: title bar, rail, and the panel the pages are shown in.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use essefin_engine::dictionaries::{Dictionaries, State, States};
use essefin_engine::jellyfin::account::Saving;
use essefin_engine::jellyfin::connection::{ErrorKind, ServerInfo};
use essefin_engine::api::models::BaseItemDto;
use essefin_engine::jellyfin::images::{library_icon, user_image_url};
use essefin_engine::jellyfin::library::Library;
use essefin_engine::jellyfin::route::{DetailsLookup, DetailsTarget, Route, route_for_item};
use essefin_engine::jellyfin::search::Scope;
use essefin_engine::jellyfin::session::Session;
use essefin_engine::jellyfin::sign_in::{SignIn, SignInState};
use essefin_engine::jellyfin::start::Start;
use essefin_engine::preferences::updates::amount;
use essefin_engine::settings::app::AppSettings;
use essefin_engine::updates::{State as Newer, Updates};
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState, MoveDown};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem, ShowContextMenu};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{FocusableExt as _, Icon, Selectable as _, Sizable as _, TITLE_BAR_HEIGHT, TitleBar, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::look::icons::icon_for;
use crate::look::mark::mark;
use crate::look::material::{self, DISPLAY_FONT, Material as _, Palette};
use crate::look::pictures::{Gallery, Source, picture};
use crate::look::scroll::Momentum;
use crate::look::wait::{self, Clicked};
use crate::look::walk;
use crate::look::widgets::{PANEL_CORNER, corner_cover, empty_state, headline, icon_button, page_header, progress};
use crate::notes::{self, Note};
use crate::pages::{AnyPage, Page, Said};
use crate::pages::details::DetailsPage;
use crate::pages::favorites::FavoritesPage;
use crate::pages::home::HomePage;
use crate::pages::item_menu::ItemMenus;
use crate::pages::library::LibraryPage;
use crate::pages::servers::{List, Servers};
use crate::pages::mpv::MpvPage;
use crate::pages::search::{SearchPage, scope_of};
use crate::pages::settings::{Recolour, Restart, SettingsPage};
use crate::pages::sign_in::{Desk, Login, cannot_connect};
use crate::pages::welcome::{self, Welcome};
use crate::player::{self, Desk as PlayerDesk, PlayerPage};
use crate::places::{FAVOURITES, HOME, Places, SETTINGS};
use crate::debug::Debug;
use crate::system::{self, media::Command};
use crate::shortcuts::{Closed, ShowShortcuts, Shortcuts};
use crate::together::{self, Together};
use crate::window::Stand;
use crate::words::{TEXTS, tr, tr_with};
use crate::NAME;

actions!(essefin, [Escape, GoBack, GoForward, Find, ToggleFullscreen, ToggleDebug, CloseWindow, Quit]);

/// A key for what plays, wherever one is.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = essefin, no_json)]
struct Media(Command);

/// Most desktops take these keys themselves and tell the player over the bus. Others leave them to
/// the window.
const MEDIA_KEYS: [(&str, Command); 7] = [
    ("xf86audioplay", Command::PlayPause),
    ("xf86audiopause", Command::Pause),
    ("xf86audiostop", Command::Stop),
    ("xf86audionext", Command::Next),
    ("xf86audioprev", Command::Previous),
    ("xf86audioforward", Command::Forward),
    ("xf86audiorewind", Command::Rewind),
];

const MAC: bool = cfg!(target_os = "macos");
pub const TITLE_BAR: f32 = 52.;
const RAIL: Pixels = px(88.);
const RAIL_TOP: f32 = 12.;
const RAIL_TAB: f32 = 55.;
const RAIL_GAP: f32 = 16.;
/// What is free beside the panel, and under it and the rail.
pub const SIDE: f32 = 12.;
const FOOT: f32 = 12.;
/// After this long at the start there is a button to another server.
const LONG_START: Duration = Duration::from_secs(3);
const LAST_WORDS: Duration = Duration::from_secs(3);
/// So many pages stay as they were left.
const KEPT: usize = 20;

/// How much of the window a page has from side to side.
pub fn room(window: &Window) -> f32 {
    f32::from(window.viewport_size().width - RAIL) - SIDE
}

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("escape", Escape, Some("Shell && !Input")),
        KeyBinding::new("alt-left", GoBack, Some("Shell")),
        KeyBinding::new("alt-right", GoForward, Some("Shell")),
        KeyBinding::new("f11", ToggleFullscreen, Some("Shell")),
        // The key for it, beside Shift and F10.
        KeyBinding::new("menu", ShowContextMenu, Some("Shell")),
        KeyBinding::new("/", Find, Some("Shell && !Input")),
        KeyBinding::new(if MAC { "cmd-f" } else { "ctrl-f" }, Find, Some("Shell")),
        KeyBinding::new("ctrl-shift-d", ToggleDebug, None),
        KeyBinding::new(if MAC { "cmd-w" } else { "ctrl-w" }, CloseWindow, None),
        KeyBinding::new(if MAC { "cmd-q" } else { "ctrl-q" }, Quit, None),
        // Over a video the other two are the player's own.
        KeyBinding::new("alt-left", GoBack, Some("Watching")),
    ]);
    cx.bind_keys(MEDIA_KEYS.map(|(key, command)| KeyBinding::new(key, Media(command), None)));
    crate::player::bind_keys(cx);
    crate::shortcuts::bind_keys(cx);
    crate::pages::details::bind_keys(cx);
}

/// When the program ends, the keychain and the server are given a moment for what they were told
/// last. The windows are closed by then.
pub fn finish_at_the_end(sign_in: SignIn, cx: &mut App) {
    // (Here and not in the future: that one is not waited for this long.)
    cx.on_app_quit(move |cx| {
        player::finish(cx);
        if !sign_in.finish(LAST_WORDS) {
            log::warn!("the keychain or the server did not answer before the end");
        }
        system::updates::start_again(cx);
        async {}
    })
    .detach();
}

/// The system wants the program to end, or somebody does in its terminal. It ends as it does by
/// itself, and the server still hears where a video stopped.
pub fn end_when(asked: impl Future<Output = ()> + 'static, end: impl FnOnce(&mut App) + 'static, cx: &mut App) {
    cx.spawn(async move |cx| {
        asked.await;
        cx.update(end);
    })
    .detach();
}

/// What the window is for right now.
enum Stage {
    /// Whether it takes long, and what finds that out.
    Starting { long: bool, _clock: Task<()> },
    Servers(Entity<Servers>),
    Login(Entity<Login>),
    CannotConnect(Box<ServerInfo>, ErrorKind),
    SignedIn(Arc<Session>, Entity<HomePage>),
}

/// The item a page is about.
fn item_of(route: &Route) -> Option<&str> {
    match route {
        Route::Details(DetailsTarget { lookup: DetailsLookup::Item(id), .. }) => Some(id),
        _ => None,
    }
}

/// A page that was opened, for as long as somebody may come back to it.
struct Kept {
    route: Route,
    view: AnyView,
    focus: FocusHandle,
    /// The colour it wants, if it said so.
    colour: Option<Option<u32>>,
    page: Box<dyn AnyPage>,
}

pub struct Shell {
    settings: AppSettings,
    /// The questions of the first start, until they are answered. Everything else waits behind.
    welcome: Option<Entity<Welcome>>,
    /// What gets the keys then.
    behind: Option<FocusHandle>,
    sign_in: SignIn,
    stage: Stage,
    places: Places,
    /// The one shown last comes first. Home and the settings are not among them: they are always
    /// there.
    pages: Vec<Kept>,
    home_colour: Option<u32>,
    /// The colour that the page in front wants; none: the one that was chosen in the settings.
    source: Option<u32>,
    search: Entity<InputState>,
    settings_page: Entity<SettingsPage>,
    updates: Updates,
    /// What the player of a session needs, and that player while somebody is signed in.
    desk: PlayerDesk,
    player: Option<Entity<PlayerPage>>,
    /// The groups of the server.
    together: Option<Entity<Together>>,
    /// The menus of all items, and what comes of them.
    menus: Option<Entity<ItemMenus>>,
    /// The user's own settings of that player's mpv.
    mpv: Option<Entity<MpvPage>>,
    /// The sheet of all keys, and what had the keys before.
    shortcuts: Option<(Entity<Shortcuts>, Option<WeakFocusHandle>)>,
    /// What developers look at.
    debug: Option<Entity<Debug>>,
    focus: FocusHandle,
    stand: Entity<Stand>,
    momentum: Momentum,
    _following: Task<()>,
    /// Whether the server takes what is changed of the account.
    _saving: Task<()>,
    /// Whether the dictionaries come.
    _fetching: Task<()>,
    _updating: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl Shell {
    pub fn new(settings: AppSettings, dictionaries: Dictionaries, updates: Updates, sign_in: SignIn, desk: PlayerDesk, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Gallery::until_closed(cx);
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let mut state = sign_in.watch();
        let _following = cx.spawn_in(window, async move |this, cx| {
            loop {
                let now = state.borrow_and_update().clone();
                if this.update_in(cx, |this, window, cx| this.follow(now, window, cx)).is_err() {
                    break;
                }
                if state.changed().await.is_err() {
                    break;
                }
            }
        });
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Search")));
        let settings_page = cx.new(|cx| SettingsPage::new(settings.clone(), dictionaries.clone(), updates.clone(), desk.settings.clone(), window, cx));
        let _subscriptions = vec![
            // The page with what had the keys is gone, and shortcuts need them somewhere.
            cx.on_focus_lost(window, |this, window, cx| this.keys_to_the_page(window, cx)),
            // The desktop turned light or dark. It also says so only after the window is there, so
            // this is what makes the first page dark.
            cx.observe_window_appearance(window, |this, window, cx| material::apply_mode(this.settings.theme(), Some(window), cx)),
            cx.subscribe_in(&settings_page, window, |this, _, said: &Recolour, window, cx| {
                // (That of the picture comes back with its page.)
                let source = this.source.filter(|_| !said.chosen);
                this.colour(source, window, cx);
                // (It may be in its small window meanwhile.)
                if let Some(player) = &this.player {
                    player.update(cx, |player, cx| player.dress(cx));
                }
            }),
            cx.subscribe_in(&settings_page, window, |this, _, _: &Restart, window, cx| this.update_now(window, cx)),
            cx.subscribe_in(&search, window, |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => this.typed(window, cx),
                InputEvent::PressEnter { .. } => {
                    if let Some(page) = this.search_page().filter(|page| page.read(cx).enter()) {
                        page.update(cx, |page, cx| page.take_keys(window, cx));
                    }
                }
                _ => {}
            }),
        ];
        let shell = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| shell.update(cx, |this, cx| this.may_close(window, cx)).unwrap_or(true));
        sign_in.start();
        let welcome = (!settings.welcomed()).then(|| {
            let page = cx.new(|cx| Welcome::new(settings.clone(), dictionaries.clone(), cx));
            cx.subscribe_in(&page, window, |this, _, said: &welcome::Said, window, cx| match said {
                welcome::Said::Recolour => this.colour(this.source, window, cx),
                welcome::Said::Done => {
                    this.welcome = None;
                    this.behind.take().unwrap_or_else(|| this.focus.clone()).focus(window, cx);
                    this.shown_afresh(window, cx);
                }
            })
            .detach();
            page
        });
        let (places, momentum) = (Places::default(), Momentum::default());
        let stand = cx.new(|cx| Stand::new(desk.settings.clone(), window, cx));
        Self {
            settings,
            _fetching: Self::follow_dictionaries(&dictionaries, window, cx),
            _updating: Self::follow_updates(&updates, cx),
            updates,
            welcome,
            behind: None,
            sign_in,
            stage: Self::starting(window, cx),
            places,
            pages: Vec::new(),
            home_colour: None,
            source: None,
            search,
            settings_page,
            desk,
            player: None,
            menus: None,
            together: None,
            mpv: None,
            shortcuts: None,
            debug: None,
            focus,
            stand,
            momentum,
            _following,
            _saving: Task::ready(()),
            _subscriptions,
        }
    }

    /// The title bar shows how far a download is.
    fn follow_updates(updates: &Updates, cx: &mut Context<Self>) -> Task<()> {
        let mut state = updates.watch();
        cx.spawn(async move |this, cx| while state.changed().await.is_ok() && this.update(cx, |_, cx| cx.notify()).is_ok() {})
    }

    /// Somebody asks for the new version now. Without that it waits for the next start: something
    /// may be playing.
    fn update_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.may_close(window, cx) {
            return;
        }
        match self.updates.put_in() {
            Ok(_) => system::updates::restart(&self.updates, cx),
            Err(e) => {
                log::warn!("update: {e:#}");
                self.note(Note::error(tr_with("UpdateFailed", &[&format!("{e:#}")])), window, cx);
                // What was wrong with it is gone by now, or it is fetched again.
                self.updates.look();
            }
        }
    }

    /// What there is to say of a newer version, beside the settings.
    fn update_sign(&self, p: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let small = |id: &'static str, text: SharedString| Button::new(id).occlude().small().rounded(ButtonRounded::Size(px(16.))).label(text);
        let state = self.updates.state();
        let percent = state.percent().unwrap_or_default();
        Some(match state {
            Newer::Fetching { version, got, size } => {
                let says: SharedString = tr_with("UpdateFetching", &[&format!("{NAME} {version}"), &amount(got, size, &TEXTS)]);
                h_flex()
                    .id("update-progress")
                    .test_support()
                    .role(Role::ProgressIndicator)
                    .aria_label(says.clone())
                    .occlude()
                    .h(px(32.))
                    .px_3()
                    .gap_2()
                    .rounded_full()
                    .bg(p.surface_container_high)
                    .child(Icon::new(Lucide::Download).with_size(px(14.)).text_color(p.on_surface_variant))
                    .child(progress(percent, px(56.), p))
                    .child(div().min_w(px(32.)).text_xs().text_right().text_color(p.on_surface_variant).child(format!("{percent} %")))
                    .tooltip(move |window, cx| Tooltip::new(says.clone()).build(window, cx))
                    .into_any_element()
            }
            Newer::Ready(version) => small("update-restart", tr("UpdateRestart"))
                .primary()
                .tooltip(tr_with("UpdateReady", &[&format!("{NAME} {version}")]))
                .on_click(cx.listener(|this, _, window, cx| this.update_now(window, cx)))
                .into_any_element(),
            Newer::Elsewhere(version) => small("update-page", tr_with("UpdateGet", &[&version]))
                .outline()
                .tooltip(tr("UpdateOpensPage"))
                .on_click(|_, _, cx| cx.open_url(system::updates::PAGE))
                .into_any_element(),
            _ => return None,
        })
    }

    /// Says so when one could not be fetched.
    fn follow_dictionaries(all: &Dictionaries, window: &mut Window, cx: &mut Context<Self>) -> Task<()> {
        let (all, mut states) = (all.clone(), all.watch());
        cx.spawn_in(window, async move |this, cx| {
            let mut before: Arc<States> = Arc::default();
            loop {
                let now = states.borrow_and_update().clone();
                for (dictionary, state) in now.iter() {
                    let State::Failed(_) = state else { continue };
                    if before.contains(&(*dictionary, state.clone())) {
                        continue;
                    }
                    let (all, dictionary) = (all.clone(), *dictionary);
                    let note = Note::error(tr_with("DictionaryNotDownloaded", &[dictionary.name()]))
                        .key(format!("dictionary {}", dictionary.name()))
                        .button("dictionary-again", tr("Retry"), move |_, _| all.get(dictionary));
                    if this.update_in(cx, |this, window, cx| this.note(note, window, cx)).is_err() {
                        return;
                    }
                }
                before = now;
                if states.changed().await.is_err() {
                    return;
                }
            }
        })
    }

    /// Also over a video.
    fn note(&self, note: Note, window: &mut Window, cx: &mut Context<Self>) {
        match self.player.clone() {
            Some(player) => player.update(cx, |player, cx| player.note(note, window, cx)),
            None => notes::show(note, window, cx),
        }
    }

    /// Says so when the server did not take a change of the settings.
    fn follow_saving(session: &Session, window: &mut Window, cx: &mut Context<Self>) -> Task<()> {
        let (account, mut saving) = (session.account.clone(), session.account.saving());
        cx.spawn_in(window, async move |this, cx| {
            while saving.changed().await.is_ok() {
                if *saving.borrow_and_update() != Saving::Failed {
                    continue;
                }
                let account = account.clone();
                let note = Note::error(tr("SettingsNotSaved")).key("saving").button("save-again", tr("Retry"), move |_, _| account.retry());
                if this.update_in(cx, |this, window, cx| this.note(note, window, cx)).is_err() {
                    break;
                }
            }
        })
    }

    fn starting(window: &mut Window, cx: &mut Context<Self>) -> Stage {
        let _clock = cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(LONG_START).await;
            _ = this.update(cx, |this, cx| {
                if let Stage::Starting { long, .. } = &mut this.stage {
                    *long = true;
                    cx.notify();
                }
            });
        });
        Stage::Starting { long: false, _clock }
    }

    /// Shows what the sign-in service says. A page that is there already stays, with what was
    /// typed into it.
    fn follow(&mut self, state: SignInState, window: &mut Window, cx: &mut Context<Self>) {
        let stage = match (state, &self.stage) {
            (SignInState::Starting, _) => Self::starting(window, cx),
            (SignInState::Servers { saved, found, busy, problem }, stage) => {
                let list = List { saved, found, busy, problem };
                if let Stage::Servers(page) = stage {
                    return page.update(cx, |page, cx| page.show(list, cx));
                }
                let sign_in = self.sign_in.clone();
                Stage::Servers(cx.new(|cx| Servers::new(sign_in, list, window, cx)))
            }
            (SignInState::Login { server, users, disclaimer, quick_connect, busy, problem }, stage) => {
                let desk = Desk { server, users, disclaimer, quick_connect, busy, problem };
                match stage {
                    Stage::Login(page) if page.read(cx).server().id == desk.server.id => {
                        return page.update(cx, |page, cx| page.show(desk, window, cx));
                    }
                    _ => {
                        let (sign_in, remember) = (self.sign_in.clone(), self.settings.enable_auto_login());
                        Stage::Login(cx.new(|cx| Login::new(sign_in, desk, remember, window, cx)))
                    }
                }
            }
            (SignInState::CannotConnect { server, kind }, _) => Stage::CannotConnect(Box::new(server), kind),
            (SignInState::SignedIn(session), _) => {
                self.places = Places::default();
                self.no_player(window, cx);
                // (These settings tell the others what is changed while a video plays.)
                let desk = PlayerDesk { app: session.settings.app().clone(), ..self.desk.clone() };
                let played = session.clone();
                let player = cx.new(|cx| PlayerPage::new(played, desk, window, cx));
                cx.observe_in(&player, window, |this, player, window, cx| {
                    let title = player.read(cx).title().unwrap_or_else(|| crate::NAME.into());
                    window.set_window_title(&title);
                    // The keys go back to the page.
                    if !player.read(cx).open() && window.focused(cx).is_none_or(|f| player.focus_handle(cx).contains(&f, window)) {
                        this.keys_to_the_page(window, cx);
                    }
                    cx.notify();
                })
                .detach();
                cx.subscribe_in(&player, window, |this, _, said, window, cx| match said {
                    player::Said::Shortcuts => this.show_shortcuts(window, cx),
                    player::Said::Closed { played, last } => this.watched(played, last.as_deref(), window, cx),
                })
                .detach();
                let engine = player.read(cx).engine();
                self.settings_page.update(cx, |page, cx| page.follow(Some(&engine), window, cx));
                let mpv = cx.new(|cx| MpvPage::new(&engine, window, cx));
                mpv.update(cx, |mpv, _| mpv.set_around(size(2. * SIDE, TITLE_BAR + FOOT)));
                cx.observe_in(&mpv, window, |this, mpv, window, cx| {
                    let mpv = mpv.read(cx);
                    if !mpv.is_there() && mpv.has_keys(window, cx) {
                        this.focus.focus(window, cx);
                    }
                    cx.notify();
                })
                .detach();
                let together = cx.new(|cx| Together::new(session.clone(), engine.clone(), cx));
                cx.observe(&together, |_, _, cx| cx.notify()).detach();
                let menus = cx.new(|cx| ItemMenus::new(session.clone(), engine, window, cx));
                cx.subscribe_in(&menus, window, |this, _, said: &Said, window, cx| this.said(said, window, cx)).detach();
                cx.subscribe_in(&menus, window, |this, _, note: &Note, window, cx| this.note(note.clone(), window, cx)).detach();
                (self.player, self.mpv, self.menus, self.together) = (Some(player), Some(mpv), Some(menus), Some(together));
                self._saving = Self::follow_saving(&session, window, cx);
                let (folder, keys) = (self.home_folder(), self.focus.clone());
                let home = cx.new(|cx| HomePage::new(session.clone(), Some(folder), &keys, window, cx));
                // The rail has the libraries that home finds.
                cx.observe(&home, |_, _, cx| cx.notify()).detach();
                self.home_colour = None;
                Gallery::of(Some(session.settings.clone()), cx);
                Self::listen(&home, window, cx);
                Stage::SignedIn(session, home)
            }
        };
        if !matches!(stage, Stage::SignedIn(..)) {
            if let Stage::SignedIn(_, home) = &self.stage {
                home.read(cx).forget();
            }
            self.colour(None, window, cx);
            self.no_player(window, cx);
        }
        self.stage = stage;
        if self.welcome.is_some() {
            self.behind = window.focused(cx);
            self.focus.focus(window, cx);
        }
        self.shown_afresh(window, cx);
    }

    /// Asks about mpv's settings that are not saved yet, and says no until that is answered.
    fn may_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(config) = self.mpv.as_ref().map(|page| page.read(cx).config().clone()) else { return true };
        if !config.watch().borrow().dirty {
            return true;
        }
        window.activate_window();
        config.close();
        false
    }

    #[cfg(test)]
    pub fn home(&self) -> Option<Entity<HomePage>> {
        if let Stage::SignedIn(_, home) = &self.stage { Some(home.clone()) } else { None }
    }

    /// Where the home page is kept for the next start: beside what the player keeps.
    fn home_folder(&self) -> PathBuf {
        self.desk.cache.with_file_name("home")
    }

    /// Whoever was signed in is not any more.
    fn no_player(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        (self.mpv, self.menus, self.together) = (None, None, None);
        Gallery::of(None, cx);
        self.pages.clear();
        self._saving = Task::ready(());
        self.settings_page.update(cx, |page, cx| page.follow(None, window, cx));
        if let Some(player) = self.player.take() {
            player.update(cx, |player, cx| player.end(window, cx));
        }
    }

    fn toggle_debug(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.debug = if self.debug.is_some() {
            None
        } else {
            let (config, this) = (self.desk.config.clone(), cx.weak_entity());
            let player = move |cx: &App| Some(this.upgrade()?.read(cx).player.as_ref()?.read(cx).engine());
            Some(cx.new(|cx| Debug::new(config, player, window, cx)))
        };
        cx.notify();
    }

    fn show_shortcuts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.shortcuts.is_some() {
            return;
        }
        // (It would lie over the sheet. What had the keys in it is gone then.)
        let panel = self.together.as_ref().is_some_and(|together| together.update(cx, |together, cx| together.close(cx)));
        let sheet = cx.new(Shortcuts::new);
        cx.subscribe_in(&sheet, window, |this, _, _: &Closed, window, cx| this.close_shortcuts(window, cx)).detach();
        let before = window.focused(cx).filter(|_| !panel).map(|focus| focus.downgrade());
        sheet.focus_handle(cx).focus(window, cx);
        self.shortcuts = Some((sheet, before));
        self.cover_the_video(true, window, cx);
    }

    fn close_shortcuts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((_, before)) = self.shortcuts.take() {
            before.and_then(|focus| focus.upgrade()).unwrap_or_else(|| self.focus_of_the_page().clone()).focus(window, cx);
            self.cover_the_video(false, window, cx);
        }
    }

    fn cover_the_video(&mut self, covered: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(player) = &self.player {
            player.update(cx, |player, cx| player.set_covered(covered, window, cx));
        }
        cx.notify();
    }

    fn play(&mut self, start: Start, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(player) = &self.player {
            player.update(cx, |player, cx| player.play(start, window, cx));
        }
    }

    /// What a page or the menu of an item asks for.
    fn said(&mut self, said: &Said, window: &mut Window, cx: &mut Context<Self>) {
        match said {
            Said::Open(route) => self.open(route.as_ref().clone(), window, cx),
            Said::Play(start, clicked) => {
                wait::plays(clicked, start.items.get(start.index).and_then(|item| item.id.as_deref()), cx);
                self.play(start.as_ref().clone(), window, cx);
            }
            Said::Asks => {
                if let Some(player) = &self.player {
                    player.read(cx).asks_anew();
                }
            }
            Said::Mix(id) => {
                wait::plays(&Clicked::Item(id.clone()), Some(id), cx);
                if let Some(player) = &self.player {
                    player.read(cx).engine().play_mix(id.clone());
                }
            }
            Said::Menu(asked) => {
                if let Some(menus) = &self.menus {
                    menus.update(cx, |menus, cx| menus.ask(asked.as_ref().clone(), window, cx));
                }
            }
            Said::Add(what) => {
                if let Some(menus) = &self.menus {
                    menus.update(cx, |menus, cx| menus.add(what.as_ref().clone(), window, cx));
                }
            }
            Said::Queue(items) => {
                if let Some(player) = &self.player {
                    player.read(cx).engine().queue(items.clone(), false);
                }
            }
            // (Only pages say these: see `listen`.)
            Said::Colour(_) | Said::Became(_) | Said::Instead(_) => {}
        }
    }

    /// The player showed these items, the last one on this page. Where the page of one of them is
    /// in front, the one that was watched last takes its place.
    fn watched(&mut self, played: &[String], last: Option<&Route>, window: &mut Window, cx: &mut Context<Self>) {
        let now = self.places.now().clone();
        let (Some(shown), Some(last), Some(to)) = (item_of(&now), last.and_then(item_of), last) else { return };
        if shown == last || !played.iter().any(|id| id == shown) {
            return;
        }
        if self.places.before().and_then(item_of) == Some(last) {
            return self.back(window, cx);
        }
        self.pages.retain(|kept| kept.route != now);
        self.places.became(to.clone());
        self.shown_afresh(window, cx);
    }

    /// Another page comes in the place of this one.
    fn instead(&mut self, old: &Route, new: &Route, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self.places.now() == old;
        self.pages.retain(|kept| {
            if kept.route == *old {
                Gallery::left(kept.view.entity_id(), cx);
            }
            kept.route != *old
        });
        self.places.replace(old, new);
        if shown {
            self.shown_afresh(window, cx);
        }
    }

    /// The page that is shown is that of `new` now.
    fn became(&mut self, page: EntityId, new: &Route, window: &mut Window, cx: &mut Context<Self>) {
        if self.kept().is_some_and(|kept| kept.view.entity_id() == page) {
            self.pages[0].route = new.clone();
            let mut first = true;
            self.pages.retain(|kept| std::mem::take(&mut first) || kept.route != *new);
            self.places.became(new.clone());
            self.fill_the_field(window, cx);
            cx.notify();
        }
    }

    fn listen<T: EventEmitter<Said>>(page: &Entity<T>, window: &mut Window, cx: &mut Context<Self>) {
        cx.subscribe_in(page, window, |this, page, said: &Said, window, cx| {
            let colour = match said {
                Said::Colour(colour) => colour,
                Said::Became(route) => return this.became(page.entity_id(), route, window, cx),
                Said::Instead(route) => {
                    let old = this.pages.iter().find(|kept| kept.view.entity_id() == page.entity_id()).map(|kept| kept.route.clone());
                    return old.into_iter().for_each(|old| this.instead(&old, route, window, cx));
                }
                _ => return this.said(said, window, cx),
            };
            match this.pages.iter_mut().find(|kept| kept.view.entity_id() == page.entity_id()) {
                Some(kept) => kept.colour = Some(*colour),
                None => this.home_colour = *colour,
            }
            this.colour_of_the_page(window, cx);
        })
        .detach();
    }

    /// The page that is shown, if it is one of those that come and go.
    fn kept(&self) -> Option<&Kept> {
        self.pages.first().filter(|kept| kept.route == *self.places.now() && matches!(self.stage, Stage::SignedIn(..)))
    }

    /// A page without a colour of its own leaves the one that is there.
    fn colour_of_the_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wanted = if *self.places.now() == HOME { Some(self.home_colour) } else { self.kept().and_then(|kept| kept.colour) };
        if let Some(colour) = wanted.filter(|colour| *colour != self.source) {
            self.colour(colour, window, cx);
        }
    }

    fn search_page(&self) -> Option<Entity<SearchPage>> {
        self.kept()?.view.clone().downcast().ok()
    }

    /// The search page, wherever one is. It looks where one was: in this library, or everywhere.
    fn lead_to_search(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) -> Option<Entity<SearchPage>> {
        if self.search_page().is_none() {
            let Scope { parent_id, collection_type } = scope_of(self.places.now());
            let query = Some(text.to_owned()).filter(|text| !text.is_empty());
            self.go(Route::Search { query, parent_id, collection_type }, window, cx);
        }
        self.search_page()
    }

    /// The key for it: to the field that finds something here.
    fn find(&mut self, _: &Find, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(self.stage, Stage::SignedIn(..)) || self.welcome.is_some() {
            return cx.propagate();
        }
        if let Some(mpv) = self.configuring(cx) {
            // (There the same key may be one that is being given to a command.)
            if !mpv.update(cx, |mpv, cx| mpv.find(window, cx)) {
                cx.propagate();
            }
            return;
        }
        if *self.places.now() == SETTINGS {
            return self.settings_page.update(cx, |page, cx| page.find(window, cx));
        }
        self.lead_to_search("", window, cx);
        self.search.update(cx, |field, cx| {
            field.focus(window, cx);
            field.select_all(window, cx);
        });
    }

    /// The text in the field of the title bar changed, by hand.
    fn typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (text, composing) = self.search.read_with(cx, |field, _| (field.value(), field.is_composing()));
        if let Some(page) = self.lead_to_search(&text, window, cx) {
            page.update(cx, |page, cx| page.typed(&text, composing, cx));
            self.search.update(cx, |field, cx| field.focus(window, cx));
        }
    }

    /// The field says what the page looks for, and nothing beside other pages.
    fn fill_the_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.search_page().map(|page| page.read(cx).text().to_owned()).unwrap_or_default();
        self.search.update(cx, |field, cx| {
            if field.value() != text && !field.is_composing() {
                field.set_value(text, window, cx);
            }
        });
    }

    fn name_of_the_page_before(&self, cx: &App) -> SharedString {
        let name = self.places.before().and_then(|before| match before {
            _ if *before == HOME => Some(tr("Home")),
            _ if *before == SETTINGS => Some(tr("Settings")),
            _ => self.pages.iter().find(|kept| kept.route == *before)?.page.title(cx),
        });
        name.unwrap_or_else(|| tr("ButtonBack"))
    }

    fn focus_of_the_page(&self) -> &FocusHandle {
        self.kept().map_or(&self.focus, |kept| &kept.focus)
    }

    fn keys_to_the_page(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus_of_the_page().focus(window, cx);
    }

    /// The page for a place; none: it is not built yet.
    fn build(&self, route: &Route, window: &mut Window, cx: &mut Context<Self>) -> Option<Kept> {
        let Stage::SignedIn(session, _) = &self.stage else { return None };
        fn keep<T: Page>(route: &Route, page: Entity<T>, window: &mut Window, cx: &mut Context<Shell>) -> Kept {
            Shell::listen(&page, window, cx);
            Kept { route: route.clone(), focus: page.focus_handle(cx), view: page.clone().into(), colour: None, page: Box::new(page) }
        }
        match route {
            Route::Library { .. } | Route::List(_) => {
                let library = Library::open(session.clone(), route)?;
                let page = cx.new(|cx| LibraryPage::new(session.clone(), library, window, cx));
                Some(keep(route, page, window, cx))
            }
            Route::Details(target) => {
                let player = self.player.as_ref()?.read(cx).engine();
                let page = cx.new(|cx| DetailsPage::new(session.clone(), player, target.clone(), window, cx));
                Some(keep(route, page, window, cx))
            }
            Route::Search { query, parent_id, collection_type } => {
                let scope = Scope { parent_id: parent_id.clone(), collection_type: collection_type.clone() };
                let name = parent_id.as_ref().and_then(|id| {
                    let same = |route: &Route| matches!(route, Route::Library { parent_id: Some(of), .. } if of == id);
                    let library = self.libraries(cx).into_iter().find(|library| same(&library.route)).map(|library| library.name);
                    library.or_else(|| self.places.before().map(|_| self.name_of_the_page_before(cx)))
                });
                let page = cx.new(|cx| SearchPage::new(session.clone(), scope, name, query.as_deref().unwrap_or_default(), window, cx));
                Some(keep(route, page, window, cx))
            }
            _ if *route == FAVOURITES => {
                let page = cx.new(|cx| FavoritesPage::new(session.clone(), window, cx));
                Some(keep(route, page, window, cx))
            }
            _ => None,
        }
    }

    /// The colours everything is in, by the page in front; none: those that were chosen.
    fn colour(&mut self, source: Option<u32>, window: &mut Window, cx: &mut Context<Self>) {
        self.source = source;
        let picture = source.filter(|_| self.settings.picture_colours()).map(material::Source::Picture);
        let source = picture.unwrap_or(material::Source::Palette(self.settings.palette().1));
        material::set_source(source, self.settings.color_style(), self.settings.theme(), Some(window), cx);
    }

    /// What was clicked on a page. Most pages are not built yet, and it says so.
    pub fn open(&mut self, to: Route, window: &mut Window, cx: &mut Context<Self>) {
        let there = [HOME, FAVOURITES, SETTINGS].contains(&to) || matches!(to, Route::Library { .. } | Route::List(_) | Route::Details(_) | Route::Search { .. });
        if there { self.go(to, window, cx) } else { notes::show(Note::info(tr("MessageNotBuiltYet")), window, cx) }
    }

    fn libraries(&self, cx: &App) -> Vec<Tab> {
        let Stage::SignedIn(_, home) = &self.stage else { return Vec::new() };
        let library = |item: &BaseItemDto| Tab {
            name: item.name.clone().unwrap_or_default().into(),
            icon: icon_for(library_icon(item.collection_type.as_ref().map(|c| c.as_str()))),
            route: route_for_item(item, None),
        };
        home.read(cx).libraries().iter().map(library).collect()
    }

    pub fn go(&mut self, to: Route, window: &mut Window, cx: &mut Context<Self>) {
        if self.places.go(to) {
            self.shown_afresh(window, cx);
        }
    }

    /// The player, when it has the window.
    fn watching(&self, cx: &App) -> Option<Entity<PlayerPage>> {
        self.player.clone().filter(|player| player.read(cx).open())
    }

    /// The window while a video is in it. The controls say what plays; over the video is a thin bar only
    /// where the program has to draw the buttons of its window itself.
    fn stage_of_the_video(&self, player: Entity<PlayerPage>, p: Palette, window: &Window, cx: &mut Context<Self>) -> Div {
        let framed = !cfg!(any(windows, target_os = "macos")) && window.window_decorations() == Decorations::Server;
        let above = if window.is_fullscreen() || framed { px(0.) } else { TITLE_BAR_HEIGHT };
        player.update(cx, |player, cx| player.set_above(above, cx));
        let bar = (above > px(0.)).then(|| TitleBar::new().bg(black()).border_color(black()).text_color(p.on_surface_variant));
        v_flex()
            .key_context("Watching")
            .on_action(cx.listener(|this, _: &GoBack, window, cx| {
                if let Some(player) = &this.player {
                    player.update(cx, |player, cx| player.back(false, window, cx));
                }
            }))
            .size_full()
            .bg(black())
            .children(bar)
            .child(div().flex_1().min_h_0().w_full().child(player))
    }

    #[cfg(test)]
    pub fn search(&self) -> Entity<InputState> {
        self.search.clone()
    }

    #[cfg(test)]
    pub fn player(&self) -> Option<Entity<PlayerPage>> {
        self.player.clone()
    }

    /// The pages for mpv's own settings, while they are open or ask something.
    fn configuring(&self, cx: &App) -> Option<Entity<MpvPage>> {
        self.mpv.clone().filter(|mpv| mpv.read(cx).is_there())
    }

    pub fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.welcome.is_some() {
            return;
        }
        if let Some(mpv) = self.configuring(cx) {
            return mpv.read(cx).back();
        }
        match &self.stage {
            Stage::SignedIn(..) if self.places.back() => self.shown_afresh(window, cx),
            Stage::Login(page) if page.read(cx).waits_for_code() => self.sign_in.cancel_quick_connect(),
            Stage::Servers(page) if page.read(cx).busy() => self.sign_in.show_servers(),
            Stage::Starting { .. } | Stage::Login(_) | Stage::CannotConnect(..) => self.sign_in.show_servers(),
            _ => {}
        }
    }

    /// What was clicked and is not there yet is not wanted after all. Otherwise it leads back.
    fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match &self.player {
            Some(player) if wait::is_waited(cx) => {
                wait::stops(cx);
                player.read(cx).asks_anew();
            }
            _ => window.dispatch_action(Box::new(GoBack), cx),
        }
    }

    fn forward(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.stage, Stage::SignedIn(..)) && self.configuring(cx).is_none() && self.places.forward() {
            self.shown_afresh(window, cx);
        }
    }

    fn shown_afresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // What still coasts belongs to the page before.
        self.momentum.stop();
        let route = self.places.now().clone();
        if let Some(before) = self.pages.first().filter(|kept| kept.route != route) {
            Gallery::left(before.view.entity_id(), cx);
        }
        if matches!(self.stage, Stage::SignedIn(..)) && ![HOME, SETTINGS].contains(&route) {
            let page = match self.pages.iter().position(|kept| kept.route == route) {
                Some(n) => Some(self.pages.remove(n)),
                None => self.build(&route, window, cx),
            };
            self.pages.splice(0..0, page);
            self.pages.truncate(KEPT);
            // What the rail leads to needs no way back.
            let rail = route == FAVOURITES || self.libraries(cx).iter().any(|library| library.route == route);
            let from = (!rail).then(|| self.name_of_the_page_before(cx));
            self.kept().into_iter().for_each(|kept| kept.page.in_front(from.clone(), cx));
        }
        self.fill_the_field(window, cx);
        // (The pages before the sign-in take the keys themselves.)
        if self.welcome.is_none() && matches!(self.stage, Stage::SignedIn(..)) {
            self.keys_to_the_page(window, cx);
            self.colour_of_the_page(window, cx);
        }
        if matches!(self.stage, Stage::SignedIn(..)) && *self.places.now() == SETTINGS {
            self.settings_page.update(cx, |page, cx| page.opened(cx));
        }
        cx.notify();
    }

    /// `inside`: with the ways to everywhere.
    fn title_bar(&self, inside: bool, p: Palette, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let account = match &self.stage {
            Stage::SignedIn(session, _) if inside => Some(self.account(session, p)),
            _ => None,
        };
        TitleBar::new().h(px(TITLE_BAR)).child(
            h_flex()
                .w_full()
                .min_w_0()
                .items_center()
                .gap_2()
                .child(
                    h_flex()
                        .flex_1()
                        .gap_2()
                        .items_center()
                        .font_family(DISPLAY_FONT)
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(logo(window))
                        .child("esseFiN"),
                )
                .when(account.is_some(), |bar| {
                    let search = Input::new(&self.search)
                        .appearance(false)
                        .cleanable(true)
                        .prefix(Icon::new(Lucide::Search).small().text_color(p.on_surface_variant));
                    let place = h_flex()
                        .id("search-field")
                        .occlude()
                        .w(px(440.))
                        .h(px(36.))
                        .px_3()
                        .rounded_full()
                        .bg(p.surface_container_high)
                        // (The field has the keys by now, and keeps them.)
                        .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| {
                            if this.search_page().is_none() {
                                this.lead_to_search("", window, cx);
                                this.search.update(cx, |field, cx| field.focus(window, cx));
                            }
                        }))
                        .capture_action(cx.listener(|this, _: &MoveDown, window, cx| {
                            if let Some(page) = this.search_page() {
                                page.update(cx, |page, cx| page.take_keys(window, cx));
                            }
                        }))
                        // Escape empties it, and leads back from there.
                        .on_key_down(cx.listener(|this, key: &KeyDownEvent, window, cx| {
                            if key.keystroke.key != "escape" {
                                return;
                            }
                            cx.stop_propagation();
                            match this.search_page() {
                                None => this.keys_to_the_page(window, cx),
                                Some(page) if page.read(cx).text().is_empty() => this.back(window, cx),
                                Some(page) => page.update(cx, |page, cx| page.typed("", false, cx)),
                            }
                        }))
                        .child(search)
                        .test_support();
                    bar.child(place)
                })
                .child(
                    // The padding is on what is inside: on the side itself it would make it wider
                    // than the other, and the search box would no longer be in the middle.
                    h_flex().flex_1().justify_end().children(account.map(|account| {
                        h_flex()
                            .gap_2()
                            .pr_2()
                            .items_center()
                            .children(self.update_sign(p, cx))
                            .children(self.together.as_ref().and_then(|together| together::button(together, p, cx)))
                            .child(
                                icon_button("settings", Lucide::Settings, tr("Settings"))
                                    .occlude()
                                    .selected(*self.places.now() == SETTINGS)
                                    .on_click(cx.listener(|this, _, window, cx| this.go(SETTINGS, window, cx))),
                            )
                            // Around the button, not on it: that would keep the clicks from its menu.
                            .child(div().occlude().child(account))
                    })),
                ),
        )
    }

    /// Who is signed in, and the way out.
    fn account(&self, session: &Session, p: Palette) -> impl IntoElement + use<> {
        const FACE: Pixels = px(32.);
        let user = session.user();
        let url = user.id.as_deref().and_then(|id| user_image_url(&session.client, id, user.primary_image_tag.as_deref()));
        let source = url.map(|url| Source { client: session.client.clone(), url, width: 96 });
        let name: SharedString = user.name.clone().unwrap_or_default().into();
        let server = tr_with("AccountServer", &[&session.server.name]);
        let sign_in = self.sign_in.clone();
        Button::new("account")
            .ghost()
            .rounded(ButtonRounded::Size(FACE))
            .tooltip(name.clone())
            .p_0()
            .size(FACE)
            .child(face(FACE, source.clone(), p))
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                let (change, out) = (sign_in.clone(), sign_in.clone());
                let who = {
                    let (name, server, source) = (name.clone(), server.clone(), source.clone());
                    PopupMenuItem::element(move |_, cx| who(name.clone(), server.clone(), source.clone(), cx.m3()))
                };
                menu.min_w(px(240.))
                    .max_w(px(320.))
                    .item(who.accessibility_label(format!("{name}, {server}")).disabled(true))
                    .separator()
                    .item(line(Lucide::Keyboard, "KeyboardShortcuts").action(Box::new(ShowShortcuts)))
                    .item(line(Lucide::Server, "ButtonChangeServer").on_click(move |_, _, _| change.show_servers()))
                    .item(line(Lucide::LogOut, "ButtonSignOut").on_click(move |_, _, _| out.sign_out()))
            })
    }

    /// Tab reaches the rail once, at the place one is at, and the arrows go on from there.
    fn rail(&self, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mut libraries = self.libraries(cx);
        let more = libraries.split_off(fitting(f32::from(window.viewport_size().height), libraries.len()));
        let home = Tab { name: tr("Home"), icon: Lucide::House, route: HOME };
        let favourites = Tab { name: tr("Favorites"), icon: Lucide::Heart, route: FAVOURITES };
        let tabs: Vec<_> = [home].into_iter().chain(libraries).chain([favourites]).collect();
        let now = self.places.now();
        let mut keys: Vec<_> = (0..tabs.len() + usize::from(!more.is_empty()))
            .map(|n| window.use_keyed_state(("tab-keys", n), cx, |_, cx| cx.focus_handle()).read(cx).clone())
            .collect();
        let focused = keys.iter().position(|keys| keys.is_focused(window));
        let here = tabs.iter().position(|tab| tab.route == *now).or_else(|| more.iter().any(|tab| tab.route == *now).then_some(tabs.len()));
        let stop = focused.or(here).unwrap_or(0);
        keys = keys.into_iter().enumerate().map(|(n, keys)| keys.tab_stop(n == stop)).collect();
        let ring = focused.filter(|_| window.last_input_was_keyboard());
        let more = (!more.is_empty()).then(|| self.more(more, &keys[tabs.len()], ring == Some(tabs.len()), p, cx));
        let tabs: Vec<_> = tabs
            .into_iter()
            .enumerate()
            .map(|(n, tab)| {
                let selected = here == Some(n);
                let route = tab.route;
                rail_tab(tab.name.clone(), tab.icon, selected, ring == Some(n), p)
                    .id(("tab", n))
                    .cursor_pointer()
                    .role(Role::Tab)
                    .aria_label(tab.name)
                    .aria_selected(selected)
                    .test_support()
                    .track_focus(&keys[n])
                    // A click leaves the keys where they are, as a letter typed there goes to a title.
                    .on_any_mouse_down(|_, window, _| window.prevent_default())
                    .on_click(cx.listener(move |this, _, window, cx| this.go(route.clone(), window, cx)))
            })
            .collect();
        v_flex()
            .id("rail")
            .role(Role::TabList)
            .aria_label(tr("HeaderNavigation"))
            .aria_orientation(Orientation::Vertical)
            .w(RAIL)
            .h_full()
            .flex_none()
            .items_center()
            .pt(px(RAIL_TOP))
            .gap(px(RAIL_GAP))
            .on_key_down(move |press, window, cx| {
                let Some(at) = keys.iter().position(|keys| keys.is_focused(window)) else { return };
                let to = match press.keystroke.key.as_str() {
                    _ if press.keystroke.modifiers.modified() => return,
                    "up" => (at + keys.len() - 1) % keys.len(),
                    "down" => (at + 1) % keys.len(),
                    "home" => 0,
                    "end" => keys.len() - 1,
                    _ => return,
                };
                cx.stop_propagation();
                keys[to].focus(window, cx);
            })
            .children(tabs)
            .children(more)
    }

    /// The libraries the rail has no room for.
    fn more(&self, libraries: Vec<Tab>, keys: &FocusHandle, ring: bool, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let selected = libraries.iter().any(|l| l.route == *self.places.now());
        let this = cx.weak_entity();
        let button = Button::new("more").ghost().p_0().h(px(RAIL_TAB)).w(RAIL).track_focus(keys).tab_stop(keys.tab_stop).focus_ring(false);
        let button = button.accessibility_label(tr("MoreLibraries")).aria_selected(selected);
        button.child(rail_tab(tr("MoreLibraries"), Lucide::Ellipsis, selected, ring, p)).dropdown_menu_with_anchor(
            // More is at the foot of the window: its menu goes up from there.
            Anchor::BottomLeft,
            move |menu, _, _| {
                libraries.iter().fold(menu.min_w(px(180.)).scrollable(libraries.len() > 12), |menu, l| {
                    let (this, route) = (this.clone(), l.route.clone());
                    menu.item(PopupMenuItem::new(l.name.clone()).icon(Icon::new(l.icon)).on_click(move |_, window, cx| {
                        _ = this.update(cx, |this, cx| this.go(route.clone(), window, cx));
                    }))
                })
            },
        )
    }

    fn page(&self, p: Palette, cx: &App) -> AnyElement {
        if let Some(welcome) = &self.welcome {
            return welcome.clone().into_any_element();
        }
        match &self.stage {
            Stage::Starting { long, .. } => self.start_page(*long).into_any_element(),
            Stage::Servers(page) => page.clone().into_any_element(),
            Stage::Login(page) => page.clone().into_any_element(),
            Stage::CannotConnect(server, kind) => cannot_connect(&self.sign_in, server, *kind, p).into_any_element(),
            Stage::SignedIn(_, home) if *self.places.now() == HOME => home.clone().into_any_element(),
            Stage::SignedIn(..) if *self.places.now() == SETTINGS => self.settings_page.clone().into_any_element(),
            Stage::SignedIn(..) => match self.kept() {
                Some(kept) => kept.view.clone().into_any_element(),
                None => self.place(p, cx).into_any_element(),
            },
        }
    }

    /// The button has its place from the first, so that nothing jumps when it comes.
    fn start_page(&self, long: bool) -> Div {
        let sign_in = self.sign_in.clone();
        let other = Button::new("other-server")
            .ghost()
            .rounded(ButtonRounded::Size(px(20.)))
            .label(tr("OtherServer"))
            .on_click(move |_, _, _| sign_in.show_servers());
        v_flex()
            .flex_1()
            .items_center()
            .justify_center()
            .gap_6()
            .child(Spinner::new().large())
            .child(div().h(px(40.)).when(long, |d| d.child(other)))
    }

    /// What a page is called. A library can be gone while it is shown.
    fn title(&self, of: &Route, cx: &App) -> SharedString {
        let library = self.libraries(cx).into_iter().find(|l| l.route == *of);
        library.map_or_else(|| tr(if *of == FAVOURITES { "Favorites" } else { "HeaderPageNotFound" }), |l| l.name)
    }

    /// A page that is not built yet.
    fn place(&self, p: Palette, cx: &App) -> impl IntoElement + use<> {
        let now = self.places.now();
        let icon = self.libraries(cx).into_iter().find(|l| l.route == *now).map_or(Lucide::Heart, |l| l.icon);
        let title = self.title(now, cx);
        v_flex()
            .flex_1()
            .min_h_0()
            .child(page_header(headline(title), "", p))
            .child(empty_state(icon, &tr("MessageNotBuiltYet"), "", p))
    }
}

/// A place the rail leads to.
struct Tab {
    name: SharedString,
    icon: Lucide,
    route: Route,
}

/// The picture of who is signed in, or a sign for one.
fn face(size: Pixels, source: Option<Source>, p: Palette) -> Div {
    div()
        .relative()
        .flex_none()
        .size(size)
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .overflow_hidden()
        .bg(p.secondary_container)
        .child(Icon::new(Lucide::UserRound).with_size(size / 2.).text_color(p.on_secondary_container))
        .children(source.map(|s| div().absolute().size_full().child(picture(Some(s), None).corners(size / 2.))))
}

/// The head of the account's menu: a person, and below, small, the server they are on.
fn who(name: SharedString, server: SharedString, source: Option<Source>, p: Palette) -> impl IntoElement {
    let text = |id: &'static str, text: SharedString| div().id(id).test_support().aria_label(text.clone()).w_full().truncate().child(text);
    h_flex()
        .w_full()
        .py(px(8.))
        .gap(px(12.))
        .child(face(px(40.), source, p).id("account-face").test_support())
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(text("account-user", name).text_size(px(17.)).line_height(px(24.)).font_family(DISPLAY_FONT).font_weight(FontWeight::MEDIUM).text_color(p.on_surface))
                .child(text("account-server", server).text_size(px(12.)).line_height(px(16.)).text_color(p.on_surface_variant)),
        )
}

/// Something to do in the account's menu.
fn line(icon: Lucide, key: &'static str) -> PopupMenuItem {
    let name = tr(key);
    let text = name.clone();
    let row = PopupMenuItem::element(move |_, cx| {
        let icon = Icon::new(icon).with_size(px(18.)).text_color(cx.m3().on_surface_variant);
        h_flex().w_full().h(px(36.)).gap(px(12.)).child(icon).child(text.clone())
    });
    row.accessibility_label(name)
}

/// `ring`: the keys are on it.
fn rail_tab(label: SharedString, icon: Lucide, selected: bool, ring: bool, p: Palette) -> Div {
    let fg = if selected { p.on_secondary_container } else { p.on_surface_variant };
    v_flex()
        .flex_none()
        .w_full()
        .h(px(RAIL_TAB))
        .items_center()
        .gap_1()
        .child(
            div()
                .w(px(56.))
                .h(px(32.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .when(selected, |d| d.bg(p.secondary_container))
                .when(!selected, |d| d.hover(|s| s.bg(p.hover())))
                .when(ring, |d| d.border_2().border_color(p.primary))
                .child(Icon::new(icon).with_size(px(22.)).text_color(fg)),
        )
        .child(
            div()
                .max_w(RAIL - px(8.))
                .truncate()
                .text_xs()
                .font_weight(if selected { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                .text_color(if selected { p.on_surface } else { p.on_surface_variant })
                .child(label),
        )
}

/// How many of the libraries the rail has room for in a window this high, beside Home, Favourites
/// and, when it is not all of them, More.
fn fitting(window: f32, libraries: usize) -> usize {
    let room = window - TITLE_BAR - FOOT - RAIL_TOP;
    let places = ((room + RAIL_GAP) / (RAIL_TAB + RAIL_GAP)).max(0.) as usize;
    if libraries + 2 <= places { libraries } else { places.saturating_sub(3) }
}

fn logo(window: &Window) -> impl IntoElement + use<> {
    div().id("mark").test_support().child(mark(px(24.), window))
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sheet = self.shortcuts.as_ref().map(|(sheet, _)| sheet.clone());
        // What is behind it may have taken the keys, as a film that ended.
        if let Some(focus) = sheet.as_ref().map(|sheet| sheet.focus_handle(cx)).filter(|focus| !focus.contains_focused(window, cx)) {
            focus.focus(window, cx);
        }
        div()
            .size_full()
            .on_action(cx.listener(|this, _: &ShowShortcuts, window, cx| this.show_shortcuts(window, cx)))
            .on_action(cx.listener(|this, _: &ToggleDebug, window, cx| this.toggle_debug(window, cx)))
            .on_action(cx.listener(|this, Media(command): &Media, window, cx| {
                if let Some(player) = &this.player {
                    player.update(cx, |player, cx| player.commanded(*command, window, cx));
                }
            }))
            .on_action(cx.listener(|this, _: &CloseWindow, window, cx| {
                if this.may_close(window, cx) {
                    window.remove_window();
                }
            }))
            .on_action(cx.listener(|this, _: &Quit, window, cx| {
                if this.may_close(window, cx) {
                    cx.quit();
                }
            }))
            .child(self.under_the_sheet(window, cx))
            // (Over the controls of a video.)
            .children(sheet.map(|sheet| deferred(div().absolute().inset_0().child(sheet)).with_priority(1)))
            .children(self.debug.clone().map(|debug| deferred(div().absolute().inset_0().child(debug)).with_priority(2)))
    }
}

impl Shell {
    fn under_the_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        // A colour scheme change fades in over a few frames.
        if material::animate(cx) {
            window.request_animation_frame();
        }
        Gallery::redrawn(cx);
        let p = cx.m3();
        if let Some(player) = self.watching(cx) {
            return self.stage_of_the_video(player, p, window, cx).into_any_element();
        }
        // Changes that are not saved cannot be left by the rail: there is none beside them.
        let mpv = self.configuring(cx);
        let alone = mpv.as_ref().is_some_and(|mpv| mpv.read(cx).is_open());
        let inside = matches!(self.stage, Stage::SignedIn(..)) && !alone && self.welcome.is_none();
        // Shortcuts need focus somewhere inside the window.
        if window.focused(cx).is_none() {
            self.keys_to_the_page(window, cx);
        }
        v_flex()
            .relative()
            .key_context("Shell")
            .track_focus(&self.focus)
            // What still coasts would carry away the card that the key leads to.
            .capture_key_down(cx.listener(|this, press: &KeyDownEvent, _, _| {
                if walk::leads(&press.keystroke) {
                    this.momentum.stop();
                }
            }))
            // (What has the keys on the home page while no card has them is this.)
            .on_key_down(cx.listener(|this, press: &KeyDownEvent, window, cx| match &this.stage {
                Stage::SignedIn(_, home) if this.welcome.is_none() && *this.places.now() == HOME => home.update(cx, |home, cx| walk::key(home, press, window, cx)),
                _ => {}
            }))
            .on_action(cx.listener(|this, _: &Escape, window, cx| this.escape(window, cx)))
            .on_action(cx.listener(|this, _: &GoBack, window, cx| this.back(window, cx)))
            .on_action(cx.listener(|this, _: &GoForward, window, cx| this.forward(window, cx)))
            .on_action(cx.listener(Self::find))
            .on_action(cx.listener(|this, _: &ToggleFullscreen, window, cx| this.stand.update(cx, |stand, _| stand.toggle(window))))
            .on_mouse_down(MouseButton::Navigate(NavigationDirection::Back), cx.listener(|this, _, window, cx| this.back(window, cx)))
            .on_mouse_down(MouseButton::Navigate(NavigationDirection::Forward), cx.listener(|this, _, window, cx| this.forward(window, cx)))
            .size_full()
            .bg(p.surface_container)
            .text_color(p.on_surface)
            // First, so that it sees scrolling before the lists do.
            .child(self.momentum.catcher())
            .child(self.title_bar(inside, p, window, cx))
            .child(
                h_flex().flex_1().min_h_0().pb(px(FOOT)).when(inside, |d| d.child(self.rail(p, window, cx))).child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .mr(px(SIDE))
                        .when(!inside, |d| d.ml(px(SIDE)))
                        .relative()
                        .rounded(PANEL_CORNER)
                        .bg(p.surface)
                        .overflow_hidden()
                        .when(!alone, |d| d.child(self.page(p, cx)))
                        .children(mpv.map(|mpv| div().when_else(alone, |d| d.relative().size_full(), |d| d.absolute().inset_0()).child(mpv)))
                        .child(corner_cover(false, PANEL_CORNER, p.surface_container))
                        .child(corner_cover(true, PANEL_CORNER, p.surface_container)),
                ),
            )
            .children(self.menus.clone())
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use essefin_engine::jellyfin::account::Saving;
    use essefin_engine::jellyfin::route::{DetailsTarget, LibraryKind, Route};
    use essefin_engine::jellyfin::sign_in::{QuickConnect, SignInState};
    use essefin_engine::jellyfin::tokens::{MemoryTokens, TokenStore as _};
    use essefin_engine::settings::app::{AppSettings, PlayerLeaving};
    use essefin_engine::settings::storage::Storage;
    use fake_server::{Answer, Fake, Rule, SERVER_ID};
    use gpui_kit::{Focusable as _, Role, TestAppContext, px};
    use gpui_kit::test::TestWindowExt as _;

    use gpui_kit::Decorations;
    use gpui_kit::component::TITLE_BAR_HEIGHT;

    use super::{Shell, Stage, fitting};
    use crate::pages::library::LibraryPage;
    use crate::trial::{self, Asking, Slow, Trial};

    /// The keychain or the server may take their time. Then there is a way out, but not at once:
    /// it would flash by at every start.
    #[gpui_kit::test]
    fn a_start_that_takes_long_can_be_left(cx: &mut TestAppContext) {
        let fake = trial::server();
        let mut t = trial::open(trial::again(&fake).0, Arc::new(Asking), cx);
        assert!(t.cx.update(|window, _| window.try_find("other-server").is_none()));
        t.cx.executor().advance_clock(Duration::from_secs(4));
        t.until("the way out", |cx| cx.update(|window, _| window.try_find("other-server").is_some()));
        t.cx.update(|window, cx| window.click("other-server", cx));
        t.until("the servers", |cx| cx.update(|window, _| window.try_find("connect").is_some()));
    }

    #[gpui_kit::test]
    fn back_leaves_a_start_too(cx: &mut TestAppContext) {
        let fake = trial::server();
        let mut t = trial::open(trial::again(&fake).0, Arc::new(Asking), cx);
        t.cx.update(|window, cx| window.press("escape", cx));
        let shell = t.page.clone();
        t.until("the servers", |cx| shell.read_with(cx, |shell, _| matches!(shell.stage, Stage::Servers(_))));
    }

    /// A server that says nothing must not keep the list of servers.
    #[gpui_kit::test]
    fn back_ends_waiting_for_a_chosen_server(cx: &mut TestAppContext) {
        let fake = trial::server();
        fake.rule(Rule { path: "/System/Info/Public".into(), answer: Answer::Never, ..Default::default() });
        let mut t = trial::open(trial::again(&fake).0, Arc::new(Asking), cx);
        let shell = t.page.clone();
        shell.update(t.cx, |shell, _| shell.sign_in.choose_server(SERVER_ID));
        let busy = |shell: &super::Shell, cx: &gpui_kit::App| matches!(&shell.stage, Stage::Servers(page) if page.read(cx).busy());
        t.until("the server to be asked", |cx| shell.read_with(cx, busy));
        t.cx.update(|window, cx| window.press("escape", cx));
        t.until("the end of it", |cx| shell.read_with(cx, |shell, cx| !busy(shell, cx)));
    }

    /// The field somebody signed in with is gone, and the keys must not go with it.
    #[gpui_kit::test]
    fn shortcuts_work_right_after_signing_in(cx: &mut TestAppContext) {
        let fake = trial::server();
        let mut t = trial::open(Storage::in_memory(), Arc::new(MemoryTokens::default()), cx);
        t.until("the servers", |cx| cx.update(|window, _| window.try_find("connect").is_some()));
        t.cx.simulate_input(&fake.addr.to_string());
        t.cx.simulate_keystrokes("enter");
        t.until("the sign-in page", |cx| cx.update(|window, _| window.try_find("typing").is_some()));
        t.cx.update(|window, cx| window.click("typing", cx));
        t.cx.run_until_parked();
        t.cx.simulate_input("demo");
        t.cx.simulate_keystrokes("enter");
        let shell = t.page.clone();
        t.until("home", |cx| shell.read_with(cx, |shell, _| matches!(shell.stage, Stage::SignedIn(..))));
        t.cx.simulate_keystrokes("f1");
        t.until("the shortcuts", |cx| cx.update(|window, _| window.try_find("shortcuts").is_some()));
    }

    /// A page can be left while a field of it has the keys.
    #[gpui_kit::test]
    fn shortcuts_work_after_going_back(cx: &mut TestAppContext) {
        let fake = trial::server();
        let (storage, tokens) = trial::again(&fake);
        let mut t = trial::open(storage, tokens, cx);
        t.until("the settings button", |cx| cx.update(|window, _| window.try_find("settings").is_some()));
        t.cx.update(|window, cx| window.click("settings", cx));
        t.until("the settings", |cx| cx.update(|window, _| window.try_find("settings-search").is_some()));
        t.cx.update(|window, cx| window.click("settings-search", cx));
        t.cx.simulate_input("x");
        t.cx.simulate_keystrokes("alt-left");
        t.cx.run_until_parked();
        assert!(t.cx.update(|window, _| window.try_find("settings-search").is_none()));
        t.cx.simulate_keystrokes("f1");
        t.until("the shortcuts", |cx| cx.update(|window, _| window.try_find("shortcuts").is_some()));
    }

    /// What a slow server says late stands under the fields, which stay with what is typed.
    #[gpui_kit::test]
    fn the_fields_stay_when_the_rest_comes_late(cx: &mut TestAppContext) {
        let fake = trial::server();
        for path in ["/Users/Public", "/QuickConnect/Enabled", "/Branding/Configuration"] {
            fake.rule(Rule { path: path.into(), delay: Duration::from_millis(2500), ..Default::default() });
        }
        let (storage, tokens) = trial::again(&fake);
        tokens.remove(SERVER_ID);
        let mut t = trial::open(storage, tokens, cx);
        let place = |cx: &mut gpui_kit::VisualTestContext| cx.update(|window, _| window.try_find("sign-in-user").map(|field| field.bounds()));
        for size in [gpui_kit::size(px(1280.), px(720.)), gpui_kit::size(px(960.), px(600.))] {
            t.cx.simulate_resize(size);
            t.until("the fields", |cx| place(cx).is_some());
        }
        let before = place(t.cx);
        assert!(t.cx.update(|window, _| window.try_find("typing").is_none()), "the users are late");
        t.cx.simulate_input("de");
        t.until("the rest", |cx| cx.update(|window, _| window.try_find("typing").is_some() && window.try_find("quick-connect").is_some()));
        t.until("the server's text", |cx| cx.update(|window, _| window.try_find("disclaimer").is_some()));
        assert_eq!(place(t.cx), before);
        // In another window it is in the middle anew.
        t.cx.simulate_resize(gpui_kit::size(px(1280.), px(900.)));
        t.cx.run_until_parked();
        assert!(place(t.cx) != before);
        t.cx.simulate_input("mo");
        t.cx.simulate_keystrokes("enter");
        let shell = t.page.clone();
        t.until("home", |cx| shell.read_with(cx, |shell, _| matches!(shell.stage, Stage::SignedIn(..))));
        assert!(fake.seen().iter().any(|r| r.path == "/Users/AuthenticateByName" && r.body.contains("\"demo\"")));
    }

    /// Many servers do not tell who has an account.
    #[gpui_kit::test]
    fn without_users_to_choose_from_the_name_can_be_typed_at_once(cx: &mut TestAppContext) {
        let fake = trial::server();
        fake.rule(Rule { path: "/Users/Public".into(), answer: Answer::Json("[]".parse().unwrap()), ..Default::default() });
        let (storage, tokens) = trial::again(&fake);
        tokens.remove(SERVER_ID);
        let mut t = trial::open(storage, tokens, cx);
        let shell = t.page.clone();
        t.until("the fields", |cx| shell.read_with(cx, |shell, _| matches!(&*shell.sign_in.watch().borrow(), SignInState::Login { busy: false, .. })));
        t.cx.simulate_input("demo");
        // (This one has no password.)
        t.cx.update(|window, cx| window.press("enter", cx));
        t.until("home", |cx| shell.read_with(cx, |shell, _| matches!(shell.stage, Stage::SignedIn(..))));
    }

    #[gpui_kit::test]
    fn the_icon_is_in_the_title_bar_and_on_the_first_pages(cx: &mut TestAppContext) {
        let fake = trial::server();
        let (storage, tokens) = trial::again(&fake);
        tokens.remove(SERVER_ID);
        let mut t = trial::open(storage, tokens, cx);
        let there = |cx: &mut gpui_kit::VisualTestContext, id: &'static str| cx.update(|window, _| window.try_find(id).is_some());
        t.until("the users", |cx| there(cx, "typing"));
        assert!(there(t.cx, "mark") && there(t.cx, "large-mark"));
        t.cx.update(|window, cx| window.click("other-server", cx));
        t.until("the servers", |cx| there(cx, "connect"));
        assert!(there(t.cx, "large-mark"));
    }

    /// The tick stands beside the password, but it is about any way in.
    #[gpui_kit::test]
    fn quick_connect_without_the_tick_keeps_no_token(cx: &mut TestAppContext) {
        let fake = trial::server();
        let (storage, tokens) = trial::again(&fake);
        tokens.remove(SERVER_ID);
        let mut t = trial::open(storage, tokens.clone(), cx);
        for button in ["typing", "remember", "quick-connect"] {
            t.until(button, |cx| cx.update(|window, _| window.try_find(button).is_some()));
            t.cx.update(|window, cx| window.click(button, cx));
        }
        let shell = t.page.clone();
        let code = |shell: &super::Shell| match &*shell.sign_in.watch().borrow() {
            SignInState::Login { quick_connect: QuickConnect::Waiting { code }, .. } => Some(code.clone()),
            _ => None,
        };
        t.until("the code", |cx| shell.read_with(cx, |shell, _| code(shell).is_some()));
        assert!(fake.approve_quick_connect(&shell.read_with(t.cx, |shell, _| code(shell).unwrap())));
        t.until("home", |cx| shell.read_with(cx, |shell, _| matches!(shell.stage, Stage::SignedIn(..))));
        shell.read_with(t.cx, |shell, _| assert!(shell.sign_in.finish(Duration::from_secs(5))));
        assert_eq!(tokens.get(SERVER_ID), None);
    }

    #[gpui_kit::test]
    fn a_sign_in_that_is_taken_back_leads_to_the_sign_in_page(cx: &mut TestAppContext) {
        let fake = trial::server();
        let (storage, tokens) = trial::again(&fake);
        let mut t = trial::open(storage, tokens, cx);
        let shell = t.page.clone();
        t.until("the libraries", |cx| shell.read_with(cx, |shell, cx| !shell.libraries(cx).is_empty()));
        fake.revoke_tokens();
        let session = shell.read_with(t.cx, |shell, _| match &shell.stage {
            Stage::SignedIn(session, _) => session.clone(),
            _ => unreachable!(),
        });
        assert!(essefin_engine::runtime::handle().block_on(session.client.get_current_user()).is_err());
        t.until("the sign-in page", |cx| shell.read_with(cx, |shell, _| matches!(shell.stage, Stage::Login(_))));
    }

    /// The keychain may be slow, and the program may be closed at once.
    #[gpui_kit::test]
    fn what_the_keychain_is_to_keep_is_kept_before_the_end(cx: &mut TestAppContext) {
        let fake = trial::server();
        let (storage, tokens) = trial::again(&fake);
        let slow = Arc::new(Slow(tokens.clone()));
        let mut t = trial::open(storage, slow, cx);
        let shell = t.page.clone();
        t.until("home", |cx| shell.read_with(cx, |shell, _| matches!(shell.stage, Stage::SignedIn(..))));
        shell.read_with(t.cx, |shell, _| shell.sign_in.sign_out());
        assert!(tokens.get(SERVER_ID).is_some());
        t.quit();
        assert_eq!(tokens.get(SERVER_ID), None);
    }

    /// What the home page has is there at the next start, unless the user signs out.
    #[gpui_kit::test]
    fn the_home_page_is_kept_until_somebody_signs_out(cx: &mut TestAppContext) {
        let fake = trial::server();
        let (storage, tokens) = trial::again(&fake);
        let mut t = trial::open(storage, tokens, cx);
        let shell = t.page.clone();
        let folder = shell.read_with(t.cx, |shell, _| shell.home_folder());
        let kept = || std::fs::read_dir(&folder).map_or(0, |d| d.count());
        t.until("the copy", |_| kept() == 1);
        shell.read_with(t.cx, |shell, _| shell.sign_in.sign_out());
        t.until("none", |_| kept() == 0);
    }

    /// The libraries of the rail lead somewhere, and what a page is called is what was clicked.
    #[gpui_kit::test]
    fn a_library_that_is_gone_is_not_called_favourites(cx: &mut TestAppContext) {
        let fake = trial::server();
        let (storage, tokens) = trial::again(&fake);
        let mut t = trial::open(storage, tokens, cx);
        let shell = t.page.clone();
        t.until("the libraries", |cx| shell.read_with(cx, |shell, cx| !shell.libraries(cx).is_empty()));
        shell.update(t.cx, |shell, cx| {
            let library = shell.libraries(cx)[0].route.clone();
            assert_eq!(shell.title(&library, cx).as_ref(), "Movies");
            assert_eq!(shell.title(&super::FAVOURITES, cx).as_ref(), "Favorites");
            let gone = super::Route::NotFound("gone".into());
            assert_eq!(shell.title(&gone, cx).as_ref(), "Page not found");
        });
    }

    #[test]
    fn the_rail_shows_the_libraries_it_has_room_for() {
        // 800 high: 736 under the title bar, ten tabs of 55 with 16 between them.
        assert_eq!(fitting(800., 3), 3);
        assert_eq!(fitting(800., 8), 8);
        // One more, and one of the places is for More.
        assert_eq!(fitting(800., 9), 7);
        assert_eq!(fitting(600., 9), 4);
        assert_eq!(fitting(600., 5), 5);
        assert_eq!(fitting(100., 5), 0);
    }

    /// It stands over everything and keeps the pointer; the keys go where they went.
    #[gpui_kit::test]
    fn developers_see_what_is_going_on(cx: &mut TestAppContext) {
        let fake = trial::server();
        trial::begun(&fake, trial::film(&fake, 1, 60), 10);
        let (storage, tokens) = trial::again(&fake);
        let mut t = trial::open(storage, tokens, cx);
        let label = |cx: &mut gpui_kit::VisualTestContext, id: &'static str| {
            cx.update(|window, _| window.try_find(id).and_then(|e| e.label().map(str::to_owned))).unwrap_or_default()
        };
        t.until("the large button", |cx| cx.update(|window, _| window.try_find("banner-play").is_some()));
        t.cx.simulate_keystrokes("ctrl-shift-d");
        t.until("the program", |cx| label(cx, "debug-left").starts_with("esseFiN\n  Version:"));
        assert_eq!(label(t.cx, "debug-right"), "");
        let play = t.cx.update(|window, _| window.find("banner-play").bounds().center());
        t.cx.simulate_click(play, gpui_kit::Modifiers::default());
        t.cx.run_until_parked();
        assert!(!t.page.read_with(t.cx, |shell, cx| shell.watching(cx).is_some()));
        t.cx.simulate_keystrokes("ctrl-shift-d");
        assert!(t.cx.update(|window, _| window.try_find("debug").is_none()));
        // Over a film it says what mpv does, and it goes on with that.
        t.cx.update(|window, cx| window.click("banner-play", cx));
        t.until("the player", |cx| cx.update(|window, _| window.try_find("play").is_some()));
        t.cx.simulate_keystrokes("ctrl-shift-d");
        t.until("the film", |cx| {
            cx.executor().advance_clock(Duration::from_secs(1));
            label(cx, "debug-right").contains("Codec: ")
        });
        t.cx.simulate_keystrokes("escape");
        t.until("home", |cx| cx.update(|window, _| window.try_find("banner-play").is_some()));
        assert!(t.cx.update(|window, _| window.try_find("debug").is_some()));
        // Before anybody signed in there is no player, and still something to be read.
        t.page.read_with(t.cx, |shell, _| shell.sign_in.sign_out());
        t.until("the program alone", |cx| {
            cx.executor().advance_clock(Duration::from_secs(1));
            label(cx, "debug-left").starts_with("esseFiN") && !label(cx, "debug-left").contains("Server URL: http")
        });
    }

    /// A film starts from the home page, has the window to itself, and leads back to it.
    #[gpui_kit::test]
    fn play_on_the_home_page_plays(cx: &mut TestAppContext) {
        let fake = trial::server();
        trial::begun(&fake, trial::film(&fake, 1, 60), 10);
        let (storage, tokens) = trial::again(&fake);
        let mut t = trial::open(storage, tokens, cx);
        let shell = t.page.clone();
        t.until("the large button", |cx| cx.update(|window, _| window.try_find("banner-play").is_some()));
        t.cx.update(|window, cx| window.click("banner-play", cx));
        t.until("the player", |cx| cx.update(|window, _| window.try_find("play").is_some() && window.try_find("banner-play").is_none()));
        // The desktop frames the window: nothing is over the video.
        let bar = |cx: &mut gpui_kit::VisualTestContext| cx.update(|window, _| (window.try_find("title-bar").is_some(), window.find("go-back").bounds().top()));
        let (there, top) = bar(t.cx);
        assert!(!there && top < TITLE_BAR_HEIGHT, "{top:?}");
        // Where the program draws the buttons of its window, the controls are under them.
        let window = t.cx.update(|window, _| window.window_handle());
        t.cx.simulate_window_decorations_change(window, Decorations::Client { tiling: Default::default() });
        t.until("the bar", |cx| bar(cx).0);
        let (_, top) = bar(t.cx);
        assert!(top >= TITLE_BAR_HEIGHT, "{top:?}");
        t.cx.simulate_keystrokes("escape");
        t.until("home", |cx| cx.update(|window, _| window.try_find("banner-play").is_some()));
        // And its keys work again.
        t.cx.update(|window, cx| window.click("settings", cx));
        t.cx.simulate_keystrokes("escape");
        t.until("home once more", |cx| shell.read_with(cx, |shell, _| *shell.places.now() == crate::places::HOME));
    }

    /// The server took its time over what was clicked first. Something else plays by then, and goes on.
    #[gpui_kit::test]
    fn what_was_clicked_last_plays(cx: &mut TestAppContext) {
        let fake = trial::server();
        fake.many(40);
        trial::begun(&fake, trial::film(&fake, 1, 60), 10);
        let (storage, tokens) = trial::again(&fake);
        let mut t = trial::open(storage, tokens, cx);
        let shell = t.page.clone();
        let there = |cx: &mut gpui_kit::VisualTestContext, id: &'static str| cx.update(|window, _| window.try_find(id).is_some());
        t.until("the large button", |cx| there(cx, "banner-play"));
        let films = Route::Library { kind: LibraryKind::Movies, parent_id: Some(format!("{:032x}", 15)), collection_type: None, tab: Some(0) };
        shell.update_in(t.cx, |shell, window, cx| shell.go(films, window, cx));
        t.until("the films", |cx| cx.update(|window, _| window.try_find(("card", 0usize)).is_some()));
        fake.rule(Rule { path: "/Items?limit=300".into(), delay: Duration::from_secs(3), ..Default::default() });
        t.cx.update(|window, cx| window.click("play-all", cx));
        t.until("the question what to play", |_| fake.seen().iter().any(|r| r.path == "/Items" && r.query.contains("limit=300")));
        t.cx.simulate_keystrokes("alt-left");
        t.until("home", |cx| there(cx, "banner-play"));
        t.cx.update(|window, cx| window.click("banner-play", cx));
        let playing = |cx: &gpui_kit::VisualTestContext| {
            let player = shell.read_with(cx, |shell, cx| shell.player.as_ref().unwrap().read(cx).engine());
            let state = player.watch().borrow().clone();
            state.playing.and_then(|playing| playing.item.name.clone())
        };
        t.until("the film", |cx| playing(cx).as_deref() == Some("Film 1"));
        let end = std::time::Instant::now() + Duration::from_millis(3400);
        t.until("the late answer", |cx| {
            assert_eq!(playing(cx).as_deref(), Some("Film 1"));
            std::time::Instant::now() > end
        });
    }

    /// The engine still waited for what was clicked first, and the page asks about the next: the first
    /// one does not open the player before it.
    #[gpui_kit::test]
    fn what_was_clicked_first_does_not_come_in_between(cx: &mut TestAppContext) {
        let fake = trial::server();
        fake.many(40);
        let (storage, tokens) = trial::again(&fake);
        let mut t = trial::open(storage, tokens, cx);
        let shell = t.page.clone();
        t.until("the libraries", |cx| shell.read_with(cx, |shell, cx| shell.libraries(cx).len() > 1));
        shell.update_in(t.cx, |shell, window, cx| {
            let shows = shell.libraries(cx)[1].route.clone();
            shell.go(shows, window, cx);
        });
        let card = ("card", 0usize);
        t.until("the shows", |cx| cx.update(|window, _| window.try_find(card).is_some()));
        fake.rule(Rule { path: "/Shows/".into(), delay: Duration::from_secs(2), ..Default::default() });
        fake.rule(Rule { path: "/Items?limit=300".into(), delay: Duration::from_secs(4), ..Default::default() });
        t.cx.update(|window, cx| window.hover(card, cx));
        t.cx.update(|window, cx| window.within(card).click("play-card", cx));
        t.until("the question which episode", |_| fake.seen().iter().any(|r| r.path.starts_with("/Shows/")));
        let films = Route::Library { kind: LibraryKind::Movies, parent_id: Some(format!("{:032x}", 15)), collection_type: None, tab: Some(0) };
        shell.update_in(t.cx, |shell, window, cx| shell.go(films, window, cx));
        t.until("the films", |cx| cx.update(|window, _| window.try_find("play-all").is_some() && window.try_find(card).is_some()));
        t.cx.update(|window, cx| window.click("play-all", cx));
        let player = shell.read_with(t.cx, |shell, cx| shell.player.as_ref().unwrap().read(cx).engine());
        t.until("the films play", |_| {
            let now = player.watch().borrow().clone();
            let Some(playing) = now.playing else { return false };
            assert_eq!(playing.item.r#type, Some(essefin_engine::api::models::BaseItemKind::Movie));
            true
        });
    }

    /// The server is asked which episode of a series comes next. A quick answer would only flicker.
    #[gpui_kit::test]
    fn a_card_says_that_its_start_takes_long(cx: &mut TestAppContext) {
        let fake = trial::server();
        let (storage, tokens) = trial::again(&fake);
        let mut t = trial::open(storage, tokens, cx);
        let shell = t.page.clone();
        t.until("the libraries", |cx| shell.read_with(cx, |shell, cx| shell.libraries(cx).len() > 1));
        shell.update_in(t.cx, |shell, window, cx| {
            let shows = shell.libraries(cx)[1].route.clone();
            shell.go(shows, window, cx);
        });
        let card = |n: usize| ("card", n);
        t.until("the shows", |cx| cx.update(|window, _| window.try_find(card(1)).is_some()));
        let places = |cx: &mut gpui_kit::VisualTestContext| cx.update(|window, _| [0, 1].map(|n| window.find(card(n)).bounds()));
        let signs = |cx: &mut gpui_kit::VisualTestContext| {
            cx.update(|window, _| [0, 1].map(|n| window.try_find(card(n)).is_some() && window.within(card(n)).try_find("waits").is_some()))
        };
        let before = places(t.cx);
        fake.rule(Rule { path: "/Shows/".into(), delay: Duration::from_millis(900), ..Default::default() });
        t.cx.update(|window, cx| window.hover(card(0), cx));
        t.cx.update(|window, cx| window.within(card(0)).click("play-card", cx));
        let clicked = std::time::Instant::now();
        t.cx.run_until_parked();
        assert_eq!(signs(t.cx), [false; 2]);
        t.until("the sign", |cx| signs(cx) == [true, false]);
        assert!(clicked.elapsed() >= Duration::from_millis(290));
        assert_eq!(places(t.cx), before);
        t.until("the player", |cx| shell.read_with(cx, |shell, cx| shell.watching(cx).is_some()));
        t.cx.simulate_keystrokes("escape");
        t.until("the shows again", |cx| cx.update(|window, _| window.try_find(card(0)).is_some()));
        assert_eq!(signs(t.cx), [false; 2]);
    }

    fn heard(fake: &Fake, path: &str) -> bool {
        fake.seen().iter().any(|r| r.path == path)
    }

    /// The program, with a film in it.
    fn watching<'a>(fake: &Fake, cx: &'a mut TestAppContext) -> Trial<'a, Shell> {
        trial::begun(fake, trial::film(fake, 1, 60), 10);
        let (storage, tokens) = trial::again(fake);
        let mut t = trial::open(storage, tokens, cx);
        t.until("the large button", |cx| cx.update(|window, _| window.try_find("banner-play").is_some()));
        t.cx.update(|window, cx| window.click("banner-play", cx));
        t.until("the film", |_| heard(fake, "/Sessions/Playing"));
        t
    }

    /// The program ends over a film: the server keeps the place all the same.
    #[gpui_kit::test]
    fn the_end_of_the_program_says_where_the_film_was(cx: &mut TestAppContext) {
        let fake = trial::server();
        watching(&fake, cx).quit();
        assert!(heard(&fake, "/Sessions/Playing/Stopped"));
    }

    /// So it does when the system wants it to end: somebody logs out.
    #[gpui_kit::test]
    fn told_to_end_it_says_where_the_film_was(cx: &mut TestAppContext) {
        let fake = trial::server();
        let t = watching(&fake, cx);
        t.cx.update(|_, cx| {
            let asked = cx.background_executor().timer(Duration::from_secs(5));
            super::end_when(asked, |cx| cx.shutdown(), cx);
        });
        t.cx.run_until_parked();
        assert!(!heard(&fake, "/Sessions/Playing/Stopped"));
        t.cx.executor().advance_clock(Duration::from_secs(5));
        t.cx.run_until_parked();
        assert!(heard(&fake, "/Sessions/Playing/Stopped"));
    }

    /// It says how far it is, and waits: something may be playing.
    #[gpui_kit::test]
    fn a_newer_version_waits_until_somebody_wants_it(cx: &mut TestAppContext) {
        let fake = trial::server();
        trial::begun(&fake, trial::film(&fake, 1, 60), 10);
        let (storage, tokens) = trial::again(&fake);
        let github = trial::server();
        let updates = trial::updates(Some(&github));
        let exe = updates.exe().unwrap().to_owned();
        let old = std::fs::read(&exe).unwrap();
        let mut t = trial::open_with(storage, tokens, updates.clone(), cx);
        let there = |cx: &mut gpui_kit::VisualTestContext, id: &'static str| cx.update(|window, _| window.try_find(id).is_some());
        t.until("the large button", |cx| there(cx, "banner-play"));
        assert!(!there(t.cx, "update-progress"));
        updates.look();
        t.until("the download", |cx| there(cx, "update-progress"));
        let says = t.cx.update(|window, _| window.find("update-progress").label().map(str::to_owned));
        // (On a busy machine some of it is there before anybody looks.)
        assert!(says.as_deref().is_some_and(|says| says.starts_with("Downloading esseFiN 9.0.0: ") && says.ends_with(" of 5 MB")), "{says:?}");
        // A film goes on over it.
        t.cx.update(|window, cx| window.click("banner-play", cx));
        t.until("the film", |_| fake.seen().iter().any(|r| r.path == "/Sessions/Playing"));
        t.until("the end of the download", |_| updates.state().percent().is_none());
        t.cx.run_until_parked();
        assert!(there(t.cx, "play") && !there(t.cx, "update-restart"));
        assert_eq!(std::fs::read(&exe).unwrap(), old);
        t.cx.simulate_keystrokes("escape");
        t.until("the button", |cx| there(cx, "update-restart"));
        assert!(!fake.seen().is_empty() && std::fs::read(&exe).unwrap() == old, "nobody asked for it yet");
        let started = exe.with_file_name("started");
        t.cx.update(|window, cx| window.click("update-restart", cx));
        t.cx.run_until_parked();
        assert_ne!(std::fs::read(&exe).unwrap(), old);
        assert!(!started.exists(), "this one ends first");
        t.quit();
        let end = std::time::Instant::now() + Duration::from_secs(5);
        while !started.exists() {
            assert!(std::time::Instant::now() < end, "waited for the new version");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// However the window is closed.
    #[gpui_kit::test]
    fn what_is_not_saved_is_asked_about_before_the_window_closes(cx: &mut TestAppContext) {
        let fake = trial::server();
        let (storage, tokens) = trial::again(&fake);
        let mut t = trial::open(storage, tokens, cx);
        t.until("home", |cx| cx.update(|window, _| window.try_find("settings").is_some()));
        t.cx.update(|window, cx| window.click("settings", cx));
        t.cx.run_until_parked();
        t.cx.update(|window, cx| window.click(("settings-tab", 8usize), cx));
        t.cx.run_until_parked();
        t.cx.update(|window, cx| window.click("settings-mpv-options", cx));
        t.until("the page", |cx| cx.update(|window, _| window.try_find("mpv").is_some()));
        let config = t.page.read_with(t.cx, |shell, cx| shell.mpv.as_ref().unwrap().read(cx).config().clone());
        t.cx.simulate_keystrokes("/");
        t.cx.simulate_input("contrast");
        t.until("the option", |cx| cx.update(|window, _| window.try_find("mpv-set:option contrast").is_some()));
        t.cx.update(|window, cx| window.click("mpv-set:option contrast", cx));
        t.cx.simulate_input("5");
        t.until("the change", |_| config.watch().borrow().dirty);
        type Way = fn(&mut gpui_kit::VisualTestContext);
        let ways: [Way; 3] = [|cx| cx.simulate_keystrokes("ctrl-w"), |cx| cx.simulate_keystrokes("ctrl-q"), |cx| assert!(!cx.simulate_close())];
        for way in ways {
            way(t.cx);
            t.until("the question", |cx| cx.update(|window, _| window.try_find("mpv-question").is_some()));
            t.cx.simulate_keystrokes("escape");
            t.until("no question", |cx| cx.update(|window, _| window.try_find("mpv-question").is_none()));
        }
        assert!(config.watch().borrow().dirty);
        config.revert();
        t.until("nothing to save", |_| !config.watch().borrow().dirty);
        assert!(t.cx.simulate_close());
    }

    /// Also while a page is in front, with the film in its small window or none.
    #[gpui_kit::test]
    fn media_keys_command_the_player(cx: &mut TestAppContext) {
        let fake = trial::server();
        trial::begun(&fake, trial::film(&fake, 1, 60), 10);
        let (storage, tokens) = trial::again(&fake);
        let mut t = trial::open(storage, tokens, cx);
        t.until("the large button", |cx| cx.update(|window, _| window.try_find("banner-play").is_some()));
        // (Nothing plays yet, and nothing happens.)
        t.cx.simulate_keystrokes("xf86audioplay xf86audiostop");
        t.cx.update(|window, cx| window.click("banner-play", cx));
        let player = t.page.read_with(t.cx, |shell, _| shell.player().unwrap());
        let plays = |t: &mut Trial<super::Shell>, so: bool| t.until("the film", |cx| player.read_with(cx, |p, _| p.plays() == so));
        plays(&mut t, true);
        for (key, so) in [("xf86audiopause", false), ("xf86audioplay", true), ("xf86audioplay", false), ("xf86audioplay", true)] {
            t.cx.simulate_keystrokes(key);
            plays(&mut t, so);
        }
        t.cx.simulate_keystrokes("xf86audiostop");
        t.until("home", |cx| cx.update(|window, _| window.try_find("banner-play").is_some()));
    }

    /// Escape on a click whose film is not there yet: it does not come, and the page stays. The next
    /// Escape leads back. The same beside a film in the small window.
    #[gpui_kit::test]
    fn escape_takes_back_what_is_not_there_yet(cx: &mut TestAppContext) {
        let fake = trial::server();
        let (storage, tokens) = trial::again(&fake);
        let mut t = trial::open(storage, tokens, cx);
        let shell = t.page.clone();
        t.until("the libraries", |cx| shell.read_with(cx, |shell, cx| !shell.libraries(cx).is_empty()));
        let player = shell.read_with(t.cx, |shell, _| shell.player().unwrap());
        for small in [false, true] {
            if small {
                let film = trial::film(&fake, 1, 60);
                shell.update_in(t.cx, |shell, window, cx| shell.play(film.into(), window, cx));
                t.until("the film", |cx| player.read_with(cx, |p, _| p.plays() && p.open()));
                t.cx.simulate_keystrokes("p");
                t.until("the page", |cx| player.read_with(cx, |p, _| !p.open()));
            }
            let library = shell.read_with(t.cx, |shell, cx| shell.libraries(cx)[0].route.clone());
            shell.update_in(t.cx, |shell, window, cx| shell.go(library.clone(), window, cx));
            let card = ("card", 0usize);
            t.until("the films", |cx| cx.update(|window, _| window.try_find(card).is_some()));
            let asked = |fake: &Fake| fake.seen().iter().filter(|r| r.query.contains("limit=300")).count();
            fake.rule(Rule { path: "/Items?limit=300".into(), delay: Duration::from_millis(700), ..Default::default() });
            let before = asked(&fake);
            t.cx.update(|window, cx| window.click("play-all", cx));
            t.until("the question", |_| asked(&fake) > before);
            t.cx.simulate_keystrokes("escape");
            std::thread::sleep(Duration::from_millis(1000));
            t.cx.executor().advance_clock(Duration::from_secs(1));
            t.cx.run_until_parked();
            assert!(shell.read_with(t.cx, |shell, _| *shell.places.now() == library), "small: {small}");
            assert_eq!(player.read_with(t.cx, |p, _| (p.open(), p.plays())), (false, small));
            t.cx.simulate_keystrokes("escape");
            t.until("home", |cx| shell.read_with(cx, |shell, _| *shell.places.now() == super::HOME));
        }
    }

    /// The page it was started from is there again as it was, and nothing plays on for nobody.
    #[gpui_kit::test]
    fn a_film_that_is_left_small_has_its_page_beside_it(cx: &mut TestAppContext) {
        let fake = trial::server();
        fake.many(500);
        let (storage, tokens) = trial::again(&fake);
        AppSettings::new(storage.clone()).set_player_leaving(PlayerLeaving::Small);
        let mut t = trial::open(storage, tokens, cx);
        let library = at_film(&mut t, 200);
        let shell = t.page.clone();
        let film = trial::film(&fake, 1, 60);
        shell.update_in(t.cx, |shell, window, cx| shell.play(film.into(), window, cx));
        let player = shell.read_with(t.cx, |shell, _| shell.player().unwrap());
        t.until("the film", |cx| player.read_with(cx, |p, _| p.plays() && p.open()));
        t.cx.simulate_keystrokes("escape");
        t.until("the page", |cx| player.read_with(cx, |p, _| !p.open()) && shown(cx, 200));
        assert!(player.read_with(t.cx, |p, _| p.plays()));
        assert_eq!(shell.read_with(t.cx, |shell, _| shell.kept().map(|kept| kept.view.entity_id())), Some(library.entity_id()));
        let windows = |cx: &mut gpui_kit::VisualTestContext| cx.update(|_, cx| cx.windows().len());
        assert_eq!(windows(t.cx), 2);
        shell.read_with(t.cx, |shell, _| shell.sign_in.sign_out());
        t.until("one window", |cx| windows(cx) == 1);
    }

    /// One note, however often it fails, and a button that tries once more.
    #[gpui_kit::test]
    fn what_could_not_be_saved_is_said(cx: &mut TestAppContext) {
        let fake = trial::server();
        let (storage, tokens) = trial::again(&fake);
        let mut t = trial::open(storage, tokens, cx);
        t.until("home", |cx| cx.update(|window, _| window.try_find("settings").is_some()));
        let session = t.page.read_with(t.cx, |shell, _| match &shell.stage {
            Stage::SignedIn(session, _) => session.clone(),
            _ => panic!("nobody is signed in"),
        });
        let rule = Rule { method: "POST", path: "/Users/Configuration".into(), answer: Answer::Status(500), ..Rule::default() };
        fake.rule(rule);
        let notes = |cx: &mut gpui_kit::VisualTestContext| cx.update(|window, cx| crate::notes::shown(window, cx).len());
        for on in [false, true] {
            session.account.change("next", move |c| c.enable_next_episode_auto_play = Some(on));
            let failed = fake.seen().iter().filter(|r| r.path == "/Users/Configuration").count();
            t.until("the refusal", |_| fake.seen().iter().filter(|r| r.path == "/Users/Configuration").count() > failed);
            t.until("the note", |cx| notes(cx) == 1);
        }
        fake.clear();
        t.cx.executor().advance_clock(Duration::from_secs(1));
        t.cx.update(|window, cx| window.click("save-again", cx));
        t.until("the saving", |_| *session.account.saving().borrow() == Saving::Done);
        t.cx.executor().advance_clock(Duration::from_secs(1));
        t.until("no note", |cx| notes(cx) == 0);
    }

    /// Unsaved changes cannot be left by the rail or by Back, so these pages have the window to
    /// themselves; behind them it is as before.
    #[gpui_kit::test]
    fn mpvs_own_settings_have_the_window(cx: &mut TestAppContext) {
        let fake = trial::server();
        let (storage, tokens) = trial::again(&fake);
        let mut t = trial::open(storage, tokens, cx);
        let there = |t: &mut trial::Trial<super::Shell>, id: &'static str| t.cx.update(|window, _| window.try_find(id).is_some());
        t.until("home", |cx| cx.update(|window, _| window.try_find("settings").is_some()));
        t.cx.update(|window, cx| window.click("settings", cx));
        t.cx.run_until_parked();
        t.cx.update(|window, cx| window.click(("settings-tab", 8usize), cx));
        t.cx.run_until_parked();
        t.cx.update(|window, cx| window.click("settings-mpv-options", cx));
        t.until("the page", |cx| cx.update(|window, _| window.try_find("mpv").is_some()));
        assert!(!there(&mut t, "settings") && !there(&mut t, "account") && t.cx.update(|window, _| window.try_find(("tab", 0usize)).is_none()));
        let folder = t.page.read_with(t.cx, |shell, _| shell.desk.folder.join("mpv"));
        let config = t.page.read_with(t.cx, |shell, cx| shell.mpv.as_ref().unwrap().read(cx).config().clone());
        // By keys alone, and back asks first.
        t.cx.simulate_keystrokes("/");
        t.cx.simulate_input("contrast");
        t.until("the option", |cx| cx.update(|window, _| window.try_find("mpv-set:option contrast").is_some()));
        // A sheet has room around it, also in this lower place.
        t.cx.update(|window, cx| window.click("mpv-more:option contrast", cx));
        t.until("the sheet", |cx| cx.update(|window, _| window.try_find("mpv-option").is_some()));
        let (page, sheet) = t.cx.update(|window, _| (window.find("mpv").bounds(), window.find("mpv-option").bounds()));
        assert!(sheet.top() >= page.top() + gpui_kit::px(20.) && sheet.bottom() <= page.bottom() - gpui_kit::px(20.), "{sheet:?} in {page:?}");
        t.cx.simulate_keystrokes("escape");
        t.until("no sheet", |cx| cx.update(|window, _| window.try_find("mpv-option").is_none()));
        t.cx.update(|window, cx| window.click("mpv-set:option contrast", cx));
        t.cx.simulate_input("5");
        t.until("the change", |_| config.watch().borrow().dirty);
        t.page.update_in(t.cx, |shell, window, cx| shell.back(window, cx));
        t.until("the question", |cx| cx.update(|window, _| window.try_find("mpv-question").is_some()));
        t.cx.update(|window, cx| window.click("mpv-yes", cx));
        t.until("the settings", |cx| cx.update(|window, _| window.try_find("settings-mpv-options").is_some()));
        assert_eq!(std::fs::read_to_string(folder.join("mpv.conf")).unwrap().trim(), "contrast=5");
        assert!(there(&mut t, "account"));
        // The keys are the window's again.
        t.cx.simulate_keystrokes("escape");
        t.until("home", |cx| cx.update(|window, _| window.try_find("settings-mpv-options").is_none()));
        // Asked over the settings, without the page.
        config.reset();
        t.until("the question", |cx| cx.update(|window, _| window.try_find("mpv-question").is_some()));
        assert!(there(&mut t, "account"));
        t.cx.simulate_keystrokes("escape");
        t.until("no question", |cx| cx.update(|window, _| window.try_find("mpv-question").is_none()));
    }

    /// The page in front has its colour from its picture, and everything else the one that was chosen.
    #[gpui_kit::test]
    fn the_colours_are_those_that_were_chosen(cx: &mut TestAppContext) {
        let fake = trial::server();
        let (storage, tokens) = trial::again(&fake);
        let mut t = trial::open(storage, tokens, cx);
        let shell = t.page.clone();
        t.until("the colour of the page", |cx| shell.read_with(cx, |shell, _| shell.home_colour.is_some() && shell.source == shell.home_colour));
        use crate::look::material::{Source, source};
        let source = |t: &mut trial::Trial<super::Shell>| t.cx.update(|_, cx| source(cx));
        let page = Source::Picture(shell.read_with(t.cx, |shell, _| shell.home_colour).unwrap());
        assert_eq!(source(&mut t), page, "as ever");
        let app = shell.read_with(t.cx, |shell, _| shell.settings.clone());
        app.set_color_style(essefin_engine::settings::ColorStyle::Tonal);
        let press = |t: &mut trial::Trial<super::Shell>, id: gpui_kit::ElementId| {
            t.cx.update(|window, cx| window.click(id, cx));
            t.cx.run_until_parked();
        };
        press(&mut t, "settings".into());
        assert_eq!(source(&mut t), page, "a page without a colour leaves the one that is there");
        press(&mut t, ("palette", 3usize).into());
        assert_eq!(source(&mut t), Source::Palette(0x386A20), "green at once");
        t.cx.simulate_keystrokes("alt-left");
        t.cx.run_until_parked();
        assert_eq!(source(&mut t), page, "and the page has its own");
        press(&mut t, "settings".into());
        press(&mut t, "pictureColours".into());
        assert_eq!(source(&mut t), Source::Palette(0x386A20));
        t.cx.simulate_keystrokes("alt-left");
        t.cx.run_until_parked();
        assert_eq!(source(&mut t), Source::Palette(0x386A20));
    }

    /// Who it is, and where: one is a face and a large name, the other says that it is a server.
    #[gpui_kit::test]
    fn the_menu_tells_the_user_from_the_server(cx: &mut TestAppContext) {
        let fake = trial::server();
        let (storage, tokens) = trial::again(&fake);
        let mut t = trial::open(storage, tokens, cx);
        t.until("home", |cx| cx.update(|window, _| window.try_find("account").is_some()));
        let session = t.page.read_with(t.cx, |shell, _| match &shell.stage {
            Stage::SignedIn(session, _) => session.clone(),
            _ => unreachable!(),
        });
        t.cx.update(|window, cx| window.click("account", cx));
        t.until("the menu", |cx| cx.update(|window, _| window.try_find("account-user").is_some()));
        let (user, server, face) = t.cx.update(|window, _| {
            let label = |id: &'static str| window.find(id).label().unwrap_or_default().to_owned();
            assert_eq!(label("account-user"), session.user().name.clone().unwrap());
            assert_eq!(label("account-server"), format!("Server: {}", session.server.name));
            ["account-user", "account-server", "account-face"].map(|id| window.find(id).bounds()).into()
        });
        assert!(server.top() >= user.bottom() && user.size.height > server.size.height, "{user:?} {server:?}");
        assert!(face.right() < user.left() && face.size.width >= gpui_kit::px(40.), "{face:?}");
        // They are no lines to choose: the first key goes to the first thing that can be done.
        t.cx.simulate_keystrokes("down enter");
        t.until("the shortcuts", |cx| cx.update(|window, _| window.try_find("shortcuts").is_some()));
    }

    /// The library in the rail with many films, opened and scrolled to one of them.
    fn at_film(t: &mut Trial<'_, super::Shell>, n: usize) -> gpui_kit::Entity<LibraryPage> {
        let page = |shell: &super::Shell| shell.kept().and_then(|kept| kept.view.clone().downcast::<LibraryPage>().ok());
        let shell = t.page.clone();
        t.until("the library in the rail", |cx| shell.read_with(cx, |shell, cx| shell.libraries(cx).iter().any(|l| l.name == "Many Films")));
        let route = shell.read_with(t.cx, |shell, cx| shell.libraries(cx).into_iter().find(|l| l.name == "Many Films").unwrap().route);
        shell.update_in(t.cx, |shell, window, cx| shell.go(route, window, cx));
        t.until("the films", |cx| cx.update(|window, _| window.try_find(("card", 0usize)).is_some()));
        let library = shell.read_with(t.cx, |shell, _| page(shell)).expect("a library");
        library.update(t.cx, |page, cx| page.scroll_to(n, cx));
        t.until("that film", |cx| shown(cx, n));
        library
    }

    /// The place of the rail that has the keys.
    fn on_the_rail(cx: &mut gpui_kit::VisualTestContext) -> Option<usize> {
        cx.update(|window, _| (0..12usize).find(|n| window.try_find(("tab", *n)).is_some_and(|tab| tab.focused() == Some(true))))
    }

    /// Tab stops in the rail once, where one is; the arrows go on from there.
    #[gpui_kit::test]
    fn the_rail_is_one_stop_for_tab(cx: &mut TestAppContext) {
        let fake = trial::server();
        let (storage, tokens) = trial::again(&fake);
        let mut t = trial::open(storage, tokens, cx);
        let shell = t.page.clone();
        t.until("the libraries", |cx| cx.update(|window, _| window.try_find(("tab", 2usize)).is_some()) && !shell.read_with(cx, |shell, cx| shell.libraries(cx).is_empty()));
        // (What comes later would stand between the rail and where Tab went.)
        t.until("home", |cx| cx.update(|window, _| window.try_find("banner-play").is_some()));
        for _ in 0..20 {
            if on_the_rail(t.cx).is_some() {
                break;
            }
            t.cx.simulate_keystrokes("tab");
        }
        assert_eq!(on_the_rail(t.cx), Some(0));
        t.cx.simulate_keystrokes("tab");
        assert_eq!(on_the_rail(t.cx), None);
        t.cx.simulate_keystrokes("shift-tab");
        assert_eq!(on_the_rail(t.cx), Some(0));
        t.cx.simulate_keystrokes("down down");
        assert_eq!(on_the_rail(t.cx), Some(2));
        // (Also from a place that is not where one is.)
        t.cx.simulate_keystrokes("tab");
        assert_eq!(on_the_rail(t.cx), None);
        t.cx.simulate_keystrokes("shift-tab up");
        let last = shell.read_with(t.cx, |shell, cx| shell.libraries(cx).len() + 1);
        assert_eq!(on_the_rail(t.cx), Some(last), "round the end");
        t.cx.simulate_keystrokes("home down");
        t.cx.update(|window, _| {
            let (home, library) = (window.find(("tab", 0usize)), window.find(("tab", 1usize)));
            assert_eq!((home.label(), home.role(), home.selected()), (Some("Home"), Some(Role::Tab), Some(true)));
            assert_eq!(library.selected(), Some(false));
        });
        t.cx.update(|window, cx| window.press("enter", cx));
        let route = shell.read_with(t.cx, |shell, cx| shell.libraries(cx)[0].route.clone());
        t.until("the library", |cx| shell.read_with(cx, |shell, _| *shell.places.now() == route));
        assert_eq!(on_the_rail(t.cx), None, "the keys are the page's");
    }

    /// What the rail has no room for is one of its places.
    #[gpui_kit::test]
    fn the_arrows_get_to_more(cx: &mut TestAppContext) {
        let fake = trial::server();
        let (storage, tokens) = trial::again(&fake);
        let mut t = trial::open(storage, tokens, cx);
        t.cx.simulate_resize(gpui_kit::size(gpui_kit::px(1280.), gpui_kit::px(330.)));
        t.until("More", |cx| cx.update(|window, _| window.try_find("more").is_some()));
        for _ in 0..20 {
            if on_the_rail(t.cx).is_some() {
                break;
            }
            t.cx.simulate_keystrokes("tab");
        }
        t.cx.simulate_keystrokes("end");
        t.cx.update(|window, _| {
            let more = window.find("more");
            assert_eq!((more.label(), more.focused()), (Some("More"), Some(true)));
        });
        t.cx.update(|window, cx| window.press("enter", cx));
        t.until("the menu", |cx| cx.update(|window, _| window.try_find("popup-menu").is_some()));
    }

    /// Who clicks on the place they are at can go on typing there.
    #[gpui_kit::test]
    fn a_click_on_the_rail_leaves_the_keys_to_the_page(cx: &mut TestAppContext) {
        let fake = trial::server();
        fake.many(500);
        let (storage, tokens) = trial::again(&fake);
        let mut t = trial::open(storage, tokens, cx);
        let _library = at_film(&mut t, 0);
        let tab = t.cx.update(|window, _| (0..12usize).find(|n| window.try_find(("tab", *n)).is_some_and(|tab| tab.label() == Some("Many Films")))).unwrap();
        t.cx.update(|window, cx| window.click(("tab", tab), cx));
        t.cx.simulate_keystrokes("t");
        assert!(t.cx.update(|window, _| window.try_find("typed").is_some()));
    }

    #[gpui_kit::test]
    fn what_takes_the_keys_has_a_name(cx: &mut TestAppContext) {
        let fake = trial::server();
        let (storage, tokens) = trial::again(&fake);
        let mut t = trial::open(storage, tokens, cx);
        t.until("home", |cx| cx.update(|window, _| window.try_find(("tile", 0usize)).is_some() && window.try_find(("tab", 2usize)).is_some()));
        assert_eq!(t.cx.update(|window, _| trial::nameless(window)), Vec::<String>::new());
    }

    fn shown(cx: &mut gpui_kit::VisualTestContext, n: usize) -> bool {
        cx.update(|window, _| window.try_find(("card", n)).is_some_and(|card| card.visible()))
    }

    /// Without asking the server for anything again.
    #[gpui_kit::test]
    fn back_shows_a_list_where_it_was(cx: &mut TestAppContext) {
        let fake = trial::server();
        fake.many(500);
        let (storage, tokens) = trial::again(&fake);
        let mut t = trial::open(storage, tokens, cx);
        let library = at_film(&mut t, 300);
        t.page.update_in(t.cx, |shell, window, cx| shell.go(super::SETTINGS, window, cx));
        t.until("the settings", |cx| !shown(cx, 300));
        let lists = || fake.seen().iter().filter(|r| r.path == "/Items").count();
        let asked = lists();
        t.cx.simulate_keystrokes("escape");
        t.until("the same place", |cx| shown(cx, 300));
        assert_eq!(lists(), asked);
        // The keys are the list's: Esc ends a selection before it goes back.
        t.cx.update(|window, cx| window.click_with_modifiers(("card", 300usize), gpui_kit::Modifiers::secondary_key(cx), cx));
        t.until("the bar", |cx| cx.update(|window, _| window.try_find("selection").is_some()));
        t.cx.simulate_keystrokes("escape");
        t.until("no bar", |cx| cx.update(|window, _| window.try_find("selection").is_none()));
        assert!(shown(t.cx, 300));
        drop(library);
    }

    fn item(n: u32) -> Route {
        Route::Details(DetailsTarget::item(format!("{n:032x}"), None))
    }

    fn at_item<'a>(fake: &fake_server::Fake, n: u32, cx: &'a mut TestAppContext) -> trial::Trial<'a, Shell> {
        let (storage, tokens) = trial::again(fake);
        let mut t = trial::open(storage, tokens, cx);
        let shell = t.page.clone();
        t.until("home", |cx| shell.read_with(cx, |shell, _| matches!(shell.stage, Stage::SignedIn(..))));
        shell.update_in(t.cx, |shell, window, cx| shell.go(item(n), window, cx));
        t.until("the page", |cx| cx.update(|window, _| window.try_find("details-title").is_some()));
        t
    }

    fn now(t: &mut trial::Trial<'_, Shell>) -> Route {
        t.page.clone().read_with(t.cx, |shell, _| shell.places.now().clone())
    }

    /// However many seasons one looked at, back leads to where one came from.
    #[gpui_kit::test]
    fn seasons_are_no_steps_of_their_own(cx: &mut TestAppContext) {
        let fake = trial::server();
        fake.more(24);
        let mut t = at_item(&fake, 2021, cx);
        t.until("the seasons", |cx| cx.update(|window, _| window.try_find("season-after").is_some()));
        t.cx.simulate_keystrokes("alt-pagedown");
        t.cx.run_until_parked();
        assert_eq!(now(&mut t), item(2022));
        t.page.clone().read_with(t.cx, |shell, _| assert_eq!(shell.pages.len(), 1, "the same page"));
        t.cx.simulate_keystrokes("escape");
        assert_eq!(now(&mut t), super::HOME);
    }

    #[gpui_kit::test]
    fn the_page_of_a_deleted_item_is_no_step_either(cx: &mut TestAppContext) {
        let fake = trial::server();
        fake.harbor();
        let mut t = at_item(&fake, 7000, cx);
        t.until("the socket", |_| fake.sockets() > 0);
        t.page.clone().update_in(t.cx, |shell, window, cx| shell.go(super::SETTINGS, window, cx));
        trial::remove(&fake, 7000);
        let shell = t.page.clone();
        t.until("the page to go", |cx| shell.read_with(cx, |shell, _| shell.pages.iter().all(|kept| kept.route != item(7000))));
        assert_eq!(now(&mut t), super::SETTINGS, "nothing moves under the user's hands");
        t.cx.simulate_keystrokes("escape");
        assert_ne!(now(&mut t), item(7000));
    }

    fn field(t: &mut trial::Trial<'_, Shell>) -> (String, bool) {
        let search = t.page.read_with(t.cx, |shell, _| shell.search());
        t.cx.update(|window, cx| {
            let focused = search.focus_handle(cx).is_focused(window);
            (search.read(cx).value().to_string(), focused)
        })
    }

    #[gpui_kit::test]
    fn a_search_is_one_step_however_much_is_typed(cx: &mut TestAppContext) {
        let fake = trial::server();
        let mut t = at_item(&fake, 100, cx);
        let film = |cx: &mut gpui_kit::VisualTestContext| cx.update(|window, _| window.try_find(("Movies", 0usize)).is_some());
        t.cx.simulate_keystrokes("/");
        assert_eq!(now(&mut t), Route::search());
        assert_eq!(field(&mut t), (String::new(), true), "the key itself is not typed");
        t.cx.simulate_input("cin");
        t.until("the film", film);
        let found = Route::Search { query: Some("cin".into()), parent_id: None, collection_type: None };
        assert_eq!(now(&mut t), found);
        // To what was found, by keys, and back to it.
        t.cx.simulate_keystrokes("down");
        assert!(!field(&mut t).1);
        t.cx.update(|window, cx| window.press("enter", cx));
        t.cx.run_until_parked();
        assert_eq!(super::item_of(&now(&mut t)), super::item_of(&item(102)));
        assert_eq!(field(&mut t).0, "", "it says nothing beside other pages");
        t.cx.simulate_keystrokes("escape");
        assert_eq!((now(&mut t), field(&mut t).0.as_str()), (found, "cin"));
        assert!(film(t.cx), "as it was left");
        // The same key again: another text in place of this one.
        t.cx.simulate_keystrokes("ctrl-f");
        t.cx.simulate_input("a");
        assert_eq!(field(&mut t).0, "a");
        t.cx.simulate_keystrokes("escape");
        assert_eq!((now(&mut t), field(&mut t)), (Route::search(), (String::new(), true)));
        t.cx.simulate_keystrokes("escape");
        assert_eq!(now(&mut t), item(100));
        assert!(!field(&mut t).1);
        t.cx.simulate_keystrokes("escape");
        assert_eq!(now(&mut t), super::HOME);
    }

    #[gpui_kit::test]
    fn from_a_library_it_looks_in_that_library(cx: &mut TestAppContext) {
        let fake = trial::server();
        let (storage, tokens) = trial::again(&fake);
        let mut t = trial::open(storage, tokens, cx);
        let shell = t.page.clone();
        t.until("the libraries", |cx| shell.read_with(cx, |shell, cx| !shell.libraries(cx).is_empty()));
        let films = shell.read_with(t.cx, |shell, cx| shell.libraries(cx)[0].route.clone());
        shell.update_in(t.cx, |shell, window, cx| shell.go(films, window, cx));
        t.until("the films", |cx| shown(cx, 0));
        // A click into the field is enough.
        t.cx.update(|window, cx| window.click("search-field", cx));
        t.cx.run_until_parked();
        assert!(matches!(now(&mut t), Route::Search { parent_id: Some(_), .. }) && field(&mut t).1);
        t.cx.simulate_input("aur");
        t.until("the film", |cx| cx.update(|window, _| window.try_find(("Movies", 0usize)).is_some()));
        assert_eq!(t.cx.update(|window, _| window.find("scope").label().map(str::to_owned)).as_deref(), Some("Movies"));
        t.cx.update(|window, cx| window.click("scope", cx));
        t.cx.run_until_parked();
        assert_eq!(now(&mut t), Route::Search { query: Some("aur".into()), parent_id: None, collection_type: None });
        assert_eq!(field(&mut t).0, "aur");
    }

    #[gpui_kit::test]
    fn in_the_settings_the_key_finds_a_setting(cx: &mut TestAppContext) {
        let fake = trial::server();
        let mut t = at_item(&fake, 100, cx);
        t.page.clone().update_in(t.cx, |shell, window, cx| shell.go(super::SETTINGS, window, cx));
        t.cx.run_until_parked();
        t.cx.simulate_keystrokes("/");
        t.cx.simulate_input("volume");
        assert_eq!(now(&mut t), super::SETTINGS);
        assert_eq!(field(&mut t), (String::new(), false));
    }

    #[gpui_kit::test]
    fn the_way_back_says_where_it_leads(cx: &mut TestAppContext) {
        let fake = trial::server();
        let mut t = at_item(&fake, 100, cx);
        let shell = t.page.clone();
        let back = |cx: &mut gpui_kit::VisualTestContext| cx.update(|window, _| window.try_find("back").and_then(|b| b.label().map(str::to_owned)));
        assert_eq!(back(t.cx).as_deref(), Some("Home"));
        t.until("the libraries", |cx| shell.read_with(cx, |shell, cx| !shell.libraries(cx).is_empty()));
        // The rail leads to a library: it needs no way back.
        let films = shell.read_with(t.cx, |shell, cx| shell.libraries(cx)[0].route.clone());
        shell.update_in(t.cx, |shell, window, cx| shell.go(films, window, cx));
        t.until("the films", |cx| shown(cx, 0));
        assert_eq!(back(t.cx), None);
        shell.update_in(t.cx, |shell, window, cx| shell.go(item(101), window, cx));
        t.until("the film", |cx| back(cx).as_deref() == Some("Movies"));
        t.until("its name", |cx| cx.update(|window, _| window.try_find("details-title").is_some()));
        // A list that no tab of the rail stands for.
        let list = Route::Library { kind: LibraryKind::Movies, parent_id: Some("another".into()), collection_type: None, tab: None };
        let film = shell.read_with(t.cx, |shell, cx| shell.pages[0].page.title(cx));
        shell.update_in(t.cx, |shell, window, cx| shell.go(list, window, cx));
        t.until("the list", |cx| back(cx).is_some() && back(cx).as_deref() == film.as_deref());
        t.cx.update(|window, cx| window.click("back", cx));
        t.cx.run_until_parked();
        assert_eq!(now(&mut t), item(101));
        assert_eq!(back(t.cx).as_deref(), Some("Movies"));
    }

    /// Somebody began with one episode and stopped at another.
    #[gpui_kit::test]
    fn after_watching_the_page_of_what_played_last_is_there(cx: &mut TestAppContext) {
        let fake = trial::server();
        let mut t = at_item(&fake, 301, cx);
        let shell = t.page.clone();
        let id = |n: u32| format!("{n:032x}");
        let watched = |t: &mut trial::Trial<'_, Shell>, played: &[u32], last: u32| {
            let played: Vec<_> = played.iter().map(|n| id(*n)).collect();
            shell.update_in(t.cx, |shell, window, cx| shell.watched(&played, Some(&item(last)), window, cx));
        };
        // Something else was played: the page stays.
        watched(&mut t, &[305], 305);
        assert_eq!(now(&mut t), item(301));
        watched(&mut t, &[301, 302, 303], 303);
        assert_eq!(now(&mut t), item(303));
        t.cx.simulate_keystrokes("escape");
        assert_eq!(now(&mut t), super::HOME);
    }

    #[gpui_kit::test]
    fn pages_that_were_left_long_ago_are_let_go(cx: &mut TestAppContext) {
        let fake = trial::server();
        let (storage, tokens) = trial::again(&fake);
        let mut t = trial::open(storage, tokens, cx);
        let shell = t.page.clone();
        t.until("home", |cx| shell.read_with(cx, |shell, _| matches!(shell.stage, Stage::SignedIn(..))));
        let list = |n: usize| Route::Library { kind: LibraryKind::Movies, parent_id: Some(n.to_string()), collection_type: None, tab: None };
        for n in 0..25 {
            shell.update_in(t.cx, |shell, window, cx| shell.go(list(n), window, cx));
        }
        let kept = |cx: &mut gpui_kit::VisualTestContext| shell.read_with(cx, |shell, _| shell.pages.iter().map(|kept| kept.route.clone()).collect::<Vec<_>>());
        assert_eq!(kept(t.cx).len(), 20);
        assert_eq!((kept(t.cx)[0].clone(), kept(t.cx)[19].clone()), (list(24), list(5)));
        // The one that is shown again comes first.
        shell.update_in(t.cx, |shell, window, cx| shell.back(window, cx));
        assert_eq!(kept(t.cx)[0], list(23));
        assert_eq!(kept(t.cx).len(), 20);
    }
}
