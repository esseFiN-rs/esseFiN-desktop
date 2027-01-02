//! The player in the window: the video, the controls over it, and what they ask of the engine.

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
mod above;
mod group;
#[cfg(test)]
mod group_tests;
mod info;
#[cfg(test)]
mod info_tests;
#[cfg(test)]
mod line_tests;
mod outside;
#[cfg(all(test, any(target_os = "linux", target_os = "freebsd")))]
mod outside_tests;
mod picture;
#[cfg(test)]
mod picture_tests;
mod small;
#[cfg(test)]
mod small_tests;
#[cfg(test)]
mod subtitle_tests;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use essefin_engine::dictionaries::Dictionaries;
use essefin_engine::jellyfin::route::Route;
use essefin_engine::jellyfin::session::Session;
use essefin_engine::jellyfin::start::Start;
use essefin_engine::settings::app::{AppSettings, PlayerControls, PlayerLeaving, PlayerRightClick, PlayerWheel};
use essefin_engine::settings::desktop::DesktopSettings;
use essefin_engine::video::player::info::{Output, OutputMode};
use essefin_engine::video::player::{Around, Frame, GroupState, Menu, Options, PlayOptions, Player, PlayerEvent, PlayerState, Position, Wants};
use essefin_engine::video::user_mpv::forward::Key;
use essefin_engine::video::user_mpv::keys::{KeyMods, Mouse};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::controls::Controls;
use super::finder;
use super::lines::Lines;
use super::menu::Row;
use super::offers::Drop;
use super::osd::{Ask, Osd, Side};
use super::repeats::Repeats;
use super::shown::{self, Here, PANEL};
use super::style::Style;
use super::video::{Spot, Video};
pub use info::{facts, program};
use outside::Outside;
use picture::Tries;
use small::Small;
use crate::look::material::{self, on_video};
use crate::look::pictures::{Gallery, Source};
use crate::look::wait;
use crate::notes::Note;
use crate::system::Bus;
use crate::system::screens::Place;
use crate::window::always;
use crate::words::{TEXTS, tr};

/// A click waits this long: it may be the first of two.
const TWO_CLICKS: Duration = Duration::from_millis(250);
/// The rows of the gear's menu that are the window's own.
const LOOK: &str = "look";
const LOOKS: [(&str, PlayerControls, &str); 2] =
    [("look/material", PlayerControls::Material, "PlayerControlsMaterial"), ("look/minimal", PlayerControls::Minimal, "PlayerControlsMinimal")];
/// So many sheets of small pictures are kept.
const SHEETS: usize = 6;
/// One that could not be had is asked for again after this.
const AGAIN: Duration = Duration::from_secs(5);

/// What the program gives the player.
#[derive(Clone)]
pub struct Desk {
    /// The app's own settings: which look the controls have.
    pub app: AppSettings,
    pub settings: DesktopSettings,
    /// Where the settings are, to be named to whoever looks for a fault.
    pub config: PathBuf,
    /// Its own folder: remembered shows, added subtitles, and `mpv/` with the user's own settings.
    pub folder: PathBuf,
    pub cache: PathBuf,
    /// For the readings of Japanese subtitles.
    pub dictionaries: Dictionaries,
    /// Where the pictures of the user are.
    pub pictures: Option<PathBuf>,
    /// The window shows the video. Otherwise mpv does what `mpv` says.
    pub drawn: bool,
    pub mpv: Vec<(String, String)>,
    /// Where the desktop's panels and media keys are reached. None: nobody is told of what plays.
    pub bus: Option<Bus>,
}

#[derive(Clone, Debug)]
pub enum Said {
    /// The video is over, or somebody left it. It showed these items, the last one on this page.
    Closed { played: Vec<String>, last: Option<Box<Route>> },
    /// The sheet of all keys is wanted.
    Shortcuts,
}

