//! One section of Home: as cards that scroll sideways, as cards in lines, as a list, or the libraries as
//! tiles.

use std::cell::Cell;
use std::rc::Rc;

use essefin_engine::api::models::BaseItemDto;
use essefin_engine::jellyfin::cards::CardModel;
use essefin_engine::rules::play::duration;
use gpui_kit::base::A11yDisabledExt as _;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::menu::ShowContextMenu;
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::{How, HomePage, LINES, Row, TILE, tiles_in_a_row};
use crate::look::cards::{BETWEEN, Cards as _, Spot, Touched, progress_on_picture};
use crate::look::grid::grid;
use crate::look::icons::icon_for;
use crate::look::material::{DISPLAY_FONT, Palette};
use crate::look::pictures::{Source, picture};
use crate::look::rows::keys_of;
use crate::look::shelves::{Shelves as _, row_title, shelf};
use crate::look::walk::Part;
use crate::words::tr;

/// The picture of a line lies at most in this, and how high the line is.
pub(super) const FACE: Size<f32> = Size { width: 80., height: 48. };
const LINE: f32 = 57.;

/// How wide such a picture is, by its shape.
fn face(aspect: f32) -> Size<f32> {
    let width = (FACE.height * aspect.max(0.1)).min(FACE.width);
    size(width.round(), (width / aspect.max(0.1)).round())
}

/// Which lines stand beside each other.
fn lined_up(many: usize, columns: usize) -> impl Iterator<Item = std::ops::Range<usize>> {
    (0..many.div_ceil(columns.max(1))).map(move |line| line * columns..(line * columns + columns).min(many))
}

impl HomePage {
    /// How many of its lines are shown, and whether there are more than somebody may want to see.
    fn lines(&self, row: &Row) -> (usize, bool) {
        let (How::List(columns), many) = (&row.how, row.shelf.cards.len()) else { return (0, false) };
        let few = LINES * columns;
        // (One that would be hidden takes no more room than the button.)
        let long = many > few + columns;
        (if long && !self.unfolded.contains(&row.shelf.id) { few } else { many }, long)
    }

