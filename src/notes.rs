//! Short messages: what was done, and what did not work. They stand in a corner of the window one
//! below the other, each as wide as its text. They come in a hand's breadth from where they stand,
//! and make room for each other without a jump.

use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::{Icon, Sizable as _, h_flex};
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::look::material::{self, Material as _, Palette};
use crate::look::widgets::icon_button;
use crate::shell::{SIDE, TITLE_BAR};
use crate::words::tr;

/// No message is wider, at the usual size.
pub const WIDEST: f32 = 420.;
/// From the edges of the page, and what is left free at the other side of a narrow window.
const MARGIN: f32 = 16.;
const BETWEEN: f32 = 8.;
/// As many at once; the oldest makes room.
const MOST: usize = 3;

const COMES: Duration = Duration::from_millis(200);
const GOES: Duration = Duration::from_millis(150);
/// How far from its place it begins.
const WAY: f32 = 12.;
/// When the pointer leaves them, what is nearly over stays at least this long.
const REST: Duration = Duration::from_millis(1500);

type Press = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Info,
    Success,
    Error,
}

#[derive(Clone)]
pub struct Note {
    kind: Kind,
    text: SharedString,
    key: Option<SharedString>,
    buttons: Vec<(SharedString, SharedString, Press)>,
    lasts: Option<Duration>,
}

impl Note {
    fn new(kind: Kind, text: impl Into<SharedString>) -> Self {
        Self { kind, text: text.into(), key: None, buttons: Vec::new(), lasts: None }
    }

    pub fn info(text: impl Into<SharedString>) -> Self {
        Self::new(Kind::Info, text)
    }

    pub fn success(text: impl Into<SharedString>) -> Self {
        Self::new(Kind::Success, text)
    }

    pub fn error(text: impl Into<SharedString>) -> Self {
        Self::new(Kind::Error, text)
    }

    /// Of those with one key only one is there: the next takes its place.
    pub fn key(mut self, key: impl Into<SharedString>) -> Self {
        self.key = Some(key.into());
        self
    }

    /// A button, which also closes it. Without [`Note::lasts`] it then waits for an answer.
    pub fn button(mut self, id: impl Into<SharedString>, label: impl Into<SharedString>, press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.buttons.push((id.into(), label.into(), Rc::new(press)));
        self
    }

    pub fn lasts(mut self, time: Duration) -> Self {
        self.lasts = Some(time);
        self
    }

    /// None: until somebody closes it.
    fn time(&self) -> Option<Duration> {
        // (Long enough to read it.)
        let read = Duration::from_millis(3000 + 50 * self.text.chars().count() as u64).clamp(Duration::from_secs(5), Duration::from_secs(10));
        self.lasts.or((self.buttons.is_empty()).then_some(read))
    }

    /// Whether `other` says the same, or takes its place.
    fn is(&self, other: &Self) -> bool {
        match (&self.key, &other.key) {
            (None, None) => (self.kind, &self.text) == (other.kind, &other.text) && self.buttons.is_empty() && other.buttons.is_empty(),
            (a, b) => a == b,
        }
    }
}

/// The corner they stand in.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Stand {
    /// At the top right of the page.
    #[default]
    Page,
    /// At the lower left of a video, so far from the two edges, and so many times as large as usual.
    Video { side: f32, bottom: f32, times: f32 },
}

impl Stand {
    /// How far the first one is from the edge it stands at.
    fn first(self) -> f32 {
        match self {
            Stand::Page => TITLE_BAR + MARGIN,
            Stand::Video { bottom, .. } => bottom,
        }
    }

    fn times(self) -> f32 {
        if let Stand::Video { times, .. } = self { times } else { 1. }
    }
}

struct Shown {
    id: usize,
    note: Note,
    came: Instant,
    /// Since when it goes.
    goes: Option<Instant>,
    place: Option<Glide>,
    /// What is left of its time, as of `began`.
    left: Option<Duration>,
    began: Instant,
    over: Option<Task<()>>,
    /// One of its buttons may have the keys.
    focus: FocusHandle,
}

