//! Moving the subtitles by hand: a field and a slider at the top right, where no subtitle is
//! (PLY-181, 182). It comes and goes with the controls.

use essefin_engine::video::player::rules::parse_offset_text;
use gpui_kit::component::input::InputEvent;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::button::{Button, Press, Tip, bubble, hung};
use super::controls::{Controls, TEXT};
use super::field::Field;
use super::fit::Fit;
use super::osd::Ask;
use super::rail::{Rail, dot, grip, piece};
use crate::words::tr;

const WIDE: f32 = 440.;
const PAD: f32 = 12.;
const FIELD: f32 = 36.;
const GAP: f32 = 8.;
const SLIDER: f32 = 28.;
const HIGH: f32 = 2. * PAD + FIELD + GAP + SLIDER;
/// Before the slider begins and after it ends: the knob does not leave it.
const INSET: f32 = 8.;
/// One press of an arrow key.
pub(super) const STEP: f32 = 0.1;

/// "+0.5 s", as the engine writes it.
fn text(secs: f64) -> SharedString {
    if secs == 0. { "0 s".into() } else { format!("{secs:+} s").into() }
}

/// In tenths.
fn tenths(secs: f64) -> f64 {
    // (No minus before a zero.)
    (secs * 10.).round() / 10. + 0.
}

impl Controls {
    /// It is there, and seen.
    pub(super) fn shifts(&self) -> bool {
        self.osd.shift.is_some() && self.shown()
    }

    /// Its left edge, the top, how wide it is, and how many times as large as usual.
    fn shift_place(&self, fit: &Fit) -> (f32, f32, f32, f32) {
        let (edge, end) = (fit.edge(), fit.width - self.free.list);
        let k = fit.grown(WIDE, HIGH).min((end - 2. * edge) / WIDE).max(1.);
        let width = (fit.width - 2. * edge).min(WIDE * k);
        ((end - width - edge).max(edge), (76. * fit.s).min(fit.height - HIGH * k - edge).max(8.), width, k)
    }

    /// How much of the right it takes from a sign so high in the middle of the window.
    pub(super) fn shift_takes(&self, fit: &Fit) -> f32 {
        let (left, top, _, k) = self.shift_place(fit);
        let covers = top + HIGH * k + 8. > fit.height / 2. - 80. * fit.s;
        if self.shifts() && covers && left >= 320. { fit.width - left } else { 0. }
    }

    /// Before each frame: its field comes and goes with it.
    pub(super) fn follow_shift(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let there = self.shifts();
        match (self.osd.shift.as_ref().filter(|_| there), &mut self.shift) {
            (Some(shift), Some(field)) => field.give(&shift.text, window, cx),
            (Some(shift), None) => {
                let (text, st) = (shift.text.clone(), self.style);
                self.shift = Some(Field::new(text, SharedString::default(), st, Self::shift_typed, window, cx));
            }
            (None, Some(_)) => {
                if self.shift.take().is_some_and(|field| field.has_keys(window, cx)) {
                    let focus = self.presence.focus.clone();
                    window.focus(&focus, cx);
                }
            }
            (None, None) => {}
        }
    }

    fn shift_typed(&mut self, event: &InputEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.activity(cx);
        let (InputEvent::PressEnter { .. }, Some(field)) = (event, &self.shift) else { return };
        match parse_offset_text(&field.text(cx)) {
            Some(secs) => cx.emit(Ask::Shift(secs)),
            None => field.back(window, cx),
        }
    }

    /// The seconds at this part of the slider.
    pub(super) fn shift_at(&self, part: f32) -> Option<f64> {
        let limit = self.osd.shift.as_ref()?.limit;
        Some(tenths((f64::from(part) * 2. - 1.) * limit))
    }

    /// One step earlier or later.
    pub(super) fn shift_by(&self, step: f32) -> Option<f64> {
        Some(tenths(self.osd.shift.as_ref()?.secs + f64::from(step)))
    }

