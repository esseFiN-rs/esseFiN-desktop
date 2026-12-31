//! Everything that belongs to the item: rows of cards, episodes, tracks, entries of a playlist,
//! programs.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use chrono::NaiveDate;
use essefin_engine::api::models::BaseItemDto;
use essefin_engine::jellyfin::cards::CardModel;
use essefin_engine::jellyfin::details::lines::{Line, disc_title, episode_line, guide_line, playlist_line, schedule_line, track_line};
use essefin_engine::jellyfin::details::rules::guide_days;
use essefin_engine::jellyfin::details::sections::{Look, Part, Section, Within};
use essefin_engine::jellyfin::details::DetailsState;
use essefin_engine::jellyfin::item_menu::Options;
use essefin_engine::jellyfin::items::{can_mark_played, can_play, can_rate};
use essefin_engine::jellyfin::marks::{Mark, marked};
use essefin_engine::jellyfin::rows::CardAction;
use essefin_engine::jellyfin::session::Session;
use essefin_engine::runtime;
use essefin_engine::text::format::local_offset_now;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonRounded};
use gpui_kit::component::menu::ShowContextMenu;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{Icon, Sizable as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::super::item_rows::text;
use super::super::{Around, Said, context, dealt, load_problem_text};
use super::{DetailsPage, EntryDown, EntryUp};
use crate::look::cards::{self, BETWEEN, Card, Dress, Pick, RIM, Spot, Touched, progress_on_picture};
use crate::look::long::long;
use crate::look::material::Palette;
use crate::look::pictures::{Source, picture};
use crate::look::rows::mark_button;
use crate::look::shelves::{self, Shelf, row_title};
use crate::words::{TEXTS, tr};

/// The picture of an episode in a list.
const STILL: Size<f32> = Size { width: 160., height: 90. };
const EPISODE: f32 = 106.;
const LINE: f32 = 48.;
/// A program with the sign of its channel.
const PROGRAM: f32 = 60.;
const HEADING: f32 = 44.;

/// A row of a list, or what stands above some of them.
#[derive(Clone, Debug, PartialEq)]
enum Row {
    Heading(SharedString),
    Item(usize),
}

enum Drawn {
    Shelf(Shelf),
    Grid { cards: Vec<CardModel>, columns: usize, picture: Size<f32>, heights: Rc<Vec<Pixels>> },
    Rows { rows: Rc<Vec<Row>>, heights: Rc<Vec<Pixels>> },
    Text(SharedString),
    Failed,
}

/// One part of the page.
pub struct List {
    pub section: Section,
    drawn: Drawn,
    /// How many of it were covered, and in which room it was made.
    of: (usize, u32, u32),
}

/// What is dragged: an entry of a playlist.
struct Entry {
    list: usize,
    n: usize,
    name: SharedString,
}

/// It under the pointer.
struct Carried(SharedString, Palette);

impl Render for Carried {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let p = self.1;
        div().px_4().py_2().max_w(px(360.)).truncate().rounded(px(12.)).bg(p.surface_container_high).text_color(p.on_surface).text_sm().shadow_lg().child(self.0.clone())
    }
}

fn day(day: NaiveDate) -> SharedString {
    day.format("%A, %B %-d").to_string().into()
}

impl List {
    /// Those of `state`, in their order. What did not change stays as it is, with its place.
    pub fn all(mut old: Vec<List>, state: &DetailsState, session: &Session, width: f32, scale: f32) -> Vec<List> {
        let Some(item) = &state.item else { return Vec::new() };
        let one = |section: &Section| {
            let covered = section.row.items.iter().filter(|item| session.is_hidden(item)).count();
            let of = (covered, width.to_bits(), scale.to_bits());
            let before = old.iter().position(|list| list.section.row.id == section.row.id).map(|n| old.swap_remove(n));
            let same = |list: &List| list.of == of && list.section.look == section.look && Arc::ptr_eq(&list.section.row.items, &section.row.items);
            match before {
                Some(list) if same(&list) => List { section: section.clone(), ..list },
                before => List { drawn: Self::drawn(section, item, session, width, scale, before), section: section.clone(), of },
            }
        };
        state.sections.iter().map(one).collect()
    }

    pub fn shelf(&self) -> Option<&Shelf> {
        if let Drawn::Shelf(shelf) = &self.drawn { Some(shelf) } else { None }
    }

