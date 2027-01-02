//! Settings: a page for each kind, and a field that looks through all of them.

mod about;
mod drawings;
mod home_screen;
mod look;
mod mpv;
mod rows;

use std::rc::Rc;
use std::sync::Arc;

use essefin_engine::dictionaries::Dictionaries;
use essefin_engine::preferences::{self, Card, Page, Preferences, Tab, japanese, pictures as stored, updates as version};
use essefin_engine::jellyfin::pictures::Pictures;
use essefin_engine::settings::app::AppSettings;
use essefin_engine::settings::desktop::DesktopSettings;
use essefin_engine::updates::Updates;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use serde_json::Value;

pub use self::home_screen::Arrange;
use self::mpv::Mpv;
use self::rows::Kept;
use crate::look::material::{DISPLAY_FONT, Material as _, Palette};
use crate::look::pictures::Gallery;
use crate::look::widgets::{empty_state, headline, scroll_page, segmented};
use crate::pages::home::HomePage;
use crate::player::Player;
use crate::system::updates::PAGE;
use crate::words::{TEXTS, tr, tr_with};

/// The switch that shows subtitles over the whole window.
const WHOLE: &str = "previewWhole";
/// Under this width a control stands below its words.
const NARROW: Pixels = px(900.);
/// No wider, so that a control stays near its words.
const WIDEST: Pixels = px(960.);

/// The colours were changed, and everything has to be drawn in them.
pub struct Recolour {
    /// Another one was chosen, which is to be seen at once.
    pub chosen: bool,
}

