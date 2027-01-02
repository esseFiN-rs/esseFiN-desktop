//! Kurara's own controls: a top bar, and at the foot the seek bar over one row of buttons
//! (PLY-012 to 060). `material` lays the same buttons out on its panel.

use essefin_engine::rules::volume;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Sizable as _, h_flex, v_flex};
use gpui_kit::base::ObservedElement;
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::button::{Button, Press, Sign, Tip, hung};
use super::controls::{Controls, TEXT};
use super::fit::{Fit, Row, SLIDER};
use super::osd::{Ask, Bubble, Side, Tile};
use super::rail::{Rail, dot, gap, grip, piece};
use super::style::Style;
use crate::words::{tr, tr_with};

/// Texts, before they grow with the window.
const TITLE: f32 = 18.;
pub(super) const SMALL: f32 = 13.;
const CAPTION: f32 = 12.;
/// Beside the time.
const PAD: f32 = 8.;
/// Over the top bar.
const TOP: f32 = 10.;
/// How wide a preview is.
const PICTURE: f32 = 224.;

/// Digits of one width, so that nothing moves while the time runs.
pub(super) fn digits() -> FontFeatures {
    FontFeatures::new("tnum".parse().map(|tag| (tag, 1)))
}

pub(super) fn width_of(text: &SharedString, size: f32, window: &Window) -> f32 {
    let mut font = window.text_style().font();
    (font.weight, font.features) = (FontWeight::SEMIBOLD, digits());
    let run = TextRun { len: text.len(), font, color: black(), background_color: None, underline: None, strikethrough: None };
    f32::from(window.text_system().shape_line(text.clone(), px(size), &[run], None).width).ceil()
}

/// Names stand above the seek bar, never on it.
pub(super) fn over_seek_bar(fit: &Fit) -> Tip {
    Tip::Above(fit.seek_bar() + (fit.row_height() - fit.button()) / 2.)
}

pub(super) fn go_back() -> Button {
    Button::new("go-back", "arrow_back", named(tr("ButtonBack"), "Esc"), ask(Ask::Back), Tip::Below)
}

/// Its name and its key.
fn named(name: SharedString, key: &str) -> SharedString {
    format!("{name} ({key})").into()
}

fn ask(ask: Ask) -> Press {
    Press::Ask(ask)
}

impl Controls {
    /// Everything over the video, in the look that is on.
    pub(super) fn all(&mut self, fit: &Fit, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let st = self.style;
        let (top, foot) = self.presence.at(cx.background_executor().now());
        let layer = |part: f32| div().absolute().size_full().opacity(part);
        let top = (top > 0.).then(|| {
            let bar = if fit.has_head() { self.floating_top(fit, cx).into_any_element() } else { self.shaded_top(fit, cx).into_any_element() };
            layer(top).child(bar)
        });
        let shift = self.shift_panel(fit, window, cx).filter(|_| foot > 0.).map(|panel| layer(foot).child(panel));
        let foot = (foot > 0.).then(|| {
            let controls = if fit.panel { self.panel(foot, fit, window, cx).into_any_element() } else { self.shaded_foot(fit, window, cx).into_any_element() };
            layer(foot).child(controls)
        });
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .text_color(st.text)
            .line_height(relative(TEXT))
            .children(self.signs_under(fit, cx))
            .children(top)
            .children(self.info_layer())
            .children(foot)
            .children(shift)
            .children(self.finder_layer(fit, cx))
            .children(self.skip_sign(fit, cx))
            .children(self.offers_layer(fit, window, cx))
            .children(self.over_layer(fit, window, cx))
            .children(self.question(fit, cx))
            .children(self.drop_frame(fit))
    }

    fn shaded_top(&self, fit: &Fit, cx: &Context<Self>) -> impl IntoElement + use<> {
        let shade = div().absolute().top_0().left_0().w_full().h(px(128. * fit.s)).child(self.style.top_shade());
        div().absolute().size_full().child(shade).child(self.top_bar(fit, cx))
    }