pub struct PlayerPage {
    player: Player,
    controls: Entity<Controls>,
    lines: Entity<Lines>,
    /// Something of the window is over it.
    covered: bool,
    app: AppSettings,
    settings: DesktopSettings,
    small: Option<Small>,
    /// It is on its way there, and whether somebody left the large player for it.
    shrinks: bool,
    leaves: bool,
    style: Style,
    /// Taken from the picture behind what plays, and the address of that.
    colour: Option<u32>,
    behind: Option<String>,
    state: PlayerState,
    /// The group this player is in, if any.
    group: GroupState,
    position: Position,
    here: Here,
    /// Tells which screen the window is on.
    middle: Place,
    /// Small pictures for the seek bar, the latest last.
    sheets: Vec<(String, Arc<RenderImage>)>,
    /// The one on its way, and those that could not be had, since when.
    coming: Option<(String, Task<()>)>,
    failed: HashMap<String, Instant>,
    drawn: bool,
    video: Option<Video>,
    /// Its place in this window.
    spot: Option<Spot>,
    tries: Tries,
    /// The window was not full before.
    entered: bool,
    /// It was Backspace that asked to go back.
    backspace: bool,
    repeats: Repeats,
    /// The key that went down last is held, and came again.
    held: bool,
    /// mpv heard that this key went up.
    let_go: Option<String>,
    told: Around,
    /// What the engine knows of the window, and of how the playback info lies in it.
    told_window: Option<essefin_engine::video::player::info::Window>,
    told_layout: Option<(bool, f32, f32)>,
    outside: Outside,
    /// Waits for a failure of the picture, or to try it again.
    _picture: Task<()>,
    _moves: Task<()>,
    _click: Task<()>,
    _colour: Task<()>,
    /// Until it says that the group waits.
    _waits: Task<()>,
    _following: [Task<()>; 6],
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<Said> for PlayerPage {}

pub fn mods(m: &Modifiers) -> KeyMods {
    KeyMods { shift: m.shift, ctrl: m.control, alt: m.alt, meta: m.platform }
}

/// What the key types; for the others, and for shortcuts, its name.
pub fn name(key: &Keystroke) -> &str {
    let typed = key.key_char.as_deref().filter(|c| c.chars().count() == 1 && !c.chars().any(char::is_control));
    typed.filter(|_| !(key.modifiers.control || key.modifiers.alt || key.modifiers.platform)).unwrap_or(&key.key)
}

/// What the frame says while these files hang over the window.
pub(super) fn dropped<P: AsRef<Path>>(files: &[P]) -> Drop {
    let usable = files.iter().any(|f| takes(f.as_ref()));
    Drop { text: tr(if usable { "SubDrop" } else { "SubDropBad" }), usable }
}

fn takes(file: &Path) -> bool {
    file.file_name().is_some_and(|name| Player::takes_subtitles(&name.to_string_lossy()))
}

pub fn row(r: essefin_engine::video::player::Row) -> Row {
    let stays = r.stays_open();
    let essefin_engine::video::player::Row { id, name, aside, icon, chosen, disabled, parent, opens } = r;
    Row { id, name, aside, icon, chosen, disabled, parent, opens, stays }
}

/// Whether to ask for this sheet: not anew with every step of the pointer over it.
fn asks(sheet: &str, coming: Option<&str>, failed: Option<Instant>, now: Instant) -> bool {
    coming != Some(sheet) && failed.is_none_or(|since| now.duration_since(since) >= AGAIN)
}

impl PlayerPage {
    /// Nothing plays any more; the server is told where it was.
    pub fn over(&mut self, cx: &mut App) {
        // (First what is drawn on, then the window that has it.)
        self._picture = Task::ready(());
        drop(self.video.take());
        if let Some(small) = self.small.take() {
            small::close(small.window, cx);
        }
        self.sheets.drain(..).for_each(|(_, sheet)| cx.drop_image(sheet, None));
        super::ends::close(self.player.clone(), cx);
    }