impl Shown {
    /// How much of it is to be seen.
    fn seen(&self, now: Instant, cx: &App) -> f32 {
        match self.goes {
            _ if cx.reduce_motion() => self.goes.map_or(1., |_| 0.),
            Some(since) => 1. - eased(now - since, GOES),
            None => eased(now - self.came, COMES),
        }
    }
}

/// On the way from one place to another.
#[derive(Clone, Copy, Debug)]
struct Glide {
    from: f32,
    to: f32,
    began: Instant,
}

impl Glide {
    fn still(at: f32, now: Instant) -> Self {
        Self { from: at, to: at, began: now }
    }

    fn at(&self, now: Instant) -> f32 {
        self.from + (self.to - self.from) * eased(now - self.began, COMES)
    }

    fn moves(&self, now: Instant) -> bool {
        self.from != self.to && now - self.began < COMES
    }

    /// Another place: from where it is now.
    fn go(&mut self, to: f32, now: Instant) {
        if (self.to - to).abs() > 0.5 {
            *self = Self { from: self.at(now), to, began: now };
        }
    }
}

/// Fast at first, gentle at the end.
fn eased(gone: Duration, whole: Duration) -> f32 {
    let t = (gone.as_secs_f32() / whole.as_secs_f32()).min(1.);
    1. - (1. - t).powi(3)
}

/// What the words on a button of theirs are drawn in.
fn written(p: Palette) -> Hsla {
    material::readable_on(p.surface_container_high, p.primary)
}

#[derive(Default)]
struct Notes {
    /// The newest last.
    all: Vec<Shown>,
    next: usize,
    stand: Stand,
    /// The one under the pointer: as long as somebody reads, none goes.
    hovered: Option<usize>,
    /// What had the keys before one of them got them.
    before: Option<WeakFocusHandle>,
}

/// The messages of each window.
#[derive(Default)]
struct OfWindows(HashMap<WindowId, Entity<Notes>>);

impl Global for OfWindows {}

fn notes(window: &Window, cx: &mut App) -> Entity<Notes> {
    let id = window.window_handle().window_id();
    if let Some(there) = cx.default_global::<OfWindows>().0.get(&id) {
        return there.clone();
    }
    let made = cx.new(|_| Notes::default());
    cx.global_mut::<OfWindows>().0.insert(id, made.clone());
    made
}

/// Shows a message in this window.
pub fn show(note: Note, window: &Window, cx: &mut App) {
    notes(window, cx).update(cx, |notes, cx| notes.show(note, cx));
}

/// Takes away the one with this key.
pub fn close(key: &str, window: &Window, cx: &mut App) {
    notes(window, cx).update(cx, |notes, cx| {
        let ids: Vec<usize> = notes.all.iter().filter(|s| s.note.key.as_ref().is_some_and(|k| k == key)).map(|s| s.id).collect();
        ids.into_iter().for_each(|id| notes.go(id, cx));
    });
}

/// Where they stand from now on.
pub fn stand(stand: Stand, window: &Window, cx: &mut App) {
    notes(window, cx).update(cx, |notes, cx| notes.stand(stand, cx));
}

/// What can be read now, the newest first.
#[cfg(test)]
pub fn shown(window: &Window, cx: &mut App) -> Vec<SharedString> {
    notes(window, cx).read(cx).all.iter().rev().filter(|s| s.goes.is_none()).map(|s| s.note.text.clone()).collect()
}

#[cfg(test)]
pub fn stands(window: &Window, cx: &mut App) -> Stand {
    notes(window, cx).read(cx).stand
}

