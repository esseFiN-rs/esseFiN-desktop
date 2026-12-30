//! Where the small window stands, and how large it is: Kurara's rules (PLY-268 to 272, 285 to 287).
//! All of it in the pixels of the interface, from the upper left of the part of the display that
//! panels leave free.

use gpui_kit::{Bounds, Pixels, point, px, size};
use serde_json::{Value, json};

/// How wide it is the first time.
const FIRST: f32 = 480.;
pub const LEAST: f32 = 240.;
/// How far it stands from the edges in a corner, and from where it goes into one.
const MARGIN: f32 = 16.;
const NEAR: f32 = 48.;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Width and height of what is free of the display.
pub type Area = (f32, f32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

/// What is remembered of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Saved {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub display: String,
}

impl Rect {
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn bounds(&self) -> Bounds<Pixels> {
        Bounds::new(point(px(self.x), px(self.y)), size(px(self.w), px(self.h)))
    }
}

impl Corner {
    pub const ALL: [Self; 4] = [Self::TopLeft, Self::TopRight, Self::BottomLeft, Self::BottomRight];

    pub fn left(self) -> bool {
        matches!(self, Self::TopLeft | Self::BottomLeft)
    }
    pub fn top(self) -> bool {
        matches!(self, Self::TopLeft | Self::TopRight)
    }
}

impl Saved {
    pub fn read(value: &Value) -> Option<Self> {
        let all = value.as_object()?;
        let number = |key: &str| all.get(key).and_then(Value::as_f64).unwrap_or_default() as f32;
        let display = all.get("display").and_then(Value::as_str).unwrap_or_default().to_owned();
        Some(Self { x: number("x"), y: number("y"), w: number("w"), display })
    }
    pub fn write(&self) -> Value {
        json!({ "x": self.x, "y": self.y, "w": self.w, "display": self.display })
    }
}

/// A picture's shape as the window can take it: a missing or senseless one is 16:9.
fn shape(width_by_height: f32) -> f32 {
    if width_by_height.is_finite() && width_by_height > 0. { width_by_height.clamp(0.4, 4.) } else { 16. / 9. }
}

fn height(w: f32, by: f32) -> f32 {
    (w / shape(by)).round()
}

/// At least 240 wide, at most half of the display in both directions.
fn fitting(w: f32, by: f32, area: Area) -> f32 {
    let most = (area.0 / 2.).min(area.1 / 2. * shape(by)).floor();
    w.round().clamp(LEAST, most.max(LEAST))
}

fn cornered(w: f32, h: f32, corner: Corner, area: Area) -> Rect {
    let x = if corner.left() { MARGIN } else { area.0 - MARGIN - w };
    let y = if corner.top() { MARGIN } else { area.1 - MARGIN - h };
    Rect { x, y, w, h }
}

/// All of it on the display; its upper left, when it is larger.
fn pulled_in(r: Rect, area: Area) -> Rect {
    Rect { x: r.x.min(area.0 - r.w).max(0.), y: r.y.min(area.1 - r.h).max(0.), ..r }
}

/// The first time: the bottom right corner.
pub fn first(area: Area, by: f32) -> Rect {
    let w = fitting(FIRST, by, area);
    cornered(w, height(w, by), Corner::BottomRight, area)
}

/// Where it stood last time. `there`: on this display; else it is in the corner, as wide as it was.
pub fn restored(saved: &Saved, there: bool, area: Area, by: f32) -> Rect {
    if !(saved.w.is_finite() && saved.w > 0.) {
        return first(area, by);
    }
    let w = fitting(saved.w, by, area);
    let h = height(w, by);
    if !there {
        return cornered(w, h, Corner::BottomRight, area);
    }
    released(Rect { x: saved.x, y: saved.y, w, h }, area)
}

pub fn dragged(start: Rect, by: (f32, f32)) -> Rect {
    Rect { x: start.x + by.0, y: start.y + by.1, ..start }
}

