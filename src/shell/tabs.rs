//! The tabs: Home, the libraries and the favorites. Where they are is chosen in the settings, and so
//! is which there are and in which order.

use std::collections::HashMap;

use essefin_engine::jellyfin::route::Route;
use essefin_engine::preferences::home_screen as card;
use essefin_engine::settings::home_screen::{FAVOURITES_TAB, HOME_TAB, TabPlace, moved};
use essefin_engine::updates::State as Newer;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{FocusableExt as _, Icon, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::{FOOT, SIDE, Shell, Stage, TITLE_BAR};
use crate::look::material::{DISPLAY_FONT, Material as _, Palette};
use crate::look::widgets::icon_button;
use crate::places::{FAVOURITES, HOME, SETTINGS};
use crate::words::tr;

const RAIL: f32 = 88.;
const RAIL_TOP: f32 = 12.;
const RAIL_TAB: f32 = 55.;
const RAIL_GAP: f32 = 16.;
/// The line between two groups, with what is free around it.
const LINE: f32 = 1. + RAIL_GAP;
const SLIM: f32 = 64.;
const SLIM_TAB: f32 = 44.;
const SLIM_GAP: f32 = 8.;
const WIDE: f32 = 216.;
const WIDE_TAB: f32 = 44.;
const WIDE_GAP: f32 = 2.;
/// In the title bar: how high a tab is, how wide one without its name, and what is free around a name.
const TOP_TAB: f32 = 36.;
const TOP_SIGN: f32 = 44.;
const TOP_AROUND: f32 = 54.;
const TOP_GAP: f32 = 4.;
/// Beside the tabs in the title bar: the name of the program, and what stands at the right.
const TOP_NAME: f32 = 132.;
const TOP_RIGHT: f32 = 152.;
/// What there is to say of an update, the buttons of the window, and those of a Mac.
const TOP_UPDATE: f32 = 200.;
const TOP_BUTTONS: f32 = 112.;
/// The field that searches, beside tabs: at least and at most.
const SEARCH: (f32, f32) = (180., 280.);
/// The words of the page's head: the open one and the others.
const OPEN_WORD: f32 = 38.;
const WORD: f32 = 24.;
const WORD_GAP: f32 = 28.;
const WORDS: f32 = 68.;
const DOCK: f32 = 56.;
const DOCK_SIGN: f32 = 48.;
/// Under the bar that floats.
const DOCK_UNDER: f32 = 16.;

/// What the tabs leave of the window to the page. The pages ask for it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Around {
    /// Free at the left of the page.
    pub side: f32,
    /// So much of its foot is covered.
    pub foot: f32,
    /// The names stand over it: it needs no headline where it is the page of a tab.
    pub named: bool,
}

impl Default for Around {
    fn default() -> Self {
        Self::of(TabPlace::Rail)
    }
}

impl Global for Around {}

impl Around {
    fn of(place: TabPlace) -> Self {
        let side = match place {
            TabPlace::Rail | TabPlace::Groups => RAIL,
            TabPlace::Slim => SLIM,
            TabPlace::WideList => WIDE,
            TabPlace::Top | TabPlace::Title | TabPlace::Dock => SIDE,
        };
        Self { side, foot: if place == TabPlace::Dock { DOCK + 2. * DOCK_UNDER } else { 0. }, named: place == TabPlace::Title }
    }
}

/// How it is now.
pub fn around(cx: &App) -> Around {
    cx.try_global::<Around>().copied().unwrap_or_default()
}

/// How much of the window a page has from side to side.
pub fn room(window: &Window, cx: &App) -> f32 {
    f32::from(window.viewport_size().width) - around(cx).side - SIDE
}

/// A place the tabs lead to.
#[derive(Clone)]
pub struct Tab {
    /// The id of the library, or what the settings call the others.
    pub id: String,
    pub name: SharedString,
    pub icon: Lucide,
    pub route: Route,
}

