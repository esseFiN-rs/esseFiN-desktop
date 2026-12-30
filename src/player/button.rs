//! Kurara's button: a glyph in a round field, its name after a moment, no outline (PLY-021 to 026).

use gpui_kit::prelude::*;
use gpui_kit::*;

use super::controls::{Controls, TEXT};
use super::fit::Fit;
use super::osd::{Ask, Side};
use super::glyphs;
use super::style::Style;

const GLYPH: f32 = 24.;

/// What is drawn on it.
#[derive(Clone, Copy)]
pub enum Sign {
    Glyph(&'static str),
    /// An arrow round the seconds it skips.
    Skip(Side, u32),
}

/// What a click asks for. A menu wants to know where the button ends.
#[derive(Clone)]
pub enum Press {
    Ask(Ask),
    Menu(fn(f32) -> Ask),
}

/// Where its name appears.
#[derive(Clone, Copy)]
pub enum Tip {
    /// This far above, so that it does not cover the seek bar.
    Above(f32),
    Below,
}

pub struct Button {
    pub id: &'static str,
    pub sign: Sign,
    pub name: SharedString,
    pub press: Press,
    pub tip: Tip,
    pub usable: bool,
    /// On, as a favourite is.
    pub lit: bool,
    /// A line under the glyph: on, as subtitles are. In Material its field is filled.
    pub line: bool,
    /// The one that plays, in Material: a wide field, round while the video runs (1), and a smaller
    /// square one while it is paused (0).
    pub main: Option<f32>,
}

impl Button {
    pub fn new(id: &'static str, glyph: &'static str, name: SharedString, press: Press, tip: Tip) -> Self {
        Self { id, sign: Sign::Glyph(glyph), name, press, tip, usable: true, lit: false, line: false, main: None }
    }
}

impl Controls {
    pub(super) fn button(&self, b: Button, fit: &Fit, cx: &Context<Self>) -> impl IntoElement + use<> {
        let st = self.style;
        let (s, side) = (fit.s, fit.button());
        let over = self.over == Some(b.id) && b.usable;
        let open = self.over_all.as_ref().is_some_and(|m| m.from == b.id);
        let filled = st.material && b.line;
        let colour = match () {
            () if b.main.is_some() => st.on_accent,
            () if filled => st.on_plain,
            () if b.lit && st.material => st.accent,
            () if b.lit || over || open => st.text,
            () => st.icon,
        };
        // Its place, its field, and how round that is.
        let (place, field, round) = match b.main {
            Some(runs) => {
                let (wide, high) = fit.play();
                ((wide, high), (high + (wide - high) * runs, high), high * (0.33 + 0.17 * runs))
            }
            None => ((side, side), (side - 4. * s, side - 4. * s), side),
        };
        let sign = match b.sign {
            Sign::Glyph(name) => glyph(name, GLYPH * s, colour).into_any_element(),
            Sign::Skip(side, seconds) => skip(side, seconds, GLYPH * s, colour).into_any_element(),
        };
        let (id, press) = (b.id, b.press);
        let edge = self.edge(id);
        let measured = edge.clone();
        let handle = self.handle(id, cx);
        div()
            .id(id)
            .group(id)
            .test_support()
            .role(Role::Button)
            .aria_label(b.name.clone())
            .aria_disabled(!b.usable)
            .relative()
            .flex_none()
            .w(px(place.0))
            .h(px(place.1))
            .flex()
            .items_center()
            .justify_center()
            .when(!b.usable, |d| d.opacity(0.38))
            .child(canvas(move |bounds, _, _| measured.set(f32::from(bounds.right())), |_, _, _, _| ()).absolute().size_full())
            .child(
                div()
                    .id("field")
                    .w(px(field.0))
                    .h(px(field.1))
                    .rounded(px(round))
                    .flex()
                    .items_center()
                    .justify_center()
                    .map(|d| match () {
                        () if b.main.is_some() => d.bg(st.accent).group_hover(id, |d| d.bg(st.accent_hover)).group_active(id, |d| d.bg(st.accent_press)),
                        () if open => d.bg(st.press),
                        () if filled => d.bg(st.plain).group_hover(id, |d| d.bg(st.plain_hover)),
                        () if b.usable => d.group_hover(id, |d| d.bg(st.hover)).group_active(id, |d| d.bg(st.press)),
                        () => d,
                    })
                    .child(sign),
            )
            .when(b.line && !st.material, |d| {
                let (width, top) = (18. * s, side / 2. + GLYPH * s / 2. + 1.);
                d.child(div().absolute().left(px((side - width) / 2.)).top(px(top)).w(px(width)).h(px(2.)).rounded(px(1.)).bg(st.accent))
            })
            .children(self.tip(id, b.name, b.tip, side))
            .when(b.usable, |d| {
                d.cursor_pointer()
                    .track_focus(&handle)
                    .focus_visible(|d| d.rounded_full().border_2().border_color(st.accent))
                    // The keys stay with the player.
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.no_tip(cx);
                        cx.emit(match &press {
                            Press::Ask(ask) => ask.clone(),
                            Press::Menu(ask) => ask(edge.get()),
                        });
                    }))
            })
            .on_hover(cx.listener(move |this, over: &bool, _, cx| this.hover(id, *over, cx)))
    }

    /// The name of what the pointer rests on, kept inside the window.
    pub(super) fn tip(&self, id: &'static str, name: SharedString, tip: Tip, side: f32) -> Option<impl IntoElement + use<>> {
        (self.tip && self.over == Some(id) && !name.is_empty()).then(|| {
            let (anchor, y) = match tip {
                Tip::Above(lift) => (Anchor::BottomCenter, -4. - lift),
                Tip::Below => (Anchor::TopCenter, side + 4.),
            };
            div().absolute().top_0().left(relative(0.5)).w(px(0.)).child(hung(anchor, y, bubble(name, None, self.style)))
        })
    }
}

