//! Settings: so far how the app looks, and its player.

use essefin_engine::settings::app::{AppSettings, PlayerControls};
use essefin_engine::settings::{ColorStyle, ThemeChoice};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::look::material::{DISPLAY_FONT, Material as _};
use crate::look::widgets::{headline, scroll_page, segmented, setting_row};
use crate::words::tr;

const THEMES: [(ThemeChoice, &str); 4] = [
    (ThemeChoice::System, "ThemeSystem"),
    (ThemeChoice::Light, "ThemeLight"),
    (ThemeChoice::Dark, "ThemeDark"),
    (ThemeChoice::Black, "ThemeBlack"),
];

const STYLES: [(ColorStyle, &str); 5] = [
    (ColorStyle::Tonal, "ColorStyleTonal"),
    (ColorStyle::Vibrant, "ColorStyleVibrant"),
    (ColorStyle::Expressive, "ColorStyleExpressive"),
    (ColorStyle::Faithful, "ColorStyleFaithful"),
    (ColorStyle::Mono, "ColorStyleMono"),
];

const CONTROLS: [(PlayerControls, &str); 2] =
    [(PlayerControls::Material, "PlayerControlsMaterial"), (PlayerControls::Minimal, "PlayerControlsMinimal")];

/// The colours were changed, and everything has to be drawn in them.
pub struct Recolour;

pub struct SettingsPage {
    settings: AppSettings,
    scroll: ScrollHandle,
}

impl EventEmitter<Recolour> for SettingsPage {}

impl SettingsPage {
    pub fn new(settings: AppSettings) -> Self {
        Self { settings, scroll: ScrollHandle::new() }
    }

    /// One of a few values, each with the key of its name.
    fn choice<T: Copy + PartialEq + 'static>(
        &self,
        id: &'static str,
        options: &'static [(T, &'static str)],
        now: T,
        set: fn(&AppSettings, T),
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<T> {
        let names: Vec<SharedString> = options.iter().map(|(_, key)| tr(key)).collect();
        let at = options.iter().position(|(value, _)| *value == now).unwrap_or(0);
        segmented(
            id,
            &names,
            at,
            cx.listener(move |this, picked: &Vec<usize>, _, cx| {
                if let Some((value, _)) = picked.first().and_then(|&n| options.get(n)) {
                    set(&this.settings, *value);
                    cx.emit(Recolour);
                    cx.notify();
                }
            }),
        )
    }
}

impl Render for SettingsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.m3();
        let theme = self.choice("theme", &THEMES, self.settings.theme(), AppSettings::set_theme, cx);
        let style = self.choice("color-style", &STYLES, self.settings.color_style(), AppSettings::set_color_style, cx);
        let controls = self.choice("player-controls", &CONTROLS, self.settings.player_controls(), AppSettings::set_player_controls, cx);
        let card = |name: &str| {
            let name = h_flex().font_family(DISPLAY_FONT).text_lg().font_weight(FontWeight::MEDIUM).child(tr(name));
            v_flex().p_5().gap_5().rounded(px(16.)).bg(p.surface_container_low).child(name)
        };
        scroll_page("settings", &self.scroll)
            .child(headline(tr("Settings")))
            .child(
                card("HeaderAppearance")
                    .child(setting_row(tr("LabelTheme"), tr("LabelThemeHelp"), theme, p))
                    .child(setting_row(tr("LabelColorStyle"), tr("LabelColorStyleHelp"), style, p)),
            )
            .child(card("TitlePlayback").child(setting_row(tr("LabelPlayerControls"), tr("LabelPlayerControlsHelp"), controls, p)))
    }
}

#[cfg(test)]
mod tests {
    use essefin_engine::settings::app::PlayerControls;
    use gpui_kit::TestAppContext;
    use gpui_kit::test::TestWindowExt as _;

    use super::SettingsPage;
    use crate::trial;

    /// Material until somebody wants the other one.
    #[gpui_kit::test]
    fn the_look_of_the_player_can_be_chosen(cx: &mut TestAppContext) {
        let settings = trial::settings();
        let shown = settings.clone();
        let t = trial::page(cx, |_, _| SettingsPage::new(shown));
        assert_eq!(settings.player_controls(), PlayerControls::Material);
        for (n, look) in [(1, PlayerControls::Minimal), (0, PlayerControls::Material)] {
            t.cx.update(|window, cx| window.click(("player-controls", n as usize), cx));
            t.cx.run_until_parked();
            assert_eq!(settings.player_controls(), look);
        }
    }
}
