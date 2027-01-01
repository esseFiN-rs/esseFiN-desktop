//! The keys of the finder: up and down go through all of it, from what closes it to the last row.

use gpui_kit::prelude::*;
use gpui_kit::*;

use super::{Finding, Press};

/// Page up and page down.
const PAGE: isize = 8;
const FAR: isize = isize::MAX / 2;

/// Where they can be, from top to bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Spot {
    Close,
    Field,
    /// The button of the message.
    Action,
    Rows,
}

const SPOTS: [Spot; 4] = [Spot::Close, Spot::Field, Spot::Action, Spot::Rows];

impl Finding {
    /// It has the keys.
    pub fn has_keys(&self, window: &Window, cx: &App) -> bool {
        self.focus.is_focused(window) || self.types(window, cx)
    }

    pub fn types(&self, window: &Window, cx: &App) -> bool {
        self.filter.as_ref().is_some_and(|field| field.has_keys(window, cx))
    }

    /// The keys are here, and somebody uses them.
    pub(super) fn at(&self, spot: Spot, window: &Window) -> bool {
        self.keys && self.spot == spot && self.focus.is_focused(window) && self.more.is_none() && self.state.question.is_none()
    }

    fn there(&self, spot: Spot) -> bool {
        match spot {
            Spot::Close => true,
            Spot::Field => self.state.filter.is_some(),
            Spot::Action => self.state.message.is_some() && self.state.action.is_some(),
            Spot::Rows => !self.state.rows.is_empty(),
        }
    }

    /// The next one that is there.
    fn next(&self, from: Spot, down: bool) -> Option<Spot> {
        let there = |spot: &Spot| self.there(*spot);
        let at = SPOTS.iter().position(|spot| *spot == from).unwrap_or_default();
        if down { SPOTS[at + 1..].iter().copied().find(there) } else { SPOTS[..at].iter().rev().copied().find(there) }
    }

    /// `down`: from above, so that the first row is meant and not the last.
    fn go(&mut self, spot: Spot, down: bool, window: &mut Window, cx: &mut Context<Self>) {
        (self.keys, self.on_more, self.spot) = (true, false, spot);
        if spot == Spot::Rows {
            self.light(if down { 0 } else { self.state.rows.len().saturating_sub(1) });
        }
        match self.filter.as_ref().filter(|_| spot == Spot::Field) {
            Some(field) => field.take_keys(window, cx),
            None => window.focus(&self.focus, cx),
        }
        cx.notify();
    }

    fn light(&mut self, row: usize) {
        self.row = Some(row);
        self.scroll.at.scroll_to_item(row);
    }

    pub(super) fn step(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        let last = self.state.rows.len() as isize - 1;
        if !self.keys && by != FAR && self.there(self.spot) && (self.spot != Spot::Rows || self.row.is_none()) {
            // The first key shows where they are.
            return self.go(self.spot, true, window, cx);
        }
        self.keys = true;
        if self.spot == Spot::Rows && last >= 0 {
            let to = self.row.map_or(-1, |row| row as isize) + by;
            self.on_more = false;
            let leaves = by == 1 && to > last || by == -1 && to < 0;
            if !leaves {
                self.light(to.clamp(0, last) as usize);
            } else if let Some(spot) = self.next(Spot::Rows, by > 0) {
                self.go(spot, by > 0, window, cx);
            }
        } else if by.abs() == 1 {
            // (Where they were may be gone.)
            let next = match by > 0 {
                down if self.there(self.spot) => self.next(self.spot, down),
                true => self.next(Spot::Close, true).or(Some(Spot::Close)),
                false => SPOTS.into_iter().rfind(|spot| self.there(*spot)),
            };
            if let Some(spot) = next {
                self.go(spot, by > 0, window, cx);
            }
        } else if last >= 0 {
            self.go(Spot::Rows, by < 0, window, cx);
        }
        cx.notify();
    }

