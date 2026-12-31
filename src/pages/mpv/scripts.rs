//! The scripts with their switches, and what stands above the options of a profile.

use essefin_engine::video::player::config::{ProfileRow, ScriptRow};
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::fields::When;
use super::parts::{badge, field, mono, nothing, pill, sign, warning};
use super::{MpvPage, SCRIPTS};
use crate::look::material::{DISPLAY_FONT, Palette};
use crate::look::widgets::icon_button;
use crate::words::{tr, tr_with};

const ROW: f32 = 68.;

impl MpvPage {
    pub(super) fn scripts(&mut self, wide: f32, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        if let Some(script) = &self.state.script {
            let title = tr_with("MpvConfScriptOptionsTitle", &[script]);
            let back = icon_button("mpv-script-back", Lucide::ArrowLeft, tr("ButtonBack")).on_click(cx.listener(|this, _, _, _| this.config.script_options(None)));
            return v_flex()
                .size_full()
                .gap_3()
                .child(h_flex().flex_none().gap_2().child(back).child(div().min_w_0().truncate().font_family(DISPLAY_FONT).text_lg().child(title)))
                .child(self.rows(wide, 0., cx))
                .into_any_element();
        }
        let add = pill("mpv-add-script", Some(Lucide::Plus), tr("MpvConfAddScript")).outline().on_click(cx.listener(|this, _, _, cx| {
            let what = PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some(tr("MpvConfAddScript")) };
            this.browse(what, |config, file| config.add_script(file), cx);
        }));
        let folder = pill("mpv-scripts-folder", Some(Lucide::FolderOpen), tr("MpvConfOpenScriptsFolder")).ghost().on_click(cx.listener(|this, _, _, cx| {
            let scripts = this.state.folder.join("scripts");
            // (It is made with the first script.)
            cx.open_with_system(if scripts.is_dir() { &scripts } else { &this.state.folder });
        }));
        let undo = self.state.undo.clone().map(|text| {
            h_flex()
                .flex_1()
                .min_w_0()
                .gap_2()
                .justify_end()
                .child(div().min_w_0().truncate().text_sm().text_color(p.on_surface_variant).child(text))
                .child(pill("mpv-script-undo", Some(Lucide::Undo2), tr("Undo")).ghost().on_click(cx.listener(|this, _, _, _| this.config.undo_remove())))
        });
        let note = self.state.note.clone().map_or_else(|| tr("MpvConfScriptsTrust"), SharedString::from);
        let scripts = self.state.scripts.clone();
        let rows: Vec<_> = scripts.iter().map(|script| self.script(script, wide, p, cx)).collect();
        v_flex()
            .size_full()
            .gap_3()
            .child(h_flex().flex_none().flex_wrap().gap_2().child(add).child(folder).children(undo))
            .child(
                h_flex()
                    .flex_none()
                    .gap_2()
                    .child(Icon::new(Lucide::TriangleAlert).size(px(18.)).flex_none().text_color(warning(cx)))
                    .child(div().flex_1().min_w_0().text_sm().text_color(p.on_surface_variant).child(note)),
            )
            .when(rows.is_empty(), |d| d.child(nothing("mpv-no-scripts", Lucide::Puzzle, tr("MpvConfNoScripts"), p)))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .id("mpv-scripts")
                            .size_full()
                            .track_scroll(&self.scrolls[SCRIPTS])
                            .overflow_y_scroll()
                            .child(v_flex().gap_2().pr_3().children(rows)),
                    )
                    .child(Scrollbar::vertical(&self.scrolls[SCRIPTS])),
            )
            .into_any_element()
    }

    fn script(&self, s: &ScriptRow, wide: f32, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (name, file) = (s.name.clone(), s.file.clone());
        let named = |what: &str, of: &str| SharedString::from(format!("mpv-script-{what}:{of}"));
        let colour = if s.on { p.on_surface } else { p.on_surface_variant };
        let what = [&s.kind, &s.file, &s.options].into_iter().filter(|t| !t.is_empty()).cloned().collect::<Vec<_>>().join(" · ");
        let folder = std::path::Path::new(&s.file).extension().is_none();
        let options = {
            let name = name.clone();
            let id = named("options", &name);
            let press = cx.listener(move |this: &mut Self, _: &ClickEvent, _: &mut Window, _: &mut Context<Self>| this.config.script_options(Some(name.clone())));
            if wide < 560. { sign(id, Lucide::SlidersHorizontal, tr("MpvConfScriptOptions")).ghost().on_click(press) } else { pill(id, Some(Lucide::SlidersHorizontal), tr("MpvConfScriptOptions")).ghost().on_click(press) }
        };
        let on = {
            let name = name.clone();
            Switch::new(named("on", &name))
                .checked(s.on)
                .accessibility_label(name.clone())
                .on_click(cx.listener(move |this, on: &bool, _, _| this.config.switch_script(name.clone(), *on)))
        };
        let gone = sign(named("gone", &file), Lucide::Trash, tr("MpvConfRemoveScript")).ghost().on_click(cx.listener(move |this, _, _, _| this.config.remove_script(file.clone())));
        h_flex()
            .id(named("row", &name))
            .test_support()
            .h(px(ROW))
            .flex_none()
            .pl_4()
            .pr_2()
            .gap_3()
            .rounded(px(16.))
            .bg(p.surface_container_low)
            .child(Icon::new(if folder { Lucide::Folder } else { Lucide::Puzzle }).size(px(22.)).flex_none().text_color(colour))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().font_family(mono(cx)).text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).text_color(colour).child(name))
                    .child(div().truncate().text_xs().text_color(p.on_surface_variant).child(what)),
            )
            .child(options)
            .child(on)
            .child(gone)
    }

    pub(super) fn profile(&mut self, profile: &ProfileRow, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let name = profile.name.clone();
        let named = |what: &str| SharedString::from(format!("mpv-profile-{what}:{name}"));
        let about = {
            let name = name.clone();
            let heard = move |this: &mut MpvPage, text: String, when: When, _: &mut Window, _: &mut Context<MpvPage>| {
                if when == When::Typed {
                    this.config.describe_profile(name.clone(), text);
                }
            };
            self.field(&format!("about {}", profile.name), &profile.description, tr("MpvConfProfileDesc"), heard, window, cx)
        };
        let when = {
            let name = name.clone();
            let heard = move |this: &mut MpvPage, text: String, when: When, _: &mut Window, _: &mut Context<MpvPage>| {
                if when == When::Typed {
                    this.config.profile_condition(name.clone(), text);
                }
            };
            self.field(&format!("when {}", profile.name), &profile.condition, tr("MpvConfProfileCondPlaceholder"), heard, window, cx)
        };
        let (apply, gone) = (name.clone(), name.clone());
        v_flex()
            .id(named("card"))
            .test_support()
            .h_full()
            .p_3()
            .pl_4()
            .gap_2()
            .justify_center()
            .rounded(px(16.))
            .bg(p.surface_container_low)
            .child(
                h_flex()
                    .gap_2()
                    .child(Icon::new(Lucide::SlidersHorizontal).size(px(20.)).flex_none().text_color(p.on_surface_variant))
                    .child(div().min_w_0().truncate().font_family(mono(cx)).font_weight(FontWeight::SEMIBOLD).child(format!("[{name}]")))
                    .when(profile.automatic, |d| d.child(badge(tr("MpvConfAutoProfile"), true, p)))
                    .child(div().flex_1())
                    .child(pill(named("apply"), Some(Lucide::Check), tr("MpvConfApplyNow")).ghost().on_click(cx.listener(move |this, _, _, _| this.config.apply_profile(apply.clone()))))
                    .child(sign(named("gone"), Lucide::Trash, tr("MpvConfDeleteProfile")).ghost().on_click(cx.listener(move |this, _, _, _| this.config.delete_profile(gone.clone())))),
            )
            .child(
                h_flex()
                    .gap_3()
                    .child(field(named("about"), &about, tr("MpvConfProfileDesc"), false, false, p, cx))
                    .child(field(named("when"), &when, tr("MpvConfProfileCond"), true, false, p, cx)),
            )
            .child(div().truncate().text_xs().text_color(p.on_surface_variant).child(tr("MpvConfProfileCondHelp")))
    }
}
