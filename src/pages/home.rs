//! Home: what to go on with, then the rows of the user's home page.

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use chrono::Utc;
use essefin_engine::api::models::{BaseItemDto, ImageType};
use essefin_engine::api::Client;
use essefin_engine::jellyfin::cards::{self, CardModel, CardOptions};
use essefin_engine::jellyfin::home::sections::{self, RowClick, RowStyle, SpotlightInfo, cover_spotlight, spotlight_info};
use essefin_engine::jellyfin::home::{Home, HomeState, Spotlight, Timing};
use essefin_engine::jellyfin::images::{CardShape, item_blurhash};
use essefin_engine::jellyfin::item_menu::Options;
use essefin_engine::jellyfin::mediainfo;
use essefin_engine::jellyfin::route::{Route, route_for_item};
use essefin_engine::jellyfin::rows::CardAction;
use essefin_engine::jellyfin::session::Session;
use essefin_engine::jellyfin::start::Start;
use essefin_engine::rules::play::duration;
use essefin_engine::settings::app::PictureSize;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::base::A11yDisabledExt as _;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::menu::ShowContextMenu;
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::look::icons::icon_for;
use crate::look::cards::{BETWEEN, Cards, RIM, Spot, Touched, progress_bar};
use crate::look::lists::problem;
use crate::look::material::{DISPLAY_FONT, Material as _, Palette};
use crate::look::pictures::{Gallery, Source, picture};
use crate::look::rows::keys_of;
use crate::look::shelves::{self, Shelf, Shelves, picture_width, row_title};
use crate::look::wait::{self, Clicked};
use crate::look::walk::{Part, Walk};
use crate::look::widgets::{empty_state, headline, scroll_page};
use crate::pages::{Around, Said, backdrop, dealt};
use crate::shell;
use crate::words::{TEXTS, tr, tr_with};

/// No wider than sympHH's, unless somebody wants the whole width.
const WIDEST: f32 = 1320.;
const BANNER: f32 = 252.;
/// The poster on it, as high as the banner's padding leaves.
const POSTER: Size<f32> = Size { width: 125., height: 188. };
/// The libraries, as tiles: how narrow one gets at most, how high it is.
const TILE: Size<f32> = Size { width: 232., height: 56. };