    pub fn new(session: Arc<Session>, desk: Desk, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let client = session.client.clone();
        let settings = desk.settings.clone();
        let middle = Place::default();
        let options = Options {
            settings: desk.settings,
            folder: desk.folder,
            cache: desk.cache,
            dictionaries: Some(desk.dictionaries),
            pictures: desk.pictures,
            texts: &TEXTS,
            drawn: desk.drawn,
            #[cfg(any(target_os = "linux", target_os = "freebsd"))]
            display: above::screens(window, &middle),
            #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
            display: None,
            name: crate::NAME.into(),
            #[cfg(target_os = "macos")]
            mpv: [super::video::options(), desk.mpv].concat(),
            #[cfg(not(target_os = "macos"))]
            mpv: desk.mpv,
        };
        let player = Player::new(session, options);
        let controls = cx.new(|cx| Controls::new(Osd::default(), cx));
        let (mut state, mut position, mut events) = (player.watch(), player.position(), player.events());
        player.info().program(info::program(&desk.config, window));
        if cfg!(windows) {
            let own = OutputMode::Composition;
            player.info().output(Output { requested: own, effective: own, ..Default::default() });
        }
        let (mut facts, mut found) = (player.info().watch(), player.finder().watch());
        let mut group = player.together().watch();
        Self::tour(window, cx);
        let _following = [
            cx.spawn(async move |this, cx| {
                while group.changed().await.is_ok() {
                    let now = group.borrow_and_update().clone();
                    if this.update(cx, |this, cx| this.follow_group(now, cx)).is_err() {
                        break;
                    }
                }
            }),
            cx.spawn_in(window, async move |this, cx| {
                loop {
                    let now = state.borrow_and_update().clone();
                    if this.update_in(cx, |this, window, cx| this.follow(now, window, cx)).is_err() || state.changed().await.is_err() {
                        break;
                    }
                }
            }),
            cx.spawn(async move |this, cx| {
                while position.changed().await.is_ok() {
                    let now = position.borrow_and_update().clone();
                    if this.update(cx, |this, cx| this.moved(now, cx)).is_err() {
                        break;
                    }
                }
            }),
            cx.spawn_in(window, async move |this, cx| {
                loop {
                    // (Some may be missed when the window hangs; then there are newer ones.)
                    let Ok(event) = events.recv().await else {
                        if events.is_closed() { break } else { continue }
                    };
                    if this.update_in(cx, |this, window, cx| this.heard(event, window, cx)).is_err() {
                        break;
                    }
                }
            }),
            cx.spawn_in(window, async move |this, cx| {
                while facts.changed().await.is_ok() {
                    let now = facts.borrow_and_update().clone();
                    if this.update_in(cx, |this, window, cx| this.follow_info(now, window, cx)).is_err() {
                        break;
                    }
                }
            }),
            cx.spawn(async move |this, cx| {
                while found.changed().await.is_ok() {
                    // (The one of a details page is not shown here.)
                    let now = Some(found.borrow_and_update().clone()).filter(|now| !now.page).unwrap_or_default();
                    if this.update(cx, |this, cx| this.controls.update(cx, |c, cx| c.show_finder(now, cx))).is_err() {
                        break;
                    }
                }
            }),
        ];
        let _subscriptions = vec![
            cx.subscribe_in(&controls, window, |this, _, ask: &Ask, window, cx| this.asked(ask, window, cx)),
            cx.observe_in(&controls, window, |this, _, window, cx| this.tell_around(window, cx)),
            cx.observe_window_bounds(window, |this, window, cx| this.tell_around(window, cx)),
            cx.observe_window_activation(window, |this, window, _| {
                if !window.is_window_active() {
                    this.player.release_keys();
                }
            }),
            cx.on_release(|this, cx| this.over(cx)),
        ];
        super::ends::opened(cx.weak_entity(), cx);
        let lines = cx.new(|cx| Lines::new(player.lines(), cx));
        Self {
            player,
            controls,
            lines,
            covered: false,
            app: desk.app,
            settings,
            small: None,
            shrinks: false,
            leaves: false,
            style: Style::minimal(),
            _picture: Task::ready(()),
            _moves: Task::ready(()),
            colour: None,
            behind: None,
            state: PlayerState::default(),
            group: GroupState::default(),
            position: Position::default(),
            here: Here { client: Some(client), locale: TEXTS.datetime_locale(), ..Default::default() },
            middle,
            sheets: Vec::new(),
            coming: None,
            failed: HashMap::new(),
            drawn: desk.drawn,
            video: None,
            spot: None,
            tries: Tries::default(),
            entered: false,
            backspace: false,
            repeats: Repeats::of(cx),
            held: false,
            let_go: None,
            told: Around::default(),
            told_window: None,
            told_layout: None,
            outside: Outside::new(desk.bus, window, cx),
            _click: Task::ready(()),
            _colour: Task::ready(()),
            _waits: Task::ready(()),
            _following,
            _subscriptions,
        }
    }

    pub fn play(&mut self, start: Start, window: &mut Window, cx: &mut Context<Self>) {
        // (The pages it comes from are only to be seen beside the small window.)
        self.grow(true, window, cx);
        let Start { items, index, at, resume, shuffle, source, audio, subtitle } = start;
        self.player.play(items, PlayOptions {
            start_index: index,
            start_ticks: at,
            resume,
            shuffle,
            media_source_id: source,
            audio_stream_index: audio,
            subtitle_stream_index: subtitle,
            ..Default::default()
        });
    }

    /// Something else was clicked, and its page asks first what that is: what was clicked before and is
    /// still on its way here does not open the player before it. What plays goes on.
    pub fn asks_anew(&self) {
        self.player.take_back();
    }

    /// What it is on the engine's side.
    pub fn engine(&self) -> Player {
        self.player.clone()
    }

    /// It belongs on the screen.
    pub fn open(&self) -> bool {
        self.state.open && !self.is_small()
    }

    /// What plays, for the title of the window.
    pub fn title(&self) -> Option<SharedString> {
        let playing = self.state.playing.as_ref().filter(|_| self.open())?;
        (!playing.title.is_empty()).then(|| playing.title.clone().into())
    }

    /// So much of the window is above it.
    pub fn set_above(&mut self, above: Pixels, cx: &mut Context<Self>) {
        self.controls.update(cx, |c, cx| c.set_above(above, cx));
    }

    /// The window goes on without it.
    pub fn end(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.leave_screen(window, cx);
    }

    // ------------------------------------------------------------------ what the engine says

    fn follow(&mut self, state: PlayerState, window: &mut Window, cx: &mut Context<Self>) {
        let before = std::mem::replace(&mut self.state, state);
        let item = |state: &PlayerState| state.playing.as_ref().and_then(|p| p.item.id.clone());
        if item(&before) != item(&self.state) {
            let info = self.controls.read(cx).info_view();
            info.update(cx, |info, _| info.begin());
            (self.coming, self.failed) = Default::default();
        }
        self.here.mini = self.offers_small();
        self.follow_waiting(before.group, cx);
        if self.state.open && !before.open {
            self.enter_screen(window, cx);
        } else if before.open && !self.state.open {
            self.leave_screen(window, cx);
        }
        self.follow_small(window, cx);
        self.follow_colour(cx);
        if let Some(why) = self.state.missing.as_ref().filter(|_| before.missing.is_none()) {
            log::error!("nothing can be played: {why}");
        }
        wait::loads(self.state.loading.as_deref(), cx);
        self.tell_outside(window, cx);
        self.show(cx);
        cx.notify();
    }

