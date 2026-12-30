//! Kurara's own controls: a top bar, and at the foot the seek bar over one row of buttons
//! (PLY-012 to 060).

use essefin_engine::rules::volume;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::button::{Button, Press, Sign, Tip, hung};
use super::controls::{Controls, TEXT};
use super::fit::{Fit, SLIDER};
use super::osd::{Ask, Bubble, Side, Tile};
use super::rail::{Rail, dot, gap, grip, piece};
use super::style;
use crate::words::{tr, tr_with};

/// Texts, before they grow with the window.
const TITLE: f32 = 18.;
const SMALL: f32 = 13.;
const CAPTION: f32 = 12.;
/// Over the top bar.
const TOP: f32 = 10.;
/// How wide a preview is.
const PICTURE: f32 = 224.;

/// Digits of one width, so that nothing moves while the time runs.
fn digits() -> FontFeatures {
    FontFeatures::new("tnum".parse().map(|tag| (tag, 1)))
}

pub(super) fn width_of(text: &SharedString, size: f32, window: &Window) -> f32 {
    let mut font = window.text_style().font();
    (font.weight, font.features) = (FontWeight::SEMIBOLD, digits());
    let run = TextRun { len: text.len(), font, color: style::text(), background_color: None, underline: None, strikethrough: None };
    f32::from(window.text_system().shape_line(text.clone(), px(size), &[run], None).width).ceil()
}

/// Its name and its key.
fn named(name: SharedString, key: &str) -> SharedString {
    format!("{name} ({key})").into()
}

fn ask(ask: Ask) -> Press {
    Press::Ask(ask)
}

