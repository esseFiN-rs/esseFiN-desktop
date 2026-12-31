//! A file as text, and below it what is wrong with it.

use essefin_engine::video::player::ConfigState;
use essefin_engine::video::player::config::Problem;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::base::input::Position;
use gpui_kit::component::input::{Editor, EditorState, InputEvent};
use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::parts::{mono, warning};
use super::{MpvPage, PROBLEMS};
use crate::look::material::Palette;

const LETTERS: f32 = 14.;
const LINE: f32 = 21.;
const PROBLEM: f32 = 40.;

pub struct TextSide {
    state: Entity<EditorState>,
    /// Which text of the engine's it shows.
    version: u64,
    _events: Subscription,
}

impl TextSide {
    /// The line at the top.
    pub fn top_line(&self, cx: &App) -> Option<usize> {
        Some((-f32::from(self.state.read(cx).scroll_offset().y) / LINE).round() as usize)
    }

    /// Shows the file from this line on.
    pub fn go_near(&self, line: usize, cx: &mut App) {
        self.state.update(cx, |state, cx| state.set_scroll_offset(point(px(0.), px(-(line as f32) * LINE)), cx));
    }
}

impl MpvPage {
    /// The text the engine has now, unless it is what was typed here.
    pub(super) fn show_text(&mut self, before: &ConfigState, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.state.editor.clone() else {
            self.text = None;
            return;
        };
        if self.text.as_ref().is_some_and(|t| t.version == editor.version) && before.editor.is_some() {
            return;
        }
        if let Some(text) = self.text.as_mut().filter(|_| before.tab == self.state.tab && before.script == self.state.script) {
            text.version = editor.version;
            // (Reverted: whoever looks at a line still does.)
            let at = text.state.read(cx).scroll_offset();
            text.state.update(cx, |state, cx| {
                state.set_value(editor.text.to_string(), window, cx);
                state.set_scroll_offset(at, cx);
            });
            return;
        }
        let state = cx.new(|cx| {
            EditorState::new(window, cx)
                .language("text")
                .line_number(true)
                .folding(false)
                .indent_guides(false)
                .match_brackets(false)
                .soft_wrap(false)
                .default_value(editor.text.to_string())
        });
        let _events = cx.subscribe(&state, |this, state, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.config.edit(state.read(cx).value().to_string());
            }
        });
        self.text = Some(TextSide { state, version: editor.version, _events });
    }

    pub(super) fn text_side(&mut self, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (editor, state) = (self.state.editor.clone().unwrap_or_default(), self.text.as_ref().map(|t| t.state.clone()));
        let file = h_flex()
            .flex_none()
            .h(px(24.))
            .gap_2()
            .text_color(p.on_surface_variant)
            .child(Icon::new(Lucide::FileText).size(px(18.)).flex_none())
            .child(div().min_w_0().truncate().font_family(mono(cx)).text_sm().child(editor.file.display().to_string()));
        let lit = state.as_ref().is_some_and(|s| s.focus_handle(cx).is_focused(window));
        let frame = div().flex_1().min_h_0().w_full().rounded(px(12.)).overflow_hidden().border_color(if lit { p.primary } else { p.outline_variant }).when_else(lit, |d| d.border_2(), |d| d.border_1().p(px(1.)));
        let frame = match (&editor.hint, state) {
            (None, Some(state)) => frame.child(
                div().id("mpv-text").test_support().size_full().child(
                    Editor::new(&state)
                        .appearance(false)
                        .h_full()
                        .font_family(mono(cx))
                        .text_size(px(LETTERS))
                        .line_height(px(LINE))
                        .aria_label(editor.file.display().to_string()),
                ),
            ),
            (hint, _) => frame.child(
                v_flex()
                    .id("mpv-text-hint")
                    .size_full()
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .p_6()
                    .text_center()
                    .text_color(p.on_surface_variant)
                    .child(Icon::new(Lucide::CodeXml).size(px(36.)))
                    .children(hint.clone()),
            ),
        };
        let most = match f32::from(window.viewport_size().height) {
            high if high >= 900. => 6,
            high if high >= 640. => 4,
            _ => 2,
        };
        v_flex().size_full().gap_3().child(file).child(frame).child(self.problems(&editor.problems, editor.summary.clone(), most, p, cx))
    }

    fn problems(&self, problems: &[Problem], summary: String, most: usize, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let shown = problems.len().min(most) as f32;
        let (icon, colour) = if problems.is_empty() { (Lucide::CircleCheck, p.primary) } else { (Lucide::List, p.on_surface_variant) };
        let rows = problems.iter().enumerate().map(|(n, problem)| {
            let line = problem.line;
            let (icon, colour) = if problem.error { (Lucide::CircleX, p.error) } else { (Lucide::TriangleAlert, warning(cx)) };
            h_flex()
                .id(SharedString::from(format!("mpv-problem:{n}")))
                .test_support()
                .role(Role::Button)
                .aria_label(problem.text.clone())
                .tab_index(0)
                .h(px(PROBLEM))
                .flex_none()
                .px_3()
                .gap_3()
                .rounded(px(12.))
                .cursor_pointer()
                .hover(move |d| d.bg(p.hover()))
                .focus_visible(move |d| d.bg(p.hover()))
                .child(Icon::new(icon).size(px(18.)).flex_none().text_color(colour))
                .child(div().flex_1().min_w_0().truncate().text_sm().child(problem.text.clone()))
                .on_click(cx.listener(move |this, _, window, cx| {
                    if let Some(text) = &this.text {
                        text.state.update(cx, |state, cx| state.set_cursor_position(Position::new(line as u32, 0), window, cx));
                    }
                }))
        });
        let list = div()
            .relative()
            .h(px(shown * PROBLEM))
            .child(div().id("mpv-problems").size_full().track_scroll(&self.scrolls[PROBLEMS]).overflow_y_scroll().child(v_flex().children(rows)))
            .child(Scrollbar::vertical(&self.scrolls[PROBLEMS]));
        v_flex()
            .flex_none()
            .p_1()
            .rounded(px(16.))
            .bg(p.surface_container_low)
            .child(
                h_flex()
                    .h(px(32.))
                    .px_3()
                    .gap_2()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.on_surface_variant)
                    .child(Icon::new(icon).size(px(18.)).text_color(colour))
                    .child(summary),
            )
            .child(list)
    }
}

#[cfg(test)]
impl MpvPage {
    /// The line the caret is in.
    pub fn cursor(&self, cx: &App) -> Option<u32> {
        Some(self.text.as_ref()?.state.read(cx).cursor_position().line)
    }
    pub fn text(&self, cx: &App) -> String {
        self.text.as_ref().map(|t| t.state.read(cx).value().to_string()).unwrap_or_default()
    }
}

