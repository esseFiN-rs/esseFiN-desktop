//! The media controls of Linux desktops: panels, media keys and headphone buttons speak to a player
//! over the message bus (MPRIS).

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use essefin_engine::api::models::BaseItemKind;
use essefin_engine::runtime;
use essefin_engine::video::queue::RepeatMode;
use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use zbus::object_server::SignalEmitter;
use zbus::{Connection, ObjectPath, OwnedVariant, Variant};

use super::bus::Bus;
use super::media::{Command, Shown};

const PATH: &str = "/org/mpris/MediaPlayer2";
const NAME: &str = "org.mpris.MediaPlayer2.essefin";
const NO_TRACK: &str = "/org/mpris/MediaPlayer2/TrackList/NoTrack";
const SLOWEST: f64 = 0.25;
const FASTEST: f64 = 2.;
/// The time goes on by itself; further than this it was moved.
const JUMP: f64 = 2.;

/// What the bus is asked for, any time.
#[derive(Default)]
struct State {
    shown: Shown,
    /// In seconds.
    at: f64,
    /// Counts what played.
    track: u64,
}

type Shared = Arc<Mutex<State>>;

fn lock(state: &Shared) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

fn micros(secs: f64) -> i64 {
    (secs * 1e6) as i64
}

/// The address of a file.
fn address(file: &Path) -> String {
    let path = file.to_string_lossy();
    let parts: Vec<String> = path.split('/').map(essefin_engine::api::encode_path).collect();
    format!("file://{}", parts.join("/"))
}

impl State {
    fn stopped(&self) -> bool {
        self.shown.item.is_none()
    }

    fn status(&self) -> &'static str {
        match (self.stopped(), self.shown.paused) {
            (true, _) => "Stopped",
            (_, true) => "Paused",
            (_, false) => "Playing",
        }
    }

    fn repeats(&self) -> &'static str {
        match self.shown.repeat {
            RepeatMode::RepeatNone => "None",
            RepeatMode::RepeatOne => "Track",
            RepeatMode::RepeatAll => "Playlist",
        }
    }

    fn is_music(&self) -> bool {
        self.shown.item.as_ref().is_some_and(|i| i.r#type == Some(BaseItemKind::Audio))
    }

    fn id(&self) -> String {
        if self.stopped() { NO_TRACK.into() } else { format!("/org/mpris/MediaPlayer2/Track/{}", self.track) }
    }

    /// DESK-211.
    fn metadata(&self) -> Vec<(&'static str, Variant<'static>)> {
        let id = ObjectPath::try_from(self.id()).expect("the path is made of its letters");
        let mut all = vec![("mpris:trackid", Variant::from(id))];
        let Some(item) = &self.shown.item else { return all };
        let text = |s: &Option<String>| s.clone().filter(|s| !s.is_empty());
        let mut say = |key, value: Option<Variant<'static>>| all.extend(value.map(|v| (key, v)));
        say("xesam:title", Some(item.name.clone().unwrap_or_default().into()));
        say("mpris:length", Some(micros(self.shown.length)).filter(|l| *l > 0).map(Variant::from));
        say("mpris:artUrl", self.shown.picture.as_deref().map(|p| address(p).into()));
        let year = item.production_year.map(|y| y.to_string().into());
        match item.r#type {
            Some(BaseItemKind::Audio) => {
                say("xesam:artist", item.artists.clone().filter(|a| !a.is_empty()).map(Variant::from));
                say("xesam:albumArtist", text(&item.album_artist).map(|a| vec![a].into()));
                say("xesam:album", text(&item.album).map(Variant::from));
                say("xesam:trackNumber", item.index_number.map(Variant::from));
                say("xesam:contentCreated", year);
            }
            Some(BaseItemKind::Episode) => {
                say("xesam:artist", text(&item.series_name).map(|s| vec![s].into()));
                say("xesam:album", text(&item.season_name).map(Variant::from));
                say("xesam:trackNumber", item.index_number.map(Variant::from));
            }
            Some(BaseItemKind::Movie) => say("xesam:contentCreated", year),
            _ => {}
        }
        all
    }

    fn can(&self) -> [bool; 4] {
        [!self.stopped(), self.shown.next, self.shown.previous, self.shown.can_seek]
    }
}

