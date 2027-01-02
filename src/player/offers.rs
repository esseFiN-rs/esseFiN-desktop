//! What the player offers and asks while something plays: to skip an intro, the next episode, a
//! line that says what is about to happen, a question, and a file held over the window
//! (PLY-153 to 180).

use std::cell::Cell;
use std::time::{Duration, Instant};

use gpui_kit::prelude::*;
use gpui_kit::*;

use super::button::{glyph, glyph_like_text};
use super::controls::Controls;
use super::fit::Fit;
use super::glide::Glide;
use super::minimal::width_of;
use super::osd::{Ask, Osd};
use super::over::surface;
use super::style::Style;
use crate::look::pictures::{Source, picture};
use crate::words::tr;

const TEXT: f32 = 15.;
const SMALL: f32 = 13.;
const BUTTON: f32 = 40.;
/// Between the controls, a note and an offer.
const APART: f32 = 12.;
/// How high a note with a button is.
const NOTE: f32 = 52.;
/// The card with the next title, where it has room: how wide, and how high about.
const CARD: (f32, f32) = (440., 160.);
/// The bar in "Play now" follows the countdown in this time.
const FOLLOWS: Duration = Duration::from_millis(400);

/// "Skip Intro".
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Skip {
    pub text: SharedString,
    /// Another number: another offer, or the same once more.
    pub serial: u64,
    /// It goes by itself after this time. None: it goes with the controls.
    pub lasts: Option<Duration>,
}

#[derive(Clone, Default)]
pub struct UpNext {
    pub heading: SharedString,
    pub title: SharedString,
    pub info: SharedString,
    pub picture: Option<Source>,
    /// How much of the countdown is over, 0 to 1. None: it does not start by itself.
    pub progress: Option<f32>,
    pub can_stop: bool,
    /// "Stop after this" was chosen.
    pub stopping: bool,
}

/// "Pausing in 0:30", and what its button says.
#[derive(Clone, Default)]
pub struct Note {
    pub text: SharedString,
    pub button: SharedString,
}

#[derive(Clone, Default)]
pub struct Question {
    pub id: u64,
    pub title: SharedString,
    pub text: SharedString,
    pub yes: SharedString,
    /// Empty: it is only to be read.
    pub no: SharedString,
}

/// A file hangs over the window.
#[derive(Clone, Default)]
pub struct Drop {
    pub text: SharedString,
    pub usable: bool,
}

/// What of it is on the screen, and since when.
pub(super) struct Offers {
    /// The last one stays for as long as it goes.
    skip: Skip,
    /// It was skipped already.
    done: bool,
    /// Something is offered that could take the keys.
    taken: bool,
    since: Option<Instant>,
    skips: Glide,
    next: UpNext,
    nexts: Glide,
    /// How high its card was last.
    high: Cell<f32>,
    /// How high a note with a button would have been last. (The others are a little lower.)
    note: Cell<f32>,
    dims: Glide,
    /// The countdown: from here to there, since then.
    count: (f32, f32, Option<Instant>),
    /// The question that has the keys, and what had them before.
    asks: Option<(u64, FocusHandle, Option<FocusHandle>)>,
}

impl Default for Offers {
    fn default() -> Self {
        let glide = |ms| Glide::new(Duration::from_millis(ms));
        Self {
            skip: Skip::default(),
            done: false,
            taken: false,
            since: None,
            skips: glide(200),
            next: UpNext::default(),
            nexts: glide(200),
            high: Cell::default(),
            note: Cell::new(NOTE),
            dims: glide(400),
            count: (0., 0., None),
            asks: None,
        }
    }
}

impl Offers {
    /// Takes over what the player says. True: something here moves.
    pub fn follow(&mut self, osd: &Osd, menu: bool, controls: bool, now: Instant) -> bool {
        let done = osd.skip.is_none() && !osd.skipped.is_empty();
        match &osd.skip {
            Some(skip) => {
                if self.since.is_none() || self.done || self.skip.serial != skip.serial {
                    self.since = Some(now);
                }
                (self.skip, self.done) = (skip.clone(), false);
            }
            None => {
                self.since = None;
                if done {
                    (self.skip, self.done) = (Skip { text: osd.skipped.clone(), ..Default::default() }, true);
                }
            }
        }
        let there = osd.skip.as_ref().is_some_and(|skip| skip.lasts.is_some() || controls);
        self.skips.turn((there || done) && osd.up_next.is_none() && !menu, now);
        if let Some(next) = &osd.up_next {
            let to = next.progress.unwrap_or_default();
            if !self.nexts.on() {
                self.count = (to, to, None);
            } else if self.count.1 != to {
                self.count = (self.counted(now), to, Some(now));
            }
            self.next = next.clone();
        }
        self.nexts.turn(osd.up_next.is_some(), now);
        self.dims.turn(osd.up_next.as_ref().is_some_and(|n| n.progress.is_some() && !n.stopping), now);
        [&self.skips, &self.nexts, &self.dims].iter().any(|g| g.moves(now))
            || self.skips.on() && self.filled(now).is_some_and(|part| part < 1.)
            || self.nexts.on() && self.count.2.is_some_and(|since| now.saturating_duration_since(since) < FOLLOWS)
    }