impl Tab {
    /// Where only signs are seen, shows and anime would be the same.
    fn sign(&self) -> Lucide {
        if self.icon == Lucide::Tv && self.name.to_lowercase().contains("anime") { Lucide::Sparkles } else { self.icon }
    }

    fn is_library(&self) -> bool {
        ![HOME, FAVOURITES, SETTINGS].contains(&self.route)
    }
}

/// A tab that is being carried to another place.
#[derive(Clone)]
struct Carried(Tab, Point<Pixels>);

impl Render for Carried {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.m3();
        // (Where the pointer is, wherever the tab was taken.)
        div().pl(self.1.x + px(8.)).pt(self.1.y + px(8.)).child(
            h_flex()
                .h(px(40.))
                .px_4()
                .gap_2()
                .rounded_full()
                .bg(p.secondary_container)
                .text_color(p.on_secondary_container)
                .shadow_lg()
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .child(Icon::new(self.0.icon).with_size(px(18.)))
                .child(self.0.name.clone()),
        )
    }
}

/// One thing of the bar.
enum Thing {
    Tab(Box<Tab>),
    /// The libraries there was no room for.
    More(Vec<Tab>),
}

impl Thing {
    fn leads_to(&self, route: &Route) -> bool {
        match self {
            Thing::Tab(tab) => tab.route == *route,
            Thing::More(tabs) => tabs.iter().any(|tab| tab.route == *route),
        }
    }
}

/// All of them, as they are drawn now.
struct Bar {
    things: Vec<Thing>,
    /// The one that is open.
    here: Option<usize>,
    keys: Vec<FocusHandle>,
    /// The one that the keys are on.
    ring: Option<usize>,
    /// They can be carried to another place.
    loose: bool,
}

/// How many of these go into so much room.
fn places(room: f32, one: f32, gap: f32) -> usize {
    ((room + gap) / (one + gap)).max(0.) as usize
}

/// How many of the libraries there are places for, beside `others` and, when it is not all of them,
/// More.
fn fitting(places: usize, libraries: usize, others: usize) -> usize {
    if libraries + others <= places { libraries } else { places.saturating_sub(others + 1) }
}

/// The libraries there is no place for go into More, which comes last or where `last` says so.
fn fitted(tabs: Vec<Tab>, places: usize, last: bool) -> Vec<Thing> {
    let libraries = tabs.iter().filter(|tab| tab.is_library()).count();
    let keep = fitting(places, libraries, tabs.len() - libraries);
    let (mut things, mut more, mut seen, mut end) = (Vec::new(), Vec::new(), 0, 0);
    for tab in tabs {
        seen += usize::from(tab.is_library());
        if tab.is_library() && seen > keep {
            more.push(tab);
        } else {
            end = if tab.is_library() || tab.route == HOME { things.len() + 1 } else { end };
            things.push(Thing::Tab(Box::new(tab)));
        }
    }
    if !more.is_empty() {
        things.insert(if last { things.len() } else { end }, Thing::More(more));
    }
    things
}

/// What of the tabs is seen in a line this wide: whether their names are, and how many places there
/// are. `names`: how wide each is with its name. `open`: the one that always has it. `sign`: how wide one is
/// without.
fn in_a_line(room: f32, names: &[f32], open: Option<usize>, sign: f32, gap: f32) -> (bool, usize) {
    let gaps = gap * names.len().saturating_sub(1) as f32;
    if names.iter().sum::<f32>() + gaps <= room {
        return (true, names.len());
    }
    let more = open.map_or(0., |n| names[n] - sign);
    (false, places(room - more, sign, gap))
}

/// How many words there is room for, and how wide the one is that leads to the others.
fn words_in_a_line(room: f32, words: &[f32], more: f32) -> usize {
    let gaps = WORD_GAP * words.len().saturating_sub(1) as f32;
    if words.iter().sum::<f32>() + gaps <= room {
        return words.len();
    }
    let mut left = room - more;
    words.iter().take_while(|word| { left -= **word + WORD_GAP; left >= 0. }).count() + 1
}

