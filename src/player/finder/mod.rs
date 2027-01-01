//! "Find subtitles": what the server knows, and the files that were added here (PLY-194 to 205).
//! Beside what plays it is a drawer. A details page can show the same view in a dialog. What it
//! says comes from the engine.

mod keys;
mod parts;
#[cfg(test)]
mod tests;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use essefin_engine::video::player::{FinderMark, FinderState, Player};
use gpui_kit::component::InteractiveElementExt as _;
use gpui_kit::component::input::{InputEvent, MoveDown, MoveUp};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::controls::{Controls, TEXT};
use super::field::Field;
use super::fit::Fit;
use super::menu::Row;
use super::repeats::Repeats;
use super::scroll_bar::Scroll;
use super::style::Style;
use crate::words::tr;
use keys::Spot;

/// Under this width it is a sheet at the foot of the window.
const NARROW: f32 = 700.;

/// What is asked of it.
#[derive(Clone, Debug, PartialEq)]
pub enum Press {
    Close,
    /// A level up, or it closes.
    Back,
    /// A row, or a row of its menu.
    Choose(String),
    /// The menu of this row.
    More(String),
    Filter(String),
    Retry,
    Answer(bool),
}

/// Where it stands beside what plays.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    pub sheet: bool,
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

impl Place {
    pub fn new(fit: &Fit) -> Self {
        let Fit { width, height, s, .. } = *fit;
        if width < NARROW {
            let high = height * 0.6;
            return Self { sheet: true, left: 0., top: height - high, width, height: high };
        }
        let (own, top) = (((width * 0.3).clamp(340., 440.) * s).min(width), 64. * s);
        Self { sheet: false, left: width - own - fit.margin(), top, width: own, height: (fit.controls_top() - 8. - top).max(200.) }
    }
}

/// The menu of a row.
struct More {
    id: String,
    rows: Vec<Row>,
    lit: usize,
}

pub struct Finding {
    pub(super) state: FinderState,
    style: Style,
    size: (f32, f32),
    /// How round its corners are at the top and at the foot.
    round: (f32, f32),
    /// How large its texts and rows are.
    k: f32,
    focus: FocusHandle,
    filter: Option<Field>,
    /// What the engine has not said back yet of what was typed, and what it said last.
    typed: Vec<String>,
    heard: String,
    /// Where the arrow keys are, and in which row.
    spot: Spot,
    row: Option<usize>,
    on_more: bool,
    /// Somebody walks with the keys.
    keys: bool,
    more: Option<More>,
    /// "Yes" is meant, and not "No".
    yes: bool,
    repeats: Repeats,
    scroll: Scroll,
    /// Where it is, and the rows that have a menu.
    all: Rc<Cell<Bounds<Pixels>>>,
    rows: Rc<RefCell<HashMap<String, Bounds<Pixels>>>>,
}

impl EventEmitter<Press> for Finding {}

/// Tells the engine what was pressed.
pub fn pass(view: &Entity<Finding>, player: &Player, press: &Press, cx: &mut App) {
    let own = player.finder();
    match press.clone() {
        Press::Close => own.close(),
        Press::Back => own.back(),
        Press::Choose(id) => own.choose(id),
        Press::Filter(text) => own.set_filter(text),
        Press::Retry => own.retry(),
        Press::Answer(yes) => own.answer(yes),
        Press::More(id) => {
            let view = view.downgrade();
            cx.spawn(async move |cx| {
                let rows = own.more(id.clone()).await.into_iter().map(super::page::row).collect();
                _ = view.update(cx, |view, cx| view.show_more(id, rows, cx));
            })
            .detach();
        }
    }
}

impl Finding {
    pub fn new(style: Style, cx: &mut Context<Self>) -> Self {
        Self {
            state: FinderState::default(),
            style,
            size: (0., 0.),
            round: (0., 0.),
            k: 1.,
            focus: cx.focus_handle().tab_index(0).tab_stop(true),
            filter: None,
            typed: Vec::new(),
            heard: String::new(),
            spot: Spot::Rows,
            row: None,
            on_more: false,
            keys: false,
            more: None,
            yes: true,
            repeats: Repeats::of(cx),
            scroll: Scroll::default(),
            all: Rc::default(),
            rows: Rc::default(),
        }
    }

