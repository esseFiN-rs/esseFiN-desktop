//! The page of one item: its title and what can be done with it, what it is about, and everything
//! that belongs to it.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use essefin_engine::api::Client;
use essefin_engine::jellyfin::details::header::{Header, LinkTo};
use essefin_engine::jellyfin::details::pictures::{Layout, Pictures};
use essefin_engine::jellyfin::details::play::Buttons;
use essefin_engine::jellyfin::details::sections::Look;
use essefin_engine::jellyfin::details::tracks::Tracks;
use essefin_engine::jellyfin::details::{Details, DetailsEvent, DetailsState, SeasonPicker};
use essefin_engine::jellyfin::events::same_id;
use essefin_engine::jellyfin::item_menu::Options;
use essefin_engine::jellyfin::items::supports_media_source_selection;
use essefin_engine::jellyfin::library::service::BACKDROP_TIME;
use essefin_engine::jellyfin::marks::{Mark, marked};
use essefin_engine::jellyfin::route::{DetailsTarget, Route};
use essefin_engine::jellyfin::session::Session;
use essefin_engine::jellyfin::start::{NoStart, Start};
use essefin_engine::runtime;
use essefin_engine::settings::app::PictureSize;
use essefin_engine::video::player::{Finder, FinderState, Player, PlayerEvent};
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::item_menu::Asked;
use super::{Page, Said, context};
use crate::look::behind::Behind;
use crate::look::cards::{Cards, Spot, Touched};
use crate::look::grid::{Grid, Grids};
use crate::look::lists::problem;
use crate::look::material::{Material as _, Palette};
use crate::look::pictures::{Gallery, Source};
use crate::look::shelves::{Shelf, Shelves};
use crate::look::wait::{self, Clicked};
use crate::look::walk::{self, Part, Walk};
use crate::look::widgets::{back_button, scroll_page};
use crate::notes::{self, Note};
use crate::player::finder::{Finding, Press, pass};
use crate::player::style::Style as FinderStyle;
use crate::shell::{self, GoBack};
use crate::words::tr;
use lists::List;

mod about;
mod head;
mod lists;
#[cfg(test)]
mod tests;

actions!(details, [SeasonBefore, SeasonAfter, EntryUp, EntryDown]);

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("alt-pageup", SeasonBefore, Some("Details")),
        KeyBinding::new("alt-pagedown", SeasonAfter, Some("Details")),
        KeyBinding::new("alt-up", EntryUp, Some("Entry")),
        KeyBinding::new("alt-down", EntryDown, Some("Entry")),
    ]);
}

/// From the panel's edge to what is on the page.
const SIDE: f32 = 32.;
/// The button beside the large one.
const FROM_BEGINNING: &str = "from-beginning";
/// The time in "Ends at" goes on.
const MINUTE: Duration = Duration::from_secs(60);
/// The dialog that finds subtitles.
const FINDER: (f32, f32) = (480., 560.);

/// What stands above the lists, made anew whenever something of it changes.
pub(super) struct Head {
    header: Header,
    buttons: Buttons,
    tracks: Option<Tracks>,
    pictures: Pictures,
    seasons: Option<SeasonPicker>,
}

pub struct DetailsPage {
    details: Details,
    session: Arc<Session>,
    player: Player,
    state: DetailsState,
    head: Option<Head>,
    lists: Vec<List>,
    /// How wide everything is, how many pixels a point has, and how large the pictures are.
    frame: (f32, f32, PictureSize),
    scroll: ScrollHandle,
    behind: Behind,
    logo: Logo,
    /// The whole description is shown.
    unfolded: bool,
    /// Whether it needs more lines than are shown at first, for this text and width.
    folds: ((u64, u32), bool),
    /// The credits of which all are shown.
    whole: HashSet<usize>,
    /// The picture that the colours were taken from.
    coloured: Option<String>,
    finder: Option<Entity<Finding>>,
    /// This page asked for the finder, and none of the others that are kept.
    finds: bool,
    /// Where the entry that is dragged would come to stand: the list, and before which one.
    drop_at: Option<(usize, usize)>,
    /// This entry of the playlist gets the keys once it is drawn at its new place.
    follows: Option<String>,
    pub focus: FocusHandle,
    walk: Walk,
    /// Where "back" leads.
    from: Option<SharedString>,
    _following: Vec<Task<()>>,
    _sources: Task<()>,
    _colour: Task<()>,
    _logo: Task<()>,
}

