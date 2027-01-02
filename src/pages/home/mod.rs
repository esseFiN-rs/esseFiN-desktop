//! Home: what to go on with, then the sections of the user's home page. How it is laid out and how each
//! section is shown is chosen in the settings, or here while somebody arranges it.

pub mod arrange;
mod banner;
mod sections;
pub mod sight;
pub mod stand;

use std::cell::Cell;
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use chrono::Utc;
use essefin_engine::api::models::{BaseItemDto, ImageType};
use essefin_engine::api::Client;
use essefin_engine::jellyfin::cards::{self, CardOptions};
use essefin_engine::jellyfin::home::sections::{self as parts, RowClick, RowStyle, SpotlightInfo, cover_spotlight, spotlight_info};
use essefin_engine::jellyfin::home::{Home, HomeState, Spotlight, Timing};
use essefin_engine::jellyfin::images::{CardShape, item_blurhash};
use essefin_engine::jellyfin::item_menu::Options;
use essefin_engine::jellyfin::mediainfo;
use essefin_engine::jellyfin::rows::CardAction;
use essefin_engine::jellyfin::session::Session;
use essefin_engine::rules::play::duration;
use essefin_engine::preferences::home_screen::shape_of;
use essefin_engine::settings::app::PictureSize;
use essefin_engine::settings::home_screen::{HomeLayout, PARTS, Shape, part_of};
use essefin_engine::settings::user::HomeBanner;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use self::arrange::Arranging;
use self::stand::{BESIDE, INSIDE, SIDE, Stand, TILES, hero, stand};
use crate::look::cards::{BETWEEN, Cards, RIM, Spot, Touched};
use crate::look::grid::{self, Grid, Grids};
use crate::look::lists::problem;
use crate::look::material::{Material as _, Palette};
use crate::look::pictures::{Gallery, Source};
use crate::look::shelves::{Shelf, Shelves, narrow_width, picture_width};
use crate::look::walk::{Part, Walk};
use crate::look::widgets::{empty_state, headline, scroll_page};
use crate::pages::{Around, Said, backdrop, dealt};
use crate::shell;
use crate::words::{TEXTS, tr, tr_with};

const BANNER: f32 = 252.;
/// The poster on it, as high as the banner's padding leaves.
const POSTER: Size<f32> = Size { width: 125., height: 188. };
/// The libraries, as tiles: how narrow one gets at most, how high it is.
const TILE: Size<f32> = Size { width: 232., height: 56. };
/// So many lines of a list are there before somebody asks for the others.
const LINES: usize = 8;

pub struct HomePage {
    home: Home,
    session: Arc<Session>,
    state: HomeState,
    banner: Option<Banner>,
    /// In the order they stand in: what is at the right comes after what is at the left, and what is
    /// beside the tile of the banner comes first.
    rows: Vec<Row>,
    /// What they were drawn for, and where they stand.
    frame: Frame,
    stand: Stand,
    /// The lists of which all lines are shown.
    unfolded: HashSet<SharedString>,
    /// Somebody puts the page in order.
    arranging: Option<Arranging>,
    focus: FocusHandle,
    scroll: ScrollHandle,
    walk: Walk,
    _following: Task<()>,
    _colour: Task<()>,
}

struct Banner {
    top: Arc<Spotlight>,
    eyebrow: SharedString,
    title: SharedString,
    line: SharedString,
    play: SharedString,
    progress: Option<f32>,
    picture: Option<Source>,
    blurhash: Option<String>,
    /// The film's or the show's.
    poster: Option<Source>,
    poster_blurhash: Option<String>,
}

/// What the rows are drawn for. With another one they are drawn anew.
#[derive(Clone, Debug, Default, PartialEq)]
struct Frame {
    /// How large somebody wants the pictures.
    pictures: PictureSize,
    layout: HomeLayout,
    /// The parts of Home that are shown, in their order.
    parts: Vec<(String, Shape)>,
    banner: bool,
    /// How wide the column of the page is.
    room: f32,
    scale: f32,
}

/// A row as it is drawn.
struct Row {
    /// Its place among the rows of the service.
    at: usize,
    shelf: Shelf,
    how: How,
    /// How much room it has from side to side.
    wide: f32,
    /// Where the first tile or line was drawn last.
    place: Rc<Cell<Point<Pixels>>>,
}

/// How a row is shown.
enum How {
    /// Cards that scroll sideways.
    Shelf,
    /// The libraries, as small tiles in lines.
    Tiles,
    Grid(Grid),
    /// Under each other, or in two columns.
    List(usize),
}

impl EventEmitter<Said> for HomePage {}

/// "S1:E12 · A Real Hero · 14m left"
fn banner_line(info: &SpotlightInfo) -> String {
    let left = info.remaining_ticks.map(|ticks| TEXTS.tr_args("TimeLeftValue", &[&duration(ticks)]));
    let mut about: Vec<&str> = info.meta.iter().filter(|(kind, _)| matches!(*kind, "text" | "rating")).map(|(_, t)| t.as_str()).collect();
    if left.is_some() {
        // The first says which one it is; how long it is altogether no longer matters.
        about.truncate(1);
        about.retain(|t| !is_duration(t));
    }
    if !info.subtitle.is_empty() {
        let after_the_number = usize::from(about.first().is_some_and(|t| t.starts_with('S') && t.contains(":E")));
        about.insert(after_the_number, &info.subtitle);
    }
    about.extend(left.as_deref());
    about.join(" · ")
}