    /// Up or down in the field: on to what stands there.
    pub(super) fn leave_field(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        if !self.types(window, cx) {
            return;
        }
        (self.keys, self.spot) = (true, Spot::Field);
        self.step(by, window, cx);
        cx.stop_propagation();
    }

    /// Closes its menu, says no to its question, or goes a level up. False: it is not open.
    pub fn step_back(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.state.open {
            return false;
        }
        if self.state.question.is_some() {
            cx.emit(Press::Answer(false));
        } else if self.more.take().is_none() {
            cx.emit(Press::Back);
        }
        cx.notify();
        true
    }

    /// Tab goes between the answers of its question.
    pub fn walks(&mut self, window: &Window, cx: &mut Context<Self>) -> bool {
        let asks = self.state.open && self.state.question.is_some() && self.has_keys(window, cx);
        if asks {
            (self.yes, self.keys) = (!self.yes, true);
            cx.notify();
        }
        asks
    }

    pub(super) fn key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let again = self.repeats.press(e, cx.background_executor().now());
        let (key, held) = (e.keystroke.key.as_str(), &e.keystroke.modifiers);
        let menu = key == "menu" || key == "f10" && held.shift;
        if held.control || held.alt || held.platform || held.shift && !menu {
            return;
        }
        if self.types(window, cx) {
            if key == "escape" {
                let to = if self.there(Spot::Rows) { Spot::Rows } else { Spot::Close };
                (self.keys, self.spot) = (true, to);
                window.focus(&self.focus, cx);
                cx.notify();
                cx.stop_propagation();
            }
            return;
        }
        // Held down it is one press: it does not choose from what comes up, or say yes to it.
        if again && (menu || matches!(key, "enter" | "space")) {
            return cx.stop_propagation();
        }
        let its = if self.state.question.is_some() {
            self.question_key(key, cx)
        } else if self.more.is_some() {
            self.menu_key(key, cx)
        } else {
            self.list_key(if menu { "menu" } else { key }, window, cx)
        };
        if its {
            cx.notify();
            cx.stop_propagation();
        }
    }

    fn question_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        match key {
            "left" | "right" | "up" | "down" => (self.yes, self.keys) = (matches!(key, "right" | "down"), true),
            "enter" | "space" => cx.emit(Press::Answer(self.yes)),
            "escape" | "backspace" => cx.emit(Press::Answer(false)),
            _ => {}
        }
        true
    }

    fn menu_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        let Some(more) = &mut self.more else { return false };
        match key {
            "down" => more.lit = (more.lit + 1) % more.rows.len(),
            "up" => more.lit = (more.lit + more.rows.len() - 1) % more.rows.len(),
            "enter" | "space" => {
                cx.emit(Press::Choose(more.rows[more.lit].id.clone()));
                self.more = None;
            }
            "escape" | "backspace" | "left" => self.more = None,
            _ => return false,
        }
        true
    }

    fn list_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let row = self.row.filter(|_| self.spot == Spot::Rows).and_then(|row| self.state.rows.get(row));
        let more = row.is_some_and(|row| row.more);
        match key {
            "down" => self.step(1, window, cx),
            "up" => self.step(-1, window, cx),
            "pagedown" => self.step(PAGE, window, cx),
            "pageup" => self.step(-PAGE, window, cx),
            "home" => self.step(-FAR, window, cx),
            "end" => self.step(FAR, window, cx),
            "escape" | "backspace" => _ = self.step_back(cx),
            "right" if more && !self.on_more => (self.keys, self.on_more) = (true, true),
            "left" if more && self.on_more => self.on_more = false,
            "enter" | "space" | "menu" => {
                let press = match (self.spot, row) {
                    (Spot::Rows, Some(row)) if row.more && (self.on_more || key == "menu") => Press::More(row.id.clone()),
                    (Spot::Rows, Some(row)) if key != "menu" => Press::Choose(row.id.clone()),
                    (Spot::Close, _) if self.keys => Press::Close,
                    (Spot::Action, _) if self.keys => Press::Retry,
                    _ => return false,
                };
                cx.emit(press);
            }
            _ => return false,
        }
        true
    }
}