    fn drawn(section: &Section, item: &BaseItemDto, session: &Session, width: f32, scale: f32, before: Option<List>) -> Drawn {
        let cards = |wide: f32| context(session, |c| section.card_models(session, item, f64::from(wide), f64::from(scale), c));
        let items = &section.row.items;
        let plain = |height: f32| (0..items.len()).map(|n| (Row::Item(n), px(height))).collect::<Vec<_>>();
        let rows = match &section.look {
            Look::Cards | Look::People(_) | Look::Scenes(_) => {
                let old = before.and_then(|list| if let Drawn::Shelf(shelf) = list.drawn { Some(shelf) } else { None });
                let known = old.is_some();
                let dress = match section.look {
                    Look::People(_) => Dress::Person,
                    Look::Scenes(_) => Dress::Scene,
                    _ => Dress::Item,
                };
                let title = text(&section.row.title);
                let shelf = Shelf::new(section.row.id.clone(), title, section.row.link.clone(), cards(240.), old.as_slice()).dressed(dress);
                return Drawn::Shelf(if known || section.start == 0 { shelf } else { shelf.from(section.start) });
            }
            Look::Grid => {
                let cards = cards(240.);
                let aspect = cards.first().map_or(1., |card| card.aspect);
                let (columns, card) = cards::grid(width + 2. * RIM, aspect);
                let picture = cards::picture_of(card, aspect);
                let high = cards::size_of(picture, cards::lines_of(&cards)).height + BETWEEN;
                let heights = Rc::new(vec![px(high); cards.len().div_ceil(columns)]);
                return Drawn::Grid { cards, columns, picture, heights };
            }
            Look::Text(words) => return Drawn::Text(words.clone().into()),
            Look::Failed => return Drawn::Failed,
            Look::Episodes => plain(EPISODE),
            Look::Playlist => plain(LINE),
            Look::Schedule => plain(PROGRAM),
            Look::Tracks { discs: false, .. } => plain(LINE),
            Look::Tracks { discs: true, .. } => {
                let disc = |n: usize| items[n].parent_index_number.unwrap_or(1);
                let mut rows = Vec::new();
                for n in 0..items.len() {
                    if n == 0 || disc(n) != disc(n - 1) {
                        rows.push((Row::Heading(disc_title(&items[n], &|key, args| TEXTS.tr_args(key, args)).into()), px(HEADING)));
                    }
                    rows.push((Row::Item(n), px(LINE)));
                }
                rows
            }
            Look::Guide => {
                let mut rows = Vec::new();
                for (date, list) in guide_days(items, local_offset_now()) {
                    rows.push((Row::Heading(day(date)), px(HEADING)));
                    rows.extend(list.into_iter().map(|n| (Row::Item(n), px(LINE))));
                }
                rows
            }
        };
        let (rows, heights) = rows.into_iter().unzip::<_, _, Vec<_>, Vec<_>>();
        Drawn::Rows { rows: Rc::new(rows), heights: Rc::new(heights) }
    }

    fn may_move(&self) -> bool {
        matches!(self.section.within, Within::Playlist { may_edit: true, .. }) && self.section.row.items.len() > 1
    }
}

impl DetailsPage {
    pub(super) fn touched_list(&mut self, at: Spot, how: Touched, window: &mut Window, cx: &mut Context<Self>) {
        let Some(section) = self.lists.get(at.row).map(|list| list.section.clone()) else { return };
        if let Look::Scenes(_) = section.look {
            if matches!(how, Touched::Open(_) | Touched::Play) {
                self.state.scene(at.n).into_iter().for_each(|start| cx.emit(Said::Play(Box::new(start))));
            }
            return;
        }
        if matches!(how, Touched::Open(_)) || how == Touched::Play && section.row.click == CardAction::PlayAllFromHere {
            if let Some(start) = section.play_from(at.n) {
                return cx.emit(Said::Play(Box::new(start)));
            }
        }
        let Some(item) = section.row.items.get(at.n) else { return };
        let around = Around { click: section.row.click, context: None, options: Options::in_section(&section, at.n), select: None };
        if let Some(said) = dealt(&self.session, item, how, around) {
            self.focus.is_focused(window);
            cx.emit(said);
        }
    }