    fn shaded_foot(&self, fit: &Fit, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (s, foot) = (fit.s, fit.height - fit.controls_top());
        let shade = div().absolute().bottom_0().left_0().w_full().h(px((200. * s).max(foot + 96.))).child(self.style.foot_shade());
        let controls = self
            .foot_field(cx)
            .bottom_0()
            .left_0()
            .w_full()
            .h(px(foot))
            .child(div().px(px(fit.gutter)).child(self.seek_bar(fit, window, cx)))
            .child(self.row(fit, window, cx));
        div().absolute().size_full().child(shade).child(controls)
    }

    /// What the controls at the foot lie on: nothing gets through it to the video.
    pub(super) fn foot_field(&self, cx: &Context<Self>) -> ObservedElement<Stateful<Div>> {
        v_flex()
            .id("controls")
            .test_support()
            .absolute()
            .occlude()
            .on_click(cx.listener(|_, _, _, cx| cx.emit(Ask::Active)))
            .on_scroll(cx.listener(|this, e: &ScrollEvent, _, cx| this.wheel(e, cx)))
    }

    fn top_bar(&self, fit: &Fit, cx: &Context<Self>) -> impl IntoElement + use<> {
        let st = self.style;
        let (osd, s) = (&self.osd, fit.s);
        let (left, right) = fit.top_edges();
        let line = |text: &SharedString, size: f32| div().w_full().truncate().text_size(px(size * s)).child(text.clone());
        // The first line stands in the middle of the buttons. The others only where there is room
        // over the seek bar.
        let above = ((fit.button() - TITLE * s * TEXT) / 2.).max(0.);
        let mut room = fit.controls_top() - TOP - above - TITLE * s * TEXT;
        let mut more = |text: &SharedString, size: f32| {
            room -= if text.is_empty() { 0. } else { 1. + size * s * TEXT };
            (!text.is_empty() && room >= 0.).then(|| line(text, size).text_color(st.dim))
        };
        let (sub, secondary) = (more(&osd.sub, SMALL), more(&osd.secondary, CAPTION));
        h_flex()
            .id("top")
            .absolute()
            .top_0()
            .left_0()
            .w_full()
            .items_start()
            .gap(px(4.))
            .pt(px(TOP))
            .pb(px(6.))
            .pl(px(left))
            .pr(px(right))
            .occlude()
            .on_click(cx.listener(|_, _, _, cx| cx.emit(Ask::Active)))
            .child(self.button(go_back(), fit, cx))
            .child(
                v_flex()
                    .id("title")
                    .test_support()
                    .flex_1()
                    .min_w_0()
                    .gap(px(1.))
                    .pl(px(6.))
                    .pt(px(above))
                    .child(line(&osd.title, TITLE).font_weight(FontWeight::SEMIBOLD))
                    .children(sub)
                    .children(secondary),
            )
            .children(self.fetching(fit))
            .children(self.favourite(Tip::Below).filter(|_| !fit.tiny).map(|b| self.button(b, fit, cx)))
            .children(self.together(Tip::Below).map(|b| self.button(b, fit, cx)))
    }

    pub(super) fn fetching(&self, fit: &Fit) -> Option<impl IntoElement + use<>> {
        let (osd, st) = (&self.osd, self.style);
        (!osd.fetching.is_empty()).then(|| {
            h_flex()
                .flex_none()
                .h(px(fit.button()))
                .gap(px(8.))
                .child(Spinner::new().with_size(px(18.)).color(st.text))
                .child(div().text_size(px(SMALL)).child(osd.fetching.clone()))
        })
    }

    pub(super) fn favourite(&self, tip: Tip) -> Option<Button> {
        self.osd.favourite.map(|on| {
            let (glyph, name) = if on { ("favorite", "Favorite") } else { ("favorite_border", "AddToFavorites") };
            Button { lit: on, ..Button::new("favourite", glyph, tr(name), ask(Ask::ToggleFavourite), tip) }
        })
    }