pub struct HomePage {
    home: Home,
    session: Arc<Session>,
    state: HomeState,
    banner: Option<Banner>,
    rows: Vec<Row>,
    /// How large the pictures of the rows are.
    pictures: PictureSize,
    /// How wide the column of the page is.
    room: f32,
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

/// A row as it is drawn.
struct Row {
    /// Its place among the rows of the service.
    at: usize,
    shelf: Shelf,
    /// As small tiles in rows, not as cards that scroll sideways.
    tiles: bool,
    /// Where the first tile was drawn last.
    place: Rc<Cell<Point<Pixels>>>,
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

/// How wide the column of the page is, with this much room for the page. `wide`: as wide as there is
/// room, as the pages of libraries are.
fn column(room: f32, wide: bool) -> f32 {
    (room - 64.).clamp(0., if wide { f32::INFINITY } else { WIDEST })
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
        let (state, scroll) = (HomeState { loading: true, spotlight_pending: true, ..Default::default() }, ScrollHandle::new());
        Self { home, session, state, banner: None, rows: Vec::new(), pictures: PictureSize::default(), room: 0., scroll, walk: Walk::new(keys), _following, _colour: Task::ready(()) }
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
        let old: Vec<Shelf> = std::mem::take(&mut self.rows).into_iter().map(|row| row.shelf).collect();
        let scale = window.scale_factor();
        self.pictures = self.session.settings.app().picture_size();
        self.rows = state
            .rows
            .iter()
            .enumerate()
            // The buttons of Live TV come with its pages.
            .filter(|(_, row)| row.style != RowStyle::LiveTvButtons && !row.items.is_empty())
            .map(|(at, row)| self.row_of(at, row, scale, &old))
            .collect();
        self.state = state;
        cx.notify();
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

    fn row_of(&self, at: usize, row: &sections::Row, scale: f32, old: &[Shelf]) -> Row {
        // The libraries are in the rail already: here they need no more than a line.
        let tiles = row.style == RowStyle::Buttons || row.id == "smalllibrarytiles";
        let (shape, _) = cards::resolve_shape(&row.items, &row.card);
        let width = picture_width(shape.aspect().unwrap_or(1.) as f32, self.pictures);
        let options = CardOptions { width: f64::from(width), scale_factor: f64::from(scale), ..row.card.clone() };
        let tr_args = |key: &str, args: &[&str]| TEXTS.tr_args(key, args);
        let now = Utc::now();
        let locale = TEXTS.datetime_locale();
        let covered: Vec<BaseItemDto> = row.items.iter().map(|item| self.session.covered(item, true, &tr_args).into_owned()).collect();
        // (With the picture of their series: a row without pictures would be a poor home.)
        let (_, cards) = cards::build_all(&self.session.client, &covered, &options, &locale, now, &tr_args);
        let args: Vec<&str> = row.title_args.iter().map(String::as_str).collect();
        Row { at, shelf: Shelf::new(row.id.clone(), tr_with(row.title_key, &args), row.title_link.clone(), cards, self.pictures, old), tiles, place: Rc::default() }
    }

    fn item(&self, at: Spot) -> Option<&BaseItemDto> {
        self.state.rows.get(self.rows.get(at.row)?.at)?.items.get(at.n)
    }

    // ------------------------------------------------------------ drawing

    /// What to go on with: its poster on its own backdrop, as sympHH shows an album.
    fn banner(&self, b: &Banner, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        let pill = |id: &'static str| Button::new(id).rounded(ButtonRounded::Size(px(20.)));
        let open = route_for_item(&b.top.item, None);
        // What was not watched yet begins at its beginning.
        let start = Start::resume(b.top.item.clone());
        let play = Clicked::Button(cx.entity_id(), "banner-play");
        let corner = px(24.);
        div()
            .id("banner")
            .test_support()
            .relative()
            .flex_none()
            .w_full()
            .h(px(BANNER))
            .rounded(corner)
            .bg(p.surface_container_low)
            .child(div().absolute().inset_0().child(picture(b.picture.clone(), b.blurhash.clone()).corners(corner)))
            // Darker (or lighter) where the words are, so that they stand out.
            .child(div().absolute().inset_0().rounded(corner).bg(linear_gradient(
                90.,
                linear_color_stop(p.surface.opacity(0.86), 0.25),
                linear_color_stop(p.surface.opacity(0.12), 1.),
            )))
            .child(
                h_flex()
                    .absolute()
                    .inset_0()
                    .p_8()
                    .gap(px(28.))
                    .items_center()
                    .child(
                        div()
                            .id("banner-poster")
                            .relative()
                            .flex_none()
                            .w(px(POSTER.width))
                            .h(px(POSTER.height))
                            .rounded(px(16.))
                            .bg(p.surface_container_high)
                            .shadow_lg()
                            .cursor_pointer()
                            .on_click(opens(&open, cx))
                            .child(picture(b.poster.clone(), b.poster_blurhash.clone()).corners(px(16.))),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_1()
                            .child(div().text_xs().font_weight(FontWeight::MEDIUM).child(b.eyebrow.to_uppercase()))
                            .child(
                                div()
                                    .id("banner-title")
                                    .font_family(DISPLAY_FONT)
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_size(px(44.))
                                    .line_height(px(48.))
                                    .truncate()
                                    .cursor_pointer()
                                    .on_click(opens(&open, cx))
                                    .child(b.title.clone()),
                            )
                            .when(!b.line.is_empty(), |d| d.child(div().text_sm().truncate().child(b.line.clone())))
                            .children(b.progress.map(|done| div().pt_2().w(px(280.)).child(progress_bar(done, p))))
                            .child(
                                h_flex()
                                    .pt_3()
                                    .gap_2()
                                    .child(
                                        pill("banner-play")
                                            .primary()
                                            .icon(Icon::new(Lucide::Play))
                                            .label(b.play.clone())
                                            .loading(wait::is_on(&play, cx))
                                            .on_click(cx.listener(move |_, _, _, cx| cx.emit(Said::Play(Box::new(start.clone()), play.clone())))),
                                    )
                                    .child(pill("banner-details").outline().label(tr("ButtonDetails")).on_click(opens(&open, cx))),
                            ),
                    ),
            )
            .into_any_element()
    }

    /// The libraries: a picture and a name each, in rows.
    fn tiles(&self, n: usize, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Row { shelf, place, .. } = &self.rows[n];
        let (in_a_row, wide) = tiles_in_a_row(self.room);
        let first = place.clone();
        let mut tile = |(at, card): (usize, &CardModel)| {
            let source = card.image_url.clone().map(|url| Source { client: self.session.client.clone(), url, width: 0 });
            let name = card.lines.first().filter(|l| !l.is_empty()).unwrap_or(&card.fallback_text).clone();
            let spot = Spot { row: n, n: at };
            let (keys, _) = keys_of(&(shelf.id.clone(), at).into(), window, cx);
            self.walk.arrives(spot, &keys, window, cx);
            // Where it was drawn, for a menu that is opened by a key.
            let place = Rc::new(Cell::new(Point::default()));
            let drawn = place.clone();
            h_flex()
                .on_children_prepainted(move |bounds, _, _| {
                    if let Some(picture) = bounds.first() {
                        drawn.set(picture.center());
                    }
                })
                .id(("tile", at))
                .role(Role::ListItem)
                .aria_label(name.clone())
                .flex_none()
                .w(px(wide))
                .h(px(TILE.height))
                .pr_3()
                .gap_3()
                .items_center()
                .rounded(px(12.))
                .bg(p.surface_container_low)
                .cursor_pointer()
                .hover(|s| s.bg(p.surface_container_high))
                // (Around it: the picture fills its height, and a border would push it.)
                .focus_visible(|s| s.shadow(vec![BoxShadow { color: p.primary, offset: Point::default(), blur_radius: px(0.), spread_radius: px(2.), inset: false }]))
                .on_click(cx.listener(move |this, click: &ClickEvent, window, cx| this.touched(spot, Touched::Open(click.modifiers()), window, cx)))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, press: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        this.touched(spot, Touched::Menu(press.position), window, cx);
                    }),
                )
                .on_action(cx.listener(move |this, _: &ShowContextMenu, window, cx| this.touched(spot, Touched::Menu(place.get()), window, cx)))
                .child(
                    div()
                        .relative()
                        .flex_none()
                        .w(px((TILE.height * 16. / 9.).round()))
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(12.))
                        .bg(p.surface_container_high)
                        .child(Icon::new(icon_for(&card.icon)).with_size(px(22.)).text_color(p.on_surface_variant))
                        .child(div().absolute().inset_0().child(picture(source, card.blurhash.clone()).corners(px(12.)))),
                )
                .child(div().flex_1().min_w_0().text_sm().font_weight(FontWeight::MEDIUM).truncate().child(name))
                .test_support()
                .track_focus(&keys)
                .a11y_disabled(false)
        };
        let tiles: Vec<_> = shelf.cards.iter().enumerate().map(&mut tile).collect();
        let mut rows = v_flex().on_children_prepainted(move |rows, _, _| first.set(rows[0].origin)).gap(px(BETWEEN));
        let mut tiles = tiles.into_iter().peekable();
        while tiles.peek().is_some() {
            rows = rows.child(h_flex().gap(px(BETWEEN)).children(tiles.by_ref().take(in_a_row)));
        }
        v_flex().id(shelf.id.clone()).w_full().min_w_0().gap_3().child(row_title(shelf.title.clone())).child(rows).into_any_element()
    }
}

