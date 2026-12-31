//! Japanese subtitles, drawn over the video: the text, its readings and what is around them.

use std::f32::consts::TAU;
use std::sync::Arc;
use std::time::{Duration, Instant};

use essefin_engine::japanese::layout::{Measure, Run, RunKind};
use essefin_engine::japanese::shown::{Block, Readings, Shown};
use essefin_engine::japanese::style::{BorderStyle, FontMetrics, Rect, Rgba as Colour};
use gpui_kit::prelude::*;
use gpui_kit::*;
use tokio::sync::watch;

use super::glide::Glide;

const FONT: &str = "Noto Sans JP";
const METRICS: FontMetrics = FontMetrics::NOTO_SANS_JP;
/// A line that makes room for the controls gets there in this time.
const SLIDE: Duration = Duration::from_millis(200);

/// Fills the video. The controls come after it, over it.
pub struct Lines {
    shown: Arc<Shown>,
    /// How large the window was when they were placed. None: they have to be placed.
    size: Option<Size<Pixels>>,
    blocks: Vec<Placed>,
    glide: Glide,
    /// The word under the pointer: its block, its line there, and which it is.
    word: Option<(usize, usize, i32)>,
    _following: Task<()>,
}

struct Placed {
    block: Block,
    texts: Vec<Text>,
    /// So far it was from here when it was put here.
    from: f32,
}

/// A run as it is painted: from behind to the front.
struct Text {
    layers: Vec<(ShapedLine, Vec<(f32, f32)>)>,
}

/// How wide the letters are in the font they are painted with.
struct Letters<'a> {
    window: &'a Window,
    bold: bool,
}

impl Letters<'_> {
    fn shape(&self, text: &str, size: f32, italic: bool, colour: Hsla) -> ShapedLine {
        let font = Font {
            weight: if self.bold { FontWeight::SEMIBOLD } else { FontWeight::NORMAL },
            style: if italic { FontStyle::Italic } else { FontStyle::Normal },
            ..font(FONT)
        };
        let run = TextRun { len: text.len(), font, color: colour, background_color: None, underline: None, strikethrough: None };
        self.window.text_system().shape_line(text.to_owned().into(), px(size), &[run], None)
    }
}

impl Measure for Letters<'_> {
    fn advances(&mut self, text: &str, size: f32, italic: bool) -> Vec<f32> {
        // (There is one line at a time, but a break in it would be the end of the program.)
        let line = self.shape(&text.replace(['\n', '\r'], " "), size, italic, black());
        let ends = text.char_indices().map(|(i, c)| f32::from(line.x_for_index(i + c.len_utf8())));
        let mut last = 0.;
        let widths: Vec<f32> = ends.map(|end| end - std::mem::replace(&mut last, end)).collect();
        if widths.iter().all(|w| *w >= 0.) {
            return widths;
        }
        // Written from right to left: each letter alone.
        text.chars().map(|c| f32::from(self.shape(c.encode_utf8(&mut [0; 4]), size, italic, black()).width())).collect()
    }
}

fn hsla_of(c: Colour) -> Hsla {
    rgba(u32::from_be_bytes([c.r, c.g, c.b, c.a])).into()
}

/// Where the text is painted once more for an edge as wide as this.
fn around(edge: f32) -> Vec<(f32, f32)> {
    let ring = |r: f32, n: u8| (0..n).map(move |i| TAU * f32::from(i) / f32::from(n)).map(move |a| (r * a.cos(), r * a.sin()));
    match edge {
        e if e <= 0. => Vec::new(),
        e if e < 1.5 => ring(e, 8).collect(),
        // (Between the letters and a wide ring something would shine through.)
        e => ring(e / 2., 8).chain(ring(e, 16)).collect(),
    }
}

/// Many copies lie over each other: each lets more through, so that together they are this colour.
fn shared(c: Hsla, copies: usize) -> Hsla {
    let over_each_other = (copies as f32 / 2.).max(1.);
    if c.a >= 1. { c } else { Hsla { a: 1. - (1. - c.a).powf(1. / over_each_other), ..c } }
}