/// A name beside what it belongs to. `width`: it is longer than the window, and takes some lines.
pub fn bubble(name: SharedString, width: Option<f32>, st: Style) -> impl IntoElement {
    div()
        .id("tip")
        .test_support()
        .px(px(10.))
        .py(px(5.))
        .rounded(px(6.))
        .bg(st.spot)
        .text_color(st.text)
        .text_size(px(13.))
        .line_height(relative(TEXT))
        .map(|d| match width {
            Some(width) => d.w(px(width)),
            None => d.whitespace_nowrap(),
        })
        .shadow(vec![BoxShadow { color: st.shadow, offset: point(px(0.), px(4.)), blur_radius: px(12.), spread_radius: px(0.), inset: false }])
        .child(name)
}

/// Hangs `what` over or under this place, inside the window and 8 px from its sides. (The toolkit's
/// own margin counts only for what would stick out.)
pub fn hung(anchor: Anchor, y: f32, what: impl IntoElement) -> impl IntoElement {
    anchored()
        .position_mode(AnchoredPositionMode::Local)
        .anchor(anchor)
        .position(point(px(0.), px(y)))
        .snap_to_window()
        .child(div().px(px(8.)).child(what))
}

pub fn glyph(name: &str, size: f32, colour: Hsla) -> impl IntoElement + use<> {
    glyph_like_text(name, size).text_color(colour)
}

/// In the colour of the text around it.
pub fn glyph_like_text(name: &str, size: f32) -> Div {
    let sign: SharedString = glyphs::glyph(name).map(String::from).unwrap_or_default().into();
    div().flex_none().size(px(size)).font_family(glyphs::FAMILY).text_size(px(size)).line_height(px(size)).child(sign)
}

/// Three quarters of a circle with an arrowhead, round the seconds. Drawn in a field of 24 × 24:
/// the circle has its centre at 12, 13 and a radius of 8.5.
fn skip(side: Side, seconds: u32, size: f32, colour: Hsla) -> impl IntoElement + use<> {
    let forward = side == Side::Forward;
    let arrow = canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let unit = size / 24.;
            // Back is forward in a mirror.
            let at = |x: f32, y: f32| bounds.origin + point(px(if forward { x } else { 24. - x } * unit), px(y * unit));
            let width = px(size / 12.);
            let mut line = PathBuilder::stroke(width);
            line.move_to(at(12., 4.5));
            line.arc_to(point(px(8.5 * unit), px(8.5 * unit)), px(0.), true, !forward, at(19.36, 8.75));
            let mut head = PathBuilder::fill();
            head.move_to(at(11.5, 1.2));
            head.line_to(at(15.9, 4.5));
            head.line_to(at(11.5, 7.8));
            head.close();
            for path in [line.build(), head.build()].into_iter().flatten() {
                window.paint_path(path, colour);
            }
            // The far end is round.
            window.paint_quad(fill(Bounds::centered_at(at(19.36, 8.75), gpui_kit::size(width, width)), colour).corner_radii(width / 2.));
        },
    );
    let digits = size * 8.5 / 24.;
    div().relative().flex_none().size(px(size)).child(arrow.absolute().size_full()).when(seconds > 0 && seconds < 100, |d| {
        d.child(
            div()
                .absolute()
                .left_0()
                .w_full()
                .top(px(size * 13.4 / 24. - digits * TEXT / 2.))
                .text_center()
                .text_size(px(digits))
                .line_height(relative(TEXT))
                .font_weight(FontWeight::BOLD)
                .text_color(colour)
                .child(seconds.to_string()),
        )
    })
}

