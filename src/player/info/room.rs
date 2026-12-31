//! Where the playback info lies, and what is left beside it for everything else (PLY-011, 028, 029,
//! 150, 160, 325, 347, 348).

use super::super::fit::Fit;

/// Between it and what stands beside it, and between it and the controls.
const BESIDE: f32 = 16.;
const ABOVE: f32 = 12.;
/// Under this width the large one goes from edge to edge.
const NARROW: f32 = 900.;

/// Its place in the window.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    pub large: bool,
    pub left: f32,
    pub top: f32,
    pub width: f32,
    /// The small card is no higher, the large panel just that high.
    pub height: f32,
}

/// What decides about it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Wish {
    pub open: bool,
    pub large: bool,
    /// The tracks are open, or something else that wants the place of the large one.
    pub gives_way: bool,
    /// How wide the thing is that is offered at the right. 0: there is none.
    pub offer: f32,
    /// How high the small card was when it was drawn last.
    pub card: f32,
    /// How wide the drawer at the right is, and how high the sheet at the foot. 0: there is none.
    pub list: f32,
    pub sheet: f32,
}

/// How large its texts and rows are, beside the controls with this scale.
pub fn scale(s: f32) -> f32 {
    (s * 0.92).clamp(1., 1.25)
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Room {
    pub info: Option<Place>,
    /// How wide the large one is, there or not.
    pub wide: f32,
    /// Where a sign stands that belongs in the middle.
    pub middle: f32,
    /// How much of the left and of the right edge it covers, at half the height.
    pub taken: (f32, f32),
    /// Where the tracks may begin at the left. 0: nothing is there.
    pub left: f32,
    /// Where at the right the offers end.
    pub right: f32,
    /// The drawer and the sheet, as in the [`Wish`].
    pub list: f32,
    pub sheet: f32,
}

impl Room {
    pub fn new(fit: &Fit, wish: Wish) -> Self {
        let Fit { width, height, s, .. } = *fit;
        let (edge, roomy) = (fit.edge(), width >= NARROW);
        let wide = if roomy { (width * 0.34).clamp(420., 560.) } else { width - 2. * edge };
        let from = width - wide - edge;
        let fits = wish.offer == 0. || roomy && from - wish.offer - BESIDE >= edge;
        let top = 76. * s;
        let info = wish.open.then(|| {
            let (large, height) = (wish.large && !wish.gives_way && fits, fit.controls_top() - ABOVE - top);
            if large {
                Place { large, left: from, top, width: wide, height: height.max(160.) }
            } else {
                Place { large, left: edge, top, width: (width - 2. * edge).min(440. * scale(s)), height: height.max(120.) }
            }
        });
        let end = width - wish.list;
        let right = if wish.list > 0. { (width - fit.gutter).min(end - edge) } else { width - fit.gutter };
        let free = Self { info, wide, middle: end / 2., taken: (0., wish.list), left: 0., right, list: wish.list, sheet: wish.sheet };
        match info {
            Some(p) if p.large && roomy => {
                Self { middle: (edge + p.left) / 2., taken: (0., wide + edge), right: free.right.min(p.left - BESIDE), ..free }
            }
            Some(p) if !p.large => {
                let left = edge + p.width + BESIDE;
                let middle = if end - left >= 300. { (left + end) / 2. } else { free.middle };
                // Does it reach down to where a skip shows, and is there room beside it?
                let covers = top + wish.card + 8. > (height - wish.sheet) / 2. - 80. * s && end - p.width - edge >= 320.;
                Self { middle, taken: (if covers { p.width + edge } else { 0. }, wish.list), left, ..free }
            }
            _ => free,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SMALL: Wish = Wish { open: true, large: false, gives_way: false, offer: 0., card: 250., list: 0., sheet: 0. };
    const LARGE: Wish = Wish { large: true, ..SMALL };

    fn round(v: f32) -> f32 {
        (v * 10.).round() / 10.
    }
    fn place(fit: &Fit, wish: Wish) -> (bool, [f32; 4]) {
        let p = Room::new(fit, wish).info.expect("it is open");
        (p.large, [p.left, p.top, p.width, p.height].map(round))
    }
    /// Middle, left and right edge, and where offers end.
    fn beside(fit: &Fit, wish: Wish) -> [f32; 4] {
        let r = Room::new(fit, wish);
        [r.middle, r.taken.0, r.taken.1, r.right].map(round)
    }

    #[test]
    fn closed_it_takes_nothing() {
        let fit = Fit::new(1280., 720.);
        let room = Room::new(&fit, Wish::default());
        assert_eq!((room.info, room.left), (None, 0.));
        assert_eq!(beside(&fit, Wish::default()), [640., 0., 0., 1256.]);
    }

    #[test]
    fn the_card_stands_at_the_left() {
        assert_eq!(place(&Fit::new(1280., 720.), SMALL), (false, [24., 76., 440., 558.]));
        // It grows with the window, a little less than the controls.
        let (_, [left, top, width, _]) = place(&Fit::new(2560., 1440.), SMALL);
        assert_eq!((left, top, width), (24., 121.6, 550.));
        assert_eq!(place(&Fit::new(400., 700.), SMALL).1[..3], [16., 76., 368.]);
        // However low the window is, there is something of it.
        assert_eq!(place(&Fit::new(640., 200.), SMALL).1[3], 120.);
    }

    #[test]
    fn the_large_one_stands_at_the_right() {
        assert_eq!(place(&Fit::new(1280., 720.), LARGE), (true, [820.8, 76., 435.2, 558.]));
        assert_eq!(place(&Fit::new(1000., 700.), LARGE).1[2], 420.);
        assert_eq!(place(&Fit::new(2560., 1440.), LARGE).1[2], 560.);
        // From edge to edge.
        assert_eq!(place(&Fit::new(800., 600.), LARGE).1[..3], [16., 76., 768.]);
        assert_eq!(place(&Fit::new(640., 200.), LARGE).1[3], 160.);
    }

    /// Material's panel begins further in; this does not.
    #[test]
    fn it_keeps_to_the_edge_of_the_window_in_material() {
        let fit = Fit::with_panel(1280., 720.);
        assert_eq!(place(&fit, SMALL), (false, [24., 76., 440., fit.controls_top() - 12. - 76.]));
        assert_eq!(place(&fit, LARGE).1[0], 820.8);
        // Offers end with the panel, or beside the large one.
        assert_eq!(beside(&fit, SMALL)[3], 1200.);
        assert_eq!(beside(&fit, LARGE)[3], 804.8);
    }

    #[test]
    fn the_large_one_is_small_while_something_needs_the_place() {
        let fit = Fit::new(1280., 720.);
        assert!(!place(&fit, Wish { gives_way: true, ..LARGE }).0);
        // Beside it is room for 780 pixels.
        assert!(place(&fit, Wish { offer: 440., ..LARGE }).0);
        assert!(!place(&fit, Wish { offer: 781., ..LARGE }).0);
        // Under 900 there is no beside.
        assert!(!place(&Fit::new(890., 600.), Wish { offer: 100., ..LARGE }).0);
        assert!(place(&Fit::new(890., 600.), LARGE).0);
    }

    /// What is left ends where the drawer begins.
    #[test]
    fn the_drawer_takes_from_the_right() {
        let fit = Fit::new(1280., 720.);
        let list = Wish { list: 384., ..Wish::default() };
        assert_eq!(beside(&fit, list), [448., 0., 384., 872.]);
        assert_eq!(beside(&fit, Wish { list: 384., ..SMALL }), [688., 464., 384., 872.]);
        // Material's offers end with its panel, unless the drawer begins before that.
        assert_eq!(beside(&Fit::with_panel(1280., 720.), list)[3], 872.);
        assert_eq!(beside(&Fit::with_panel(2560., 1440.), Wish { list: 100., ..list })[3], 2176.);
        // A sheet takes nothing from the sides.
        assert_eq!(beside(&Fit::new(690., 500.), Wish { sheet: 300., ..Wish::default() }), [345., 0., 0., 674.]);
    }

    #[test]
    fn the_rest_moves_to_the_middle_of_what_is_left() {
        let fit = Fit::new(1280., 720.);
        assert_eq!(beside(&fit, SMALL), [880., 464., 0., 1256.]);
        assert_eq!(beside(&fit, LARGE), [422.4, 0., 459.2, 804.8]);
        // A card that ends far above the middle covers nothing there.
        assert_eq!(beside(&fit, Wish { card: 190., ..SMALL })[1], 0.);
        assert_eq!(Room::new(&fit, SMALL).left, 480.);
        // Beside it is not enough.
        assert_eq!(beside(&Fit::new(700., 600.), SMALL)[..2], [350., 0.]);
        assert_eq!(beside(&Fit::new(800., 600.), LARGE)[0], 400.);
    }
}