    /// How much of its time the skip button has had.
    fn filled(&self, now: Instant) -> Option<f32> {
        let (since, lasts) = (self.since?, self.skip.lasts?);
        Some((now.saturating_duration_since(since).as_secs_f32() / lasts.as_secs_f32().max(0.1)).min(1.))
    }

    fn counted(&self, now: Instant) -> f32 {
        let (from, to, since) = self.count;
        let part = since.map_or(1., |since| (now.saturating_duration_since(since).as_secs_f32() / FOLLOWS.as_secs_f32()).min(1.));
        from + (to - from) * part
    }
}

/// How far above the foot of the window something of this height stands: over where the controls
/// are, shown or not. Where that is out of the window it covers them.
/// `sheet`: how high the one at the foot is.
fn foot_of(fit: &Fit, sheet: f32, height: f32) -> f32 {
    let top = fit.controls_top().min(fit.height - sheet) - APART;
    if top - height < 0. { 8. } else { fit.height - top }
}

/// How wide the card is, and how many times as large as usual everything on it. `list`: how wide the
/// drawer beside it is.
fn next_width(fit: &Fit, list: f32) -> (f32, f32) {
    let room = fit.width - 2. * fit.gutter;
    // (Larger it stays off the middle: a line of the subtitles may stand there.)
    let k = fit.grown(CARD.0, CARD.1).min((fit.width * 0.4 - fit.gutter).min(room - list) / CARD.0).max(1.);
    ((room - list).clamp(280., CARD.0 * k).min(room), k)
}

/// The button that is meant, whichever it is.
pub(super) const OFFER: &str = "offer";

/// One of the buttons on a card.
struct Choice {
    id: &'static str,
    icon: &'static str,
    text: SharedString,
    /// The one that is meant, and how full it is.
    main: Option<f32>,
    ask: Ask,
}

impl Choice {
    fn plain(id: &'static str, text: SharedString, ask: Ask) -> Self {
        Self { id, icon: "", text, main: None, ask }
    }

    /// `k`: so many times as large as usual.
    fn width(&self, k: f32, window: &Window) -> f32 {
        width_of(&self.text, TEXT * k, window) + if self.icon.is_empty() { 36. } else { 62. } * k
    }

    fn draw(self, k: f32, focus: FocusHandle, st: Style, cx: &Context<Controls>) -> impl IntoElement + use<> {
        let main = self.main.is_some();
        let colour = if main { st.on_accent } else { st.on_plain };
        let ask = self.ask;
        div()
            .id(self.id)
            .test_support()
            .role(Role::Button)
            .aria_label(self.text.clone())
            .relative()
            .flex_none()
            .max_w_full()
            .h(px(BUTTON * k))
            .pl(px(if self.icon.is_empty() { 18. } else { 14. } * k))
            .pr(px(18. * k))
            .flex()
            .items_center()
            .gap(px(8. * k))
            .rounded(px(st.button_corner * if st.material { k } else { 1. }))
            .overflow_hidden()
            .cursor_pointer()
            .bg(if main { st.accent } else { st.plain })
            .map(|d| if main { d.hover(|d| d.bg(st.accent_hover)).active(|d| d.bg(st.accent_press)) } else { d.hover(|d| d.bg(st.plain_hover)) })
            .children(self.main.filter(|part| *part > 0.).map(|part| div().absolute().left_0().top_0().h_full().w(relative(part.min(1.))).bg(black().opacity(0.12))))
            .children((!self.icon.is_empty()).then(|| glyph(self.icon, 22. * k, colour)))
            .child(div().min_w_0().truncate().text_size(px(TEXT * k)).font_weight(FontWeight::SEMIBOLD).text_color(colour).child(self.text))
            .track_focus(&focus)
            .focus_visible(|d| d.border_2().border_color(if main { st.on_accent } else { st.accent }))
            // The keys stay where they are.
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(move |_, _, _, cx| {
                cx.stop_propagation();
                cx.emit(ask.clone());
            }))
    }
}

impl Controls {
    /// A question takes the keys, and gives them back.
    pub(super) fn follow_question(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.osd.question.as_ref().map(|q| q.id);
        if id == self.offers.asks.as_ref().map(|(id, ..)| *id) {
            return;
        }
        let before = match self.offers.asks.take() {
            Some((_, _, before)) => before,
            None => window.focused(cx),
        };
        match id {
            Some(id) => {
                let focus = cx.focus_handle();
                window.focus(&focus, cx);
                self.offers.asks = Some((id, focus, before));
            }
            None => match before {
                Some(before) => window.focus(&before, cx),
                None => window.blur(cx),
            },
        }
    }

    /// The video is darker behind a countdown.
    pub(super) fn offers_dim(&self, now: Instant) -> Option<AnyElement> {
        let st = self.style;
        let dark = 0.32 * self.offers.dims.at(now);
        (dark > 0.).then(|| div().absolute().size_full().bg(st.ground.opacity(dark)).into_any_element())
    }

