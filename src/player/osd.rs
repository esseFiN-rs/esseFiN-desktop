//! What the controls show, and what they are asked for. Both sets of controls draw the same
//! [`Osd`] and send the same [`Ask`], so neither can lack something the other has.

use std::sync::Arc;

use gpui_kit::{Modifiers, MouseButton, RenderImage, SharedString};

use super::fit::Has;
use super::info::Press;
use super::offers::{Drop, Note, Question, Skip, UpNext};
use super::signs::Cover;
use super::tracks::Tracks;

/// Everything that is on the controls, ready to be drawn.
#[derive(Clone, Default)]
pub struct Osd {
    pub title: SharedString,
    pub sub: SharedString,
    /// A line of its own under the title.
    pub secondary: SharedString,
    /// While something is fetched for this title.
    pub fetching: SharedString,
    /// None: this title cannot be a favourite.
    pub favourite: Option<bool>,
    /// Until its first picture is there.
    pub cover: Option<Cover>,
    pub paused: bool,
    /// It waits for data.
    pub buffering: bool,
    /// The next title was asked for, and takes its time already.
    pub loading: bool,
    /// How much black lies over the video, 0 to 1.
    pub dim: f32,
    pub can_seek: bool,
    /// How far it is, 0 to 1. None: nobody knows how long it is.
    pub at: Option<f32>,
    pub position: SharedString,
    /// How long it is, or how much is left.
    pub duration: SharedString,
    /// How long it is, whatever `duration` says.
    pub whole: SharedString,
    pub show_remaining: bool,
    pub ends_at: SharedString,
    pub chapter: SharedString,
    /// Where chapters begin, 0 to 1.
    pub chapters: Vec<f32>,
    pub segments: Vec<(f32, f32)>,
    pub buffered: Vec<(f32, f32)>,
    /// What there is to say about the place under the pointer.
    pub bubble: Bubble,
    /// 0 to 100, or more where it may be louder than the file.
    pub volume: f64,
    pub volume_max: f64,
    pub muted: bool,
    pub skip_back: u32,
    pub skip_forward: u32,
    pub has: Has,
    /// Something stands before or after it in the queue.
    pub previous: bool,
    pub next: bool,
    pub subtitles_on: bool,
    pub tracks: Tracks,
    /// The subtitles are being moved by hand.
    pub shift: Option<Shift>,
    pub skip: Option<Skip>,
    /// "Skipped Intro", for a moment.
    pub skipped: SharedString,
    pub up_next: Option<UpNext>,
    pub note: Option<Note>,
    pub question: Option<Question>,
    pub drop: Option<Drop>,
    /// This player is in a group of the server.
    pub together: bool,
    pub fullscreen: bool,
}

/// How far the subtitles were moved.
#[derive(Clone, Default, PartialEq)]
pub struct Shift {
    pub secs: f64,
    /// "+0.5 s"
    pub text: SharedString,
    /// The slider goes so far to both sides.
    pub limit: f64,
}

#[derive(Clone, Default)]
pub struct Bubble {
    pub time: SharedString,
    /// What is left from there.
    pub remaining: SharedString,
    pub chapter: SharedString,
    /// Its room is kept before it is there.
    pub expects_picture: bool,
    pub picture: Option<Tile>,
    /// Height by width of the pictures. None: not known yet.
    pub aspect: Option<f32>,
}

/// A picture, or one of many in a sheet.
#[derive(Clone)]
pub struct Tile {
    pub sheet: Arc<RenderImage>,
    /// Column, row, and how many of both the sheet has.
    pub place: (u32, u32, u32, u32),
}

/// What somebody wants of the player.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    PlayPause,
    /// Ends it.
    Stop,
    /// Back to the pages. It ends, or goes on small, as was chosen.
    Back,
    /// To this part of the whole.
    SeekTo(f32),
    /// By the skip length, back or forward.
    Skip(Side),
    Previous,
    Next,
    ToggleMute,
    /// A place on the slider, 0 to 1.
    Volume(f32),
    /// One notch.
    Louder(bool),
    ToggleRemaining,
    ToggleFavourite,
    ToggleSubtitles,
    /// A menu whose right edge stands here.
    Tracks(f32),
    Settings(f32),
    Together(f32),
    /// The row of a menu with this id.
    Choose(SharedString),
    SkipSegment,
    /// The next title, now.
    PlayNext,
    HideNext,
    /// Playback ends with this title, or not after all.
    StopAfter,
    UndoStop,
    /// The button of the note.
    NoteChosen,
    /// To the question with this number.
    Answer(u64, bool),
    Reset,
    Mini,
    Fullscreen,
    /// The subtitles this many seconds later than in their file.
    Shift(f64),
    /// No more moving by hand.
    ShiftDone,
    /// Something on the playback info.
    Info(Press),
    /// Something in "Find subtitles".
    Finder(super::finder::Press),
    /// The pointer is over this part of the seek bar, or left it.
    Look(Option<f32>),
    /// A click on the picture.
    Mouse { button: MouseButton, double: bool, keys: Modifiers },
    /// The wheel over the picture, in pixels, and how many steps of the volume that is.
    Wheel { x: f32, y: f32, steps: i32, keys: Modifiers },
    /// Nothing, but somebody is there.
    Active,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Back,
    Forward,
}