fn width_of(text: &SharedString, size: f32, font: Option<&'static str>, window: &Window) -> f32 {
    let mut style = window.text_style();
    if let Some(family) = font {
        style.font_family = family.into();
    }
    style.font_weight = FontWeight::MEDIUM;
    f32::from(window.text_system().shape_line(text.clone(), px(size), &[style.to_run(text.len())], None).width).ceil()
}

impl Shell {
    pub(super) fn tab_place(&self) -> TabPlace {
        self.settings.tab_place()
    }

    /// Tells the pages how much room they have. `inside`: there are tabs.
    pub(super) fn make_room(&self, inside: bool, cx: &mut App) {
        let now = if inside { Around::of(self.tab_place()) } else { Around { side: SIDE, foot: 0., named: false } };
        if around(cx) != now {
            cx.set_global(now);
        }
    }

    /// Those that are shown, in their order.
    pub(super) fn tabs(&self, cx: &App) -> Vec<Tab> {
        let Stage::SignedIn(session, _) = &self.stage else { return Vec::new() };
        let libraries = self.libraries(cx);
        let order = card::tabs(session, libraries.iter().map(|tab| tab.id.clone()).collect());
        let mut all: HashMap<String, Tab> = libraries.into_iter().map(|tab| (tab.id.clone(), tab)).collect();
        all.insert(HOME_TAB.into(), Tab { id: HOME_TAB.into(), name: tr("Home"), icon: Lucide::House, route: HOME });
        all.insert(FAVOURITES_TAB.into(), Tab { id: FAVOURITES_TAB.into(), name: tr("Favorites"), icon: Lucide::Heart, route: FAVOURITES });
        let off = session.settings.app().tabs_off();
        order.into_iter().filter(|id| !off.contains(id)).filter_map(|id| all.remove(&id)).collect()
    }

    /// Carried onto another one: it takes its place.
    fn carry(&self, tab: &str, to: &str, cx: &mut Context<Self>) {
        let Stage::SignedIn(session, _) = &self.stage else { return };
        let all = card::tabs(session, self.libraries(cx).into_iter().map(|tab| tab.id).collect());
        let place = |of: &str| all.iter().position(|id| id == of);
        card::order_tabs(session, &all, &moved(&all, tab, to, place(tab) < place(to)));
        cx.notify();
    }

    /// Tab reaches the bar once, at the place one is at, and the arrows go on from there.
    fn bar(&self, things: Vec<Thing>, window: &mut Window, cx: &mut Context<Self>) -> Bar {
        let keys: Vec<_> = (0..things.len()).map(|n| window.use_keyed_state(("tab-keys", n), cx, |_, cx| cx.focus_handle()).read(cx).clone()).collect();
        let focused = keys.iter().position(|keys| keys.is_focused(window));
        let here = things.iter().position(|thing| thing.leads_to(self.places.now()));
        let stop = focused.or(here).unwrap_or(0);
        let keys = keys.into_iter().enumerate().map(|(n, keys)| keys.tab_stop(n == stop)).collect();
        let loose = matches!(&self.stage, Stage::SignedIn(_, home) if home.read(cx).is_arranging()) && *self.places.now() == HOME;
        Bar { things, here, keys, ring: focused.filter(|_| window.last_input_was_keyboard()), loose }
    }

