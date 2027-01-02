//! One library or one list: its tabs, its items as cards or rows, and what can be done with them.

use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use essefin_engine::api::Client;
use essefin_engine::api::models::BaseItemDto;
use essefin_engine::jellyfin::adding::{AddTo, Adding};
use essefin_engine::jellyfin::item_menu::Options;
use essefin_engine::jellyfin::library::jump::{JUMP_DELAY_MS, Jump};
use essefin_engine::jellyfin::library::multiselect::BulkAction;
use essefin_engine::jellyfin::library::service::{BACKDROP_TIME, Library, LibraryEvent, LibraryState, View};
use essefin_engine::jellyfin::rows::CardAction;
use essefin_engine::jellyfin::session::Session;
use essefin_engine::jellyfin::start::Start;
use essefin_engine::runtime;
use essefin_engine::settings::app::PictureSize;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::{Icon, VirtualListScrollHandle, WindowExt as _, h_flex, v_flex, v_virtual_list};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::item_menu::adding::ToAdd;
use super::item_rows::{ItemRows, drawn, text};
use super::{Around, Page, Said, clicked, dealt, load_problem_text};
use crate::look::behind::Behind;
use crate::look::cards::{self, BETWEEN, Card, Cards, Dress, Pick, RIM, Spot, Touched};
use crate::look::lists::{problem, scrolling};
use crate::look::material::{Material as _, Palette};
use crate::look::pictures::Gallery;
use crate::look::rows::{GROUP, ROW, Row, group_title};
use crate::look::shelves::{self, Shelf, Shelves};
use crate::look::wait::{self, Clicked};
use crate::look::walk::{self, Part, TITLE, Walk};
use crate::look::widgets::{back_button, empty_state, icon_button};
use crate::notes::{self, Note};
use crate::shell::{self, GoBack};
use crate::words::{TEXTS, tr, tr_with};

mod letters;
#[cfg(test)]
mod tests;
mod toolbar;

/// From the panel's edge to a card: with its rim, its picture stands under the headline.
const SIDE: f32 = 32. - RIM;
/// Cards that are drawn while nobody knows yet how many there are.
const WAITING: usize = 60;
/// Under the last row.
const FOOT: f32 = 24.;
/// So much of the list the bar of a selection covers.
const BAR: f32 = 72.;
/// Under this width of the window some of its buttons have no words.
const WORDS: f32 = 1200.;
/// The button that plays all in any order.
const SHUFFLE: &str = "shuffle-all";

pub struct LibraryPage {
    library: Library,
    session: Arc<Session>,
    state: LibraryState,
    /// Of the grid, of the list and of the shelves: only one of them is there.
    scroll: VirtualListScrollHandle,
    /// How far other lists were scrolled when they were left.
    left: HashMap<u64, Point<Pixels>>,
    shelves: ItemRows,
    behind: Behind,
    frame: Frame,
    /// What was put at the top when the measures changed last: an item, how much of its row is
    /// above, and how far down that is.
    top: (usize, f32, Pixels),
    /// The parts of the filters that are unfolded.
    open: Vec<&'static str>,
    /// Whether what is selected can go into a collection, and into a playlist.
    adds: [bool; 2],
    jump: Jump,
    pub focus: FocusHandle,
    walk: Walk,
    /// Where "back" leads, on a page that the rail does not lead to.
    from: Option<SharedString>,
    _following: Task<()>,
    _events: Task<()>,
    _jumping: Task<()>,
    _asking: Task<()>,
    _behind: Task<()>,
}

/// How large everything is, for one room at one scale, and one list.
#[derive(Default)]
struct Frame {
    of: ([u32; 2], u64, u64, usize, PictureSize),
    columns: usize,
    picture: Size<f32>,
    /// Of the rows of the grid, the rows of the list, or the shelves.
    sizes: Rc<Vec<Size<Pixels>>>,
    /// How far down the cards of each are, under what stands above them.
    tops: Vec<Pixels>,
    /// Of a card of the grid or a row of the list.
    card: Size<Pixels>,
    /// How much of the height of the last row is the room under it.
    foot: Pixels,
}

impl EventEmitter<Said> for LibraryPage {}

