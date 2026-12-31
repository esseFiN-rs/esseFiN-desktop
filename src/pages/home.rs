//! Home: what to go on with, then the rows of the user's home page.

use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use chrono::Utc;
use essefin_engine::api::models::{BaseItemDto, ImageType};
use essefin_engine::jellyfin::cards::{self, CardModel, CardOptions};
use essefin_engine::jellyfin::home::sections::{Row, RowStyle, SpotlightInfo, spotlight_info};
use essefin_engine::jellyfin::home::{Home, HomeState, Spotlight};
use essefin_engine::jellyfin::images::{CardShape, backdrop_image_url, backdrop_max_width, item_blurhash};
use essefin_engine::jellyfin::mediainfo;
use essefin_engine::jellyfin::route::{Route, route_for_item};
use essefin_engine::jellyfin::session::Session;
use essefin_engine::jellyfin::start::Start;
use essefin_engine::rules::play::duration;
use essefin_engine::rules::problem::LoadProblem;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::{Disableable as _, Icon, Sizable as _, VirtualListScrollHandle, h_flex, h_virtual_list, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::look::icons::icon_for;
use crate::look::material::{DISPLAY_FONT, Material as _, Palette};
use crate::look::pictures::{Gallery, Source, picture};
use crate::look::widgets::{empty_state, headline, scroll_page};
use crate::words::{TEXTS, tr, tr_with};

/// No wider than sympHH's.
const WIDEST: f32 = 1320.;
/// What is beside that column: the rail, the panel's margin, the page's own.
const BESIDE: f32 = 88. + 12. + 64.;
const BANNER: f32 = 252.;
/// The poster on it, as high as the banner's padding leaves.
const POSTER: Size<f32> = Size { width: 125., height: 188. };
/// The libraries, as tiles: how narrow one gets at most, how high it is.
const TILE: Size<f32> = Size { width: 232., height: 56. };
/// Around a card's picture, so that the hover tint shows.
const RIM: f32 = 8.;
const BETWEEN: f32 = 8.;

pub enum Said {
    Open(Box<Route>),
    Play(Box<Start>),
    /// The colour of what is at the top; none: the usual one.
    Colour(Option<u32>),
}

pub struct HomePage {
    home: Home,
    session: Arc<Session>,
    state: HomeState,
    banner: Option<Banner>,
    rows: Vec<Shelf>,
    scroll: ScrollHandle,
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
struct Shelf {
    /// Its place among the rows of the service.
    at: usize,
    id: SharedString,
    title: SharedString,
    link: Option<Route>,
    cards: Vec<CardModel>,
    /// As small tiles in rows, not as cards that scroll sideways.
    tiles: bool,
    /// Width of the pictures, and how high they are.
    picture: Size<Pixels>,
    sizes: Rc<Vec<Size<Pixels>>>,
    scroll: VirtualListScrollHandle,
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

/// Where a row stands after a click on one of its arrows: as many whole cards on as are in view.
/// All in pixels; `at` is how far it has been scrolled.
fn turned(at: f32, view: f32, card: f32, count: usize, on: bool) -> f32 {
    let page = (view / card).floor().max(1.) * card;
    if on {
        let far = (count as f32 * card - BETWEEN - view).max(0.);
        ((at / card).floor() * card + page).min(far)
    } else {
        ((at / card).ceil() * card - page).max(0.)
    }
}

/// How many tiles go in a row of a column this wide, and how wide each is: as many as fit, each
/// a little wider than the narrowest, so that a full row ends where the column does.
fn tiles_in_a_row(room: f32) -> (usize, f32) {
    let many = ((room + BETWEEN) / (TILE.width + BETWEEN)).floor().max(1.);
    (many as usize, ((room + BETWEEN) / many - BETWEEN).floor())
}

/// How wide the column of the page is in a window this wide.
fn column(window: f32) -> f32 {
    (window - BESIDE).clamp(0., WIDEST)
}

/// The width of a card's picture.
fn picture_width(aspect: f32) -> f32 {
    match aspect {
        a if a > 1.2 => 240.,
        a if a > 0.8 => 168.,
        _ => 152.,
    }
}

impl HomePage {
    pub fn new(session: Arc<Session>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Gallery::until_closed(cx);
        let home = Home::new(session.clone());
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
        Self { home, session, state, banner: None, rows: Vec::new(), scroll, _following, _colour: Task::ready(()) }
    }

    pub fn libraries(&self) -> &[BaseItemDto] {
        &self.state.libraries
    }

    /// Whether places are kept for rows.
    fn rows_to_come(&self) -> bool {
        self.state.loading && self.rows.is_empty()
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
        let old = std::mem::take(&mut self.rows);
        let scale = window.scale_factor();
        self.rows = state
            .rows
            .iter()
            .enumerate()
            // The buttons of Live TV come with its pages.
            .filter(|(_, row)| row.style != RowStyle::LiveTvButtons && !row.items.is_empty())
            .map(|(at, row)| {
                let scroll = old.iter().find(|o| o.id == row.id).map_or_else(VirtualListScrollHandle::new, |o| o.scroll.clone());
                self.shelf(at, row, scale, scroll)
            })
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
        let info = spotlight_info(item, top.from, &context);
        let (view, scale) = (window.viewport_size(), window.scale_factor());
        let width = backdrop_max_width(f64::from(view.width * scale), f64::from(view.height * scale));
        let picture = backdrop_image_url(client, item, Some(width)).map(|url| Source { client: client.clone(), url, width });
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

    fn shelf(&self, at: usize, row: &Row, scale: f32, scroll: VirtualListScrollHandle) -> Shelf {
        // The libraries are in the rail already: here they need no more than a line.
        let tiles = row.style == RowStyle::Buttons || row.id == "smalllibrarytiles";
        let (shape, _) = cards::resolve_shape(&row.items, &row.card);
        let width = picture_width(shape.aspect().unwrap_or(1.) as f32);
        let options = CardOptions { width: f64::from(width), scale_factor: f64::from(scale), ..row.card.clone() };
        let now = Utc::now();
        let locale = TEXTS.datetime_locale();
        let (_, cards) = cards::build_all(&self.session.client, &row.items, &options, &locale, now, &|key, args| TEXTS.tr_args(key, args));
        let aspect = cards.first().map_or(1., |c| c.aspect);
        let picture = size(px(width), px((width / aspect).round()));
        // The title is 20 px high, each line under it 16.
        let lines = cards.iter().map(|c| c.lines.iter().filter(|l| !l.is_empty()).count()).max().unwrap_or(0);
        let words = if lines == 0 { 0. } else { 8. + 20. + 16. * (lines - 1) as f32 };
        let card = size(px(width + 2. * RIM), picture.height + px(2. * RIM + words));
        let args: Vec<&str> = row.title_args.iter().map(String::as_str).collect();
        Shelf {
            at,
            id: row.id.clone().into(),
            title: tr_with(row.title_key, &args),
            link: row.title_link.clone(),
            sizes: Rc::new(vec![card; cards.len()]),
            cards,
            tiles,
            picture,
            scroll,
        }
    }

    // ------------------------------------------------------------ drawing

    /// What to go on with: its poster on its own backdrop, as sympHH shows an album.
    fn banner(&self, b: &Banner, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        let pill = |id: &'static str| Button::new(id).rounded(ButtonRounded::Size(px(20.)));
        let open = route_for_item(&b.top.item, None);
        // What was not watched yet begins at its beginning.
        let start = Start::resume(b.top.item.clone());
        let corner = px(24.);
        div()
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
                                            .on_click(cx.listener(move |_, _, _, cx| cx.emit(Said::Play(Box::new(start.clone()))))),
                                    )
                                    .child(pill("banner-details").outline().label(tr("ButtonDetails")).on_click(opens(&open, cx))),
                            ),
                    ),
            )
            .into_any_element()
    }

    /// The libraries: a picture and a name each, in rows.
    fn tiles(&self, n: usize, room: f32, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        let shelf = &self.rows[n];
        let (in_a_row, wide) = tiles_in_a_row(room);
        let at = shelf.at;
        let tile = |(n, card): (usize, &CardModel), cx: &mut Context<Self>| {
            let source = card.image_url.clone().map(|url| Source { client: self.session.client.clone(), url, width: 0 });
            let name = card.lines.first().filter(|l| !l.is_empty()).unwrap_or(&card.fallback_text).clone();
            h_flex()
                .id(("tile", n))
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
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(item) = this.state.rows.get(at).and_then(|row| row.items.get(n)) {
                        cx.emit(Said::Open(Box::new(route_for_item(item, None))));
                    }
                }))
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
        };
        let tiles: Vec<_> = shelf.cards.iter().enumerate().map(|card| tile(card, cx)).collect();
        let mut rows = v_flex().gap(px(BETWEEN));
        let mut tiles = tiles.into_iter().peekable();
        while tiles.peek().is_some() {
            rows = rows.child(h_flex().gap(px(BETWEEN)).children(tiles.by_ref().take(in_a_row)));
        }
        v_flex().id(shelf.id.clone()).w_full().min_w_0().gap_3().child(row_title(shelf.title.clone())).child(rows).into_any_element()
    }

    fn row(&self, n: usize, cx: &mut Context<Self>) -> AnyElement {
        let shelf = &self.rows[n];
        let (at, far) = (-shelf.scroll.offset().x, shelf.scroll.max_offset().x);
        let arrow = |id: &'static str, icon: Lucide, tip: &str, on: bool, cx: &mut Context<Self>| {
            Button::new((id, n))
                .ghost()
                .rounded(ButtonRounded::Size(px(20.)))
                .icon(Icon::new(icon))
                .tooltip(tr(tip))
                .disabled(if on { at >= far } else { at <= px(0.) })
                .on_click(cx.listener(move |this, _, _, cx| {
                    let Some(shelf) = this.rows.get(n) else { return };
                    let (now, view) = (shelf.scroll.offset(), shelf.scroll.bounds().size.width);
                    let card = f32::from(shelf.sizes[0].width) + BETWEEN;
                    let to = turned(-f32::from(now.x), f32::from(view), card, shelf.cards.len(), on);
                    shelf.scroll.set_offset(point(px(-to), now.y));
                    cx.notify();
                }))
        };
        let link = shelf.link.clone().map(|route| {
            Button::new(("see-all", n))
                .ghost()
                .rounded(ButtonRounded::Size(px(20.)))
                .label(tr("SeeAll"))
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(Said::Open(Box::new(route.clone())))))
        });
        let arrows = (far > px(0.)).then(|| {
            h_flex()
                .gap_1()
                .child(arrow("back", Lucide::ChevronLeft, "Previous", false, cx))
                .child(arrow("on", Lucide::ChevronRight, "Next", true, cx))
        });
        v_flex()
            .id(shelf.id.clone())
            .w_full()
            .min_w_0()
            .gap_2()
            .child(
                h_flex()
                    .h(px(36.))
                    .justify_between()
                    .items_center()
                    .child(row_title(shelf.title.clone()).truncate())
                    // The arrows of all rows stand in one line, whether there is more to see or not.
                    .child(h_flex().flex_none().gap_1().children(link).children(arrows)),
            )
            .child(
                // The first picture lines up with the title.
                div().h(shelf.sizes[0].height).ml(px(-RIM)).child(
                    h_virtual_list(cx.entity(), SharedString::from(format!("cards-{}", shelf.id)), shelf.sizes.clone(), move |this, range: Range<usize>, _, cx| {
                        let p = cx.m3();
                        range.filter_map(|card| this.card(n, card, p, cx)).collect()
                    })
                    .gap(px(BETWEEN))
                    .track_scroll(&shelf.scroll),
                ),
            )
            .into_any_element()
    }

    fn card(&self, row: usize, n: usize, p: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let shelf = self.rows.get(row)?;
        let card = shelf.cards.get(n)?;
        let corner = px(16.);
        let source = card.image_url.clone().map(|url| Source { client: self.session.client.clone(), url, width: 0 });
        let mut lines = card.lines.iter().filter(|l| !l.is_empty()).cloned();
        let title = lines.next();
        let mark = match (card.played, card.badge.as_str()) {
            (true, _) => Some(Icon::new(Lucide::Check).with_size(px(14.)).text_color(p.surface).into_any_element()),
            (false, "") => None,
            (false, count) => Some(count.to_owned().into_any_element()),
        };
        let nothing = source.is_none().then(|| {
            v_flex()
                .absolute()
                .inset_0()
                .p_3()
                .gap_2()
                .items_center()
                .justify_center()
                .child(Icon::new(icon_for(&card.icon)).with_size(px(32.)).text_color(p.on_surface_variant))
                // Its name is under it already, if it has one there.
                .when(title.is_none(), |d| {
                    d.child(div().w_full().text_xs().text_center().text_color(p.on_surface_variant).line_clamp(2).child(card.fallback_text.clone()))
                })
        });
        let at = shelf.at;
        Some(
            v_flex()
                .id((shelf.id.clone(), n))
                .size_full()
                .p(px(RIM))
                .rounded(px(20.))
                .cursor_pointer()
                .hover(|s| s.bg(p.hover()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(item) = this.state.rows.get(at).and_then(|row| row.items.get(n)) {
                        cx.emit(Said::Open(Box::new(route_for_item(item, None))));
                    }
                }))
                .child(
                    div()
                        .relative()
                        .flex_none()
                        .size_full()
                        .w(shelf.picture.width)
                        .h(shelf.picture.height)
                        .rounded(corner)
                        .bg(p.surface_container_high)
                        .children(nothing)
                        .child(
                            picture(source, card.blurhash.clone())
                                .corners(corner)
                                .fit(if card.cover { ObjectFit::Cover } else { ObjectFit::Contain }),
                        )
                        .children(mark.map(|mark| {
                            h_flex()
                                .absolute()
                                .top_2()
                                .right_2()
                                .h(px(22.))
                                .min_w(px(22.))
                                .px_1()
                                .justify_center()
                                .rounded_full()
                                .bg(p.primary)
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.surface)
                                .child(mark)
                        }))
                        .when(card.progress >= 0., |d| {
                            d.child(div().absolute().left_2().right_2().bottom_2().child(progress_on_picture(card.progress, p)))
                        }),
                )
                .child(
                    v_flex()
                        .pt_2()
                        .px_1()
                        .children(title.map(|t| div().text_sm().line_height(px(20.)).font_weight(FontWeight::MEDIUM).truncate().child(t)))
                        .children(lines.map(|t| div().text_xs().line_height(px(16.)).text_color(p.on_surface_variant).truncate().child(t))),
                )
                .into_any_element(),
        )
    }

    /// What did not come, and the way to ask again.
    fn problem(&self, problem: LoadProblem, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        let again = Button::new("again")
            .rounded(ButtonRounded::Size(px(20.)))
            .label(tr("Retry"))
            .loading(self.state.loading)
            .on_click(cx.listener(|this, _, _, _| this.home.refresh()));
        let said = problem_text(problem);
        let icon = if problem == LoadProblem::NoAnswer { Lucide::WifiOff } else { Lucide::ServerOff };
        if self.rows.is_empty() && self.banner.is_none() {
            return v_flex()
                .flex_1()
                .items_center()
                .justify_center()
                .child(empty_state(icon, &tr("LoadErrorTitle"), &said, p).flex_none())
                .child(again.primary())
                .into_any_element();
        }
        h_flex()
            .px_5()
            .py_3()
            .gap_4()
            .rounded(px(16.))
            .bg(p.surface_container)
            .child(Icon::new(icon).small().text_color(p.on_surface_variant))
            .child(div().flex_1().text_sm().child(said))
            .child(again.outline())
            .into_any_element()
    }
}

