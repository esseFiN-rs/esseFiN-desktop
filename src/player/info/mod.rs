//! Playback info: a small card at the left that says how the playback is doing, or a large panel at
//! the right with everything there is to know (PLY-308 to 389). What it says comes from the engine.

mod card;
mod graph;
mod panel;
mod parts;
mod room;
mod sections;
#[cfg(test)]
mod tests;

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

use essefin_engine::video::player::info::{InfoState, Remedy, Tab};
use gpui_kit::component::{ActiveTheme as _, InteractiveElementExt as _};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::controls::TEXT;
use super::scroll_bar::Scroll;
use super::style::Style;
use crate::words::tr;
use panel::tab_id;
pub(super) use room::{Place, Room, Wish, scale};

/// The name of a button comes up after the pointer has rested this long.
const TIP: Duration = Duration::from_millis(500);

/// What is asked of it.
#[derive(Clone, Debug, PartialEq)]
pub enum Press {
    Close,
    /// Small or large.
    Size,
    Copy,
    Select(Tab),
    /// The tab before (-1) or after (1).
    Step(i32),
    /// The large one at this tab.
    Open(Tab),
    /// A section opens or closes.
    Fold(&'static str),
    Pin,
    MakeRoom,
    /// The whole list of what happened.
    All,
    Remedy(Remedy),
}

pub struct Info {
    pub(super) state: InfoState,
    style: Style,
    /// Where the controls have put it, how large they are, and how large it is itself.
    place: Place,
    s: f32,
    k: f32,
    mono: SharedString,
    /// How high it was drawn last.
    pub(super) high: Rc<Cell<f32>>,
    /// Where the small card and each tab were scrolled to.
    small: Scroll,
    tabs: [Scroll; Tab::ALL.len()],
    handles: RefCell<HashMap<SharedString, FocusHandle>>,
    /// Those of them that are there now.
    drawn: RefCell<HashSet<SharedString>>,
    /// The tab that is open is to have the keys.
    to_tab: bool,
    /// The button the pointer is on, and whether its name shows.
    over: Option<&'static str>,
    tip: bool,
    _resting: Task<()>,
}

impl EventEmitter<Press> for Info {}

impl Info {
    pub fn new(style: Style, cx: &mut Context<Self>) -> Self {
        Self {
            state: InfoState::default(),
            style,
            place: Place::default(),
            s: 1.,
            k: 1.,
            mono: cx.theme().mono_font_family.clone(),
            high: Rc::default(),
            small: Scroll::default(),
            tabs: Default::default(),
            handles: RefCell::default(),
            drawn: RefCell::default(),
            to_tab: false,
            over: None,
            tip: false,
            _resting: Task::ready(()),
        }
    }

    pub(super) fn show(&mut self, state: InfoState, cx: &mut Context<Self>) {
        if self.state == state {
            return;
        }
        if !state.open {
            self.begin();
            (self.over, self.tip, self._resting) = (None, false, Task::ready(()));
        }
        self.state = state;
        cx.notify();
    }

    pub(super) fn dress(&mut self, style: Style, cx: &mut Context<Self>) {
        self.style = style;
        cx.notify();
    }

    pub(super) fn put(&mut self, place: Place, s: f32, cx: &mut Context<Self>) {
        if (self.place, self.s) != (place, s) {
            (self.place, self.s, self.k) = (place, s, scale(s));
            cx.notify();
        }
    }

    /// Another video: every tab is at its top.
    pub fn begin(&mut self) {
        (self.small, self.tabs) = Default::default();
    }

    /// The keys go to the tab that is open.
    pub fn focus_tab(&mut self) {
        self.to_tab = true;
    }

    fn handle(&self, id: &SharedString, cx: &App) -> FocusHandle {
        self.drawn.borrow_mut().insert(id.clone());
        self.handles.borrow_mut().entry(id.clone()).or_insert_with(|| cx.focus_handle().tab_index(0).tab_stop(true)).clone()
    }