impl Focusable for LibraryPage {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl LibraryPage {
    pub fn new(session: Arc<Session>, library: Library, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Gallery::until_closed(cx);
        let mut state = library.watch();
        let first = LibraryState::clone(&library.watch().borrow());
        let _following = cx.spawn_in(window, async move |this, cx| {
            loop {
                let now = state.borrow_and_update().clone();
                if this.update_in(cx, |this, window, cx| this.follow(now, window, cx)).is_err() || state.changed().await.is_err() {
                    break;
                }
            }
        });
        let mut events = library.events();
        let _events = cx.spawn_in(window, async move |this, cx| {
            use tokio::sync::broadcast::error::RecvError;
            loop {
                match events.recv().await {
                    Ok(event) => {
                        if this.update_in(cx, |this, window, cx| this.told(event, window, cx)).is_err() {
                            break;
                        }
                    }
                    Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => break,
                }
            }
        });
        let behind = library.clone();
        let behind = runtime::handle().spawn(async move { behind.backdrops().await });
        let _behind = cx.spawn_in(window, async move |this, cx| {
            let Ok(items) = behind.await else { return };
            _ = this.update_in(cx, |this, window, cx| {
                let sources = items.iter().filter_map(|item| super::backdrop(&this.session.client, item, window)).collect();
                this.behind.show(sources, BACKDROP_TIME, |this: &mut Self| &mut this.behind, cx);
            });
        });
        let focus = cx.focus_handle();
        Self {
            library,
            session,
            state: first,
            scroll: VirtualListScrollHandle::new(),
            left: HashMap::new(),
            shelves: ItemRows::default(),
            behind: Behind::default(),
            frame: Frame::default(),
            top: (0, 0., px(-1.)),
            open: Vec::new(),
            adds: [false; 2],
            jump: Jump::default(),
            walk: Walk::new(&focus),
            focus,
            from: None,
            _following,
            _events,
            _jumping: Task::ready(()),
            _asking: Task::ready(()),
            _behind,
        }
    }

    fn follow(&mut self, state: LibraryState, window: &mut Window, cx: &mut Context<Self>) {
        if state.list != self.state.list {
            self.left.insert(self.state.list, self.scroll.offset());
            self.scroll.set_offset(self.left.get(&state.list).copied().unwrap_or_default());
            self.walk.forget();
        }
        self.shelves.follow(state.rows.clone(), &self.session, window.scale_factor());
        // The first part of the filters is unfolded at first.
        if self.open.is_empty() && self.state.total.is_none() && let Some(first) = state.filters.groups.first() {
            self.open = vec![first.id];
        }
        self.adds = [AddTo::Collection, AddTo::Playlist].map(|to| state.selection.active() && self.library.adding(to).is_some());
        self.state = state;
        cx.notify();
    }

    fn told(&mut self, event: LibraryEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            LibraryEvent::Say { text_key } => notes::show(Note::error(tr(text_key)), window, cx),
            LibraryEvent::Ask { question, title_key, text_key, count } => {
                let library = self.library.clone();
                window.open_alert_dialog(cx, move |dialog, _, _| {
                    let library = library.clone();
                    dialog
                        .title(tr(title_key))
                        .description(tr_with(text_key, &[&count.to_string()]))
                        .ok_text(tr("Delete"))
                        .cancel_text(tr("ButtonCancel"))
                        .show_cancel(true)
                        .on_ok(move |_, _, _| {
                            library.go_on(question);
                            true
                        })
                });
            }
        }
    }

    // ------------------------------------------------------------ measures

    /// How wide the rows are: the strip of letters stands beside them.
    fn room(&self, window: &Window, cx: &App) -> f32 {
        shell::room(window, cx) - 2. * SIDE - if self.has_letters(window) { letters::WIDTH } else { 0. }
    }

    /// Before they are known, places are kept for cards.
    fn many(&self) -> usize {
        if self.state.items.is_empty() && self.waits() { WAITING } else { self.state.items.len() }
    }

    fn waits(&self) -> bool {
        self.state.loading && self.state.problem.is_none()
    }

    /// There is nothing, not even from before.
    fn is_bare(&self) -> bool {
        self.state.items.is_empty() && self.shelves.shelves.is_empty()
    }