/// As [`duration`] writes them: "45m", "1h 46m".
fn is_duration(text: &str) -> bool {
    text.ends_with('m') && text.chars().all(|c| c.is_ascii_digit() || matches!(c, 'h' | 'm' | ' '))
}

/// How many tiles go in a row of a column this wide, and how wide each is: as many as fit, each
/// a little wider than the narrowest, so that a full row ends where the column does.
fn tiles_in_a_row(room: f32) -> (usize, f32) {
    let many = ((room + BETWEEN) / (TILE.width + BETWEEN)).floor().max(1.);
    (many as usize, ((room + BETWEEN) / many - BETWEEN).floor())
}

/// How wide the column of the page is, with this much room for the page. `widest`: it gets no wider;
/// none: as wide as there is room, as the pages of libraries are.
fn column(room: f32, widest: Option<u32>) -> f32 {
    (room - 64.).clamp(0., widest.map_or(f32::INFINITY, |widest| widest as f32))
}

/// A picture is not asked for anew with every dot that the window gets wider.
fn rounded(width: f32) -> f32 {
    (width / 40.).ceil() * 40.
}

impl HomePage {
    /// `kept`: a folder in which the page is kept for the next start. `keys`: what has the keys while
    /// nothing on the page has them.
    pub fn new(session: Arc<Session>, kept: Option<PathBuf>, keys: &FocusHandle, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Gallery::until_closed(cx);
        let home = match kept {
            Some(folder) => Home::kept(session.clone(), Timing::default(), folder),
            None => Home::new(session.clone()),
        };
        let mut state = home.watch();
        let _following = cx.spawn_in(window, async move |this, cx| {
            loop {
                let now = state.borrow_and_update().clone();
                if this.update_in(cx, |this, window, cx| this.follow(now, window, cx)).is_err() || state.changed().await.is_err() {
                    break;
                }
            }
        });
        let state = HomeState { loading: true, spotlight_pending: true, ..Default::default() };
        Self {
            home,
            session,
            state,
            banner: None,
            rows: Vec::new(),
            frame: Frame::default(),
            stand: Stand::default(),
            unfolded: HashSet::new(),
            arranging: None,
            focus: keys.clone(),
            scroll: ScrollHandle::new(),
            walk: Walk::new(keys),
            _following,
            _colour: Task::ready(()),
        }
    }

    /// The user has signed out.
    pub fn forget(&self) {
        self.home.forget();
    }

    pub fn libraries(&self) -> &[BaseItemDto] {
        &self.state.libraries
    }

    /// Whether places are kept for rows.
    fn rows_to_come(&self) -> bool {
        self.state.loading && self.rows.is_empty()
    }