    /// Something in it has the keys.
    pub fn has_keys(&self, window: &Window) -> bool {
        self.handles.borrow().values().any(|handle| handle.is_focused(window))
    }

    fn scroll(&self) -> &Scroll {
        if self.place.large { &self.tabs[Tab::ALL.iter().position(|tab| *tab == self.state.tab).unwrap_or_default()] } else { &self.small }
    }

    /// A tab has the keys.
    fn on_tabs(&self, window: &Window) -> bool {
        let handles = self.handles.borrow();
        (0..Tab::ALL.len()).any(|n| handles.get(&tab_id(n)).is_some_and(|handle| handle.is_focused(window)))
    }

    /// The keys go along when another tab opens.
    fn follow_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.place.large || !std::mem::take(&mut self.to_tab) && !self.on_tabs(window) {
            return;
        }
        if let Some(n) = self.state.tabs.iter().position(|(tab, _)| *tab == self.state.tab) {
            let handle = self.handle(&tab_id(n), cx);
            if !handle.is_focused(window) {
                window.focus(&handle, cx);
            }
        }
    }

    /// What had the keys is not there any more: the tab has them, or what makes the card large.
    fn find_keys(&self, window: &mut Window, cx: &mut Context<Self>) {
        let gone = |(id, handle): (&SharedString, &FocusHandle)| handle.is_focused(window) && !self.drawn.borrow().contains(id);
        if self.handles.borrow().iter().any(gone) {
            let tab = self.state.tabs.iter().position(|(tab, _)| *tab == self.state.tab).unwrap_or_default();
            let next = self.handle(&if self.place.large { tab_id(tab) } else { "info-size".into() }, cx);
            window.focus(&next, cx);
        }
    }

    fn key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if e.keystroke.modifiers.modified() {
            return;
        }
        let key = e.keystroke.key.as_str();
        let its = matches!(key, "enter" | "space") || self.on_tabs(window) && self.tab_key(key, cx);
        if its {
            cx.stop_propagation();
        }
    }
}

impl Render for Info {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.state.open {
            return div().into_any_element();
        }
        self.follow_tab(window, cx);
        self.drawn.borrow_mut().clear();
        let (st, place) = (self.style, self.place);
        let (head, body) = if place.large {
            (self.panel_head(window, cx).into_any_element(), self.page(window, cx).into_any_element())
        } else {
            (self.card_head(cx).into_any_element(), self.card_body(cx).into_any_element())
        };
        self.find_keys(window, cx);
        let scroll = self.scroll();
        // (Each has its own place in the memory of the toolkit.)
        let id = if place.large { SharedString::from(format!("info-{:?}", self.state.tab)) } else { "info-card".into() };
        let body = div()
            .relative()
            .flex()
            .flex_col()
            .min_h_0()
            .when(place.large, |d| d.flex_1())
            .child(div().id(id).flex().flex_col().min_h_0().when(place.large, |d| d.flex_1()).overflow_y_scroll().lock_scroll_axis().track_scroll(&scroll.at).child(body))
            .child(scroll.bar(st).absolute().top_0().bottom_0().right(px(1.)));
        let high = self.high.clone();
        div()
            .id("info")
            .test_support()
            .role(Role::Group)
            .aria_label(tr("PlaybackData"))
            .relative()
            .w(px(place.width))
            .map(|d| if place.large { d.h(px(place.height)) } else { d.min_h(px(120.)).max_h(px(place.height)) })
            // The head is drawn last: the names of its buttons hang over the rest.
            .flex()
            .flex_col_reverse()
            .justify_end()
            .rounded(px(st.corner))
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
            .on_key_down(cx.listener(Self::key))
            .child(body)
            .child(head)
            .child(canvas(move |bounds, _, _| high.set(f32::from(bounds.size.height)), |_, _, _, _| ()).absolute().size_full())
            .into_any_element()
    }
}
