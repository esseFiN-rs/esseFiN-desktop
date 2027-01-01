//! The controls in Material: a panel in the colours of the video, floating over its foot. What is on
//! it, and what it does, is the same as on Kurara's; only the drawing is here.

use std::f32::consts::TAU;
use std::sync::LazyLock;
use std::time::Instant;

use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::button::Tip;
use super::controls::Controls;
use super::fit::Fit;
use super::minimal::{SMALL, digits, go_back, over_seek_bar, width_of};
use super::rail::Rail;

const TITLE: f32 = 16.;
/// How much of the video shows through the panel.
const CLEAR: f32 = 0.08;
/// How high the wave goes, up and down, and how long one is. (Both as in sympHH.)
const HIGH: f32 = 3.5;
const LONG: f32 = 28.;
/// It moves on by one in this many seconds.
const TAKES: f32 = 1.4;
/// Between two parts of the bar.
const GAP: f32 = 6.;

/// The parts of a bar from `from` to `to`, parted at each of `cuts` by a gap this wide.
fn stretches(from: f32, to: f32, cuts: &[f32], gap: f32) -> Vec<(f32, f32)> {
    let mut cuts: Vec<f32> = cuts.iter().copied().filter(|at| at + gap / 2. > from && at - gap / 2. < to).collect();
    cuts.sort_by(f32::total_cmp);
    let mut parts = Vec::new();
    let mut begins = from;
    for at in cuts {
        parts.push((begins, at - gap / 2.));
        begins = begins.max(at + gap / 2.);
    }
    parts.push((begins, to));
    parts.retain(|(from, to)| to > from);
    parts
}

impl Controls {
    /// Only what is not on the panel. There is no shade, so the button has a field of its own.
    pub(super) fn floating_top(&self, fit: &Fit, cx: &Context<Self>) -> impl IntoElement + use<> {
        let field = div().rounded_full().bg(self.style.panel.opacity(1. - CLEAR)).occlude().child(self.button(go_back(), fit, cx));
        div().absolute().top(px(fit.margin())).left(px(fit.margin())).child(field)
    }

    /// `part`: how much of the way it has come up.
    pub(super) fn panel(&self, part: f32, fit: &Fit, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (s, st) = (fit.s, self.style);
        let (over, under) = fit.ends();
        let sinks = 12. * (1. - part);
        self.foot_field(cx)
            .left(px(fit.gutter))
            .w(px(fit.width - 2. * fit.gutter))
            .bottom(px(fit.margin() - sinks))
            .px(px(fit.pad()))
            .pt(px(over))
            .pb(px(under))
            .rounded(px(if fit.tiny { 20. } else { 28. * s }))
            .bg(st.panel.opacity(1. - CLEAR))
            .shadow(vec![BoxShadow { color: black().opacity(0.4), offset: point(px(0.), px(6.)), blur_radius: px(24.), spread_radius: px(0.), inset: false }])
            .children(fit.has_head().then(|| self.head(fit, cx)))
            .child(self.bar_line(fit, window, cx))
            .child(self.panel_row(fit, window, cx))
    }

    /// The title, the chapter, and when it ends.
    fn head(&self, fit: &Fit, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (osd, st, s) = (&self.osd, self.style, fit.s);
        let small = |text: &SharedString| div().min_w_0().truncate().text_size(px(SMALL * s)).text_color(st.dim).child(text.clone());
        let names = [&osd.sub, &osd.secondary].into_iter().filter(|text| !text.is_empty());
        let chapter = (!osd.chapter.is_empty() && !fit.narrow)
            .then(|| small(&osd.chapter).id("chapter").test_support().flex_shrink_0().max_w(relative(0.3)));
        let ends = (!osd.ends_at.is_empty() && !fit.narrow).then(|| small(&osd.ends_at).id("ends").test_support().flex_none());
        h_flex()
            .flex_none()
            .h(px(fit.head()))
            .gap(px(14. * s))
            .child(
                h_flex()
                    .id("title")
                    .test_support()
                    .flex_1()
                    .min_w_0()
                    .gap(px(10. * s))
                    .child(div().min_w_0().truncate().text_size(px(TITLE * s)).font_weight(FontWeight::SEMIBOLD).child(osd.title.clone()))
                    .children(names.map(small)),
            )
            .children(chapter)
            .children(ends)
            .children(self.fetching(fit))
            // Under it are the video's own menus, so its name stands over it.
            .children(self.favourite(Tip::Above(0.)).map(|b| self.button(b, fit, cx)))
            .children(self.together(Tip::Above(0.)).map(|b| self.button(b, fit, cx)))
    }