    /// Only while this player is in a group.
    pub(super) fn together(&self, tip: Tip) -> Option<Button> {
        self.osd.together.then(|| Button { lit: true, ..Button::new("together", "groups", tr("TogetherTitle"), Press::Menu(Ask::Together), tip) })
    }

    pub(super) fn seek_bar(&self, fit: &Fit, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let st = self.style;
        let (osd, s) = (&self.osd, fit.s.min(if st.material { 1.35 } else { 1.15 }));
        let rail = if st.material { 4. * s } else { (4. + 3. * self.bar.at(cx.background_executor().now())) * s };
        let bar = if st.material { self.wave_bar(s, cx).into_any_element() } else { self.thin_bar(rail, s, cx).into_any_element() };
        let bubble = self.over_bar.filter(|_| osd.can_seek && !osd.bubble.time.is_empty()).map(|at| {
            let above = (fit.seek_bar() - rail) / 2. - 14.;
            let preview = preview(&osd.bubble, width_of(&osd.bubble.time, SMALL * fit.k, window), fit.k, st);
            div().absolute().top_0().left(relative(at)).w(px(0.)).child(hung(Anchor::BottomCenter, above, preview))
        });
        div()
            .id("seek")
            .test_support()
            .role(Role::Slider)
            .aria_label(tr("PlayerSeekBar"))
            .aria_numeric_value(f64::from(osd.at.unwrap_or_default()))
            .relative()
            .w_full()
            .h(px(fit.seek_bar()))
            .when(osd.can_seek, |d| d.track_focus(&self.handle("seek", cx)).focus_visible(|d| d.rounded(px(6.)).border_2().border_color(st.accent)))
            .child(div().absolute().size_full().child(bar))
            .when(osd.can_seek, |d| d.child(grip(Rail::Seek, 0., &cx.entity())))
            .children(bubble)
    }

    /// `rail`: how high it is.
    fn thin_bar(&self, rail: f32, s: f32, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (osd, st) = (&self.osd, self.style);
        let grown = self.bar.at(cx.background_executor().now());
        let held = self.held(Rail::Seek);
        let played = held.or(osd.at);
        let would_play = self.over_bar.filter(|_| held.is_none());
        let (buffered, segments, chapters) = (osd.buffered.clone(), osd.segments.clone(), osd.chapters.clone());
        canvas(
            |_, _, _| (),
            move |field, _, window, _| {
                let bar = Bounds::centered_at(field.center(), size(field.size.width, px(rail)));
                let ends = segments.iter().flat_map(|(from, to)| [*from, *to]);
                let quads = piece(bar, 0., 1., st.track)
                    .into_iter()
                    .chain(buffered.iter().filter_map(|(from, to)| piece(bar, *from, *to, st.buffered)))
                    .chain(segments.iter().filter_map(|(from, to)| piece(bar, *from, *to, st.segment)))
                    .chain(ends.filter_map(|at| gap(bar, at, st.gap)))
                    .chain(would_play.and_then(|to| piece(bar, 0., to, st.would_play)))
                    .chain(played.and_then(|to| piece(bar, 0., to, st.accent)))
                    .chain(chapters.iter().filter_map(|at| gap(bar, *at, st.gap)))
                    .chain(played.filter(|_| grown > 0.).map(|at| dot(bar, at, 14. * s * grown, st.accent)));
                for quad in quads.collect::<Vec<_>>() {
                    window.paint_quad(quad);
                }
            },
        )
        .size_full()
    }