/// This corner follows the pointer, the opposite one stays, and so does the shape.
pub fn resized(start: Rect, corner: Corner, moved: (f32, f32), by: f32, area: Area) -> Rect {
    let wide = start.w + if corner.left() { -moved.0 } else { moved.0 };
    let high = start.h + if corner.top() { -moved.1 } else { moved.1 };
    let w = fitting(wide.max(high * shape(by)), by, area);
    let h = height(w, by);
    let x = if corner.left() { start.right() - w } else { start.x };
    let y = if corner.top() { start.bottom() - h } else { start.y };
    Rect { x, y, w, h }
}

/// The corner it stands in, as [`released`] puts it there.
fn standing_in(r: Rect, area: Area) -> Option<Corner> {
    Corner::ALL.into_iter().find(|c| {
        let at = cornered(r.w, r.h, *c, area);
        (at.x - r.x).abs() <= 1. && (at.y - r.y).abs() <= 1.
    })
}

/// Another width or another shape: in a corner it stays there. Where it stands free it keeps its
/// middle for a new width, and its upper left for a new shape.
pub fn sized(r: Rect, w: f32, by: f32, area: Area) -> Rect {
    let w = fitting(w, by, area);
    let h = height(w, by);
    if let Some(corner) = standing_in(r, area) {
        return cornered(w, h, corner, area);
    }
    let free = if w == r.w { Rect { h, ..r } } else { Rect { x: r.x + ((r.w - w) / 2.).trunc(), y: r.y + ((r.h - h) / 2.).trunc(), w, h } };
    pulled_in(free, area)
}

/// Let go: all of it on the display, and in a corner if one is near.
pub fn released(r: Rect, area: Area) -> Rect {
    let r = pulled_in(r, area);
    let away = |c: Corner| {
        let x = if c.left() { r.x } else { area.0 - r.right() };
        let y = if c.top() { r.y } else { area.1 - r.bottom() };
        x.abs().max(y.abs())
    };
    let near = Corner::ALL.into_iter().min_by(|a, b| away(*a).total_cmp(&away(*b))).filter(|c| away(*c) <= NEAR);
    near.map_or(r, |c| cornered(r.w, r.h, c, area))
}

