//! Settings > About: what this is, and thanks to everything it stands on, drawn like the credits at
//! the end of a film. What each is for stands on the left and who on the right. A name opens their
//! site, and resting the pointer on it says the rest.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::base::Link;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::look::mark::mark;
use crate::look::material::{DISPLAY_FONT, Palette};
use crate::pages::mpv::pill;
use crate::system::updates::PAGE;
use crate::words::{tr, tr_with};

const SOURCE: &str = env!("CARGO_PKG_REPOSITORY");
const LICENCE: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/blob/main/LICENSE");
const NOTICES: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/blob/main/licenses.txt");

/// How wide the column of credits is at most.
const WIDE: Pixels = px(760.);
/// In a window narrower than this, who stands below what for.
const BESIDE: Pixels = px(640.);
/// How big a credit's mark is drawn.
const MARK: Pixels = px(22.);

/// Somebody esseFiN has to thank.
struct Credit {
    /// The text that says what for, in a word or two. With "Help" it is the one that says it in a
    /// sentence.
    role: &'static str,
    name: &'static str,
    /// The terms on which esseFiN has something of theirs, as `licenses.txt` and the list of the
    /// Rust packages have them. Empty: it has nothing of theirs.
    licence: &'static str,
    url: &'static str,
    mark: Mark,
}

enum Mark {
    /// Their own, where one could be had: a picture in `assets/credits`, or of our own.
    Picture(&'static str),
    /// What they do, as a symbol.
    Symbol(Lucide),
}

use Mark::{Picture, Symbol};

const fn credit(role: &'static str, name: &'static str, licence: &'static str, url: &'static str, mark: Mark) -> Credit {
    Credit { role, name, licence, url, mark }
}

const GPL: &str = "GNU General Public License 2.0 or later";
const GPL_3: &str = "GNU General Public License 3.0";
const APACHE: &str = "Apache License 2.0";
const MIT: &str = "MIT License";
const EITHER: &str = "MIT License or Apache License 2.0";
const FONT: &str = "SIL Open Font License 1.1";

/// What other people run, at their own cost.
const SERVICES: &[Credit] = &[
    credit("CreditServer", "Jellyfin", "", "https://jellyfin.org", Picture("credits/jellyfin.png")),
    credit("CreditHost", "GitHub", "", SOURCE, Picture("credits/github.png")),
];

/// The software, texts, data and fonts inside esseFiN, or fetched for it.
const PARTS: &[Credit] = &[
    credit("CreditLanguage", "Rust", EITHER, "https://www.rust-lang.org", Picture("credits/rust.png")),
    credit("CreditEngine", "esseFiN-engine", GPL_3, "https://github.com/esseFiN-rs/esseFiN-engine", Picture("essefin/64.png")),
    credit("CreditEngineBase", "symphh-engine", GPL_3, "https://github.com/symphh-rs/symphh-engine", Picture("credits/symphh.png")),
    credit("CreditInterface", "GPUI", APACHE, "https://github.com/zed-industries/gpui", Picture("credits/gpui.png")),
    credit("CreditWidgets", "GPUI Kit", APACHE, "https://github.com/longbridge/gpui-kit", Picture("credits/gpui-kit.png")),
    credit("CreditVideos", "mpv", GPL, "https://mpv.io", Picture("credits/mpv.png")),
    credit("CreditDecoding", "FFmpeg", GPL, "https://ffmpeg.org", Symbol(Lucide::Film)),
    credit("CreditMpvWindows", "mpv-winbuild-cmake", GPL_3, "https://github.com/shinchiro/mpv-winbuild-cmake", Symbol(Lucide::Package)),
    credit("CreditMpvMac", "IINA", GPL_3, "https://iina.io", Symbol(Lucide::MonitorPlay)),
    credit("CreditTexts", "jellyfin-web", GPL, "https://github.com/jellyfin/jellyfin-web", Picture("credits/jellyfin.png")),
    credit("CreditSettings", "jellyfin-desktop", GPL, "https://github.com/jellyfin/jellyfin-desktop", Picture("credits/jellyfin.png")),
    credit("CreditWords", "Lindera and IPADIC", "MIT License, and the licence of IPADIC", "https://github.com/lindera/lindera", Picture("credits/lindera.png")),
    credit("CreditDictionary", "SudachiDict", APACHE, "https://github.com/WorksApplications/SudachiDict", Picture("credits/sudachidict.png")),
    credit("CreditColor", "material-colors", EITHER, "https://github.com/Aiving/material-colors", Symbol(Lucide::Palette)),
    credit("CreditNetwork", "reqwest", EITHER, "https://github.com/seanmonstar/reqwest", Symbol(Lucide::Globe)),
    credit("CreditMediaKeys", "zbus", MIT, "https://github.com/z-galaxy/zbus", Symbol(Lucide::KeyboardMusic)),
    credit("CreditIcons", "Lucide", "ISC License, in part MIT License", "https://lucide.dev", Picture("credits/lucide.png")),
    credit("CreditPlayerIcons", "Material Icons", APACHE, "https://fonts.google.com/icons", Picture("credits/google-fonts.png")),
    credit("CreditTextFont", "Rubik", FONT, "https://fonts.google.com/specimen/Rubik", Picture("credits/google-fonts.png")),
    credit("CreditDisplayFont", "Gabarito", FONT, "https://fonts.google.com/specimen/Gabarito", Picture("credits/google-fonts.png")),
    credit("CreditSubtitleFont", "Noto Sans", FONT, "https://fonts.google.com/noto", Picture("credits/google-fonts.png")),
];

/// Where the ideas came from.
const IDEAS: &[Credit] = &[
    credit("CreditLook", "sympHH", "", "https://github.com/symphh-rs/sympHH-desktop", Picture("credits/symphh.png")),
    credit("CreditDesign", "Material Design", "", "https://m3.material.io", Symbol(Lucide::Shapes)),
];

impl Credit {
    /// What for in a sentence, and on which terms.
    fn whole(&self) -> String {
        let what = tr(&format!("{}Help", self.role));
        if self.licence.is_empty() { what.into() } else { format!("{what} {}.", self.licence) }
    }

