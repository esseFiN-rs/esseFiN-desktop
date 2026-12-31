//! Graphs. The engine lays them out, in a field of 1000 × 100; here they are drawn
//! (PLY-365 to 369).

use essefin_engine::video::player::info::{BandKind, Graph, GraphId, GraphKind, Path as Line, Step, TickKind};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::super::minimal::width_of;
use super::super::style::Style;
use super::Info;
use super::parts::{CAPTION, SMALL};

/// The fields of the lines, and of what can be seen.
const FIELD: (f32, f32) = (1000., 100.);
const SEEN: (f32, f32) = (800., 900.);
/// Labels at the lines are a little smaller.
const LABEL: f32 = CAPTION * 0.9;
/// How high the chart of the colours is, and how wide beside that.
const CHART: f32 = 168.;
const CHART_WIDE: f32 = CHART * 0.889;

/// Lines across.
fn across(st: Style) -> Hsla {
    white().opacity(if st.material { 0.3 } else { 0.35 })
}

/// The place in `bounds` of a place in `field`.
fn at(bounds: Bounds<Pixels>, field: (f32, f32), x: f32, y: f32) -> Point<Pixels> {
    bounds.origin + point(bounds.size.width * (x / field.0), bounds.size.height * (y / field.1))
}

fn draw(line: &Line, mut path: PathBuilder, field: (f32, f32), bounds: Bounds<Pixels>, colour: Hsla, window: &mut Window) {
    for step in &line.0 {
        match *step {
            Step::Move(x, y) => path.move_to(at(bounds, field, x, y)),
            Step::Line(x, y) => path.line_to(at(bounds, field, x, y)),
            Step::Close => path.close(),
        }
    }
    if !line.is_empty()
        && let Ok(path) = path.build()
    {
        window.paint_path(path, colour);
    }
}

/// Everything of a graph over time but its words. `spark`: the small one of a row.
fn plot(g: &Graph, spark: bool, bounds: Bounds<Pixels>, st: Style, window: &mut Window) {
    let (wide, high) = (bounds.size.width, bounds.size.height);
    let part = |x: f32, y: f32, w: Pixels, h: Pixels| Bounds::new(bounds.origin + point(wide * x, high * y), size(w, h));
    let one = px(1.);
    if !spark {
        for x in &g.grid {
            window.paint_quad(fill(part(*x, 0., one, high), white().opacity(0.08)));
        }
    }
    for (from, to, kind) in &g.bands {
        let colour = match kind {
            BandKind::Underrun => st.bad.opacity(0.2),
            BandKind::Cached => st.hover,
        };
        window.paint_quad(fill(part(*from, 0., (wide * (to - from)).max(px(2.)), high), colour));
    }
    if let Some(y) = g.zero_y {
        window.paint_quad(fill(part(0., y, wide, one), across(st).opacity(0.4)));
    }
    for (y, _) in &g.refs {
        let y = (high * *y).clamp(px(0.), high - one);
        window.paint_quad(fill(Bounds::new(bounds.origin + point(px(0.), y), size(wide, one)), across(st)));
    }
    let area = if g.kind == GraphKind::Bars { st.warn.opacity(0.75) } else { st.curve.opacity(0.18) };
    draw(&g.area, PathBuilder::fill(), FIELD, bounds, area, window);
    draw(&g.band, PathBuilder::fill(), FIELD, bounds, st.curve.opacity(0.3), window);
    draw(&g.line2, PathBuilder::stroke(one), FIELD, bounds, st.curve_2, window);
    draw(&g.line, PathBuilder::stroke(px(1.5)), FIELD, bounds, st.curve, window);
    // What it is shows in its height and in its colour.
    for (x, kind) in &g.ticks {
        let (tall, colour) = match kind {
            TickKind::Dropped => (1., st.bad),
            TickKind::Late => (0.66, st.warn),
            TickKind::Mistimed => (0.33, st.note),
            TickKind::Failed => (0.5, st.bad),
        };
        let place = part(*x, 1. - tall, px(2.), high * tall) - point(one, px(0.));
        window.paint_quad(fill(place, colour));
    }
    if let Some(y) = g.now_y.filter(|_| g.kind == GraphKind::Line && g.empty.is_empty()) {
        let dot = Bounds::new(bounds.origin + point(wide - px(3.), (high - px(1.5)) * y - px(2.)), size(px(4.), px(4.)));
        window.paint_quad(fill(dot, st.accent).corner_radii(px(2.)));
    }
}

