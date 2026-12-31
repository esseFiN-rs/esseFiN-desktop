//! The ways to the user's own settings of mpv, and the last word over all of them.

use std::time::Duration;

use essefin_engine::settings::desktop::DesktopSettings;
use essefin_engine::video::player::MpvConfig;
use essefin_engine::video::player::config::{ConfigCounts, ConfigTab};
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::input::{Editor, EditorState, InputEvent};
use gpui_kit::component::{ActiveTheme as _, Icon, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::card;
use crate::look::material::{Material as _, Palette};
use crate::pages::mpv::pill;
use crate::words::tr;

/// What is typed is kept after so long a rest.
pub const REST: Duration = Duration::from_millis(800);
const EXTRA: (&str, &str) = ("other", "other_conf");

const WAYS: [(&str, ConfigTab, Lucide, &str, &str); 4] = [
    ("settings-mpv-options", ConfigTab::Options, Lucide::SlidersHorizontal, "MpvConfOptionsRow", "mpv.conf"),
    ("settings-mpv-keys", ConfigTab::Bindings, Lucide::Keyboard, "MpvConfBindingsRow", "input.conf"),
    ("settings-mpv-scripts", ConfigTab::Scripts, Lucide::Puzzle, "MpvConfScriptsRow", "scripts"),
    ("settings-mpv-profiles", ConfigTab::Profiles, Lucide::List, "MpvConfProfilesRow", "mpv.conf"),
];

pub struct Mpv {
    config: MpvConfig,
    settings: DesktopSettings,
    pub counts: Option<ConfigCounts>,
    extra: Entity<EditorState>,
    /// What was typed there is not kept yet.
    waits: Option<Task<()>>,
    _counting: Task<()>,
    _following: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl Mpv {
    pub fn new(config: MpvConfig, settings: DesktopSettings, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let text = settings.get_string(EXTRA.0, EXTRA.1);
        let extra = cx.new(|cx| EditorState::new(window, cx).language("text").line_number(false).folding(false).soft_wrap(false).default_value(text));
        let _subscriptions = vec![
            cx.subscribe(&extra, |this, _, event: &InputEvent, cx| match event {
                InputEvent::Change => {
                    this.waits = Some(cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(REST).await;
                        _ = this.update(cx, |this, cx| this.keep(cx));
                    }));
                }
                InputEvent::Blur => this.keep(cx),
                _ => {}
            }),
            cx.on_release(|this, cx| this.keep(cx)),
        ];
        // Counted anew when its pages were closed, or when the files were emptied.
        let mut watch = config.watch();
        let _following = cx.spawn(async move |this, cx| {
            while watch.changed().await.is_ok() {
                // (Not for every letter typed there.)
                if !watch.borrow_and_update().open && this.update(cx, |this, cx| this.count(cx)).is_err() {
                    break;
                }
            }
        });
        let mut this = Self { config, settings, counts: None, extra, waits: None, _counting: Task::ready(()), _following, _subscriptions };
        this.count(cx);
        this
    }

    /// Looks into the files. Other programs change them too.
    pub fn count(&mut self, cx: &mut Context<Self>) {
        let config = self.config.clone();
        self._counting = cx.spawn(async move |this, cx| {
            let counts = config.counts().await;
            _ = this.update(cx, |this, cx| {
                this.counts = counts;
                cx.notify();
            });
        });
    }

    fn keep(&mut self, cx: &App) {
        if self.waits.take().is_some() {
            self.settings.set(EXTRA.0, EXTRA.1, self.extra.read(cx).value().to_string().into());
        }
    }

    fn way(&self, (id, tab, icon, name, file): (&'static str, ConfigTab, Lucide, &'static str, &'static str), p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let count = self.counts.as_ref().map(|c| match tab {
            ConfigTab::Options => &c.options,
            ConfigTab::Bindings => &c.bindings,
            ConfigTab::Scripts => &c.scripts,
            ConfigTab::Profiles => &c.profiles,
        });
        let detail = count.map_or_else(|| file.to_owned(), |count| format!("{file} · {count}"));
        h_flex()
            .id(id)
            .test_support()
            .role(Role::Button)
            .aria_label(tr(name))
            .tab_index(0)
            .h(px(60.))
            .px_3()
            .gap_4()
            .rounded(px(12.))
            .cursor_pointer()
            .hover(move |d| d.bg(p.hover()))
            .focus_visible(move |d| d.bg(p.hover()))
            .child(Icon::new(icon).size(px(22.)).flex_none().text_color(p.on_surface_variant))
            .child(v_flex().flex_1().min_w_0().child(tr(name)).child(div().truncate().text_xs().text_color(p.on_surface_variant).child(detail)))
            .child(Icon::new(Lucide::ChevronRight).size(px(18.)).flex_none().text_color(p.on_surface_variant))
            .on_click(cx.listener(move |this, _, _, _| this.config.open(tab)))
    }
}

impl Render for Mpv {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.m3();
        let folder = pill("settings-mpv-folder", Some(Lucide::FolderOpen), tr("MpvConfOpenFolder")).outline().on_click(cx.listener(|this, _, _, cx| {
            if let Some(counts) = &this.counts {
                cx.open_with_system(&counts.folder);
            }
        }));
        let reset = pill("settings-mpv-reset", Some(Lucide::Undo2), tr("MpvConfReset")).ghost().on_click(cx.listener(|this, _, _, _| this.config.reset()));
        let help = self.settings.section_desc(EXTRA.0).and_then(|s| s.values.into_iter().find(|v| v.key == EXTRA.1)).map(|v| v.help).unwrap_or_default();
        let extra = v_flex()
            .gap_3()
            .child(div().text_sm().text_color(p.on_surface_variant).child(help))
            .child(
                div()
                    .id("settings-mpv-extra")
                    .test_support()
                    .h(px(140.))
                    .rounded(px(12.))
                    .border_1()
                    .border_color(p.outline_variant)
                    .bg(p.surface)
                    .overflow_hidden()
                    .child(Editor::new(&self.extra).appearance(false).h_full().font_family(cx.theme().mono_font_family.clone()).text_size(px(14.)).aria_label(tr("MpvConfExtraOptions"))),
            );
        v_flex()
            .gap_4()
            .child(
                card(tr("MpvConfTitle"), p)
                    .child(div().text_sm().text_color(p.on_surface_variant).child(tr("MpvConfSettingsHelp")))
                    .child(v_flex().mx_neg_3().children(WAYS.map(|way| self.way(way, p, cx))))
                    .child(h_flex().flex_wrap().gap_2().child(folder).child(reset)),
            )
            .child(card(tr("MpvConfExtraOptions"), p).child(extra))
    }
}
