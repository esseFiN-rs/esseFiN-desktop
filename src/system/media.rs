//! What plays, for the system: its panels show it, and its media keys and the buttons of
//! headphones command it.

use std::path::PathBuf;
use std::sync::Arc;

use essefin_engine::api::models::BaseItemDto;
use essefin_engine::video::player::PlayerState;
use essefin_engine::video::queue::{RepeatMode, ShuffleMode};

/// What the system, or a media key of the window, wants of the player.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    Play,
    Pause,
    PlayPause,
    Stop,
    Next,
    Previous,
    Forward,
    Rewind,
    /// In seconds.
    SeekTo(f64),
    /// In percent.
    Volume(f64),
    Speed(f64),
    Repeat(RepeatMode),
    Shuffle(bool),
    /// The window comes to the front.
    Raise,
    Fullscreen(bool),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    /// None: nothing plays.
    pub item: Option<Arc<BaseItemDto>>,
    /// Its place in the queue: the same item may come twice.
    pub entry: Option<String>,
    /// A file, because the server gives its pictures only to us.
    pub picture: Option<PathBuf>,
    pub paused: bool,
    /// In seconds; 0: not known.
    pub length: f64,
    pub can_seek: bool,
    pub next: bool,
    pub previous: bool,
    pub repeat: RepeatMode,
    pub shuffled: bool,
    /// 0 to 1; what is louder than 100 % is 1 too.
    pub volume: f64,
    pub speed: f64,
    pub fullscreen: bool,
}

impl Default for Shown {
    fn default() -> Self {
        Self {
            item: None,
            entry: None,
            picture: None,
            paused: false,
            length: 0.,
            can_seek: false,
            next: false,
            previous: false,
            repeat: RepeatMode::default(),
            shuffled: false,
            volume: 1.,
            speed: 1.,
            fullscreen: false,
        }
    }
}

impl Shown {
    pub fn of(state: &PlayerState, picture: Option<PathBuf>, fullscreen: bool) -> Self {
        let playing = state.playing.as_ref();
        let volume = if state.volume.muted { 0. } else { state.volume.percent / 100. };
        Self {
            item: playing.map(|p| p.item.clone()),
            entry: playing.and_then(|p| p.queue_id.clone()),
            picture: picture.filter(|_| playing.is_some()),
            paused: state.paused,
            length: playing.map_or(0., |p| p.length),
            can_seek: playing.is_some_and(|p| p.can_seek && p.length > 0.),
            next: playing.is_some() && state.queue.next,
            previous: playing.is_some() && state.queue.previous,
            repeat: state.queue.repeat,
            shuffled: state.queue.shuffle == ShuffleMode::Shuffle,
            volume: volume.clamp(0., 1.),
            speed: state.speed,
            fullscreen,
        }
    }
}

#[cfg(test)]
mod tests {
    use essefin_engine::video::player::{Playing, Queue, Volume};

    use super::*;

    fn playing() -> PlayerState {
        let playing = Playing { length: 60., can_seek: true, queue_id: Some("q1".into()), ..Default::default() };
        PlayerState {
            playing: Some(Arc::new(playing)),
            speed: 1.5,
            volume: Volume { percent: 80., max: 400., ..Default::default() },
            queue: Queue { next: true, ..Default::default() },
            ..Default::default()
        }
    }

    #[test]
    fn it_shows_what_plays() {
        let now = Shown::of(&playing(), Some("/p".into()), true);
        assert!(now.item.is_some() && now.can_seek && now.next && !now.previous && !now.paused && now.fullscreen);
        assert_eq!((now.length, now.volume, now.speed, now.picture), (60., 0.8, 1.5, Some("/p".into())));
    }

    #[test]
    fn nothing_that_plays_has_no_picture_and_no_next() {
        let now = Shown::of(&PlayerState { playing: None, ..playing() }, Some("/p".into()), false);
        assert!(now.item.is_none() && now.picture.is_none() && !now.next && !now.can_seek && now.length == 0.);
    }

    #[test]
    fn louder_than_all_is_all_and_muted_is_nothing() {
        let with = |percent, muted| Shown::of(&PlayerState { volume: Volume { percent, muted, ..Default::default() }, ..playing() }, None, false).volume;
        assert_eq!((with(250., false), with(80., true)), (1., 0.));
    }
}
