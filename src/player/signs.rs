//! What covers the video until it is there, and what stands in its middle for a moment
//! (PLY-135 to 150).

use std::f64::consts::TAU;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use gpui_kit::base::ObservedElement;
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::button::glyph;
use super::controls::Controls;
use super::fit::Fit;
use super::glide::Glide;
use super::osd::{Osd, Side};
use super::style::Style;
use crate::look::pictures::{Source, picture};
use crate::words::{tr, tr_with};

/// Waiting shows after this: most waits are shorter.
const WAIT: Duration = Duration::from_millis(300);
/// How long the volume stays after its last change.
const LEVEL: Duration = Duration::from_secs(3);

/// The item's picture in front of a video that is not there yet.
#[derive(Clone, Default)]
pub struct Cover {
    pub backdrop: Option<Source>,
    pub blurhash: Option<String>,
    /// Said when it takes long.
    pub text: SharedString,
}

/// How loud or how bright it is now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Level {
    pub icon: &'static str,
    pub percent: f64,
    /// Its place on a slider, and the place of 100 where it can be more.
    pub at: f32,
    pub mark: Option<f32>,
    /// Muted.
    pub dimmed: bool,
}

/// Something that shows for a moment.
struct Sign<T> {
    what: Option<T>,
    shown: Glide,
    _over: Task<()>,
}

impl<T> Sign<T> {
    fn new(comes: u64, goes: u64) -> Self {
        let glide = Glide::uneven(Duration::from_millis(comes), Duration::from_millis(goes));
        Self { what: None, shown: glide, _over: Task::ready(()) }
    }

    /// `of`: where among the signs this one is.
    fn show(&mut self, what: T, lasts: Duration, of: fn(&mut Signs) -> &mut Self, cx: &mut Context<Controls>)
    where
        T: 'static,
    {
        let now = cx.background_executor().now();
        self.what = Some(what);
        self.shown.turn(true, now);
        self._over = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(lasts).await;
            _ = this.update(cx, |this, cx| {
                of(&mut this.signs).shown.turn(false, cx.background_executor().now());
                cx.notify();
            });
        });
        cx.notify();
    }

    /// At once.
    fn hide(&mut self) {
        self.what = None;
        self._over = Task::ready(());
    }

    /// What is to be drawn, and how much of it shows.
    fn at(&self, now: Instant) -> Option<(&T, f32)> {
        let shown = self.shown.at(now);
        self.what.as_ref().filter(|_| shown > 0. || self.shown.moves(now)).map(|what| (what, shown))
    }
}

