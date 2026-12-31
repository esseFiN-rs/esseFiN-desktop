//! The text fields and sliders of rows that come and go.

use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::slider::{SliderEvent, SliderState};
use gpui_kit::*;

use super::MpvPage;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum When {
    Typed,
    /// Left, or ended with Enter.
    Left,
    Enter,
}

type Heard<T> = Rc<dyn Fn(&mut MpvPage, T, When, &mut Window, &mut Context<MpvPage>)>;

/// What was told, until the engine says it back. That can come late, when more was typed.
#[derive(Default)]
struct Told(VecDeque<String>);

impl Told {
    fn add(&mut self, text: String) {
        self.0.push_back(text);
        // (What changes nothing is never said back.)
        if self.0.len() > 64 {
            self.0.pop_front();
        }
    }

    /// Nothing new: it comes from here.
    fn knows(&mut self, text: &str) -> bool {
        let Some(at) = self.0.iter().position(|told| told == text) else { return false };
        self.0.drain(..=at);
        true
    }
}

struct Field {
    state: Entity<InputState>,
    /// What the page has.
    given: String,
    told: Told,
    heard: Heard<String>,
    seen: u64,
    _events: Subscription,
}

struct Slide {
    state: Entity<SliderState>,
    given: String,
    told: Told,
    heard: Heard<f32>,
    seen: u64,
    _events: Subscription,
}

#[derive(Default)]
pub struct Kept {
    fields: HashMap<String, Field>,
    slides: HashMap<String, Slide>,
    turn: u64,
}

impl Kept {
    /// Before everything is drawn anew: what was not drawn the last time goes. One that has the
    /// keys stays, wherever its row is.
    pub fn next(&mut self, window: &Window, cx: &App) {
        let turn = self.turn;
        self.fields.retain(|_, f| f.seen >= turn || f.state.focus_handle(cx).is_focused(window));
        self.slides.retain(|_, s| s.seen >= turn);
        self.turn += 1;
    }

    pub fn forget(&mut self, start: &str) {
        self.fields.retain(|key, _| !key.starts_with(start));
    }

    pub fn state(&self, key: &str) -> Option<&Entity<InputState>> {
        self.fields.get(key).map(|f| &f.state)
    }

    pub fn text(&self, key: &str, cx: &App) -> Option<SharedString> {
        self.state(key).map(|s| s.read(cx).value())
    }

    /// Somebody types in one of them.
    pub fn have_keys(&self, window: &Window, cx: &App) -> bool {
        self.fields.values().any(|f| f.state.focus_handle(cx).is_focused(window))
    }
}

impl MpvPage {
    /// The field with this name, showing this. What somebody types there stays until something
    /// else holds.
    pub(super) fn field(
        &mut self,
        key: &str,
        value: &str,
        hint: impl Into<SharedString>,
        heard: impl Fn(&mut MpvPage, String, When, &mut Window, &mut Context<MpvPage>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        let turn = self.kept.turn;
        if let Some(f) = self.kept.fields.get_mut(key) {
            f.seen = turn;
            f.heard = Rc::new(heard);
            if f.given != value {
                f.given = value.to_owned();
                // (Only what is being typed can be ahead of what the page has.)
                let typing = f.state.focus_handle(cx).is_focused(window);
                if !(f.told.knows(value) && typing) && f.state.read(cx).value() != value {
                    f.state.update(cx, |state, cx| state.set_value(value.to_owned(), window, cx));
                }
            }
            return f.state.clone();
        }
        let state = cx.new(|cx| InputState::new(window, cx).default_value(value.to_owned()).placeholder(hint));
        let name = key.to_owned();
        let _events = cx.subscribe_in(&state, window, move |this, state, event: &InputEvent, window, cx| {
            let when = match event {
                InputEvent::Change => When::Typed,
                InputEvent::PressEnter { .. } => When::Enter,
                InputEvent::Blur => When::Left,
                _ => return,
            };
            let text = state.read(cx).value().to_string();
            let Some(f) = this.kept.fields.get_mut(&name) else { return };
            if when == When::Typed {
                f.told.add(text.clone());
            }
            let heard = f.heard.clone();
            heard(this, text, when, window, cx);
            cx.notify();
        });
        let field = Field { state: state.clone(), given: value.to_owned(), told: Told::default(), heard: Rc::new(heard), seen: turn, _events };
        self.kept.fields.insert(key.to_owned(), field);
        state
    }

    /// `value`: as it is written, and `at` where that is between `ends`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn slide(
        &mut self,
        key: &str,
        value: &str,
        at: f32,
        (least, most, step): (f32, f32, f32),
        write: fn(f32, f32) -> String,
        heard: impl Fn(&mut MpvPage, f32, When, &mut Window, &mut Context<MpvPage>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<SliderState> {
        let turn = self.kept.turn;
        if let Some(s) = self.kept.slides.get_mut(key) {
            s.seen = turn;
            s.heard = Rc::new(heard);
            if s.given != value {
                s.given = value.to_owned();
                if !s.told.knows(value) {
                    s.state.update(cx, |state, cx| state.set_value(at, window, cx));
                }
            }
            return s.state.clone();
        }
        let state = cx.new(|_| SliderState::new().min(least).max(most).step(step).default_value(at));
        let name = key.to_owned();
        let _events = cx.subscribe_in(&state, window, move |this, _, event: &SliderEvent, window, cx| {
            let (to, when) = match event {
                SliderEvent::Change(to) => (to.start(), When::Typed),
                SliderEvent::Release(to) => (to.start(), When::Left),
            };
            let Some(s) = this.kept.slides.get_mut(&name) else { return };
            s.told.add(write(to, step));
            let heard = s.heard.clone();
            heard(this, to, when, window, cx);
            cx.notify();
        });
        let slide = Slide { state: state.clone(), given: value.to_owned(), told: Told::default(), heard: Rc::new(heard), seen: turn, _events };
        self.kept.slides.insert(key.to_owned(), slide);
        state
    }
}

#[cfg(test)]
mod tests {
    use super::Told;

    #[test]
    fn what_was_typed_is_not_news() {
        let mut told = Told::default();
        for text in ["1", "12", "123"] {
            told.add(text.into());
        }
        // Late, and one of them was never said.
        assert!(told.knows("12") && !told.knows("1"));
        assert!(told.knows("123") && !told.knows("123"));
        assert!(!told.knows("7"));
    }
}
