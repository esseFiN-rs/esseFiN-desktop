//! The player as people see it. The video, and everything that is decided about it, are the engine's.
#![allow(dead_code, unused_imports)]

mod button;
mod controls;
mod ends;
mod field;
mod finder;
mod fit;
mod glide;
mod glyphs;
mod info;
mod material;
mod menu;
mod mini;
mod minimal;
mod offers;
mod osd;
mod over;
mod page;
mod presence;
mod rail;
mod scroll_bar;
#[cfg(test)]
mod seen;
mod shift;
mod shown;
mod signs;
mod style;
mod tracks;
mod video;

pub use controls::Controls;
pub use ends::finish;
pub use fit::Has;
pub use menu::Row;
pub use offers::{Drop, Note, Question, Skip, UpNext};
pub use essefin_engine::video::player::Player;
pub use page::{Desk, PlayerPage, Said, facts, mods, name as key_name, program};
pub use osd::{Ask, Bubble, Osd, Side, Tile};
pub use presence::bind_keys;
pub use signs::{Cover, Level as Loudness};
pub use tracks::{Level, Line, Tracks};