/// A click that opens this.
fn opens(route: &Route, cx: &mut Context<HomePage>) -> impl Fn(&ClickEvent, &mut Window, &mut App) + use<> {
    let (this, route) = (cx.weak_entity(), route.clone());
    move |_, _, cx| _ = this.update(cx, |_, cx| cx.emit(Said::Open(Box::new(route.clone()))))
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
        let row = self.rows.get(n)?;
        if !row.tiles {
            return Some(row.shelf.part());
        }
        let (columns, wide) = tiles_in_a_row(self.room);
        Some(Part { many: row.shelf.cards.len(), columns, from: row.place.get(), card: size(px(wide), px(TILE.height)), ..Default::default() })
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

impl Render for HomePage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        Gallery::redrawn(cx);
        if self.pictures != self.session.settings.app().picture_size() {
            self.walk.stay(window, cx);
            self.follow(self.state.clone(), window, cx);
        }
        let p = cx.m3();
        let bare = self.rows.is_empty() && self.banner.is_none();
        let problem = self.state.problem.filter(|_| !(bare && self.state.loading)).map(|what| {
            problem(what, bare, self.state.loading, p, cx.listener(|this, _, _, _| this.home.refresh()))
        });
        let page = scroll_page("home", &self.scroll);
        if bare && let Some(problem) = problem {
            return page.child(problem);
        }
        if bare && !self.state.loading {
            return page.child(empty_state(Lucide::House, &tr("MessageNothingHere"), &tr(self.why_empty()), p).id("nothing").test_support());
        }
        let banner = match &self.banner {
            Some(banner) => Some(self.banner(banner, p, cx)),
            None if self.state.spotlight_pending => {
                Some(div().flex_none().w_full().h(px(BANNER)).rounded(px(24.)).bg(p.surface_container_low).into_any_element())
            }
            None => None,
        };
        self.room = column(shell::room(window), self.session.settings.app().wide_home());
        let rows: Vec<_> = (0..self.rows.len()).map(|n| if self.rows[n].tiles { Some(self.tiles(n, p, window, cx)) } else { shelves::shelf(self, n, cx) }).collect();
        let head = v_flex()
            .gap_1()
            .child(headline(tr("Home")))
            .child(div().text_sm().text_color(p.on_surface_variant).truncate().child(self.session.server.name.clone()));
        page.child(
            v_flex()
                .w_full()
                .max_w(px(self.room))
                .mx_auto()
                .gap_8()
                .child(head)
                .children(banner)
                .children(problem)
                .children(self.rows_to_come().then(|| waiting(self.room, self.pictures, p)).into_iter().flatten())
                .children(rows.into_iter().flatten()),
        )
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use fake_server::{Answer, Rule};
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{Bounds, ElementId, Entity, Modifiers, Pixels, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, point, px, size};

    use super::{BETWEEN, Cards as _, HomePage, Spot, SpotlightInfo, banner_line, column, tiles_in_a_row};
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
                (0..r.shelf.cards.len()).map(move |n| (Spot { row, n }, if r.tiles { ("tile", n).into() } else { ElementId::from((r.shelf.id.clone(), n)) }))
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
        let long = (0..rows).find(|row| !home.read_with(t.cx, |home, _| home.rows[*row].tiles) && many(&t, *row) > 9).expect("a long row");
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
            home.read_with(t.cx, |home, _| home.rows.iter().filter(|row| !row.tiles).map(|row| (row.shelf.picture.width, row.shelf.cards[0].image_url.clone())).collect::<Vec<_>>())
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
        app.set_wide_home(true);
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
            let room = column(window, false);
            let (many, wide) = tiles_in_a_row(room);
            let row = many as f32 * wide + (many - 1) as f32 * super::BETWEEN;
            assert!(row <= room && room - row < many as f32, "{window}: {many} of {wide} in {room}");
            assert!(wide >= super::TILE.width, "{window}: {wide}");
        }
        assert_eq!(column(2560., false), super::WIDEST);
        assert_eq!([column(2560., true), column(960., true), column(960., false)], [2496., 896., 896.]);
        // Narrower than one tile: one, and it is not wider than the column.
        assert_eq!(tiles_in_a_row(200.), (1, 200.));
    }
}
