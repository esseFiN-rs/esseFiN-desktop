//! The bars that are held and moved along: the place in the film, the volume, and how far the
//! subtitles are moved.

use gpui_kit::prelude::*;
use gpui_kit::*;

use super::controls::Controls;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rail {
    Seek,
    Volume,
    Shift,
}

/// Over a whole bar: tells where on it the pointer is, and once pressed keeps hold of it wherever
/// the pointer goes, until it is let go. `inset`: before the bar begins and after it ends.
pub fn grip(rail: Rail, inset: f32, page: &Entity<Controls>) -> impl IntoElement + use<> {
    let page = page.downgrade();
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds, hitbox, window, _| {
            window.set_cursor_style(CursorStyle::PointingHand, &hitbox);
            let part = move |at: Point<Pixels>| {
                let (from, width) = (bounds.left() + px(inset), bounds.size.width - px(2. * inset));
                ((at.x - from) / width.max(px(1.))).clamp(0., 1.)
            };
            let (over, this) = (hitbox.clone(), page.clone());
            window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble && e.button == MouseButton::Left && over.is_hovered(window) {
                    window.prevent_default();
                    _ = this.update(cx, |this, cx| this.grab(rail, part(e.position), cx));
                }
            });
            let (over, this) = (hitbox, page.clone());
            window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble {
                    let over = over.is_hovered(window);
                    _ = this.update(cx, |this, cx| this.slide(rail, part(e.position), over, cx));
                }
            });
            let this = page;
            window.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
                // Before anything else can keep it from here: a bar that is not let go follows for ever.
                if phase == DispatchPhase::Capture && e.button == MouseButton::Left {
                    _ = this.update(cx, |this, cx| this.let_go(rail, part(e.position), bounds.contains(&e.position), cx));
                }
            });
        },
    )
    .absolute()
    .size_full()
}

/// A part of a bar from `from` to `to`, round where the bar ends.
pub fn piece(bar: Bounds<Pixels>, from: f32, to: f32, colour: Hsla) -> Option<PaintQuad> {
    let (from, to) = (from.clamp(0., 1.), to.clamp(0., 1.));
    let round = bar.size.height / 2.;
    let end = |at_end: bool| if at_end { round } else { px(0.) };
    let (left, right) = (end(from <= 0.), end(to >= 1.));
    (to > from).then(|| {
        let bounds = Bounds::from_corners(
            point(bar.left() + bar.size.width * from, bar.top()),
            point(bar.left() + bar.size.width * to, bar.bottom()),
        );
        let corners = Corners { top_left: left, bottom_left: left, top_right: right, bottom_right: right };
        fill(bounds, colour).corner_radii(corners)
    })
}

/// A gap in a bar, two pixels wide. None close to the ends, where it would look like a flaw.
pub fn gap(bar: Bounds<Pixels>, at: f32, colour: Hsla) -> Option<PaintQuad> {
    let x = bar.size.width * at;
    (x > px(4.) && x < bar.size.width - px(4.))
        .then(|| fill(Bounds::new(point(bar.left() + x - px(1.), bar.top()), size(px(2.), bar.size.height)), colour))
}

pub fn dot(bar: Bounds<Pixels>, at: f32, width: f32, colour: Hsla) -> PaintQuad {
    let centre = point(bar.left() + bar.size.width * at, bar.center().y);
    fill(Bounds::centered_at(centre, size(px(width), px(width))), colour).corner_radii(px(width / 2.))
}
