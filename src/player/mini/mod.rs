//! The video in a small window above all others (PLY-267 to 298).

mod place;
#[cfg(test)]
mod tests;

use std::time::Duration;

use essefin_engine::video::player::keys::PlayerKey;
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::button::{bubble, glyph, hung};
use super::glide::Glide;
use super::osd::{Ask, Osd};
use super::presence::{GO_AFTER, Steps};
use super::repeats::Repeats;
use super::style::Style;
use super::video::Spot;
use crate::shell::Quit;
use crate::words::tr;
use place::{Area, Corner, LEAST};
pub use place::{Rect, Saved};

const FADE: Duration = Duration::from_millis(150);
/// A click waits this long for a second one.
const SECOND: Duration = Duration::from_millis(250);
/// From here on it is dragged.
const FAR: f32 = 6.;
/// One notch with Ctrl, one press of + or -.
const NOTCH: f32 = 1.1;
/// How large a button and its glyph are.
const SMALL: (f32, f32) = (40., 22.);
const TIP: Duration = Duration::from_millis(500);

/// What it wants of the player and of the page.
#[derive(Clone, Debug, PartialEq)]
pub enum Does {
    Ask(Ask),
    /// One notch of the wheel, up or down.
    Notch(bool),
    /// On the picture, not on a button.
    RightClick,
    /// The same as this key in the large player, and whether it is held.
    Press(PlayerKey, bool),
    /// Back to full size.
    Full,
    /// Ends playback.
    Stop,
    /// Ends the program.
    Quit,
    /// It was let go at another place.
    Moved(Rect),
    /// It was let go with the pointer here, beyond its display; and where it would stand.
    Away((f32, f32), Rect),
    /// Somebody is there.
    Stirred,
}

/// What it stands in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stay {
    /// A layer over everything that is free of the display: it goes where it wants in it, and what
    /// is around it belongs to the windows below.
    Layer,
    /// A window that the desktop moves.
    Window,
}

/// The left button is down.
struct Held {
    from: Point<Pixels>,
    /// Where it stood.
    start: Rect,
    /// None: all of it moves.
    corner: Option<Corner>,
    /// Far enough to be no click.
    far: bool,
}

pub struct Mini {
    osd: Osd,
    style: Style,
    stay: Stay,
    video: Option<Spot>,
    /// Width by height.
    by: f32,
    saved: Option<(Saved, bool)>,
    area: Area,
    place: Option<Rect>,
    /// What of the window takes the pointer.
    region: Option<Rect>,
    held: Option<Held>,
    awake: bool,
    /// How long the controls stay without a movement.
    goes_after: Duration,
    shade: Glide,
    over: Option<&'static str>,
    tip: bool,
    note: SharedString,
    steps: Steps,
    repeats: Repeats,
    focus: FocusHandle,
    _goes: Task<()>,
    _click: Task<()>,
    _tip: Task<()>,
    _note: Task<()>,
}

impl EventEmitter<Does> for Mini {}

impl Focusable for Mini {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Mini {
    /// `saved`: where it stood last time, and whether that was on this display.
    pub fn new(osd: Osd, style: Style, stay: Stay, by: f32, saved: Option<(Saved, bool)>, repeats: Repeats, cx: &mut Context<Self>) -> Self {
        Self {
            osd,
            style,
            stay,
            video: None,
            by,
            saved,
            area: (0., 0.),
            place: None,
            region: None,
            held: None,
            awake: false,
            goes_after: GO_AFTER,
            shade: Glide::new(FADE),
            over: None,
            tip: false,
            note: SharedString::default(),
            steps: Steps::default(),
            repeats,
            focus: cx.focus_handle(),
            _goes: Task::ready(()),
            _click: Task::ready(()),
            _tip: Task::ready(()),
            _note: Task::ready(()),
        }
    }

    pub fn show(&mut self, osd: Osd, cx: &mut Context<Self>) {
        self.osd = osd;
        cx.notify();
    }

    pub fn dress(&mut self, style: Style, cx: &mut Context<Self>) {
        self.style = style;
        cx.notify();
    }

    /// How long the controls stay from the next movement on.
    pub fn go_after(&mut self, stay: Duration) {
        self.goes_after = stay;
    }

    /// Where the picture comes.
    pub fn carry(&mut self, video: Option<Spot>, cx: &mut Context<Self>) {
        self.video = video;
        cx.notify();
    }

