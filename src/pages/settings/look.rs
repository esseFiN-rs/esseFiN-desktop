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
    // (As wide as the longest line, and all of it in one piece.)
    let back = look.back.map(|(colour, far)| {
        let far = of(-far);
        div().id("subtitle-back").test_support().absolute().top(far).bottom(far).left(far).right(far).bg(paint(colour))
    });
    let words = div()
        .relative()
        .map(|d| if back.is_some() { d.max_w_full().mx_auto() } else { d.w_full() })
        .text_center()
        .children(back)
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
    use essefin_engine::video::subtitle_look::Look;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{IntoElement, ParentElement as _, Styled as _, TestAppContext, div, px};

    use super::{colour, css, face, subtitles};
    use crate::trial;

    struct Shown(Look);

    impl gpui_kit::Render for Shown {
        fn render(&mut self, _: &mut gpui_kit::Window, cx: &mut gpui_kit::Context<Self>) -> impl IntoElement {
            div().relative().w(px(1280.)).h(px(720.)).child(subtitles("Two words".into(), &self.0, 720., cx))
        }
    }

    /// Behind the words and a little beyond them, in the middle, as the player has it.
    #[gpui_kit::test]
    fn a_background_is_a_box_around_the_words(cx: &mut TestAppContext) {
        let look = |far: &'static str| Look::of([("sub-border-style", "background-box"), ("sub-back-color", "#BF000000"), ("sub-shadow-offset", far)]);
        let t = trial::page(cx, |_, _| Shown(look("0")));
        let mut shown = |look: Look| {
            t.page.update(t.cx, |page, cx| {
                page.0 = look;
                cx.notify();
            });
            t.cx.run_until_parked();
            t.cx.update(|window, _| window.try_find("subtitle-back").map(|back| back.bounds()))
        };
        assert_eq!(shown(Look::of([])), None);
        let (tight, wide) = (shown(look("0")).unwrap(), shown(look("8")).unwrap());
        assert!((f32::from(wide.center().x) - 640.).abs() < 1. && tight.size.width > px(100.) && tight.size.width < px(600.), "{tight:?}");
        assert_eq!((wide.size.width - tight.size.width, wide.size.height - tight.size.height), (px(16.), px(16.)));
        // (22 from the edge, and a line is 55 high.)
        assert_eq!((tight.size.height, tight.bottom()), (px(55.), px(698.)));
    }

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