impl Notes {
    fn show(&mut self, note: Note, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let left = note.time();
        if let Some(same) = self.all.iter_mut().find(|s| s.goes.is_none() && s.note.is(&note)) {
            (same.note, same.left, same.began) = (note, left, now);
        } else {
            let id = self.next;
            self.next += 1;
            self.all.push(Shown { id, note, came: now, goes: None, place: None, left, began: now, over: None, focus: cx.focus_handle() });
        }
        // The oldest makes room, but one that waits for an answer only for others that do: beside
        // three of them, one that goes by itself is a fourth for as long as it takes to read it.
        loop {
            let there = || self.all.iter().filter(|s| s.goes.is_none());
            let (count, newest) = (there().count(), there().last().map(|s| (s.id, s.left.is_some())));
            let Some((newest, goes)) = newest.filter(|_| count > MOST) else { break };
            let by_itself = there().find(|s| s.left.is_some() && s.id != newest);
            let Some(oldest) = by_itself.or_else(|| there().next().filter(|_| !goes)).map(|s| s.id) else { break };
            self.go(oldest, cx);
        }
        self.count_down(cx);
        cx.notify();
    }

    fn stand(&mut self, mut stand: Stand, cx: &mut Context<Self>) {
        // While one shows over a video they only move up: not with every line of the subtitles.
        if let (Stand::Video { bottom, .. }, Stand::Video { bottom: now, .. }, false) = (&mut stand, self.stand, self.all.is_empty()) {
            *bottom = bottom.max(now);
        }
        if stand == self.stand {
            return;
        }
        // Into another corner it does not fly through the window.
        if std::mem::discriminant(&stand) != std::mem::discriminant(&self.stand) {
            self.all.iter_mut().for_each(|s| s.place = None);
        }
        self.stand = stand;
        if !self.all.is_empty() {
            cx.notify();
        }
    }