/// How long the value was in each step: bars at the right edge, from the lowest up.
fn histogram(steps: &[f32], bounds: Bounds<Pixels>, st: Style, window: &mut Window) {
    let step = bounds.size.height / steps.len() as f32;
    for (n, part) in steps.iter().enumerate() {
        let place = bounds.origin + point(px(2.), bounds.size.height - step * (n + 1) as f32);
        let bar = size((bounds.size.width - px(2.)) * *part, (step - px(1.)).max(px(1.)));
        window.paint_quad(fill(Bounds::new(place, bar), st.curve.opacity(0.45)));
    }
}

/// What can be seen, and the triangles in it: told apart by their strokes as well as by colour.
fn colours(shapes: &[Line], bounds: Bounds<Pixels>, st: Style, window: &mut Window) {
    let thin = |dashes: &[f32]| {
        let line = PathBuilder::stroke(px(1.5));
        if dashes.is_empty() { line } else { line.dash_array(&dashes.iter().map(|d| px(*d)).collect::<Vec<_>>()) }
    };
    for (n, shape) in shapes.iter().enumerate() {
        match n {
            0 => {
                draw(shape, PathBuilder::fill(), SEEN, bounds, st.curve.opacity(0.06), window);
                draw(shape, PathBuilder::stroke(px(1.)), SEEN, bounds, across(st), window);
            }
            2 => draw(shape, thin(&[5., 3.]), SEEN, bounds, st.curve_2, window),
            3 => draw(shape, thin(&[2., 2.]), SEEN, bounds, st.warn, window),
            _ => draw(shape, thin(&[]), SEEN, bounds, st.curve, window),
        }
    }
}

/// The colour of a part of a whole.
fn share(n: usize, st: Style) -> Hsla {
    let less = n as f32 * 0.08;
    if n.is_multiple_of(2) { st.curve.opacity((0.85 - less).max(0.2)) } else { st.curve_2.opacity((0.9 - less).max(0.2)) }
}

impl Info {
    /// What draws this graph again and again, without a copy of it.
    fn painter(&self, id: GraphId, paint: impl Fn(&Graph, Bounds<Pixels>, Style, &mut Window) + 'static) -> Option<Canvas<()>> {
        let (all, st) = (self.state.graphs.clone(), self.style);
        let n = all.iter().position(|g| g.id == id)?;
        Some(canvas(|_, _, _| (), move |bounds, _, window, _| paint(&all[n], bounds, st, window)))
    }

    /// The last minute, in a row of the small card.
    pub(super) fn spark(&self, id: GraphId) -> Option<impl IntoElement + use<>> {
        let drawn = self.painter(id, |g, bounds, st, window| plot(g, true, bounds, st, window))?;
        Some(div().size_full().overflow_hidden().child(drawn.size_full()))
    }

    /// A line alone.
    pub(super) fn trace(&self, line: Line) -> impl IntoElement + use<> {
        let st = self.style;
        canvas(|_, _, _| (), move |bounds, _, window, _| draw(&line, PathBuilder::stroke(px(1.)), FIELD, bounds, st.curve, window)).size_full()
    }

    pub(super) fn graph_card(&self) -> Div {
        let st = self.style;
        v_flex().p(px(8.)).rounded(px(if st.material { 12. } else { 8. })).border_1().border_color(st.line).bg(st.spot.opacity(0.5))
    }