/// The name as a picture. Whoever draws it himself lets go of it himself.
#[derive(Default)]
struct Logo {
    url: Option<String>,
    image: Option<Arc<RenderImage>>,
    /// It could not be had: the name in letters.
    missing: bool,
}

impl EventEmitter<Said> for DetailsPage {}

impl Focusable for DetailsPage {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl DetailsPage {
    pub fn new(session: Arc<Session>, player: Player, target: DetailsTarget, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Gallery::until_closed(cx);
        cx.on_release(|this, cx| this.logo.image.take().into_iter().for_each(|image| cx.drop_image(image, None))).detach();
        let details = Details::new(session.clone(), target);
        let first = details.watch().borrow().clone();
        let _following = Self::listen(&details, &player, window, cx);
        let focus = cx.focus_handle();
        Self {
            details,
            session,
            player,
            state: first,
            head: None,
            lists: Vec::new(),
            frame: Default::default(),
            scroll: ScrollHandle::new(),
            behind: Behind::default(),
            logo: Logo::default(),
            unfolded: false,
            folds: Default::default(),
            whole: HashSet::new(),
            coloured: None,
            finder: None,
            finds: false,
            drop_at: None,
            follows: None,
            walk: Walk::new(&focus),
            focus,
            from: None,
            _following,
            _sources: Task::ready(()),
            _colour: Task::ready(()),
            _logo: Task::ready(()),
        }
    }