    /// What stands over the controls: a note in the middle, and at the right the skip button or the
    /// next title. The note goes above them where they would touch.
    /// How far up from the foot of the window the offers reach.
    pub(super) fn offers_top(&self, fit: &Fit) -> f32 {
        let (skip, next) = (44. * fit.s, self.offers.high.get());
        let side = if self.offers.nexts.on() {
            Some(next)
        } else {
            self.offers.skips.on().then_some(skip)
        };
        let side = side.map(|height| foot_of(fit, self.free.sheet, height) + height);
        let note = self.osd.note.as_ref().filter(|n| !n.text.is_empty() && self.osd.cover.is_none());
        let note = note.map(|_| {
            let high = self.offers.note.get();
            if self.shown() { foot_of(fit, self.free.sheet, high) + high } else { 28. * fit.s + high }
        });
        side.into_iter().chain(note).fold(0., f32::max)
    }

    /// How wide the offer at the right is. 0: there is none.
    pub(super) fn offer_width(&self, fit: &Fit, window: &Window) -> f32 {
        if self.offers.nexts.on() {
            next_width(fit, self.free.list).0
        } else if self.offers.skips.on() {
            width_of(&self.offers.skip.text, TEXT * fit.s, window) + 76. * fit.s
        } else {
            0.
        }
    }

    pub(super) fn offers_layer(&self, fit: &Fit, window: &Window, cx: &Context<Self>) -> Vec<AnyElement> {
        let now = cx.background_executor().now();
        let mut all = Vec::new();
        let (skips, nexts) = (self.offers.skips.at(now), self.offers.nexts.at(now));
        // Its width, its least height, and itself.
        let mut side = if nexts > 0. {
            let (card, width, height) = self.next_card(fit, window, cx);
            self.offers.high.set(height);
            Some((width, height, div().relative().top(px(16. * (1. - nexts))).opacity(nexts).child(card)))
        } else if skips > 0. {
            let (button, width) = self.skip_button(fit, window, cx);
            Some((width, 44. * fit.s, div().relative().top(px(12. * (1. - skips))).opacity(skips).child(button)))
        } else {
            None
        };
        let osd = &self.osd;
        let note = osd.note.as_ref().filter(|n| !n.text.is_empty() && osd.cover.is_none() && !self.has_menu());
        let (mut lifted, mut alone) = (None, None);
        let high = self.offers.note.get();
        if let Some(note) = note {
            let (line, width, high) = self.note_line(note, fit, window, cx);
            self.offers.note.set(high);
            let touches = side.as_ref().filter(|(side, ..)| (fit.width + width) / 2. + 16. > self.free.right - side);
            match touches {
                // Where both have no room, the offer is there alone.
                Some((_, height, _)) => lifted = (foot_of(fit, self.free.sheet, *height) + height + APART + high <= fit.height).then_some(line),
                None => alone = Some(line),
            }
        }
        let layer = |foot: f32| div().absolute().left_0().right_0().bottom(px(foot)).px(px(fit.gutter)).flex().flex_col().gap(px(APART));
        // Beside the playback info, where that lies at the right.
        let end = fit.width - self.free.right;
        if let Some(line) = alone {
            // Without the controls it stands at the edge.
            let foot = if self.shown() { foot_of(fit, self.free.sheet, high) } else { 28. * fit.s };
            all.push(layer(foot).items_center().child(line).into_any_element());
        }
        if let Some((_, height, side)) = side.take() {
            let above = lifted.map(|line| div().w_full().flex().justify_center().child(line));
            all.push(layer(foot_of(fit, self.free.sheet, height)).items_end().children(above).child(div().mr(px(end - fit.gutter)).child(side)).into_any_element());
        }
        all
    }

    fn choice(&self, choice: Choice, k: f32, cx: &Context<Self>) -> impl IntoElement + use<> {
        let id = if matches!(choice.id, "play-next" | "undo-stop") { OFFER } else { choice.id };
        choice.draw(k, self.handle(id, cx), self.style, cx)
    }

