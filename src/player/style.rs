//! The colours of Kurara's controls. They lie over a video, so they are dark whatever the colours of
//! the app are (PLY-013 to 022).

use gpui_kit::prelude::*;
use gpui_kit::{Div, Hsla, black, div, linear_color_stop, linear_gradient, relative, rgb, white};

pub fn ground() -> Hsla {
    rgb(0x0a0a0a).into()
}
/// Menus and panels. Nothing shines through: there may be bright subtitles under them.
pub fn panel() -> Hsla {
    rgb(0x151515).into()
}
/// Where a picture will be.
pub fn spot() -> Hsla {
    rgb(0x222222).into()
}
pub fn text() -> Hsla {
    rgb(0xf5f5f5).into()
}
pub fn dim() -> Hsla {
    rgb(0xa3a3a3).into()
}
/// The played part, lines under what is on, and focus rings.
pub fn accent() -> Hsla {
    white()
}
pub fn on_accent() -> Hsla {
    ground()
}
pub fn icon() -> Hsla {
    white().opacity(0.9)
}
pub fn hover() -> Hsla {
    white().opacity(0.1)
}
pub fn press() -> Hsla {
    white().opacity(0.18)
}
pub fn track() -> Hsla {
    white().opacity(0.2)
}
pub fn buffered() -> Hsla {
    white().opacity(0.35)
}
pub fn segment() -> Hsla {
    white().opacity(0.45)
}
/// From the start of the bar to the pointer.
pub fn would_play() -> Hsla {
    white().opacity(0.22)
}
/// Between chapters.
pub fn gap() -> Hsla {
    ground().opacity(0.9)
}
pub fn pill() -> Hsla {
    ground().opacity(0.9)
}
pub fn line() -> Hsla {
    white().opacity(0.12)
}
pub fn shadow() -> Hsla {
    black().opacity(0.35)
}

/// The shade under the top bar and under the controls: from its edge, how dark it is at which part
/// of its height. (GPUI's gradients have two ends, so it is laid in strips.)
const TOP: [(f32, f32); 3] = [(0., 0.72), (0.55, 0.3), (1., 0.)];
const FOOT: [(f32, f32); 4] = [(0., 0.86), (0.35, 0.6), (0.7, 0.22), (1., 0.)];

pub fn top_shade() -> Div {
    shade(&TOP, true)
}
pub fn foot_shade() -> Div {
    shade(&FOOT, false)
}

fn shade(steps: &[(f32, f32)], from_top: bool) -> Div {
    let strip = |from: (f32, f32), to: (f32, f32)| {
        let strip = div().absolute().left_0().right_0().h(relative(to.0 - from.0));
        let strip = if from_top { strip.top(relative(from.0)) } else { strip.bottom(relative(from.0)) };
        let angle = if from_top { 180. } else { 0. };
        strip.bg(linear_gradient(angle, linear_color_stop(ground().opacity(from.1), 0.), linear_color_stop(ground().opacity(to.1), 1.)))
    };
    div().absolute().size_full().children(steps.windows(2).map(|two| strip(two[0], two[1])))
}