/// A click that opens this.
fn opens(route: &Route, cx: &mut Context<HomePage>) -> impl Fn(&ClickEvent, &mut Window, &mut App) + use<> {
    let (this, route) = (cx.weak_entity(), route.clone());
    move |_, _, cx| _ = this.update(cx, |_, cx| cx.emit(Said::Open(Box::new(route.clone()))))
}

fn row_title(title: SharedString) -> Div {
    div().font_family(DISPLAY_FONT).text_lg().font_weight(FontWeight::MEDIUM).child(title)
}

fn problem_text(problem: LoadProblem) -> SharedString {
    tr(match problem {
        LoadProblem::NoAnswer => "LoadErrorNoAnswer",
        LoadProblem::Server => "LoadErrorServer",
        LoadProblem::NotAllowed => "LoadErrorNotAllowed",
        LoadProblem::Gone => "ItemGone",
    })
}

/// How much was watched, on something of the page's own colours.
fn progress_bar(done: f32, p: Palette) -> Div {
    bar(done, p.primary, p.on_surface.opacity(0.2))
}

/// The same on a picture, which may be light or dark: a light bar in a dark one.
fn progress_on_picture(done: f32, p: Palette) -> Div {
    let light = if p.primary.l > p.surface.l { p.primary } else { p.surface };
    bar(done, light, black().opacity(0.55))
}