    fn listen(details: &Details, player: &Player, window: &mut Window, cx: &mut Context<Self>) -> Vec<Task<()>> {
        use tokio::sync::broadcast::error::RecvError;
        let (mut state, mut events, mut played, mut found) = (details.watch(), details.events(), player.events(), player.finder().watch());
        vec![
            cx.spawn_in(window, async move |this, cx| {
                loop {
                    let now = state.borrow_and_update().clone();
                    if this.update_in(cx, |this, window, cx| this.follow(now, window, cx)).is_err() || state.changed().await.is_err() {
                        break;
                    }
                }
            }),
            cx.spawn(async move |this, cx| {
                loop {
                    let DetailsEvent::Leave(to) = match events.recv().await {
                        Ok(event) => event,
                        Err(RecvError::Lagged(_)) => continue,
                        Err(RecvError::Closed) => break,
                    };
                    if this.update(cx, |_, cx| cx.emit(Said::Instead(Box::new(to)))).is_err() {
                        break;
                    }
                }
            }),
            cx.spawn(async move |this, cx| {
                loop {
                    let item = match played.recv().await {
                        Ok(PlayerEvent::SubtitlesChanged { item }) => item,
                        Ok(_) | Err(RecvError::Lagged(_)) => continue,
                        Err(RecvError::Closed) => break,
                    };
                    let told = this.update(cx, |this, cx| {
                        if this.state.opened.as_ref().is_some_and(|own| same_id(own.id.as_deref(), Some(&item))) {
                            this.ask_sources(cx);
                            this.frame = Default::default();
                            cx.notify();
                        }
                    });
                    if told.is_err() {
                        break;
                    }
                }
            }),
            cx.spawn_in(window, async move |this, cx| {
                while found.changed().await.is_ok() {
                    let now = found.borrow_and_update().clone();
                    if this.update_in(cx, |this, window, cx| this.show_finder(now, window, cx)).is_err() {
                        break;
                    }
                }
            }),
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(MINUTE).await;
                    let told = this.update(cx, |this, cx| {
                        this.frame = Default::default();
                        cx.notify();
                    });
                    if told.is_err() {
                        break;
                    }
                }
            }),
        ]
    }

    /// What the engine says now.
    fn follow(&mut self, state: DetailsState, window: &mut Window, cx: &mut Context<Self>) {
        if state.target != self.state.target {
            // Another season: it begins at its top.
            self.scroll.set_offset(Point::default());
            (self.unfolded, self.whole) = Default::default();
            self.lists.clear();
        }
        let read = self.state.loading && !state.loading || self.state.item.is_none() && state.item.is_some();
        self.state = state;
        self.make(window, cx);
        if read {
            self.ask_sources(cx);
        }
        cx.notify();
    }

    /// Everything that is drawn, from what is known and how much room there is.
    fn make(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.frame = self.measure(window, cx);
        let (_, scale, _) = self.frame;
        let view = f32::from(window.viewport_size().width);
        let (state, session, memories) = (&self.state, &self.session, self.player.memories());
        self.head = context(session, |c| {
            Some(Head {
                header: state.header(session, c)?,
                buttons: state.buttons(session, c)?,
                tracks: state.tracks(session, &memories, c),
                pictures: state.pictures(session, Layout::Desktop, view, f64::from(scale))?,
                seasons: state.season_picker(c.tr_args),
            })
        });
        self.lists = List::all(std::mem::take(&mut self.lists), state, session, self.frame);
        self.ask_pictures(window, cx);
    }

    fn measure(&self, window: &Window, cx: &App) -> (f32, f32, PictureSize) {
        ((shell::room(window, cx) - 2. * SIDE).max(200.), window.scale_factor(), self.session.settings.app().picture_size())
    }

    // ------------------------------------------------------------ what comes later

    /// The versions as the player would get them, with the subtitles that belong to them.
    fn ask_sources(&mut self, cx: &mut Context<Self>) {
        let Some(item) = self.state.opened.as_ref().filter(|item| supports_media_source_selection(item)) else { return };
        let (Some(id), true) = (item.id.clone(), item.media_sources.as_ref().is_some_and(|all| !all.is_empty())) else { return };
        let (player, details, item) = (self.player.clone(), self.details.clone(), (**item).clone());
        self._sources = cx.spawn(async move |_, _| {
            if let Some(sources) = player.sources(item).await {
                details.set_sources(&id, sources);
            }
        });
    }

    /// What lies behind the page, the name as a picture, and the colours of both.
    fn ask_pictures(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(head) = &self.head else { return };
        let client = self.session.client.clone();
        let source = |url: &String, width: u32| Source { client: client.clone(), url: url.clone(), width };
        let behind: Vec<_> = head.pictures.backdrops.iter().map(|url| source(url, 1920)).collect();
        let colour = head.pictures.poster.as_ref().or(head.pictures.backdrops.first()).cloned();
        let logo = head.pictures.logo.clone();
        self.behind.show(behind, BACKDROP_TIME, |this: &mut Self| &mut this.behind, cx);
        if self.coloured != colour {
            self.coloured = colour.clone();
            let taken = colour.map(|url| Gallery::colour(source(&url, 0), cx));
            self._colour = cx.spawn(async move |this, cx| {
                let colour = match taken {
                    Some(taken) => taken.await,
                    None => None,
                };
                _ = this.update(cx, |_, cx| cx.emit(Said::Colour(colour)));
            });
        }
        if self.logo.url != logo {
            let before = std::mem::replace(&mut self.logo, Logo { url: logo.clone(), ..Default::default() });
            before.image.into_iter().for_each(|image| cx.drop_image(image, None));
            let wide = (head::LOGO.0 * window.scale_factor()).ceil() as u32;
            self._logo = match logo.map(|url| Gallery::trimmed(source(&url, wide), cx)) {
                None => Task::ready(()),
                Some(load) => cx.spawn(async move |this, cx| {
                    let image = load.await;
                    _ = this.update(cx, |this, cx| {
                        (this.logo.missing, this.logo.image) = (image.is_none(), image);
                        cx.notify();
                    });
                }),
            };
        }
    }

    // ------------------------------------------------------------ what is done

    /// Waits for what plays, and hands it on.
    fn begin(&self, button: &'static str, start: impl Future<Output = Result<Start, NoStart>> + Send + 'static, window: &mut Window, cx: &mut Context<Self>) {
        let (start, clicked) = (runtime::handle().spawn(start), Clicked::Button(cx.entity_id(), button));
        let by = clicked.clone();
        let asking = cx.spawn_in(window, async move |this, cx| {
            let Ok(start) = start.await else { return };
            _ = this.update_in(cx, |_, window, cx| match start {
                Ok(start) => cx.emit(Said::Play(Box::new(start), by)),
                Err(key) => notes::show(Note::error(tr(key)), window, cx),
            });
        });
        wait::asks(clicked, asking, cx);
        cx.emit(Said::Asks);
    }

    fn play(&self, button: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let details = self.details.clone();
        self.begin(button, async move { details.start(button == FROM_BEGINNING).await }, window, cx);
    }

    fn mix(&self, window: &mut Window, cx: &mut Context<Self>) {
        let details = self.details.clone();
        self.begin("mix", async move { details.mix().await }, window, cx);
    }

    fn mark(&self, mark: Mark) {
        let Some(item) = &self.state.item else { return };
        match mark {
            Mark::Played => self.session.marks.played(item, !marked(item, mark)),
            Mark::Favorite => self.session.marks.favorite(item, !marked(item, mark)),
        }
    }

    fn menu(&self, at: Point<Pixels>, cx: &mut Context<Self>) {
        if let Some(item) = &self.state.item {
            let options = Options::details(self.state.picked.version.clone());
            cx.emit(Said::Menu(Box::new(Asked { item: (**item).clone(), options, at, select: None })));
        }
    }

    /// The versions become items of their own again, if that is really meant.
    fn split(&self, window: &mut Window, cx: &mut Context<Self>) {
        let details = self.details.clone();
        window.open_dialog(cx, move |dialog, _, _| {
            let details = details.clone();
            let round = |id, key: &str| Button::new(id).rounded(ButtonRounded::Size(px(20.))).label(tr(key));
            let leave = round("split-not", "ButtonCancel").ghost().on_click(|_, window, cx| window.close_dialog(cx));
            let go = round("split-now", "ButtonSplit").primary().on_click(move |_, window, cx| {
                let details = details.clone();
                let done = runtime::handle().spawn(async move { details.split_versions().await });
                window
                    .spawn(cx, async move |cx| {
                        if let Ok(Err(key)) = done.await {
                            _ = cx.update(|window, cx| notes::show(Note::error(tr(key)), window, cx));
                        }
                    })
                    .detach();
                window.close_dialog(cx);
            });
            dialog.title(tr("HeaderSplitMedia")).w(px(460.)).child(tr("ConfirmSplitMedia")).child(h_flex().pt_4().gap_2().justify_end().child(leave).child(go))
        });
    }

    /// Where a text leads.
    fn leads(&self, to: &LinkTo, cx: &mut Context<Self>) {
        match to {
            LinkTo::Page(route) => cx.emit(Said::Open(Box::new(route.clone()))),
            LinkTo::Web(url) => cx.open_url(url),
        }
    }

    fn show_season(&self, target: Option<DetailsTarget>, cx: &mut Context<Self>) {
        let Some(target) = target else { return };
        self.details.show(target.clone());
        cx.emit(Said::Became(Box::new(Route::Details(target))));
    }

    fn find_subtitles(&mut self) {
        if let Some(item) = self.state.opened.as_ref().filter(|item| Finder::offered(item)) {
            self.finds = true;
            self.player.finder().open_for((**item).clone(), self.state.picked.version.clone());
        }
    }

    /// The player's own finder, for a page: in a dialog.
    fn show_finder(&mut self, state: FinderState, window: &mut Window, cx: &mut Context<Self>) {
        if !(state.open && state.page) {
            if self.finder.take().is_some() {
                self.finds = false;
                window.close_dialog(cx);
            }
            return;
        }
        if let Some(finder) = &self.finder {
            return finder.update(cx, |finder, cx| finder.show(state, cx));
        }
        if !self.finds {
            return;
        }
        let style = FinderStyle::material(&cx.m3());
        let finder = cx.new(|cx| Finding::new(style, cx));
        let high = FINDER.1.min(f32::from(window.viewport_size().height) - 120.);
        finder.update(cx, |finder, cx| {
            finder.put((FINDER.0, high), (style.corner, style.corner), 1., cx);
            finder.show(state, cx);
        });
        let player = self.player.clone();
        cx.subscribe(&finder, move |_, finder, press: &Press, cx| pass(&finder, &player, press, cx)).detach();
        self.finder = Some(finder.clone());
        let own = self.player.finder();
        window.open_dialog(cx, move |dialog, _, _| {
            let own = own.clone();
            dialog.w(px(FINDER.0)).p_0().border_0().rounded(px(style.corner)).close_button(false).on_close(move |_, _, _| own.close()).child(finder.clone())
        });
        if let Some(finder) = &self.finder {
            finder.focus_handle(cx).focus(window, cx);
        }
    }

    // ------------------------------------------------------------ drawing

    /// The picture behind the upper part, or behind all of it. Under what is scrolled over it, it
    /// goes.
    fn backdrop(&self, p: Palette, window: &Window, cx: &App) -> Option<impl IntoElement + use<>> {
        let head = self.head.as_ref()?;
        let gone = (-f32::from(self.scroll.offset().y) / 500.).clamp(0., 1.);
        let whole = !head.pictures.backdrop.opaque;
        let least = if whole { 0.62 } else { 0.34 };
        let veil = (least + (0.92 - least) * gone, if whole { 0.92 } else { 1. });
        let shown = self.behind.draw(veil, p)?;
        // The words stand at the left.
        let side = linear_gradient(90., linear_color_stop(p.surface.opacity(0.5), 0.), linear_color_stop(p.surface.opacity(0.), 0.8));
        let shade = div().absolute().inset_0().rounded(px(20.)).bg(side);
        let area = div().absolute().top_0().left_0().right_0().child(shown).child(shade);
        Some(if whole { area.bottom_0() } else { area.h(px(Self::banner(window, cx))) })
    }

    /// How high the picture at the top is.
    fn banner(window: &Window, cx: &App) -> f32 {
        let (wide, high) = (shell::room(window, cx), f32::from(window.viewport_size().height));
        (wide * 9. / 16.).min(high * 0.66)
    }

    /// Before anything is known.
    fn waiting(&self, p: Palette) -> Div {
        let bar = |w: f32, h: f32| div().w(px(w)).max_w_full().h(px(h)).rounded(px(8.)).bg(p.surface_container);
        h_flex()
            .items_start()
            .gap_8()
            .child(div().flex_none().w(px(224.)).h(px(336.)).rounded(px(20.)).bg(p.surface_container))
            .child(div().flex_1().min_w_0().flex().flex_col().gap_4().child(bar(380., 40.)).child(bar(260., 20.)).child(bar(180., 40.)))
    }
}