/// The free part of the display changed.
pub fn again(r: Rect, before: Area, by: f32, now: Area) -> Rect {
    let w = fitting(r.w, by, now);
    match standing_in(r, before) {
        Some(corner) => cornered(w, height(w, by), corner, now),
        None => sized(r, w, by, now),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDE: f32 = 16. / 9.;
    const AREA: Area = (1920., 1040.);

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    #[test]
    fn it_opens_at_the_bottom_right() {
        assert_eq!(first(AREA, WIDE), rect(1424., 754., 480., 270.));
        // An upright video is at most half as high as the display.
        assert_eq!(first(AREA, 9. / 16.), rect(1612., 505., 292., 519.));
        for bad in [0., -1., f32::NAN, f32::INFINITY] {
            assert_eq!(first(AREA, bad), first(AREA, WIDE));
        }
        // A display where nothing fits: the smallest size, never a crash.
        assert_eq!(first((300., 200.), WIDE).w, 240.);
    }

    #[test]
    fn it_is_at_least_240_wide_and_at_most_half_the_display() {
        let r = rect(700., 400., 480., 270.);
        assert_eq!(sized(r, 100., WIDE, AREA).w, 240.);
        assert_eq!(sized(r, 9000., WIDE, AREA).w, 924.);
        assert_eq!(sized(r, 9000., 2.4, AREA).w, 960.);
    }

    #[test]
    fn it_goes_into_a_corner_that_is_near() {
        let (w, h) = (480., 270.);
        for (corner, x, y, sx, sy) in [
            (Corner::TopLeft, 16., 16., 1., 1.),
            (Corner::TopRight, 1424., 16., -1., 1.),
            (Corner::BottomLeft, 16., 754., 1., -1.),
            (Corner::BottomRight, 1424., 754., -1., -1.),
        ] {
            let at = rect(x, y, w, h);
            // 48 px from both edges is still near.
            assert_eq!(released(rect(x + sx * 32., y + sy * 32., w, h), AREA), at, "{corner:?}");
            let free = rect(x + sx * 33., y + sy * 32., w, h);
            assert_eq!(released(free, AREA), free, "{corner:?}");
            // Pushed over the edge: back on the display.
            assert_eq!(released(rect(x - sx * 300., y - sy * 200., w, h), AREA), at, "{corner:?}");
        }
        assert_eq!(released(rect(1700., 400., w, h), AREA), rect(1440., 400., w, h));
    }

    #[test]
    fn sizing_keeps_the_shape_and_the_opposite_corner() {
        let r = rect(700., 400., 480., 270.);
        assert_eq!(dragged(r, (-20., 30.)), rect(680., 430., 480., 270.));
        for (corner, by) in [(Corner::TopLeft, (-80., 0.)), (Corner::TopRight, (80., 0.)), (Corner::BottomLeft, (0., 45.)), (Corner::BottomRight, (80., 45.))] {
            let n = resized(r, corner, by, WIDE, AREA);
            assert_eq!((n.w, n.h), (560., 315.), "{corner:?}");
            let left = matches!(corner, Corner::TopLeft | Corner::BottomLeft);
            let top = matches!(corner, Corner::TopLeft | Corner::TopRight);
            assert_eq!(if left { n.right() } else { n.x }, if left { r.right() } else { r.x }, "{corner:?}");
            assert_eq!(if top { n.bottom() } else { n.y }, if top { r.bottom() } else { r.y }, "{corner:?}");
        }
        assert_eq!(resized(r, Corner::BottomRight, (-900., -900.), WIDE, AREA).w, 240.);
    }

    #[test]
    fn another_size_or_shape_leaves_it_where_it_stands() {
        // In a corner: there.
        let r = sized(first(AREA, WIDE), 400., WIDE, AREA);
        assert_eq!((r.right(), r.bottom(), r.w, r.h), (1904., 1024., 400., 225.));
        // Free: its middle stays, and for another shape its upper left.
        let r = rect(700., 400., 480., 270.);
        assert_eq!(sized(r, 400., WIDE, AREA), rect(740., 422., 400., 225.));
        assert_eq!(sized(r, 480., 2., AREA), rect(700., 400., 480., 240.));
    }

    #[test]
    fn it_comes_back_where_it_stood() {
        let saved = Saved { x: 100., y: 200., w: 400., display: "one".into() };
        assert_eq!(restored(&saved, true, AREA, WIDE), rect(100., 200., 400., 225.));
        // On another display: in the corner, as wide as it was.
        assert_eq!(restored(&saved, false, AREA, WIDE), rect(1504., 799., 400., 225.));
        assert_eq!(restored(&Saved { w: f32::NAN, ..saved.clone() }, true, AREA, WIDE), first(AREA, WIDE));
        assert_eq!(restored(&Saved { x: 9000., ..saved.clone() }, true, AREA, WIDE), rect(1520., 200., 400., 225.));
        assert_eq!(Saved::read(&saved.write()), Some(saved));
        assert_eq!(Saved::read(&json!(null)), None);
        assert_eq!(Saved::read(&json!({ "x": "a", "w": 300 })), Some(Saved { w: 300., ..Default::default() }));
    }

    #[test]
    fn a_display_that_changes_takes_it_along() {
        assert_eq!(again(first(AREA, WIDE), AREA, WIDE, (1280., 700.)), first((1280., 700.), WIDE));
        assert_eq!(again(rect(700., 400., 480., 270.), AREA, WIDE, (1000., 600.)), rect(520., 330., 480., 270.));
    }
}