    /// What can be done about a page with nothing on it. Somebody may also have taken all rows off it,
    /// or hidden the libraries from it.
    fn why_empty(&self) -> &'static str {
        let hidden = self.session.configuration().my_media_excludes.is_some_and(|hidden| !hidden.is_empty());
        match (self.state.libraries.is_empty() && !hidden, self.session.is_admin()) {
            (true, true) => "MessageHomeEmptyAdmin",
            (true, false) => "MessageHomeEmpty",
            (false, _) => "MessageNoItemsAvailable",
        }
    }

    fn follow(&mut self, state: HomeState, window: &mut Window, cx: &mut Context<Self>) {
        let before = self.banner.take();
        self.banner = state.spotlight.clone().map(|top| self.banner_of(top, window));
        let url = |b: &Option<Banner>| b.as_ref().and_then(|b| b.picture.as_ref()).map(|p| p.url.clone());
        if url(&before) != url(&self.banner) {
            let source = self.banner.as_ref().and_then(|b| b.picture.clone());
            let colour = source.map(|source| Gallery::colour(source, cx));
            self._colour = cx.spawn(async move |this, cx| {
                let colour = match colour {
                    Some(colour) => colour.await,
                    None => None,
                };
                _ = this.update(cx, |_, cx| cx.emit(Said::Colour(colour)));
            });
        }
        self.state = state;
        self.frame = self.frame_now(window, cx);
        self.draw_rows();
        cx.notify();
    }

    /// How wide the column of the page is.
    pub fn wide(&self, window: &Window, cx: &App) -> f32 {
        column(shell::room(window, cx), self.session.settings.app().home_width())
    }

    fn frame_now(&self, window: &Window, cx: &App) -> Frame {
        let (user, app) = (&self.session.settings, self.session.settings.app());
        let parts = user.home_parts().into_iter().map(|part| {
            let shape = shape_of(app, &part);
            (part, shape)
        });
        Frame {
            pictures: app.picture_size(),
            layout: app.home_layout(),
            parts: parts.collect(),
            banner: user.home_banner() != HomeBanner::Off,
            room: self.wide(window, cx),
            scale: window.scale_factor(),
        }
    }

    /// The banner is there, or will be.
    fn has_banner(&self) -> bool {
        self.frame.banner && (self.banner.is_some() || self.state.spotlight_pending)
    }

    /// Puts the rows that came where they belong. The settings are followed at once, also before the
    /// server was asked again.
    fn draw_rows(&mut self) {
        let old: Vec<Shelf> = std::mem::take(&mut self.rows).into_iter().map(|row| row.shelf).collect();
        let state = self.state.clone();
        let place = |row: &parts::Row| {
            let part = part_of(&row.id);
            let place = self.frame.parts.iter().position(|(shown, _)| shown == part);
            // (A part that is not known here stands at the end.)
            place.or_else(|| PARTS.iter().all(|(known, ..)| *known != part).then_some(usize::MAX))
        };
        // The buttons of Live TV come with its pages.
        let shown = state.rows.iter().enumerate().filter(|(_, row)| row.style != RowStyle::LiveTvButtons && !row.items.is_empty());
        let mut rows: Vec<(usize, usize, &parts::Row)> = shown.filter_map(|(at, row)| Some((place(row)?, at, row))).collect();
        rows.sort_by_key(|(place, ..)| *place);
        let shapes: Vec<Shape> = rows.iter().map(|(place, ..)| self.frame.parts.get(*place).map_or(Shape::Row, |(_, shape)| *shape)).collect();
        self.stand = stand(self.frame.layout, self.frame.room, &shapes, self.has_banner());
        let tiles = self.frame.layout == HomeLayout::Tiles;
        let (main, side) = (self.stand.main.iter().map(|n| (*n, self.stand.wide)), self.stand.side.iter().map(|n| (*n, self.stand.side_wide)));
        let order: Vec<(usize, f32)> = if tiles { side.chain(main).collect() } else { main.chain(side).collect() };
        let beside = if tiles { self.stand.side.len() } else { 0 };
        let small = |n: usize| self.frame.layout == HomeLayout::Compact || n < beside;
        self.rows = order.into_iter().enumerate().map(|(n, (of, wide))| self.row_of(rows[of].1, rows[of].2, shapes[of], wide, small(n), &old)).collect();
    }

    fn banner_of(&self, top: Arc<Spotlight>, window: &Window) -> Banner {
        let (item, client) = (&top.item, &self.session.client);
        let context = mediainfo::Ctx {
            tr: &|key| TEXTS.tr(key),
            tr_args: &|key, args| TEXTS.tr_args(key, args),
            locale: &TEXTS.datetime_locale(),
            now: Utc::now(),
            guide_indicator: &|_| false,
        };
        let mut info = spotlight_info(item, top.from, &context);
        let covered = self.session.covered(item, false, context.tr_args);
        if self.session.is_hidden(item) {
            cover_spotlight(&mut info, &covered);
        }
        let (item, scale) = (&*covered, window.scale_factor());
        let picture = backdrop(client, item, window);
        let tag = item.backdrop_image_tags.iter().chain(&item.parent_backdrop_image_tags).flatten().next();
        let options = CardOptions {
            shape: CardShape::Portrait,
            prefer_parent_poster: true,
            width: f64::from(POSTER.width),
            scale_factor: f64::from(scale),
            ..Default::default()
        };
        let locale = TEXTS.datetime_locale();
        let poster = cards::build(client, item, CardShape::Portrait, true, &options, &locale, Utc::now(), &|key, args| TEXTS.tr_args(key, args));
        let play = match (info.play_text.as_str(), info.resume) {
            ("", true) => tr("ButtonResume"),
            ("", false) => tr("Play"),
            (text, _) => text.to_owned().into(),
        };
        Banner {
            eyebrow: tr(info.eyebrow_key),
            line: banner_line(&info).into(),
            play,
            progress: Some(info.progress).filter(|p| *p >= 0.),
            picture,
            blurhash: tag.and_then(|tag| item_blurhash(item, &ImageType::Backdrop, tag)),
            poster: poster.image_url.map(|url| Source { client: client.clone(), url, width: 0 }),
            poster_blurhash: poster.blurhash,
            title: info.title.into(),
            top,
        }
    }

    /// `small`: its cards stand close together.
    fn row_of(&self, at: usize, row: &parts::Row, shape: Shape, wide: f32, small: bool, old: &[Shelf]) -> Row {
        let (pictures, scale) = (self.frame.pictures, self.frame.scale);
        // The libraries are among the tabs already: here they need no more than a line.
        let libraries = row.style == RowStyle::Buttons || row.id == "smalllibrarytiles";
        let aspect = cards::resolve_shape(&row.items, &row.card).0.aspect().unwrap_or(1.) as f32;
        let width = match shape {
            Shape::Grid if !libraries => rounded(if small { grid::narrow_width(wide, aspect, pictures) } else { grid::picture_width(wide, aspect, pictures) }),
            Shape::Row if small => narrow_width(aspect, pictures),
            Shape::List => sections::FACE.width,
            _ => picture_width(aspect, pictures),
        };
        let options = CardOptions { width: f64::from(width), scale_factor: f64::from(scale), ..row.card.clone() };
        let tr_args = |key: &str, args: &[&str]| TEXTS.tr_args(key, args);
        let now = Utc::now();
        let locale = TEXTS.datetime_locale();
        let covered: Vec<BaseItemDto> = row.items.iter().map(|item| self.session.covered(item, true, &tr_args).into_owned()).collect();
        // (With the picture of their series: a row without pictures would be a poor home.)
        let (_, cards) = cards::build_all(&self.session.client, &covered, &options, &locale, now, &tr_args);
        let args: Vec<&str> = row.title_args.iter().map(String::as_str).collect();
        let how = match shape {
            Shape::Grid if libraries => How::Tiles,
            Shape::Grid => How::Grid(Grid::of(format!("grid-{}", row.id), cards.clone(), wide, pictures, small)),
            Shape::List => How::List(stand::columns(self.frame.layout, wide)),
            Shape::Row => How::Shelf,
        };
        let shelf = Shelf::new(row.id.clone(), tr_with(row.title_key, &args), row.title_link.clone(), cards, pictures, old);
        Row { at, shelf: if small { shelf.narrow() } else { shelf }, how, wide, place: Rc::default() }
    }

    #[cfg(test)]
    pub fn to_the_end(&self, cx: &mut Context<Self>) {
        self.scroll.set_offset(point(px(0.), -self.scroll.max_offset().y));
        cx.notify();
    }

    /// The first card of the last row.
    #[cfg(test)]
    pub fn last_row(&self) -> ElementId {
        (self.rows.last().expect("a row").shelf.id.clone(), 0usize).into()
    }

    fn item(&self, at: Spot) -> Option<&BaseItemDto> {
        self.state.rows.get(self.rows.get(at.row)?.at)?.items.get(at.n)
    }
}