impl Controls {
    pub(super) fn minimal(&mut self, fit: &Fit, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let s = fit.s;
        let foot = fit.height - fit.controls_top();
        let (top, bottom) = self.presence.at(cx.background_executor().now());
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .text_color(style::text())
            .line_height(relative(TEXT))
            .children(self.signs_under(fit, cx))
            .children((top > 0.).then(|| {
                let shade = div().absolute().top_0().left_0().w_full().h(px(128. * s)).child(style::top_shade());
                div().absolute().size_full().opacity(top).child(shade).child(self.top_bar(fit, cx))
            }))
            .children((bottom > 0.).then(|| {
                let shade = div().absolute().bottom_0().left_0().w_full().h(px((200. * s).max(foot + 96.))).child(style::foot_shade());
                let controls = v_flex()
                    .id("controls")
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .w_full()
                    .h(px(foot))
                    .occlude()
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(Ask::Active)))
                    .on_scroll(cx.listener(|this, e: &ScrollEvent, _, cx| this.wheel(e, cx)))
                    .child(div().px(px(fit.gutter)).child(self.seek_bar(fit, window, cx)))
                    .child(self.row(fit, window, cx));
                div().absolute().size_full().opacity(bottom).child(shade).child(controls)
            }))
            .children(self.skip_sign(fit, cx))
            .children(self.offers_layer(fit, window, cx))
            .children(self.over_layer(fit, window, cx))
            .children(self.question(fit, cx))
            .children(self.drop_frame(fit))
    }

    fn top_bar(&self, fit: &Fit, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (osd, s) = (&self.osd, fit.s);
        let (left, right) = fit.top_edges();
        let line = |text: &SharedString, size: f32| div().w_full().truncate().text_size(px(size * s)).child(text.clone());
        // The first line stands in the middle of the buttons. The others only where there is room
        // over the seek bar.
        let above = ((fit.button() - TITLE * s * TEXT) / 2.).max(0.);
        let mut room = fit.controls_top() - TOP - above - TITLE * s * TEXT;
        let mut more = |text: &SharedString, size: f32| {
            room -= if text.is_empty() { 0. } else { 1. + size * s * TEXT };
            (!text.is_empty() && room >= 0.).then(|| line(text, size).text_color(style::dim()))
        };
        let (sub, secondary) = (more(&osd.sub, SMALL), more(&osd.secondary, CAPTION));
        let back = Button::new("go-back", "arrow_back", named(tr("ButtonBack"), "Esc"), ask(Ask::Stop), Tip::Below);
        let favourite = osd.favourite.filter(|_| !fit.tiny).map(|on| {
            let (glyph, name) = if on { ("favorite", "Favorite") } else { ("favorite_border", "AddToFavorites") };
            Button { lit: on, ..Button::new("favourite", glyph, tr(name), ask(Ask::ToggleFavourite), Tip::Below) }
        });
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
            .child(self.button(back, fit, cx))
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
            .children((!osd.fetching.is_empty()).then(|| {
                h_flex()
                    .flex_none()
                    .h(px(fit.button()))
                    .gap(px(8.))
                    .child(Spinner::new().with_size(px(18.)).color(style::text()))
                    .child(div().text_size(px(SMALL)).child(osd.fetching.clone()))
            }))
            .children(favourite.map(|b| self.button(b, fit, cx)))
    }

    fn seek_bar(&self, fit: &Fit, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (osd, s) = (&self.osd, fit.s.min(1.15));
        let grown = self.bar.at(cx.background_executor().now());
        let held = self.held(Rail::Seek);
        let rail = (4. + 3. * grown) * s;
        let played = held.or(osd.at);
        let would_play = self.over_bar.filter(|_| held.is_none());
        let (buffered, segments, chapters) = (osd.buffered.clone(), osd.segments.clone(), osd.chapters.clone());
        let bar = canvas(
            |_, _, _| (),
            move |field, _, window, _| {
                let bar = Bounds::centered_at(field.center(), size(field.size.width, px(rail)));
                let ends = segments.iter().flat_map(|(from, to)| [*from, *to]);
                let quads = piece(bar, 0., 1., style::track())
                    .into_iter()
                    .chain(buffered.iter().filter_map(|(from, to)| piece(bar, *from, *to, style::buffered())))
                    .chain(segments.iter().filter_map(|(from, to)| piece(bar, *from, *to, style::segment())))
                    .chain(ends.filter_map(|at| gap(bar, at, style::gap())))
                    .chain(would_play.and_then(|to| piece(bar, 0., to, style::would_play())))
                    .chain(played.and_then(|to| piece(bar, 0., to, style::accent())))
                    .chain(chapters.iter().filter_map(|at| gap(bar, *at, style::gap())))
                    .chain(played.filter(|_| grown > 0.).map(|at| dot(bar, at, 14. * s * grown, style::accent())));
                for quad in quads.collect::<Vec<_>>() {
                    window.paint_quad(quad);
                }
            },
        );
        let bubble = self.over_bar.filter(|_| osd.can_seek && !osd.bubble.time.is_empty()).map(|at| {
            let above = (fit.seek_bar() - rail) / 2. - 14.;
            let preview = preview(&osd.bubble, width_of(&osd.bubble.time, SMALL, window));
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
            .when(osd.can_seek, |d| d.track_focus(&self.handle("seek", cx)).focus_visible(|d| d.rounded(px(6.)).border_2().border_color(style::accent())))
            .child(bar.absolute().size_full())
            .when(osd.can_seek, |d| d.child(grip(Rail::Seek, 0., &cx.entity())))
            .children(bubble)
    }

    fn row(&self, fit: &Fit, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (osd, s) = (&self.osd, fit.s);
        // Names stand above the seek bar, never on it.
        let lift = fit.seek_bar() + (fit.row_height() - fit.button()) / 2.;
        let tip = Tip::Above(lift);
        let pad = 8. * s;
        let (whole, position) = self.time();
        let wide = |text: &SharedString| width_of(text, SMALL * s, window) + 2. * pad;
        let widths = (wide(&whole), wide(&position));
        let fits = fit.row(widths, osd.has);
        let (time, time_width) = if fits.length { (whole.clone(), widths.0) } else { (position, widths.1) };
        let (left, right) = fit.row_edges();
        let button = |b: Button| self.button(b, fit, cx).into_any_element();
        let when = |there: bool, b: &dyn Fn() -> Button| there.then(|| button(b()));
        let skip = |id, side, seconds: u32, glyph, name, key| {
            let sign = if (1..100).contains(&seconds) { Sign::Skip(side, seconds) } else { Sign::Glyph(glyph) };
            let name = format!("{} {}", tr(name), tr_with("ValueSeconds", &[&seconds.to_string()]));
            Button { sign, usable: osd.can_seek, ..Button::new(id, glyph, named(name.into(), key), ask(Ask::Skip(side)), tip) }
        };
        let (play, play_name) = if osd.paused { ("play_arrow", "Play") } else { ("pause", "ButtonPause") };
        let (full, full_name) = if osd.fullscreen { ("fullscreen_exit", "ExitFullscreen") } else { ("fullscreen", "Fullscreen") };
        let subtitles = if osd.subtitles_on { "PlayerSubtitlesOff" } else { "PlayerSubtitlesOn" };

        let before = [
            when(true, &|| Button::new("play", play, named(tr(play_name), "K"), ask(Ask::PlayPause), tip)),
            when(fits.skip, &|| skip("back", Side::Back, osd.skip_back, "replay", "Rewind", "J")),
            when(fits.skip, &|| skip("forward", Side::Forward, osd.skip_forward, "fast_forward", "FastForward", "L")),
            when(fits.queue, &|| Button::new("previous", "skip_previous", named(tr("Previous"), "Shift+P"), ask(Ask::Previous), tip)),
            when(fits.queue, &|| Button::new("next", "skip_next", named(tr("Next"), "N"), ask(Ask::Next), tip)),
        ];
        let after = [
            when(fits.tracks, &|| Button::new("tracks", "chat_bubble", named(tr("PlayerAudioAndSubtitles"), "A, C"), Press::Menu(Ask::Tracks), tip)),
            when(fits.subtitles, &|| Button { line: osd.subtitles_on, ..Button::new("subtitles", "closed_caption", named(tr(subtitles), "C"), ask(Ask::ToggleSubtitles), tip) }),
            when(fits.reset, &|| Button::new("reset", "restart_alt", named(tr("ResetPlayer"), "Shift+R"), ask(Ask::Reset), tip)),
            when(true, &|| Button::new("settings", "settings", tr("Settings"), Press::Menu(Ask::Settings), tip)),
            when(fits.mini, &|| Button::new("mini", "picture_in_picture_alt", named(tr("MiniPlayer"), "P"), ask(Ask::Mini), tip)),
            when(true, &|| Button::new("fullscreen", full, named(tr(full_name), "F"), ask(Ask::Fullscreen), tip)),
        ];
        let small = |text: SharedString| div().text_size(px(SMALL * s)).child(text);
        let time = div()
            .id("time")
            .test_support()
            .role(Role::Button)
            .aria_label(if osd.ends_at.is_empty() { whole } else { format!("{whole}, {}", osd.ends_at).into() })
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .w(px(time_width))
            .h(px(fit.button()))
            .px(px(pad))
            .cursor_pointer()
            .text_color(if self.over == Some("time") { style::text() } else { style::icon() })
            .font_features(digits())
            .child(small(time).font_weight(FontWeight::SEMIBOLD).whitespace_nowrap())
            .children(self.tip("time", osd.ends_at.clone(), tip, fit.button()))
            .track_focus(&self.handle("time", cx))
            .focus_visible(|d| d.rounded(px(6.)).border_2().border_color(style::accent()))
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(|_, _, _, cx| cx.emit(Ask::ToggleRemaining)))
            .on_hover(cx.listener(|this, over: &bool, _, cx| this.hover("time", *over, cx)));
        // Takes the room that is left.
        let chapter = div().flex_1().min_w_0().children(fits.chapter.then(|| {
            h_flex()
                .id("chapter")
                .test_support()
                .w_full()
                .gap(px(pad))
                .pr(px(12.))
                .overflow_hidden()
                .text_color(style::dim())
                .when(!osd.chapter.is_empty(), |d| d.child(small("·".into()).flex_none()).child(small(osd.chapter.clone()).min_w_0().truncate()))
        }));
        h_flex()
            .h(px(fit.row_height()))
            .pl(px(left))
            .pr(px(right))
            .children(before.into_iter().flatten())
            .children(fits.volume.then(|| self.volume(fit, fits.slider, tip, cx)))
            .child(time)
            .child(chapter)
            .children(after.into_iter().flatten())
    }

    /// The button, and beside it what slides out of it.
    fn volume(&self, fit: &Fit, slider: bool, tip: Tip, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (osd, s) = (&self.osd, fit.s);
        let glyph = match osd.volume {
            _ if osd.muted => "volume_off",
            v if v <= 0. => "volume_off",
            v if v < 50. => "volume_down",
            _ => "volume_up",
        };
        let name = named(tr(if osd.muted { "Unmute" } else { "Mute" }), "M");
        let out = if slider { self.volume.at(cx.background_executor().now()) } else { 0. };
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
                        .focus_visible(|d| d.rounded(px(6.)).border_2().border_color(style::accent()))
                        .overflow_hidden()
                        .opacity(out)
                        .child(self.volume_bar(s))
                        .child(grip(Rail::Volume, 6., &cx.entity())),
                )
            }))
    }

    fn volume_bar(&self, s: f32) -> impl IntoElement + use<> {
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
                let (level, knob) = if muted { (style::dim().opacity(0.55), style::dim()) } else { (style::text(), style::text()) };
                let tick = (mark >= 0.).then(|| {
                    let at = point(bar.left() + bar.size.width * mark - px(1.), bar.top() - px(2.));
                    fill(Bounds::new(at, size(px(2.), height + px(4.))), style::text().opacity(0.45))
                });
                let quads = [piece(bar, 0., 1., style::track()), piece(bar, 0., at, level), tick, Some(dot(bar, at, 12. * thick, knob))];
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
fn preview(bubble: &Bubble, time: f32) -> impl IntoElement + use<> {
    let picture = bubble.expects_picture.then(|| {
        let height = PICTURE * bubble.aspect.filter(|a| *a > 0.).unwrap_or(126. / PICTURE);
        div()
            .relative()
            .w(px(PICTURE))
            .h(px(height))
            .rounded(px(6.))
            .bg(style::spot())
            .children(bubble.picture.clone().map(|tile| picture(tile).absolute().size_full()))
            .child(div().absolute().size_full().rounded(px(6.)).border_1().border_color(style::text().opacity(0.18)))
    });
    v_flex().id("bubble").test_support().items_center().gap(px(6.)).children(picture).child(
        h_flex()
            .gap(px(8.))
            .px(px(10.))
            .py(px(4.))
            .rounded(px(6.))
            .bg(style::ground().opacity(0.88))
            .text_size(px(SMALL))
            .whitespace_nowrap()
            .when(!bubble.chapter.is_empty(), |d| {
                let room = (PICTURE - time - 28.).max(80.);
                d.child(div().max_w(px(room)).truncate().text_color(style::dim()).child(bubble.chapter.clone()))
            })
            .child(div().font_features(digits()).font_weight(FontWeight::SEMIBOLD).child(bubble.time.clone())),
    )
}

fn picture(tile: Tile) -> Canvas<()> {
    canvas(
        |_, _, _| (),
        move |field, _, window, _| {
            let (column, row, columns, rows) = tile.place;
            let sheet = size(field.size.width * columns as f32, field.size.height * rows as f32);
            let origin = field.origin - point(field.size.width * column as f32, field.size.height * row as f32);
            _ = window.paint_image(field, Bounds::new(origin, sheet), px(6.).into(), tile.sheet, 0, false);
        },
    )
}