    fn is_list(&self) -> bool {
        self.state.look.rows.is_some()
    }

    fn measure(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.shelves.resize(&self.session, window.scale_factor());
        let pictures = self.session.settings.app().picture_size();
        let (room, many) = (self.room(window, cx), if self.state.view == View::Rows { self.shelves.shelves.len() } else { self.many() });
        let of = ([room, window.scale_factor()].map(f32::to_bits), self.state.list, self.state.revision, many, pictures);
        // (The bar of a selection lies over the last row, which can be scrolled out from under it.)
        let foot = px(shell::around(cx).foot + if self.state.selection.active() { BAR + FOOT } else { FOOT });
        if self.frame.of == of && !self.frame.sizes.is_empty() {
            // (The list has them too: they are copied, and not for every picture.)
            if self.frame.foot != foot && let Some(last) = Rc::make_mut(&mut self.frame.sizes).last_mut() {
                last.height += foot - std::mem::replace(&mut self.frame.foot, foot);
            }
            return;
        }
        // (The list puts every row at whole dots of the screen. Over many rows that adds up.)
        let row = |height: f32| size(px(room), window.pixel_snap(px(height)));
        let (mut columns, mut picture, mut card) = (1, Size::default(), size(px(0.), px(ROW)));
        // What stands above the cards of a row of this height.
        let above = |height: Pixels| match self.state.view {
            View::Rows => TITLE,
            _ if self.is_list() && height > px(ROW + GROUP / 2.) => px(GROUP),
            _ => px(0.),
        };
        let mut sizes: Vec<_> = match self.state.view {
            // A title of 36, 8 under it, and 32 to the next one.
            View::Rows => self.shelves.shelves.iter().map(|s| row(36. + 8. + s.sizes.first().map_or(0., |s| f32::from(s.height)) + 32.)).collect(),
            _ if self.is_list() => {
                let headed = |n| self.state.header(n, &|key, args| TEXTS.tr_args(key, args)).is_some();
                (0..many).map(|n| row(if headed(n) { ROW + GROUP } else { ROW })).collect()
            }
            _ => {
                let aspect = self.state.look.shape.aspect().unwrap_or(1.) as f32;
                let wide;
                (columns, wide) = cards::grid(room, aspect, pictures);
                picture = cards::picture_of(wide, aspect);
                let any = self.state.items.iter().next().map(|(n, _)| n);
                let lines = any.and_then(|n| drawn(wide, 1., |draw| self.state.card(&self.session, n, draw))).map_or(2, |c| c.lines.len());
                card = cards::size_of(picture, lines).map(px);
                vec![row(f32::from(card.height) + BETWEEN); many.div_ceil(columns)]
            }
        };
        let mut down = px(0.);
        let tops = sizes.iter().map(|s| {
            let top = down + above(s.height);
            down += s.height;
            top
        });
        let tops = tops.collect();
        if let Some(last) = sizes.last_mut() {
            last.height += foot;
        }
        let before = std::mem::replace(&mut self.frame, Frame { of, columns, picture, sizes: Rc::new(sizes), tops, card, foot });
        if before.of.1 == of.1 && (self.state.view == View::Items || before.of.4 != pictures) {
            self.keep_in_view(&before);
            // So is the card that has the keys, if somebody uses them. (How high the list is by then, is
            // known when it was drawn.)
            if before.columns != columns && let Some(at) = self.walk.stay(window, cx).filter(|_| window.last_input_was_keyboard()) {
                cx.defer_in(window, move |this, _, cx| {
                    walk::reveal(this, at, cx);
                    cx.notify();
                });
            }
        }
    }

    /// The window is another one, the pictures are larger, or a list became a grid: what was at the top still is.
    fn keep_in_view(&mut self, before: &Frame) {
        let now = -self.scroll.offset().y;
        if before.sizes.is_empty() || now <= px(0.) {
            return;
        }
        // (Not anew with every step while a window is drawn larger: it would creep upwards.)
        let (item, part) = if now == self.top.2 {
            (self.top.0, self.top.1)
        } else {
            let (mut row, mut above) = (0, px(0.));
            while row + 1 < before.sizes.len() && above + before.sizes[row].height <= now {
                above += before.sizes[row].height;
                row += 1;
            }
            (row * before.columns, ((now - above) / before.sizes[row].height).clamp(0., 1.))
        };
        let row = (item / self.frame.columns).min(self.frame.sizes.len().saturating_sub(1));
        let above: Pixels = self.frame.sizes[..row].iter().map(|s| s.height).sum();
        let to = above + self.frame.sizes.get(row).map_or(px(0.), |s| s.height * part);
        if to != now {
            self.scroll.set_offset(point(px(0.), -to));
        }
        self.top = (item, part, to);
    }