    /// The seek bar between the time and how long it is.
    fn bar_line(&self, fit: &Fit, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (st, s, tip) = (self.style, fit.s, Tip::Above(0.));
        let (position, rest) = self.times();
        // Hardly any room: only where it is. That is also all there is without a length.
        let both = !fit.tiny && !rest.is_empty();
        let wide = [&position, &rest].map(|text| width_of(text, SMALL * s, window)).into_iter().fold(0., f32::max) + 16. * s;
        let first = both.then(|| {
            div()
                .id("position")
                .test_support()
                .flex_none()
                .w(px(wide - 8. * s))
                .text_size(px(SMALL * s))
                .font_weight(FontWeight::SEMIBOLD)
                .font_features(digits())
                .whitespace_nowrap()
                .text_color(st.text)
                .child(position.clone())
        });
        let last = if both { rest } else { position };
        h_flex()
            .flex_none()
            .h(px(fit.seek_bar()))
            .gap(px(8. * s))
            .children(first)
            .child(div().flex_1().min_w_0().child(self.seek_bar(fit, window, cx)))
            .child(self.time_button(last, wide, tip, fit, cx))
    }

    fn panel_row(&self, fit: &Fit, _: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        // (The time is beside the bar.)
        let (fits, tip) = (fit.row((0., 0.), self.osd.has), over_seek_bar(fit));
        let runs = self.wave.at(cx.background_executor().now());
        let [play, back, forward, previous, next] = self.before(&fits, tip);
        let play = play.map(|play| super::button::Button { main: Some(if self.osd.paused { 0. } else { runs.max(0.) }), ..play });
        h_flex()
            .flex_none()
            .h(px(fit.row_height()))
            .children([previous, back, play, forward, next].into_iter().flatten().map(|b| self.button(b, fit, cx).into_any_element()))
            .children(fits.volume.then(|| self.volume(fit, fits.slider, tip, cx)))
            .child(div().flex_1())
            .children(self.after(&fits, tip).into_iter().flatten().map(|b| self.button(b, fit, cx).into_any_element()))
    }

    /// The played part is a wave with gaps at the chapters. It lies flat while the video rests.
    pub(super) fn wave_bar(&self, s: f32, cx: &Context<Self>) -> impl IntoElement + use<> {
        static BEGAN: LazyLock<Instant> = LazyLock::new(Instant::now);
        let (osd, st, now) = (&self.osd, self.style, cx.background_executor().now());
        let (grown, runs) = (self.bar.at(now), self.wave.at(now));
        let travel = if cx.reduce_motion() { 0. } else { now.saturating_duration_since(*BEGAN).as_secs_f32() / TAKES * TAU };
        let held = self.held(Rail::Seek);
        let played = held.or(osd.at);
        let would_play = self.over_bar.filter(|_| held.is_none());
        let (buffered, segments, chapters) = (osd.buffered.clone(), osd.segments.clone(), osd.chapters.clone());
        canvas(
            |_, _, _| (),
            move |field, _, window, _| {
                let (whole, thick) = (f32::from(field.size.width), 4. * s);
                let cuts: Vec<f32> = chapters.iter().chain(segments.iter().flat_map(|(from, to)| [from, to])).map(|at| at * whole).collect();
                let split = played.map_or(0., |at| at * whole);
                // The thumb stands free.
                let begins = if played.is_some() { split + thick / 2. + GAP * s * 0.75 } else { 0. };
                let rest = stretches(begins, whole, &cuts, GAP * s * 0.75);
                let mut flat = |from: f32, to: f32, colour: Hsla| {
                    for (a, b) in &rest {
                        let (from, to) = (a.max(from), b.min(to));
                        if to > from {
                            let part = Bounds::new(point(field.left() + px(from), field.center().y - px(thick / 2.)), size(px(to - from), px(thick)));
                            window.paint_quad(fill(part, colour).corner_radii(px((thick / 2.).min((to - from) / 2.))));
                        }
                    }
                };
                flat(0., whole, st.track);
                buffered.iter().for_each(|(from, to)| flat(from * whole, to * whole, st.buffered));
                segments.iter().for_each(|(from, to)| flat(from * whole, to * whole, st.segment));
                if let Some(to) = would_play {
                    flat(0., to * whole, st.would_play);
                }
                let Some(_) = played else { return };
                let place = |x: f32| {
                    let up = (x / (LONG * s) * TAU - travel).sin() * HIGH * s * runs;
                    point(field.left() + px(x), field.center().y + px(up))
                };
                // Its ends are round, and reach over by half its width.
                let ends = split - thick / 2. - GAP * s * 0.75;
                for (from, to) in stretches(thick / 2., ends, &cuts, GAP * s * 0.75 + thick) {
                    let options = StrokeOptions { line_width: thick, line_cap: LineCap::Round, ..Default::default() };
                    let mut line = PathBuilder::default().with_style(PathStyle::Stroke(options));
                    line.move_to(place(from));
                    let mut x = from;
                    while x < to {
                        x = (x + 2.).min(to);
                        line.line_to(place(x));
                    }
                    if let Ok(line) = line.build() {
                        window.paint_path(line, st.accent);
                    }
                }
                let thumb = size(px(thick), px((18. + 6. * grown) * s));
                let thumb = Bounds::centered_at(point(field.left() + px(split), field.center().y), thumb);
                window.paint_quad(fill(thumb, st.accent).corner_radii(px(thick / 2.)));
            },
        )
        .size_full()
    }
}