impl Cards for DetailsPage {
    fn touched(&mut self, at: Spot, how: Touched, _: &mut Window, cx: &mut Context<Self>) {
        self.touched_list(at, how, cx);
    }
    fn walk(&self) -> &Walk {
        &self.walk
    }
    fn view(&self) -> (&ScrollHandle, Pixels) {
        (&self.scroll, px(0.))
    }
    fn part(&self, n: usize) -> Option<Part<'_>> {
        self.lists.get(n).map(List::part)
    }
}

impl Shelves for DetailsPage {
    fn shelf(&self, n: usize) -> Option<&Shelf> {
        self.lists.get(n)?.shelf()
    }
    fn client(&self) -> &Client {
        &self.session.client
    }
    fn all_of(&mut self, n: usize, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(route) = self.lists.get(n).and_then(|list| list.section.row.link.clone()) {
            cx.emit(Said::Open(Box::new(route)));
        }
    }
}

impl Grids for DetailsPage {
    fn grid(&self, n: usize) -> Option<&Grid> {
        self.lists.get(n)?.grid()
    }
}

impl Page for DetailsPage {
    fn title(&self) -> Option<SharedString> {
        let header = &self.head.as_ref()?.header;
        // A season is called after itself, everything else after what stands at its top.
        let own = header.subtitle.last().filter(|_| !self.state.seasons.is_empty()).unwrap_or(&header.title);
        Some(own.first()?.text.clone().into())
    }
    fn in_front(&mut self, from: Option<SharedString>, cx: &mut Context<Self>) {
        self.from = from;
        self.details.back_in_front();
        cx.notify();
    }
}