    fn mark(&self, p: Palette) -> Div {
        let tile = div().flex().flex_none().items_center().justify_center().size(MARK).rounded(px(6.)).overflow_hidden();
        match self.mark {
            // On white, which is what most of them are drawn for.
            Picture(file) => tile.bg(gpui_kit::white()).child(img(file).size(MARK).rounded(px(6.))),
            Symbol(icon) => tile.bg(p.surface_container_high).child(Icon::new(icon).xsmall().text_color(p.primary)),
        }
    }

    fn line(&self, beside: bool, p: Palette) -> Div {
        let (role, whole, url) = (tr(self.role), SharedString::from(self.whole()), self.url);
        let who = Link::new(self.role)
            .accessibility_label(format!("{role}: {}. {whole}", self.name))
            .href(url)
            .open_with(|url, _, _, cx| cx.open_url(url))
            .flex()
            .min_w_0()
            .mx(px(-8.))
            .px(px(6.))
            .gap(px(10.))
            .items_center()
            .rounded(px(8.))
            .border_2()
            .border_color(gpui_kit::transparent_black())
            .cursor_pointer()
            .hover(move |s| s.text_color(p.primary))
            .focus_visible(move |s| s.border_color(p.outline))
            .tooltip(move |window, cx| Tooltip::new(whole.clone()).build(window, cx))
            .child(self.mark(p))
            .child(
                div()
                    .min_w_0()
                    .font_family(DISPLAY_FONT)
                    .font_weight(FontWeight::MEDIUM)
                    .text_size(px(17.))
                    .line_height(px(24.))
                    .truncate()
                    .child(self.name),
            );
        // (Seen from outside, for the tests.)
        let who = div().id(SharedString::from(format!("credit-{}", self.role))).test_support().min_w_0().max_w_full().child(who);
        let role = div().min_w_0().text_sm().text_color(p.on_surface_variant).truncate().child(role);
        if beside {
            h_flex().gap(px(28.)).child(role.flex_1().text_right()).child(h_flex().flex_1().min_w_0().child(who))
        } else {
            v_flex().items_center().child(role).child(who)
        }
        .w_full()
        .max_w(WIDE)
    }
}

/// An act: its name between two thin rules, and who is in it.
fn act(name: &str, credits: &'static [Credit], beside: bool, p: Palette) -> Div {
    let rule = || div().flex_1().h(px(1.)).bg(p.outline_variant);
    let name = div().flex_none().text_xs().font_weight(FontWeight::MEDIUM).text_color(p.primary).child(tr(name).to_uppercase());
    v_flex()
        .w_full()
        .items_center()
        .gap_2()
        .child(h_flex().w_full().max_w(WIDE).pt(px(44.)).pb(px(14.)).gap_4().child(rule()).child(name).child(rule()))
        .children(credits.iter().map(|credit| credit.line(beside, p)))
}

pub fn about(p: Palette, window: &Window) -> Div {
    let beside = window.viewport_size().width >= BESIDE;
    let title = |size: f32| div().font_family(DISPLAY_FONT).text_size(px(size)).line_height(px(size * 1.25));
    let row = || h_flex().flex_wrap().justify_center().gap_2();
    let opens = |url: &'static str| move |_: &ClickEvent, _: &mut Window, cx: &mut App| cx.open_url(url);
    // The program itself, under a glow in the theme's colour.
    let program = v_flex()
        .w_full()
        .items_center()
        .pt(px(48.))
        .pb_2()
        .rounded(px(24.))
        .bg(linear_gradient(180., linear_color_stop(p.primary.opacity(0.16), 0.), linear_color_stop(p.primary.opacity(0.), 1.)))
        .child(mark(px(112.), window))
        .child(title(64.).pt_3().font_weight(FontWeight::SEMIBOLD).child(crate::NAME))
        .child(div().font_weight(FontWeight::MEDIUM).text_color(p.primary).child(tr_with("VersionN", &[env!("CARGO_PKG_VERSION")])))
        .child(div().pt(px(10.)).pb_5().px_4().text_center().text_color(p.on_surface_variant).child(env!("CARGO_PKG_DESCRIPTION")))
        .child(
            row()
                .child(pill("about-source", Some(Lucide::Github), tr("AboutSource")).primary().on_click(opens(SOURCE)))
                .child(pill("about-releases", Some(Lucide::Download), tr("AboutReleases")).outline().on_click(opens(PAGE))),
        );
    let end = v_flex()
        .pt(px(46.))
        .items_center()
        .gap_1()
        .text_center()
        .child(title(22.).font_weight(FontWeight::MEDIUM).child(tr("AboutThanks")))
        .child(div().text_sm().text_color(p.on_surface_variant).child(tr("AboutLicence")))
        .child(
            row()
                .pt_3()
                .child(pill("about-licence", Some(Lucide::Scale), tr("AboutReadLicence")).ghost().on_click(opens(LICENCE)))
                .child(pill("about-notices", Some(Lucide::FileText), tr("AboutNotices")).ghost().on_click(opens(NOTICES))),
        );
    v_flex()
        .w_full()
        .items_center()
        .pb_6()
        .child(program)
        .child(act("AboutServices", SERVICES, beside, p))
        .child(act("AboutParts", PARTS, beside, p))
        .child(act("AboutIdeas", IDEAS, beside, p))
        .child(end)
}

#[cfg(test)]
pub mod tests {
    use std::collections::HashSet;

