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
mod osd;
mod rail;
mod style;

pub use controls::Controls;
pub use fit::Has;
pub use menu::Row;
pub use osd::{Ask, Bubble, Osd, Tile};
