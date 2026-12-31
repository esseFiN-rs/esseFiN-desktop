//! The colours and corners the controls are drawn with. They lie over a video, so they are dark
//! whatever the colours of the app are (PLY-013 to 022).

use gpui_kit::prelude::*;
use gpui_kit::{Div, Hsla, black, div, linear_color_stop, linear_gradient, relative, rgb, white};

use crate::look::material::Palette;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    /// The panel is drawn, and not Kurara's row.
    pub material: bool,
    pub ground: Hsla,
    /// Menus and panels. Nothing shines through: there may be bright subtitles under them.
    pub panel: Hsla,
    /// Where a picture will be.
    pub spot: Hsla,
    pub text: Hsla,
    pub dim: Hsla,
    /// The played part, lines under what is on, and focus rings.
    pub accent: Hsla,
    pub on_accent: Hsla,
    /// A button that is filled with the accent, under the pointer and pressed.
    pub accent_hover: Hsla,
    pub accent_press: Hsla,
    /// The other buttons on a card, and under the pointer.
    pub plain: Hsla,
    pub on_plain: Hsla,
    pub plain_hover: Hsla,
    pub icon: Hsla,
    pub hover: Hsla,
    pub press: Hsla,
    pub track: Hsla,
    pub buffered: Hsla,
    pub segment: Hsla,
    /// From the start of the bar to the pointer.
    pub would_play: Hsla,
    /// Between chapters.
    pub gap: Hsla,
    pub pill: Hsla,
    pub line: Hsla,
    pub shadow: Hsla,
    /// The first and the second line of a graph.
    pub curve: Hsla,
    pub curve_2: Hsla,
    /// Values, always beside a word that says the same.
    pub bad: Hsla,
    pub warn: Hsla,
    pub good: Hsla,
    pub note: Hsla,
    /// "Skip Intro".
    pub offer: Hsla,
    pub offer_line: Hsla,
    /// How round panels, rows, and the buttons on cards are.
    pub corner: f32,
    pub row_corner: f32,
    pub button_corner: f32,
    pub offer_corner: f32,
}

impl Style {
    /// Kurara's own.
    pub fn minimal() -> Self {
        let ground: Hsla = rgb(0x0a0a0a).into();
        Self {
            material: false,
            ground,
            panel: rgb(0x151515).into(),
            spot: rgb(0x222222).into(),
            text: rgb(0xf5f5f5).into(),
            dim: rgb(0xa3a3a3).into(),
            accent: white(),
            on_accent: ground,
            accent_hover: rgb(0xededed).into(),
            accent_press: rgb(0xdbdbdb).into(),
            plain: white().opacity(0.12),
            on_plain: rgb(0xf5f5f5).into(),
            plain_hover: white().opacity(0.2),
            icon: white().opacity(0.9),
            hover: white().opacity(0.1),
            press: white().opacity(0.18),
            track: white().opacity(0.2),
            buffered: white().opacity(0.35),
            segment: white().opacity(0.45),
            would_play: white().opacity(0.22),
            gap: ground.opacity(0.9),
            pill: ground.opacity(0.9),
            line: white().opacity(0.12),
            shadow: black().opacity(0.35),
            curve: rgb(0xf5f5f5).into(),
            curve_2: rgb(0xa3a3a3).into(),
            bad: rgb(0xe5534b).into(),
            warn: rgb(0xe0a03a).into(),
            good: rgb(0x57ab5a).into(),
            note: rgb(0x29b6f6).into(),
            offer: ground.opacity(0.62),
            offer_line: white().opacity(0.7),
            corner: 12.,
            row_corner: 6.,
            button_corner: 6.,
            offer_corner: 4.,
        }
    }

    /// In the colours of the video. The panel lets a little of it through, and nothing else does.
    pub fn material(p: &Palette) -> Self {
        Self {
            material: true,
            ground: p.surface,
            panel: p.surface_container,
            spot: p.surface_container_high,
            text: p.on_surface,
            dim: p.on_surface_variant,
            accent: p.primary,
            on_accent: p.on_primary,
            accent_hover: p.primary.opacity(0.9),
            accent_press: p.primary.opacity(0.8),
            plain: p.secondary_container,
            on_plain: p.on_secondary_container,
            plain_hover: p.secondary_container.opacity(0.85),
            icon: p.on_surface_variant,
            hover: p.on_surface.opacity(0.08),
            press: p.on_surface.opacity(0.14),
            track: p.secondary_container,
            buffered: p.on_surface.opacity(0.28),
            segment: p.primary.opacity(0.5),
            would_play: p.on_surface.opacity(0.22),
            gap: p.surface_container,
            pill: p.surface_container_high.opacity(0.95),
            line: p.outline_variant.opacity(0.6),
            shadow: black().opacity(0.35),
            curve: p.primary,
            curve_2: p.on_surface_variant,
            bad: p.error,
            warn: rgb(0xe0a03a).into(),
            good: rgb(0x57ab5a).into(),
            note: rgb(0x29b6f6).into(),
            offer: p.secondary_container,
            offer_line: p.secondary_container,
            corner: 20.,
            row_corner: 12.,
            button_corner: 20.,
            offer_corner: 22.,
        }
    }

    pub fn top_shade(&self) -> Div {
        shade(&TOP, true, self.ground)
    }
    pub fn foot_shade(&self) -> Div {
        shade(&FOOT, false, self.ground)
    }
}

/// The shade under the top bar and under the controls: from its edge, how dark it is at which part
/// of its height. (GPUI's gradients have two ends, so it is laid in strips.)
const TOP: [(f32, f32); 3] = [(0., 0.72), (0.55, 0.3), (1., 0.)];
const FOOT: [(f32, f32); 4] = [(0., 0.86), (0.35, 0.6), (0.7, 0.22), (1., 0.)];

fn shade(steps: &[(f32, f32)], from_top: bool, ground: Hsla) -> Div {
    let strip = |from: (f32, f32), to: (f32, f32)| {
        let strip = div().absolute().left_0().right_0().h(relative(to.0 - from.0));
        let strip = if from_top { strip.top(relative(from.0)) } else { strip.bottom(relative(from.0)) };
        let angle = if from_top { 180. } else { 0. };
        strip.bg(linear_gradient(angle, linear_color_stop(ground.opacity(from.1), 0.), linear_color_stop(ground.opacity(to.1), 1.)))
    };
    div().absolute().size_full().children(steps.windows(2).map(|two| strip(two[0], two[1])))
}
