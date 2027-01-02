//! What is found for the text in the field of the title bar; without a text the last searches and
//! something to begin with.

use std::sync::Arc;

use essefin_engine::api::Client;
use essefin_engine::api::models::BaseItemDto;
use essefin_engine::jellyfin::cards::resolve_shape;
use essefin_engine::jellyfin::library::drawn::open_row_cards;
use essefin_engine::jellyfin::route::{Route, route_for_item};
use essefin_engine::jellyfin::rows::ItemRow;
use essefin_engine::jellyfin::search::{Scope, Search, SearchState};
use essefin_engine::jellyfin::session::Session;
use essefin_engine::settings::app::PictureSize;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::item_rows::{ItemRows, drawn, text};
use super::{Page, Said};
use crate::look::cards::{Cards, Spot, Touched};
use crate::look::grid::{self, Grid, Grids};
use crate::look::lists::problem;
use crate::look::material::{Material as _, Palette};
use crate::look::pictures::Gallery;
use crate::look::shelves::{self, Shelf, Shelves, row_title};
use crate::look::walk::{self, Part, Walk};
use crate::look::widgets::{empty_state, headline, scroll_page};
use crate::shell;
use crate::words::{tr, tr_with};

#[cfg(test)]
mod tests;

/// From the panel's edge to what is on the page.
const SIDE: f32 = 32.;

pub struct SearchPage {
    search: Search,
    session: Arc<Session>,
    state: SearchState,
    /// The library it looks in, by its name.
    scope: Option<SharedString>,
    rows: ItemRows,
    /// The groups of which everything is shown, each in the place of its row.
    grids: Vec<Option<(Arc<Vec<BaseItemDto>>, Grid)>>,
    /// How wide everything is, how many pixels a point has, and how large the pictures are.
    frame: (f32, f32, PictureSize),
    scroll: ScrollHandle,
    focus: FocusHandle,
    walk: Walk,
    _following: Task<()>,
}

impl EventEmitter<Said> for SearchPage {}

impl Focusable for SearchPage {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl SearchPage {
    /// `name`: of the library that `scope` stands for.
    pub fn new(session: Arc<Session>, scope: Scope, name: Option<SharedString>, text: &str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Gallery::until_closed(cx);
        let search = Search::new(session.clone(), scope, text);
        let mut state = search.watch();
        let first = state.borrow().clone();
        let _following = cx.spawn_in(window, async move |this, cx| {
            loop {
                let now = state.borrow_and_update().clone();
                if this.update_in(cx, |this, window, cx| this.follow(now, window, cx)).is_err() || state.changed().await.is_err() {
                    break;
                }
            }
        });
        let focus = cx.focus_handle();
        Self {
            search,
            session,
            state: first,
            scope: name,
            rows: ItemRows::open(),
            grids: Vec::new(),
            frame: Default::default(),
            scroll: ScrollHandle::new(),
            walk: Walk::new(&focus),
            focus,
            _following,
        }
    }

    pub fn text(&self) -> &str {
        &self.state.text
    }

    // ------------------------------------------------------------ the field

    /// What stands in the field now. `composing`: an input method is not done with its word.
    pub fn typed(&mut self, text: &str, composing: bool, cx: &mut Context<Self>) {
        if composing {
            return self.search.composing(true);
        }
        self.search.composing(false);
        self.search.typed(text);
        self.moved(cx);
    }

    /// The Enter key. True: what was found is there, and gets the keys.
    pub fn enter(&self) -> bool {
        self.search.enter()
    }

    /// The keys go from the field to the first card, or to what else is on the page.
    pub fn take_keys(&self, window: &mut Window, cx: &mut Context<Self>) {
        if !walk::enter(self, window, cx) {
            self.focus.focus(window, cx);
            window.focus_next(cx);
        }
    }

    /// The text or the place is another one: so is the address of the page.
    fn moved(&mut self, cx: &mut Context<Self>) {
        self.state = self.search.watch().borrow().clone();
        cx.emit(Said::Became(Box::new(self.state.route())));
        cx.notify();
    }

    fn everywhere(&mut self, cx: &mut Context<Self>) {
        self.scope = None;
        let text = self.state.text.clone();
        self.search.open(Scope::default(), &text);
        self.moved(cx);
    }

    // ------------------------------------------------------------ what was found

    fn follow(&mut self, state: SearchState, window: &mut Window, cx: &mut Context<Self>) {
        if state.found_for != self.state.found_for {
            self.scroll.set_offset(Point::default());
            self.walk.forget();
        }
        self.state = state;
        self.make(window, cx);
    }