impl Placed {
    fn new(block: Block, letters: &Letters) -> Self {
        let look = &block.style;
        let text = |run: &Run| {
            // Smaller text has a lighter edge, or its letters close up.
            let edge = look.outline * match run.kind {
                RunKind::Base => 1.,
                RunKind::Lower => 0.75,
                RunKind::Ruby | RunKind::Gloss => 0.6,
            };
            let boxed = look.border_style == BorderStyle::OpaqueBox;
            let mut layers = Vec::new();
            let mut layer = |colour: Colour, places: Vec<(f32, f32)>| {
                if colour.a > 0 && !places.is_empty() {
                    layers.push((letters.shape(&run.text, run.size, run.italic, shared(hsla_of(colour), places.len())), places));
                }
            };
            if look.border_style == BorderStyle::OutlineAndShadow && look.shadow > 0. {
                let s = look.shadow;
                layer(look.back_color, around(edge).into_iter().chain([(0., 0.)]).map(|(x, y)| (x + s, y + s)).collect());
            }
            if !boxed {
                layer(look.outline_color, around(edge));
            }
            layer(run.color, vec![(0., 0.)]);
            Text { layers }
        };
        Self { texts: block.laid.runs.iter().map(text).collect(), block, from: 0. }
    }

    /// The boxes under the text, from behind to the front.
    fn boxes(&self) -> Vec<(Rect, Colour)> {
        let Block { laid, style: look, .. } = &self.block;
        let grown = |r: &Rect, by: f32, off: f32| Rect { x: r.x - by + off, y: r.y - by + off, w: r.w + 2. * by, h: r.h + 2. * by };
        match look.border_style {
            BorderStyle::OutlineAndShadow => Vec::new(),
            BorderStyle::BackgroundBox => vec![(grown(&Rect { x: 0., y: 0., w: laid.width, h: laid.height }, look.shadow, 0.), look.back_color)],
            BorderStyle::OpaqueBox => {
                let shadows = laid.lines.iter().filter(|_| look.shadow > 0.).map(|l| (grown(l, look.outline, look.shadow), look.back_color));
                shadows.chain(laid.lines.iter().map(|l| (grown(l, look.outline, 0.), look.outline_color))).collect()
            }
        }
    }
}

impl Lines {
    pub fn new(mut lines: watch::Receiver<Arc<Shown>>, cx: &mut Context<Self>) -> Self {
        let shown = lines.borrow_and_update().clone();
        let _following = cx.spawn(async move |this, cx| {
            while lines.changed().await.is_ok() {
                let now = lines.borrow_and_update().clone();
                if this.update(cx, |this, cx| this.show(now, cx)).is_err() {
                    break;
                }
            }
        });
        Self { shown, size: None, blocks: Vec::new(), glide: Glide::new(SLIDE).starts(true), word: None, _following }
    }

    fn show(&mut self, shown: Arc<Shown>, cx: &mut Context<Self>) {
        if self.shown == shown {
            return;
        }
        let same = self.shown.lines == shown.lines && self.shown.below == shown.below;
        self.shown = shown;
        self.size = None;
        if !same {
            self.blocks.clear();
        }
        cx.notify();
    }

    /// How far from its place a block is that came from so far.
    fn left(&self, from: f32) -> f32 {
        from * (1. - self.glide.at(Instant::now()))
    }

    fn place(&mut self, size: Size<Pixels>, window: &mut Window) {
        if self.size != Some(size) {
            // (In a window of another size they are at their places at once.)
            let before: Vec<f32> = self.blocks.iter().filter(|_| self.size.is_none()).map(|p| p.block.y + self.left(p.from)).collect();
            let mut letters = Letters { window, bold: self.shown.bold() };
            let blocks = if self.shown.is_empty() { Vec::new() } else { self.shown.place(size.width.into(), size.height.into(), &METRICS, &mut letters) };
            self.blocks = blocks.into_iter().map(|b| Placed::new(b, &letters)).collect();
            if before.len() == self.blocks.len() {
                self.blocks.iter_mut().zip(before).for_each(|(p, y)| p.from = y - p.block.y);
            }
            self.glide = Glide::new(SLIDE).starts(true);
            if self.blocks.iter().any(|p| p.from.abs() > 0.5) {
                self.glide = Glide::new(SLIDE);
                self.glide.turn(true, Instant::now());
            }
            self.size = Some(size);
        }
        if self.glide.moves(Instant::now()) {
            window.request_animation_frame();
        }
    }

    /// Which word is there, of the window's.
    fn word_at(&self, at: Point<Pixels>) -> Option<(usize, usize, i32)> {
        let (x, y) = (f32::from(at.x), f32::from(at.y));
        self.blocks.iter().enumerate().find_map(|(n, p)| {
            let (x, y) = (x - p.block.x, y - p.block.y - self.left(p.from));
            let hit = p.block.laid.tokens.iter().find(|t| x >= t.rect.x && x < t.rect.x + t.rect.w && y >= t.rect.y && y < t.rect.y + t.rect.h)?;
            Some((n, hit.event, hit.token as i32))
        })
    }

