//! Where the sections of Home stand, in each way it can be laid out.

use std::ops::Range;

use essefin_engine::settings::home_screen::{HomeLayout, Shape};

/// A column narrower than this has everything under each other.
const TWO: f32 = 900.;
/// The column at the right, and what is free beside it.
pub const SIDE: f32 = 332.;
pub const BESIDE: f32 = 28.;
/// What is free around a tile, and in it.
pub const TILES: f32 = 16.;
pub const INSIDE: f32 = 20.;
/// The tile of the banner gets no wider.
const HERO: f32 = 640.;
/// So many sections stand beside that tile.
const BESIDE_HERO: usize = 2;

/// The sections, each by its place in the list, and how wide what is in them can be.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stand {
    /// Under each other. In two columns they are at the left, and under them nothing is.
    pub main: Vec<usize>,
    /// At the right, beside the sections of `main` or the tile of the banner.
    pub side: Vec<usize>,
    pub wide: f32,
    pub side_wide: f32,
}

/// `room`: how wide the column of the page is. `shapes`: how each section is shown. `banner`:
/// there is one.
pub fn stand(layout: HomeLayout, room: f32, shapes: &[Shape], banner: bool) -> Stand {
    let all = 0..shapes.len();
    let wide = room >= TWO;
    let is_list = |n: &usize| shapes[*n] == Shape::List;
    match layout {
        HomeLayout::TwoColumns if wide && all.clone().any(|n| is_list(&n)) => {
            let (side, main) = all.partition(is_list);
            Stand { main, side, wide: room - SIDE - BESIDE, side_wide: SIDE - 2. * INSIDE }
        }
        HomeLayout::Tiles => {
            let beside = if wide && banner { BESIDE_HERO.min(shapes.len()) } else { 0 };
            let at = |n: Range<usize>| n.collect();
            Stand { main: at(beside..shapes.len()), side: at(0..beside), wide: room - 2. * INSIDE, side_wide: room - TILES - hero(room) - 2. * INSIDE }
        }
        _ => Stand { main: all.collect(), side: Vec::new(), wide: room, side_wide: 0. },
    }
}

/// How wide the tile of the banner is beside others.
pub fn hero(room: f32) -> f32 {
    ((room - TILES) / 2.).min(HERO).floor()
}

/// How a section is shown after it was put into this column of the page; none: as it was.
pub fn shape_in(layout: HomeLayout, side: bool, shape: Shape) -> Option<Shape> {
    match (layout, side, shape) {
        (HomeLayout::TwoColumns, true, Shape::Row | Shape::Grid) => Some(Shape::List),
        (HomeLayout::TwoColumns, false, Shape::List) => Some(Shape::Row),
        _ => None,
    }
}

/// How many lines of a list stand beside each other.
pub fn columns(layout: HomeLayout, wide: f32) -> usize {
    let enough = if layout == HomeLayout::Compact { 640. } else { 1400. };
    if wide >= enough { 2 } else { 1 }
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use essefin_engine::settings::home_screen::HomeLayout::*;
    use essefin_engine::settings::home_screen::Shape::*;

    use super::{columns, hero, shape_in, stand};

    /// What stands in the one column and in the other.
    fn of(layout: super::HomeLayout, room: f32, shapes: &[super::Shape], banner: bool) -> (Vec<usize>, Vec<usize>) {
        let stand = stand(layout, room, shapes, banner);
        (stand.main, stand.side)
    }

    #[test]
    fn everything_stands_under_each_other() {
        for layout in [Banner, BigPicture, Compact] {
            assert_eq!(of(layout, 1320., &[Grid, List, Row], true), (vec![0, 1, 2], vec![]), "{layout:?}");
            assert_eq!(stand(layout, 1320., &[Row], true).wide, 1320.);
        }
        assert_eq!(of(Banner, 1320., &[], true), (vec![], vec![]));
    }

    /// The lists have a column of their own, if there are any and there is room for one.
    #[test]
    fn lists_stand_at_the_right_of_two_columns() {
        let shapes = [Grid, List, Row, List];
        assert_eq!(of(TwoColumns, 1116., &shapes, true), (vec![0, 2], vec![1, 3]));
        assert_eq!(of(TwoColumns, 899., &shapes, true), (vec![0, 1, 2, 3], vec![]));
        assert_eq!(of(TwoColumns, 1116., &[Grid, Row], true), (vec![0, 1], vec![]));
        let two = stand(TwoColumns, 1116., &shapes, false);
        assert_eq!((two.wide, two.side_wide), (756., 292.));
        assert_eq!(stand(TwoColumns, 1116., &[Row], false).wide, 1116.);
    }

    /// The first two stand beside the large tile.
    #[test]
    fn tiles_begin_beside_the_banner() {
        assert_eq!(of(Tiles, 1116., &[Grid, Row, Row, List], true), (vec![2, 3], vec![0, 1]));
        assert_eq!(of(Tiles, 1116., &[Grid], true), (vec![], vec![0]));
        assert_eq!(of(Tiles, 896., &[Grid, Row, Row], true), (vec![0, 1, 2], vec![]));
        assert_eq!(of(Tiles, 1116., &[Grid, Row, Row], false), (vec![0, 1, 2], vec![]));
        assert_eq!([hero(1116.), hero(2400.)], [550., 640.]);
        // Both tiles and what is free between them fill the column.
        let tiles = stand(Tiles, 2400., &[Row, Row], true);
        assert_eq!((tiles.wide, tiles.side_wide), (2360., 2400. - 640. - 16. - 40.));
    }

    /// In the other column of two a section is shown as what stands there.
    #[test]
    fn a_section_takes_the_shape_of_its_column() {
        assert_eq!([Row, Grid, List].map(|shape| shape_in(TwoColumns, true, shape)), [Some(List), Some(List), None]);
        assert_eq!([Row, Grid, List].map(|shape| shape_in(TwoColumns, false, shape)), [None, None, Some(Row)]);
        assert_eq!([Banner, Tiles, Compact].map(|layout| shape_in(layout, true, Row)), [None; 3]);
    }

    #[test]
    fn a_wide_list_has_two_columns() {
        assert_eq!([columns(Banner, 1320.), columns(Banner, 1600.), columns(Compact, 1116.), columns(Compact, 500.)], [1, 2, 2, 1]);
    }
}