    /// Part `n` of the page.
    pub(super) fn list(&mut self, n: usize, p: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let list = self.lists.get(n)?;
        let title = text(&list.section.row.title);
        // (What a page is mainly about needs no title.)
        let title = (list.section.part != Part::List && !title.is_empty()).then(|| row_title(title));
        let page = cx.entity();
        let body = match &list.drawn {
            Drawn::Shelf(_) => return shelves::shelf(self, n, cx),
            Drawn::Grid { columns, heights, .. } => {
                let columns = *columns;
                let rows = long(heights.clone(), move |range, _, cx| {
                    page.update(cx, |this, cx| range.map(|row| this.cards(n, row * columns, columns, p, cx)).collect())
                });
                // The first picture lines up with the title.
                div().mx(px(-RIM)).child(rows)
            }
            Drawn::Rows { rows, heights } => {
                let (rows, may_move) = (rows.clone(), list.may_move());
                let lines = long(heights.clone(), move |range, window, cx| {
                    page.update(cx, |this, cx| {
                        let line = |row: &Row| match row {
                            Row::Heading(name) => h_flex().h(px(HEADING)).px_3().items_end().pb_1().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(p.primary).child(name.clone()).into_any_element(),
                            Row::Item(i) => this.row(n, *i, p, window, cx),
                        };
                        rows[range].iter().map(line).collect()
                    })
                });
                // The first word lines up with the title.
                let body = div().relative().mx(px(-10.)).child(lines);
                if may_move { self.order(n, body, p, cx) } else { body }
            }
            Drawn::Text(words) => div().max_w(px(820.)).text_sm().line_height(px(24.)).child(words.clone()),
            Drawn::Failed => {
                let again = Button::new("part-again").outline().rounded(ButtonRounded::Size(px(20.))).label(tr("Retry")).loading(self.state.loading);
                let again = again.on_click(cx.listener(|this, _, _, _| this.details.refresh()));
                return Some(h_flex().gap_4().text_sm().text_color(p.on_surface_variant).child(tr("LoadPartFailed")).child(again).into_any_element());
            }
        };
        Some(v_flex().w_full().min_w_0().gap_2().children(title).child(body).into_any_element())
    }

    /// One line of a grid.
    fn cards(&self, n: usize, first: usize, columns: usize, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        let row = h_flex().items_start().gap(px(BETWEEN));
        let Some(List { section, drawn: Drawn::Grid { cards, picture, .. }, .. }) = self.lists.get(n) else { return row.into_any_element() };
        let name = SharedString::from(section.row.id.clone());
        let one = |at: usize| {
            let id = ElementId::from((name.clone(), at));
            let card = Card { id, at: Spot { row: n, n: at }, model: &cards[at], picture: *picture, pick: Pick::Never, boxed: false, dress: Dress::Item, client: &self.session.client };
            card.draw(p, cx).into_any_element()
        };
        row.children((first..(first + columns).min(cards.len())).map(one)).into_any_element()
    }

    // ------------------------------------------------------------ rows

