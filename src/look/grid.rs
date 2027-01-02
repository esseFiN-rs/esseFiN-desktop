//! Cards in lines under each other, inside a page that scrolls. Only those in view are built.

use std::cell::Cell;
use std::rc::Rc;

use essefin_engine::jellyfin::cards::CardModel;
use essefin_engine::settings::app::PictureSize;
use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::cards::{self, BETWEEN, Card, Dress, Pick, RIM, Spot};
use super::long::long;
use super::material::Material as _;
use super::shelves::Shelves;
use super::walk::Part;

pub struct Grid {
    pub id: SharedString,
    pub cards: Vec<CardModel>,
    columns: usize,
    picture: Size<f32>,
    heights: Rc<Vec<Pixels>>,
    /// Where it was drawn last.
    place: Rc<Cell<Point<Pixels>>>,
}

/// How many go in a line, and how large the picture of each is.
fn measure(width: f32, aspect: f32, pictures: PictureSize, narrow: bool) -> (usize, Size<f32>) {
    let fill = if narrow { cards::narrow_grid } else { cards::grid };
    let (columns, card) = fill(width + 2. * RIM, aspect, pictures);
    (columns, cards::picture_of(card, aspect))
}

/// How wide the pictures of a grid will be, to ask the server for them.
pub fn picture_width(width: f32, aspect: f32, pictures: PictureSize) -> f32 {
    measure(width, aspect, pictures, false).1.width
}

/// The same with small cards.
pub fn narrow_width(width: f32, aspect: f32, pictures: PictureSize) -> f32 {
    measure(width, aspect, pictures, true).1.width
}

impl Grid {
    /// `width`: what there is from the first picture to the last one.
    pub fn new(id: impl Into<SharedString>, cards: Vec<CardModel>, width: f32, pictures: PictureSize) -> Self {
        Self::of(id, cards, width, pictures, false)
    }

    /// The same with small cards, if `narrow`.
    pub fn of(id: impl Into<SharedString>, cards: Vec<CardModel>, width: f32, pictures: PictureSize, narrow: bool) -> Self {
        let aspect = cards.first().map_or(1., |card| card.aspect);
        let (columns, picture) = measure(width, aspect, pictures, narrow);
        let high = cards::size_of(picture, cards::lines_of(&cards)).height + BETWEEN;
        let heights = Rc::new(vec![px(high); cards.len().div_ceil(columns)]);
        Self { id: id.into(), cards, columns, picture, heights, place: Rc::default() }
    }

    /// For the arrow keys.
    pub fn part(&self) -> Part<'_> {
        let high = self.heights.first().map_or(px(0.), |high| *high - px(BETWEEN));
        Part { many: self.cards.len(), columns: self.columns, from: self.place.get(), card: size(px(self.picture.width + 2. * RIM), high), ..Default::default() }
    }
}

/// A page with such cards.
pub trait Grids: Shelves {
    fn grid(&self, n: usize) -> Option<&Grid>;
}

/// Grid `n` of the page.
pub fn grid<T: Grids>(page: &T, n: usize, cx: &mut Context<T>) -> Option<Div> {
    let entity = cx.entity();
    let grid = page.grid(n)?;
    let place = grid.place.clone();
    let lines = long(grid.heights.clone(), move |range, window, cx| entity.update(cx, |page, cx| range.map(|row| line(page, n, row, window, cx)).collect()));
    // The first picture lines up with the title.
    Some(div().on_children_prepainted(move |lines, _, _| place.set(lines[0].origin)).mx(px(-RIM)).child(lines))
}

fn line<T: Grids>(page: &T, n: usize, row: usize, window: &mut Window, cx: &mut Context<T>) -> AnyElement {
    let (p, line) = (cx.m3(), h_flex().items_start().gap(px(BETWEEN)));
    let Some(grid) = page.grid(n) else { return line.into_any_element() };
    let first = row * grid.columns;
    let card = |at: usize| {
        let id = ElementId::from((grid.id.clone(), at));
        let card = Card { id, at: Spot { row: n, n: at }, model: &grid.cards[at], picture: grid.picture, pick: Pick::Never, boxed: false, dress: Dress::Item, client: page.client(), walk: page.walk() };
        card.draw(p, window, cx).into_any_element()
    };
    line.children((first..(first + grid.columns).min(grid.cards.len())).map(card)).into_any_element()
}