    /// Puts item `n` at the top.
    pub fn scroll_to(&mut self, n: usize, cx: &mut Context<Self>) {
        // (The toolkit's own way goes only as far as it must for the item to be seen.)
        let row = (n / self.frame.columns.max(1)).min(self.frame.sizes.len());
        let above: Pixels = self.frame.sizes[..row].iter().map(|s| s.height).sum();
        self.scroll.set_offset(point(px(0.), -above));
        cx.notify();
    }

    // ------------------------------------------------------------ what is done

    /// Several can be selected where something can be done with them.
    fn pick(&self, n: usize) -> Pick {
        match () {
            () if self.state.selection.active() => Pick::Is(self.state.is_selected(n)),
            () if self.state.actions.is_empty() => Pick::Never,
            () => Pick::Can,
        }
    }

    fn play_all(&self, button: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let library = self.library.clone();
        let asked = runtime::handle().spawn(async move { library.to_play(button == SHUFFLE).await });
        let clicked = Clicked::Button(cx.entity_id(), button);
        let by = clicked.clone();
        let asking = cx.spawn_in(window, async move |this, cx| {
            let Ok(answer) = asked.await else { return };
            _ = this.update_in(cx, |_, window, cx| match answer {
                Ok(all) if all.items.is_empty() => notes::show(Note::info(tr("MessageNoItemsAvailable")), window, cx),
                Ok(all) => cx.emit(Said::Play(Box::new(Start { shuffle: all.shuffle, ..Start::list(all.items, 0) }), by)),
                Err(problem) => notes::show(Note::error(load_problem_text(problem)), window, cx),
            });
        });
        wait::asks(clicked, asking, cx);
        cx.emit(Said::Asks);
    }