    /// What holds them, and the arrow keys among them.
    fn list(&self, bar: &Bar, down: bool) -> Stateful<Div> {
        let keys = bar.keys.clone();
        div()
            .id("rail")
            .role(Role::TabList)
            .aria_label(tr("HeaderNavigation"))
            .aria_orientation(if down { Orientation::Vertical } else { Orientation::Horizontal })
            .flex()
            .flex_none()
            .when(down, |d| d.flex_col())
            .on_key_down(move |press, window, cx| {
                let Some(at) = keys.iter().position(|keys| keys.is_focused(window)) else { return };
                let to = match press.keystroke.key.as_str() {
                    _ if press.keystroke.modifiers.modified() => return,
                    "up" if down => (at + keys.len() - 1) % keys.len(),
                    "down" if down => (at + 1) % keys.len(),
                    "left" if !down => (at + keys.len() - 1) % keys.len(),
                    "right" if !down => (at + 1) % keys.len(),
                    "home" => 0,
                    "end" => keys.len() - 1,
                    _ => return,
                };
                cx.stop_propagation();
                keys[to].focus(window, cx);
            })
    }

    /// Tab `n`, drawn as `face`. `says`: its name is not seen, and is said where the pointer rests.
    fn tab(&self, bar: &Bar, n: usize, tab: &Tab, face: Div, says: bool, cx: &mut Context<Self>) -> AnyElement {
        let (route, name) = (tab.route.clone(), tab.name.clone());
        let id: ElementId = if route == SETTINGS { "settings".into() } else { ("tab", n).into() };
        let face = face
            .id(id)
            .cursor_pointer()
            .role(Role::Tab)
            .aria_label(tab.name.clone())
            .aria_selected(bar.here == Some(n))
            .test_support()
            .track_focus(&bar.keys[n])
            // A click leaves the keys where they are, as a letter typed there goes to a title.
            .on_any_mouse_down(|_, window, _| window.prevent_default())
            .on_click(cx.listener(move |this, _, window, cx| this.go(route.clone(), window, cx)))
            .when(says && !bar.loose, |d| d.tooltip(move |window, cx| Tooltip::new(name.clone()).build(window, cx)));
        // (In groups these two have a place of their own.)
        let stays = tab.route == SETTINGS || (self.tab_place() == TabPlace::Groups && !tab.is_library());
        if !bar.loose || stays {
            return face.into_any_element();
        }
        let (own, colour) = (tab.id.clone(), cx.m3().primary.opacity(0.3));
        face.on_drag(tab.clone(), |tab, offset, _, cx| cx.new(|_| Carried(tab.clone(), offset)))
            .drag_over::<Tab>(move |style, _, _, _| style.bg(colour).rounded(px(16.)))
            .on_drop(cx.listener(move |this, tab: &Tab, _, cx| this.carry(&tab.id, &own, cx)))
            .into_any_element()
    }

    /// The libraries there is no room for.
    fn more(&self, bar: &Bar, n: usize, tabs: &[Tab], face: Div, from: Anchor, cx: &mut Context<Self>) -> AnyElement {
        let (this, tabs, keys) = (cx.weak_entity(), tabs.to_vec(), &bar.keys[n]);
        let button = Button::new("more").ghost().p_0().h_auto().track_focus(keys).tab_stop(keys.tab_stop).focus_ring(false);
        let button = button.accessibility_label(tr("MoreLibraries")).aria_selected(bar.here == Some(n));
        let menu = button.child(face).dropdown_menu_with_anchor(from, move |menu, _, _| {
            tabs.iter().fold(menu.min_w(px(180.)).scrollable(tabs.len() > 12), |menu, tab| {
                let (this, route) = (this.clone(), tab.route.clone());
                menu.item(PopupMenuItem::new(tab.name.clone()).icon(Icon::new(tab.icon)).on_click(move |_, window, cx| {
                    _ = this.update(cx, |this, cx| this.go(route.clone(), window, cx));
                }))
            })
        });
        menu.into_any_element()
    }

