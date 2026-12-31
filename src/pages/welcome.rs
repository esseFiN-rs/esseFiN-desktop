//! What is asked at the first start: the colours, and which dictionary for Japanese to fetch.

use essefin_engine::dictionaries::{Dictionaries, Dictionary, Selection};
use essefin_engine::preferences::{self, Choice, Kind, japanese};
use essefin_engine::settings::app::AppSettings;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::radio::Radio;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use serde_json::Value;

use super::mpv::pill;
use crate::look::mark::large_mark;
use crate::look::material::{self, DISPLAY_FONT, Material as _, Palette};
use crate::look::widgets::{headline, scroll_page, segmented};
use crate::words::{TEXTS, tr};

pub enum Said {
    /// Everything has to be drawn in other colours.
    Recolour,
    Done,
}

pub struct Welcome {
    app: AppSettings,
    dictionaries: Dictionaries,
    chosen: Selection,
    scroll: ScrollHandle,
}

impl EventEmitter<Said> for Welcome {}

/// A group of choices with its name.
fn card(name: SharedString, text: Option<SharedString>, p: Palette) -> Div {
    let name = div().font_family(DISPLAY_FONT).text_lg().font_weight(FontWeight::MEDIUM).child(name);
    let text = text.map(|text| div().text_sm().text_color(p.on_surface_variant).child(text));
    v_flex().p_5().gap_4().rounded(px(20.)).bg(p.surface_container_low).child(v_flex().gap_1().child(name).children(text))
}

impl Welcome {
    pub fn new(app: AppSettings, dictionaries: Dictionaries, cx: &mut Context<Self>) -> Self {
        // (The colours on the tiles follow the desktop's light and dark.)
        cx.observe_global::<gpui_kit::component::Theme>(|_, cx| cx.notify()).detach();
        Self { app, dictionaries, chosen: Selection::first(), scroll: ScrollHandle::new() }
    }

    fn set(&self, id: &str, value: &Value, cx: &mut Context<Self>) {
        preferences::set_appearance(&self.app, &TEXTS, id, value);
        cx.emit(Said::Recolour);
        cx.notify();
    }

    fn finish(&self, chosen: Selection, cx: &mut Context<Self>) {
        self.dictionaries.answer(chosen);
        cx.emit(Said::Done);
    }

    fn colours(&self, p: Palette, cx: &mut Context<Self>) -> Div {
        let looks = preferences::appearance(&self.app, &TEXTS);
        let all = card(tr("LabelColorStyle"), Some(tr("LabelColorStyleHelp")), p);
        let (mut colours, mut others) = (Vec::new(), Vec::new());
        for row in looks.cards.iter().flat_map(|c| &c.rows) {
            let Kind::Choice { options, now } = &row.kind else { continue };
            if row.id == "colorStyle" {
                let tiles = options.iter().enumerate().map(|(n, option)| self.tile(n, option, *now == Some(n), p, cx));
                colours.push(h_flex().flex_wrap().gap_3().children(tiles.collect::<Vec<_>>()));
            } else {
                let names: Vec<SharedString> = options.iter().map(|o| o.label.clone().into()).collect();
                let (id, values) = (row.id.clone(), options.iter().map(|o| o.value.clone()).collect::<Vec<_>>());
                let picked = cx.listener(move |this, picked: &Vec<usize>, _, cx| {
                    if let Some(value) = picked.first().and_then(|n| values.get(*n)) {
                        this.set(&id, value, cx);
                    }
                });
                let pills = segmented(format!("welcome-{}", row.id), &names, *now, picked).max_w_full();
                others.push(h_flex().flex_wrap().gap_3().justify_between().child(row.label.clone()).child(pills));
            }
        }
        all.children(colours).children(others)
    }