    fn queue_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let library = self.library.clone();
        let asked = runtime::handle().spawn(async move { library.to_play(false).await });
        self._asking = cx.spawn_in(window, async move |this, cx| {
            let Ok(answer) = asked.await else { return };
            _ = this.update_in(cx, |_, window, cx| match answer {
                Ok(all) => cx.emit(Said::Queue(all.items)),
                Err(problem) => notes::show(Note::error(load_problem_text(problem)), window, cx),
            });
        });
    }

    /// A new collection or playlist, with nothing in it yet.
    fn make(&self, to: AddTo, cx: &mut Context<Self>) {
        let library = self.library.clone();
        let adding = Adding::nothing(self.session.clone(), to);
        cx.emit(Said::Add(Box::new(ToAdd { adding, done: Rc::new(move || library.refresh()) })));
    }

    /// What is selected, into one of them. It stays selected until it is there.
    fn add_selected(&self, to: AddTo, cx: &mut Context<Self>) {
        let library = self.library.clone();
        if let Some(adding) = library.adding(to) {
            cx.emit(Said::Add(Box::new(ToAdd { adding, done: Rc::new(move || library.stop_selecting()) })));
        }
    }

    fn play_from(&self, n: usize, item: &BaseItemDto, window: &mut Window, cx: &mut Context<Self>) {
        let library = self.library.clone();
        let asked = runtime::handle().spawn(async move { library.from_here(n).await });
        let by = clicked(item);
        let asking = cx.spawn_in(window, async move |this, cx| {
            let Ok(answer) = asked.await else { return };
            _ = this.update_in(cx, |_, window, cx| match answer {
                Ok(items) => cx.emit(Said::Play(Box::new(Start::list(items, 0)), by)),
                Err(problem) => notes::show(Note::error(load_problem_text(problem)), window, cx),
            });
        });
        wait::asks(clicked(item), asking, cx);
        cx.emit(Said::Asks);
    }

    /// A letter without a field to type it in goes to the first item that begins with it.
    fn key(&mut self, press: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let key = &press.keystroke;
        let typed = key.key_char.as_deref().filter(|_| !key.modifiers.control && !key.modifiers.alt && !key.modifiers.platform);
        if self.state.view != View::Items || !typed.is_some_and(|typed| self.jump.push(typed)) {
            return;
        }
        cx.stop_propagation();
        self._jumping = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(JUMP_DELAY_MS)).await;
            let Ok((library, typed)) = this.update(cx, |this, cx| {
                cx.notify();
                (this.library.clone(), this.jump.take())
            }) else {
                return;
            };
            let place = runtime::handle().spawn(async move { library.place_of(&typed).await });
            if let Ok(Some(n)) = place.await {
                _ = this.update(cx, |this, cx| this.scroll_to(n, cx));
            }
        });
        cx.notify();
    }

    fn back(&mut self, _: &GoBack, _: &mut Window, cx: &mut Context<Self>) {
        if self.state.selection.active() { self.library.stop_selecting() } else { cx.propagate() }
    }

    // ------------------------------------------------------------ drawing

    /// These items are looked at. The list also draws one row alone to measure it, for every picture:
    /// told of that one, the library would give up what it asks for and begin anew. (What is looked at
    /// has one row more, where there is one.)
    fn need(&self, rows: &Range<usize>, items: Range<usize>) {
        if rows.len() != 1 || rows.end == self.frame.sizes.len() {
            self.library.need(items);
        }
    }

    fn rows(&mut self, range: Range<usize>, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (p, scale, room) = (cx.m3(), window.scale_factor(), self.room(window, cx));
        let line = || div().w_full().pl(px(SIDE));
        if self.state.view == View::Rows {
            if self.state.more_rows && !self.state.loading && range.end + 2 >= self.shelves.shelves.len() {
                self.library.more_rows();
            }
            // (A shelf has room for the rim of its cards itself.)
            return range.filter_map(|n| Some(div().px_8().child(shelves::shelf(self, n, cx)?).into_any_element())).collect();
        }
        let many = self.many();
        if self.is_list() {
            self.need(&range, range.clone());
            return range
                .map(|n| {
                    let Some(model) = drawn(40., scale, |draw| self.state.row(&self.session, n, draw)) else {
                        return line().child(div().w(px(room)).h(px(ROW)).p_1().child(div().size_full().rounded(px(12.)).bg(p.surface_container_low))).into_any_element();
                    };
                    let title = model.header.clone().map(|title| group_title(title, p));
                    let row = Row { id: ("row", n).into(), at: Spot { row: 0, n }, model: &model, pick: self.pick(n), client: &self.session.client, walk: &self.walk };
                    line().child(v_flex().w(px(room)).children(title).child(row.draw(p, window, cx))).into_any_element()
                })
                .collect();
        }
        let (columns, picture) = (self.frame.columns, self.frame.picture);
        self.need(&range, range.start * columns..(range.end * columns).min(many));
        range
            .map(|row| {
                let cards = (row * columns..((row + 1) * columns).min(many)).map(|n| {
                    let Some(model) = drawn(picture.width, scale, |draw| self.state.card(&self.session, n, draw)) else {
                        let blank = div().size_full().rounded(cards::CORNER).bg(p.surface_container_low);
                        return div().flex_none().p(px(RIM)).child(div().w(px(picture.width)).h(px(picture.height)).child(blank)).into_any_element();
                    };
                    let card = Card { id: ("card", n).into(), at: Spot { row: 0, n }, model: &model, picture, pick: self.pick(n), boxed: self.state.look.card.card_layout, dress: Dress::Item, client: &self.session.client, walk: &self.walk };
                    card.draw(p, window, cx).into_any_element()
                });
                line().child(h_flex().items_start().gap(px(BETWEEN)).children(cards)).into_any_element()
            })
            .collect()
    }

    /// What is under the headline and the buttons.
    fn body(&mut self, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let bare = self.is_bare();
        let busy = self.state.loading;
        let again = cx.listener(|this: &mut Self, _: &ClickEvent, _, _| this.library.again());
        if self.state.view == View::LiveTv {
            return empty_state(Lucide::Antenna, &tr("MessageNotBuiltYet"), "", p).into_any_element();
        }
        if let Some(what) = self.state.problem.filter(|_| bare) {
            return problem(what, true, busy, p, again).into_any_element();
        }
        if let Some((title, text)) = self.state.nothing_with_new() {
            // (Without the filters there may be something.)
            let reset = self.state.buttons.reset.then(|| {
                let button = Button::new("show-all").primary().rounded(ButtonRounded::Size(px(20.))).label(tr("ResetFilters"));
                button.on_click(cx.listener(|this, _, _, _| this.library.reset_filters()))
            });
            let words = empty_state(Lucide::Folder, &tr(title), &tr(text), p).flex_none().id("nothing").test_support();
            return v_flex().flex_1().items_center().justify_center().child(words).children(reset).into_any_element();
        }
        if self.state.view == View::Rows && bare {
            return div().flex_1().into_any_element();
        }
        let notice = self.state.problem.map(|what| div().px_8().pb_3().child(problem(what, false, busy, p, again)));
        self.measure(window, cx);
        walk::go_on(self, window, cx);
        // Another list is another element: nothing of the old one is left in it.
        let list = v_virtual_list(cx.entity(), ("library", self.state.tab), self.frame.sizes.clone(), Self::rows);
        let strip = self.has_letters(window).then(|| self.letters(p, cx));
        v_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .children(notice)
            .child(h_flex().flex_1().min_h_0().w_full().items_stretch().child(scrolling(list, &self.scroll, p)).children(strip))
            .into_any_element()
    }

    /// What was typed, before it goes there.
    fn typed(&self, p: Palette) -> Option<impl IntoElement + use<>> {
        let text = Some(self.jump.text()).filter(|t| !t.is_empty())?.to_uppercase();
        let sign = div().px_8().py_4().rounded(px(24.)).bg(p.surface_container_high).shadow_lg().text_size(px(40.)).child(text);
        Some(div().id("typed").absolute().inset_0().flex().items_center().justify_center().child(sign).test_support())
    }

    /// Over the foot of the list, so that nothing moves when it comes.
    fn selection(&self, p: Palette, window: &Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        if !self.state.selection.active() {
            return None;
        }
        let icon = |action| match action {
            BulkAction::SelectAll => Lucide::ListChecks,
            BulkAction::Delete => Lucide::Trash,
            BulkAction::MarkPlayed => Lucide::Check,
            BulkAction::MarkUnplayed => Lucide::X,
        };
        let actions = self.state.actions.iter().map(|&action| {
            Button::new(action.id())
                .ghost()
                .rounded(ButtonRounded::Size(px(20.)))
                .icon(Icon::new(icon(action)))
                .label(tr(action.label()))
                .on_click(cx.listener(move |this, _, _, _| this.library.act(action)))
        });
        // (In a narrow window there is no room for all the words.)
        let words = window.viewport_size().width >= px(WORDS);
        let places = [(AddTo::Collection, "add-to-collection", Lucide::LibraryBig, "AddToCollection"), (AddTo::Playlist, "add-to-playlist", Lucide::ListVideo, "AddToPlaylist")];
        let adds = places.into_iter().zip(self.adds).filter(|(_, may)| *may).map(|((to, id, icon, name), _)| {
            icon_button(id, icon, tr(name)).when(words, |b| b.label(tr(name))).on_click(cx.listener(move |this, _, _, cx| this.add_selected(to, cx)))
        });
        let bar = h_flex()
            .id("selection")
            .occlude()
            .h(px(56.))
            .px_2()
            .gap_1()
            .rounded_full()
            .bg(p.surface_container_high)
            .shadow_lg()
            .child(icon_button("stop-selecting", Lucide::X, tr("ButtonClose")).on_click(cx.listener(|this, _, _, _| this.library.stop_selecting())))
            .child(div().px_2().text_sm().font_weight(FontWeight::MEDIUM).child(tr_with("SelectedCount", &[&self.state.selection.count().to_string()])))
            .children(actions)
            .children(adds)
            .test_support();
        Some(div().absolute().bottom(px(16. + shell::around(cx).foot)).left_0().right_0().flex().justify_center().child(bar))
    }
}