fn bar(done: f32, full: Hsla, empty: Hsla) -> Div {
    div()
        .w_full()
        .h(px(4.))
        .rounded_full()
        .bg(empty)
        .child(div().h_full().w(relative(done.clamp(0., 1.))).rounded_full().bg(full))
}

/// Where the banner and the first rows will be.
fn waiting(p: Palette) -> impl Iterator<Item = Div> {
    (0..2).map(move |_| {
        v_flex().gap_4().child(div().w(px(200.)).h(px(20.)).rounded_full().bg(p.surface_container_low)).child(
            h_flex()
                .gap(px(BETWEEN + 2. * RIM))
                .overflow_hidden()
                .children((0..8).map(|_| div().flex_none().w(px(240.)).h(px(135.)).rounded(px(16.)).bg(p.surface_container_low))),
        )
    })
}

impl Render for HomePage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        Gallery::redrawn(cx);
        let p = cx.m3();
        let bare = self.rows.is_empty() && self.banner.is_none();
        let problem = self.state.problem.filter(|_| !(bare && self.state.loading)).map(|problem| self.problem(problem, p, cx));
        let page = scroll_page("home", &self.scroll);
        if bare && let Some(problem) = problem {
            return page.child(problem);
        }
        if bare && !self.state.loading {
            return page.child(empty_state(Lucide::House, &tr("MessageNothingHere"), &tr("MessageNoItemsAvailable"), p));
        }
        let banner = match &self.banner {
            Some(banner) => Some(self.banner(banner, p, cx)),
            None if self.state.spotlight_pending => {
                Some(div().flex_none().w_full().h(px(BANNER)).rounded(px(24.)).bg(p.surface_container_low).into_any_element())
            }
            None => None,
        };
        let room = column(f32::from(window.viewport_size().width));
        let rows: Vec<_> = (0..self.rows.len()).map(|n| if self.rows[n].tiles { self.tiles(n, room, p, cx) } else { self.row(n, cx) }).collect();
        let head = v_flex()
            .gap_1()
            .child(headline(tr("Home")))
            .child(div().text_sm().text_color(p.on_surface_variant).truncate().child(self.session.server.name.clone()));
        page.child(
            v_flex()
                .w_full()
                .max_w(px(WIDEST))
                .mx_auto()
                .gap_8()
                .child(head)
                .children(banner)
                .children(problem)
                .children(self.rows_to_come().then(|| waiting(p)).into_iter().flatten())
                .children(rows),
        )
    }
}