    /// Everything in the bar, each drawn by `face`: told its name, its icon, whether it is open and
    /// whether the keys are on it. `signs`: it shows no names, but that of the open one if `named`.
    fn all(&self, bar: &Bar, signs: bool, named: bool, from: Anchor, face: impl Fn(Face) -> Div, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let draw = |(n, thing): (usize, &Thing)| {
            let (open, ring) = (bar.here == Some(n), bar.ring == Some(n));
            match thing {
                Thing::Tab(tab) => {
                    let bare = signs && !(named && open);
                    let drawn = face(Face { name: tab.name.clone(), icon: if signs { tab.sign() } else { tab.icon }, open, ring, bare });
                    self.tab(bar, n, tab, drawn, bare, cx)
                }
                Thing::More(tabs) => {
                    let drawn = face(Face { name: tr("MoreLibraries"), icon: Lucide::Ellipsis, open, ring, bare: signs });
                    self.more(bar, n, tabs, drawn, from, cx)
                }
            }
        };
        bar.things.iter().enumerate().map(draw).collect()
    }

    /// What stands at the left of the page, if the tabs are there.
    pub(super) fn beside(&self, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let high = f32::from(window.viewport_size().height) - TITLE_BAR - FOOT - RAIL_TOP;
        let tabs = self.tabs(cx);
        // More is at the foot of the window: its menu goes up from there.
        let from = Anchor::BottomLeft;
        Some(match self.tab_place() {
            TabPlace::Rail => {
                let bar = self.bar(fitted(tabs, places(high, RAIL_TAB, RAIL_GAP), true), window, cx);
                let all = self.all(&bar, false, false, from, |face| rail_tab(face, p), cx);
                self.list(&bar, true).w(px(RAIL)).h_full().items_center().pt(px(RAIL_TOP)).gap(px(RAIL_GAP)).children(all).into_any_element()
            }
            TabPlace::Groups => {
                let (libraries, others): (Vec<_>, Vec<_>) = tabs.into_iter().partition(Tab::is_library);
                let (home, foot): (Vec<_>, Vec<_>) = others.into_iter().partition(|tab| tab.route == HOME);
                let settings = Tab { id: String::new(), name: tr("Settings"), icon: Lucide::Settings, route: SETTINGS };
                let tabs: Vec<_> = home.into_iter().chain(libraries).chain(foot).chain([settings]).collect();
                let bar = self.bar(fitted(tabs, places(high - 2. * LINE, RAIL_TAB, RAIL_GAP), false), window, cx);
                let mut all = self.all(&bar, false, false, from, |face| rail_tab(face, p), cx);
                let foot = bar.things.iter().rposition(|thing| !matches!(thing, Thing::Tab(tab) if !tab.is_library() && tab.route != HOME)).map_or(0, |n| n + 1);
                let foot = all.split_off(foot);
                let line = || div().flex_none().w(px(40.)).h(px(1.)).bg(p.outline_variant);
                let rest = all.split_off(1.min(all.len()));
                let list = self.list(&bar, true).w(px(RAIL)).h_full().items_center().pt(px(RAIL_TOP)).gap(px(RAIL_GAP));
                list.children(all).child(line()).children(rest).child(div().flex_1()).child(line()).children(foot).into_any_element()
            }
            TabPlace::Slim => {
                let bar = self.bar(fitted(tabs, places(high, SLIM_TAB, SLIM_GAP), true), window, cx);
                let all = self.all(&bar, true, false, from, |face| sign(face, size(px(48.), px(SLIM_TAB)), px(16.), p), cx);
                self.list(&bar, true).w(px(SLIM)).h_full().items_center().pt(px(RAIL_TOP)).gap(px(SLIM_GAP)).children(all).into_any_element()
            }
            TabPlace::WideList => {
                let bar = self.bar(fitted(tabs, places(high, WIDE_TAB, WIDE_GAP), true), window, cx);
                let all = self.all(&bar, false, false, from, |face| line(face, p), cx);
                self.list(&bar, true).w(px(WIDE)).h_full().px(px(SIDE)).pt(px(RAIL_TOP)).gap(px(WIDE_GAP)).children(all).into_any_element()
            }
            TabPlace::Top | TabPlace::Title | TabPlace::Dock => return None,
        })
    }