    pub fn open(&self) -> bool {
        self.state.open
    }

    pub fn show(&mut self, state: FinderState, cx: &mut Context<Self>) {
        if self.state == state {
            return;
        }
        if !self.state.open {
            self.keys = false;
        }
        if self.state.view != state.view || self.state.open != state.open {
            // Another list, from the top.
            self.begin();
        }
        if self.state.question != state.question {
            self.yes = true;
        }
        self.state = state;
        let there = |more: &More| self.state.rows.iter().any(|row| row.more && row.id == more.id);
        if self.state.question.is_some() || !self.more.as_ref().is_some_and(there) {
            self.more = None;
        }
        cx.notify();
    }

    fn begin(&mut self) {
        self.row = self.keys.then_some(0);
        (self.spot, self.on_more, self.more) = (Spot::Rows, false, None);
        (self.filter, self.typed, self.heard) = Default::default();
        self.scroll = Scroll::default();
        self.rows.borrow_mut().clear();
    }

    /// The menu of this row, if that is still there.
    pub fn show_more(&mut self, id: String, rows: Vec<Row>, cx: &mut Context<Self>) {
        let there = self.state.open && self.state.rows.iter().any(|row| row.more && row.id == id);
        self.more = (there && !rows.is_empty()).then_some(More { id, rows, lit: 0 });
        cx.notify();
    }

    pub fn dress(&mut self, style: Style, cx: &mut Context<Self>) {
        self.style = style;
        cx.notify();
    }

    /// Nobody sees it any more.
    pub(super) fn put_away(&mut self) {
        (self.filter, self.typed) = Default::default();
    }

    /// `k`: how large its texts are. `round`: its corners at the top, and at the foot.
    pub fn put(&mut self, size: (f32, f32), round: (f32, f32), k: f32, cx: &mut Context<Self>) {
        if (self.size, self.round, self.k) != (size, round, k) {
            (self.size, self.round, self.k) = (size, round, k);
            cx.notify();
        }
    }

    /// Before each frame: its field comes and goes with the list it is for.
    fn follow_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(filter) = self.state.filter.clone() else {
            if self.filter.take().is_some_and(|field| field.has_keys(window, cx)) {
                window.focus(&self.focus, cx);
            }
            return;
        };
        if let Some(field) = &mut self.filter {
            // What it says of the letters before the last one comes late.
            if let Some(at) = self.typed.iter().position(|typed| *typed == filter) {
                self.typed.drain(..=at);
            } else if filter != self.heard {
                field.give(&SharedString::from(filter.clone()), window, cx);
            }
        } else {
            self.filter = Some(Field::new(filter.clone().into(), tr("Search"), self.style, Self::filter_typed, window, cx));
        }
        self.heard = filter;
    }

    fn filter_typed(&mut self, event: &InputEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            InputEvent::Change => {
                let Some(text) = self.filter.as_ref().map(|field| field.text(cx).to_string()) else { return };
                if self.typed.last().unwrap_or(&self.heard) != &text {
                    self.typed.push(text.clone());
                    self.row = None;
                    cx.emit(Press::Filter(text));
                }
            }
            InputEvent::PressEnter { .. } => {
                (self.keys, self.spot) = (true, Spot::Field);
                self.step(1, window, cx);
            }
            _ => {}
        }
        cx.notify();
    }
}