    fn row(&self, fit: &Fit, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let st = self.style;
        let (osd, s, tip) = (&self.osd, fit.s, over_seek_bar(fit));
        let pad = PAD * s;
        let (whole, position) = self.time();
        let wide = |text: &SharedString| width_of(text, SMALL * s, window) + 2. * pad;
        let widths = (wide(&whole), wide(&position));
        let fits = fit.row(widths, osd.has);
        let (time, time_width) = if fits.length { (whole, widths.0) } else { (position, widths.1) };
        let (left, right) = fit.row_edges();
        let small = |text: SharedString| div().text_size(px(SMALL * s)).child(text);
        // Takes the room that is left.
        let chapter = div().flex_1().min_w_0().children(fits.chapter.then(|| {
            h_flex()
                .id("chapter")
                .test_support()
                .w_full()
                .gap(px(pad))
                .pr(px(12.))
                .overflow_hidden()
                .text_color(st.dim)
                .when(!osd.chapter.is_empty(), |d| d.child(small("·".into()).flex_none()).child(small(osd.chapter.clone()).min_w_0().truncate()))
        }));
        let (before, after) = (self.before(&fits, tip), self.after(&fits, tip));
        h_flex()
            .h(px(fit.row_height()))
            .pl(px(left))
            .pr(px(right))
            .children(before.into_iter().flatten().map(|b| self.button(b, fit, cx).into_any_element()))
            .children(fits.volume.then(|| self.volume(fit, fits.slider, tip, cx)))
            .child(self.time_button(time, time_width, tip, fit, cx))
            .child(chapter)
            .children(after.into_iter().flatten().map(|b| self.button(b, fit, cx).into_any_element()))
    }

