//! The player as people see it. The video, and everything that is decided about it, are the engine's.

mod button;
mod controls;
mod ends;
mod field;
pub mod finder;
mod fit;
mod glide;
mod glyphs;
mod info;
mod lines;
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
mod repeats;
mod scroll_bar;
#[cfg(test)]
mod seen;
mod shift;
mod shown;
mod signs;
pub mod style;
mod tracks;
mod video;

#[cfg(test)]
pub use controls::Controls;
pub use ends::finish;
#[cfg(test)]
pub use offers::Skip;
pub use essefin_engine::video::player::Player;
pub use page::{Desk, PlayerPage, Said, facts, mods, name as key_name, program};
#[cfg(test)]
pub use osd::Ask;
pub use presence::bind_keys;