    /// For the arrow keys.
    pub(super) fn part_of<'a>(&self, row: &'a Row) -> Part<'a> {
        let (many, from) = (row.shelf.cards.len(), row.place.get());
        match &row.how {
            How::Shelf => row.shelf.part(),
            How::Grid(grid) => grid.part(),
            How::Tiles => {
                let (columns, wide) = tiles_in_a_row(row.wide);
                Part { many, columns, from, card: size(px(wide), px(TILE.height)), ..Default::default() }
            }
            // (A single column says nothing about where in a row somebody is.)
            How::List(1) => Part { many: self.lines(row).0, columns: 1, from, card: size(px(0.), px(LINE)), ..Default::default() },
            How::List(columns) => {
                let wide = (row.wide + BETWEEN) / *columns as f32 - BETWEEN;
                Part { many: self.lines(row).0, columns: *columns, from, card: size(px(wide), px(LINE)), ..Default::default() }
            }
        }
    }

    pub(super) fn section(&self, n: usize, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let row = self.rows.get(n)?;
        match &row.how {
            How::Shelf => shelf(self, n, cx),
            How::Tiles => Some(self.tiles(n, p, window, cx)),
            How::Grid(_) => {
                let cards = grid(self, n, cx)?;
                Some(v_flex().id(row.shelf.id.clone()).w_full().min_w_0().gap_2().child(self.head(n, cx)).child(cards).into_any_element())
            }
            How::List(columns) => Some(self.list(n, *columns, p, window, cx)),
        }
    }

    /// The title of a section, and the way to all of it.
    fn head(&self, n: usize, cx: &mut Context<Self>) -> Div {
        let shelf = &self.rows[n].shelf;
        let all = (shelf.link.is_some() || shelf.more).then(|| {
            Button::new(("see-all", n)).ghost().rounded(ButtonRounded::Size(px(20.))).label(tr("SeeAll")).on_click(cx.listener(move |this, _, window, cx| this.all_of(n, window, cx)))
        });
        h_flex().h(px(36.)).justify_between().items_center().child(row_title(shelf.title.clone()).truncate()).children(all)
    }

    /// Something that stands for an item, without anything in it yet: what the pointer and the keys do
    /// with it, and its keys. The first thing in it is its picture.
    fn live(&self, id: ElementId, spot: Spot, name: SharedString, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> (Stateful<Div>, FocusHandle) {
        let (keys, _) = keys_of(&(self.rows[spot.row].shelf.id.clone(), spot.n).into(), window, cx);
        self.walk.arrives(spot, &keys, window, cx);
        // Where it was drawn, for a menu that is opened by a key.
        let place = Rc::new(Cell::new(Point::default()));
        let drawn = place.clone();
        let live = h_flex()
            .on_children_prepainted(move |bounds, _, _| {
                if let Some(picture) = bounds.first() {
                    drawn.set(picture.center());
                }
            })
            .id(id)
            .role(Role::ListItem)
            .aria_label(name)
            .flex_none()
            .gap_3()
            .items_center()
            .rounded(px(12.))
            .cursor_pointer()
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
            .on_action(cx.listener(move |this, _: &ShowContextMenu, window, cx| this.touched(spot, Touched::Menu(place.get()), window, cx)));
        (live, keys)
    }

    fn source(&self, card: &CardModel) -> Option<Source> {
        card.image_url.clone().map(|url| Source { client: self.session.client.clone(), url, width: 0 })
    }

    /// A picture with its sign behind it, until it is there.
    fn face(&self, card: &CardModel, size: Size<f32>, corner: Pixels, p: Palette) -> Div {
        div()
            .relative()
            .flex_none()
            .w(px(size.width))
            .h(px(size.height))
            .flex()
            .items_center()
            .justify_center()
            .rounded(corner)
            .bg(p.surface_container_high)
            .child(Icon::new(icon_for(&card.icon)).with_size(px(22.)).text_color(p.on_surface_variant))
            .child(div().absolute().inset_0().child(picture(self.source(card), card.blurhash.clone()).corners(corner)))
    }

    /// The libraries: a picture and a name each, in rows.
    fn tiles(&self, n: usize, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Row { shelf, place, wide, .. } = &self.rows[n];
        let (in_a_row, wide) = tiles_in_a_row(*wide);
        let first = place.clone();
        let mut tile = |(at, card): (usize, &CardModel)| {
            let name = card.lines.first().filter(|l| !l.is_empty()).unwrap_or(&card.fallback_text).clone();
            let (tile, keys) = self.live(("tile", at).into(), Spot { row: n, n: at }, name.clone().into(), p, window, cx);
            tile.w(px(wide))
                .h(px(TILE.height))
                .pr_3()
                .bg(if self.stand.side.is_empty() { p.surface_container_low } else { p.surface_container })
                .hover(|s| s.bg(p.surface_container_high))
                .child(self.face(card, size((TILE.height * 16. / 9.).round(), TILE.height), px(12.), p))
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

    /// Under each other: a small picture, what it is, and how long.
    fn list(&self, n: usize, columns: usize, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let row = &self.rows[n];
        let (many, long) = self.lines(row);
        let first = row.place.clone();
        let mut lines = v_flex().on_children_prepainted(move |lines, _, _| first.set(lines.first().map_or(Point::default(), |line| line.origin))).gap(px(BETWEEN));
        for range in lined_up(many, columns) {
            // (A last line that is alone is no wider than the others.)
            let none = (range.len()..columns).map(|_| div().flex_1());
            let here: Vec<_> = range.map(|at| div().flex_1().min_w_0().child(self.line(n, at, p, window, cx))).collect();
            lines = lines.child(h_flex().w_full().gap(px(BETWEEN)).children(here).children(none));
        }
        let (id, open) = (row.shelf.id.clone(), self.unfolded.contains(&row.shelf.id));
        let more = long.then(|| {
            let id = id.clone();
            let button = Button::new(("unfold", n)).ghost().rounded(ButtonRounded::Size(px(20.))).label(tr(if open { "ShowLess" } else { "ShowMore" }));
            h_flex().child(button.on_click(cx.listener(move |this, _, _, cx| {
                if !this.unfolded.remove(&id) {
                    this.unfolded.insert(id.clone());
                }
                cx.notify();
            })))
        });
        v_flex().id(id).w_full().min_w_0().gap_2().child(self.head(n, cx)).child(lines).children(more).into_any_element()
    }

    fn line(&self, n: usize, at: usize, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let card = &self.rows[n].shelf.cards[at];
        let mut words = card.lines.iter().filter(|l| !l.is_empty()).cloned();
        let title = words.next().unwrap_or_else(|| card.fallback_text.clone());
        let more = words.collect::<Vec<_>>().join(" · ");
        let name = if more.is_empty() { title.clone() } else { format!("{title}, {more}") };
        let long = self.item(Spot { row: n, n: at }).and_then(length);
        let face = self.face(card, face(card.aspect), px(8.), p).when(card.progress >= 0., |d| {
            d.child(div().absolute().left(px(5.)).right(px(5.)).bottom(px(5.)).child(progress_on_picture(card.progress, p)))
        });
        let (line, keys) = self.live((self.rows[n].shelf.id.clone(), at).into(), Spot { row: n, n: at }, name.into(), p, window, cx);
        line.w_full()
            .h(px(LINE))
            .hover(|s| s.bg(p.hover()))
            .child(face)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_sm().font_family(DISPLAY_FONT).font_weight(FontWeight::MEDIUM).truncate().child(title))
                    .when(!more.is_empty(), |d| d.child(div().text_xs().text_color(p.on_surface_variant).truncate().child(more))),
            )
            .children(long.map(|long| div().flex_none().pr_1().text_xs().text_color(p.on_surface_variant).child(long)))
            .test_support()
            .track_focus(&keys)
            .a11y_disabled(false)
    }
}

/// How long it plays, if it plays.
fn length(item: &BaseItemDto) -> Option<String> {
    item.run_time_ticks.filter(|ticks| *ticks > 0).map(duration)
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use gpui_kit::size;

    use super::{face, lined_up};

    /// Lying, square and standing ones are all as high as they can be, and none is wider than the lying
    /// one.
    #[test]
    fn the_picture_of_a_line_keeps_its_shape() {
        assert_eq!([face(16. / 9.), face(1.), face(2. / 3.)], [size(80., 45.), size(48., 48.), size(32., 48.)]);
        assert_eq!(face(5.4).width, 80.);
    }

    #[test]
    fn two_columns_of_a_list_are_read_line_by_line() {
        assert_eq!(lined_up(5, 2).collect::<Vec<_>>(), [0..2, 2..4, 4..5]);
        assert_eq!(lined_up(2, 1).collect::<Vec<_>>(), [0..1, 1..2]);
        assert_eq!(lined_up(0, 2).count(), 0);
    }
}
