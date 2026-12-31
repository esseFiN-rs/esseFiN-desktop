//! The key bindings, and beside them the keys the program itself has.

use essefin_engine::video::player::config::BindingRow;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::parts::{in_one_line, mono, nothing, pill, sign, warning};
use super::rows::icon_of;
use super::{APP_KEYS, BINDINGS, MpvPage};
use crate::look::material::Palette;
use crate::words::tr;

pub const ROW: f32 = 60.;
const APP_ROW: f32 = 40.;
const SECTION: f32 = 90.;
const COMMENT: f32 = 126.;

impl MpvPage {
    pub(super) fn bindings(&mut self, wide: f32, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (beside, narrow) = (wide >= 1000., wide < 700.);
        let key = if narrow { 120. } else { 170. };
        let add = pill("mpv-add-binding", Some(Lucide::Plus), tr("MpvConfAddBinding")).outline().on_click(cx.listener(|this, _, _, _| this.config.add_binding()));
        let head = |text: &str| div().truncate().child(tr(text));
        let heads = h_flex()
            .flex_none()
            .h(px(28.))
            .pl_3()
            .pr(px(64.))
            .gap_3()
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(p.on_surface_variant)
            .border_b_1()
            .border_color(p.outline_variant)
            .child(head("MpvConfColKey").w(px(key)).flex_none())
            .child(head("MpvConfColCommand").flex_1().min_w_0())
            .when(!narrow, |d| d.child(head("MpvConfColSection").w(px(SECTION)).flex_none()).child(head("MpvConfColComment").w(px(COMMENT)).flex_none()));
        let bindings = self.state.bindings.clone();
        let rows: Vec<_> = bindings.iter().map(|b| self.binding(b, key, narrow, p, cx)).collect();
        let table = v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .gap_2()
            .child(h_flex().flex_none().child(add))
            .child(heads)
            .when(rows.is_empty(), |d| d.child(nothing("mpv-no-bindings", icon_of(self.state.tab), tr("MpvConfNoBindings"), p)))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .id("mpv-bindings")
                            .size_full()
                            .track_scroll(&self.scrolls[BINDINGS])
                            .overflow_y_scroll()
                            .child(v_flex().pr_3().children(rows)),
                    )
                    .child(Scrollbar::vertical(&self.scrolls[BINDINGS])),
            )
            .when(!beside, |d| d.child(self.app_keys(true, p, cx).h(px(if self.app_keys { 260. } else { 56. })).flex_none()));
        h_flex()
            .size_full()
            .items_start()
            .gap_5()
            .child(table)
            .when(beside, |d| d.child(self.app_keys(false, p, cx).w(px(if wide >= 1300. { 360. } else { 320. })).h_full().flex_none()))
    }

    fn binding(&self, b: &BindingRow, key: f32, narrow: bool, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let line = b.line;
        let comment = if b.comment.is_empty() { String::new() } else { format!("# {}", b.comment) };
        let (below, colour) = match () {
            _ if !b.error.is_empty() => (&b.error, p.error),
            _ if !b.warning.is_empty() => (&b.warning, warning(cx)),
            _ if !b.replaces.is_empty() => (&b.replaces, warning(cx)),
            _ if narrow && !comment.is_empty() => (&comment, p.on_surface_variant),
            _ => (&b.summary, p.on_surface_variant),
        };
        let small = |text: &str| div().flex_none().truncate().text_sm().text_color(p.on_surface_variant).child(text.to_owned());
        let cap = div()
            .max_w_full()
            .h(px(30.))
            .px_2()
            .line_height(px(28.))
            .truncate()
            .rounded(px(8.))
            .border_1()
            .border_color(p.outline_variant)
            .bg(p.surface_container_high)
            .font_family(mono(cx))
            .text_size(px(14.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(b.key.clone());
        h_flex()
            .id(SharedString::from(format!("mpv-key:{line}")))
            .test_support()
            .role(Role::Button)
            .aria_label(format!("{} {}", b.key, b.command))
            .tab_index(0)
            .h(px(ROW))
            .flex_none()
            .pl_3()
            .pr_1()
            .gap_3()
            .rounded(px(12.))
            .cursor_pointer()
            .hover(move |d| d.bg(p.hover()))
            .focus_visible(move |d| d.bg(p.hover()))
            .on_click(cx.listener(move |this, _, _, _| this.config.edit_binding(line)))
            .on_key_down(cx.listener(move |this, e: &KeyDownEvent, _, cx| {
                if e.keystroke.key == "delete" {
                    cx.stop_propagation();
                    this.config.remove_binding(line);
                }
            }))
            .child(h_flex().w(px(key)).flex_none().child(cap))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().font_family(mono(cx)).text_size(px(14.)).child(b.command.clone()))
                    .child(div().truncate().text_xs().text_color(colour).child(in_one_line(below))),
            )
            .when(!narrow, |d| d.child(small(&b.section).w(px(SECTION)).font_family(mono(cx))).child(small(&b.comment).w(px(COMMENT))))
            .child(sign(SharedString::from(format!("mpv-key-gone:{line}")), Lucide::Trash, tr("MpvConfRemoveBinding")).ghost().on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.config.remove_binding(line);
            })))
    }

    /// To read only: with it everybody sees what a binding takes the place of.
    fn app_keys(&self, folds: bool, p: Palette, cx: &mut Context<Self>) -> Div {
        let open = !folds || self.app_keys;
        let head = h_flex()
            .id("mpv-app-keys")
            .test_support()
            .aria_expanded(open)
            .flex_none()
            .h(px(APP_ROW))
            .px_2()
            .gap_2()
            .rounded(px(12.))
            .child(Icon::new(Lucide::Keyboard).size(px(20.)).text_color(p.on_surface_variant))
            .child(div().flex_1().min_w_0().truncate().font_weight(FontWeight::MEDIUM).child(tr("MpvConfAppShortcuts")))
            .when(folds, |d| {
                d.role(Role::Button)
                    .tab_index(0)
                    .cursor_pointer()
                    .hover(move |d| d.bg(p.hover()))
                    .child(Icon::new(if open { Lucide::ChevronDown } else { Lucide::ChevronRight }).size(px(18.)).text_color(p.on_surface_variant))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.app_keys = !this.app_keys;
                        cx.notify();
                    }))
            });
        let rows = open.then(|| {
            let rows: Vec<_> = self
                .state
                .app_keys
                .iter()
                .map(|k| {
                    let colour = if k.replaced { p.on_surface_variant } else { p.on_surface };
                    h_flex()
                        .h(px(APP_ROW))
                        .flex_none()
                        .gap_3()
                        .text_color(colour)
                        .child(div().w(px(112.)).flex_none().truncate().font_family(mono(cx)).text_size(px(13.)).child(k.key.clone()))
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .child(div().truncate().text_sm().child(k.text.clone()))
                                .when(k.replaced, |d| d.child(div().truncate().text_xs().text_color(warning(cx)).child(tr("MpvConfOverridden")))),
                        )
                })
                .collect();
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .child(div().id("mpv-app-list").size_full().track_scroll(&self.scrolls[APP_KEYS]).overflow_y_scroll().child(v_flex().pl_2().pr_3().children(rows)))
                .child(Scrollbar::vertical(&self.scrolls[APP_KEYS]))
        });
        v_flex()
            .p_2()
            .gap_1()
            .rounded(px(16.))
            .bg(p.surface_container_low)
            .overflow_hidden()
            .child(head)
            .when(open, |d| d.child(div().flex_none().px_2().text_xs().text_color(p.on_surface_variant).child(tr("MpvConfAppShortcutsHelp"))))
            .children(rows)
    }
}