pub struct SettingsPage {
    app: AppSettings,
    dictionaries: Dictionaries,
    updates: Updates,
    pictures: Pictures,
    desktop: DesktopSettings,
    tab: Tab,
    search: Entity<InputState>,
    /// Only while somebody is signed in, as these are.
    preferences: Option<Preferences>,
    /// Those pages, and all that are shown.
    theirs: Arc<Vec<Page>>,
    shown: Rc<Vec<Page>>,
    mpv: Option<Entity<Mpv>>,
    /// What there is on Home, for the small window that shows how it will look.
    home: Option<WeakEntity<HomePage>>,
    kept: Kept,
    /// The preview of subtitles is over the whole window.
    whole: bool,
    scroll: ScrollHandle,
    _following: Task<()>,
    _fetching: [Task<()>; 3],
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<Recolour> for SettingsPage {}
impl EventEmitter<Restart> for SettingsPage {}
impl EventEmitter<Arrange> for SettingsPage {}

/// The new version is wanted now, and the program has to end for it.
pub struct Restart;

/// A group of settings with its name.
fn card(name: impl Into<SharedString>, p: Palette) -> Div {
    let name = h_flex().font_family(DISPLAY_FONT).text_lg().font_weight(FontWeight::MEDIUM).child(name.into());
    v_flex().p_5().gap_5().rounded(px(16.)).bg(p.surface_container_low).child(name)
}

impl SettingsPage {
    pub fn new(app: AppSettings, dictionaries: Dictionaries, updates: Updates, desktop: DesktopSettings, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(tr("SearchSettings")));
        let _subscriptions = vec![
            cx.subscribe(&search, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.other_rows(cx);
                }
            }),
            cx.on_release(|this, _| this.preferences = None),
        ];
        let pictures = Gallery::store(cx);
        let (mut states, mut version, mut kept) = (dictionaries.watch(), updates.watch(), pictures.stored());
        let _fetching = [
            cx.spawn(async move |this, cx| {
                while states.changed().await.is_ok() && this.update(cx, |_, cx| cx.notify()).is_ok() {}
            }),
            cx.spawn(async move |this, cx| {
                while version.changed().await.is_ok() && this.update(cx, |_, cx| cx.notify()).is_ok() {}
            }),
            cx.spawn(async move |this, cx| {
                while kept.changed().await.is_ok() && this.update(cx, |_, cx| cx.notify()).is_ok() {}
            }),
        ];
        Self {
            app,
            dictionaries,
            updates,
            pictures,
            _fetching,
            desktop,
            tab: Tab::Appearance,
            search,
            preferences: None,
            theirs: Arc::default(),
            shown: Rc::default(),
            mpv: None,
            home: None,
            kept: Kept::default(),
            whole: false,
            scroll: ScrollHandle::new(),
            _following: Task::ready(()),
            _subscriptions,
        }
    }

    /// Who is signed in has this player, or nobody is.
    pub fn follow(&mut self, player: Option<&Player>, window: &mut Window, cx: &mut Context<Self>) {
        self.leave_rows(cx);
        self.mpv = player.map(|player| {
            let (config, settings) = (player.mpv_config(), self.desktop.clone());
            cx.new(|cx| Mpv::new(config, settings, window, cx))
        });
        self.home = None;
        // (The player here follows all of them.)
        self.preferences = player.map(Player::whole_preferences);
        self.shown = Rc::default();
        self._following = match self.preferences.as_ref().map(Preferences::watch) {
            Some(mut pages) => cx.spawn(async move |this, cx| {
                while pages.changed().await.is_ok() && this.update(cx, |_, cx| cx.notify()).is_ok() {}
            }),
            None => Task::ready(()),
        };
        self.tab = Tab::Appearance;
        cx.notify();
    }

    /// The home page of who is signed in.
    pub fn follow_home(&mut self, home: &Entity<HomePage>) {
        self.home = Some(home.downgrade());
    }

    /// To the field that finds a setting.
    pub fn find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search.update(cx, |search, cx| search.focus(window, cx));
    }

    /// Somebody comes to these pages.
    pub fn opened(&mut self, cx: &mut Context<Self>) {
        if let Some(preferences) = &self.preferences {
            preferences.open();
        }
        self.pictures.count();
        self.look_into_files(cx);
    }

    /// Other programs change them too.
    fn look_into_files(&self, cx: &mut Context<Self>) {
        if let Some(mpv) = self.mpv.as_ref().filter(|_| self.tab == Tab::Mpv) {
            mpv.update(cx, |mpv, cx| mpv.count(cx));
        }
    }

    fn other_rows(&mut self, cx: &mut Context<Self>) {
        self.leave_rows(cx);
        self.scroll.set_offset(Point::default());
        cx.notify();
    }

    fn set(&mut self, id: &str, value: &Value, cx: &mut Context<Self>) {
        let looks = preferences::whole_appearance(&self.app, &TEXTS);
        if looks.cards.iter().flat_map(|c| &c.rows).any(|r| r.id == id) {
            preferences::set_appearance(&self.app, &TEXTS, id, value);
            cx.emit(Recolour { chosen: id == rows::PALETTE });
        } else if [stored::LIMIT, stored::KEPT].contains(&id) {
            stored::set(&self.app, &self.pictures, &TEXTS, id, value);
        } else if id == version::VERSION && value == version::RESTART {
            cx.emit(Restart);
        } else if id == version::VERSION && value == version::PAGE {
            cx.open_url(PAGE);
        } else if version::card(&self.updates, &self.desktop, &TEXTS).rows.iter().any(|r| r.id == id) {
            version::set(&self.updates, &self.desktop, &TEXTS, id, value);
        } else if id.starts_with("main.") {
            preferences::set_window(&self.desktop, &TEXTS, id, value);
        } else if id.starts_with("dictionary:") {
            japanese::set(&self.dictionaries, &TEXTS, id, value);
        } else if Self::is_edit(id, value) {
            cx.emit(Arrange);
        } else if let Some(preferences) = &self.preferences {
            preferences.set(id, value);
        } else {
            preferences::set_home_screen_away(&self.app, &TEXTS, id, value);
        }
        cx.notify();
    }

    /// Everything as it is now, also what was changed a moment ago.
    fn now(&mut self, cx: &App) -> Rc<Vec<Page>> {
        let mut looks = preferences::whole_appearance(&self.app, &TEXTS);
        let theirs = self.preferences.as_ref().map(Preferences::pages).unwrap_or_default();
        // (Of a page that both have there is one. Somebody who is signed in has more to choose on it.)
        match theirs.iter().find(|page| page.tab == looks.tab) {
            Some(page) => looks.cards.extend(page.cards.iter().cloned()),
            None => looks.cards.push(preferences::home_screen_away(&self.app, &TEXTS)),
        }
        looks.cards.push(preferences::window(&self.desktop, &TEXTS));
        looks.cards.push(stored::card(&self.app, &self.pictures, &TEXTS));
        looks.cards.push(version::card(&self.updates, &self.desktop, &TEXTS));
        let words = japanese::card(&self.dictionaries, &TEXTS);
        let same = |p: &Page| p.tab != Tab::Subtitles || p.cards.last() == Some(&words);
        if self.shown.first() != Some(&looks) || !Arc::ptr_eq(&theirs, &self.theirs) || !self.shown.iter().all(same) {
            let with = |page: &Page| {
                let mut page = page.clone();
                if page.tab == Tab::Subtitles {
                    page.cards.push(words.clone());
                }
                page
            };
            let own = self.mpv.as_ref().map(|mpv| mpv.read(cx).page());
            let last = Page { tab: Tab::About, title: tr(Tab::About.title_key()).into(), cards: Vec::new() };
            self.shown = Rc::new(std::iter::once(looks).chain(theirs.iter().filter(|page| page.tab != Tab::Appearance).map(with)).chain(own).chain([last]).collect());
            self.theirs = theirs;
        }
        self.shown.clone()
    }

    /// The tabs and their names.
    fn tabs(&self, _: &App) -> Vec<(Tab, SharedString)> {
        self.shown.iter().map(|page| (page.tab, page.title.clone().into())).collect()
    }

    fn strip(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let tabs = self.tabs(cx);
        let names: Vec<SharedString> = tabs.iter().map(|(_, name)| name.clone()).collect();
        let now = tabs.iter().position(|(tab, _)| *tab == self.tab);
        let picked = cx.listener(move |this, picked: &Vec<usize>, _, cx| {
            if let Some((tab, _)) = picked.first().and_then(|n| tabs.get(*n)) {
                this.tab = *tab;
                this.other_rows(cx);
                this.look_into_files(cx);
            }
        });
        h_flex().child(segmented("settings-tab", &names, now, picked).max_w_full().flex_wrap())
    }

    fn search_field(&self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let input = Input::new(&self.search)
            .appearance(false)
            .cleanable(true)
            .aria_label(tr("SearchSettings"))
            .prefix(Icon::new(Lucide::Search).small().text_color(p.on_surface_variant));
        h_flex()
            .id("settings-search")
            .test_support()
            .w(px(300.))
            .max_w_full()
            .h(px(40.))
            .px_3()
            .rounded_full()
            .bg(p.surface_container_high)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" && !this.search.read(cx).value().is_empty() {
                    cx.stop_propagation();
                    this.search.update(cx, |search, cx| search.set_value("", window, cx));
                    this.other_rows(cx);
                }
            }))
            .child(input)
    }

    fn card_of(&mut self, card_: &Card, narrow: bool, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let note = (!card_.note.is_empty()).then(|| div().max_w(px(640.)).text_sm().text_color(p.on_surface_variant).child(card_.note.clone()));
        let rows: Vec<AnyElement> = card_.rows.iter().map(|row| self.row(row, None, narrow, p, window, cx)).collect();
        card(card_.title.clone(), p).children(note).children(rows)
    }

    /// What was looked for, each as it stands on its page.
    fn found(&mut self, pages: &[Page], text: &str, narrow: bool, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let found = preferences::find(pages, text);
        if found.is_empty() {
            let nothing = empty_state(Lucide::Search, &tr("NoResults"), &tr_with("SearchResultsEmpty", &[text]), p);
            return div().id("settings-none").test_support().child(nothing).into_any_element();
        }
        let mut rows = Vec::new();
        for f in &found {
            rows.push(match (f.tab, &self.mpv) {
                (Tab::Mpv, Some(mpv)) => {
                    let way = mpv.update(cx, |mpv, cx| mpv.found(&f.row.id, p, cx));
                    // The last options are typed on their own page.
                    way.unwrap_or_else(|| self.to_extra(f.row.label.clone().into(), p, cx).into_any_element())
                }
                _ => self.row(&f.row, Some(&f.place), narrow, p, window, cx),
            });
        }
        v_flex().p_5().gap_5().rounded(px(16.)).bg(p.surface_container_low).children(rows).into_any_element()
    }

    fn to_extra(&self, name: SharedString, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        mpv::way("settings-mpv-to-extra", Lucide::Pencil, name, "mpv".into(), p).on_click(cx.listener(|this, _, window, cx| {
            this.tab = Tab::Mpv;
            this.search.update(cx, |search, cx| search.set_value("", window, cx));
            this.other_rows(cx);
            this.look_into_files(cx);
        }))
    }

    #[cfg(test)]
    fn ids(&self, _: &App) -> Vec<SharedString> {
        let page = self.shown.iter().find(|page| page.tab == self.tab);
        page.into_iter().flat_map(|p| &p.cards).flat_map(|c| &c.rows).map(|r| r.id.clone().into()).collect()
    }

    /// How many there are to choose from.
    #[cfg(test)]
    fn choices(&self, id: &str, _: &App) -> usize {
        let rows = self.shown.iter().flat_map(|p| &p.cards).flat_map(|c| &c.rows);
        rows.filter(|r| r.id == id).map(|r| if let preferences::Kind::Choice { options, .. } = &r.kind { options.len() } else { 0 }).sum()
    }
}