/// Where the banner and the first rows will be.
fn waiting(room: f32, pictures: PictureSize, p: Palette) -> impl Iterator<Item = Div> {
    let wide = picture_width(16. / 9., pictures);
    let picture = size(wide, (wide * 9. / 16.).round());
    (0..2).map(move |_| {
        v_flex().gap_4().child(div().w(px(200.)).h(px(20.)).rounded_full().bg(p.surface_container_low)).child(
            h_flex()
                .gap(px(BETWEEN + 2. * RIM))
                .overflow_hidden()
                .children((0..(room / picture.width).ceil() as usize).map(|_| div().flex_none().w(px(picture.width)).h(px(picture.height)).rounded(px(16.)).bg(p.surface_container_low))),
        )
    })
}

impl Cards for HomePage {
    fn touched(&mut self, at: Spot, how: Touched, _: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.item(at) else { return };
        let row = &self.state.rows[self.rows[at.row].at];
        let around = Around {
            click: match row.click {
                RowClick::Link => CardAction::Link,
                RowClick::InstantMix => CardAction::InstantMix,
                RowClick::None => CardAction::None,
            },
            context: None,
            options: Options { in_resume: row.id.starts_with("resume"), ..Default::default() },
            select: None,
        };
        if let Some(said) = dealt(&self.session, item, how, around) {
            cx.emit(said);
        }
    }
    fn walk(&self) -> &Walk {
        &self.walk
    }
    fn view(&self) -> (&ScrollHandle, Pixels) {
        (&self.scroll, px(0.))
    }
    fn part(&self, n: usize) -> Option<Part<'_>> {
        self.rows.get(n).map(|row| self.part_of(row))
    }
}

impl Shelves for HomePage {
    fn shelf(&self, n: usize) -> Option<&Shelf> {
        self.rows.get(n).map(|row| &row.shelf)
    }
    fn client(&self) -> &Client {
        &self.session.client
    }
    fn all_of(&mut self, n: usize, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(route) = self.rows.get(n).and_then(|row| row.shelf.link.clone()) {
            cx.emit(Said::Open(Box::new(route)));
        }
    }
}

impl Grids for HomePage {
    fn grid(&self, n: usize) -> Option<&Grid> {
        match &self.rows.get(n)?.how {
            How::Grid(grid) => Some(grid),
            _ => None,
        }
    }
}