    pub(super) fn shift_panel(&self, fit: &Fit, window: &Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let (st, shift, field) = (self.style, self.osd.shift.as_ref()?, self.shift.as_ref()?);
        let (left, top, width, k) = self.shift_place(fit);
        let name = tr("SubTiming");
        let close = Button::new("shift-close", "close", tr("ButtonClose"), Press::Ask(Ask::ShiftDone), Tip::Below);
        let small = Fit { s: k, panel: true, ..*fit };
        let head = h_flex()
            .h(px(FIELD * k))
            .gap(px(GAP * k))
            .child(div().flex_none().text_size(px(15. * k)).font_weight(FontWeight::SEMIBOLD).child(name.clone()))
            .child(field.draw("shift-text", name.clone(), (FIELD * k, 15. * k), None, st, field.has_keys(window, cx)).test_support().aria_value(field.text(cx)).flex_1().min_w_0())
            .child(self.button(close, &small, cx));

        let part = |secs: f64| ((secs / shift.limit.max(1.) + 1.) / 2.).clamp(0., 1.) as f32;
        let at = self.held(Rail::Shift).unwrap_or(part(shift.secs));
        let shown = self.held(Rail::Shift).or(self.over_shift).and_then(|part| self.shift_at(part).map(|secs| (part, text(secs))));
        let rail = canvas(
            |_, _, _| (),
            move |field, _, window, _| {
                let size = size(field.size.width - px(2. * INSET * k), px(4. * k));
                let bar = Bounds::new(point(field.left() + px(INSET * k), field.center().y - size.height / 2.), size);
                // From the middle, where nothing is moved.
                let zero = fill(Bounds::centered_at(bar.center(), gpui_kit::size(px(2. * k), px(10. * k))), st.text.opacity(0.45));
                let knob = if st.material {
                    let centre = point(bar.left() + bar.size.width * at, bar.center().y);
                    fill(Bounds::centered_at(centre, gpui_kit::size(px(4. * k), px(20. * k))), st.accent).corner_radii(px(2. * k))
                } else {
                    dot(bar, at, 14. * k, st.accent)
                };
                let quads = [piece(bar, 0., 1., st.track), piece(bar, at.min(0.5), at.max(0.5), st.accent), Some(zero), Some(knob)];
                for quad in quads.into_iter().flatten() {
                    window.paint_quad(quad);
                }
            },
        );
        let slider = div()
            .id("shift-slider")
            .test_support()
            .role(Role::Slider)
            .aria_label(name.clone())
            .aria_numeric_value(shift.secs)
            .aria_min_numeric_value(-shift.limit)
            .aria_max_numeric_value(shift.limit)
            .relative()
            .w_full()
            .h(px(SLIDER * k))
            .track_focus(&self.handle("shift-slider", cx))
            .focus_visible(|d| d.rounded(px(6.)).border_2().border_color(st.accent))
            .child(rail.absolute().size_full())
            .child(grip(Rail::Shift, INSET * k, &cx.entity()))
            .children(shown.map(|(part, text)| {
                let bubble = div().id("shift-bubble").test_support().aria_label(text.clone()).child(bubble(text, None, st));
                let left = INSET * k + (width - (28. + 2. * INSET) * k) * part;
                div().absolute().top_0().left(px(left)).w(px(0.)).child(hung(Anchor::TopCenter, SLIDER * k + 2., bubble))
            }));
        let shadow = BoxShadow { color: st.shadow, offset: point(px(0.), px(8.)), blur_radius: px(24.), spread_radius: px(0.), inset: false };
        Some(
            v_flex()
                .id("shift")
                .test_support()
                .role(Role::Group)
                .aria_label(name)
                .absolute()
                .left(px(left))
                .top(px(top))
                .w(px(width))
                .h(px(HIGH * k))
                .py(px(PAD * k - 1.))
                .pl(px(16. * k - 1.))
                .pr(px(PAD * k - 1.))
                .gap(px(GAP * k))
                .rounded(px(st.corner))
                .border_1()
                .border_color(st.line)
                .bg(st.panel)
                .shadow(vec![shadow])
                .line_height(relative(TEXT))
                .occlude()
                .on_click(cx.listener(|_, _, _, cx| cx.emit(Ask::Active)))
                .on_scroll(|_, _, cx| cx.stop_propagation())
                .on_hover(cx.listener(|this, over: &bool, _, _| this.presence.on_card = *over))
                .child(head)
                .child(slider),
        )
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{TestAppContext, px};

    use super::super::osd::{Ask, Osd, Shift};
    use super::super::seen::{Seen, open, osd};

    fn moved(secs: f64, text: &str, limit: f64) -> Osd {
        Osd { shift: Some(Shift { secs, text: text.to_owned().into(), limit }), ..osd() }
    }

    /// The seconds that were asked for.
    fn asked(s: &Seen) -> Vec<f64> {
        s.asked().iter().filter_map(|a| if let Ask::Shift(secs) = a { Some(*secs) } else { None }).collect()
    }

    fn typed(s: &mut Seen) -> String {
        s.t.cx.update(|window, _| window.find("shift-text").value().unwrap_or_default().to_owned())
    }

    #[gpui_kit::test]
    fn it_stands_where_no_subtitle_is(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 1280., 720.);
        assert!(s.place("shift").is_none());
        s.show(moved(0.5, "+0.5 s", 30.));
        let at = s.place("shift").unwrap();
        assert_eq!((at.top(), at.right(), at.size.width), (px(76.), px(1256.), px(440.)));
        assert_eq!((s.name("shift"), typed(&mut s)), ("Subtitle timing".into(), "+0.5 s".into()));
        // It has room in a small window too, and never leaves it.
        s.resize(320., 180.);
        let at = s.place("shift").unwrap();
        assert!(at.left() >= px(16.) && at.right() <= px(304.) && at.bottom() <= px(180.), "{at:?}");
        s.press("shift-close");
        assert!(matches!(s.asked()[..], [Ask::ShiftDone]));
    }