    /// Each has a clock of its own, which stands still under the pointer.
    fn count_down(&mut self, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let held = self.hovered.is_some();
        for s in self.all.iter_mut().filter(|s| s.goes.is_none()) {
            s.over = None;
            let Some(left) = s.left else { continue };
            if held {
                continue;
            }
            let left = left.saturating_sub(now - s.began);
            let id = s.id;
            s.over = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(left).await;
                _ = this.update(cx, |this, cx| this.go(id, cx));
            }));
        }
    }

    fn hover(&mut self, id: usize, over: bool, cx: &mut Context<Self>) {
        let hovered = if over { Some(id) } else { self.hovered.filter(|h| *h != id) };
        if hovered != self.hovered {
            self.hold(hovered, cx);
        }
    }

    fn hold(&mut self, hovered: Option<usize>, cx: &mut Context<Self>) {
        if hovered.is_some() != self.hovered.is_some() {
            let now = cx.background_executor().now();
            for s in &mut self.all {
                // What was used of it up to now; or it goes on.
                if hovered.is_some() {
                    s.left = s.left.map(|left| left.saturating_sub(now - s.began).max(REST));
                }
                s.began = now;
            }
        }
        self.hovered = hovered;
        self.count_down(cx);
    }

    fn go(&mut self, id: usize, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let Some(s) = self.all.iter_mut().find(|s| s.id == id && s.goes.is_none()) else { return };
        s.goes = Some(now);
        s.over = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(GOES).await;
            _ = this.update(cx, |this, cx| {
                this.all.retain(|s| s.id != id);
                cx.notify();
            });
        }));
        if self.hovered == Some(id) {
            self.hold(None, cx);
        }
        cx.notify();
    }

    fn press(&mut self, id: usize, n: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.all.iter().find(|s| s.id == id && s.goes.is_none()) else { return };
        let press = s.note.buttons[n].2.clone();
        self.go(id, cx);
        // (It may show the next one.)
        window.defer(cx, move |window, cx| press(window, cx));
    }

    /// Who was at a button of one that goes is back where they were: else the keys would be nowhere.
    fn keep_keys(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(at) = self.all.iter().find(|s| s.focus.contains_focused(window, cx)) else {
            self.before = window.focused(cx).map(|focus| focus.downgrade());
            return;
        };
        if at.goes.is_some() {
            match self.before.as_ref().and_then(|before| before.upgrade()) {
                Some(before) => window.focus(&before, cx),
                None => window.blur(cx),
            }
        }
    }

    fn draw(&self, s: &Shown, cx: &mut Context<Self>) -> AnyElement {
        let p = if self.stand == Stand::Page { cx.m3() } else { material::dark(cx) };
        let (id, seen) = (s.id, s.seen(cx.background_executor().now(), cx));
        let (icon, colour) = match s.note.kind {
            Kind::Info => (Lucide::Info, p.primary),
            Kind::Success => (Lucide::CircleCheck, p.primary),
            Kind::Error => (Lucide::TriangleAlert, p.error),
        };
        let (written, k) = (written(p), self.stand.times());
        let button = |(n, (id_, label, _)): (usize, &(SharedString, SharedString, Press))| {
            Button::new(id_.clone())
                .ghost()
                .small()
                .rounded(ButtonRounded::Size(px(16. * k)))
                .text_color(written)
                // (A button knows only its own sizes of letters.)
                .map(|b| match k > 1. {
                    true => b.h(px(24. * k)).px(px(8. * k)).accessibility_label(label.clone()).child(div().text_size(px(14. * k)).child(label.clone())),
                    false => b.label(label.clone()),
                })
                .on_click(cx.listener(move |this, _, window, cx| this.press(id, n, window, cx)))
        };
        h_flex()
            .id(("note", id))
            .test_support()
            .role(if s.note.kind == Kind::Error { Role::Alert } else { Role::Status })
            .aria_label(s.note.text.clone())
            .max_w(px(WIDEST * k))
            .min_h(px(48. * k))
            .pl(px(16. * k))
            .pr(px(8. * k))
            .py(px(8. * k))
            .gap(px(12. * k))
            .rounded(px(16. * k))
            .bg(p.surface_container_high)
            .text_color(p.on_surface)
            .text_size(px(14. * k))
            .line_height(px(20. * k))
            .shadow(vec![BoxShadow { color: black().opacity(0.3), offset: point(px(0.), px(4.)), blur_radius: px(16.), spread_radius: px(0.), inset: false }])
            .opacity(seen)
            .occlude()
            .track_focus(&s.focus)
            // (A click on it leaves the keys where they are.)
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_key_down(cx.listener(move |this, e: &KeyDownEvent, _, cx| {
                if e.keystroke.key == "escape" && !e.keystroke.modifiers.modified() {
                    this.go(id, cx);
                    cx.stop_propagation();
                }
            }))
            // (Only a pointer that moves holds it: one that rests, maybe hidden over a video, may
            // just be where a new message comes.)
            .on_mouse_move(cx.listener(move |this, _, _, cx| this.hover(id, true, cx)))
            .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                if !over {
                    this.hover(id, false, cx);
                }
            }))
            .on_mouse_down(MouseButton::Middle, cx.listener(move |this, _, _, cx| this.go(id, cx)))
            .child(Icon::new(icon).flex_none().size(px(20. * k)).text_color(colour))
            .child(div().flex_1().min_w_0().child(s.note.text.clone()))
            .child(
                h_flex()
                    .flex_none()
                    .gap(px(4. * k))
                    .children(s.note.buttons.iter().enumerate().map(button))
                    .child(icon_button("close-note", Lucide::X, tr("ButtonClose")).map(|b| if k > 1. { b.with_size(px(24. * k)) } else { b.small() }).text_color(p.on_surface_variant).on_click(cx.listener(move |this, _, _, cx| this.go(id, cx)))),
            )
            .into_any_element()
    }
}

impl Render for Notes {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.keep_keys(window, cx);
        // The one that goes lies under the others.
        let mut order: Vec<&Shown> = self.all.iter().collect();
        order.sort_by_key(|s| s.goes.is_none());
        let drawn = order.into_iter().map(|s| (s.id, self.draw(s, cx))).collect();
        Pile { notes: cx.entity(), drawn }
    }
}

/// Lays them out: each as large as it is, and so far from the edge as those before it need.
struct Pile {
    notes: Entity<Notes>,
    drawn: Vec<(usize, AnyElement)>,
}

