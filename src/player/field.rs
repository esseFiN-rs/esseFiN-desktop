//! A text field over the video. While it has the keys they are not the player's.

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{Sizable as _, Size, Theme};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::controls::Controls;
use super::style::Style;

pub(super) struct Field {
    state: Entity<InputState>,
    /// The text it was given last.
    given: SharedString,
    /// The caret and the selection of the pages' fields. The toolkit has one colour for all.
    before: (Hsla, Hsla),
    _heard: Subscription,
}

impl Field {
    pub fn new(
        text: SharedString,
        hint: SharedString,
        st: Style,
        heard: impl Fn(&mut Controls, &InputEvent, &mut Window, &mut Context<Controls>) + 'static,
        window: &mut Window,
        cx: &mut Context<Controls>,
    ) -> Self {
        let state = cx.new(|cx| InputState::new(window, cx).default_value(text.clone()).placeholder(hint));
        let _heard = cx.subscribe_in(&state, window, move |this, _, event, window, cx| heard(this, event, window, cx));
        let theme = Theme::global_mut(cx);
        let before = (theme.caret, theme.selection);
        (theme.caret, theme.selection) = (st.accent, st.accent.opacity(0.3));
        Self { state, given: text, before, _heard }
    }

    /// It is gone.
    pub fn end(self, cx: &mut App) {
        let theme = Theme::global_mut(cx);
        (theme.caret, theme.selection) = self.before;
    }

    pub fn text(&self, cx: &App) -> SharedString {
        self.state.read(cx).value()
    }

    pub fn has_keys(&self, window: &Window, cx: &App) -> bool {
        self.state.focus_handle(cx).is_focused(window)
    }

    pub fn take_keys(&self, window: &mut Window, cx: &mut App) {
        self.state.update(cx, |state, cx| state.focus(window, cx));
    }

    /// Something else holds now. What somebody types stays as long as nothing changed.
    pub fn give(&mut self, text: &SharedString, window: &mut Window, cx: &mut App) {
        if self.given != *text {
            self.given = text.clone();
            self.back(window, cx);
        }
    }

    /// What holds, in place of what was typed.
    pub fn back(&self, window: &mut Window, cx: &mut App) {
        let text = self.given.clone();
        self.state.update(cx, |state, cx| state.set_value(text, window, cx));
    }

    /// `high`: how high it is.
    pub fn draw(&self, id: &'static str, name: SharedString, high: f32, st: Style, window: &Window, cx: &App) -> Stateful<Div> {
        let lit = self.has_keys(window, cx);
        let input = Input::new(&self.state).appearance(false).with_size(Size::Size(px(high))).text_color(st.text).text_size(px(15.));
        div()
            .id(id)
            .h(px(high))
            .flex()
            .items_center()
            .rounded(px(st.row_corner))
            .border_1()
            .border_color(if lit { st.accent } else { st.line })
            .bg(st.spot)
            .overflow_hidden()
            .child(div().flex_1().min_w_0().child(input.aria_label(name)))
    }
}

impl Controls {
    /// Somebody types: what they type is no key of the player's.
    pub fn types(&self, window: &Window, cx: &App) -> bool {
        self.fields().any(|field| field.has_keys(window, cx))
    }

    pub(super) fn fields(&self) -> impl Iterator<Item = &Field> {
        self.shift.iter()
    }
}
