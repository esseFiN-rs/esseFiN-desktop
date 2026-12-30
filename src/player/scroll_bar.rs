//! The bar beside a list that does not fit. It is always there then: nothing else tells that there
//! is more (PLY-117).

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::prelude::*;
use gpui_kit::*;

use super::style::Style;

pub(super) const WIDE: f32 = 10.;

/// Where a list has been scrolled to, and the bar for it.
#[derive(Clone, Default)]
pub(super) struct Scroll {
    pub at: ScrollHandle,
    /// Where in the bar it is held.
    held: Rc<Cell<Option<Pixels>>>,
}

/// How wide its line is, and under the pointer.
const LINE: (f32, f32) = (5., 8.);
const SHORTEST: f32 = 32.;

impl Scroll {
    /// As high as what it is laid in, after the list in the order of drawing.
    pub fn bar(&self, st: Style) -> impl Styled + IntoElement + use<> {
        let (list, held) = (self.at.clone(), self.held.clone());
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, window, _| {
                let far = list.max_offset().y;
                if far < px(1.) {
                    return;
                }
                let view = bounds.size.height;
                let long = (view * (view / (view + far))).max(px(SHORTEST)).min(view);
                let way = (view - long).max(px(1.));
                let top = bounds.top() + way * (-list.offset().y / far).clamp(0., 1.);

                let over = held.get().is_some() || hitbox.is_hovered(window);
                let (wide, colour) = if over { (LINE.1, st.buffered) } else { (LINE.0, st.track) };
                let line = Bounds::new(point(bounds.center().x - px(wide / 2.), top), size(px(wide), long));
                window.paint_quad(fill(line, colour).corner_radii(px(wide / 2.)));

                // The bar begins this far down, with the pointer there.
                let pull = move |list: &ScrollHandle, y: Pixels, held: Pixels| {
                    let part = ((y - held - bounds.top()) / way).clamp(0., 1.);
                    list.set_offset(point(list.offset().x, -far * part));
                };
                window.on_mouse_event({
                    let (list, held, hitbox) = (list.clone(), held.clone(), hitbox.clone());
                    move |e: &MouseDownEvent, phase, window, cx| {
                        if phase.bubble() && e.button == MouseButton::Left && hitbox.is_hovered(window) {
                            // Beside its line: the line comes there.
                            let on_it = e.position.y >= top && e.position.y <= top + long;
                            let at = if on_it { e.position.y - top } else { long / 2. };
                            held.set(Some(at));
                            pull(&list, e.position.y, at);
                            window.prevent_default();
                            window.refresh();
                            cx.stop_propagation();
                        }
                    }
                });
                window.on_mouse_event({
                    let held = held.clone();
                    move |e: &MouseMoveEvent, phase, window, cx| {
                        if !phase.capture() {
                            return;
                        }
                        if let Some(at) = held.get() {
                            pull(&list, e.position.y, at);
                            window.refresh();
                            cx.stop_propagation();
                        } else if hitbox.is_hovered(window) != over {
                            window.refresh();
                        }
                    }
                });
                window.on_mouse_event(move |_: &MouseUpEvent, phase, window, cx| {
                    if phase.capture() && held.take().is_some() {
                        window.refresh();
                        cx.stop_propagation();
                    }
                });
            },
        )
        .w(px(WIDE))
    }
}