    /// With larger controls it is larger, as far as half of the window is free beside it.
    #[gpui_kit::test]
    fn it_grows_with_the_controls(cx: &mut TestAppContext) {
        let mut s = open(cx, moved(0.5, "+0.5 s", 30.), 1280., 720.);
        let mut of = |w, h, wish| {
            s.tell(|c, cx| c.size(wish, cx));
            s.resize(w, h);
            let (at, slider, close) = (s.place("shift").unwrap(), s.place("shift-slider").unwrap(), s.place("shift-close").unwrap());
            assert!(at.left() >= px(0.) && at.right() <= px(w) && at.bottom() <= px(h) && slider.bottom() <= at.bottom() && close.right() <= at.right(), "{w} × {h}: {at:?}");
            [at.size.width, at.size.height, slider.size.height, close.size.height].map(f32::from)
        };
        let usual = of(1280., 720., 1.);
        assert_eq!(usual, [440., 96., 28., 40.]);
        for (w, h, wish, times) in [(1280., 720., 1.25, 1.25), (1280., 720., 1.5, 640. / 440.), (2560., 1440., 1.5, 1.5), (640., 360., 1.5, 1.)] {
            let now = of(w, h, wish);
            assert!(now.into_iter().zip(usual).all(|(now, usual)| (now - usual * times).abs() < 0.6), "{w} × {h}, {wish}: {now:?}");
        }
        // The pointer on the slider means the same place.
        of(1920., 1080., 1.5);
        let (from, to) = (s.at("shift-slider", 0.5), s.at("shift-slider", 0.75));
        s.pull(from, to);
        assert!((asked(&s)[0] - 15.).abs() < 0.6);
    }

    #[gpui_kit::test]
    fn it_goes_with_the_controls(cx: &mut TestAppContext) {
        let mut s = open(cx, moved(0., "0 s", 30.), 1280., 720.);
        assert!(s.place("shift").is_some());
        s.after(3100);
        s.after(1000);
        assert!(s.place("shift").is_none());
        s.tell(|c, cx| c.activity(cx));
        s.after(500);
        assert!(s.place("shift").is_some());
    }

    #[gpui_kit::test]
    fn the_slider_goes_in_tenths(cx: &mut TestAppContext) {
        let mut s = open(cx, moved(0., "0 s", 30.), 1280., 720.);
        let (middle, to) = (s.at("shift-slider", 0.5), s.at("shift-slider", 0.75));
        s.pull(middle, to);
        let there = asked(&s);
        assert_eq!(there.len(), 1, "when it is let go");
        assert!((there[0] - 15.).abs() < 0.6 && ((there[0] * 10.).round() / 10. - there[0]).abs() < 1e-9, "{there:?}");
        // While it is held, it says where it would go.
        s.to(middle, false);
        s.t.cx.simulate_mouse_down(middle, gpui_kit::MouseButton::Left, gpui_kit::Modifiers::default());
        s.to(to, true);
        assert!(s.name("shift-bubble").starts_with("+15"), "{}", s.name("shift-bubble"));
        let (bubble, slider) = (s.place("shift-bubble").unwrap(), s.place("shift-slider").unwrap());
        assert!(bubble.top() >= slider.bottom(), "it covers no words: {bubble:?}");
        s.t.cx.simulate_mouse_up(to, gpui_kit::MouseButton::Left, gpui_kit::Modifiers::default());
        s.t.cx.run_until_parked();
        asked(&s);
        // Keys on it move by one tenth.
        s.show(moved(0.5, "+0.5 s", 30.));
        s.tell(|_, _| ());
        let page = s.t.page.clone();
        s.t.cx.update(|window, cx| page.update(cx, |c, cx| window.focus(&c.handle("shift-slider", cx), cx)));
        s.t.cx.run_until_parked();
        s.keys("right left");
        assert_eq!(asked(&s).iter().map(|v| (v * 10.).round()).collect::<Vec<_>>(), [6., 4.]);
    }

    #[gpui_kit::test]
    fn seconds_can_be_typed(cx: &mut TestAppContext) {
        let mut s = open(cx, moved(0., "0 s", 30.), 1280., 720.);
        s.press("shift-text");
        assert!(s.t.page.clone().read_with(s.t.cx, |_, _| true));
        s.keys("ctrl-a");
        s.t.cx.simulate_input("-2.4s");
        assert!(asked(&s).is_empty());
        s.keys("enter");
        assert_eq!(asked(&s), [-2.4]);
        // What is no number changes nothing, and what holds comes back.
        s.keys("ctrl-a");
        s.t.cx.simulate_input("soon");
        s.keys("enter");
        assert!(asked(&s).is_empty());
        assert_eq!(typed(&mut s), "0 s");
        // While somebody types, the field keeps what they typed.
        s.keys("ctrl-a");
        s.t.cx.simulate_input("7");
        s.show(Osd { position: "12:06".into(), ..moved(0., "0 s", 30.) });
        assert_eq!(typed(&mut s), "7");
        s.show(moved(1.5, "+1.5 s", 30.));
        assert_eq!(typed(&mut s), "+1.5 s");
    }
}