    fn make(&mut self, window: &Window, cx: &mut Context<Self>) {
        let frame = self.measure(window, cx);
        let mut old = std::mem::take(&mut self.grids);
        let rows: Vec<ItemRow> = self.state.groups.iter().map(|group| group.row.clone()).collect();
        let same = self.rows.follow(Arc::new(rows), &self.session, frame.1) && self.frame == frame;
        old.resize_with(self.state.groups.len(), || None);
        for (n, group) in self.state.groups.iter().enumerate() {
            self.rows.shelves[n].more = group.more() > 0;
            let whole = group.unfolded();
            let before = old.iter_mut().find(|grid| grid.as_ref().is_some_and(|(items, grid)| same && grid.id == group.row.id && Arc::ptr_eq(items, &group.row.items)));
            let grid = before.and_then(Option::take).or_else(|| {
                whole.then(|| {
                    let (shape, _) = resolve_shape(&group.row.items, &group.row.card);
                    let wide = grid::picture_width(frame.0, shape.aspect().unwrap_or(1.) as f32, frame.2);
                    let cards = drawn(wide, frame.1, |draw| open_row_cards(&self.session, &group.row, draw));
                    (group.row.items.clone(), Grid::new(group.row.id.clone(), cards, frame.0, frame.2))
                })
            });
            self.grids.push(grid.filter(|_| whole));
        }
        self.frame = frame;
        cx.notify();
    }

    fn measure(&self, window: &Window, cx: &App) -> (f32, f32, PictureSize) {
        ((shell::room(window, cx) - 2. * SIDE).max(200.), window.scale_factor(), self.session.settings.app().picture_size())
    }

    // ------------------------------------------------------------ drawing

    fn head(&self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let scope = self.scope.clone().map(|name| {
            let leave = tr("RetryWithGlobalSearch");
            chip("scope", name.clone(), p)
                .bg(p.secondary_container)
                .text_color(p.on_secondary_container)
                .tooltip(move |window, cx| Tooltip::new(leave.clone()).build(window, cx))
                .on_click(cx.listener(|this, _, _, cx| this.everywhere(cx)))
                .child(div().min_w_0().truncate().child(name))
                .child(Icon::new(Lucide::X).with_size(px(14.)))
                .test_support()
        });
        let busy = self.state.loading && !self.state.is_empty();
        h_flex().gap_4().child(headline(tr("Search"))).children(scope).children(busy.then(|| Spinner::new().color(p.on_surface_variant)))
    }

    /// The last searches, and something to begin with.
    fn beginnings(&self, p: Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut parts = Vec::new();
        if !self.state.recent.is_empty() {
            let clear = Button::new("recent-clear").ghost().rounded(ButtonRounded::Size(px(20.))).label(tr("ClearRecentSearches"));
            let title = h_flex().h(px(36.)).gap_2().child(row_title(tr("RecentSearches"))).child(clear.on_click(cx.listener(|this, _, _, _| this.search.forget_all())));
            let all = self.state.recent.iter().enumerate().map(|(n, of)| {
                let (again, gone, by_key) = (of.clone(), of.clone(), of.clone());
                chip(("recent", n), of.clone().into(), p)
                    .pr_1()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.search.search_again(&again);
                        this.moved(cx);
                    }))
                    .on_key_down(cx.listener(move |this, key: &KeyDownEvent, _, cx| {
                        if key.keystroke.key == "delete" {
                            cx.stop_propagation();
                            this.search.forget(&by_key);
                        }
                    }))
                    .child(Icon::new(Lucide::RotateCcwClock).with_size(px(16.)))
                    .child(div().min_w_0().truncate().child(of.clone()))
                    .child(
                        div()
                            .id("forget")
                            .role(Role::Button)
                            .aria_label(tr_with("RemoveSearch", &[of]))
                            .size(px(24.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .hover(|s| s.bg(p.hover()))
                            .child(Icon::new(Lucide::X).with_size(px(14.)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.search.forget(&gone);
                            }))
                            .test_support(),
                    )
                    .test_support()
            });
            let all: Vec<_> = all.collect();
            parts.push(v_flex().gap_2().child(title).child(h_flex().flex_wrap().gap_2().children(all)).into_any_element());
        }
        if !self.state.suggestions.is_empty() {
            let all = self.state.suggestions.iter().enumerate().map(|(n, item)| {
                let name = item.name.clone().unwrap_or_default();
                let to = route_for_item(item, None);
                chip(("suggestion", n), name.clone().into(), p)
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(Said::Open(Box::new(to.clone())))))
                    .child(div().min_w_0().truncate().child(name))
                    .test_support()
            });
            let all: Vec<_> = all.collect();
            parts.push(v_flex().gap_2().child(h_flex().h(px(36.)).child(row_title(tr("Suggestions")))).child(h_flex().flex_wrap().gap_2().children(all)).into_any_element());
        }
        parts
    }

    fn found(&self, p: Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut parts = Vec::new();
        let bare = self.state.groups.is_empty();
        if let Some(what) = self.state.problem.filter(|_| !(bare && self.state.loading)) {
            parts.push(problem(what, bare, self.state.loading, p, cx.listener(|this, _, _, _| this.search.try_again())).into_any_element());
        }
        if self.state.nothing && !self.state.loading {
            let what = self.state.found_for.clone().unwrap_or_default();
            let everywhere = self.state.everywhere().is_some().then(|| {
                let button = Button::new("everywhere").outline().rounded(ButtonRounded::Size(px(20.))).label(tr("RetryWithGlobalSearch"));
                h_flex().justify_center().child(button.on_click(cx.listener(|this, _, _, cx| this.everywhere(cx))))
            });
            let words = empty_state(Lucide::Search, &tr_with("SearchResultsEmpty", &[&what]), "", p);
            parts.push(v_flex().id("nothing").w_full().child(words).children(everywhere).test_support().into_any_element());
        }
        let groups = (0..self.rows.shelves.len()).filter_map(|n| {
            if self.grids.get(n).is_some_and(Option::is_some) {
                let title = h_flex().h(px(36.)).child(row_title(text(&self.rows.rows.get(n)?.title)));
                return Some(v_flex().w_full().min_w_0().gap_2().child(title).child(grid::grid(self, n, cx)?).into_any_element());
            }
            shelves::shelf(self, n, cx)
        });
        let groups: Vec<_> = groups.collect();
        // Those of the text before stand back until the new ones are here.
        parts.push(v_flex().w_full().gap_8().when(self.state.old, |d| d.opacity(0.55)).children(groups).into_any_element());
        parts
    }
}