    /// The tabs in the title bar, and how wide the field that searches is beside them.
    pub(super) fn on_top(&self, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> Option<(AnyElement, f32)> {
        if self.tab_place() != TabPlace::Top {
            return None;
        }
        let buttons = if cfg!(target_os = "macos") || matches!(window.window_decorations(), Decorations::Client { .. }) { TOP_BUTTONS } else { 0. };
        let update = if matches!(self.updates.state(), Newer::Fetching { .. } | Newer::Ready(_) | Newer::Elsewhere(_)) { TOP_UPDATE } else { 0. };
        let room = f32::from(window.viewport_size().width) - TOP_NAME - TOP_RIGHT - buttons - update;
        let tabs = self.tabs(cx);
        let names: Vec<f32> = tabs.iter().map(|tab| width_of(&tab.name, 14., None, window) + TOP_AROUND).collect();
        let open = tabs.iter().position(|tab| tab.route == *self.places.now());
        let (named, many) = in_a_line(room - SEARCH.0, &names, open, TOP_SIGN, TOP_GAP);
        let taken = if named { names.iter().sum::<f32>() + TOP_GAP * names.len() as f32 } else { room };
        let bar = self.bar(fitted(tabs, many, true), window, cx);
        let all = self.all(&bar, !named, true, Anchor::TopLeft, |face| pill(face, px(TOP_TAB), px(TOP_SIGN), p), cx);
        let list = self.list(&bar, false).occlude().items_center().gap(px(TOP_GAP)).children(all);
        Some((list.into_any_element(), (room - taken).clamp(SEARCH.0, SEARCH.1)))
    }

    /// The tabs as words over the page. `wide`: as wide as what stands under them.
    pub(super) fn words(&self, wide: f32, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.tab_place() != TabPlace::Title {
            return None;
        }
        let tabs = self.tabs(cx);
        let size = |open: bool| if open { OPEN_WORD } else { WORD };
        let widths: Vec<f32> = tabs.iter().map(|tab| width_of(&tab.name, size(tab.route == *self.places.now()), Some(DISPLAY_FONT), window)).collect();
        let more = width_of(&tr("MoreLibraries"), WORD, Some(DISPLAY_FONT), window);
        let many = words_in_a_line(wide, &widths, more);
        let bar = self.bar(fitted(tabs, many, true), window, cx);
        let word = |face: Face| {
            let fg = if face.open { p.on_surface } else { p.on_surface_variant };
            let word = div().text_size(px(size(face.open))).line_height(px(48.)).whitespace_nowrap().text_color(fg);
            let word = word.when(!face.open, |d| d.pt(px(5.)).hover(|s| s.text_color(p.on_surface)));
            word.when(face.ring, |d| d.text_color(p.primary).underline()).child(face.name)
        };
        let all = self.all(&bar, false, false, Anchor::TopLeft, word, cx);
        let list = self.list(&bar, false).w_full().max_w(px(wide)).mx_auto().h(px(48.)).gap(px(WORD_GAP)).font_family(DISPLAY_FONT).font_weight(FontWeight::MEDIUM).children(all);
        Some(div().flex_none().w_full().h(px(WORDS)).px_8().pt(px(20.)).child(list).into_any_element())
    }

    /// The bar that floats over the foot of the page.
    pub(super) fn dock(&self, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.tab_place() != TabPlace::Dock {
            return None;
        }
        let tabs = self.tabs(cx);
        let open = tabs.iter().position(|tab| tab.route == *self.places.now());
        let name = open.map_or(0., |n| width_of(&tabs[n].name, 14., None, window) + TOP_AROUND - DOCK_SIGN);
        let many = places(room(window, cx) - 4. * SIDE - 12. - name, DOCK_SIGN, TOP_GAP);
        let bar = self.bar(fitted(tabs, many, true), window, cx);
        let all = self.all(&bar, true, true, Anchor::BottomLeft, |face| pill(face, px(DOCK - 12.), px(DOCK_SIGN), p), cx);
        let list = self.list(&bar, false);
        let list = list.occlude().h(px(DOCK)).p(px(6.)).items_center().gap(px(TOP_GAP)).rounded_full().bg(p.surface_container_high).border_1().border_color(p.outline_variant).shadow_lg();
        Some(div().absolute().bottom(px(DOCK_UNDER)).left_0().right_0().flex().justify_center().child(list.children(all)).into_any_element())
    }

    /// The way to the settings, where no tab leads there.
    pub(super) fn gear(&self, cx: &mut Context<Self>) -> Option<Button> {
        let button = || {
            icon_button("settings", Lucide::Settings, tr("Settings"))
                .occlude()
                .selected(*self.places.now() == SETTINGS)
                .on_click(cx.listener(|this, _, window, cx| this.go(SETTINGS, window, cx)))
        };
        (self.tab_place() != TabPlace::Groups).then(button)
    }
}

/// What a tab is drawn from.
struct Face {
    name: SharedString,
    icon: Lucide,
    open: bool,
    /// The keys are on it.
    ring: bool,
    /// Without its name.
    bare: bool,
}

impl Face {
    fn colour(&self, p: Palette) -> Hsla {
        if self.open { p.on_secondary_container } else { p.on_surface_variant }
    }
}

/// The ground of a tab: filled where one is, and with a ring where the keys are.
fn ground(d: Div, face: &Face, p: Palette) -> Div {
    d.when(face.open, |d| d.bg(p.secondary_container)).when(!face.open, |d| d.hover(|s| s.bg(p.hover()))).when(face.ring, |d| d.border_2().border_color(p.primary))
}

/// A sign over its name.
fn rail_tab(face: Face, p: Palette) -> Div {
    let sign = div().w(px(56.)).h(px(32.)).flex().items_center().justify_center().rounded_full();
    v_flex()
        .flex_none()
        .w(px(RAIL))
        .h(px(RAIL_TAB))
        .items_center()
        .gap_1()
        .child(ground(sign, &face, p).child(Icon::new(face.icon).with_size(px(22.)).text_color(face.colour(p))))
        .child(
            div()
                .max_w(px(RAIL - 8.))
                .truncate()
                .text_xs()
                .font_weight(if face.open { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                .text_color(if face.open { p.on_surface } else { p.on_surface_variant })
                .child(face.name),
        )
}

/// A sign alone.
fn sign(face: Face, size: Size<Pixels>, corner: Pixels, p: Palette) -> Div {
    let d = div().flex_none().w(size.width).h(size.height).flex().items_center().justify_center().rounded(corner);
    ground(d, &face, p).child(Icon::new(face.icon).with_size(px(22.)).text_color(face.colour(p)))
}

/// A name beside its sign, as wide as the list.
fn line(face: Face, p: Palette) -> Div {
    let d = h_flex().flex_none().w(px(WIDE - 2. * SIDE)).h(px(WIDE_TAB)).px_4().gap(px(14.)).rounded_full();
    let colour = face.colour(p);
    ground(d, &face, p)
        .text_color(colour)
        .text_sm()
        .font_weight(FontWeight::MEDIUM)
        .child(Icon::new(face.icon).with_size(px(20.)))
        .child(div().flex_1().min_w_0().truncate().child(face.name))
}

/// The same, as wide as its name, or as `sign` without.
fn pill(face: Face, high: Pixels, sign_: Pixels, p: Palette) -> Div {
    if face.bare {
        return sign(face, size(sign_, high), high / 2., p);
    }
    let (d, colour) = (h_flex().flex_none().h(high).px(px(14.)).gap_2().rounded_full(), face.colour(p));
    ground(d, &face, p).text_color(colour).text_sm().font_weight(FontWeight::MEDIUM).child(Icon::new(face.icon).with_size(px(18.))).child(div().whitespace_nowrap().child(face.name))
}

#[cfg(test)]
mod tests;