impl Render for SettingsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.m3();
        let pages = self.now(cx);
        let narrow = window.viewport_size().width < NARROW;
        let head = h_flex().flex_wrap().justify_between().items_center().gap_4().child(headline(tr("Settings"))).child(self.search_field(p, cx));
        let page = scroll_page("settings", &self.scroll);
        let column = v_flex().w_full().max_w(WIDEST).mx_auto().gap_8().child(head);
        let looked_for = self.search.read(cx).value().trim().to_owned();
        if !looked_for.is_empty() {
            return page.child(column.child(self.found(&pages, &looked_for, narrow, p, window, cx)));
        }
        // (A tab can go: somebody lost the right to what is on it.)
        if !pages.iter().any(|page| page.tab == self.tab) {
            self.tab = Tab::Appearance;
        }
        let column = column.child(self.strip(cx));
        if self.tab == Tab::Mpv {
            return page.child(column.children(self.mpv.clone()));
        }
        if self.tab == Tab::About {
            return page.child(column.child(about::about(p, window)));
        }
        let tab = self.tab;
        let cards: Vec<Div> = pages.iter().filter(|page| page.tab == tab).flat_map(|page| &page.cards).map(|card| self.card_of(card, narrow, p, window, cx)).collect();
        let all = (self.whole && self.tab == Tab::Subtitles).then(|| self.over_all(&pages, window, cx)).flatten();
        page.child(column.child(v_flex().gap_4().children(cards).children(all)))
    }
}

#[cfg(test)]
mod tests;