    fn is_seen(&self, block: usize, run: &Run) -> bool {
        run.kind != RunKind::Ruby || self.shown.readings != Readings::Hover || self.word == Some((block, run.event, run.token))
    }

    fn paint(&mut self, origin: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        if self.shown.readings == Readings::Hover && !self.blocks.is_empty() {
            self.word = self.word_at(window.mouse_position() - origin);
            let this = cx.weak_entity();
            window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture {
                    _ = this.update(cx, |this, cx| if this.word_at(e.position - origin) != this.word { cx.notify() });
                }
            });
        }
        // With letters made for the stripes of a screen, only what is light gets through to the video:
        // the dark edge would be missing.
        let usual = cx.text_rendering_mode();
        cx.set_text_rendering_mode(TextRenderingMode::Grayscale);
        self.paint_blocks(origin, window, cx);
        cx.set_text_rendering_mode(usual);
    }

    fn paint_blocks(&self, origin: Point<Pixels>, window: &mut Window, cx: &mut App) {
        for (n, p) in self.blocks.iter().enumerate() {
            let corner = origin + point(px(p.block.x), px(p.block.y + self.left(p.from)));
            for (r, colour) in p.boxes() {
                window.paint_quad(fill(Bounds::new(corner + point(px(r.x), px(r.y)), size(px(r.w), px(r.h))), hsla_of(colour)));
            }
            // First what is around all of them: it is never over a letter beside it.
            let seen: Vec<(&Run, &Text)> = p.block.laid.runs.iter().zip(&p.texts).filter(|(run, _)| self.is_seen(n, run)).collect();
            let deepest = seen.iter().map(|(_, t)| t.layers.len()).max().unwrap_or_default();
            for back in (0..deepest).rev() {
                for (run, text) in &seen {
                    let Some((line, places)) = text.layers.len().checked_sub(back + 1).map(|i| &text.layers[i]) else { continue };
                    // (Letters of another font may be higher; those of this one stay on their line.)
                    let up = METRICS.ascender / METRICS.units_per_em * run.size - f32::from(line.ascent);
                    let at = corner + point(px(run.x) + (px(run.w) - line.width()) / 2., px(run.y + up));
                    for (x, y) in places {
                        if let Err(e) = line.paint(at + point(px(*x), px(*y)), line.ascent + line.descent, TextAlign::Left, None, window, cx) {
                            log::debug!("a line of the subtitles: {e:#}");
                        }
                    }
                }
            }
        }
    }
}

impl Render for Lines {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (this, painted) = (cx.entity(), cx.entity());
        canvas(
            move |bounds, window, cx| this.update(cx, |this, _| this.place(bounds.size, window)),
            move |bounds, (), window, cx| painted.update(cx, |this, cx| this.paint(bounds.origin, window, cx)),
        )
        .absolute()
        .size_full()
    }
}

#[cfg(test)]
impl Lines {
    pub fn blocks(&self) -> Vec<&Block> {
        self.blocks.iter().map(|p| &p.block).collect()
    }

    /// The text of this kind that is to be seen.
    pub fn reads(&self, kind: RunKind) -> Vec<String> {
        let runs = self.blocks.iter().enumerate().flat_map(|(n, p)| p.block.laid.runs.iter().map(move |r| (n, r)));
        runs.filter(|(n, r)| r.kind == kind && self.is_seen(*n, r)).map(|(_, r)| r.text.clone()).collect()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use essefin_engine::japanese::layout::RunKind;
    use essefin_engine::japanese::shown::{Format, Readings, Shown, Track};
    use gpui_kit::{Modifiers, MouseButton, TestAppContext, point, px, size};
    use tokio::sync::watch;

    use super::{Lines, around};
    use crate::trial::{self, Trial};

    fn shown(text: &str) -> Shown {
        let lines = Track::new(Format::Plain).lines(text, false, None);
        Shown { lines, size: 0.5, pos: 100., ..Default::default() }
    }

    fn open(cx: &mut TestAppContext, shown: Shown) -> Trial<'_, Lines> {
        let t = trial::page(cx, |_, cx| Lines::new(watch::channel(Arc::new(shown)).1, cx));
        t.cx.simulate_resize(size(px(1280.), px(720.)));
        t.cx.run_until_parked();
        t
    }

