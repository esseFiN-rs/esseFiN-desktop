//! The letters beside a long list.

use essefin_engine::jellyfin::library::toolbar::LETTERS;
use gpui_kit::component::v_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::LibraryPage;
use crate::look::material::Palette;

pub const WIDTH: f32 = 28.;
/// Lower than this they would stand too close to be hit.
const LOWEST: f32 = 600.;

impl LibraryPage {
    pub fn has_letters(&self, window: &Window) -> bool {
        self.state.letters && window.viewport_size().height >= px(LOWEST)
    }

    pub fn letters(&self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let letters = LETTERS.iter().enumerate().map(|(n, letter)| {
            let on = self.state.letter.as_deref() == Some(*letter);
            div()
                .id(("letter", n))
                .flex_1()
                .min_h_0()
                .w_full()
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .cursor_pointer()
                .text_size(px(11.))
                .font_weight(if on { FontWeight::BOLD } else { FontWeight::MEDIUM })
                .map(|d| match on {
                    true => d.bg(p.primary).text_color(p.surface),
                    false => d.text_color(p.on_surface_variant).hover(|s| s.bg(p.hover()).text_color(p.on_surface)),
                })
                .child(*letter)
                .on_click(cx.listener(|this, _, _, _| this.library.pick_letter(letter)))
                .test_support()
        });
        v_flex().flex_none().w(px(WIDTH)).h_full().max_h(px(620.)).pr_2().pb_3().children(letters)
    }
}