    /// A line for a moment.
    pub fn note(&mut self, text: SharedString, lasts: Duration, cx: &mut Context<Self>) {
        self.note = text;
        self._note = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(lasts).await;
            _ = this.update(cx, |this, cx| {
                this.note = SharedString::default();
                cx.notify();
            });
        });
        cx.notify();
    }

    /// Another picture: width by height.
    pub fn shape(&mut self, by: f32, cx: &mut Context<Self>) {
        if by == self.by {
            return;
        }
        self.by = by;
        if let (Stay::Layer, Some(r)) = (self.stay, self.place) {
            self.place = Some(place::sized(r, r.w, by, self.area));
        }
        cx.notify();
    }

    /// None: it has not been drawn yet.
    pub fn place(&self) -> Option<Rect> {
        self.place
    }

    /// How much of the lower edge its controls take, of how much.
    pub fn clearance(&self) -> (f64, f64) {
        let high = f64::from(self.place.unwrap_or_default().h);
        (if self.controls() { 44. } else { 0. }, high)
    }

    pub fn stay(&self) -> Stay {
        self.stay
    }

    #[cfg(test)]
    pub fn stays_for(&self) -> Duration {
        self.goes_after
    }

    #[cfg(test)]
    pub fn forget_place(&mut self) {
        self.place = None;
    }

    #[cfg(test)]
    pub fn stand(&mut self, r: Rect) {
        self.place = Some(r);
    }

    #[cfg(test)]
    pub fn shown_note(&self) -> Option<SharedString> {
        Some(self.note.clone()).filter(|n| !n.is_empty())
    }

    /// Where a window of its own opens in what is free of the display, and how large.
    pub fn window(area: Area, by: f32, saved: Option<&(Saved, bool)>) -> Rect {
        saved.map_or_else(|| place::first(area, by), |(s, there)| place::restored(s, *there, area, by))
    }

    /// Before each frame: where it stands in what there is.
    fn settle(&mut self, window: &Window) {
        let now = window.viewport_size();
        let area = (f32::from(now.width), f32::from(now.height));
        // A layer hears how large it is after its first picture. Until then it takes no pointer.
        if self.stay == Stay::Layer && (area.0 < LEAST || self.place.is_none() && area.1 < LEAST) {
            return window.set_input_region(Some(&[]));
        }
        let place = match (self.stay, self.place) {
            (Stay::Window, _) => Rect { x: 0., y: 0., w: area.0, h: area.1 },
            (Stay::Layer, Some(r)) if area == self.area => r,
            (Stay::Layer, Some(r)) => place::again(r, self.area, self.by, area),
            (Stay::Layer, None) => match &self.saved {
                Some((saved, there)) => place::restored(saved, *there, area, self.by),
                None => place::first(area, self.by),
            },
        };
        (self.area, self.place) = (area, Some(place));
        if self.stay == Stay::Layer && self.region != Some(place) {
            self.region = Some(place);
            window.set_input_region(Some(&[place.bounds()]));
        }
    }

    // ------------------------------------------------------------------ somebody is there

    fn controls(&self) -> bool {
        self.awake || self.osd.question.is_some()
    }

    fn stir(&mut self, cx: &mut Context<Self>) {
        self.awake = true;
        let stay = self.goes_after;
        self._goes = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(stay).await;
            _ = this.update(cx, |this, cx| {
                this.awake = false;
                cx.notify();
            });
        });
        cx.emit(Does::Stirred);
        cx.notify();
    }

    fn hover(&mut self, id: &'static str, over: bool, cx: &mut Context<Self>) {
        if over {
            (self.over, self.tip) = (Some(id), false);
            self._tip = cx.spawn(async move |this, cx| {
                cx.background_executor().timer(TIP).await;
                _ = this.update(cx, |this, cx| {
                    this.tip = true;
                    cx.notify();
                });
            });
        } else if self.over == Some(id) {
            (self.over, self.tip) = (None, false);
        }
        cx.notify();
    }

    // ------------------------------------------------------------------ mouse

    fn down(&mut self, corner: Option<Corner>, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        if self.stay == Stay::Window && !window.is_window_active() {
            window.activate_window();
        }
        cx.stop_propagation();
        let Some(start) = self.place else { return };
        if let (Stay::Window, Some(corner)) = (self.stay, corner) {
            window.start_window_resize(match corner {
                Corner::TopLeft => ResizeEdge::TopLeft,
                Corner::TopRight => ResizeEdge::TopRight,
                Corner::BottomLeft => ResizeEdge::BottomLeft,
                Corner::BottomRight => ResizeEdge::BottomRight,
            });
            return;
        }
        if corner.is_none() && e.click_count == 2 {
            self._click = Task::ready(());
            if self.osd.question.is_none() {
                cx.emit(Does::Full);
            }
            return;
        }
        self.held = Some(Held { from: e.position, start, corner, far: corner.is_some() });
    }

    fn moved(&mut self, e: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(held) = &mut self.held else { return };
        if e.pressed_button != Some(MouseButton::Left) {
            // It was let go where nobody saw it.
            let from = held.from;
            return self.up(from, cx);
        }
        let by = (f32::from(e.position.x - held.from.x), f32::from(e.position.y - held.from.y));
        held.far |= by.0.abs() > FAR || by.1.abs() > FAR;
        if !held.far {
            return;
        }
        if self.stay == Stay::Window {
            self.held = None;
            window.start_window_move();
            return;
        }
        self.place = Some(match held.corner {
            None => place::dragged(held.start, by),
            Some(corner) => place::resized(held.start, corner, by, self.by, self.area),
        });
        self.stir(cx);
    }

    fn up(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let (Some(held), Some(r)) = (self.held.take(), self.place) else { return };
        if held.far {
            let at = (f32::from(at.x), f32::from(at.y));
            let away = at.0 < 0. || at.1 < 0. || at.0 >= self.area.0 || at.1 >= self.area.1;
            let there = place::released(r, self.area);
            self.place = Some(there);
            cx.emit(if away && held.corner.is_none() { Does::Away(at, r) } else { Does::Moved(there) });
            cx.notify();
        } else if self.osd.question.is_none() {
            self._click = cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SECOND).await;
                _ = this.update(cx, |_, cx| cx.emit(Does::Ask(Ask::PlayPause)));
            });
        }
    }

    fn wheel(&mut self, e: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let steps = self.steps.count(e.delta, cx.background_executor().now());
        if steps == 0 {
            return;
        }
        if e.modifiers.control {
            return self.size(steps, window, cx);
        }
        (0..steps.abs()).for_each(|_| cx.emit(Does::Notch(steps > 0)));
    }

    /// So many steps larger.
    fn size(&mut self, steps: i32, window: &mut Window, cx: &mut Context<Self>) {
        let Some(r) = self.place else { return };
        let wide = r.w * NOTCH.powi(steps);
        match self.stay {
            Stay::Layer => self.place = Some(place::sized(r, wide, self.by, self.area)),
            Stay::Window => {
                let free = window.display(cx).map(|d| d.visible_bounds().size);
                let area = free.map_or((1920., 1080.), |s| (f32::from(s.width), f32::from(s.height)));
                window.resize(place::sized(r, wide, self.by, area).bounds().size);
            }
        }
        cx.notify();
    }

    fn key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let held = self.repeats.press(e, cx.background_executor().now());
        let m = &e.keystroke.modifiers;
        if m.alt || m.platform {
            return;
        }
        let key = super::page::name(&e.keystroke);
        let press = match (key, m.control) {
            ("w", true) if !held => return cx.emit(Does::Stop),
            (_, true) => return,
            ("+" | "=", _) => return self.size(1, window, cx),
            ("-" | "_", _) => return self.size(-1, window, cx),
            ("s" | "S", _) => if m.shift { PlayerKey::SaveFramePlain } else { PlayerKey::SaveFrame },
            _ if m.shift => return,
            ("space" | " " | "k" | "K", _) => PlayerKey::PlayPause,
            ("p" | "P" | "f" | "F" | "enter" | "escape", _) if !held => return cx.emit(Does::Full),
            ("left", _) => PlayerKey::SeekBack,
            ("right", _) => PlayerKey::SeekForward,
            ("up", _) => PlayerKey::VolumeUp,
            ("down", _) => PlayerKey::VolumeDown,
            _ => return,
        };
        cx.emit(Does::Press(press, held));
        cx.stop_propagation();
    }

    // ------------------------------------------------------------------ what is drawn

    fn button(&self, id: &'static str, icon: &'static str, name: SharedString, (side, sign): (f32, f32), does: Does, cx: &Context<Self>) -> impl IntoElement + use<> {
        let st = self.style;
        let tip = (self.tip && self.over == Some(id)).then(|| {
            div().absolute().top_0().left(relative(0.5)).w(px(0.)).child(hung(Anchor::TopCenter, side + 4., bubble(name.clone(), None, st)))
        });
        div()
            .id(id)
            .test_support()
            .role(Role::Button)
            .aria_label(name)
            .size(px(side))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|d| d.bg(white().opacity(0.1)))
            .active(|d| d.bg(white().opacity(0.18)))
            .child(glyph(icon, sign, white()))
            .children(tip)
            .on_any_mouse_down(|_, _, cx| cx.stop_propagation())
            .on_hover(cx.listener(move |this, over: &bool, _, cx| this.hover(id, *over, cx)))
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(does.clone())))
    }

    /// What is offered: to skip, to go on.
    fn pill(&self, id: &'static str, text: SharedString, does: Does, cx: &Context<Self>) -> impl IntoElement + use<> {
        let st = self.style;
        let lit = self.over == Some(id);
        let (ground, colour) = match (st.material, lit) {
            (false, true) => (white(), st.ground),
            (false, false) => (st.offer, white()),
            (true, true) => (st.plain_hover, st.on_plain),
            (true, false) => (st.plain, st.on_plain),
        };
        div()
            .id(id)
            .test_support()
            .role(Role::Button)
            .aria_label(text.clone())
            .h(px(32.))
            .px(px(12.))
            .flex()
            .items_center()
            .rounded(px(if st.material { 16. } else { 4. }))
            .border_1()
            .border_color(st.offer_line)
            .bg(ground)
            .text_color(colour)
            .text_size(px(13.))
            .font_weight(FontWeight::SEMIBOLD)
            .whitespace_nowrap()
            .cursor_pointer()
            .on_any_mouse_down(|_, _, cx| cx.stop_propagation())
            .on_hover(cx.listener(move |this, over: &bool, _, cx| this.hover(id, *over, cx)))
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(does.clone())))
            .child(text)
    }

    fn position(&self) -> SharedString {
        let (at, whole) = (&self.osd.position, &self.osd.whole);
        if whole.is_empty() { at.clone() } else { format!("{at} / {whole}").into() }
    }

    fn shade(&self, shown: f32, cx: &Context<Self>) -> Option<Div> {
        if shown <= 0.01 {
            return None;
        }
        let corner = || div().absolute().top(px(4.));
        let shade = div().absolute().size_full().bg(black().opacity(0.55)).opacity(shown);
        let full: SharedString = format!("{} (P)", tr("MiniPlayerFull")).into();
        let shade = shade
            .child(corner().left(px(4.)).child(self.button("mini-full", "open_in_full", full, SMALL, Does::Full, cx)))
            .child(corner().right(px(4.)).child(self.button("mini-close", "close", tr("MiniPlayerClose"), SMALL, Does::Stop, cx)));
        let middle = div().absolute().size_full().flex().flex_col().items_center().justify_center().gap(px(10.));
        if let Some(question) = &self.osd.question {
            let still = div().id("mini-still").test_support().text_color(white()).text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(tr("MiniPlayerStill"));
            let on = self.pill("mini-continue", tr("MiniPlayerContinue"), Does::Ask(Ask::Answer(question.id, true)), cx);
            return Some(shade.child(middle.child(still).child(on)));
        }
        let (icon, name) = if self.osd.paused { ("play_arrow", tr("Play")) } else { ("pause", tr("ButtonPause")) };
        // (In the lowest it would reach into what is offered below.)
        let size = if self.place.is_some_and(|r| r.h < 160.) { (44., 30.) } else { (56., 36.) };
        let play = self.osd.cover.is_none().then(|| middle.child(self.button("mini-play", icon, name, size, Does::Ask(Ask::PlayPause), cx)));
        let position = div()
            .id("mini-position")
            .test_support()
            .absolute()
            .left(px(12.))
            .bottom(px(12.))
            .text_color(white())
            .text_size(px(13.))
            .line_height(px(16.))
            .child(self.position());
        Some(shade.children(play).when(!self.osd.position.is_empty(), |d| d.child(position)))
    }

    fn grips(&self, cx: &Context<Self>) -> [Div; 4] {
        Corner::ALL.map(|corner| {
            div()
                .absolute()
                .size(px(if corner.top() { 10. } else { 16. }))
                .map(|d| if corner.top() { d.top_0() } else { d.bottom_0() })
                .map(|d| if corner.left() { d.left_0() } else { d.right_0() })
                .map(|d| if corner.top() == corner.left() { d.cursor_nwse_resize() } else { d.cursor_nesw_resize() })
                .occlude()
                .on_mouse_down(MouseButton::Left, cx.listener(move |this, e, window, cx| this.down(Some(corner), e, window, cx)))
        })
    }

    /// What lies on the picture.
    fn above(&self, shown: f32, r: Rect, cx: &Context<Self>) -> impl IntoElement + use<> {
        let st = self.style;
        let note = if self.note.is_empty() { self.osd.note.as_ref().map(|n| n.text.clone()) } else { Some(self.note.clone()) };
        let note = note.map(|text| {
            let pill = div()
                .id("mini-note")
                .test_support()
                .max_w(px(r.w - 104.))
                .h(px(28.))
                .px(px(10.))
                .rounded(px(14.))
                .flex()
                .items_center()
                .bg(st.pill)
                .text_color(st.text)
                .text_size(px(12.))
                .child(div().truncate().child(text));
            div().absolute().top(px(10.)).w_full().flex().justify_center().child(pill)
        });
        let skip = self.osd.skip.as_ref().filter(|_| self.osd.question.is_none());
        let skip = skip.map(|s| {
            div().absolute().right(px(12.)).bottom(px(12.)).child(self.pill("mini-skip", s.text.clone(), Does::Ask(Ask::SkipSegment), cx))
        });
        let line = div().id("mini-progress").test_support().absolute().bottom_0().w_full().h(px(2.)).bg(white().opacity(0.2));
        let line = line.child(div().h_full().w(relative(self.osd.at.unwrap_or_default().clamp(0., 1.))).bg(if st.material { st.accent } else { white() }));
        // (It takes the pointer: what lies under the video gets none.)
        div()
            .id("mini-picture")
            .absolute()
            .size_full()
            .on_mouse_move(cx.listener(|this, _: &MouseMoveEvent, _, cx| this.stir(cx)))
            .on_mouse_down(MouseButton::Left, cx.listener(|this, e, window, cx| this.down(None, e, window, cx)))
            .on_mouse_down(MouseButton::Right, cx.listener(|this, _, _, cx| {
                if this.osd.question.is_none() {
                    cx.emit(Does::RightClick);
                }
            }))
            .on_scroll(cx.listener(Self::wheel))
            .children(self.shade(shown, cx))
            .children(note)
            .children(skip)
            .child(line)
            .children(self.grips(cx))
    }

    /// While something is held, the pointer counts wherever it is.
    fn watcher(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let page = cx.entity().downgrade();
        canvas(
            |_, _, _| (),
            move |_, _, window, _| {
                let this = page.clone();
                window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture {
                        _ = this.update(cx, |this, cx| this.moved(e, window, cx));
                    }
                });
                let this = page.clone();
                window.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture && e.button == MouseButton::Left {
                        _ = this.update(cx, |this, cx| this.up(e.position, cx));
                    }
                });
            },
        )
        .absolute()
        .size_full()
    }
}

impl Render for Mini {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.settle(window);
        let Some(r) = self.place else { return div() };
        let now = cx.background_executor().now();
        self.shade.turn(self.controls(), now);
        if self.shade.moves(now) {
            window.request_animation_frame();
        }
        let shown = self.shade.at(now);
        let hidden = !self.controls() && window.is_window_active();
        div().size_full().track_focus(&self.focus).key_context("Mini").on_key_down(cx.listener(Self::key)).on_key_up(cx.listener(|this, e, _, cx| this.repeats.release(e, cx.background_executor().now()))).on_action(cx.listener(|_, _: &Quit, _, cx| cx.emit(Does::Quit))).child(self.watcher(cx)).child(
            div()
                .id("mini")
                .test_support()
                .absolute()
                .left(px(r.x))
                .top(px(r.y))
                .w(px(r.w))
                .h(px(r.h))
                .overflow_hidden()
                .bg(black())
                .when(hidden, |d| d.cursor_default())
                .children(self.video.as_ref().map(Spot::place))
                .child(deferred(self.above(shown, r, cx))),
        )
    }
}