    impl Trial<'_, Lines> {
        fn reads(&mut self, kind: RunKind) -> String {
            self.page.read_with(self.cx, |l, _| l.reads(kind)).join("|")
        }
        fn show(&mut self, shown: Shown) {
            let page = self.page.clone();
            page.update(self.cx, |l, cx| l.show(Arc::new(shown), cx));
            self.cx.run_until_parked();
        }
        fn point(&mut self, x: f32, y: f32) {
            self.cx.simulate_mouse_move(point(px(x), px(y)), None::<MouseButton>, Modifiers::default());
            self.cx.run_until_parked();
        }
    }

    #[gpui_kit::test]
    fn a_line_stands_at_the_lower_edge_with_its_reading_above(cx: &mut TestAppContext) {
        let t = open(cx, shown("始(はじめ)だな"));
        t.page.read_with(t.cx, |l, _| {
            let [block] = l.blocks()[..] else { panic!("{:?}", l.blocks()) };
            let (middle, bottom) = (block.x + block.laid.width / 2., block.y + block.laid.height);
            assert!((middle - 640.).abs() < 1. && bottom > 650. && bottom < 720., "{middle} {bottom}");
            let run = |kind| block.laid.runs.iter().find(|r| r.kind == kind).unwrap();
            let (base, ruby) = (run(RunKind::Base), run(RunKind::Ruby));
            assert_eq!((ruby.text.as_str(), ruby.size), ("はじめ", base.size / 2.));
            assert!(ruby.y < base.y && base.w > 0., "{ruby:?} {base:?}");
        });
    }

    #[gpui_kit::test]
    fn it_is_as_wide_as_its_letters(cx: &mut TestAppContext) {
        let mut t = open(cx, shown("だな"));
        let width = |t: &mut Trial<Lines>| t.page.read_with(t.cx, |l, _| l.blocks()[0].laid.width);
        let two = width(&mut t);
        t.show(shown("だなだな"));
        let four = width(&mut t);
        assert!(two > 20. && (four - 2. * two).abs() < 1., "{two} {four}");
        t.show(Shown::default());
        assert!(t.page.read_with(t.cx, |l, _| l.blocks().is_empty()));
    }

    #[gpui_kit::test]
    fn a_reading_comes_with_the_pointer(cx: &mut TestAppContext) {
        let mut t = open(cx, Shown { readings: Readings::Hover, ..shown("始(はじめ)だな") });
        assert_eq!((t.reads(RunKind::Base).replace('|', ""), t.reads(RunKind::Ruby)), ("始だな".into(), "".into()));
        let (x, y) = t.page.read_with(t.cx, |l, _| {
            let block = l.blocks()[0];
            let run = &block.laid.runs.iter().find(|r| r.text.starts_with('始')).unwrap();
            (block.x + run.x + run.size / 2., block.y + run.y + run.h / 2.)
        });
        t.point(x, y);
        assert_eq!(t.reads(RunKind::Ruby), "はじめ");
        t.point(x, 20.);
        assert_eq!(t.reads(RunKind::Ruby), "");
    }

    #[gpui_kit::test]
    fn a_line_slides_and_a_new_one_does_not(cx: &mut TestAppContext) {
        let mut t = open(cx, shown("だな"));
        let off = |t: &mut Trial<Lines>| t.page.read_with(t.cx, |l, _| l.left(l.blocks[0].from));
        assert_eq!(off(&mut t), 0.);
        t.show(Shown { pos: 80., ..shown("だな") });
        assert!(off(&mut t) > 50., "it comes from below: {}", off(&mut t));
        std::thread::sleep(std::time::Duration::from_millis(250));
        assert_eq!(off(&mut t), 0.);
        t.show(shown("また"));
        assert_eq!(off(&mut t), 0.);
    }

    #[test]
    fn an_edge_goes_all_around() {
        assert!(around(0.).is_empty());
        let (thin, wide) = (around(1.), around(4.));
        assert!(wide.len() > thin.len() && thin.len() >= 8);
        for (edge, all) in [(1f32, thin), (4., wide)] {
            assert!(all.iter().all(|(x, y)| x.hypot(*y) <= edge + 0.01));
            for side in [(1f32, 0f32), (0., 1.), (-1., 0.), (0., -1.)] {
                assert!(all.iter().any(|(x, y)| (x - side.0 * edge).hypot(y - side.1 * edge) < 0.01), "{side:?} of {edge}");
            }
        }
    }
}
