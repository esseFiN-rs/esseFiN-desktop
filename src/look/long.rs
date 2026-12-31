//! Many lines inside a page that scrolls as a whole: only those in view are built.

use std::ops::Range;
use std::panic::Location;
use std::rc::Rc;

use gpui_kit::*;

/// So far beyond the edge of what is seen, lines are built already: a wheel moves a list by less.
const AHEAD: Pixels = px(240.);

type Draw = Box<dyn FnMut(Range<usize>, &mut Window, &mut App) -> Vec<AnyElement>>;

/// `heights`: of each line. `draw`: these lines, each as high as it was said to be.
pub fn long(heights: Rc<Vec<Pixels>>, draw: impl FnMut(Range<usize>, &mut Window, &mut App) -> Vec<AnyElement> + 'static) -> Long {
    Long { heights, draw: Box::new(draw) }
}

pub struct Long {
    heights: Rc<Vec<Pixels>>,
    draw: Draw,
}

/// Which lines lie between `top` and `foot`, and how far down the first one is.
fn in_view(heights: &[Pixels], top: Pixels, foot: Pixels) -> (Range<usize>, Pixels) {
    let (mut first, mut above) = (0, px(0.));
    while first < heights.len() && above + heights[first] <= top {
        above += heights[first];
        first += 1;
    }
    let (mut end, mut under) = (first, above);
    while end < heights.len() && under < foot {
        under += heights[end];
        end += 1;
    }
    (first..end, above)
}

impl Element for Long {
    type RequestLayoutState = ();
    type PrepaintState = Vec<AnyElement>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        let high: Pixels = self.heights.iter().copied().sum();
        let style = Style { size: size(relative(1.).into(), high.into()), flex_shrink: 0., ..Default::default() };
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<AnyElement> {
        let seen = window.content_mask().bounds;
        let (lines, mut down) = in_view(&self.heights, seen.top() - AHEAD - bounds.top(), seen.bottom() + AHEAD - bounds.top());
        if lines.is_empty() {
            return Vec::new();
        }
        let mut drawn = (self.draw)(lines.clone(), window, cx);
        for (line, n) in drawn.iter_mut().zip(lines) {
            let room = size(AvailableSpace::Definite(bounds.size.width), AvailableSpace::Definite(self.heights[n]));
            line.layout_as_root(room, window, cx);
            line.prepaint_at(bounds.origin + point(px(0.), down), window, cx);
            down += self.heights[n];
        }
        drawn
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        drawn: &mut Vec<AnyElement>,
        window: &mut Window,
        cx: &mut App,
    ) {
        for line in drawn {
            line.paint(window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui_kit::component::v_flex;
    use gpui_kit::prelude::*;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::*;

    use super::{in_view, long};
    use crate::look::widgets::scroll_page;
    use crate::trial;

    #[test]
    fn the_lines_between_two_places() {
        let heights = [px(10.), px(20.), px(30.), px(10.)];
        assert_eq!(in_view(&heights, px(-5.), px(15.)), (0..2, px(0.)));
        assert_eq!(in_view(&heights, px(10.), px(30.)), (1..2, px(10.)));
        assert_eq!(in_view(&heights, px(29.), px(31.)), (1..3, px(10.)));
        assert!(in_view(&heights, px(70.), px(90.)).0.is_empty());
        assert!(in_view(&heights, px(-90.), px(-20.)).0.is_empty());
        assert!(in_view(&[], px(0.), px(20.)).0.is_empty());
    }

    struct Page(ScrollHandle, Rc<Cell<usize>>);

    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let most = self.1.clone();
            let lines = long(Rc::new(vec![px(50.); 5000]), move |range, _, _| {
                most.set(most.get().max(range.len()));
                range.map(|n| div().id(("line", n)).size_full().test_support().into_any_element()).collect()
            });
            v_flex().size_full().child(scroll_page("page", &self.0).child(div().h(px(300.))).child(lines))
        }
    }

    #[gpui_kit::test]
    fn only_what_is_in_view_is_built(cx: &mut TestAppContext) {
        let (scroll, most) = (ScrollHandle::new(), Rc::new(Cell::new(0)));
        let (to, seen) = (scroll.clone(), most.clone());
        let mut t = trial::page(cx, move |_, _| Page(scroll, most));
        t.until("the first line", |cx| cx.update(|window, _| window.try_find(("line", 0usize)).is_some()));
        let far = to.max_offset().y;
        assert!(far > px(249_000.), "the page is as high as all of them: {far:?}");
        to.set_offset(point(px(0.), -far));
        t.page.update(t.cx, |_, cx| cx.notify());
        t.until("the last line", |cx| cx.update(|window, _| window.try_find(("line", 4999usize)).is_some_and(|line| line.visible())));
        assert!(t.cx.update(|window, _| window.try_find(("line", 0usize)).is_none()));
        assert!(seen.get() < 40, "{}", seen.get());
    }
}