    /// How wide the time in the row gets while the video runs, at the size 1: the whole of it, and only
    /// where it is. Their size is not to change with a digit more.
    pub(super) fn time_widths(&self, window: &Window) -> Vec<(f32, f32)> {
        // (On the panel it is beside the bar.)
        if self.style.material {
            return vec![(0., 0.)];
        }
        let wide = |text: String| width_of(&text.into(), SMALL, window) + 2. * PAD;
        let osd = &self.osd;
        let digits = |text: &str| text.chars().filter(char::is_ascii_digit).count();
        let most = digits(&osd.whole).max(digits(&osd.position));
        let forms = || ["0:00", "00:00", "0:00:00", "00:00:00"].into_iter().filter(move |form| digits(form) <= most.max(3));
        let whole: String = osd.whole.chars().map(|c| if c.is_ascii_digit() { '0' } else { c }).collect();
        let rests: Vec<String> = match () {
            () if whole.is_empty() => Vec::new(),
            () if osd.show_remaining => forms().map(|form| format!("-{form}")).collect(),
            () => vec![whole],
        };
        let of = |at: &'static str| {
            let short = wide(at.into());
            let all: Vec<_> = rests.iter().map(|rest| (wide(format!("{at} / {rest}")), short)).collect();
            if all.is_empty() { vec![(short, short)] } else { all }
        };
        forms().flat_map(of).collect()
    }

    /// The buttons that move in the video, those that have room.
    pub(super) fn before(&self, fits: &Row, tip: Tip) -> [Option<Button>; 5] {
        let osd = &self.osd;
        let skip = |id, side, seconds: u32, glyph, name, key| {
            let sign = if (1..100).contains(&seconds) { Sign::Skip(side, seconds) } else { Sign::Glyph(glyph) };
            let name = format!("{} {}", tr(name), tr_with("ValueSeconds", &[&seconds.to_string()]));
            Button { sign, usable: osd.can_seek, ..Button::new(id, glyph, named(name.into(), key), ask(Ask::Skip(side)), tip) }
        };
        let (play, play_name) = if osd.paused { ("play_arrow", "Play") } else { ("pause", "ButtonPause") };
        [
            Some(Button::new("play", play, named(tr(play_name), "K"), ask(Ask::PlayPause), tip)),
            fits.skip.then(|| skip("back", Side::Back, osd.skip_back, "replay", "Rewind", "J")),
            fits.skip.then(|| skip("forward", Side::Forward, osd.skip_forward, "fast_forward", "FastForward", "L")),
            fits.queue.then(|| Button { usable: osd.previous, ..Button::new("previous", "skip_previous", named(tr("Previous"), "Shift+P"), ask(Ask::Previous), tip) }),
            fits.queue.then(|| Button { usable: osd.next, ..Button::new("next", "skip_next", named(tr("Next"), "N"), ask(Ask::Next), tip) }),
        ]
    }

    /// The others.
    pub(super) fn after(&self, fits: &Row, tip: Tip) -> [Option<Button>; 6] {
        let osd = &self.osd;
        let (full, full_name) = if osd.fullscreen { ("fullscreen_exit", "ExitFullscreen") } else { ("fullscreen", "Fullscreen") };
        let subtitles = if osd.subtitles_on { "PlayerSubtitlesOff" } else { "PlayerSubtitlesOn" };
        [
            fits.tracks.then(|| Button::new("tracks", "chat_bubble", named(tr("PlayerAudioAndSubtitles"), "A, C"), Press::Menu(Ask::Tracks), tip)),
            fits.subtitles.then(|| Button { line: osd.subtitles_on, ..Button::new("subtitles", "closed_caption", named(tr(subtitles), "C"), ask(Ask::ToggleSubtitles), tip) }),
            fits.reset.then(|| Button::new("reset", "restart_alt", named(tr("ResetPlayer"), "Shift+R"), ask(Ask::Reset), tip)),
            Some(Button::new("settings", "settings", tr("Settings"), Press::Menu(Ask::Settings), tip)),
            fits.mini.then(|| Button::new("mini", "picture_in_picture_alt", named(tr("MiniPlayer"), "P"), ask(Ask::Mini), tip)),
            Some(Button::new("fullscreen", full, named(tr(full_name), "F"), ask(Ask::Fullscreen), tip)),
        ]
    }

    /// The time. A click shows how much is left instead of how long it is.
    pub(super) fn time_button(&self, text: SharedString, width: f32, tip: Tip, fit: &Fit, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (osd, st, s) = (&self.osd, self.style, fit.s);
        let whole = self.time().0;
        div()
            .id("time")
            .test_support()
            .role(Role::Button)
            .aria_label(if osd.ends_at.is_empty() { whole } else { format!("{whole}, {}", osd.ends_at).into() })
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .w(px(width))
            .h(px(fit.button()))
            .px(px(PAD * s))
            .cursor_pointer()
            .text_color(if self.over == Some("time") { st.text } else { st.icon })
            .font_features(digits())
            .child(div().text_size(px(SMALL * s)).font_weight(FontWeight::SEMIBOLD).whitespace_nowrap().child(text))
            .children(self.tip("time", osd.ends_at.clone(), tip, fit.button()))
            .track_focus(&self.handle("time", cx))
            .focus_visible(|d| d.rounded(px(6.)).border_2().border_color(st.accent))
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(|_, _, _, cx| cx.emit(Ask::ToggleRemaining)))
            .on_hover(cx.listener(|this, over: &bool, _, cx| this.hover("time", *over, cx)))
    }

    /// The button, and beside it what slides out of it.
    pub(super) fn volume(&self, fit: &Fit, slider: bool, tip: Tip, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let st = self.style;
        let (osd, s) = (&self.osd, fit.s);
        let glyph = match osd.volume {
            _ if osd.muted => "volume_off",
            v if v <= 0. => "volume_off",
            v if v < 50. => "volume_down",
            _ => "volume_up",
        };
        let name = named(tr(if osd.muted { "Unmute" } else { "Mute" }), "M");
        // On the panel there is room for it.
        let out = if !slider { 0. } else if st.material { 1. } else { self.volume.at(cx.background_executor().now()) };
        let button = Button::new("volume-button", glyph, name, ask(Ask::ToggleMute), tip);
        h_flex()
            .id("volume")
            .test_support()
            .flex_none()
            .on_hover(cx.listener(|this, over: &bool, _, cx| this.hover_volume(*over, cx)))
            .child(self.button(button, fit, cx))
            .children((out > 0.).then(|| {
                let width = ((SLIDER * s + 8.) * out - 8.).max(0.);
                div().flex_none().w(px((SLIDER * s + 8.) * out)).pl(px(2.)).child(
                    div()
                        .id("volume-slider")
                        .test_support()
                        .role(Role::Slider)
                        .aria_label(tr("PlayerVolume"))
                        .aria_numeric_value(if osd.muted { 0. } else { osd.volume })
                        .relative()
                        .w(px(width))
                        .h(px(fit.button()))
                        .track_focus(&self.handle("volume-slider", cx))
                        .focus_visible(|d| d.rounded(px(6.)).border_2().border_color(st.accent))
                        .overflow_hidden()
                        .opacity(out)
                        .child(self.volume_bar(s))
                        .child(grip(Rail::Volume, 6., &cx.entity())),
                )
            }))
    }

    fn volume_bar(&self, s: f32) -> impl IntoElement + use<> {
        let st = self.style;
        let (osd, thick) = (&self.osd, s.min(1.15));
        let at = self.held(Rail::Volume).unwrap_or_else(|| volume::to_slider(osd.volume, osd.volume_max));
        let (mark, muted) = (volume::mark(osd.volume_max), osd.muted);
        canvas(
            |_, _, _| (),
            move |field, _, window, _| {
                let height = px(3. * thick);
                let origin = point(field.left() + px(6.), field.center().y - height / 2.);
                let bar = Bounds::new(origin, size(px(SLIDER * s - 12.), height));
                // Muted keeps the level it comes back to, in grey.
                let (level, knob) = if muted { (st.dim.opacity(0.55), st.dim) } else if st.material { (st.accent, st.accent) } else { (st.text, st.text) };
                let tick = (mark >= 0.).then(|| {
                    let at = point(bar.left() + bar.size.width * mark - px(1.), bar.top() - px(2.));
                    fill(Bounds::new(at, size(px(2.), height + px(4.))), st.text.opacity(0.45))
                });
                let knob = if st.material {
                    let centre = point(bar.left() + bar.size.width * at, bar.center().y);
                    fill(Bounds::centered_at(centre, size(px(4. * thick), px(16. * thick))), knob).corner_radii(px(2. * thick))
                } else {
                    dot(bar, at, 12. * thick, knob)
                };
                let quads = [piece(bar, 0., 1., st.track), piece(bar, 0., at, level), tick, Some(knob)];
                for quad in quads.into_iter().flatten() {
                    window.paint_quad(quad);
                }
            },
        )
        .absolute()
        .size_full()
    }
}