pub(super) struct Signs {
    /// The last one stays for as long as it goes.
    cover: Cover,
    covers: Glide,
    /// Its text.
    told: Glide,
    waits: Option<Instant>,
    flash: Sign<(&'static str, SharedString)>,
    level: Sign<Level>,
    skip: Sign<(Side, i64)>,
}

impl Default for Signs {
    fn default() -> Self {
        let ms = Duration::from_millis;
        Self {
            cover: Cover::default(),
            covers: Glide::uneven(ms(0), ms(200)),
            told: Glide::new(ms(200)),
            waits: None,
            flash: Sign::new(60, 240),
            level: Sign::new(0, 0),
            skip: Sign::new(90, 220),
        }
    }
}

impl Signs {
    /// Takes over what the player says. True: something here moves.
    pub fn follow(&mut self, osd: &Osd, now: Instant) -> bool {
        if let Some(cover) = &osd.cover {
            self.cover = cover.clone();
        }
        self.covers.turn(osd.cover.is_some(), now);
        self.told.turn(osd.cover.as_ref().is_some_and(|c| !c.text.is_empty()), now);
        self.waits = if osd.buffering && osd.cover.is_none() { self.waits.or(Some(now)) } else { None };
        // Rings turn.
        osd.cover.is_some()
            || osd.loading
            || self.waits.is_some()
            || [&self.covers, &self.told, &self.flash.shown, &self.skip.shown].iter().any(|g| g.moves(now))
    }
}

/// Lets the pointer through to the video. `middle`: where its middle stands.
/// `sheet`: so much is covered at the foot.
fn centred(what: impl IntoElement, middle: f32, sheet: f32, fit: &Fit) -> Div {
    let half = middle.min(fit.width - middle);
    div().absolute().top_0().h(px(fit.height - sheet)).left(px(middle - half)).w(px(2. * half)).px(px(8.)).flex().items_center().justify_center().child(what)
}

fn disc(id: &'static str, size: f32, shade: f32, st: Style) -> ObservedElement<Stateful<Div>> {
    div()
        .id(id)
        .test_support()
        .flex_none()
        .size(px(size))
        .rounded_full()
        .bg(st.ground.opacity(shade))
        .flex()
        .items_center()
        .justify_center()
}

fn pill(id: &'static str, name: SharedString, st: Style) -> ObservedElement<Stateful<Div>> {
    div()
        .id(id)
        .test_support()
        .role(Role::Status)
        .aria_label(name)
        .rounded(px(24.))
        .bg(st.pill)
        .shadow(vec![BoxShadow { color: st.shadow, offset: point(px(0.), px(4.)), blur_radius: px(16.), spread_radius: px(0.), inset: false }])
}

/// A ring with an arc on it that grows and shrinks while it turns (PLY-140).
pub(super) fn ring(size: f32, now: Instant, still: bool, st: Style) -> impl IntoElement {
    static BEGAN: LazyLock<Instant> = LazyLock::new(Instant::now);
    let t = if still { 400. } else { now.saturating_duration_since(*BEGAN).as_secs_f64() * 1000. };
    let (cycle, phase) = ((t / 1333.).floor(), (t % 1333.) / 1333.);
    let sweep = 60. + 210. * (0.5 - 0.5 * (phase * TAU).cos());
    let start = (t * 360. / 1568. + cycle * 270.) % 360.;
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let (radius, thick) = (size * 20. / 48., (size / 12.).max(2.));
            let whole = Bounds::centered_at(bounds.center(), gpui_kit::size(px(radius * 2. + thick), px(radius * 2. + thick)));
            window.paint_quad(outline(whole, white().opacity(0.12), BorderStyle::Solid).border_widths(px(thick)).corner_radii(px(radius + thick / 2.)));
            let at = |degrees: f64| {
                let angle = degrees.to_radians();
                bounds.center() + point(px(radius * angle.cos() as f32), px(radius * angle.sin() as f32))
            };
            let mut arc = PathBuilder::stroke(px(thick));
            arc.move_to(at(start));
            arc.arc_to(point(px(radius), px(radius)), px(0.), sweep > 180., true, at(start + sweep));
            if let Ok(arc) = arc.build() {
                window.paint_path(arc, st.accent);
            }
            for end in [start, start + sweep] {
                let end = Bounds::centered_at(at(end), gpui_kit::size(px(thick), px(thick)));
                window.paint_quad(fill(end, st.accent).corner_radii(px(thick / 2.)));
            }
        },
    )
    .size(px(size))
}

impl Controls {
    /// An icon, a text or both, for so long.
    pub fn flash(&mut self, icon: &'static str, text: SharedString, lasts: Duration, cx: &mut Context<Self>) {
        self.signs.level.hide();
        self.signs.flash.show((icon, text), lasts, |s| &mut s.flash, cx);
    }

    pub fn level(&mut self, level: Level, cx: &mut Context<Self>) {
        // The slider under the pointer shows it already.
        if self.over_controls() && level.icon.starts_with("volume") {
            return;
        }
        self.signs.flash.hide();
        self.signs.level.show(level, LEVEL, |s| &mut s.level, cx);
    }

    /// How far it went since the first press of this run.
    pub fn skipped(&mut self, side: Side, secs: i64, lasts: Duration, cx: &mut Context<Self>) {
        self.signs.skip.show((side, secs), lasts, |s| &mut s.skip, cx);
    }

