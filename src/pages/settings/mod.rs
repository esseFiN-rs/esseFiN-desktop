//! Settings: so far how the app looks, and its player.

mod mpv;

use essefin_engine::settings::app::{AppSettings, PlayerControls};
use essefin_engine::settings::desktop::DesktopSettings;
use essefin_engine::settings::{ColorStyle, ThemeChoice};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use self::mpv::Mpv;
use crate::look::material::{DISPLAY_FONT, Material as _, Palette};
use crate::look::widgets::{headline, scroll_page, segmented, setting_row};
use crate::player::Player;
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

/// The pages of the settings, as the pills name them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tab {
    Appearance,
    Playback,
    Mpv,
}

const TABS: [Tab; 3] = [Tab::Appearance, Tab::Playback, Tab::Mpv];

#[cfg(test)]
pub const MPV_TAB: usize = 2;

impl Tab {
    fn name(self) -> SharedString {
        match self {
            Self::Appearance => tr("HeaderAppearance"),
            Self::Playback => tr("TitlePlayback"),
            Self::Mpv => "mpv".into(),
        }
    }
}

/// The colours were changed, and everything has to be drawn in them.
pub struct Recolour;

pub struct SettingsPage {
    settings: AppSettings,
    desktop: DesktopSettings,
    tab: Tab,
    /// Only while somebody is signed in: the player reads them.
    mpv: Option<Entity<Mpv>>,
    scroll: ScrollHandle,
}

impl EventEmitter<Recolour> for SettingsPage {}

/// A group of settings with its name.
fn card(name: impl Into<SharedString>, p: Palette) -> Div {
    let name = h_flex().font_family(DISPLAY_FONT).text_lg().font_weight(FontWeight::MEDIUM).child(name.into());
    v_flex().p_5().gap_5().rounded(px(16.)).bg(p.surface_container_low).child(name)
}

impl SettingsPage {
    pub fn new(settings: AppSettings, desktop: DesktopSettings) -> Self {
        Self { settings, desktop, tab: Tab::Appearance, mpv: None, scroll: ScrollHandle::new() }
    }