impl Render for HomePage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        Gallery::redrawn(cx);
        let frame = self.frame_now(window, cx);
        if self.frame != frame {
            self.walk.stay(window, cx);
            self.frame = frame;
            self.draw_rows();
        }
        let p = cx.m3();
        if self.arranging.is_some() {
            return self.arrange(p, window, cx).into_any_element();
        }
        let bare = self.rows.is_empty() && self.banner.is_none();
        let problem = self.state.problem.filter(|_| !(bare && self.state.loading)).map(|what| {
            problem(what, bare, self.state.loading, p, cx.listener(|this, _, _, _| this.home.refresh()))
        });
        let page = scroll_page("home", &self.scroll);
        if bare && let Some(problem) = problem {
            return page.child(problem).into_any_element();
        }
        if bare && !self.state.loading {
            return page.child(empty_state(Lucide::House, &tr("MessageNothingHere"), &tr(self.why_empty()), p).id("nothing").test_support()).into_any_element();
        }
        let layout = self.frame.layout;
        let gap = px(if layout == HomeLayout::Compact { 16. } else if layout == HomeLayout::Tiles { TILES } else { 32. });
        let all = self.rows.len();
        let rows: Vec<AnyElement> = (0..all).filter_map(|n| self.section(n, p, window, cx)).collect();
        let waiting = self.rows_to_come().then(|| waiting(self.stand.wide, self.frame.pictures, p).map(IntoElement::into_any_element));
        let rows = waiting.into_iter().flatten().chain(rows).collect::<Vec<_>>();
        let column = v_flex().relative().w_full().max_w(px(self.frame.room)).mx_auto().gap(gap);
        // (Where the tabs are words over the page, they say where one is.)
        let named = shell::around(cx).named;
        let head = || {
            v_flex()
                .gap_1()
                .when(!named, |d| d.child(headline(tr("Home"))))
                .child(div().text_sm().text_color(p.on_surface_variant).truncate().child(self.session.server.name.clone()))
        };
        let banner = self.has_banner().then_some(self.banner.as_ref());
        let side = self.stand.side.len();
        let filled = match layout {
            HomeLayout::Banner => column.child(head()).children(banner.map(|b| self.banner(b, p, cx))).children(problem).children(rows),
            HomeLayout::BigPicture => {
                let words = banner.map(|b| self.over_the_picture(b, p, cx));
                let head = words.is_none().then(head);
                column.children(head).children(words).children(problem).children(rows)
            }
            HomeLayout::Compact => column.children(banner.map(|b| self.low_banner(b, p, cx))).children(problem).children(rows),
            HomeLayout::TwoColumns => {
                let mut left = rows;
                let right = left.split_off(left.len() - side.min(left.len()));
                let banner = banner.map(|b| self.banner(b, p, cx));
                let left = v_flex().flex_1().min_w_0().gap(gap).children(banner).children(problem).children(left);
                let right = (!right.is_empty()).then(|| v_flex().flex_none().w(px(SIDE)).gap(px(TILES)).children(right.into_iter().map(|row| tile(p).child(row))));
                column.child(h_flex().w_full().items_start().gap(px(BESIDE)).child(left).children(right))
            }
            HomeLayout::Tiles => {
                let mut beside = rows;
                let under = beside.split_off(side.min(beside.len()));
                let large = banner.map(|b| self.large_tile(b, p, cx));
                let first = match (large, beside.is_empty()) {
                    (Some(large), false) => {
                        let beside = v_flex().flex_1().min_w_0().gap(gap).children(beside.into_iter().map(|row| tile(p).flex_1().child(row)));
                        Some(div().flex().w_full().gap(gap).child(div().flex().flex_none().w(px(hero(self.frame.room))).child(large)).child(beside).into_any_element())
                    }
                    (large, _) => large.map(|large| div().w_full().child(large).into_any_element()),
                };
                column.children(first).children(problem).children(under.into_iter().map(|row| tile(p).child(row)))
            }
        };
        let behind = (layout == HomeLayout::BigPicture).then(|| banner.map(|b| self.picture_behind(b, p, window, cx))).flatten();
        page.children(behind).child(filled).into_any_element()
    }
}

/// What a section stands on where each has a place of its own.
fn tile(p: Palette) -> Div {
    v_flex().w_full().min_w_0().p(px(INSIDE)).rounded(px(28.)).bg(p.surface_container_low)
}