impl Element for Pile {
    type RequestLayoutState = ();
    type PrepaintState = Vec<AnyElement>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        let style = Style { size: size(relative(1.).into(), relative(1.).into()), ..Default::default() };
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, bounds: Bounds<Pixels>, _: &mut (), window: &mut Window, cx: &mut App) -> Self::PrepaintState {
        let now = cx.background_executor().now();
        let still = cx.reduce_motion();
        let whole = f32::from(bounds.size.width);
        let widest = WIDEST * self.notes.read(cx).stand.times();
        let room = size(AvailableSpace::Definite(px(widest.min(whole - 2. * MARGIN))), AvailableSpace::MinContent);
        let mut drawn: Vec<(usize, AnyElement, Size<Pixels>)> = std::mem::take(&mut self.drawn)
            .into_iter()
            .map(|(id, mut note)| {
                let size = note.layout_as_root(room, window, cx);
                (id, note, size)
            })
            .collect();
        let (places, moves, stand) = self.notes.update(cx, |notes, _| {
            let mut next = notes.stand.first();
            let (mut places, mut moves) = (HashMap::new(), false);
            for s in notes.all.iter_mut().rev() {
                let Some((_, _, size)) = drawn.iter().find(|(id, ..)| *id == s.id) else { continue };
                if let Some(since) = s.goes {
                    moves |= now - since < GOES;
                    places.insert(s.id, s.place.map_or(next, |p| p.at(now)));
                    continue;
                }
                let place = s.place.get_or_insert(Glide::still(next, now));
                place.go(next, now);
                if still {
                    *place = Glide::still(next, now);
                }
                let come = if still { 1. } else { eased(now - s.came, COMES) };
                moves |= come < 1. || place.moves(now);
                places.insert(s.id, place.at(now) - WAY * (1. - come));
                next += f32::from(size.height) + BETWEEN;
            }
            (places, moves, notes.stand)
        });
        if moves {
            window.request_animation_frame();
        }
        let mut done = Vec::with_capacity(drawn.len());
        for (id, mut note, size) in drawn.drain(..) {
            let Some(from_edge) = places.get(&id).copied() else { continue };
            let at = match stand {
                Stand::Page => point(px(whole - SIDE - MARGIN) - size.width, px(from_edge)),
                Stand::Video { side, .. } => point(px(side), bounds.size.height - px(from_edge) - size.height),
            };
            // (Whole pixels: the text would tremble.)
            let scale = window.scale_factor();
            let at = at.map(|v| (v * scale).round() / scale);
            note.prepaint_at(bounds.origin + at, window, cx);
            done.push(note);
        }
        done
    }

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), drawn: &mut Self::PrepaintState, window: &mut Window, cx: &mut App) {
        for note in drawn {
            note.paint(window, cx);
        }
    }
}

/// A view with the messages of its window above everything in it, dialogs too.
pub struct Over {
    view: AnyView,
    notes: Entity<Notes>,
}

pub fn over(view: impl Into<AnyView>, window: &Window, cx: &mut App) -> Entity<Over> {
    let notes = notes(window, cx);
    cx.new(|_| Over { view: view.into(), notes })
}

impl Render for Over {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().relative().size_full().child(self.view.clone()).child(deferred(div().absolute().inset_0().child(self.notes.clone())).with_priority(ABOVE_ALL))
    }
}

/// (As the toolkit's own messages.)
const ABOVE_ALL: usize = gpui_kit::base::TOP_PRIORITY;

#[cfg(test)]
mod tests {
    // Not everything: GPUI has a `test` attribute of its own.
    use core::prelude::v1::test;
    use std::cell::Cell;

    use essefin_engine::settings::ColorStyle;
    use essefin_engine::settings::app::PALETTES;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{Bounds, MouseButton, Pixels, Render, TestAppContext, point};

    use super::*;
    use crate::trial::{self, Trial};