    /// Another title, other colours. Those of the one before stay until the new ones are known.
    fn follow_colour(&mut self, cx: &mut Context<Self>) {
        let Some(cover) = self.state.cover.clone().filter(|cover| cover.item.is_some()) else { return };
        if cover.backdrop == self.behind {
            return;
        }
        self.behind = cover.backdrop.clone();
        let source = self.here.client.clone().zip(self.behind.clone()).map(|(client, url)| Source { client, url, width: self.here.width() });
        let Some(source) = source else {
            self.colour = None;
            return self.dress(cx);
        };
        let colour = Gallery::colour(source, cx);
        self._colour = cx.spawn(async move |this, cx| {
            let colour = colour.await;
            _ = this.update(cx, |this, cx| {
                this.colour = colour;
                this.dress(cx);
            });
        });
    }

    /// The look and the size that were chosen, and in Material the colours of the video.
    pub fn dress(&mut self, cx: &mut Context<Self>) {
        let style = match self.app.player_controls() {
            PlayerControls::Minimal => Style::minimal(),
            PlayerControls::Material => {
                let (colour, style) = (self.colour.filter(|_| self.app.picture_colours()), self.app.color_style());
                Style::material(&match colour {
                    Some(colour) => on_video(colour, style),
                    None => material::of(material::source(cx), style, true),
                })
            }
        };
        self.style = style;
        let size = self.app.player_controls_size().factor();
        self.controls.update(cx, |c, cx| {
            c.dress(style, cx);
            c.size(size, cx);
        });
        if let Some(small) = &self.small {
            small.view.update(cx, |m, cx| m.dress(style, cx));
        }
        self.keep_controls(cx);
    }

    /// How long the controls stay when nobody moves, in both windows.
    fn keep_controls(&self, cx: &mut Context<Self>) {
        let stay = Duration::from_secs(self.app.player_controls_stay_secs());
        self.controls.update(cx, |c, _| c.go_after(stay));
        if let Some(small) = &self.small {
            small.view.update(cx, |m, _| m.go_after(stay));
        }
    }

    /// What the gear's menu has beside the rows of the engine, before the keys.
    fn look_rows(&self, rows: &mut Vec<Row>) {
        let now = self.app.player_controls();
        let name = |key: &str| tr(key).to_string();
        let aside = LOOKS.iter().find(|(_, look, _)| *look == now).map(|(.., key)| name(key)).unwrap_or_default();
        let own = Row { id: LOOK.into(), name: name("LabelPlayerControls"), aside, icon: "palette", opens: true, ..Default::default() };
        let looks = LOOKS.map(|(id, look, key)| Row { id: id.into(), name: name(key), chosen: look == now, parent: LOOK.into(), ..Default::default() });
        let at = rows.iter().position(|r| r.id == "shortcuts").unwrap_or(rows.len());
        rows.splice(at..at, std::iter::once(own).chain(looks));
    }

    /// Asks for the rows of the gear's menu as they are now.
    fn gear_rows(&self, window: &mut Window, cx: &mut Context<Self>, then: impl FnOnce(&mut Controls, Vec<Row>, &mut Window, &mut Context<Controls>) + 'static) {
        let player = self.player.clone();
        cx.spawn_in(window, async move |this, cx| {
            let mut rows: Vec<Row> = player.menu(Menu::Settings).await.into_iter().map(row).collect();
            _ = this.update_in(cx, |this, window, cx| {
                this.look_rows(&mut rows);
                this.controls.update(cx, |c, cx| then(c, rows, window, cx));
            });
        })
        .detach();
    }

    fn enter_screen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.drawn {
            self.bring_picture(window, cx);
        }
        if let Some(display) = window.display(cx) {
            let wide = f64::from(f32::from(display.bounds().size.width) * window.scale_factor());
            self.here.screen = wide;
            self.player.set_screen_width(wide as i32);
        }
        // It may have been changed in the settings meanwhile.
        self.dress(cx);
        let focus = self.controls.focus_handle(cx);
        window.focus(&focus, cx);
        self.controls.update(cx, |c, cx| c.activity(cx));
    }