    use essefin_engine::text::is_known;
    use gpui_kit::AssetSource as _;

    use super::{Credit, IDEAS, LICENCE, NOTICES, PARTS, Picture, SERVICES, SOURCE, Symbol};
    use crate::look::assets::AppAssets;

    fn all() -> impl Iterator<Item = &'static Credit> {
        SERVICES.iter().chain(PARTS).chain(IDEAS)
    }

    /// The text its credit stands under, and where it leads.
    pub fn links() -> Vec<(&'static str, &'static str)> {
        all().map(|credit| (credit.role, credit.url)).collect()
    }

    #[test]
    fn every_credit_says_what_for_and_where() {
        for credit in all() {
            let name = credit.name;
            assert!(is_known(credit.role) && is_known(&format!("{}Help", credit.role)), "{name}: its texts");
            assert!((1..=4).contains(&crate::words::tr(credit.role).split_whitespace().count()), "{name}: a role of a few words");
            assert!(credit.whole().ends_with('.'), "{name}: a sentence");
            assert!(credit.url.starts_with("https://"), "{name}: {}", credit.url);
            let bytes = match credit.mark {
                Picture(file) => AppAssets.load(file).unwrap().filter(|bytes| bytes.starts_with(b"\x89PNG")),
                Symbol(icon) => AppAssets.load(&gpui_kit::assets::IconNamed::path(icon)).unwrap(),
            };
            assert!(bytes.is_some(), "{name}: its mark is built in");
        }
        let different = |of: fn(&Credit) -> &str| all().map(of).collect::<HashSet<_>>().len();
        assert_eq!((different(|c| c.name), different(|c| c.role)), (all().count(), all().count()), "each is there once");
    }

    /// Whose work is in the program has to be named, on the terms it is there.
    #[test]
    fn what_the_notices_name_is_thanked() {
        let notices = include_str!("../../../licenses.txt");
        let own = [SOURCE, LICENCE, NOTICES];
        assert!(own.iter().all(|url| url.starts_with("https://github.com/esseFiN-rs/esseFiN-desktop")), "{own:?}");
        let rule = "=".repeat(80);
        let heads: Vec<&str> = notices.split(&*rule).skip(1).step_by(2).map(str::trim).collect();
        assert!(heads.len() >= 8, "{heads:?}");
        for part in PARTS {
            // The Rust packages have a list of their own, and the engines are ours.
            let packages = ["Rust", "esseFiN-engine", "symphh-engine", "GPUI", "GPUI Kit", "material-colors", "reqwest", "zbus"];
            let names = part.name.split(" and ").all(|name| notices.to_lowercase().contains(&name.to_lowercase()));
            assert!(names || packages.contains(&part.name), "{} is not in licenses.txt", part.name);
            assert!(!part.licence.is_empty(), "{}: its terms", part.name);
        }
        for font in ["Gabarito", "Rubik", "Noto Sans", "Material Icons", "Lucide"] {
            let part = PARTS.iter().find(|part| part.name == font).expect(font);
            let head = heads.iter().find(|head| head.starts_with(font)).expect(font);
            assert!(head.ends_with(part.licence), "{head}: {}", part.licence);
        }
    }
}