/// Something short that can be pressed.
fn chip(id: impl Into<ElementId>, name: SharedString, p: Palette) -> Stateful<Div> {
    h_flex()
        .id(id)
        .role(Role::Button)
        .aria_label(name)
        .h(px(32.))
        .max_w(px(360.))
        .px_3()
        .gap_2()
        .rounded(px(8.))
        .border_1()
        .border_color(p.outline)
        .text_sm()
        .text_color(p.on_surface)
        .cursor_pointer()
        .focusable()
        .tab_stop(true)
        .hover(|s| s.bg(p.hover()))
        .focus_visible(|s| s.border_color(p.primary))
}

impl Cards for SearchPage {
    fn touched(&mut self, at: Spot, how: Touched, _: &mut Window, cx: &mut Context<Self>) {
        // It was worth it: the search is one to come back to.
        if matches!(how, Touched::Open(_) | Touched::Play) {
            self.search.led_somewhere();
        }
        if let Some(said) = self.rows.touched(&self.session, at, how) {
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
        // (What was found before is still known for a moment when the field is empty.)
        if self.state.is_empty() {
            return None;
        }
        self.grid(n).map(Grid::part).or_else(|| self.shelf(n).map(Shelf::part))
    }
}

impl Shelves for SearchPage {
    fn shelf(&self, n: usize) -> Option<&Shelf> {
        self.rows.shelves.get(n)
    }
    fn client(&self) -> &Client {
        &self.session.client
    }
    fn all_of(&mut self, n: usize, _: &mut Window, _: &mut Context<Self>) {
        if let Some(group) = self.state.groups.get(n) {
            self.search.show_all(&group.row.id);
        }
    }
}

impl Grids for SearchPage {
    fn grid(&self, n: usize) -> Option<&Grid> {
        self.grids.get(n)?.as_ref().map(|(_, grid)| grid)
    }
}

impl Page for SearchPage {
    fn title(&self) -> Option<SharedString> {
        Some(tr("Search"))
    }
    fn in_front(&mut self, _: Option<SharedString>, _: &mut Context<Self>) {
        // What was searched for on another page is among the last ones, too.
        self.search.open(self.state.scope.clone(), &self.state.text);
    }
}

impl Render for SearchPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        Gallery::redrawn(cx);
        if self.frame != self.measure(window, cx) {
            self.walk.stay(window, cx);
            self.make(window, cx);
        }
        let p = cx.m3();
        let parts = if self.state.is_empty() { self.beginnings(p, cx) } else { self.found(p, cx) };
        let page = scroll_page("search", &self.scroll).child(self.head(p, cx)).children(parts);
        div().size_full().min_h_0().flex().flex_col().track_focus(&self.focus).on_key_down(cx.listener(walk::key)).child(page)
    }
}

/// Where a search looks that begins on this page (LIB-008).
pub fn scope_of(route: &Route) -> Scope {
    use essefin_engine::jellyfin::library::views::search_collection_type;
    match route {
        Route::Library { kind, parent_id, collection_type, .. } => {
            Scope { parent_id: parent_id.clone(), collection_type: collection_type.clone().or_else(|| search_collection_type(*kind).map(str::to_owned)) }
        }
        Route::List(list) if list.parent_id.is_some() => Scope { parent_id: list.parent_id.clone(), collection_type: None },
        _ => Scope::default(),
    }
}