impl Render for DetailsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        Gallery::redrawn(cx);
        if self.frame != self.measure(window, cx) {
            self.walk.stay(window, cx);
            self.make(window, cx);
        }
        let p = cx.m3();
        let bare = self.head.is_none();
        // (A part that did not come says so where it would be.)
        let said = bare && self.state.loading || self.lists.iter().any(|list| list.section.look == Look::Failed);
        let problem = self.state.problem.filter(|_| !said).map(|what| {
            problem(what, bare, self.state.loading, p, cx.listener(|this, _, _, _| this.details.refresh()))
        });
        let waiting = (bare && self.state.loading).then(|| self.waiting(p));
        let head = self.title_block(p, window, cx);
        let lists: Vec<_> = (0..self.lists.len()).filter_map(|n| self.list(n, p, cx)).collect();
        let back = self.from.clone().map(|from| div().ml(px(-12.)).child(back_button(from, |_, window, cx| window.dispatch_action(Box::new(GoBack), cx))));
        let page = scroll_page("details", &self.scroll).children(back).children(waiting).children(head).children(problem).children(lists);
        div()
            .key_context("Details")
            .relative()
            .size_full()
            .min_h_0()
            .flex()
            .flex_col()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(walk::key))
            .on_action(cx.listener(|this, _: &SeasonBefore, _, cx| this.show_season(this.state.season_beside(-1), cx)))
            .on_action(cx.listener(|this, _: &SeasonAfter, _, cx| this.show_season(this.state.season_beside(1), cx)))
            .children(self.backdrop(p, window, cx))
            .child(page)
    }
}