    /// What lies right on the video: under the controls.
    pub(super) fn signs_under(&self, fit: &Fit, cx: &Context<Self>) -> Vec<AnyElement> {
        let st = self.style;
        let (signs, now, still) = (&self.signs, cx.background_executor().now(), cx.reduce_motion());
        let mut all: Vec<_> = self.offers_dim(now).into_iter().collect();
        let covers = signs.covers.at(now);
        if covers > 0. {
            let cover = &signs.cover;
            let told = signs.told.at(now);
            let text = (told > 0. && !cover.text.is_empty()).then(|| {
                let wide = (fit.width - 48.).min(520.);
                div()
                    .id("cover-text")
                    .test_support()
                    .role(Role::Status)
                    .absolute()
                    .top(px(fit.height / 2. + 64.))
                    .left(px((fit.width - wide) / 2.))
                    .w(px(wide))
                    .text_center()
                    .text_size(px(15. * fit.s))
                    .opacity(told)
                    .child(cover.text.clone())
            });
            all.push(
                div()
                    .id("cover")
                    .test_support()
                    .absolute()
                    .size_full()
                    .bg(st.ground)
                    .opacity(covers)
                    .child(div().absolute().size_full().child(picture(cover.backdrop.clone(), cover.blurhash.clone())))
                    .child(div().absolute().size_full().bg(st.ground.opacity(0.45)))
                    .child(centred(disc("cover-ring", 96., 0.55, st).child(ring(64., now, still, st)), fit.width / 2., 0., fit))
                    .children(text)
                    .into_any_element(),
            );
        }
        let dim = if self.osd.cover.is_some() { self.osd.dim.min(0.5) } else { self.osd.dim };
        if dim > 0. {
            all.push(div().absolute().size_full().bg(black().opacity(dim)).into_any_element());
        }
        // (Before it says that a title is loading, the engine waited itself.)
        let loads = self.osd.loading && self.osd.cover.is_none();
        if loads || signs.waits.is_some_and(|since| now.saturating_duration_since(since) >= WAIT) {
            all.push(centred(disc("buffering", 80., 0.5, st).child(ring(52., now, still, st)), self.free.middle, self.free.sheet, fit).into_any_element());
        }
        if let Some(((icon, text), shown)) = signs.flash.at(now) {
            let sign = |size| (!icon.is_empty()).then(|| glyph(icon, size, st.text));
            let flash = if text.is_empty() {
                disc("flash", 88., 0.5, st).children(sign(52.)).into_any_element()
            } else {
                pill("flash", text.clone(), st)
                    .flex()
                    .items_center()
                    .justify_center()
                    .h(px(48.))
                    .min_w(px(96.))
                    .px(px(18.))
                    .gap(px(8.))
                    .children(sign(22.))
                    .child(div().min_w_0().max_w(px(420.)).truncate().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(text.clone()))
                    .into_any_element()
            };
            all.push(centred(flash, self.free.middle, self.free.sheet, fit).opacity(shown).into_any_element());
        }
        if let Some((level, _)) = signs.level.at(now) {
            all.push(centred(level_pill(level, st), self.free.middle, self.free.sheet, fit).into_any_element());
        }
        all
    }

    /// A slight mark at the edge it went towards, over the controls. The picture stays free.
    pub(super) fn skip_sign(&self, fit: &Fit, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let (st, s) = (self.style, fit.s);
        let (&(side, secs), shown) = self.signs.skip.at(cx.background_executor().now())?;
        let (high, round) = (px(28. * s), px(14. * s));
        let count = secs.to_string();
        let name = if secs == 1 { tr("ValueOneSecond") } else { tr_with("ValueSeconds", &[&count]) };
        let mark = div()
            .id("skip-sign")
            .test_support()
            .role(Role::Status)
            .aria_label(name)
            .absolute()
            .top(px((fit.height - self.free.sheet) / 2.) - high / 2.)
            .h(high)
            .flex()
            .items_center()
            .gap(px(2. * s))
            .bg(st.ground.opacity(0.5))
            .opacity(shown)
            .text_size(px(13. * s))
            .font_weight(FontWeight::MEDIUM)
            .whitespace_nowrap()
            .text_color(st.text);
        let arrow = |name| glyph(name, 18. * s, st.text);
        let text = tr_with("ValueSecondsShort", &[&count]);
        Some(match side {
            Side::Back => mark.left(px(self.free.taken.0)).rounded_r(round).pl(px(6. * s)).pr(px(12. * s)).child(arrow("keyboard_double_arrow_left")).child(text),
            Side::Forward => mark.right(px(self.free.taken.1)).rounded_l(round).pl(px(12. * s)).pr(px(6. * s)).child(text).child(arrow("keyboard_double_arrow_right")),
        })
    }
}