#[cfg(test)]
mod tests {
    use std::mem::discriminant;

    use essefin_engine::settings::ColorStyle;
    use gpui_kit::{Modifiers, TestAppContext, px};

    use super::super::osd::{Ask, Osd};
    use super::super::seen::{Seen, open, osd};
    use super::super::style::Style;
    use super::stretches;
    use crate::look::material::on_video;

    const ROW: [&str; 12] = ["previous", "back", "play", "forward", "next", "volume", "tracks", "subtitles", "reset", "settings", "mini", "fullscreen"];
    const RED: u32 = 0xb3261e;
    const FAITHFUL: ColorStyle = ColorStyle::Faithful;

    fn dressed(cx: &mut TestAppContext, osd: Osd, w: f32, h: f32) -> Seen<'_> {
        let mut s = open(cx, osd, w, h);
        s.tell(|c, cx| c.dress(Style::material(&on_video(RED, FAITHFUL)), cx));
        s
    }

    /// Neither look lacks something the other has.
    #[gpui_kit::test]
    fn both_looks_ask_for_the_same(cx: &mut TestAppContext) {
        let ids = ["go-back", "favourite", "play", "back", "forward", "previous", "next", "time", "tracks", "subtitles", "reset", "settings", "mini", "fullscreen", "volume-button"];
        let mut s = open(cx, osd(), 1280., 720.);
        let each = |s: &mut Seen| ids.map(|id| {
            s.press(id);
            (id, s.name(id), s.asked().iter().filter(|a| !matches!(a, Ask::Look(_))).map(discriminant).collect::<Vec<_>>())
        });
        let kuraras = each(&mut s);
        s.tell(|c, cx| c.dress(Style::material(&on_video(RED, FAITHFUL)), cx));
        let ours = each(&mut s);
        for (a, b) in kuraras.iter().zip(&ours) {
            assert_eq!((a.0, a.2.len(), &a.2), (b.0, 1, &b.2));
            // (The time stands at both ends of the bar here.)
            assert!(a.1 == b.1 || a.0 == "time", "{a:?} {b:?}");
        }
        // Pulling the bar does the same as well.
        let (from, to) = (s.at("seek", 0.25), s.at("seek", 0.75));
        s.pull(from, to);
        assert!(s.asked().contains(&Ask::SeekTo(0.75)));
        let half = s.at("volume-slider", 0.5);
        s.t.cx.simulate_click(half, Modifiers::default());
        assert_eq!(s.asked().last(), Some(&Ask::Volume(0.5)));
    }

    #[gpui_kit::test]
    fn the_panel_floats_over_the_foot_of_the_video(cx: &mut TestAppContext) {
        let mut s = dressed(cx, osd(), 1280., 720.);
        let panel = s.place("controls").unwrap();
        assert_eq!((panel.left(), panel.right(), panel.bottom()), (px(80.), px(1200.), px(704.)));
        assert_eq!(s.row(&ROW), ROW);
        let (title, bar, play) = (s.place("title").unwrap(), s.place("seek").unwrap(), s.place("play").unwrap());
        assert!(panel.top() <= title.top() && title.bottom() <= bar.top() && bar.bottom() <= play.top() && play.bottom() <= panel.bottom());
        // In front of the bar the place, behind it how long it is.
        let (position, time) = (s.place("position").unwrap(), s.place("time").unwrap());
        assert!(position.right() <= bar.left() && bar.right() <= time.left() && time.right() <= panel.right());
        // It has the chapter, and when it ends.
        s.show(Osd { ends_at: "Ends at 19:48".into(), ..osd() });
        assert!(s.place("chapter").is_some() && s.place("ends").is_some());
    }

    /// Whatever the size and however long the names, nothing leaves the panel or lies on another.
    #[gpui_kit::test]
    fn nothing_overlaps_at_any_size(cx: &mut TestAppContext) {
        let long = "A very long name ".repeat(12);
        let long = Osd { title: long.clone().into(), sub: long.clone().into(), chapter: long.into(), ends_at: "Ends at 19:48".into(), ..osd() };
        let mut s = dressed(cx, long, 1280., 720.);
        for (w, h) in [(213., 120.), (320., 180.), (479., 270.), (640., 360.), (900., 506.), (1384., 1077.), (2560., 1440.)] {
            s.resize(w, h);
            let panel = s.place("controls").unwrap();
            assert!(panel.left() >= px(0.) && panel.right() <= px(w) && panel.bottom() <= px(h), "{w} × {h}: {panel:?}");
            let mut before = panel.left();
            for id in s.row(&ROW) {
                let b = s.place(id).unwrap();
                assert!(b.left() >= before - px(0.5) && b.right() <= panel.right() + px(0.5) && b.bottom() <= panel.bottom() + px(0.5), "{id} at {w} × {h}: {b:?}, the one before ends at {before:?}");
                before = b.right();
            }
            let (title, bar) = (s.place("title").unwrap(), s.place("seek").unwrap());
            assert!(title.right() <= px(w) && title.bottom() <= bar.top(), "{w} × {h}: {title:?}, {bar:?}");
            assert!(bar.size.width > px(60.), "{w} × {h}: {bar:?}");
            let back = s.place("go-back").unwrap();
            assert!(back.bottom() <= panel.top(), "{w} × {h}: {back:?}, {panel:?}");
        }
    }

    /// The same leave first as in Kurara's row.
    #[gpui_kit::test]
    fn a_narrow_window_keeps_what_matters_most(cx: &mut TestAppContext) {
        let mut s = dressed(cx, osd(), 320., 240.);
        assert_eq!(s.row(&ROW), ["play", "volume", "tracks", "subtitles", "settings", "fullscreen"]);
        s.resize(400., 300.);
        assert_eq!(s.row(&ROW), ["previous", "play", "next", "volume", "tracks", "subtitles", "settings", "fullscreen"]);
        s.resize(700., 400.);
        assert_eq!(s.row(&ROW), ROW);
    }

    #[gpui_kit::test]
    fn menus_and_cards_stand_over_the_panel(cx: &mut TestAppContext) {
        let mut s = dressed(cx, osd(), 1280., 720.);
        let panel = s.place("controls").unwrap();
        s.tell(|c, cx| c.show(Osd { skip: Some(super::super::Skip { text: "Skip Intro".into(), serial: 1, lasts: None }), ..osd() }, cx));
        s.after(400);
        let skip = s.place("skip-now").unwrap();
        assert!(skip.bottom() <= panel.top() && skip.right() <= panel.right(), "{skip:?} {panel:?}");
        let rows = vec![super::super::menu::Row { id: "a".into(), name: "A".into(), ..Default::default() }];
        let right = f32::from(s.place("settings").unwrap().right());
        s.t.cx.update(|window, cx| s.t.page.update(cx, |c, cx| c.open_menu("Settings".into(), rows, "settings", right, window, cx)));
        s.t.cx.run_until_parked();
        let menu = s.place("menu").unwrap();
        assert!(menu.bottom() <= panel.top() && menu.right() <= panel.right(), "{menu:?} {panel:?}");
    }

    /// The wave runs while the video does, and lies down when it pauses or is moved.
    #[gpui_kit::test]
    fn the_wave_lies_flat_while_paused(cx: &mut TestAppContext) {
        let mut s = dressed(cx, osd(), 1280., 720.);
        let runs = |s: &mut Seen| s.t.page.read_with(s.t.cx, |c, _| c.wave.on());
        s.after(400);
        assert!(runs(&mut s));
        s.show(Osd { paused: true, ..osd() });
        s.after(10);
        assert!(!runs(&mut s));
        s.show(osd());
        s.after(10);
        assert!(runs(&mut s));
        s.show(Osd { buffering: true, ..osd() });
        s.after(10);
        assert!(!runs(&mut s));
    }

    #[test]
    fn a_bar_is_parted_at_its_chapters() {
        assert_eq!(stretches(0., 100., &[], 4.), [(0., 100.)]);
        assert_eq!(stretches(0., 100., &[40., 70.], 4.), [(0., 38.), (42., 68.), (72., 100.)]);
        // In any order; and one at the very end parts nothing.
        assert_eq!(stretches(10., 60., &[70., 40., 10.5, 59.], 4.), [(12.5, 38.), (42., 57.)]);
        assert_eq!(stretches(50., 50., &[], 4.), []);
    }

    /// Whatever the colour of the video: light text on a dark panel, for it lies over a video.
    #[test]
    fn its_colours_come_from_the_video() {
        let (red, blue) = (Style::material(&on_video(RED, FAITHFUL)), Style::material(&on_video(0x0b57d0, FAITHFUL)));
        assert_ne!(red.accent, blue.accent);
        for st in [red, blue] {
            assert!(st.panel.l < 0.25 && st.text.l > 0.8 && st.material, "{st:?}");
        }
        assert!(!Style::minimal().material);
    }
}