/// What is at the place under the pointer: a picture, the chapter and the time.
/// `k`: so many times as large as usual.
fn preview(bubble: &Bubble, time: f32, k: f32, st: Style) -> impl IntoElement + use<> {
    let wide = PICTURE * k;
    let picture = bubble.expects_picture.then(|| {
        let height = wide * bubble.aspect.filter(|a| *a > 0.).unwrap_or(126. / PICTURE);
        div()
            .relative()
            .w(px(wide))
            .h(px(height))
            .rounded(px(st.row_corner))
            .bg(st.spot)
            .children(bubble.picture.clone().map(|tile| picture(tile, st.row_corner).absolute().size_full()))
            .child(div().absolute().size_full().rounded(px(st.row_corner)).border_1().border_color(st.text.opacity(0.18)))
    });
    v_flex().id("bubble").test_support().items_center().gap(px(6.)).children(picture).child(
        h_flex()
            .gap(px(8. * k))
            .px(px(10. * k))
            .py(px(4. * k))
            .rounded(px(6.))
            .bg(st.ground.opacity(0.88))
            .text_size(px(SMALL * k))
            .whitespace_nowrap()
            .when(!bubble.chapter.is_empty(), |d| {
                let room = (wide - time - 28. * k).max(80. * k);
                d.child(div().max_w(px(room)).truncate().text_color(st.dim).child(bubble.chapter.clone()))
            })
            .child(div().font_features(digits()).font_weight(FontWeight::SEMIBOLD).child(bubble.time.clone())),
    )
}

fn picture(tile: Tile, round: f32) -> Canvas<()> {
    canvas(
        |_, _, _| (),
        move |field, _, window, _| {
            let (column, row, columns, rows) = tile.place;
            let sheet = size(field.size.width * columns as f32, field.size.height * rows as f32);
            let origin = field.origin - point(field.size.width * column as f32, field.size.height * row as f32);
            _ = window.paint_image(field, Bounds::new(origin, sheet), px(round).into(), tile.sheet, 0, false);
        },
    )
}