impl Cards for LibraryPage {
    fn touched(&mut self, at: Spot, how: Touched, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.view == View::Rows {
            if let Some(said) = self.shelves.touched(&self.session, at, how) {
                cx.emit(said);
            }
            return;
        }
        let Some(item) = self.state.items.get(at.n).cloned() else { return };
        let click = self.state.click(at.n);
        if !self.state.actions.is_empty() {
            let picks = match how {
                Touched::Open(keys) => self.state.selection.active() || keys.secondary(cx),
                Touched::Pick => true,
                _ => false,
            };
            if picks {
                return self.library.select(at.n);
            }
        }
        if matches!(how, Touched::Open(_)) && click == CardAction::PlayAllFromHere {
            return self.play_from(at.n, &item, window, cx);
        }
        // What is read of the list from here on.
        let from_here = || {
            let items: Vec<_> = (at.n..at.n + 300).map_while(|n| self.state.items.get(n).cloned()).collect();
            Start::list(items, 0)
        };
        let is_menu = matches!(how, Touched::Menu(_));
        let options = Options {
            from_here: (is_menu && item.is_folder != Some(true)).then(from_here),
            select: !self.state.actions.is_empty(),
            ..Default::default()
        };
        let library = self.library.clone();
        let select: super::item_menu::Select = Rc::new(move |_, _| library.select(at.n));
        let around = Around { click, context: self.state.context.clone(), options, select: Some(select) };
        if let Some(said) = dealt(&self.session, &item, how, around) {
            cx.emit(said);
        }
    }
    fn walk(&self) -> &Walk {
        &self.walk
    }
    fn view(&self) -> (&ScrollHandle, Pixels) {
        (&self.scroll, px(if self.state.selection.active() { BAR } else { 0. }))
    }
    fn part(&self, n: usize) -> Option<Part<'_>> {
        let from = self.scroll.bounds().origin + point(px(SIDE), self.scroll.offset().y);
        match self.state.view {
            View::Rows => Some(self.shelves.shelves.get(n)?.part_from(from + point(px(0.), *self.frame.tops.get(n)?))),
            View::Items if n == 0 && !self.frame.sizes.is_empty() => {
                Some(Part { many: self.many(), columns: self.frame.columns, from, card: self.frame.card, lines: Some(&self.frame.tops), row: None })
            }
            _ => None,
        }
    }
    fn more(&self) -> bool {
        let more = self.state.view == View::Rows && self.state.more_rows;
        if more && !self.state.loading {
            self.library.more_rows();
        }
        more
    }
}