    /// A window of the app, small and in these colours.
    fn tile(&self, n: usize, option: &Choice, chosen: bool, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let style = serde_json::from_value(option.value.clone()).unwrap_or_default();
        let t = material::of(material::source(cx), style, cx.theme().is_dark());
        let line = |wide: f32, colour: Hsla| div().h(px(6.)).w(px(wide)).rounded_full().bg(colour);
        let window = h_flex()
            .h(px(74.))
            .w_full()
            .p_2()
            .gap_2()
            .items_start()
            .rounded(px(14.))
            .bg(t.surface_container)
            .child(v_flex().gap_1p5().child(div().size(px(14.)).rounded(px(5.)).bg(t.primary)).child(line(14., t.secondary_container)).child(line(14., t.outline_variant)))
            .child(
                v_flex()
                    .flex_1()
                    .h_full()
                    .p_2()
                    .gap_1p5()
                    .rounded(px(9.))
                    .bg(t.surface)
                    .child(line(40., t.on_surface))
                    .child(line(26., t.on_surface_variant))
                    .child(div().mt_auto().h(px(13.)).w(px(34.)).rounded_full().bg(t.primary)),
            );
        let value = option.value.clone();
        v_flex()
            .id(("welcome-color", n))
            .test_support()
            .role(Role::RadioButton)
            .aria_label(SharedString::from(option.label.clone()))
            .w(px(118.))
            .p_1()
            .gap_2()
            .items_center()
            .rounded(px(18.))
            .border_2()
            .border_color(if chosen { p.primary } else { transparent_black() })
            .cursor_pointer()
            .when(!chosen, |d| d.hover(|s| s.bg(p.hover())))
            .on_click(cx.listener(move |this, _, _, cx| this.set("colorStyle", &value, cx)))
            .child(window)
            .child(div().pb_1().text_sm().when(chosen, |d| d.font_weight(FontWeight::SEMIBOLD)).child(option.label.clone()))
    }

    fn dictionary(&self, dictionary: Dictionary, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let id = |what: &str| SharedString::from(format!("{what}-{}", dictionary.name().to_lowercase()));
        let words = v_flex()
            .flex_1()
            .min_w_0()
            .child(dictionary.name())
            .child(div().text_xs().text_color(p.on_surface_variant).child(japanese::about(dictionary, &TEXTS)));
        let tick = Checkbox::new(id("get"))
            .checked(self.chosen.wanted.contains(&dictionary))
            .accessibility_label(dictionary.name())
            .on_click(cx.listener(move |this, _: &bool, _, cx| {
                this.chosen.toggle(dictionary);
                cx.notify();
            }));
        let mark = Radio::new(id("use")).label(tr("TlSetupUse")).checked(self.chosen.in_use == Some(dictionary)).on_click(cx.listener(move |this, _: &bool, _, cx| {
            this.chosen.mark(dictionary);
            cx.notify();
        }));
        h_flex().gap_4().items_center().child(tick).child(words).child(div().flex_none().child(mark))
    }
}

impl Render for Welcome {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.m3();
        let some = !self.chosen.wanted.is_empty();
        let rows: Vec<AnyElement> = Dictionary::ALL.iter().map(|d| self.dictionary(*d, p, cx).into_any_element()).collect();
        let without = pill("welcome-without", None, tr("WelcomeWithoutDictionary")).ghost().on_click(cx.listener(|this, _, _, cx| this.finish(Selection::default(), cx)));
        let on = tr(if some { "WelcomeDownloadAndContinue" } else { "WelcomeContinue" });
        let on = pill("welcome-continue", some.then_some(Lucide::Download), on).primary().on_click(cx.listener(|this, _, _, cx| this.finish(this.chosen.clone(), cx)));
        let all = v_flex()
            .w_full()
            .max_w(px(680.))
            .m_auto()
            .gap_5()
            .child(
                v_flex()
                    .gap_1()
                    // (Over the words it would push the buttons out of a window of the usual height.)
                    .child(h_flex().gap_3().child(large_mark(px(40.), window)).child(headline(tr("WelcomeTitle"))))
                    .child(div().text_color(p.on_surface_variant).child(tr("WelcomeText"))),
            )
            .child(self.colours(p, cx))
            .child(card(tr("HeaderJapaneseDictionary"), Some(tr("JapaneseDictionaryHelp")), p).children(rows))
            .child(h_flex().flex_wrap().justify_end().gap_2().when(some, |d| d.child(without)).child(on));
        div().id("welcome").test_support().size_full().flex().child(scroll_page("welcome-page", &self.scroll).child(all))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use essefin_engine::dictionaries::{Dictionary, Selection, State};
    use essefin_engine::jellyfin::tokens::MemoryTokens;
    use essefin_engine::settings::app::AppSettings;
    use essefin_engine::settings::storage::Storage;
    use essefin_engine::settings::{ColorStyle, ThemeChoice};
    use gpui_kit::TestAppContext;
    use gpui_kit::component::WindowExt as _;
    use gpui_kit::test::TestWindowExt as _;

    use crate::trial::{self, Trial};