    /// `bare`: it stands with others on one card.
    pub(super) fn graph(&self, id: GraphId, high: f32, bare: bool, window: &Window) -> Option<AnyElement> {
        let st = self.style;
        let g = self.state.graph(id)?;
        let value = (!g.value.is_empty()).then(|| self.strong(SMALL, self.tone(g.tone)).flex_none().child(g.value.clone()));
        let title = h_flex().gap(px(8.)).child(self.strong(SMALL, st.text).flex_1().min_w_0().truncate().child(g.title.clone())).children(value);
        let small = |text: &String| (!text.is_empty()).then(|| self.text(CAPTION, st.dim).truncate().child(text.clone()));
        let drawn = match g.kind {
            GraphKind::Line | GraphKind::Bars => Some(self.over_time(g, high, window).into_any_element()),
            GraphKind::Range => Some(self.ranges(g).into_any_element()),
            GraphKind::Stacked => Some(self.shares(g).into_any_element()),
            GraphKind::Gamut => Some(self.gamut(g).into_any_element()),
            GraphKind::None => None,
        };
        let legend = (!g.legend.is_empty() && g.kind != GraphKind::Gamut && g.empty.is_empty()).then(|| {
            let names = g.legend.iter().map(|(name, style)| {
                h_flex().gap(px(5.)).child(sample(*style, false, st)).child(self.text(CAPTION, st.dim).child(name.clone()))
            });
            h_flex().flex_wrap().gap_x(px(12.)).children(names)
        });
        let card = if bare { v_flex() } else { self.graph_card() };
        Some(
            card.id(SharedString::from(format!("info-graph-{id:?}")))
                .test_support()
                .role(Role::Image)
                .aria_label(g.title.clone())
                .gap(px(4.))
                .child(title)
                .children(small(&g.stats))
                .children(drawn)
                .children(legend)
                .children(small(&g.footer))
                .into_any_element(),
        )
    }

    /// The highest and the lowest value at the left, then the graph, and beside it how often each
    /// value was there and how full something is.
    fn over_time(&self, g: &Graph, high: f32, window: &Window) -> impl IntoElement + use<> {
        let (st, k, empty) = (self.style, self.k, !g.empty.is_empty());
        let axis = (!empty).then(|| {
            let wide = [&g.y_top, &g.y_bottom].map(|text| width_of(&text.clone().into(), LABEL * k, window)).into_iter().fold(0., f32::max);
            let label = |text: &String| self.text(LABEL, st.dim).absolute().right(px(6.)).whitespace_nowrap().child(text.clone());
            // At least so wide, that the graph does not jump with every label.
            div()
                .relative()
                .flex_none()
                .w(px((wide + 6.).max(34.)))
                .h_full()
                .child(label(&g.y_top).top(px(-2.)))
                .child(label(&g.y_bottom).bottom(px(-2.)))
        });
        // Names of lines last, so that nothing goes through them: over their line, and near the top
        // under it.
        let line = LABEL * k * 1.36;
        let names = g.refs.iter().filter(|(_, name)| !name.is_empty()).map(|(y, name)| {
            let top = if *y > 0.3 { (y * high - line - 1.).max(0.) } else { (y * high + 2.).min(high - line) };
            self.text(LABEL, st.dim).absolute().right(px(8.)).top(px(top)).px(px(3.)).rounded(px(3.)).bg(st.panel).whitespace_nowrap().child(name.clone())
        });
        let drawn = self.painter(g.id, |g, bounds, st, window| plot(g, false, bounds, st, window));
        let hist = (!g.hist.is_empty()).then(|| self.painter(g.id, |g, bounds, st, window| histogram(&g.hist, bounds, st, window))).flatten();
        let gauge = g.gauge.map(|full| {
            div()
                .relative()
                .flex_none()
                .ml(px(5.))
                .mr(px(1.))
                .w(px(6.))
                .h_full()
                .rounded(px(3.))
                .bg(st.track)
                .child(div().absolute().left_0().bottom_0().w_full().h(relative(full.clamp(0., 1.))).rounded(px(3.)).bg(st.accent))
        });
        h_flex()
            .id(SharedString::from(format!("info-plot-{:?}", g.id)))
            .test_support()
            .relative()
            .w_full()
            .h(px(high))
            .children(axis)
            .child(div().relative().flex_1().min_w_0().h_full().overflow_hidden().children(drawn.map(|d| d.absolute().size_full())).children(names))
            .children(hist.map(|h| h.flex_none().ml(px(4.)).w(px(26.)).h_full()))
            .children(gauge)
            .children(empty.then(|| {
                h_flex().absolute().size_full().px(px(8.)).justify_center().text_center().child(self.text(CAPTION, st.dim).child(g.empty.clone()))
            }))
    }