impl Shelves for LibraryPage {
    fn shelf(&self, n: usize) -> Option<&Shelf> {
        self.shelves.shelves.get(n)
    }
    fn client(&self) -> &Client {
        &self.session.client
    }
    fn all_of(&mut self, n: usize, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(route) = self.shelves.shelves.get(n).and_then(|shelf| shelf.link.clone()) {
            cx.emit(Said::Open(Box::new(route)));
        }
    }
}

impl Page for LibraryPage {
    fn title(&self) -> Option<SharedString> {
        Some(text(&self.state.title)).filter(|title| !title.is_empty())
    }
    fn in_front(&mut self, from: Option<SharedString>, cx: &mut Context<Self>) {
        self.from = from;
        cx.notify();
    }
}

impl Render for LibraryPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        Gallery::redrawn(cx);
        let p = cx.m3();
        let body = self.body(p, window, cx);
        v_flex()
            .relative()
            .flex_1()
            .size_full()
            .min_h_0()
            .key_context("Library")
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::back))
            .on_key_down(cx.listener(Self::key))
            .on_key_down(cx.listener(walk::key))
            .children(self.behind.draw((0.72, 0.94), p))
            .children(self.from.clone().map(|from| {
                // (What is above the headline takes its place at the top.)
                div().flex_none().px_5().pt_8().child(back_button(from, |_, window, cx| window.dispatch_action(Box::new(GoBack), cx)))
            }))
            .child(self.head(p, window, cx))
            .children(self.tabs(p, cx))
            .child(body)
            .children(self.selection(p, window, cx))
            .children(self.typed(p))
    }
}