struct Root(Shared, UnboundedSender<Command>);

#[zbus::interface(name = "org.mpris.MediaPlayer2")]
impl Root {
    fn raise(&self) {
        _ = self.1.unbounded_send(Command::Raise);
    }
    fn quit(&self) {}
    #[zbus(property)]
    fn can_quit(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn can_raise(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn can_set_fullscreen(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn fullscreen(&self) -> bool {
        lock(&self.0).shown.fullscreen
    }
    #[zbus(property)]
    fn set_fullscreen(&mut self, on: bool) {
        _ = self.1.unbounded_send(Command::Fullscreen(on));
    }
    #[zbus(property)]
    fn has_track_list(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn identity(&self) -> &str {
        crate::NAME
    }
    #[zbus(property)]
    fn desktop_entry(&self) -> &str {
        "essefin"
    }
    #[zbus(property)]
    fn supported_uri_schemes(&self) -> Vec<String> {
        Vec::new()
    }
    #[zbus(property)]
    fn supported_mime_types(&self) -> Vec<String> {
        Vec::new()
    }
}

struct Player(Shared, UnboundedSender<Command>);

impl Player {
    fn now(&self) -> MutexGuard<'_, State> {
        lock(&self.0)
    }
    fn send(&self, command: Command) {
        _ = self.1.unbounded_send(command);
    }
}

#[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
impl Player {
    fn next(&self) {
        self.send(Command::Next);
    }
    fn previous(&self) {
        self.send(Command::Previous);
    }
    fn pause(&self) {
        self.send(Command::Pause);
    }
    fn play_pause(&self) {
        self.send(Command::PlayPause);
    }
    fn stop(&self) {
        self.send(Command::Stop);
    }
    fn play(&self) {
        self.send(Command::Play);
    }
    /// By so much, in microseconds.
    fn seek(&self, offset: i64) {
        let to = {
            let now = self.now();
            (now.at + offset as f64 / 1e6).clamp(0., now.shown.length.max(0.))
        };
        self.send(Command::SeekTo(to));
    }
    /// For another title than the one that plays by now it means nothing.
    fn set_position(&self, track: ObjectPath<'_>, position: i64) {
        let meant = {
            let now = self.now();
            track.as_str() == now.id() && (0..=micros(now.shown.length)).contains(&position)
        };
        if meant {
            self.send(Command::SeekTo(position as f64 / 1e6));
        }
    }
    fn open_uri(&self, _uri: String) {}

    #[zbus(signal)]
    async fn seeked(emitter: &SignalEmitter<'_>, position: i64) -> zbus::Result<()>;

    #[zbus(property)]
    fn playback_status(&self) -> &str {
        self.now().status()
    }
    #[zbus(property)]
    fn loop_status(&self) -> &str {
        self.now().repeats()
    }
    #[zbus(property)]
    fn set_loop_status(&mut self, how: String) {
        self.send(Command::Repeat(match how.as_str() {
            "Track" => RepeatMode::RepeatOne,
            "Playlist" => RepeatMode::RepeatAll,
            _ => RepeatMode::RepeatNone,
        }));
    }
    #[zbus(property)]
    fn rate(&self) -> f64 {
        self.now().shown.speed
    }
    #[zbus(property)]
    fn set_rate(&mut self, speed: f64) {
        // (0 would be a pause, says the standard, and is not to be asked for.)
        if speed > 0. {
            self.send(Command::Speed(speed.clamp(SLOWEST, FASTEST)));
        }
    }
    #[zbus(property)]
    fn minimum_rate(&self) -> f64 {
        SLOWEST
    }
    #[zbus(property)]
    fn maximum_rate(&self) -> f64 {
        FASTEST
    }
    #[zbus(property)]
    fn shuffle(&self) -> bool {
        self.now().shown.shuffled
    }
    #[zbus(property)]
    fn set_shuffle(&mut self, on: bool) {
        // Films are not shuffled (DESK-210).
        if self.now().is_music() {
            self.send(Command::Shuffle(on));
        }
    }
    #[zbus(property)]
    fn metadata(&self) -> HashMap<String, OwnedVariant> {
        let all = self.now().metadata();
        all.into_iter().filter_map(|(key, value)| Some((key.to_owned(), OwnedVariant::try_from(value).ok()?))).collect()
    }
    #[zbus(property)]
    fn volume(&self) -> f64 {
        self.now().shown.volume
    }
    #[zbus(property)]
    fn set_volume(&mut self, volume: f64) {
        self.send(Command::Volume((volume.clamp(0., 1.) * 100.).round()));
    }
    #[zbus(property(emits_changed_signal = "false"))]
    fn position(&self) -> i64 {
        micros(self.now().at)
    }
    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        self.now().shown.next
    }
    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        self.now().shown.previous
    }
    #[zbus(property)]
    fn can_play(&self) -> bool {
        !self.now().stopped()
    }
    #[zbus(property)]
    fn can_pause(&self) -> bool {
        !self.now().stopped()
    }
    #[zbus(property)]
    fn can_seek(&self) -> bool {
        self.now().shown.can_seek
    }
    #[zbus(property)]
    fn can_control(&self) -> bool {
        !self.now().stopped()
    }
}

/// What the bus is told of its own accord.
#[derive(Clone, Copy, Debug, PartialEq)]
enum News {
    Status,
    Metadata,
    Volume,
    Speed,
    Shuffle,
    Repeat,
    Can,
    Fullscreen,
    Seeked,
}

/// Is on the bus until it is dropped.
pub struct Mpris {
    state: Shared,
    news: UnboundedSender<News>,
}

impl Mpris {
    /// Without a bus nothing is shown anywhere, and nothing commands.
    pub fn new(bus: Bus) -> (Self, UnboundedReceiver<Command>) {
        let state = Shared::default();
        let (commands, wanted) = unbounded();
        let (news, mut told) = unbounded();
        let there = state.clone();
        runtime::handle().spawn(async move {
            let connection = match join(&bus, there, commands).await {
                Ok(connection) => connection,
                Err(e) => return log::warn!("the media keys and panels of the desktop do not reach the player: {e}"),
            };
            while let Ok(news) = told.recv().await {
                if let Err(e) = tell(&connection, news).await {
                    log::debug!("the desktop's panels: {e}");
                }
            }
        });
        (Self { state, news }, wanted)
    }

    pub fn show(&self, now: Shown) {
        let changed = {
            let mut state = lock(&self.state);
            if state.shown == now {
                return;
            }
            let other = |a: &Shown, b: &Shown| a.entry != b.entry || a.item.as_ref().map(|i| &i.id) != b.item.as_ref().map(|i| &i.id);
            let track = state.track + u64::from(other(&state.shown, &now));
            let at = if track == state.track { state.at } else { 0. };
            let before = std::mem::replace(&mut *state, State { shown: now, at, track });
            let (a, b) = (&before, &*state);
            [
                (News::Metadata, a.metadata() != b.metadata()),
                (News::Can, a.can() != b.can()),
                (News::Status, a.status() != b.status()),
                (News::Volume, a.shown.volume != b.shown.volume),
                (News::Speed, a.shown.speed != b.shown.speed),
                (News::Shuffle, a.shown.shuffled != b.shown.shuffled),
                (News::Repeat, a.shown.repeat != b.shown.repeat),
                (News::Fullscreen, a.shown.fullscreen != b.shown.fullscreen),
            ]
        };
        for (news, _) in changed.into_iter().filter(|(_, is_so)| *is_so) {
            _ = self.news.unbounded_send(news);
        }
    }

    /// Where it plays, in seconds.
    pub fn at(&self, at: f64) {
        let before = std::mem::replace(&mut lock(&self.state).at, at);
        if (at - before).abs() > JUMP {
            _ = self.news.unbounded_send(News::Seeked);
        }
    }
}

async fn join(bus: &Bus, state: Shared, commands: UnboundedSender<Command>) -> zbus::Result<Connection> {
    let (root, player) = (Root(state.clone(), commands.clone()), Player(state, commands));
    let connection = bus.builder().serve_at(PATH, root).serve_at(PATH, player).build().await?;
    if connection.is_bus() {
        // The second one that runs has a name of its own, as the standard has it.
        if connection.request_name(NAME).await.is_err() {
            connection.request_name(format!("{NAME}.instance{}", std::process::id())).await?;
        }
    }
    Ok(connection)
}

async fn tell(connection: &Connection, news: News) -> zbus::Result<()> {
    let server = connection.object_server();
    let there = server.interface::<_, Player>(PATH).await?;
    let (to, player) = (there.signal_emitter(), there.get().await);
    match news {
        News::Status => player.playback_status_changed(to).await?,
        News::Metadata => player.metadata_changed(to).await?,
        News::Volume => player.volume_changed(to).await?,
        News::Speed => player.rate_changed(to).await?,
        News::Shuffle => player.shuffle_changed(to).await?,
        News::Repeat => player.loop_status_changed(to).await?,
        News::Can => {
            player.can_control_changed(to).await?;
            player.can_play_changed(to).await?;
            player.can_pause_changed(to).await?;
            player.can_go_next_changed(to).await?;
            player.can_go_previous_changed(to).await?;
            player.can_seek_changed(to).await?;
        }
        News::Fullscreen => {
            let root = server.interface::<_, Root>(PATH).await?;
            root.get().await.fullscreen_changed(root.signal_emitter()).await?;
        }
        News::Seeked => {
            let at = player.position();
            Player::seeked(to, at).await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use essefin_engine::api::models::BaseItemDto;
    use futures_util::StreamExt as _;
    use zbus::MessageStream;

    use super::*;
    use crate::system::bus::pair;

    const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
    const ROOT: &str = "org.mpris.MediaPlayer2";
    const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

    /// A desktop's panel.
    struct Panel {
        mpris: Mpris,
        commands: UnboundedReceiver<Command>,
        there: Connection,
        heard: MessageStream,
    }

    fn wait<T>(what: impl Future<Output = T>) -> T {
        runtime::handle().block_on(async { tokio::time::timeout(Duration::from_secs(2), what).await }).expect("an answer in time")
    }

    impl Panel {
        fn new() -> Self {
            let (bus, ends) = pair::bus();
            let (mpris, commands) = Mpris::new(bus);
            let there = ends.next(|b| b).unwrap();
            let heard = MessageStream::from(&there);
            Self { mpris, commands, there, heard }
        }
        fn does(&self, interface: &str, method: &str) {
            wait(self.there.call_method(Some(NAME), PATH, Some(interface), method, &())).unwrap();
        }
        fn all(&self, interface: &str) -> HashMap<String, OwnedVariant> {
            let answer = wait(self.there.call_method(Some(NAME), PATH, Some(PROPERTIES), "GetAll", &(interface,))).unwrap();
            answer.body().deserialize().unwrap()
        }
        fn set(&self, interface: &str, name: &str, value: Variant<'_>) {
            wait(self.there.call_method(Some(NAME), PATH, Some(PROPERTIES), "Set", &(interface, name, value))).unwrap();
        }
        fn hears(&mut self, command: Command) {
            assert_eq!(wait(self.commands.recv()).unwrap(), command);
        }
        /// The next signal of this name, and for changes the names of what changed.
        fn signal(&mut self, name: &str) -> Vec<String> {
            let heard = &mut self.heard;
            wait(async {
                loop {
                    let message = heard.next().await.unwrap().unwrap();
                    if message.header().member().is_some_and(|m| m == name) {
                        let changed = message.body().deserialize::<(String, HashMap<String, OwnedVariant>, Vec<String>)>();
                        break changed.map(|(_, all, _)| all.into_keys().collect()).unwrap_or_default();
                    }
                }
            })
        }
        /// Everything that changes until this did.
        fn until(&mut self, what: &str) {
            while !self.signal("PropertiesChanged").iter().any(|name| name == what) {}
        }
    }

    fn film() -> Shown {
        let item = BaseItemDto { id: Some("f".into()), name: Some("Film".into()), r#type: Some(BaseItemKind::Movie), production_year: Some(2024), ..Default::default() };
        Shown { item: Some(Arc::new(item)), length: 90.5, can_seek: true, next: true, ..Default::default() }
    }

    fn text(value: &OwnedVariant) -> &str {
        value.downcast_ref().unwrap()
    }

    #[test]
    fn a_panel_reads_what_plays() {
        let mut panel = Panel::new();
        assert_eq!(text(&panel.all(PLAYER)["PlaybackStatus"]), "Stopped");
        assert_eq!(text(&panel.all(ROOT)["Identity"]), "esseFiN");
        panel.mpris.show(Shown { picture: Some("/a folder/ü".into()), ..film() });
        panel.until("PlaybackStatus");
        let all = panel.all(PLAYER);
        assert_eq!((text(&all["PlaybackStatus"]), text(&all["LoopStatus"])), ("Playing", "None"));
        assert!(all["CanGoNext"].downcast_ref::<bool>().unwrap() && !all["CanGoPrevious"].downcast_ref::<bool>().unwrap());
        let about: HashMap<String, OwnedVariant> = all["Metadata"].try_clone().unwrap().try_into().unwrap();
        assert_eq!((text(&about["xesam:title"]), text(&about["xesam:contentCreated"])), ("Film", "2024"));
        assert_eq!(about["mpris:length"].downcast_ref::<i64>().unwrap(), 90_500_000);
        assert_eq!(text(&about["mpris:artUrl"]), "file:///a%20folder/%C3%BC");
        panel.mpris.show(Shown::default());
        panel.until("PlaybackStatus");
        assert_eq!(text(&panel.all(PLAYER)["PlaybackStatus"]), "Stopped");
    }

    #[test]
    fn an_episode_is_by_its_series_and_a_song_by_its_artists() {
        let of = |item: BaseItemDto| State { shown: Shown { item: Some(Arc::new(item)), ..Default::default() }, ..Default::default() }.metadata();
        let has = |all: &[(&str, Variant)], key: &str, value: Variant| assert!(all.contains(&(key, value.try_clone().unwrap())), "{key} {value:?} in {all:?}");
        let episode = of(BaseItemDto {
            r#type: Some(BaseItemKind::Episode),
            series_name: Some("Series".into()),
            season_name: Some("Season 1".into()),
            index_number: Some(4),
            ..Default::default()
        });
        has(&episode, "xesam:artist", vec!["Series".to_owned()].into());
        has(&episode, "xesam:album", "Season 1".to_owned().into());
        has(&episode, "xesam:trackNumber", 4.into());
        let song = of(BaseItemDto {
            r#type: Some(BaseItemKind::Audio),
            artists: Some(vec!["A".into(), "B".into()]),
            album_artist: Some("C".into()),
            album: Some("Album".into()),
            ..Default::default()
        });
        has(&song, "xesam:artist", vec!["A".to_owned(), "B".to_owned()].into());
        has(&song, "xesam:albumArtist", vec!["C".to_owned()].into());
    }

    #[test]
    fn buttons_and_keys_command() {
        let mut panel = Panel::new();
        panel.mpris.show(film());
        for (method, command) in [
            ("Play", Command::Play),
            ("Pause", Command::Pause),
            ("PlayPause", Command::PlayPause),
            ("Stop", Command::Stop),
            ("Next", Command::Next),
            ("Previous", Command::Previous),
        ] {
            panel.does(PLAYER, method);
            panel.hears(command);
        }
        panel.does(ROOT, "Raise");
        panel.hears(Command::Raise);
        panel.set(ROOT, "Fullscreen", true.into());
        panel.hears(Command::Fullscreen(true));
        panel.set(PLAYER, "Volume", 0.5.into());
        panel.hears(Command::Volume(50.));
        panel.set(PLAYER, "Rate", 9.0.into());
        panel.hears(Command::Speed(2.));
        panel.set(PLAYER, "LoopStatus", "Track".into());
        panel.hears(Command::Repeat(RepeatMode::RepeatOne));
        // Not for a film.
        panel.set(PLAYER, "Shuffle", true.into());
        panel.does(PLAYER, "Stop");
        panel.hears(Command::Stop);
    }

    #[test]
    fn a_place_is_only_for_the_title_it_was_meant_for() {
        let mut panel = Panel::new();
        panel.mpris.show(film());
        panel.mpris.at(10.);
        wait(panel.there.call_method(Some(NAME), PATH, Some(PLAYER), "Seek", &(-20_000_000_i64,))).unwrap();
        panel.hears(Command::SeekTo(0.));
        wait(panel.there.call_method(Some(NAME), PATH, Some(PLAYER), "Seek", &(500_000_000_i64,))).unwrap();
        panel.hears(Command::SeekTo(90.5));
        let go = |track: &str, to: i64| {
            let track = ObjectPath::try_from(track.to_owned()).unwrap();
            wait(panel.there.call_method(Some(NAME), PATH, Some(PLAYER), "SetPosition", &(track, to))).unwrap();
        };
        go("/org/mpris/MediaPlayer2/Track/9", 5_000_000);
        go("/org/mpris/MediaPlayer2/Track/1", 91_000_000);
        go("/org/mpris/MediaPlayer2/Track/1", 5_000_000);
        panel.hears(Command::SeekTo(5.));
    }

    #[test]
    fn a_jump_is_told_and_the_time_that_goes_on_is_not() {
        let mut panel = Panel::new();
        panel.mpris.show(film());
        // (What is told is read only then: late, it would be that of the pause.)
        panel.until("PlaybackStatus");
        for at in [0.2, 0.4, 2.3] {
            panel.mpris.at(at);
        }
        assert_eq!(panel.all(PLAYER)["Position"].downcast_ref::<i64>().unwrap(), 2_300_000);
        panel.mpris.at(40.);
        panel.mpris.show(Shown { paused: true, ..film() });
        let heard = &mut panel.heard;
        let mut jumps = 0;
        wait(async {
            while let Some(Ok(message)) = heard.next().await {
                let name = message.header().member().map(|m| m.to_string());
                if name.as_deref() == Some("Seeked") {
                    assert_eq!(message.body().deserialize::<i64>().unwrap(), 40_000_000);
                    jumps += 1;
                }
                let changed = message.body().deserialize::<(String, HashMap<String, OwnedVariant>, Vec<String>)>();
                if changed.is_ok_and(|(_, all, _)| all.get("PlaybackStatus").is_some_and(|status| text(status) == "Paused")) {
                    break;
                }
            }
        });
        assert_eq!(jumps, 1);
    }

    #[test]
    fn what_stays_the_same_is_not_told_again() {
        let panel = Panel::new();
        let told = |panel: &Panel, now: Shown| {
            let (news, mut heard) = unbounded();
            let mpris = Mpris { state: panel.mpris.state.clone(), news };
            mpris.show(now);
            drop(mpris);
            std::iter::from_fn(move || heard.try_recv().ok()).collect::<Vec<_>>()
        };
        assert_eq!(told(&panel, film()), [News::Metadata, News::Can, News::Status]);
        assert_eq!(told(&panel, film()), []);
        assert_eq!(told(&panel, Shown { paused: true, ..film() }), [News::Status]);
        assert_eq!(told(&panel, Shown { paused: true, volume: 0.3, ..film() }), [News::Volume]);
        // The same film once more is another title.
        assert_eq!(told(&panel, Shown { paused: true, volume: 0.3, entry: Some("2".into()), ..film() }), [News::Metadata]);
    }

    #[test]
    fn it_leaves_the_bus_with_the_player() {
        let Panel { mpris, commands, mut heard, .. } = Panel::new();
        drop((mpris, commands));
        wait(async { while heard.next().await.is_some_and(|m| m.is_ok()) {} });
    }
}