    fn leave_screen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(video) = self.video.take() {
            self.spot = None;
            video.end(cx);
        }
        self.forget_picture(window, cx);
        self._moves = Task::ready(());
        (self.shrinks, self.leaves) = (false, false);
        (self.coming, self.failed) = Default::default();
        self.close_small(cx);
        self.put_away(window, cx);
    }

    /// Nothing of it is in this window any more.
    fn put_away(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.entered) && window.is_fullscreen() {
            window.toggle_fullscreen();
        }
        self._click = Task::ready(());
        self.controls.update(cx, |c, cx| {
            if c.has_menu() {
                c.close_menu(window, cx);
            }
            c.put_away(cx);
        });
        self.player.finder().close();
        self.player.release_keys();
    }

    /// The time runs. While nobody sees the controls nothing is drawn for that.
    fn moved(&mut self, position: Position, cx: &mut Context<Self>) {
        self.position = position;
        self.tell_time();
        let osd = shown::osd(&self.state, &self.position, &self.here);
        if let Some(small) = &self.small {
            small.view.update(cx, |m, cx| m.show(osd.clone(), cx));
        }
        self.controls.update(cx, |c, cx| if c.shown() { c.show(osd, cx) } else { c.keep(osd) });
    }

    fn show(&mut self, cx: &mut Context<Self>) {
        let osd = shown::osd(&self.state, &self.position, &self.here);
        if let Some(small) = &self.small {
            small.view.update(cx, |m, cx| m.show(osd.clone(), cx));
        }
        self.controls.update(cx, |c, cx| c.show(osd, cx));
    }

    fn heard(&mut self, event: PlayerEvent, window: &mut Window, cx: &mut Context<Self>) {
        // What the large player would show, the small one says.
        if self.is_small() {
            let said = match &event {
                PlayerEvent::Level(level) => self.level_small(level, cx),
                PlayerEvent::Say(text) | PlayerEvent::FrameSaved { text, .. } => self.say_small(text, cx),
                PlayerEvent::Flash { .. } | PlayerEvent::Skipped { .. } => true,
                _ => false,
            };
            if said {
                return;
            }
        }
        match event {
            PlayerEvent::Flash { icon, text, for_time } => self.controls.update(cx, |c, cx| c.flash(icon, text.into(), for_time, cx)),
            PlayerEvent::Level(level) => self.controls.update(cx, |c, cx| c.level(shown::loudness(level), cx)),
            PlayerEvent::Skipped { back, secs, for_time } => {
                let side = if back { Side::Back } else { Side::Forward };
                self.controls.update(cx, |c, cx| c.skipped(side, secs, for_time, cx));
            }
            PlayerEvent::Say(text) => self.note(Note::info(text), window, cx),
            PlayerEvent::FrameSaved { text, file } => self.saved_note(text, file, window, cx),
            PlayerEvent::Failed(text) => self.note(Note::error(text), window, cx),
            PlayerEvent::FrameCopied { text, frame } => {
                self.note(Note::info(text), window, cx);
                self.copy(frame, cx);
            }
            PlayerEvent::Forgotten { text, undo, for_time } => self.undo_note(text, undo, for_time, Player::remember_show_again, window, cx),
            PlayerEvent::SubtitlesMoved { text, undo, for_time } => self.undo_note(text, undo, for_time, Player::undo_match, window, cx),
            PlayerEvent::GroupStarted { text } => self.started_note(text, window, cx),
            PlayerEvent::Closed { played, last } => cx.emit(Said::Closed { played, last: last.map(Box::new) }),
            PlayerEvent::Wants(what) => self.wanted(what, window, cx),
            // The pages hear of it from the server, and a details page from the engine.
            PlayerEvent::SubtitlesChanged { .. } | PlayerEvent::Started { .. } | PlayerEvent::Stopped { .. } => {}
        }
    }

    fn copy(&self, frame: Frame, cx: &mut Context<Self>) {
        let png = cx.background_spawn(async move {
            match frame {
                Frame::File(file) => std::fs::read(file).ok(),
                Frame::Pixels { width, height, rgba } => {
                    let pixels = image::RgbaImage::from_raw(width, height, rgba.to_vec())?;
                    let mut png = std::io::Cursor::new(Vec::new());
                    pixels.write_to(&mut png, image::ImageFormat::Png).ok()?;
                    Some(png.into_inner())
                }
            }
        });
        cx.spawn(async move |_, cx| {
            if let Some(png) = png.await {
                cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_image(&Image::from_bytes(ImageFormat::Png, png))));
            }
        })
        .detach();
    }

    // ------------------------------------------------------------------ what keys and rows want

    fn wanted(&mut self, what: Wants, window: &mut Window, cx: &mut Context<Self>) {
        match what {
            Wants::Back => {
                let whole = std::mem::take(&mut self.backspace);
                self.back(whole, window, cx);
            }
            Wants::Controls => self.controls.update(cx, |c, cx| c.activity(cx)),
            Wants::Fullscreen => self.fullscreen(window, cx),
            Wants::Browser(address) => cx.open_url(&address),
            Wants::Folder(folder) => cx.open_with_system(&folder),
            Wants::Shortcuts => cx.emit(Said::Shortcuts),
            Wants::MiniPlayer if self.small.is_some() => self.grow(true, window, cx),
            Wants::MiniPlayer => _ = self.shrink(window, cx),
            Wants::Statistics => self.player.info().toggle(),
            Wants::StatisticsSize => self.player.info().toggle_size(),
            Wants::StatisticsPage(by) => self.player.info().step(by),
            Wants::FindSubtitles => {
                // (The panel it was chosen in makes room for it.)
                self.controls.update(cx, |c, cx| if c.has_menu() { c.close_menu(window, cx) });
                self.player.finder().toggle();
            }
            Wants::LockTouch => self.note(Note::info(tr("MessageNotBuiltYet")), window, cx),
        }
    }

    #[cfg(test)]
    pub fn plays(&self) -> bool {
        self.state.cover.is_none() && self.state.playing.is_some() && !self.state.paused
    }

    #[cfg(test)]
    pub fn covered(&self) -> bool {
        self.told.menu
    }

    /// Something of the window opened over it, or closed. The video runs on.
    pub fn set_covered(&mut self, covered: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.covered = covered;
        self.tell_around(window, cx);
    }

    /// One step: what is open closes, then full screen, then the player. `whole`: not full screen.
    pub fn back(&mut self, whole: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.controls.update(cx, |c, cx| c.step_back(window, cx)) {
            return;
        }
        if !whole && self.entered && window.is_fullscreen() {
            return self.fullscreen(window, cx);
        }
        if self.controls.read(cx).shifts() {
            return self.player.open_delay_bar(false);
        }
        if !self.close_info(cx) {
            self.go_away(window, cx);
        }
    }

    /// Back to the pages: it ends, or goes on in the small window if somebody wants that and it can.
    fn go_away(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let small = self.app.player_leaving() == PlayerLeaving::Small && !self.is_small();
        // (On its way between two windows it cannot turn round, and that is no reason to end it.)
        if small && self.small.is_some() && !self.shrinks {
            return;
        }
        if small && self.shrink(window, cx) {
            self.leaves = true;
        } else {
            self.leave(cx);
        }
    }

    /// The user is done with it, and with what was to play next.
    fn leave(&self, cx: &mut App) {
        wait::stops(cx);
        self.player.leave();
    }

    fn fullscreen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.is_fullscreen() && always(&self.settings) {
            return;
        }
        self.entered = !window.is_fullscreen();
        window.toggle_fullscreen();
        cx.notify();
    }

    fn asked(&mut self, ask: &Ask, window: &mut Window, cx: &mut Context<Self>) {
        let p = &self.player;
        match ask {
            Ask::PlayPause => p.play_pause(false),
            Ask::Stop => self.leave(cx),
            Ask::Back => self.go_away(window, cx),
            Ask::SeekTo(at) => p.seek_part(f64::from(*at)),
            Ask::Skip(side) => p.skip(if *side == Side::Back { -1 } else { 1 }),
            Ask::Previous => p.previous_track(),
            Ask::Next => p.next_track(),
            Ask::ToggleMute => p.toggle_mute(),
            Ask::Volume(at) => p.set_volume_slider(*at),
            Ask::Louder(up) => p.turn_volume(*up),
            Ask::ToggleRemaining => p.toggle_remaining(),
            Ask::ToggleFavourite => p.toggle_favorite(),
            Ask::ToggleSubtitles => p.press(essefin_engine::video::player::keys::PlayerKey::Subtitles, false),
            Ask::Tracks(right) => {
                let right = *right;
                self.controls.update(cx, |c, cx| c.open_tracks(right, window, cx));
            }
            Ask::Settings(right) => {
                let right = *right;
                self.gear_rows(window, cx, move |c, rows, window, cx| c.open_menu(tr("Settings"), rows, "settings", right, window, cx));
            }
            Ask::Together(right) => self.open_group(*right, window, cx),
            Ask::Choose(id) => match (id.strip_prefix(PANEL), LOOKS.iter().find(|(look, ..)| *look == id.as_ref())) {
                (Some(id), _) => self.chosen(id, window, cx),
                (_, Some((_, look, _))) => {
                    self.app.set_player_controls(*look);
                    self.dress(cx);
                }
                _ => {
                    p.choose(id.to_string());
                    if self.controls.read(cx).has_menu() {
                        self.gear_rows(window, cx, |c, rows, _, cx| c.renew_gear(rows, cx));
                    }
                }
            },
            Ask::SkipSegment => p.skip_segment(),
            Ask::PlayNext => p.up_next_now(),
            Ask::HideNext => p.hide_up_next(),
            Ask::StopAfter => p.stop_after_this(true),
            Ask::UndoStop => p.stop_after_this(false),
            Ask::NoteChosen if self.here.waits => p.together().play_anyway(),
            Ask::NoteChosen => p.sleep_not_yet(),
            Ask::Answer(id, yes) => p.answer(*id, *yes),
            Ask::Reset => p.reset(),
            Ask::Mini => self.wanted(Wants::MiniPlayer, window, cx),
            Ask::Fullscreen => self.fullscreen(window, cx),
            Ask::Shift(secs) => p.set_subtitle_delay(*secs),
            Ask::ShiftDone => p.open_delay_bar(false),
            Ask::Info(press) => self.info_asked(press, window, cx),
            Ask::Finder(press) => finder::pass(&self.controls.read(cx).finder_view(), &self.player, press, cx),
            Ask::Look(at) => self.look(*at, cx),
            Ask::Mouse { button, double, keys } => self.mouse(*button, *double, keys, window, cx),
            Ask::Wheel { x, y, steps, keys } => {
                if !p.wheel(*x, *y, mods(keys)) {
                    (0..steps.abs()).for_each(|_| self.notch(*steps > 0));
                }
            }
            Ask::Active => p.touched(),
        }
    }

    /// A row of the tracks panel.
    fn chosen(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (kind, value) = id.split_once('/').unwrap_or((id, ""));
        let (p, index) = (&self.player, value.parse::<i32>());
        match (kind, value, index) {
            ("audio", _, Ok(index)) => p.set_audio(index),
            ("subtitle", _, Ok(index)) => p.set_subtitle(index),
            ("second", _, Ok(index)) => p.set_second_subtitle(index),
            ("furigana", which, _) => {
                if let Some((which, _)) = shown::FURIGANA.iter().find(|(_, name)| *name == which) {
                    p.set_furigana(*which);
                }
            }
            ("timing", row, _) => {
                p.timing_chosen(row.into());
                if row == "by-hand" {
                    self.controls.update(cx, |c, cx| c.close_menu(window, cx));
                }
            }
            // (One that does nothing for this subtitle would change those of other videos.)
            ("size", row, _) if self.state.subtitle_size.rows.iter().any(|r| r.id == row && !r.disabled) => p.subtitle_size_chosen(row.into()),
            ("size", ..) => {}
            ("find", ..) => self.wanted(Wants::FindSubtitles, window, cx),
            ("add", ..) => self.pick_subtitles(cx),
            ("group", what, _) => self.group_chosen(what, cx),
            _ => log::warn!("nothing is called {id}"),
        }
    }

    fn pick_subtitles(&self, cx: &mut Context<Self>) {
        let options = PathPromptOptions { files: true, directories: false, multiple: true, prompt: Some(tr("SubAddFile")) };
        let (picked, player) = (cx.prompt_for_paths(options), self.player.clone());
        cx.spawn(async move |_, _| {
            if let Ok(Ok(Some(files))) = picked.await {
                player.add_subtitles(files);
            }
        })
        .detach();
    }

    // ------------------------------------------------------------------ mouse and keys

    /// The wheel over the video, one step up or down.
    fn notch(&self, up: bool) {
        match self.app.player_wheel() {
            PlayerWheel::Volume => self.player.turn_volume(up),
            PlayerWheel::Skip => self.player.skip(if up { 1 } else { -1 }),
            PlayerWheel::Nothing => {}
        }
    }

    /// On the picture: the controls and the cards keep theirs to themselves.
    fn right_click(&self, window: &mut Window, cx: &mut Context<Self>) {
        match self.app.player_right_click() {
            PlayerRightClick::PlayPause => self.player.play_pause(true),
            // (While a title loads there is no gear either.)
            PlayerRightClick::Menu if self.state.cover.is_none() => {
                let at = window.mouse_position();
                self.gear_rows(window, cx, move |c, rows, window, cx| {
                    if !c.has_menu() {
                        c.open_menu_at(tr("Settings"), rows, "settings", at, window, cx);
                    }
                });
            }
            PlayerRightClick::Menu | PlayerRightClick::Nothing => {}
        }
    }

    fn mouse(&mut self, button: MouseButton, double: bool, keys: &Modifiers, window: &mut Window, cx: &mut Context<Self>) {
        let its = match button {
            MouseButton::Left => Mouse::Left,
            MouseButton::Right => Mouse::Right,
            MouseButton::Middle => Mouse::Middle,
            MouseButton::Navigate(NavigationDirection::Back) => Mouse::Back,
            MouseButton::Navigate(NavigationDirection::Forward) => Mouse::Forward,
        };
        self._click = Task::ready(());
        if self.player.mouse(its, double, mods(keys)) {
            return;
        }
        match (its, double) {
            (Mouse::Left, true) => self.fullscreen(window, cx),
            (Mouse::Left, false) => {
                self._click = cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(TWO_CLICKS).await;
                    _ = this.update(cx, |this, _| this.player.play_pause(true));
                });
            }
            (Mouse::Right, _) => self.right_click(window, cx),
            (Mouse::Back, _) => self.back(false, window, cx),
            _ => {}
        }
    }

    /// Comes before everybody else's look at the key.
    fn goes_down(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let held = self.repeats.press(e, cx.background_executor().now());
        // (What mpv heard go up goes down anew for it, also when that was at once.)
        self.held = self.let_go.take_if(|key| *key == e.keystroke.key).is_none() && held;
        let repeats = self.settings.get_bool("main", "enableInputRepeat");
        if self.held && self.controls.read(cx).has_enough(&e.keystroke.key, repeats, window, cx) {
            cx.stop_propagation();
        }
    }

    fn key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // They are letters there, and the field takes them after everybody else had a look.
        if self.controls.read(cx).types(window, cx) && e.keystroke.key != "escape" {
            return;
        }
        // (With Shift too it is the picture, and the player's.)
        let copies = e.keystroke.key == "c" && e.keystroke.modifiers.secondary(cx) && !e.keystroke.modifiers.shift;
        if copies && self.controls.read(cx).info_view().read(cx).state.open {
            cx.stop_propagation();
            return self.copy_info(window, cx);
        }
        let (name, control_focused) = (name(&e.keystroke), !self.controls.focus_handle(cx).is_focused(window));
        self.backspace = name == "backspace";
        if self.player.key_down(Key { name, mods: mods(&e.keystroke.modifiers), repeat: self.held, control_focused }, false) {
            cx.stop_propagation();
        }
    }

    // ------------------------------------------------------------------ pictures and files

    /// The pointer is over this part of the seek bar.
    fn look(&mut self, at: Option<f32>, cx: &mut Context<Self>) {
        self.here.look = at;
        let preview = shown::preview(&self.state, &self.here);
        let kept = preview.as_ref().and_then(|p| self.sheets.iter().find(|(url, _)| *url == p.url).cloned());
        let missing = preview.filter(|_| kept.is_none());
        self.here.sheet = kept;
        self.show(cx);
        let (Some(p), Some(client)) = (missing, self.here.client.clone()) else { return };
        let coming = self.coming.as_ref().map(|(url, _)| url.as_str());
        if !asks(&p.url, coming, self.failed.get(&p.url).copied(), Instant::now()) {
            return;
        }
        let picture = Gallery::whole(Source { client, url: p.url.clone(), width: p.width }, cx);
        let url = p.url.clone();
        let task = cx.spawn(async move |this, cx| {
            let sheet = picture.await;
            _ = this.update(cx, |this, cx| {
                this.coming = None;
                let Some(sheet) = sheet else {
                    this.failed.insert(p.url, Instant::now());
                    return;
                };
                this.sheets.push((p.url, sheet));
                if this.sheets.len() > SHEETS {
                    cx.drop_image(this.sheets.remove(0).1, None);
                }
                this.look(this.here.look, cx);
            });
        });
        self.coming = Some((url, task));
    }

    fn hangs(&mut self, files: &ExternalPaths, cx: &mut Context<Self>) {
        if self.here.drop.is_none() {
            self.here.drop = Some(dropped(files.paths()));
            self.show(cx);
        }
    }

    fn falls(&mut self, files: &ExternalPaths, cx: &mut Context<Self>) {
        self.player.add_subtitles(files.paths().iter().filter(|f| takes(f)).cloned().collect());
        self.here.drop = None;
        self.show(cx);
    }

    // ------------------------------------------------------------------ what the engine is to know

    fn tell_around(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tell_window(window, cx);
        self.tell_outside(window, cx);
        self.place_notes(window, cx);
        let middle = window.bounds().center().map(|v| (f32::from(v) * window.scale_factor()) as i32);
        self.middle.set(middle.x, middle.y);
        let small = self.small.as_ref().filter(|s| s.there).map(|s| s.view.read(cx).clearance());
        let c = self.controls.read(cx);
        let now = Around {
            fullscreen: window.is_fullscreen(),
            controls: small.map_or(c.shown(), |(taken, _)| taken > 0.),
            clearance: small.unwrap_or(c.clearance()),
            menu: small.is_none() && (c.has_menu() || self.covered),
            mini: self.here.mini,
            touch: false,
            statistics: false,
            timing: c.has_timing(),
            lines: small.is_none(),
        };
        if now != self.told {
            self.told = now;
            self.player.around(now);
        }
    }
}

