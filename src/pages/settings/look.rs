//! How subtitles look, as mpv shows them in a video of this height.

use std::cell::RefCell;
use std::collections::HashMap;

use essefin_engine::video::subtitle_look::{self, Look};
use essefin_engine::video::subtitle_style::parse_css_color;
use gpui_kit::prelude::*;
use gpui_kit::*;

/// mpv counts in a picture that is so high.
const HIGH: f32 = 720.;
/// All around a letter.
const AROUND: usize = 12;

fn paint([r, g, b, a]: [u8; 4]) -> Hsla {
    let [r, g, b, a] = [r, g, b, a].map(|c| f32::from(c) / 255.);
    Rgba { r, g, b, a }.into()
}

pub fn colour(css: &str) -> Option<Hsla> {
    parse_css_color(css).map(paint)
}

/// Like `#ffcc00`.
pub fn css(colour: Hsla) -> String {
    let c = Rgba::from(colour);
    let byte = |c: f32| (c.clamp(0., 1.) * 255.).round() as u8;
    format!("#{:02x}{:02x}{:02x}", byte(c.r), byte(c.g), byte(c.b))
}

/// The font that mpv finds under this name, and how high its lines are for a size of 1. (mpv's
/// size is the height of a line, not that of the letters.)
fn face(name: &str, bold: bool, cx: &App) -> (Font, f32) {
    thread_local! {
        static FOUND: RefCell<HashMap<(String, bool), (Font, f32)>> = RefCell::default();
    }
    let key = (name.to_owned(), bold);
    if let Some(found) = FOUND.with_borrow(|all| all.get(&key).cloned()) {
        return found;
    }
    let system = cx.text_system();
    let all = system.all_font_names();
    let (family, weight) = subtitle_look::face(name, |name| all.iter().any(|n| n == name));
    let font = Font { weight: FontWeight(f32::from(if bold { weight.max(700) } else { weight })), ..font(family) };
    let id = system.resolve_font(&font);
    let line = f32::from(system.ascent(id, px(100.))) + f32::from(system.descent(id, px(100.))).abs();
    let found = (font, if line > 0. { line / 100. } else { 1.36 });
    FOUND.with_borrow_mut(|all| all.insert(key, found.clone()));
    found
}

/// Lies over all of a picture of this height.
pub fn subtitles(text: SharedString, look: &Look, high: f32, cx: &App) -> Div {
    let of = |length: f32| px(length * high / HIGH);
    let (font, line) = face(&look.font, look.bold, cx);
    let copy = |x: f32, y: f32, colour: [u8; 4]| div().absolute().left(of(x)).top(of(y)).w_full().text_color(paint(colour)).child(text.clone());
    let ring = |x: f32, y: f32, far: f32, colour: [u8; 4]| {
        let turn = move |n: usize| (n as f32 / AROUND as f32 * std::f32::consts::TAU).sin_cos();
        (0..AROUND).map(turn).map(|(s, c)| copy(x + c * far, y + s * far, colour)).collect::<Vec<_>>()
    };
    let faint = |[r, g, b, a]: [u8; 4]| [r, g, b, a / 6];
    let words = div()
        .relative()
        .w_full()
        .text_center()
        .when(look.shadow != 0. && look.shadow_color[3] > 0, |d| d.children(ring(look.shadow, look.shadow, look.border, look.shadow_color)))
        // (Softer at the edge.)
        .when(look.border > 0. && look.blur >= 0.5, |d| d.children(ring(0., 0., look.border + look.blur * 2., faint(look.border_color))))
        .when(look.border > 0., |d| d.children(ring(0., 0., look.border, look.border_color)))
        .child(div().relative().text_color(paint(look.color)).child(text.clone()));
    div()
        .absolute()
        .inset_0()
        .overflow_hidden()
        .flex()
        .flex_col()
        .px(of(look.sides))
        .map(|d| if look.bottom { d.justify_end().pb(of(look.margin)) } else { d.pt(of(look.margin)) })
        .font(font)
        .text_size(of(look.size / line))
        .line_height(of(look.size))
        .child(words)
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;

    use super::{colour, css, face};

    #[test]
    fn colours_are_written_as_they_were_read() {
        for text in ["#ffff00", "#12ab9f", "#000000", "#ffffff"] {
            assert_eq!(css(colour(text).unwrap()), text);
        }
        assert_eq!(colour("yellowish"), None);
    }

    #[gpui_kit::test]
    fn a_missing_font_is_the_one_that_comes_along(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let (font, line) = face("No Such Font SemiBold", true, cx);
            assert_eq!((&*font.family, font.weight.0), ("Noto Sans", 700.));
            assert!(line > 0.5, "{line}");
        });
    }
}
