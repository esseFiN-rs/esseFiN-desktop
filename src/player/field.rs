//! A text field over the video. While it has the keys they are not the player's.

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{Sizable as _, Size, Theme};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::controls::Controls;
use super::style::Style;

/// The caret and the selection of the pages' fields, and how many fields have borrowed them. The
/// toolkit has one colour for all.
struct Lent {
    before: (Hsla, Hsla),
    fields: usize,
}

impl Global for Lent {}

pub(super) struct Field {
    state: Entity<InputState>,
    /// The text it was given last.
    given: SharedString,
    _heard: Subscription,
}

impl Field {
    pub fn new<V: 'static>(
        text: SharedString,
        hint: SharedString,
        st: Style,
        heard: impl Fn(&mut V, &InputEvent, &mut Window, &mut Context<V>) + 'static,
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> Self {
        let state = cx.new(|cx| InputState::new(window, cx).default_value(text.clone()).placeholder(hint));
        let _heard = cx.subscribe_in(&state, window, move |this, _, event, window, cx| heard(this, event, window, cx));
        borrow(st, cx);
        App::observe_release(cx, &state, |_, cx| give_back(cx)).detach();
        Self { state, given: text, _heard }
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

    /// `high`: how high it is, and its letters. `sign`: what stands before them. `lit`: it
    /// has the keys.
    pub fn draw(&self, id: &'static str, name: SharedString, high: (f32, f32), sign: Option<AnyElement>, st: Style, lit: bool) -> Stateful<Div> {
        let (high, letters) = high;
        let input = Input::new(&self.state).appearance(false).with_size(Size::Size(px(high))).text_color(st.text).text_size(px(letters));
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
            .children(sign)
            .child(div().flex_1().min_w_0().child(input.aria_label(name)))
    }
}

fn borrow(st: Style, cx: &mut App) {
    if let Some(lent) = cx.try_global::<Lent>() {
        let (before, fields) = (lent.before, lent.fields + 1);
        cx.set_global(Lent { before, fields });
    } else {
        let theme = Theme::global(cx);
        cx.set_global(Lent { before: (theme.caret, theme.selection), fields: 1 });
    }
    let theme = Theme::global_mut(cx);
    (theme.caret, theme.selection) = (st.accent, st.accent.opacity(0.3));
}

fn give_back(cx: &mut App) {
    let Lent { before, fields } = cx.remove_global::<Lent>();
    if fields > 1 {
        cx.set_global(Lent { before, fields: fields - 1 });
    } else {
        let theme = Theme::global_mut(cx);
        (theme.caret, theme.selection) = before;
    }
}

impl Controls {
    /// Somebody types: what they type is no key of the player's.
    pub fn types(&self, window: &Window, cx: &App) -> bool {
        self.shift.as_ref().is_some_and(|field| field.has_keys(window, cx)) || self.finder.read(cx).types(window, cx)
    }

    /// Nobody sees them any more, and no frame tells them.
    pub fn put_away(&mut self, cx: &mut Context<Self>) {
        self.shift = None;
        self.finder.update(cx, |finder, _| finder.put_away());
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;
    use gpui_kit::component::ActiveTheme as _;

    use super::super::osd::{Osd, Shift};
    use super::super::seen::{Seen, open, osd};
    use super::super::style::Style;
    use essefin_engine::video::player::{FinderState, FinderView};

    /// The toolkit has one colour for the caret of all fields: those of the pages get theirs back.
    #[gpui_kit::test]
    fn the_pages_get_their_colours_back(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 1280., 720.);
        let caret = |s: &mut Seen| {
            s.after(0);
            s.t.cx.update(|_, cx| cx.theme().caret)
        };
        let before = caret(&mut s);
        let its = Style::minimal().accent;
        assert_ne!(before, its);
        let shift = || Osd { shift: Some(Shift { text: "0 s".into(), limit: 30., ..Default::default() }), ..osd() };
        let finder = |open| FinderState { open, view: FinderView::Language, filter: open.then(String::new), ..Default::default() };
        s.show(shift());
        assert_eq!(caret(&mut s), its);
        // Two at once: the last one that goes gives them back.
        s.tell(|c, cx| c.show_finder(finder(true), cx));
        assert_eq!(caret(&mut s), its);
        s.show(osd());
        assert_eq!(caret(&mut s), its);
        s.tell(|c, cx| c.show_finder(finder(false), cx));
        assert_eq!(caret(&mut s), before);
    }
}