impl Render for PlayerPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let gone = self.here.drop.is_some() && !cx.has_active_drag();
        if gone || self.here.fullscreen != window.is_fullscreen() {
            self.here.fullscreen = window.is_fullscreen();
            self.here.drop = self.here.drop.take().filter(|_| !gone);
            // (Not from within the drawing: it would never end.)
            let this = cx.weak_entity();
            cx.defer(move |cx| _ = this.update(cx, |this, cx| this.show(cx)));
        }
        self.tell_window(window, cx);
        // (What is not deferred lies under the video.)
        let over = div().relative().size_full().child(self.lines.clone()).child(self.controls.clone());
        div()
            .id("player-page")
            .relative()
            .size_full()
            .capture_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| this.goes_down(e, window, cx)))
            .capture_key_up(cx.listener(|this, e: &KeyUpEvent, _, cx| this.repeats.release(e, cx.background_executor().now())))
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| this.key(e, window, cx)))
            .on_key_up(cx.listener(|this, e: &KeyUpEvent, _, cx| {
                if this.player.key_up(name(&e.keystroke), mods(&e.keystroke.modifiers)) {
                    this.let_go = Some(e.keystroke.key.clone());
                    cx.stop_propagation();
                }
            }))
            .on_drag_move(cx.listener(|this, e: &DragMoveEvent<ExternalPaths>, _, cx| {
                let files = e.drag(cx).clone();
                this.hangs(&files, cx);
            }))
            .on_drop(cx.listener(|this, files: &ExternalPaths, _, cx| this.falls(files, cx)))
            .when(self.open(), |d| d.children(self.spot.as_ref().map(Spot::place)).child(deferred(over)))
    }
}

impl Focusable for PlayerPage {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.controls.focus_handle(cx)
    }
}