    /// Line `i` of list `n`.
    fn row(&mut self, n: usize, i: usize, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(list) = self.lists.get(n) else { return div().into_any_element() };
        let (section, scale, session) = (&list.section, f64::from(self.frame.1), &self.session);
        let Some(item) = section.row.items.get(i) else { return div().into_any_element() };
        let line = context(session, |c| match section.look {
            Look::Episodes => episode_line(session, item, f64::from(STILL.width), scale, c),
            Look::Tracks { artists, .. } => track_line(item, artists, c.locale),
            Look::Playlist => playlist_line(session, item, c),
            Look::Schedule => schedule_line(session, item, scale, c.locale),
            _ => guide_line(item, c.locale),
        });
        let at = Spot { row: n, n: i };
        let episodes = section.look == Look::Episodes;
        let height = match section.look {
            Look::Episodes => EPISODE,
            Look::Schedule => PROGRAM,
            _ => LINE,
        };
        let id = ElementId::from((SharedString::from(section.row.id.clone()), i));
        // Where it was drawn, for a menu that is opened by a key.
        let (place, moves) = (Rc::new(Cell::new(Point::default())), list.may_move());
        let drawn = place.clone();
        let touch = |how: Touched| {
            cx.listener(move |this: &mut Self, _: &ClickEvent, window, cx| {
                cx.stop_propagation();
                this.touched_list(at, how, window, cx);
            })
        };
        let marks = h_flex()
            .flex_none()
            .gap_0p5()
            .when(can_mark_played(item), |d| {
                let on = marked(item, Mark::Played);
                d.child(mark_button("mark-played", Lucide::Check, tr(if on { "MarkUnplayed" } else { "MarkPlayed" }), on, p, touch(Touched::Played)))
            })
            .when(can_rate(item), |d| {
                let on = marked(item, Mark::Favorite);
                d.child(mark_button("mark-favorite", Lucide::Heart, tr(if on { "RemoveFromFavorites" } else { "AddToFavorites" }), on, p, touch(Touched::Favourite)))
            })
            .child(mark_button("row-more", Lucide::EllipsisVertical, tr("ButtonMore"), false, p, cx.listener(move |this, click: &ClickEvent, window, cx| {
                cx.stop_propagation();
                this.touched_list(at, Touched::Menu(click.position()), window, cx);
            })));
        let before = if episodes {
            Some(self.still(at, item, &line, p, cx).into_any_element())
        } else if section.look == Look::Schedule {
            let sign = line.picture.clone().map(|url| Source { client: session.client.clone(), url, width: 0 });
            Some(div().flex_none().w(px(56.)).h(px(40.)).child(picture(sign, None).fit(ObjectFit::Contain)).into_any_element())
        } else if moves {
            Some(self.grip(n, i, line.title.clone().into(), p, window, cx))
        } else {
            let wide = if section.look == Look::Guide { 80. } else { 32. };
            (!line.before.is_empty()).then(|| div().flex_none().w(px(wide)).text_sm().text_color(p.on_surface_variant).text_right().child(line.before.clone()).into_any_element())
        };
        div()
            .on_children_prepainted(move |bounds, _, _| {
                if let Some(first) = bounds.first() {
                    drawn.set(first.center());
                }
            })
            .id(id)
            .group("row")
            .aria_label(line.title.clone())
            .role(Role::ListItem)
            .flex()
            .flex_none()
            .items_center()
            .h(px(height))
            .w_full()
            .px(px(8.))
            .gap_4()
            .rounded(px(12.))
            .cursor_pointer()
            .focusable()
            .tab_stop(true)
            .border_2()
            .border_color(transparent_black())
            .focus_visible(|s| s.border_color(p.primary))
            .hover(|s| s.bg(p.hover()))
            .on_click(cx.listener(move |this, click: &ClickEvent, window, cx| this.touched_list(at, Touched::Open(click.modifiers()), window, cx)))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, press: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.touched_list(at, Touched::Menu(press.position), window, cx);
                }),
            )
            .on_action(cx.listener(move |this, _: &ShowContextMenu, window, cx| this.touched_list(at, Touched::Menu(place.get()), window, cx)))
            .children(before)
            .child(self.words(&line, episodes, p))
            .when(!line.after.is_empty(), |d| d.child(div().flex_none().text_sm().text_color(p.on_surface_variant).child(line.after.clone())))
            .child(marks)
            .test_support()
            .into_any_element()
    }

    fn words(&self, line: &Line, episode: bool, p: Palette) -> Div {
        let facts = line.facts.iter().map(|(fact, star)| {
            let star = star.then(|| Icon::new(Lucide::Star).with_size(px(12.)).text_color(p.primary));
            h_flex().gap_1().children(star).child(fact.clone())
        });
        v_flex()
            .flex_1()
            .min_w_0()
            .child(div().text_sm().line_height(px(20.)).font_weight(FontWeight::MEDIUM).truncate().child(line.title.clone()))
            .when(!line.subtitle.is_empty(), |d| d.child(div().text_xs().line_height(px(16.)).text_color(p.on_surface_variant).truncate().child(line.subtitle.clone())))
            .when(episode && !line.facts.is_empty(), |d| d.child(h_flex().gap_3().text_xs().line_height(px(18.)).text_color(p.on_surface_variant).overflow_hidden().children(facts)))
            .when(!line.overview.is_empty(), |d| d.child(div().pt_1().text_xs().line_height(px(18.)).text_color(p.on_surface_variant).line_clamp(2).child(line.overview.clone())))
    }

    /// The picture of an episode. A click on it plays.
    fn still(&self, at: Spot, item: &BaseItemDto, line: &Line, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let source = line.picture.clone().map(|url| Source { client: self.session.client.clone(), url, width: 0 });
        let done = item.user_data.as_ref().and_then(|data| data.played_percentage).map(|done| done as f32 / 100.).filter(|done| *done > 0. && *done < 1.);
        let play = can_play(item, chrono::Utc::now()).then(|| {
            let over = div().absolute().inset_0().rounded(px(12.)).bg(black().opacity(0.45)).invisible().group_hover("row", |s| s.visible());
            let round = div().size(px(40.)).flex().items_center().justify_center().rounded_full().bg(p.primary);
            over.flex().items_center().justify_center().child(round.child(Icon::new(Lucide::Play).with_size(px(18.)).text_color(p.on_primary)))
        });
        div()
            .id("play-line")
            .relative()
            .flex_none()
            .w(px(STILL.width))
            .h(px(STILL.height))
            .rounded(px(12.))
            .bg(p.surface_container_high)
            .child(div().absolute().inset_0().child(picture(source, line.picture_hash.clone()).corners(px(12.))))
            .children(done.map(|done| div().absolute().left_2().right_2().bottom_2().child(progress_on_picture(done, p))))
            .children(play)
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.touched_list(at, Touched::Play, window, cx);
            }))
            .test_support()
    }

    // ------------------------------------------------------------ the order of a playlist

    /// What an entry is held by: with the pointer, or Alt with the arrow keys.
    fn grip(&mut self, n: usize, i: usize, name: SharedString, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let focus = window.use_keyed_state(("grip-focus", i), cx, |_, cx| cx.focus_handle()).read(cx).clone();
        let own = self.lists.get(n).and_then(|list| list.section.row.items.get(i)).and_then(|item| item.playlist_item_id.clone());
        if self.follows.is_some() && self.follows == own {
            self.follows = None;
            focus.focus(window, cx);
        }
        let carried = name.clone();
        div()
            .id("grip")
            .key_context("Entry")
            .role(Role::Button)
            .aria_label(name.clone())
            .flex_none()
            .size(px(32.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .cursor_grab()
            .track_focus(&focus)
            .tab_stop(true)
            .hover(|s| s.bg(p.hover()))
            .focus_visible(|s| s.bg(p.secondary_container))
            .on_click(|_, _, cx| cx.stop_propagation())
            .on_action(cx.listener(move |this, _: &EntryUp, window, cx| this.put_entry(n, i, i.saturating_sub(1), window, cx)))
            .on_action(cx.listener(move |this, _: &EntryDown, window, cx| this.put_entry(n, i, i + 1, window, cx)))
            .on_drag(Entry { list: n, n: i, name }, move |_, _, _, cx| cx.new(|_| Carried(carried.clone(), p)))
            .child(Icon::new(Lucide::GripVertical).with_size(px(18.)).text_color(p.on_surface_variant))
            .test_support()
            .into_any_element()
    }

    /// The list `n` takes entries at another place.
    fn order(&self, n: usize, body: Div, p: Palette, cx: &mut Context<Self>) -> Div {
        let mark = self.drop_at.filter(|(list, _)| *list == n && cx.has_active_drag()).map(|(_, before)| {
            div().absolute().left_2().right_2().top(px(before as f32 * LINE - 1.)).h(px(2.)).rounded_full().bg(p.primary)
        });
        body.children(mark)
            .on_drag_move(cx.listener(move |this, moved: &DragMoveEvent<Entry>, _, cx| {
                if moved.drag(cx).list != n {
                    return;
                }
                let many = this.lists.get(n).map_or(0, |list| list.section.row.items.len());
                let down = f32::from(moved.event.position.y - moved.bounds.top()) / LINE;
                let to = Some((n, (down.round().max(0.) as usize).min(many)));
                if this.drop_at != to {
                    this.drop_at = to;
                    cx.notify();
                }
            }))
            .on_drop(cx.listener(move |this, entry: &Entry, window, cx| {
                log::debug!("{} was let go", entry.name.len());
                if let Some((_, before)) = this.drop_at.take().filter(|_| entry.list == n) {
                    // Without it, those after it stand one place higher.
                    this.put_entry(n, entry.n, if before > entry.n { before - 1 } else { before }, window, cx);
                }
                cx.notify();
            }))
    }

    fn put_entry(&mut self, n: usize, from: usize, to: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(items) = self.lists.get(n).filter(|list| list.may_move()).map(|list| list.section.row.items.clone()) else { return };
        let to = to.min(items.len() - 1);
        let Some(entry) = items.get(from).and_then(|item| item.playlist_item_id.clone()).filter(|_| from != to) else { return };
        self.follows = Some(entry.clone());
        let details = self.details.clone();
        let done = runtime::handle().spawn(async move { details.move_entry(&entry, to).await });
        window
            .spawn(cx, async move |cx| {
                if let Ok(Err(why)) = done.await {
                    _ = cx.update(|window, cx| window.push_notification(Notification::error(load_problem_text(why)), cx));
                }
            })
            .detach();
    }
}
