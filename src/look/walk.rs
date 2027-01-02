//! The arrow keys on a page of cards: which card has the focus, and which one gets it next.

use std::cell::{Cell, RefCell};

use gpui_kit::*;

use super::cards::{BETWEEN, Cards, Spot};
use crate::shell::around;

/// So much is seen around the card that has the focus. (At its top a list fades out.)
const ROOM: Pixels = px(32.);
/// What stands over the first line of cards and belongs to them: a title, and the gap under it.
pub const TITLE: Pixels = px(44.);

/// Some cards of a page, in lines or in a row that scrolls sideways.
#[derive(Default)]
pub struct Part<'a> {
    pub many: usize,
    /// So many are in a line: all of a row.
    pub columns: usize,
    /// Where the first one is in the window now, seen or not.
    pub from: Point<Pixels>,
    /// Without the gap. As the rows of a list are as wide as the page, they say nothing about where
    /// in a row somebody is: none.
    pub card: Size<Pixels>,
    /// How far under `from` each line is, if they do not simply follow each other.
    pub lines: Option<&'a [Pixels]>,
    /// What scrolls them sideways.
    pub row: Option<&'a ScrollHandle>,
}

impl Part<'_> {
    fn place(&self, n: usize) -> Bounds<Pixels> {
        let (line, column) = (n / self.columns, n % self.columns);
        let down = match self.lines {
            Some(lines) => lines.get(line).copied().unwrap_or_default(),
            None => (self.card.height + px(BETWEEN)) * line as f32,
        };
        Bounds::new(self.from + point((self.card.width + px(BETWEEN)) * column as f32, down), self.card)
    }

    /// The card of its first or last line that is nearest to this.
    fn nearest(&self, across: Pixels, last: bool) -> Option<usize> {
        let first = if last { self.many.checked_sub(1)? / self.columns * self.columns } else { 0 };
        let away = |n: &usize| f32::from(self.place(*n).center().x - across).abs();
        (first..self.many.min(first + self.columns)).min_by(|a, b| away(a).total_cmp(&away(b)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    Left,
    Right,
    Up,
    Down,
    First,
    Last,
    PageUp,
    PageDown,
}

impl Way {
    fn of(press: &Keystroke) -> Option<Self> {
        if press.modifiers.modified() {
            return None;
        }
        Some(match press.key.as_str() {
            "left" => Way::Left,
            "right" => Way::Right,
            "up" => Way::Up,
            "down" => Way::Down,
            "home" => Way::First,
            "end" => Way::Last,
            "pageup" => Way::PageUp,
            "pagedown" => Way::PageDown,
            _ => return None,
        })
    }
}

/// Whether this key is one of those that lead from card to card.
pub fn leads(press: &Keystroke) -> bool {
    Way::of(press).is_some()
}

type Parts<'a> = dyn Fn(usize) -> Option<Part<'a>> + 'a;

/// The first card that can be seen, or the next one under it. `view`: where the page is.
fn first_seen(parts: &Parts, view: Bounds<Pixels>) -> Option<Spot> {
    let mut last = None;
    for (row, part) in (0..).map_while(|row| Some((row, parts(row)?))) {
        for n in 0..part.many {
            let middle = part.place(n).center();
            last = Some(Spot { row, n });
            if middle.y >= view.top() && middle.x >= view.left() {
                return last;
            }
        }
    }
    last
}

/// Where a key leads from this card; none: there is nothing further that way. `high`: what is seen
/// of the page.
fn step(parts: &Parts, at: Spot, way: Way, high: Pixels) -> Option<Spot> {
    let part = parts(at.row).filter(|part| part.many > 0)?;
    let last = part.many - 1;
    let n = at.n.min(last);
    let here = |n| Some(Spot { row: at.row, n });
    let beside = |row: usize, up| Some(Spot { row, n: parts(row)?.nearest(part.place(n).center().x, up)? });
    match way {
        Way::Left => here(n.checked_sub(1)?),
        Way::Right if n < last => here(n + 1),
        Way::Right => None,
        Way::First => here(0),
        Way::Last => here(last),
        Way::Up if n >= part.columns => here(n - part.columns),
        Way::Up => (0..at.row).rev().find_map(|row| beside(row, true)),
        Way::Down if n / part.columns < last / part.columns => here((n + part.columns).min(last)),
        Way::Down => (at.row + 1..).take_while(|row| parts(*row).is_some()).find_map(|row| beside(row, false)),
        Way::PageUp | Way::PageDown => {
            let one = if way == Way::PageUp { Way::Up } else { Way::Down };
            let top = |at: Spot| parts(at.row).map_or(px(0.), |part| part.place(at.n).top());
            let (begin, mut to) = (part.place(n).top(), None);
            while let Some(next) = step(parts, to.unwrap_or(at), one, high) {
                if to.is_some() && (top(next) - begin).abs() > high {
                    break;
                }
                to = Some(next);
            }
            to
        }
    }
}

/// How far a list has to move until something in it is seen, with this room before and after it.
/// What is longer than the list is seen from its beginning.
fn shift((from, to): (Pixels, Pixels), (start, end): (Pixels, Pixels), (before, after): (Pixels, Pixels)) -> Pixels {
    let spare = (end - start - (to - from)).max(px(0.));
    let before = before.min(spare);
    let after = after.min(spare - before);
    let back = start - (from - before);
    if back > px(0.) { back } else { (end - (to + after)).min(px(0.)).max(back) }
}

/// Which card of a page has the keys.
pub struct Walk {
    /// What has them while no card has.
    own: FocusHandle,
    /// The card that was drawn with them last, and what it has them with.
    at: RefCell<Option<(Spot, WeakFocusHandle)>>,
    /// The card that gets them as soon as it is drawn, and what had them before.
    to: RefCell<Option<(Spot, Option<WeakFocusHandle>)>>,
    /// From this card it goes down as soon as there is more.
    waits: Cell<Option<Spot>>,
}

impl Walk {
    pub fn new(own: &FocusHandle) -> Self {
        Self { own: own.clone(), at: RefCell::default(), to: RefCell::default(), waits: Cell::default() }
    }

    /// Nobody took the keys elsewhere in the meantime.
    fn still(&self, before: Option<&WeakFocusHandle>, window: &Window, cx: &App) -> bool {
        window.focused(cx).is_none_or(|now| now == self.own || before.is_some_and(|before| now == *before))
    }

    /// The card that has the keys, or gets them next.
    fn now(&self, window: &Window, cx: &App) -> Option<Spot> {
        if let Some((to, before)) = &*self.to.borrow() && self.still(before.as_ref(), window, cx) {
            return Some(*to);
        }
        let (at, keys) = self.at.borrow().clone()?;
        keys.upgrade()?.contains_focused(window, cx).then_some(at)
    }

    fn send(&self, to: Spot, window: &Window, cx: &App) {
        self.to.replace(Some((to, window.focused(cx).map(|keys| keys.downgrade()))));
    }

    /// The cards are other ones now: the keys do not go on where they were.
    pub fn forget(&self) {
        self.at.take();
    }

    /// The cards will be drawn elsewhere: the one that has the keys gets them again there.
    pub fn stay(&self, window: &Window, cx: &App) -> Option<Spot> {
        let at = self.now(window, cx)?;
        self.send(at, window, cx);
        Some(at)
    }

    /// Card `at` is drawn, and has the keys with this.
    pub fn arrives(&self, at: Spot, keys: &FocusHandle, window: &mut Window, cx: &mut App) {
        if let Some((to, before)) = self.to.take() && self.still(before.as_ref(), window, cx) {
            if to == at {
                keys.focus(window, cx);
                // What was drawn before it does not know that yet.
                window.defer(cx, |window, _| window.refresh());
            } else {
                self.to.replace(Some((to, before)));
            }
        }
        if keys.contains_focused(window, cx) {
            self.at.replace(Some((at, keys.downgrade())));
        }
    }
}

/// A key on the page. It is not for the cards while something else has the focus: a button, a text
/// field, a menu.
pub fn key<T: Cards>(page: &mut T, press: &KeyDownEvent, window: &mut Window, cx: &mut Context<T>) {
    let Some(way) = Way::of(&press.keystroke) else { return };
    let at = page.walk().now(window, cx);
    if (at.is_some() || page.walk().own.is_focused(window)) && go(page, at, way, window, cx) {
        cx.stop_propagation();
        cx.notify();
    }
}

/// The card that had the keys last, as long as it can be seen: somebody opened it and came back.
fn last<T: Cards>(page: &T) -> Option<Spot> {
    let (at, _) = page.walk().at.borrow().clone()?;
    let part = page.part(at.row).filter(|part| at.n < part.many)?;
    page.view().0.bounds().contains(&part.place(at.n).center()).then_some(at)
}

/// The list is scrolled at once, and the card takes the focus when it is drawn there: before that
/// it may not exist. False: there are no cards.
fn go<T: Cards>(page: &T, at: Option<Spot>, way: Way, window: &Window, cx: &App) -> bool {
    let parts = |n| page.part(n);
    let (scroll, foot) = page.view();
    let (view, foot) = (scroll.bounds(), foot + px(around(cx).foot));
    let Some(from) = at.or_else(|| last(page)).or_else(|| first_seen(&parts, view)) else { return false };
    let below = || {
        let Some(part) = parts(from.row) else { return false };
        part.place(from.n).bottom() > view.bottom() - foot && way_to(&part, from.n, view, foot) < px(-1.)
    };
    let to = match way {
        Way::Left | Way::Right | Way::Up | Way::Down if at.is_none() => Some(from),
        // (The top of the page was shown, and not all of this card.)
        Way::Down if below() => Some(from),
        _ => step(&parts, from, way, view.size.height),
    };
    page.walk().waits.set((to.is_none() && matches!(way, Way::Down | Way::PageDown) && page.more()).then_some(from));
    if to.is_none() && matches!(way, Way::Up | Way::PageUp) {
        // What stands over the first cards is not for the keys, but to be seen.
        scroll.set_offset(point(scroll.offset().x, px(0.)));
    } else {
        reveal(page, to.unwrap_or(from), cx);
    }
    page.walk().send(to.unwrap_or(from), window, cx);
    true
}

/// The keys go from elsewhere to the first card that can be seen. False: there is none.
pub fn enter<T: Cards>(page: &T, window: &mut Window, cx: &mut Context<T>) -> bool {
    page.walk().forget();
    let there = go(page, None, Way::Down, window, cx);
    if there {
        page.walk().own.focus(window, cx);
        cx.notify();
    }
    there
}

/// There may be more on the page than before: a key that waited for it goes on.
pub fn go_on<T: Cards>(page: &T, window: &Window, cx: &App) {
    let Some(from) = page.walk().waits.get().filter(|from| page.part(from.row + 1).is_some()) else { return };
    page.walk().waits.set(None);
    if page.walk().now(window, cx) == Some(from) {
        go(page, Some(from), Way::Down, window, cx);
    }
}

/// How far a page has to move for this card to be seen. `foot`: so much of the view is covered.
fn way_to(part: &Part, n: usize, view: Bounds<Pixels>, foot: Pixels) -> Pixels {
    let place = part.place(n);
    let above = if n < part.columns { ROOM + TITLE } else { ROOM };
    shift((place.top(), place.bottom()), (view.top(), view.bottom() - foot), (above, ROOM))
}

/// Scrolls as far as it must for this card to be seen.
pub fn reveal<T: Cards>(page: &T, at: Spot, cx: &App) {
    let Some(part) = page.part(at.row).filter(|part| at.n < part.many) else { return };
    let place = part.place(at.n);
    let (scroll, foot) = page.view();
    let (now, by) = (scroll.offset(), way_to(&part, at.n, scroll.bounds(), foot + px(around(cx).foot)));
    scroll.set_offset(point(now.x, (now.y + by).min(px(0.))));
    // (A row that was never drawn stands at its beginning.)
    if let Some(row) = part.row.filter(|row| row.bounds().size.width > px(0.)) {
        let (now, view) = (row.offset(), row.bounds());
        let by = shift((place.left(), place.right()), (view.left(), view.right()), (ROOM, ROOM));
        row.set_offset(point((now.x + by).min(px(0.)), now.y));
    }
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use gpui_kit::{Bounds, ScrollHandle, point, px, size};

    use super::{Part, Spot, Way, first_seen, shift, step};

    /// Cards of 100 × 192, with the gaps between them lines of 200.
    fn cards<'a>(many: usize, columns: usize, top: f32) -> Part<'a> {
        Part { many, columns, from: point(px(0.), px(top)), card: size(px(100.), px(192.)), ..Default::default() }
    }

    fn at(row: usize, n: usize) -> Spot {
        Spot { row, n }
    }

    /// 23 in lines of 5.
    #[test]
    fn a_grid_is_walked_by_card_and_by_line() {
        let parts = |row: usize| (row == 0).then(|| cards(23, 5, 0.));
        let to = |n, way| step(&parts, at(0, n), way, px(500.)).map(|to| to.n);
        assert_eq!([to(7, Way::Left), to(7, Way::Right), to(7, Way::Up), to(7, Way::Down)], [Some(6), Some(8), Some(2), Some(12)]);
        // Over the end of a line, and no further than the last card.
        assert_eq!([to(5, Way::Left), to(4, Way::Right), to(0, Way::Left), to(22, Way::Right)], [Some(4), Some(5), None, None]);
        // The last line has three.
        assert_eq!([to(19, Way::Down), to(17, Way::Down), to(21, Way::Down), to(2, Way::Up)], [Some(22), Some(22), None, None]);
        assert_eq!([to(12, Way::First), to(12, Way::Last)], [Some(0), Some(22)]);
        // Two whole lines are in view.
        assert_eq!([to(1, Way::PageDown), to(14, Way::PageDown), to(21, Way::PageDown)], [Some(11), Some(22), None]);
        assert_eq!([to(21, Way::PageUp), to(6, Way::PageUp), to(3, Way::PageUp)], [Some(11), Some(1), None]);
        // A lower window goes by one line, and a card that is gone is the last one.
        assert_eq!(step(&parts, at(0, 1), Way::PageDown, px(150.)), Some(at(0, 6)));
        assert_eq!(to(40, Way::Left), Some(21));
    }

    /// Rows that scroll sideways, one without cards, a grid, and a list with a heading in it.
    #[test]
    fn up_and_down_lead_to_the_nearest_card_of_the_next_part() {
        let lines = [px(0.), px(50.), px(144.)];
        let parts = |row: usize| {
            Some(match row {
                // Scrolled by three cards.
                0 => Part { from: point(px(-324.), px(0.)), ..cards(9, 9, 0.) },
                1 => cards(0, 0, 300.),
                2 => cards(9, 9, 400.),
                3 => cards(7, 4, 700.),
                4 => Part { card: size(px(0.), px(48.)), lines: Some(&lines), ..cards(3, 1, 1200.) },
                _ => return None,
            })
        };
        let to = |from, way| step(&parts, from, way, px(600.));
        assert_eq!(to(at(0, 5), Way::Down), Some(at(2, 2)));
        assert_eq!(to(at(2, 2), Way::Up), Some(at(0, 5)));
        assert_eq!([to(at(0, 8), Way::Right), to(at(0, 2), Way::Up)], [None, None]);
        assert_eq!([to(at(2, 8), Way::Down), to(at(3, 3), Way::Down)], [Some(at(3, 3)), Some(at(3, 6))]);
        assert_eq!([to(at(3, 6), Way::Down), to(at(4, 0), Way::Up)], [Some(at(4, 0)), Some(at(3, 4))]);
        assert_eq!([to(at(4, 1), Way::Right), to(at(4, 2), Way::Down)], [Some(at(4, 2)), None]);
        // By what is seen, over more than one part.
        assert_eq!(to(at(0, 3), Way::PageDown), Some(at(2, 0)));
        assert_eq!(to(at(2, 1), Way::PageDown), Some(at(3, 5)));
    }

    #[test]
    fn the_first_one_is_the_first_that_is_seen() {
        let seen = |scrolled: f32| {
            let parts = move |row: usize| (row < 2).then(|| cards(10, 5, 300. + 600. * row as f32 - scrolled));
            first_seen(&parts, Bounds::new(point(px(0.), px(0.)), size(px(600.), px(500.))))
        };
        // Under what stands at the top of a page; more than half of it; in the next part; and beyond all.
        assert_eq!([seen(0.), seen(380.), seen(420.)], [Some(at(0, 0)), Some(at(0, 0)), Some(at(0, 5))]);
        assert_eq!([seen(700.), seen(2000.)], [Some(at(1, 0)), Some(at(1, 9))]);
        assert_eq!(first_seen(&|_| None, Bounds::default()), None);
        // In a row that was scrolled, too.
        let scroll = ScrollHandle::new();
        let row = |row: usize| (row == 0).then(|| Part { from: point(px(-170.), px(0.)), row: Some(&scroll), ..cards(9, 9, 0.) });
        assert_eq!(first_seen(&row, Bounds::new(point(px(0.), px(0.)), size(px(600.), px(500.)))), Some(at(0, 2)));
    }

    #[test]
    fn it_scrolls_as_far_as_it_must() {
        let shift = |from: f32, to: f32| f32::from(shift((px(from), px(to)), (px(100.), px(600.)), (px(40.), px(30.))));
        assert_eq!([shift(140., 340.), shift(370., 570.)], [0., 0.]);
        assert_eq!([shift(120., 320.), shift(-60., 140.)], [20., 200.]);
        assert_eq!([shift(380., 580.), shift(700., 900.)], [-10., -330.]);
        // Hardly any room is left, and none.
        assert_eq!([shift(90., 540.), shift(160., 610.)], [50., -20.]);
        assert_eq!([shift(100., 700.), shift(300., 900.), shift(50., 650.)], [0., -200., 50.]);
    }
}