    /// What is offered takes the keys from the picture, so that Enter does it, and gives them back.
    pub(super) fn follow_offer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let there = self.offers.nexts.on() || self.offers.skips.on() && !self.offers.done;
        let came = there && !std::mem::replace(&mut self.offers.taken, there);
        let gone = match self.focused(window) {
            Some(OFFER | "hide-next" | "stop-after") => !there,
            Some("note-button") => self.osd.note.is_none(),
            _ => false,
        };
        if came && self.presence.focus.is_focused(window) {
            let offer = self.handle(OFFER, cx);
            window.focus(&offer, cx);
        } else if gone {
            let picture = self.presence.focus.clone();
            window.focus(&picture, cx);
        }
    }

    fn skip_button(&self, fit: &Fit, window: &Window, cx: &Context<Self>) -> (AnyElement, f32) {
        let st = self.style;
        let (offers, s, now) = (&self.offers, fit.s, cx.background_executor().now());
        let text = offers.skip.text.clone();
        let words = width_of(&text, TEXT * s, window);
        let button = div()
            .id(if offers.done { "skipped" } else { "skip-now" })
            .group("skip")
            .test_support()
            .aria_label(text.clone())
            .relative()
            .flex_none()
            .h(px(44. * s))
            .pl(px(20. * s))
            .pr(px(if offers.done { 20. } else { 16. } * s))
            .flex()
            .items_center()
            .gap(px(10. * s))
            .rounded(px(st.offer_corner * if st.material { s } else { 1. }))
            .overflow_hidden()
            .bg(st.offer)
            .border_1()
            .border_color(st.offer_line);
        let label = div().whitespace_nowrap().text_size(px(TEXT * s)).font_weight(FontWeight::SEMIBOLD).child(text);
        if offers.done {
            let button = button.role(Role::Status).child(label).occlude().on_click(|_, _, cx| cx.stop_propagation());
            return (button.into_any_element(), words + 40. * s);
        }
        let filled = offers.filled(now);
        let dark = |d: StyleRefinement| d.text_color(st.ground);
        let button = button
            .role(Role::Button)
            .when_some(filled, |d, part| {
                d.aria_numeric_value(f64::from(part))
                    .child(div().absolute().left_0().top_0().h_full().w(relative(part)).bg(white().opacity(0.12)).group_hover("skip", |d| d.opacity(0.)))
            })
            // Turned round under the pointer.
            .hover(|d| d.bg(st.text).border_color(st.text))
            .child(label.group_hover("skip", dark))
            .child(div().group_hover("skip", dark).child(glyph_like_text("skip_next", 22. * s)))
            .track_focus(&self.handle(OFFER, cx))
            .focus_visible(|d| d.border_2().border_color(st.accent))
            .cursor_pointer()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(|_, _, _, cx| {
                cx.stop_propagation();
                cx.emit(Ask::SkipSegment);
            }));
        (button.into_any_element(), words + 68. * s)
    }

    /// The card, how wide it is, and how high at least.
    fn next_card(&self, fit: &Fit, window: &Window, cx: &Context<Self>) -> (AnyElement, f32, f32) {
        let st = self.style;
        let next = &self.offers.next;
        let count = self.offers.counted(cx.background_executor().now());
        let (width, k) = next_width(fit, self.free.list);
        let (low, tiny) = (fit.height < 480., fit.height < 340.);
        let (narrow, pad) = (width < 400. * k || low, if tiny { 8. } else { 12. * k });
        let main = if next.stopping {
            Choice { id: "undo-stop", icon: "undo", text: tr("Undo"), main: Some(0.), ask: Ask::UndoStop }
        } else {
            let part = if next.progress.is_some() { count } else { 0. };
            Choice { id: "play-next", icon: "play_arrow", text: tr("PlayerPlayNow"), main: Some(part), ask: Ask::PlayNext }
        };
        let hide = Choice::plain("hide-next", tr("Hide"), Ask::HideNext);
        let stop = (next.can_stop && !next.stopping).then(|| Choice::plain("stop-after", tr("UpNextStopAfter"), Ask::StopAfter));
        let room = width - 2. * pad - 2. - if narrow { 0. } else { 182. * k };
        let two = main.width(k, window) + 8. * k + hide.width(k, window);
        // With hardly any room there is one row.
        let stop = stop.filter(|stop| !tiny || two + 8. * k + stop.width(k, window) <= room);
        let least = 2. * pad + 2. + if two <= room { BUTTON } else { 2. * BUTTON + 8. } * k;
        let line = |text: &SharedString, size: f32, colour: Hsla| div().w_full().text_size(px(size * k)).text_color(colour).child(text.clone());
        let title = if next.stopping { tr("UpNextStops") } else { next.title.clone() };
        let words = (!tiny).then(|| {
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(4. * k))
                .pb(px(8. * k))
                .child(line(&next.heading, SMALL, st.dim).id("next-heading").test_support().font_weight(FontWeight::SEMIBOLD).truncate())
                .child(line(&title, TEXT, st.text).font_weight(FontWeight::SEMIBOLD).map(|d| if low { d.truncate() } else { d.line_clamp(2).text_ellipsis() }))
                .when(!next.info.is_empty() && !next.stopping && !low, |d| d.child(line(&next.info, SMALL, st.dim).truncate()))
        });
        let preview = (!narrow).then(|| {
            div()
                .id("next-picture")
                .group("next-picture")
                .test_support()
                .role(Role::Button)
                .aria_label(tr("PlayerPlayNow"))
                .relative()
                .flex_none()
                .w(px(168. * k))
                .h(px(94.5 * k))
                .rounded(px(6.))
                .overflow_hidden()
                .bg(st.spot)
                .cursor_pointer()
                .child(picture(next.picture.clone(), None).corners(px(6.)))
                .child(
                    div()
                        .absolute()
                        .size_full()
                        .rounded(px(6.))
                        .border_1()
                        .border_color(st.line)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(div().absolute().size_full().rounded(px(6.)).bg(black().opacity(0.35)).opacity(0.).group_hover("next-picture", |d| d.opacity(1.)))
                        .child(div().relative().opacity(0.).group_hover("next-picture", |d| d.opacity(1.)).child(glyph("play_arrow", 40. * k, st.text))),
                )
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .on_click(cx.listener(|_, _, _, cx| {
                    cx.stop_propagation();
                    cx.emit(Ask::PlayNext);
                }))
        });
        let buttons = [Some(main), Some(hide), stop].into_iter().flatten().map(|b| self.choice(b, k, cx).into_any_element());
        let card = div()
            .id("up-next")
            .test_support()
            .role(Role::Group)
            .aria_label(next.heading.clone())
            .w(px(width))
            .p(px(pad))
            .flex()
            .items_center()
            .gap(px(14. * k))
            .rounded(px(st.corner))
            .border_1()
            .border_color(st.line)
            .bg(st.panel)
            .shadow(vec![BoxShadow { color: black().opacity(0.5), offset: point(px(0.), px(10.)), blur_radius: px(28.), spread_radius: px(0.), inset: false }])
            .occlude()
            .on_click(cx.listener(|_, _, _, cx| {
                cx.stop_propagation();
                cx.emit(Ask::Active);
            }))
            .children(preview)
            .child(div().flex_1().min_w_0().flex().flex_col().children(words).child(div().w_full().flex().flex_wrap().gap(px(8. * k)).children(buttons)));
        (card.into_any_element(), width, least)
    }

    /// The line, how wide it is, and how high it is with a button.
    fn note_line(&self, note: &Note, fit: &Fit, window: &Window, cx: &Context<Self>) -> (AnyElement, f32, f32) {
        let st = self.style;
        let button = (!note.button.is_empty()).then(|| Choice::plain("note-button", note.button.clone(), Ask::NoteChosen));
        let most = fit.width - 2. * fit.gutter;
        let wide = |k: f32| width_of(&note.text, TEXT * k, window) + button.as_ref().map_or(36. * k, |b| b.width(k, window) + 38. * k);
        // (Larger only where all of it can still be read.)
        let k = fit.grown(1., 2. * NOTE).min((most - 4.) / wide(1.)).max(1.);
        let width = wide(k).min(most);
        let line = div()
            .id("note")
            .test_support()
            .role(Role::Status)
            .aria_label(note.text.clone())
            .max_w(px(most))
            .h(px(if button.is_some() { NOTE } else { 44. } * k))
            .pl(px(18. * k))
            .pr(px(if button.is_some() { 6. } else { 18. } * k))
            .flex()
            .items_center()
            .gap(px(14. * k))
            .rounded(px(st.corner))
            .bg(st.pill)
            .shadow(vec![BoxShadow { color: st.shadow, offset: point(px(0.), px(4.)), blur_radius: px(16.), spread_radius: px(0.), inset: false }])
            // A click beside the button is not meant for the video.
            .occlude()
            .on_click(cx.listener(|_, _, _, cx| {
                cx.stop_propagation();
                cx.emit(Ask::Active);
            }))
            .child(div().min_w_0().truncate().text_size(px(TEXT * k)).child(note.text.clone()))
            .children(button.map(|b| self.choice(b, k, cx)));
        (line.into_any_element(), width, NOTE * k)
    }

    /// The question lies over everything, and nothing gets through to what is under it.
    pub(super) fn question(&self, fit: &Fit, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let st = self.style;
        let (question, (_, focus, _)) = (self.osd.question.as_ref()?, self.offers.asks.as_ref()?);
        let id = question.id;
        let small = fit.height < 340. || fit.width < 400.;
        let pad = if small { 8. } else { 20. };
        let words = div()
            .id("question-text")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(8.))
            .when(!question.title.is_empty(), |d| d.child(div().text_size(px(18.)).font_weight(FontWeight::SEMIBOLD).child(question.title.clone())))
            .child(div().text_color(st.dim).child(question.text.clone()));
        let yes = Choice { id: "answer-yes", icon: "", text: question.yes.clone(), main: Some(0.), ask: Ask::Answer(id, true) };
        let no = (!question.no.is_empty()).then(|| Choice::plain("answer-no", question.no.clone(), Ask::Answer(id, false)));
        let name = if question.title.is_empty() { question.text.clone() } else { question.title.clone() };
        let own = focus.clone();
        let card = surface("question", Role::Dialog, name, focus, st)
            .w(px((fit.width - 16.).min(420.)))
            .max_h(px(fit.height - 16.))
            .p(px(pad))
            .gap(px(if small { 4. } else { 20. }))
            .on_key_down(cx.listener(move |_, e: &KeyDownEvent, window, cx| {
                match e.keystroke.key.as_str() {
                    "enter" if own.is_focused(window) => cx.emit(Ask::Answer(id, true)),
                    "escape" => cx.emit(Ask::Answer(id, false)),
                    // (Tab goes to the buttons.)
                    "tab" | "enter" | "space" => return,
                    _ => {}
                }
                cx.stop_propagation();
            }))
            .child(words)
            .child(div().flex_none().flex().flex_wrap().justify_end().gap(px(8.)).children(no.map(|b| self.choice(b, 1., cx))).child(self.choice(yes, 1., cx)));
        Some(
            div()
                .id("under-question")
                .absolute()
                .size_full()
                .bg(st.ground.opacity(0.45))
                .occlude()
                .on_scroll(|_, _, cx| cx.stop_propagation())
                .on_click(|_, _, cx| cx.stop_propagation())
                .flex()
                .items_center()
                .justify_center()
                .child(card),
        )
    }

    /// While a file hangs over the window.
    pub(super) fn drop_frame(&self, fit: &Fit) -> Option<impl IntoElement + use<>> {
        let st = self.style;
        let drop = self.osd.drop.as_ref()?;
        let colour = if drop.usable { st.text } else { st.dim };
        Some(
            div()
                .id("drop")
                .test_support()
                .role(Role::Status)
                .aria_label(drop.text.clone())
                .absolute()
                .size_full()
                .bg(st.ground.opacity(0.5))
                .flex()
                .items_center()
                .justify_center()
                .child(div().absolute().top(px(16.)).left(px(16.)).right(px(16.)).bottom(px(16.)).rounded(px(st.corner)).border_2().border_color(colour))
                .child(
                    div()
                        .id("drop-text")
                        .test_support()
                        .max_w(px(fit.width - 64.))
                        .px(px(20.))
                        .py(px(12.))
                        .rounded(px(st.corner))
                        .bg(st.pill)
                        .text_center()
                        .text_size(px(18.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colour)
                        .child(drop.text.clone()),
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use gpui_kit::{Modifiers, TestAppContext, point, px, size};

    use super::super::osd::{Ask, Osd};
    use super::super::seen::{Seen, open, osd};
    use super::{Drop, Note, Question, Skip, UpNext};

    const SIZES: [(f32, f32); 8] = [(213., 120.), (320., 180.), (479., 270.), (640., 360.), (640., 480.), (900., 506.), (1384., 1077.), (2560., 1440.)];

    fn skip(serial: u64) -> Osd {
        Osd { skip: Some(Skip { text: "Skip Intro".into(), serial, lasts: Some(Duration::from_secs(8)) }), ..osd() }
    }

    fn next() -> UpNext {
        UpNext { heading: "Next episode playing in 20 seconds".into(), title: "S1:E13 Aversion to One's Own Kind".into(), info: "Frieren".into(), progress: Some(0.3), can_stop: true, ..Default::default() }
    }

    fn with_next(next: UpNext) -> Osd {
        Osd { up_next: Some(next), ..osd() }
    }

    /// Drawn, and where it comes to rest.
    fn settled(s: &mut Seen) {
        s.after(0);
        s.after(450);
        s.after(10);
    }

    #[gpui_kit::test]
    fn an_intro_can_be_skipped(cx: &mut TestAppContext) {
        let mut s = open(cx, skip(1), 1280., 720.);
        settled(&mut s);
        let b = s.place("skip-now").unwrap();
        assert_eq!((b.right(), b.bottom(), b.size.height), (px(1256.), px(634.), px(44.)));
        s.press("skip-now");
        assert_eq!(s.asked(), [Ask::SkipSegment]);
        // It grows with the window.
        s.resize(1920., 1080.);
        assert!((s.place("skip-now").unwrap().size.height - px(58.7)).abs() < px(0.5));
    }

    /// It shows how long it stays, and an offer made again begins anew.
    #[gpui_kit::test]
    fn the_skip_button_fills(cx: &mut TestAppContext) {
        let mut s = open(cx, skip(1), 1280., 720.);
        let part = |s: &mut Seen| s.t.cx.update(|window, _| gpui_kit::test::TestWindowExt::find(window, "skip-now").numeric_value());
        s.after(0);
        s.after(4000);
        assert_eq!(part(&mut s), Some(0.5));
        s.show(skip(1));
        assert_eq!(part(&mut s), Some(0.5));
        s.show(skip(2));
        assert_eq!(part(&mut s), Some(0.));
        s.show(Osd { skip: Some(Skip { lasts: None, ..skip(2).skip.unwrap() }), ..osd() });
        assert_eq!(part(&mut s), None);
    }

    #[gpui_kit::test]
    fn a_menu_or_the_next_title_takes_its_place(cx: &mut TestAppContext) {
        let mut s = open(cx, skip(1), 1280., 720.);
        s.menu();
        s.after(0);
        s.after(250);
        assert!(s.place("skip-now").is_none());
        s.keys("escape");
        s.after(0);
        s.after(250);
        assert!(s.place("skip-now").is_some());
        s.show(Osd { up_next: Some(next()), ..skip(1) });
        settled(&mut s);
        assert!(s.place("skip-now").is_none() && s.place("up-next").is_some());
    }

    #[gpui_kit::test]
    fn what_was_skipped_is_only_said(cx: &mut TestAppContext) {
        let mut s = open(cx, Osd { skipped: "Skipped Intro".into(), ..osd() }, 1280., 720.);
        settled(&mut s);
        let b = s.place("skipped").unwrap();
        assert_eq!((b.right(), b.bottom(), s.name("skipped")), (px(1256.), px(634.), "Skipped Intro".into()));
        s.press("skipped");
        assert_eq!(s.asked(), []);
    }

    #[gpui_kit::test]
    fn the_next_episode_is_offered(cx: &mut TestAppContext) {
        let mut s = open(cx, with_next(next()), 1280., 720.);
        settled(&mut s);
        let b = s.place("up-next").unwrap();
        assert_eq!((b.right(), b.bottom(), b.size.width), (px(1256.), px(634.), px(440.)));
        assert_eq!(s.place("next-picture").unwrap().size, size(px(168.), px(94.5)));
        assert_eq!(s.place("play-next").unwrap().size.height, px(40.));
        for (id, ask) in [("play-next", Ask::PlayNext), ("next-picture", Ask::PlayNext), ("hide-next", Ask::HideNext), ("stop-after", Ask::StopAfter)] {
            s.press(id);
            assert_eq!(s.asked(), [ask], "{id}");
        }
        s.show(with_next(UpNext { stopping: true, ..next() }));
        assert!(s.place("stop-after").is_none() && s.place("play-next").is_none());
        s.press("undo-stop");
        assert_eq!(s.asked(), [Ask::UndoStop]);
        // Beside its buttons a click does nothing to the video.
        let edge = s.place("up-next").unwrap().origin + point(px(4.), px(4.));
        s.t.cx.simulate_click(edge, Modifiers::default());
        assert_eq!(s.asked(), []);
        s.show(osd());
        settled(&mut s);
        assert!(s.place("up-next").is_none());
    }

    #[gpui_kit::test]
    fn a_low_window_keeps_the_buttons(cx: &mut TestAppContext) {
        let mut s = open(cx, with_next(next()), 640., 400.);
        settled(&mut s);
        assert!(s.place("next-picture").is_none() && s.place("next-heading").is_some());
        s.resize(320., 180.);
        assert!(s.place("next-heading").is_none());
        assert_eq!(s.row(&["play-next", "hide-next", "stop-after"]), ["play-next", "hide-next"]);
    }

    /// Whatever the size and however long the names.
    #[gpui_kit::test]
    fn offers_stay_in_the_window_and_off_the_controls(cx: &mut TestAppContext) {
        let long = "A very long name ".repeat(12);
        let up = UpNext { heading: long.clone().into(), title: long.clone().into(), info: long.clone().into(), ..next() };
        let note = Note { text: long.into(), button: "Not yet".into() };
        let mut s = open(cx, Osd { up_next: Some(up), note: Some(note), paused: true, ..osd() }, 1280., 720.);
        for (w, h, wish) in SIZES.into_iter().flat_map(|(w, h)| [1., 1.25, 1.5].map(|wish| (w, h, wish))) {
            s.tell(|c, cx| c.size(wish, cx));
            s.resize(w, h);
            settled(&mut s);
            let (card, note, bar) = (s.place("up-next").unwrap(), s.place("note"), s.place("seek").unwrap());
            // Where both have no room the offer is there alone, and in the smallest it covers the controls.
            assert_eq!(note.is_some(), h > 200., "{w} × {h}");
            for b in note.into_iter().chain([card]) {
                assert!(b.left() >= px(0.) && b.right() <= px(w) && b.top() >= px(0.), "{w} × {h}: {b:?}");
                assert!(b.bottom() <= if h > 130. { bar.top() } else { px(h) }, "{w} × {h}: {b:?}");
            }
            if let Some(note) = note {
                assert!(note.bottom() <= card.top() || note.right() <= card.left(), "{w} × {h}: {note:?} on {card:?}");
            }
            for id in ["play-next", "hide-next", "stop-after"] {
                if let Some(b) = s.place(id) {
                    assert!(b.left() >= card.left() && b.right() <= card.right() && b.bottom() <= card.bottom(), "{id} at {w} × {h}: {b:?} in {card:?}");
                }
            }
        }
    }

    /// As the controls, and only as far as the video stays to be seen.
    #[gpui_kit::test]
    fn offers_grow_with_the_controls(cx: &mut TestAppContext) {
        let note = Note { text: "Pausing in 0:30".into(), button: "Not yet".into() };
        let mut s = open(cx, with_next(next()), 1280., 720.);
        let mut sizes = |w, h, wish| {
            s.tell(|c, cx| c.size(wish, cx));
            s.resize(w, h);
            s.show(with_next(next()));
            settled(&mut s);
            let (card, picture, play) = (s.place("up-next").unwrap(), s.place("next-picture"), s.place("play-next").unwrap());
            assert_eq!(s.row(&["play-next", "hide-next", "stop-after"]).len(), 3, "{w} × {h}");
            s.show(Osd { note: Some(note.clone()), ..osd() });
            settled(&mut s);
            let (line, button) = (s.place("note").unwrap(), s.place("note-button").unwrap());
            [card.size.width, card.size.height, picture.map_or(px(0.), |p| p.size.width), play.size.height, line.size.height, line.size.width, button.size.height].map(f32::from)
        };
        let usual = sizes(1280., 720., 1.);
        assert_eq!((usual[0], usual[2], usual[3], usual[4], usual[6]), (440., 168., 40., 52., 40.));
        for (w, h, wish, card, line) in [(1280., 720., 1.25, 1.107, 1.25), (1280., 720., 1.5, 1.107, 1.5), (1920., 1080., 1.5, 1.5, 1.5), (2560., 1440., 1.5, 1.5, 1.5)] {
            let now = sizes(w, h, wish);
            for (n, (now, usual)) in now.into_iter().zip(usual).enumerate() {
                let times = if n < 4 { card } else { line };
                assert!((now - usual * times).abs() < 4., "{n} at {w} × {h}, {wish}: {now} after {usual}");
            }
        }
        // Where the controls themselves have no room to grow, or the card would cover too much.
        assert_eq!(sizes(640., 360., 1.5), sizes(640., 360., 1.));
        assert_eq!(sizes(1280., 720., 1.), usual);
    }

    /// The subtitles keep as far from a note as ever, also from one without a button.
    #[gpui_kit::test]
    fn a_note_takes_the_same_room_with_a_button_and_without(cx: &mut TestAppContext) {
        let note = |button: &str| Osd { note: Some(Note { text: "Pausing in 0:30".into(), button: button.to_owned().into() }), ..osd() };
        let mut s = open(cx, note("Not yet"), 1280., 720.);
        settled(&mut s);
        for wish in [1., 1.5] {
            s.tell(|c, cx| c.size(wish, cx));
            let taken = ["Not yet", ""].map(|button| {
                s.show(note(button));
                settled(&mut s);
                s.t.page.read_with(s.t.cx, |c, _| c.clearance().0)
            });
            assert_eq!(taken[0], taken[1], "{wish}");
            assert!(wish > 1. || taken[0] == 86. + 52., "{taken:?}");
        }
    }

    #[gpui_kit::test]
    fn a_note_says_what_comes(cx: &mut TestAppContext) {
        let note = || Some(Note { text: "Pausing in 0:30".into(), button: "Not yet".into() });
        let mut s = open(cx, Osd { note: note(), ..osd() }, 1280., 720.);
        let b = s.place("note").unwrap();
        assert_eq!((b.center().x, b.bottom(), b.size.height), (px(640.), px(634.), px(52.)));
        s.press("note-button");
        assert_eq!(s.asked(), [Ask::NoteChosen]);
        // In a narrow window it would lie on the card: it goes above it.
        s.resize(640., 480.);
        s.show(Osd { note: note(), ..with_next(next()) });
        settled(&mut s);
        assert_eq!(s.place("note").unwrap().bottom(), s.place("up-next").unwrap().top() - px(12.));
        // Beside it there is room in a wide one.
        s.resize(1920., 1080.);
        settled(&mut s);
        // Lower than the card: the controls went when that came.
        assert!((s.place("note").unwrap().bottom() - px(1080. - 28. * 1.35)).abs() < px(1.));
        s.tell(|c, cx| c.activity(cx));
        s.after(210);
        s.menu();
        assert!(s.place("note").is_none());
    }

    #[gpui_kit::test]
    fn a_question_waits_for_its_answer(cx: &mut TestAppContext) {
        let ask = |id| Osd { question: Some(Question { id, title: "Playback stopped".into(), text: "Waiting for the server…".into(), yes: "Try again".into(), no: "Back".into() }), ..osd() };
        let mut s = open(cx, ask(1), 1280., 720.);
        let b = s.place("question").unwrap();
        assert_eq!(b.center(), point(px(640.), px(360.)));
        // Nothing gets through to what lies under it.
        s.press("play");
        assert_eq!(s.asked(), []);
        s.press("answer-yes");
        s.press("answer-no");
        assert_eq!(s.asked(), [Ask::Answer(1, true), Ask::Answer(1, false)]);
        s.show(ask(2));
        s.keys("enter");
        s.keys("escape");
        assert_eq!(s.asked(), [Ask::Answer(2, true), Ask::Answer(2, false)]);
        // Only to be read: whatever one does closes it.
        s.show(Osd { question: Some(Question { no: "".into(), ..ask(3).question.unwrap() }), ..osd() });
        assert!(s.place("answer-no").is_none());
        s.keys("escape");
        assert_eq!(s.asked(), [Ask::Answer(3, false)]);
        for (w, h) in SIZES {
            s.resize(w, h);
            let (b, yes) = (s.place("question").unwrap(), s.place("answer-yes").unwrap());
            assert!(b.left() >= px(0.) && b.top() >= px(0.) && b.right() <= px(w) && b.bottom() <= px(h) && yes.bottom() <= b.bottom(), "{w} × {h}: {b:?}, {yes:?}");
        }
    }

    #[gpui_kit::test]
    fn a_file_over_the_window_is_told_what_it_would_do(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 1280., 720.);
        assert!(s.place("drop").is_none());
        s.show(Osd { drop: Some(Drop { text: "Drop to use as subtitles".into(), usable: true }), ..osd() });
        assert_eq!(s.place("drop").unwrap().size, size(px(1280.), px(720.)));
        assert_eq!(s.name("drop"), "Drop to use as subtitles");
        let text = s.place("drop-text").unwrap().center();
        assert!((text.x - px(640.)).abs() < px(1.) && (text.y - px(360.)).abs() < px(1.), "{text:?}");
    }
}
