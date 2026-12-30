//! The player as people see it. The video, and everything that is decided about it, are the engine's.
//!
//! Nothing opens it yet.
#![allow(dead_code, unused_imports)]

mod button;
mod controls;
mod fit;
mod glide;
mod glyphs;
mod menu;
mod minimal;
mod offers;
mod osd;
mod over;
mod presence;
mod rail;
mod scroll_bar;
#[cfg(test)]
mod seen;
mod signs;
mod style;
mod tracks;

pub use controls::Controls;
pub use fit::Has;
pub use menu::Row;
pub use offers::{Drop, Note, Question, Skip, UpNext};
pub use osd::{Ask, Bubble, Osd, Side, Tile};
pub use presence::bind_keys;
pub use signs::{Cover, Level as Loudness};
pub use tracks::{Level, Line, Tracks};