    /// Who is signed in has this player, or nobody is.
    pub fn follow(&mut self, player: Option<&Player>, window: &mut Window, cx: &mut Context<Self>) {
        self.mpv = player.map(|player| {
            let (config, settings) = (player.mpv_config(), self.desktop.clone());
            cx.new(|cx| Mpv::new(config, settings, window, cx))
        });
        cx.notify();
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
        let tabs = segmented(
            "settings-tab",
            &TABS.map(Tab::name),
            TABS.iter().position(|t| *t == self.tab).unwrap_or(0),
            cx.listener(|this, picked: &Vec<usize>, _, cx| {
                if let Some(tab) = picked.first().and_then(|n| TABS.get(*n)) {
                    this.tab = *tab;
                    this.scroll.set_offset(Point::default());
                    if let Some(mpv) = this.mpv.as_ref().filter(|_| *tab == Tab::Mpv) {
                        mpv.update(cx, |mpv, cx| mpv.count(cx));
                    }
                    cx.notify();
                }
            }),
        );
        let page = scroll_page("settings", &self.scroll).child(headline(tr("Settings"))).child(h_flex().child(tabs));
        match self.tab {
            Tab::Appearance => {
                let theme = self.choice("theme", &THEMES, self.settings.theme(), AppSettings::set_theme, cx);
                let style = self.choice("color-style", &STYLES, self.settings.color_style(), AppSettings::set_color_style, cx);
                page.child(
                    card(tr("HeaderAppearance"), p)
                        .child(setting_row(tr("LabelTheme"), tr("LabelThemeHelp"), theme, p))
                        .child(setting_row(tr("LabelColorStyle"), tr("LabelColorStyleHelp"), style, p)),
                )
            }
            Tab::Playback => {
                let controls = self.choice("player-controls", &CONTROLS, self.settings.player_controls(), AppSettings::set_player_controls, cx);
                page.child(card(tr("TitlePlayback"), p).child(setting_row(tr("LabelPlayerControls"), tr("LabelPlayerControlsHelp"), controls, p)))
            }
            Tab::Mpv => page.children(self.mpv.clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use essefin_engine::settings::app::PlayerControls;
    use essefin_engine::video::player::config::{ConfigAnswer, ConfigTab};
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{AppContext as _, TestAppContext};

    use super::{MPV_TAB, SettingsPage};
    use crate::player::PlayerPage;
    use crate::trial;

    /// Material until somebody wants the other one.
    #[gpui_kit::test]
    fn the_look_of_the_player_can_be_chosen(cx: &mut TestAppContext) {
        let settings = trial::settings();
        let desk = trial::desk(settings.clone());
        let t = trial::page(cx, |_, _| SettingsPage::new(desk.app, desk.settings));
        t.cx.update(|window, cx| window.click(("settings-tab", 1usize), cx));
        t.cx.run_until_parked();
        assert_eq!(settings.player_controls(), PlayerControls::Material);
        for (n, look) in [(1, PlayerControls::Minimal), (0, PlayerControls::Material)] {
            t.cx.update(|window, cx| window.click(("player-controls", n as usize), cx));
            t.cx.run_until_parked();
            assert_eq!(settings.player_controls(), look);
        }
    }

    /// How much there is of each, the ways to it, and the last options of all.
    #[gpui_kit::test]
    fn mpvs_own_settings_are_counted_and_opened(cx: &mut TestAppContext) {
        let fake = trial::server();
        let (session, desk) = (trial::session(&fake), trial::desk(trial::settings()));
        let settings = desk.settings.clone();
        let file = desk.folder.join("mpv/mpv.conf");
        std::fs::write(&file, "contrast=7\n").unwrap();
        let mut player = None;
        let mut t = trial::page(cx, |window, cx| {
            let made = cx.new(|cx| PlayerPage::new(session, desk.clone(), window, cx));
            let mut page = SettingsPage::new(desk.app, desk.settings);
            page.follow(Some(&made.read(cx).engine()), window, cx);
            player = Some(made);
            page
        });
        let config = player.as_ref().unwrap().read_with(t.cx, |p, _| p.engine().mpv_config());
        t.cx.update(|window, cx| window.click(("settings-tab", MPV_TAB), cx));
        let page = t.page.clone();
        let options = |cx: &mut gpui_kit::VisualTestContext| {
            page.read_with(cx, |page, cx| page.mpv.as_ref().unwrap().read(cx).counts.as_ref().map(|c| c.options.clone())).unwrap_or_default()
        };
        t.until("the count", |cx| options(cx).starts_with('1'));
        // The files can change without this program.
        std::fs::write(file, "contrast=7\ngamma=2\n").unwrap();
        for tab in [0, MPV_TAB] {
            t.cx.update(|window, cx| window.click(("settings-tab", tab), cx));
            t.cx.run_until_parked();
        }
        t.until("the new count", |cx| options(cx).starts_with('2'));
        for (id, tab) in [("options", ConfigTab::Options), ("keys", ConfigTab::Bindings), ("scripts", ConfigTab::Scripts), ("profiles", ConfigTab::Profiles)] {
            t.cx.update(|window, cx| window.click(gpui_kit::SharedString::from(format!("settings-mpv-{id}")), cx));
            t.until("its page", |_| config.watch().borrow().open && config.watch().borrow().tab == tab);
            config.close();
            t.until("the end", |_| !config.watch().borrow().open);
        }
        t.cx.update(|window, cx| window.click("settings-mpv-reset", cx));
        t.until("the question", |_| config.watch().borrow().question.is_some());
        config.answer(ConfigAnswer::Yes(String::new()));
        t.until("no options", |cx| !options(cx).starts_with('2'));

        // Kept after a rest, and at the latest when it is left.
        t.cx.simulate_resize(gpui_kit::size(gpui_kit::px(1280.), gpui_kit::px(1200.)));
        t.cx.run_until_parked();
        t.cx.update(|window, cx| window.click("settings-mpv-extra", cx));
        t.cx.simulate_keystrokes("ctrl-a backspace");
        t.cx.simulate_input("sub-pos=90");
        assert_ne!(settings.get_string("other", "other_conf"), "sub-pos=90");
        t.cx.executor().advance_clock(super::mpv::REST);
        t.cx.run_until_parked();
        assert_eq!(settings.get_string("other", "other_conf"), "sub-pos=90");
        t.cx.simulate_input("5");
        t.page.update_in(t.cx, |page, window, cx| page.follow(None, window, cx));
        t.cx.run_until_parked();
        assert_eq!(settings.get_string("other", "other_conf"), "sub-pos=905");
    }
}