#[cfg(test)]
mod layout_tests;
#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use fake_server::{Answer, Rule};
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{Bounds, ElementId, Entity, Modifiers, Pixels, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, point, px, size};

    use super::{BETWEEN, Cards as _, HomePage, How, Spot, SpotlightInfo, banner_line, column, tiles_in_a_row};
    use crate::shell::Shell;
    use crate::trial::{self, Trial};

    fn info(subtitle: &str, meta: &[&str], left: Option<i64>) -> SpotlightInfo {
        SpotlightInfo {
            subtitle: subtitle.into(),
            meta: meta.iter().map(|t| ("text", t.to_string())).collect(),
            remaining_ticks: left.map(|minutes| minutes * 600_000_000),
            ..Default::default()
        }
    }

    /// A server may have something for the banner and nothing for the rows.
    #[gpui_kit::test]
    fn places_for_rows_are_kept_only_until_all_is_loaded(cx: &mut TestAppContext) {
        let fake = trial::server();
        let session = trial::session(&fake);
        // (It can have answered everything before anybody looks.)
        fake.rule(Rule { path: "/".into(), delay: std::time::Duration::from_millis(700), ..Default::default() });
        let mut t = trial::page(cx, |window, cx| HomePage::new(session, None, &cx.focus_handle(), window, cx));
        let home = t.page.clone();
        assert!(home.read_with(t.cx, |home, _| home.rows_to_come()));
        t.until("home", |cx| home.read_with(cx, |home, _| !home.state.loading && home.banner.is_some()));
        home.update(t.cx, |home, _| home.rows.clear());
        assert!(!home.read_with(t.cx, |home, _| home.rows_to_come()));
    }

    /// Without any library: who can add one is told so, and the others whom to ask.
    #[gpui_kit::test]
    fn a_home_without_libraries_says_what_to_do(cx: &mut TestAppContext) {
        let fake = trial::server();
        for path in ["/UserViews", "/UserItems/Resume", "/Shows/NextUp", "/Items", "/Movies"] {
            fake.rule(Rule { path: path.into(), answer: Answer::Json(serde_json::json!({ "Items": [] })), ..Default::default() });
        }
        let admin = trial::session(&fake);
        let mut user = (*admin.user()).clone();
        user.policy.as_mut().unwrap().is_administrator = Some(false);
        fake.rule(Rule { path: "/Users/".into(), answer: Answer::Json(serde_json::to_value(user).unwrap()), ..Default::default() });
        let other = trial::session(&fake);
        // The server does not tell of libraries that the user has hidden.
        let mut user = (*admin.user()).clone();
        user.configuration.get_or_insert_default().my_media_excludes = Some(vec!["films".into()]);
        fake.rule(Rule { path: "/Users/".into(), answer: Answer::Json(serde_json::to_value(user).unwrap()), ..Default::default() });
        let hides = trial::session(&fake);
        for (session, text) in [(admin, "MessageHomeEmptyAdmin"), (other, "MessageHomeEmpty"), (hides, "MessageNoItemsAvailable")] {
            let mut t = trial::page(cx, |window, cx| HomePage::new(session, None, &cx.focus_handle(), window, cx));
            let home = t.page.clone();
            t.until("the words", |cx| cx.update(|window, _| window.try_find("nothing").is_some()));
            assert_eq!(home.read_with(t.cx, |home, _| home.why_empty()), text);
            // With libraries it is the rows that are missing.
            home.update(t.cx, |home, _| home.state.libraries = Arc::new(vec![Default::default()]));
            assert_eq!(home.read_with(t.cx, |home, _| home.why_empty()), "MessageNoItemsAvailable");
        }
    }

    /// "Hide spoilers": neither the title nor the picture of an episode that was not watched.
    #[gpui_kit::test]
    fn episodes_that_were_not_watched_are_covered(cx: &mut TestAppContext) {
        let fake = trial::server();
        let session = trial::session(&fake);
        session.settings.set_hide_spoilers(true);
        let mut t = trial::page(cx, |window, cx| HomePage::new(session.clone(), None, &cx.focus_handle(), window, cx));
        let home = t.page.clone();
        t.until("home", |cx| home.read_with(cx, |home, _| !home.state.loading));
        let covered = home.read_with(t.cx, |home, _| {
            let mut covered = 0;
            for row in &home.rows {
                for (item, card) in home.state.rows[row.at].items.iter().zip(&row.shelf.cards).filter(|(item, _)| session.is_hidden(item)) {
                    covered += 1;
                    let own = item.id.as_deref().unwrap();
                    assert!(!card.image_url.as_ref().unwrap().contains(own), "{:?} of {:?}", card.lines, item.name);
                }
            }
            covered
        });
        assert!(covered > 0);
    }

    fn at_home(t: &mut Trial<Shell>) -> Entity<HomePage> {
        let shell = t.page.clone();
        let home = |cx: &VisualTestContext| shell.read_with(cx, |shell, _| shell.home());
        t.until("home", |cx| home(cx).is_some_and(|home| home.read_with(cx, |home, _| !home.state.loading && home.banner.is_some())));
        home(t.cx).unwrap()
    }

    /// The card that has the keys and can be seen as a whole.
    fn lit(t: &mut Trial<Shell>) -> Option<Spot> {
        let (cards, view) = at_home(t).read_with(t.cx, |home, _| {
            let ids = home.rows.iter().enumerate().flat_map(|(row, r)| {
                (0..r.shelf.cards.len()).map(move |n| (Spot { row, n }, if matches!(r.how, How::Tiles) { ("tile", n).into() } else { ElementId::from((r.shelf.id.clone(), n)) }))
            });
            (ids.collect::<Vec<_>>(), home.scroll.bounds())
        });
        t.cx.update(|window, _| {
            let whole = |at: Bounds<Pixels>| at.top() >= view.top() && at.bottom() <= view.bottom() && at.left() >= view.left() && at.right() <= view.right();
            cards.into_iter().find(|(_, id)| window.try_find(id.clone()).is_some_and(|card| card.focused() == Some(true) && whole(card.bounds()))).map(|(at, _)| at)
        })
    }

    fn after(t: &mut Trial<Shell>, key: &str) -> Spot {
        t.cx.simulate_keystrokes(key);
        lit(t).unwrap_or_else(|| panic!("nothing has the keys after {key}"))
    }

    #[gpui_kit::test]
    fn the_arrows_go_through_all_rows(cx: &mut TestAppContext) {
        let fake = trial::server();
        fake.many(60);
        let (storage, tokens) = trial::again(&fake);
        let mut t = trial::open(storage, tokens, cx);
        let home = at_home(&mut t);
        let many = |t: &Trial<Shell>, row: usize| home.read_with(t.cx, |home, _| home.rows[row].shelf.cards.len());
        let rows = home.read_with(t.cx, |home, _| home.rows.len());
        let long = (0..rows).find(|row| !home.read_with(t.cx, |home, _| matches!(home.rows[*row].how, How::Tiles)) && many(&t, *row) > 9).expect("a long row");
        for width in [960., 2560., 1280.] {
            t.cx.simulate_resize(size(px(width), px(800.)));
            t.cx.run_until_parked();
            t.cx.simulate_keystrokes("down home");
            let mut at = lit(&mut t).expect("a card");
            while at.row < long {
                at = after(&mut t, "down");
            }
            assert_eq!((at.row, after(&mut t, "home")), (long, Spot { row: long, n: 0 }), "{width}");
            // The row scrolls with it, and no further than it goes.
            for n in 1..many(&t, long) {
                assert_eq!(after(&mut t, "right"), Spot { row: long, n }, "{width}");
            }
            let last = Spot { row: long, n: many(&t, long) - 1 };
            assert_eq!([after(&mut t, "right"), after(&mut t, "home"), after(&mut t, "end")], [last, Spot { row: long, n: 0 }, last]);
            // Down to the last row, and up to the first. Each is there.
            let mut seen = vec![long];
            for (key, end) in [("down", rows - 1), ("up", 0)] {
                while at.row != end {
                    at = after(&mut t, key);
                    seen.push(at.row);
                }
            }
            seen.sort_unstable();
            seen.dedup();
            assert_eq!(seen, (0..rows).filter(|row| many(&t, *row) > 0).collect::<Vec<_>>());
            t.cx.simulate_keystrokes("pagedown pagedown pagedown pagedown pagedown pagedown pagedown pagedown");
            assert_eq!(lit(&mut t).map(|at| at.row), Some(rows - 1));
            t.cx.simulate_keystrokes("pageup pageup pageup pageup pageup pageup pageup pageup");
            assert_eq!(lit(&mut t).map(|at| at.row), Some(0));
        }
    }

    /// What stands over the first row comes back into view: there is nothing else up there for the keys.
    #[gpui_kit::test]
    fn up_on_the_first_row_leads_to_the_top(cx: &mut TestAppContext) {
        let fake = trial::server();
        fake.many(60);
        let (storage, tokens) = trial::again(&fake);
        let mut t = trial::open(storage, tokens, cx);
        let home = at_home(&mut t);
        let offset = |t: &Trial<Shell>| home.read_with(t.cx, |home, _| home.scroll.offset().y);
        t.cx.simulate_resize(size(px(1280.), px(600.)));
        t.cx.run_until_parked();
        for key in ["up", "pageup"] {
            t.cx.simulate_keystrokes("end");
            let mut at = after(&mut t, "down");
            while at.row < 3 {
                at = after(&mut t, "down");
            }
            while at.row > 0 {
                at = after(&mut t, "up");
            }
            assert!(offset(&t) < px(0.), "the banner is not seen as a whole");
            t.cx.simulate_keystrokes(key);
            t.cx.run_until_parked();
            assert_eq!(offset(&t), px(0.), "{key}");
        }
    }

    /// The wheel was turned, and the page still glides: it stops, and the card stays in view.
    #[gpui_kit::test]
    fn an_arrow_stops_a_page_that_glides(cx: &mut TestAppContext) {
        let fake = trial::server();
        fake.many(60);
        let (storage, tokens) = trial::again(&fake);
        let mut t = trial::open(storage, tokens, cx);
        let home = at_home(&mut t);
        let middle = home.read_with(t.cx, |home, _| home.scroll.bounds().center());
        t.cx.simulate_mouse_move(middle, None, Modifiers::default());
        for _ in 0..4 {
            t.cx.simulate_event(ScrollEvent { position: middle, delta: ScrollDelta::Lines(point(0., -3.)), ..Default::default() });
        }
        let frames = |t: &mut Trial<Shell>, many: usize| {
            for _ in 0..many {
                std::thread::sleep(Duration::from_millis(8));
                t.cx.update(|window, cx| window.simulate_next_frame(cx));
                t.cx.run_until_parked();
            }
        };
        frames(&mut t, 2);
        let down = |t: &Trial<Shell>| home.read_with(t.cx, |home, _| home.scroll.offset().y);
        assert!(down(&t) < px(0.), "it glides");
        let at = after(&mut t, "down");
        let there = down(&t);
        frames(&mut t, 40);
        assert_eq!((lit(&mut t), down(&t)), (Some(at), there));
    }

    /// Chosen in the settings, while the page is kept behind them.
    #[gpui_kit::test]
    fn the_rows_get_pictures_of_another_size(cx: &mut TestAppContext) {
        let fake = trial::server();
        fake.many(60);
        let (storage, tokens) = trial::again(&fake);
        let mut t = trial::open(storage, tokens, cx);
        let home = at_home(&mut t);
        let shown = |t: &mut Trial<Shell>| {
            home.update(t.cx, |_, cx| cx.notify());
            t.cx.run_until_parked();
            home.read_with(t.cx, |home, _| home.rows.iter().filter(|row| !matches!(row.how, How::Tiles)).map(|row| (row.shelf.picture.width, row.shelf.cards[0].image_url.clone())).collect::<Vec<_>>())
        };
        let before = shown(&mut t);
        assert!(before.iter().all(|(wide, _)| [240., 168., 152.].contains(wide)) && before.len() > 1);
        home.read_with(t.cx, |home, _| home.session.settings.app().set_picture_size(super::PictureSize::VeryLarge));
        for (before, after) in before.iter().zip(shown(&mut t)) {
            assert_eq!(after.0, before.0 * 1.5);
            assert!(before.1.is_none() || after.1 != before.1, "the server is asked for a larger one: {after:?}");
        }
    }

    /// In the middle of a wide window, or from side to side: then with the margins of a library.
    #[gpui_kit::test]
    fn the_page_takes_the_whole_width_if_somebody_wants_it(cx: &mut TestAppContext) {
        let fake = trial::server();
        fake.many(60);
        let (storage, tokens) = trial::again(&fake);
        let mut t = trial::open(storage, tokens, cx);
        let home = at_home(&mut t);
        let app = home.read_with(t.cx, |home, _| home.session.settings.app().clone());
        let sides = |t: &mut Trial<Shell>, width: f32| {
            t.cx.simulate_resize(size(px(width), px(900.)));
            home.update(t.cx, |_, cx| cx.notify());
            t.cx.run_until_parked();
            let (page, banner) = (home.read_with(t.cx, |home, _| home.scroll.bounds()), t.cx.update(|window, _| window.find("banner").bounds()));
            assert_eq!(banner.size.height, px(super::BANNER));
            [banner.left() - page.left(), page.right() - banner.right()].map(f32::from)
        };
        let [left, right] = sides(&mut t, 2560.);
        assert!(left == right && left > 500., "{left} {right}");
        assert_eq!(sides(&mut t, 1280.), [32.; 2]);
        app.set_home_width(None);
        for width in [960., 1280., 2560.] {
            assert_eq!(sides(&mut t, width), [32.; 2], "{width}");
        }
    }

    /// Somebody looks at a film and comes back: they are still at its card.
    #[gpui_kit::test]
    fn back_from_a_film_the_arrows_go_on_at_its_card(cx: &mut TestAppContext) {
        let fake = trial::server();
        fake.many(60);
        let (storage, tokens) = trial::again(&fake);
        let mut t = trial::open(storage, tokens, cx);
        let home = at_home(&mut t);
        t.cx.simulate_keystrokes("down down");
        let at = after(&mut t, "right");
        assert!(at.row > 0 && at.n == 1, "{at:?}");
        t.cx.update(|window, cx| window.press("enter", cx));
        let page = ElementId::from("details-title");
        t.until("the film", |cx| cx.update(|window, _| window.try_find(page.clone()).is_some()));
        t.cx.simulate_keystrokes("alt-left");
        t.until("home again", |cx| cx.update(|window, _| window.try_find(page.clone()).is_none()));
        assert_eq!((lit(&mut t), after(&mut t, "down")), (None, at));
        // Not where nobody sees it any more.
        t.cx.update(|window, cx| window.press("enter", cx));
        t.until("the film", |cx| cx.update(|window, _| window.try_find(page.clone()).is_some()));
        t.cx.simulate_keystrokes("alt-left");
        t.until("home again", |cx| cx.update(|window, _| window.try_find(page.clone()).is_none()));
        home.update(t.cx, |home, cx| {
            home.scroll.set_offset(point(px(0.), px(-2000.)));
            cx.notify();
        });
        t.cx.run_until_parked();
        assert!(after(&mut t, "down").row > at.row);
    }

    /// Straight up and down, however far a row is scrolled and however wide its cards are.
    #[gpui_kit::test]
    fn the_next_row_goes_on_at_the_same_place(cx: &mut TestAppContext) {
        let fake = trial::server();
        fake.rule(Rule { path: "/Shows/NextUp".into(), answer: Answer::Json(serde_json::json!({ "Items": [] })), ..Default::default() });
        let (storage, tokens) = trial::again(&fake);
        let mut t = trial::open(storage, tokens, cx);
        let home = at_home(&mut t);
        let at = |t: &mut Trial<Shell>, key: &str| {
            let at = after(t, key);
            let middle = home.read_with(t.cx, |home, _| home.part(at.row).map(|part| f32::from(part.from.x + (part.card.width + px(BETWEEN)) * (at.n as f32 + 0.5))));
            (at, middle.unwrap())
        };
        // "Continue watching" with its wide cards, and the newest films under it.
        t.cx.simulate_keystrokes("down down down");
        let (newest, right) = at(&mut t, "end");
        assert!(newest.row == 2 && newest.n > 7 && right > 900., "{newest:?} at {right}");
        let (above, there) = at(&mut t, "up");
        assert!(above.row == 1 && above.n > 2 && (there - right).abs() < 256., "{above:?} at {there}, not {right}");
        let (again, there) = at(&mut t, "down");
        assert!(again.row == 2 && again.n > 5 && (there - right).abs() < 256., "{again:?} at {there}, not {right}");
    }

    #[test]
    fn what_was_begun_says_how_much_is_left() {
        assert_eq!(banner_line(&info("A Real Hero", &["S1:E12", "12/1/2023", "24m"], Some(14))), "S1:E12 · A Real Hero · 14m left");
        assert_eq!(banner_line(&info("", &["2016", "1h 46m"], Some(62))), "2016 · 1h 2m left");
    }

    #[test]
    fn what_is_new_says_what_it_is() {
        assert_eq!(banner_line(&info("A Real Hero", &["S1:E12", "24m"], None)), "S1:E12 · A Real Hero · 24m");
        assert_eq!(banner_line(&info("", &["2016", "1h 46m"], None)), "2016 · 1h 46m");
        // An episode without a number, or without a name.
        assert_eq!(banner_line(&info("Special", &["24m"], None)), "Special · 24m");
        assert_eq!(banner_line(&info("", &[], None)), "");
    }

    #[test]
    fn a_full_row_of_tiles_ends_where_the_column_does() {
        for window in [960., 1200., 1384., 1920., 2560.] {
            let room = column(window, Some(1320));
            let (many, wide) = tiles_in_a_row(room);
            let row = many as f32 * wide + (many - 1) as f32 * super::BETWEEN;
            assert!(row <= room && room - row < many as f32, "{window}: {many} of {wide} in {room}");
            assert!(wide >= super::TILE.width, "{window}: {wide}");
        }
        assert_eq!(column(2560., Some(1320)), 1320.);
        assert_eq!([column(2560., None), column(960., None), column(960., Some(1320))], [2496., 896., 896.]);
        // Narrower than one tile: one, and it is not wider than the column.
        assert_eq!(tiles_in_a_row(200.), (1, 200.));
    }
}