    struct Empty;
    impl Render for Empty {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full()
        }
    }

    /// The accent as it is, and where that is too faint on a message a shade of it.
    #[test]
    fn the_words_on_a_button_can_be_read_in_every_colour() {
        use ColorStyle::*;
        let mut shaded = Vec::new();
        let both = |(name, colour)| [(name, material::Source::Palette(colour)), (name, material::Source::Picture(colour))];
        for (name, source) in PALETTES.into_iter().flat_map(both) {
            for style in [Mono, Tonal, Faithful, Vibrant, Expressive] {
                for dark in [false, true] {
                    let p = material::of(source, style, dark);
                    let found = material::contrast(written(p), p.surface_container_high);
                    assert!(found >= 4.5, "{name}, {style:?}, dark: {dark}: {found}");
                    if written(p) != p.primary {
                        assert!((written(p).h - p.primary.h).abs() < 0.06, "{name}, {style:?}: another colour");
                        shaded.push((style, dark));
                    }
                }
            }
        }
        assert!(!shaded.is_empty() && shaded.iter().all(|it| *it == (Faithful, true)), "{shaded:?}");
    }

    fn empty(cx: &mut TestAppContext) -> Trial<'_, Empty> {
        trial::page(cx, |_, _| Empty)
    }

    fn say(t: &mut Trial<Empty>, note: Note) {
        t.cx.update(|window, cx| show(note, window, cx));
        t.cx.run_until_parked();
    }

    fn after(t: &mut Trial<Empty>, ms: u64) {
        t.cx.executor().advance_clock(Duration::from_millis(ms));
        t.cx.run_until_parked();
        // (The next picture, as a screen asks for it.)
        t.cx.update(|window, cx| window.render_frame(cx));
    }

    fn read(t: &mut Trial<Empty>) -> Vec<SharedString> {
        t.cx.update(|window, cx| shown(window, cx))
    }

    fn place(t: &mut Trial<Empty>, id: usize) -> Bounds<Pixels> {
        t.cx.update(|window, _| window.find(("note", id)).bounds())
    }

    /// Not across the edge of the page, and no wider than its text.
    #[gpui_kit::test]
    fn a_message_stands_inside_the_page(cx: &mut TestAppContext) {
        let mut t = empty(cx);
        say(&mut t, Note::info("Copied"));
        after(&mut t, 300);
        let short = place(&mut t, 0);
        assert_eq!((short.top(), short.right()), (px(52. + 16.), px(1280. - 12. - 16.)));
        assert!(short.size.width < px(200.), "{short:?}");
        say(&mut t, Note::error("The server did not say what was wrong with it. ".repeat(6)));
        after(&mut t, 300);
        let long = place(&mut t, 1);
        assert_eq!((long.size.width, long.right(), long.top()), (px(420.), px(1280. - 12. - 16.), px(68.)));
        assert!(long.size.height > px(100.), "{long:?}");
        // The older one stands under it, as it was.
        assert_eq!((place(&mut t, 0).top(), place(&mut t, 0).size), (long.bottom() + px(8.), short.size));
    }

    /// It comes from a short way off, and the others make room on the way, not with a jump.
    #[gpui_kit::test]
    fn they_make_room_smoothly(cx: &mut TestAppContext) {
        let mut t = empty(cx);
        say(&mut t, Note::info("One"));
        let start = place(&mut t, 0).top();
        assert!(start >= px(68. - 12.) && start < px(60.), "{start:?}");
        after(&mut t, 250);
        say(&mut t, Note::info("Two"));
        assert!(place(&mut t, 0).top() < px(72.));
        after(&mut t, 50);
        let (between, end) = (place(&mut t, 0).top(), px(68. + 48. + 8.));
        assert!(between > px(72.) && between < end, "{between:?}");
        after(&mut t, 200);
        assert_eq!(place(&mut t, 0).top(), end);
        // The first one goes: the other stays. Then the second: nothing is left.
        t.cx.update(|window, cx| window.within(("note", 1usize)).click("close-note", cx));
        after(&mut t, 50);
        assert!(place(&mut t, 0).top() < end);
        assert_eq!(read(&mut t), ["One"]);
        after(&mut t, 300);
        assert!(t.cx.update(|window, _| window.try_find(("note", 1usize)).is_none()));
        assert_eq!(place(&mut t, 0).top(), px(68.));
    }

    /// Whoever does not see them hears them.
    #[gpui_kit::test]
    fn they_are_there_for_a_screen_reader(cx: &mut TestAppContext) {
        let mut t = empty(cx);
        say(&mut t, Note::success("Copied"));
        say(&mut t, Note::error("Not saved").button("again", "Retry", |_, _| {}));
        t.cx.update(|window, _| {
            let (copied, failed) = (window.find(("note", 0usize)), window.find(("note", 1usize)));
            assert_eq!((copied.role(), copied.label()), (Some(Role::Status), Some("Copied")));
            assert_eq!((failed.role(), failed.label()), (Some(Role::Alert), Some("Not saved")));
            assert_eq!(trial::nameless(window), Vec::<String>::new());
        });
    }

    #[gpui_kit::test]
    fn the_same_words_are_one_message(cx: &mut TestAppContext) {
        let mut t = empty(cx);
        say(&mut t, Note::info("Copied"));
        after(&mut t, 4000);
        say(&mut t, Note::info("Copied"));
        assert_eq!(read(&mut t), ["Copied"]);
        // Its time begins anew.
        after(&mut t, 4000);
        assert_eq!(read(&mut t), ["Copied"]);
        after(&mut t, 1100);
        assert!(read(&mut t).is_empty());
        // One of its kind: the newer words.
        say(&mut t, Note::info("Watched").key("marks"));
        say(&mut t, Note::info("Not watched").key("marks"));
        assert_eq!(read(&mut t), ["Not watched"]);
        t.cx.update(|window, cx| close("marks", window, cx));
        assert!(read(&mut t).is_empty());
    }

    #[gpui_kit::test]
    fn three_at_most_and_a_question_stays(cx: &mut TestAppContext) {
        let mut t = empty(cx);
        say(&mut t, Note::error("Not saved").button("again", "Retry", |_, _| {}));
        for text in ["One", "Two", "Three"] {
            say(&mut t, Note::info(text));
        }
        assert_eq!(read(&mut t), ["Three", "Two", "Not saved"]);
        after(&mut t, 20_000);
        assert_eq!(read(&mut t), ["Not saved"]);
    }

    /// What goes by itself is to be read before that, whatever waits for an answer beside it.
    #[gpui_kit::test]
    fn a_message_shows_beside_three_questions(cx: &mut TestAppContext) {
        let mut t = empty(cx);
        for n in 1..=3 {
            say(&mut t, Note::info(format!("Question {n}")).button("yes", "Yes", |_, _| ()));
        }
        say(&mut t, Note::error("It broke"));
        assert_eq!(read(&mut t), ["It broke", "Question 3", "Question 2", "Question 1"]);
        say(&mut t, Note::error("It broke again"));
        assert_eq!(read(&mut t), ["It broke again", "Question 3", "Question 2", "Question 1"]);
        after(&mut t, 11_000);
        assert_eq!(read(&mut t), ["Question 3", "Question 2", "Question 1"]);
    }

    /// Whoever reads is not hurried, and a pointer that is gone holds nothing.
    #[gpui_kit::test]
    fn it_stays_under_the_pointer(cx: &mut TestAppContext) {
        let mut t = empty(cx);
        say(&mut t, Note::info("One"));
        after(&mut t, 300);
        let middle = place(&mut t, 0).center();
        t.cx.simulate_mouse_move(middle, None::<MouseButton>, Default::default());
        after(&mut t, 20_000);
        assert_eq!(read(&mut t), ["One"]);
        t.cx.simulate_mouse_move(point(px(10.), px(700.)), None::<MouseButton>, Default::default());
        after(&mut t, 1000);
        assert_eq!(read(&mut t), ["One"]);
        after(&mut t, 4000);
        assert!(read(&mut t).is_empty());

        say(&mut t, Note::info("Two"));
        say(&mut t, Note::info("Three"));
        after(&mut t, 300);
        t.cx.update(|window, cx| window.within(("note", 2usize)).click("close-note", cx));
        t.cx.simulate_mouse_move(point(px(10.), px(700.)), None::<MouseButton>, Default::default());
        after(&mut t, 6000);
        assert!(read(&mut t).is_empty());
    }

    /// A pointer that rests where a message comes is not somebody who reads it.
    #[gpui_kit::test]
    fn a_pointer_at_rest_holds_nothing(cx: &mut TestAppContext) {
        let mut t = empty(cx);
        t.cx.simulate_mouse_move(point(px(1280. - 12. - 16. - 40.), px(90.)), None::<MouseButton>, Default::default());
        say(&mut t, Note::info("One"));
        after(&mut t, 300);
        assert!(place(&mut t, 0).contains(&point(px(1280. - 12. - 16. - 40.), px(90.))));
        after(&mut t, 6000);
        assert!(read(&mut t).is_empty());
    }

    #[gpui_kit::test]
    fn a_button_closes_it_once(cx: &mut TestAppContext) {
        let mut t = empty(cx);
        let pressed = Rc::new(Cell::new(0));
        let count = pressed.clone();
        say(&mut t, Note::info("Moved").button("undo", "Undo", move |_, _| count.set(count.get() + 1)));
        after(&mut t, 300);
        t.cx.update(|window, cx| window.click("undo", cx));
        t.cx.update(|window, cx| window.click("undo", cx));
        t.cx.run_until_parked();
        assert_eq!((pressed.get(), read(&mut t).len()), (1, 0));
    }

    /// With larger controls they are larger too, and all of their words are there.
    #[gpui_kit::test]
    fn they_grow_over_a_video(cx: &mut TestAppContext) {
        let mut t = empty(cx);
        let over = |t: &mut Trial<Empty>, times| t.cx.update(|window, cx| stand(Stand::Video { side: 24., bottom: 24., times }, window, cx));
        over(&mut t, 1.);
        say(&mut t, Note::info("Blue Horizon.srt was added").button("b", "Undo", |_, _| {}));
        after(&mut t, 1000);
        let usual = place(&mut t, 0);
        over(&mut t, 1.5);
        after(&mut t, 1000);
        let large = place(&mut t, 0);
        assert_eq!((usual.size.height, large.size.height, large.left(), large.bottom()), (px(48.), px(72.), usual.left(), usual.bottom()));
        assert!((large.size.width / usual.size.width - 1.5).abs() < 0.07, "{usual:?} {large:?}");
    }

    /// Over a video they stand at the lower left, the newest next to the edge, and only move up.
    #[gpui_kit::test]
    fn over_a_video_they_stand_below(cx: &mut TestAppContext) {
        let mut t = empty(cx);
        let over = |t: &mut Trial<Empty>, bottom| t.cx.update(|window, cx| stand(Stand::Video { side: 24., bottom, times: 1. }, window, cx));
        over(&mut t, 100.);
        say(&mut t, Note::info("One"));
        say(&mut t, Note::info("Two"));
        after(&mut t, 300);
        let (one, two) = (place(&mut t, 0), place(&mut t, 1));
        assert_eq!((two.left(), two.bottom(), one.bottom()), (px(24.), px(700.), two.top() - px(8.)));
        over(&mut t, 24.);
        after(&mut t, 300);
        assert_eq!(place(&mut t, 1), two);
        over(&mut t, 200.);
        after(&mut t, 300);
        assert_eq!(place(&mut t, 1).bottom(), px(600.));
        // The video is gone: they are in the other corner at once.
        t.cx.update(|window, cx| stand(Stand::Page, window, cx));
        t.cx.update(|window, cx| window.render_frame(cx));
        assert_eq!(place(&mut t, 1).top(), px(68.));
    }
}