impl Focusable for Finding {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Finding {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.state.open {
            return div().into_any_element();
        }
        self.follow_filter(window, cx);
        let still = cx.reduce_motion();
        if !still && (self.state.saving || self.state.rows.iter().any(|row| row.state == FinderMark::Busy)) {
            window.request_animation_frame();
        }
        let (st, (width, height), (top, foot)) = (self.style, self.size, self.round);
        let rows: Vec<_> = (0..self.state.rows.len()).map(|n| self.row(n, window, cx)).collect();
        // (Each list has its own place in the memory of the toolkit.)
        let id = SharedString::from(format!("finder-{:?}", self.state.view));
        let list = div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(div().id(id).size_full().flex().flex_col().overflow_y_scroll().lock_scroll_axis().track_scroll(&self.scroll.at).children(rows))
            .child(self.scroll.bar(st).absolute().top_0().bottom_0().right(px(-9.)));
        let all = self.all.clone();
        div()
            .id("finder")
            .test_support()
            .role(Role::Group)
            .aria_label(self.state.heading.clone())
            .track_focus(&self.focus)
            .relative()
            .w(px(width))
            .h(px(height))
            .flex()
            .flex_col()
            .gap(px(8.))
            .p(px(9.))
            .rounded_t(px(top))
            .rounded_b(px(foot))
            .border_1()
            .border_color(st.line)
            .bg(st.panel)
            .shadow(vec![BoxShadow { color: black().opacity(0.4), offset: point(px(0.), px(12.)), blur_radius: px(32.), spread_radius: px(0.), inset: false }])
            .text_color(st.text)
            .line_height(relative(TEXT))
            // Neither the video nor the volume hears of what is done on it.
            .occlude()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .on_click(|_, _, cx| cx.stop_propagation())
            // (The field would take these two before anybody else hears of them.)
            .capture_action(cx.listener(|this, _: &MoveUp, window, cx| this.leave_field(-1, window, cx)))
            .capture_action(cx.listener(|this, _: &MoveDown, window, cx| this.leave_field(1, window, cx)))
            .on_key_down(cx.listener(Self::key))
            // (Before the click that Enter makes of it, which ends here.)
            .capture_key_up(cx.listener(|this, e: &KeyUpEvent, _, cx| this.repeats.release(e, cx.background_executor().now())))
            .child(canvas(move |bounds, _, _| all.set(bounds), |_, _, _, _| ()).absolute().top_0().left_0().size_full())
            .child(self.head(window, cx))
            .children(self.item_line())
            .children(self.tabs())
            .children(self.search(window, cx))
            .children(self.message(window, cx))
            .child(list)
            .children(self.more_menu(cx))
            .children(self.question(window, cx))
            .into_any_element()
    }
}

impl Controls {
    /// What the finder says.
    pub fn show_finder(&mut self, state: FinderState, cx: &mut Context<Self>) {
        self.finder.update(cx, |finder, cx| finder.show(state, cx));
        cx.notify();
    }

    pub fn finder_view(&self) -> Entity<Finding> {
        self.finder.clone()
    }

    /// Before each frame: it has the keys as soon as it is there, and gives them back.
    pub(super) fn follow_finder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.finder.read(cx).open();
        if open && self.finder_from.is_none() {
            self.finder_from = Some(window.focused(cx));
            let focus = self.finder.focus_handle(cx);
            window.focus(&focus, cx);
        } else if !open && let Some(before) = self.finder_from.take() {
            let had = self.finder.read(cx).has_keys(window, cx) || window.focused(cx).is_none();
            if had {
                let before = before.filter(|handle| self.shown() && self.has_handle(handle));
                let to = before.unwrap_or_else(|| self.presence.focus.clone());
                window.focus(&to, cx);
            }
        }
    }

    /// Over the controls, under what is offered.
    pub(super) fn finder_layer(&self, fit: &Fit, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        if !self.finder.read(cx).open() {
            return None;
        }
        let place = Place::new(fit);
        let corner = self.style.corner;
        let round = match (place.sheet, self.style.material) {
            (false, _) => (corner, corner),
            (true, true) => (corner, 0.),
            (true, false) => (0., 0.),
        };
        self.finder.update(cx, |finder, cx| finder.put((place.width, place.height), round, fit.s, cx));
        Some(div().absolute().left(px(place.left)).top(px(place.top)).child(self.finder.clone()))
    }
}