    fn there<V: 'static>(t: &mut Trial<'_, V>, id: &'static str) -> bool {
        t.cx.update(|window, _| window.try_find(id).is_some())
    }

    fn click<V: 'static>(t: &mut Trial<'_, V>, id: &'static str) {
        t.cx.update(|window, cx| window.click(id, cx));
        t.cx.run_until_parked();
    }

    /// Before anybody signs in; what is chosen holds at once, and nothing is asked twice.
    #[gpui_kit::test]
    fn the_first_start_asks_for_colours_and_a_dictionary(cx: &mut TestAppContext) {
        let storage = Storage::in_memory();
        let app = AppSettings::new(storage.clone());
        let all = trial::dictionaries(app.clone(), true);
        let mut t = trial::first(storage, Arc::new(MemoryTokens::default()), all.clone(), cx);
        t.until("the questions", |cx| cx.update(|window, _| window.try_find("welcome").is_some()));
        assert!(!there(&mut t, "connect") && !there(&mut t, "home"));
        assert_eq!(app.color_style(), ColorStyle::Mono, "black, white and grey");

        // Places: monochrome, tonal, faithful, vibrant, expressive.
        t.cx.update(|window, cx| window.click(("welcome-color", 3usize), cx));
        t.cx.update(|window, cx| window.click(("welcome-theme", 1usize), cx));
        t.cx.run_until_parked();
        assert_eq!((app.color_style(), app.theme()), (ColorStyle::Vibrant, ThemeChoice::Light));

        click(&mut t, "use-sudachidict");
        click(&mut t, "get-ipadic");
        // Escape is no answer.
        t.cx.simulate_keystrokes("escape");
        assert!(there(&mut t, "welcome") && !app.welcomed());
        click(&mut t, "welcome-continue");
        assert!(app.welcomed() && !there(&mut t, "welcome"));
        assert_eq!(app.dictionaries(), Selection { wanted: vec![Dictionary::Sudachi], in_use: Some(Dictionary::Sudachi) });
        t.until("the dictionary", |_| all.states().contains(&(Dictionary::Sudachi, State::InUse)));
        t.until("the servers", |cx| cx.update(|window, _| window.try_find("connect").is_some()));
    }

    /// Behind it the page to sign in with waits, and its field has the keys as soon as it shows.
    #[gpui_kit::test]
    fn the_keys_are_where_one_looks(cx: &mut TestAppContext) {
        let storage = Storage::in_memory();
        let all = trial::dictionaries(AppSettings::new(storage.clone()), true);
        let fake = trial::server();
        let mut t = trial::first(storage, Arc::new(MemoryTokens::default()), all, cx);
        t.cx.simulate_keystrokes("f1");
        t.until("the shortcuts", |cx| cx.update(|window, _| window.try_find("shortcuts").is_some()));
        t.cx.simulate_keystrokes("escape");
        t.cx.run_until_parked();
        click(&mut t, "welcome-without");
        t.cx.simulate_input(&fake.addr.to_string());
        t.cx.simulate_keystrokes("enter");
        t.until("the sign-in page", |cx| cx.update(|window, _| window.try_find("typing").is_some()));
    }

    #[gpui_kit::test]
    fn no_dictionary_is_fetched_for_those_who_want_none(cx: &mut TestAppContext) {
        let storage = Storage::in_memory();
        let app = AppSettings::new(storage.clone());
        let all = trial::dictionaries(app.clone(), true);
        let mut t = trial::first(storage, Arc::new(MemoryTokens::default()), all.clone(), cx);
        click(&mut t, "welcome-without");
        assert!(app.welcomed() && !there(&mut t, "welcome"));
        assert_eq!(app.dictionaries(), Selection::default());
        assert!(all.states().iter().all(|(_, s)| *s == State::Missing));
    }

    /// It is said once, with a way to try again.
    #[gpui_kit::test]
    fn a_dictionary_that_does_not_come_is_told_of(cx: &mut TestAppContext) {
        let storage = Storage::in_memory();
        let mut t = trial::first(storage.clone(), Arc::new(MemoryTokens::default()), trial::dictionaries(AppSettings::new(storage), false), cx);
        click(&mut t, "welcome-continue");
        let notes = |cx: &mut gpui_kit::VisualTestContext| cx.update(|window, cx| window.notifications(cx).len());
        t.until("the note", |cx| notes(cx) == 1);
        assert!(there(&mut t, "dictionary-again"));
    }
}