fn level_pill(level: &Level, st: Style) -> impl IntoElement + use<> {
    let louder = level.mark.is_some() && level.percent > 100. && !level.dimmed;
    let value: SharedString = format!("{}%", level.percent.round()).into();
    let (played, colour) = if level.dimmed { (st.dim.opacity(0.55), st.dim) } else { (st.accent, st.text) };
    let part = level.at.clamp(0., 1.);
    let bar = div().relative().flex_1().h(px(4.)).rounded(px(2.)).bg(st.track);
    let bar = bar.child(div().absolute().left_0().h_full().w(relative(part)).rounded(px(2.)).bg(played)).children(level.mark.map(|mark| {
        div().absolute().left(relative(mark)).ml(px(-1.)).top(px(-2.)).w(px(2.)).h(px(8.)).rounded(px(1.)).bg(st.text.opacity(0.45))
    }));
    let small = |colour: Hsla| div().text_size(px(13.)).text_color(colour);
    pill("level", value.clone(), st)
        .min_w(px(232.))
        .h(px(if louder { 68. } else { 48. }))
        .child(
            div()
                .h(px(48.))
                .pl(px(16.))
                .pr(px(18.))
                .flex()
                .items_center()
                .gap(px(12.))
                .child(glyph(level.icon, 22., st.text))
                .child(bar)
                .child(small(colour).flex_none().min_w(px(26.)).text_right().font_weight(FontWeight::SEMIBOLD).child(value)),
        )
        .children(louder.then(|| small(st.dim).mt(px(-6.)).px(px(20.)).text_center().whitespace_nowrap().child(tr("VolumeLouder"))))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use essefin_engine::settings::ColorStyle;
    use gpui_kit::{Bounds, Pixels, TestAppContext, point, px, size};

    use crate::look::material::on_video;

    use super::super::osd::{Osd, Side};
    use super::super::seen::{open, osd};
    use super::super::style::Style;
    use super::{Cover, Level};

    const VOLUME: Level = Level { icon: "volume_up", percent: 65., at: 0.65, mark: None, dimmed: false };

    fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    fn middle(w: f32, h: f32) -> Bounds<Pixels> {
        Bounds::centered_at(point(px(640.), px(360.)), size(px(w), px(h)))
    }

    fn covered(text: &str) -> Osd {
        Osd { cover: Some(Cover { text: text.to_owned().into(), ..Default::default() }), ..osd() }
    }

    /// No black frame and nothing of the page before. Back works meanwhile.
    #[gpui_kit::test]
    fn the_video_is_covered_until_it_is_there(cx: &mut TestAppContext) {
        let mut s = open(cx, covered(""), 1280., 720.);
        assert_eq!(s.place("cover").unwrap().size, size(px(1280.), px(720.)));
        assert_eq!(s.place("cover-ring").unwrap(), middle(96., 96.));
        assert!(s.place("go-back").is_some() && s.place("cover-text").is_none());
        s.show(covered("Please wait."));
        s.after(250);
        let text = s.place("cover-text").unwrap();
        assert_eq!((text.top(), text.center().x), (px(424.), px(640.)));
        s.show(osd());
        s.after(100);
        assert!(s.place("cover").is_some());
        s.after(150);
        assert!(s.place("cover").is_none());
    }

    #[gpui_kit::test]
    fn a_short_wait_shows_nothing(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 1280., 720.);
        let waiting = || Osd { buffering: true, ..osd() };
        s.show(waiting());
        s.after(250);
        assert!(s.place("buffering").is_none());
        s.show(osd());
        s.after(10);
        // Another wait counts from its own beginning.
        s.show(waiting());
        s.after(250);
        assert!(s.place("buffering").is_none());
        s.after(100);
        assert_eq!(s.place("buffering").unwrap(), middle(80., 80.));
        s.show(osd());
        s.after(10);
        assert!(s.place("buffering").is_none());
        // The engine says so only when a title takes long: no second wait.
        s.show(Osd { loading: true, ..osd() });
        assert_eq!(s.place("buffering").unwrap(), middle(80., 80.));
        // The cover has a ring of its own.
        s.show(Osd { buffering: true, loading: true, ..covered("") });
        assert!(s.place("buffering").is_none());
        s.show(osd());
        assert!(s.place("buffering").is_none());
    }

    #[gpui_kit::test]
    fn an_icon_flashes_large_and_a_text_in_a_pill(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 1280., 720.);
        s.tell(|c, cx| c.flash("pause", "".into(), ms(500), cx));
        assert_eq!(s.place("flash").unwrap(), middle(88., 88.));
        s.after(480);
        assert!(s.place("flash").is_some());
        s.after(30);
        s.after(250);
        assert!(s.place("flash").is_none());
        s.tell(|c, cx| c.flash("speed", "2x".into(), ms(800), cx));
        let pill = s.place("flash").unwrap();
        assert_eq!((pill.size, pill.center()), (size(px(96.), px(48.)), middle(1., 1.).center()));
        let long = "A very long name ".repeat(12);
        s.tell(move |c, cx| c.flash("audiotrack", long.into(), ms(800), cx));
        // 420 of text, the icon and what is around them.
        assert_eq!(s.place("flash").unwrap().size, size(px(486.), px(48.)));
        s.resize(320., 180.);
        let pill = s.place("flash").unwrap();
        assert!(pill.left() >= px(8.) && pill.right() <= px(312.), "{pill:?}");
    }

    /// The second one of a kind stays for its own time.
    #[gpui_kit::test]
    fn a_flash_begins_anew(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 1280., 720.);
        s.tell(|c, cx| c.flash("pause", "".into(), ms(500), cx));
        s.after(400);
        s.tell(|c, cx| c.flash("play_arrow", "".into(), ms(500), cx));
        s.after(400);
        s.after(10);
        assert!(s.place("flash").is_some());
        s.after(100);
        s.after(250);
        assert!(s.place("flash").is_none());
    }

    #[gpui_kit::test]
    fn the_level_stays_three_seconds(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 1280., 720.);
        s.tell(|c, cx| c.level(VOLUME, cx));
        assert_eq!((s.place("level").unwrap(), s.name("level")), (middle(232., 48.), "65%".into()));
        s.after(2900);
        s.tell(|c, cx| c.level(Level { percent: 130., at: 0.87, mark: Some(0.67), ..VOLUME }, cx));
        assert_eq!((s.place("level").unwrap(), s.name("level")), (middle(232., 68.), "130%".into()));
        s.after(2900);
        assert!(s.place("level").is_some());
        s.after(200);
        s.after(10);
        assert!(s.place("level").is_none());
    }

    #[gpui_kit::test]
    fn one_sign_at_a_time(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 1280., 720.);
        s.tell(|c, cx| c.level(VOLUME, cx));
        s.tell(|c, cx| c.flash("speed", "2x".into(), ms(800), cx));
        assert!(s.place("level").is_none() && s.place("flash").is_some());
        s.tell(|c, cx| c.level(VOLUME, cx));
        assert!(s.place("level").is_some() && s.place("flash").is_none());
    }

    /// A slight marker at the edge, not something in front of the picture. It says how far.
    #[gpui_kit::test]
    fn a_skip_is_marked_at_the_edge_it_goes_to(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 1280., 720.);
        for style in [Style::material(&on_video(0x0b57d0, ColorStyle::Faithful)), Style::minimal()] {
            s.tell(|c, cx| c.dress(style, cx));
            s.tell(|c, cx| c.skipped(Side::Forward, 30, ms(750), cx));
            s.after(300);
            let mark = s.place("skip-sign").unwrap();
            assert_eq!((mark.right(), mark.center().y), (px(1280.), px(360.)));
            assert!(mark.size.width <= px(80.) && mark.size.height <= px(32.), "{mark:?}");
            assert_eq!(s.name("skip-sign"), "30 seconds");
            s.tell(|c, cx| c.skipped(Side::Back, 10, ms(750), cx));
            assert_eq!(s.place("skip-sign").unwrap().left(), px(0.));
        }
    }

    /// Presses in a row keep it, and it says what they come to.
    #[gpui_kit::test]
    fn a_skip_stays_while_more_come(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 1280., 720.);
        s.tell(|c, cx| c.skipped(Side::Forward, 30, ms(750), cx));
        s.after(700);
        s.tell(|c, cx| c.skipped(Side::Forward, 60, ms(750), cx));
        assert_eq!(s.name("skip-sign"), "60 seconds");
        s.after(700);
        assert!(s.place("skip-sign").is_some());
        s.after(60);
        s.after(230);
        assert!(s.place("skip-sign").is_none());
    }
}