#[cfg(test)]
mod tests {
    use fake_server::Rule;
    use gpui_kit::TestAppContext;

    use super::{HomePage, SpotlightInfo, banner_line, column, tiles_in_a_row, turned};
    use crate::trial;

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
        fake.rule(Rule { path: "/".into(), delay: std::time::Duration::from_millis(100), ..Default::default() });
        let mut t = trial::page(cx, |window, cx| HomePage::new(session, window, cx));
        let home = t.page.clone();
        assert!(home.read_with(t.cx, |home, _| home.rows_to_come()));
        t.until("home", |cx| home.read_with(cx, |home, _| !home.state.loading && home.banner.is_some()));
        home.update(t.cx, |home, _| home.rows.clear());
        assert!(!home.read_with(t.cx, |home, _| home.rows_to_come()));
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
            let room = column(window);
            let (many, wide) = tiles_in_a_row(room);
            let row = many as f32 * wide + (many - 1) as f32 * super::BETWEEN;
            assert!(row <= room && room - row < many as f32, "{window}: {many} of {wide} in {room}");
            assert!(wide >= super::TILE.width, "{window}: {wide}");
        }
        assert_eq!(column(2560.), super::WIDEST);
        // Narrower than one tile: one, and it is not wider than the column.
        assert_eq!(tiles_in_a_row(200.), (1, 200.));
    }

    /// Ten cards of 100 px in a view of 350: three whole ones.
    #[test]
    fn an_arrow_turns_by_the_whole_cards_in_view() {
        assert_eq!(turned(0., 350., 100., 10, true), 300.);
        assert_eq!(turned(300., 350., 100., 10, false), 0.);
        // Scrolled by hand to the middle of a card: it is whole afterwards.
        assert_eq!(turned(150., 350., 100., 10, true), 400.);
        assert_eq!(turned(450., 350., 100., 10, false), 200.);
    }

    #[test]
    fn an_arrow_stops_at_the_ends() {
        // The last card ends where the view ends: there is no gap after it.
        assert_eq!(turned(600., 350., 100., 10, true), 650. - super::BETWEEN);
        assert_eq!(turned(100., 350., 100., 10, false), 0.);
        assert_eq!(turned(0., 350., 100., 2, true), 0.);
        // Not even one card fits.
        assert_eq!(turned(0., 60., 100., 10, true), 100.);
    }
}