    /// Parts of the file that are there, and where the video is.
    fn ranges(&self, g: &Graph) -> impl IntoElement + use<> {
        let st = self.style;
        let drawn = self.painter(g.id, |g, bounds, st, window| {
            let bar = Bounds::new(bounds.origin + point(px(0.), px(2.)), size(bounds.size.width, px(10.)));
            window.paint_quad(fill(bar, st.track).corner_radii(px(3.)));
            for (from, to, _) in &g.bands {
                let wide = (bar.size.width * (to - from)).max(px(2.));
                let part = Bounds::new(bar.origin + point(bar.size.width * *from, px(0.)), size(wide, bar.size.height));
                window.paint_quad(fill(part, st.buffered).corner_radii(px(3.)));
            }
            if let Some(x) = g.now_y {
                let here = Bounds::new(bounds.origin + point(bounds.size.width * x - px(1.), px(0.)), size(px(3.), bounds.size.height));
                window.paint_quad(fill(here, st.accent));
            }
        });
        div()
            .id(SharedString::from(format!("info-plot-{:?}", g.id)))
            .test_support()
            .relative()
            .w_full()
            .h(px(14.))
            .overflow_hidden()
            .children(drawn.map(|d| d.absolute().size_full()))
            .children((!g.empty.is_empty()).then(|| self.text(CAPTION, st.dim).line_height(px(14.)).child(g.empty.clone())))
    }

    /// The parts of a whole on one line, and in a list.
    fn shares(&self, g: &Graph) -> impl IntoElement + use<> {
        let st = self.style;
        let whole: f32 = g.bars.iter().map(|(_, part, _)| part).sum::<f32>().max(0.001);
        let line = g.bars.iter().enumerate().map(|(n, (_, part, _))| div().h_full().w(relative(part / whole)).pr(px(1.)).child(div().size_full().bg(share(n, st))));
        let list = g.bars.iter().enumerate().map(|(n, (name, part, value))| {
            h_flex()
                .gap(px(6.))
                .child(div().flex_none().size(px(10.)).rounded(px(2.)).bg(share(n, st)))
                .child(self.mono(CAPTION, st.dim).flex_1().min_w_0().truncate().child(name.clone()))
                .child(self.text(CAPTION, st.text).flex_none().child(format!("{value} · {} %", (part * 100.).round())))
        });
        let empty = (!g.empty.is_empty()).then(|| self.text(CAPTION, st.dim).child(g.empty.clone()));
        let there = g.empty.is_empty();
        v_flex().gap(px(6.)).children(empty).when(there, |d| d.child(h_flex().w_full().h(px(14.)).children(line)).children(list))
    }

    fn gamut(&self, g: &Graph) -> impl IntoElement + use<> {
        let st = self.style;
        let drawn = self.painter(g.id, |g, bounds, st, window| colours(&g.shapes, bounds, st, window));
        let names = g.legend.iter().map(|(name, style)| h_flex().gap(px(8.)).child(sample(*style, true, st)).child(self.text(CAPTION, st.text).child(name.clone())));
        h_flex()
            .id(SharedString::from(format!("info-plot-{:?}", g.id)))
            .test_support()
            .w_full()
            .h(px(CHART))
            .gap(px(12.))
            .children(drawn.map(|d| d.flex_none().w(px(CHART_WIDE)).h_full()))
            .child(v_flex().flex_1().min_w_0().gap(px(6.)).children(names).children((!g.empty.is_empty()).then(|| self.text(CAPTION, st.dim).child(g.empty.clone()))))
    }

    fn mono(&self, size: f32, colour: Hsla) -> Div {
        self.text(size, colour).font_family(self.mono.clone())
    }
}

/// The line a name belongs to. In the chart of the colours they are dashed and dotted.
fn sample(style: usize, chart: bool, st: Style) -> impl IntoElement {
    let colour = match style {
        0 => st.curve,
        1 => st.curve_2,
        _ if chart => st.warn,
        _ => across(st),
    };
    let dashes: &'static [f32] = match style {
        1 if chart => &[5., 3.],
        2 if chart => &[2., 2.],
        _ => &[],
    };
    let thick = if style == 1 && !chart { 1. } else { 2. };
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let line = PathBuilder::stroke(px(thick));
            let mut line = if dashes.is_empty() { line } else { line.dash_array(&dashes.iter().map(|d| px(*d)).collect::<Vec<_>>()) };
            let y = bounds.center().y;
            line.move_to(point(bounds.left(), y));
            line.line_to(point(bounds.right(), y));
            if let Ok(line) = line.build() {
                window.paint_path(line, colour);
            }
        },
    )
    .flex_none()
    .w(px(18.))
    .h(px(14.))
}
