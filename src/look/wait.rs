//! What was clicked to play something, until the player opens: what was clicked last counts, and if
//! it takes long there is a sign on it.

use std::cell::RefCell;
use std::future::{Future as _, poll_fn};
use std::pin::Pin;
use std::rc::Rc;
use std::task::Poll;
use std::time::Duration;

use gpui_kit::component::Sizable as _;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::*;

use super::material::Palette;

/// A quick start has no sign: it would only flicker. The engine waits as long.
const SIGN_AFTER: Duration = Duration::from_millis(300);
/// The page knows what to play, and the engine may have a question of its own: so long the sign stays.
const HANDED_OVER: Duration = Duration::from_millis(400);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Clicked {
    /// The card or the row of this item, or its menu.
    Item(String),
    /// A button of this page.
    Button(EntityId, &'static str),
}

/// What a page asks, and what waits for the end of it.
struct Asking {
    question: Rc<RefCell<Option<Task<()>>>>,
    _end: Task<()>,
}

/// The question itself has to go at once. Let go only with what waits for it, it would still have
/// its turn when the answer is there already, and would play.
impl Drop for Asking {
    fn drop(&mut self) {
        self.question.take();
    }
}

#[derive(Default)]
struct Waits {
    /// What was clicked last, and the item the engine knows it by once it is to play.
    last: Option<(Clicked, Option<String>)>,
    /// A page asks the server what to play.
    asking: Option<Asking>,
    /// That takes long.
    long: bool,
    clock: Option<Task<()>>,
    /// Neither an answer came yet, nor did the engine have the time to say that it loads it.
    fresh: bool,
    /// The engine loads this, and it takes long.
    loads: Option<String>,
}

impl Global for Waits {}

fn after(time: Duration, long: bool, cx: &mut App) -> Option<Task<()>> {
    Some(cx.spawn(async move |cx| {
        cx.background_executor().timer(time).await;
        cx.update(|cx| {
            cx.default_global::<Waits>().fresh &= long;
            set_long(long, cx);
        });
    }))
}

fn set_long(long: bool, cx: &mut App) {
    if std::mem::replace(&mut cx.default_global::<Waits>().long, long) != long {
        cx.refresh_windows();
    }
}

/// `question` ends with something to play, or with nothing. It is dropped when something else is
/// clicked before that: a late answer never takes its place.
pub fn asks(clicked: Clicked, question: Task<()>, cx: &mut App) {
    set_long(false, cx);
    let question = Rc::new(RefCell::new(Some(question)));
    let asked = question.clone();
    let end = cx.spawn(async move |cx| {
        poll_fn(|cx| asked.borrow_mut().as_mut().map_or(Poll::Pending, |question| Pin::new(question).poll(cx))).await;
        cx.update(|cx| {
            let waits = cx.default_global::<Waits>();
            (waits.clock, waits.fresh) = (None, false);
            set_long(false, cx);
        });
    });
    let clock = after(SIGN_AFTER, true, cx);
    let waits = cx.default_global::<Waits>();
    (waits.last, waits.asking, waits.clock) = (Some((clicked, None)), Some(Asking { question, _end: end }), clock);
    waits.fresh = true;
}

/// The engine is about to play this item.
pub fn plays(clicked: &Clicked, item: Option<&str>, cx: &mut App) {
    let waits = cx.default_global::<Waits>();
    waits.asking = None;
    if waits.last.replace((clicked.clone(), item.map(str::to_owned))).is_none_or(|(last, _)| last != *clicked) {
        set_long(false, cx);
    }
    let clock = after(HANDED_OVER, false, cx);
    let waits = cx.default_global::<Waits>();
    (waits.clock, waits.fresh) = (clock, true);
}

/// Nothing is to play: an answer that is still on its way does not either.
pub fn stops(cx: &mut App) {
    let waits = cx.default_global::<Waits>();
    (waits.last, waits.asking, waits.clock, waits.fresh) = (None, None, None, false);
    set_long(false, cx);
}

/// What the engine loads, as soon as that takes long.
pub fn loads(item: Option<&str>, cx: &mut App) {
    if cx.default_global::<Waits>().loads.as_deref() != item {
        cx.default_global::<Waits>().loads = item.map(str::to_owned);
        cx.refresh_windows();
    }
}

/// Whether something was clicked to play and is not there yet. (What the engine loads by itself was
/// not clicked.)
pub fn is_waited(cx: &App) -> bool {
    let Some(Waits { last, fresh, loads, .. }) = cx.try_global() else { return false };
    let clicked = last.as_ref().and_then(|(_, item)| item.as_ref());
    *fresh || loads.is_some() && loads.as_ref() == clicked
}

/// Whether there is a sign on it now.
pub fn is_on(it: &Clicked, cx: &App) -> bool {
    let Some(Waits { last, long, loads, .. }) = cx.try_global() else { return false };
    let clicked = last.as_ref().is_some_and(|(last, _)| last == it);
    if *long {
        return clicked;
    }
    let Some(loads) = loads.as_ref().filter(|item| !item.is_empty()) else { return false };
    match last {
        Some((_, Some(item))) if item == loads => clicked,
        // (Nothing here was clicked for it.)
        _ => matches!(it, Clicked::Item(item) if item == loads),
    }
}

/// In the place of the round button that plays, and as large.
pub fn sign(size: f32, icon: f32, p: Palette) -> impl IntoElement {
    let round = div().id("waits").size(px(size)).flex().items_center().justify_center().rounded_full().bg(p.primary);
    let round = round.child(Spinner::new().with_size(px(icon)).color(p.on_primary)).test_support();
    div().absolute().inset_0().flex().items_center().justify_center().child(round)
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;
    use std::cell::Cell;
    use std::rc::Rc;
    use std::time::Duration;

    use gpui_kit::{AppContext as _, TestAppContext};

    use super::{Clicked, asks, is_on, is_waited, loads, plays, stops};

    fn card(id: &str) -> Clicked {
        Clicked::Item(id.into())
    }

    fn later(ms: u64, cx: &mut TestAppContext) {
        cx.executor().advance_clock(Duration::from_millis(ms));
        cx.run_until_parked();
    }

    /// Something was clicked, and the server answers after so long.
    fn ask(clicked: Clicked, ms: u64, cx: &mut TestAppContext) -> Rc<Cell<bool>> {
        let answered = Rc::<Cell<bool>>::default();
        let done = answered.clone();
        cx.update(|cx| {
            let question = cx.spawn(async move |cx| {
                cx.background_executor().timer(Duration::from_millis(ms)).await;
                done.set(true);
            });
            asks(clicked, question, cx);
        });
        answered
    }

    fn signs(cx: &mut TestAppContext) -> [bool; 2] {
        cx.update(|cx| ["a", "b"].map(|id| is_on(&card(id), cx)))
    }

    #[gpui_kit::test]
    fn only_a_long_question_has_a_sign(cx: &mut TestAppContext) {
        assert_eq!(signs(cx), [false; 2]);
        ask(card("a"), 200, cx);
        for _ in 0..5 {
            later(100, cx);
            assert_eq!(signs(cx), [false; 2]);
        }
        ask(card("a"), 1000, cx);
        later(290, cx);
        assert_eq!(signs(cx), [false; 2]);
        later(20, cx);
        assert_eq!(signs(cx), [true, false]);
        // Nothing came of it.
        later(800, cx);
        assert_eq!(signs(cx), [false; 2]);
    }

    #[gpui_kit::test]
    fn what_is_clicked_next_takes_its_place(cx: &mut TestAppContext) {
        let first = ask(card("a"), 1000, cx);
        later(500, cx);
        let second = ask(card("b"), 1000, cx);
        assert_eq!(signs(cx), [false; 2]);
        later(400, cx);
        assert_eq!(signs(cx), [false, true]);
        // This one needs no question of a page.
        cx.update(|cx| plays(&card("a"), Some("a"), cx));
        assert_eq!(signs(cx), [false; 2]);
        later(2000, cx);
        assert!(!first.get() && !second.get());
    }

    /// The answer is there and waits for its turn when something else is clicked.
    #[gpui_kit::test(iterations = 20)]
    fn an_answer_of_the_same_moment_is_too_late(cx: &mut TestAppContext) {
        for stop in [false, true] {
            let answered = Rc::<Cell<bool>>::default();
            let done = answered.clone();
            let (answer, asked) = tokio::sync::oneshot::channel();
            cx.update(|cx| {
                let question = cx.spawn(async move |_| {
                    _ = asked.await;
                    done.set(true);
                });
                asks(card("a"), question, cx);
            });
            cx.run_until_parked();
            _ = answer.send(());
            if stop {
                cx.update(stops);
            } else {
                ask(card("b"), 1000, cx);
            }
            cx.run_until_parked();
            assert!(!answered.get(), "{stop}");
        }
    }

    #[gpui_kit::test]
    fn after_a_stop_no_answer_is_waited_for(cx: &mut TestAppContext) {
        let answered = ask(card("a"), 1000, cx);
        later(400, cx);
        assert_eq!(signs(cx), [true, false]);
        cx.update(stops);
        assert_eq!(signs(cx), [false; 2]);
        later(1000, cx);
        assert!(!answered.get());
        assert_eq!(signs(cx), [false; 2]);
    }

    #[gpui_kit::test]
    fn what_was_clicked_is_waited_for_until_it_is_there(cx: &mut TestAppContext) {
        let waited = |cx: &mut TestAppContext| cx.update(|cx| is_waited(cx));
        assert!(!waited(cx));
        ask(card("a"), 1000, cx);
        later(900, cx);
        assert!(waited(cx));
        cx.update(|cx| plays(&card("a"), Some("a"), cx));
        later(350, cx);
        assert!(waited(cx));
        cx.update(|cx| loads(Some("a"), cx));
        later(5000, cx);
        assert!(waited(cx));
        cx.update(|cx| loads(None, cx));
        assert!(!waited(cx));
        // The next one of a queue.
        cx.update(|cx| loads(Some("b"), cx));
        assert!(!waited(cx));
        cx.update(|cx| loads(None, cx));
        // Nothing came of a question, or it was stopped.
        ask(card("a"), 200, cx);
        later(250, cx);
        assert!(!waited(cx));
        ask(card("a"), 200, cx);
        cx.update(stops);
        assert!(!waited(cx));
    }

    /// The page asked, and then the engine has to: it is one sign, on the button that was clicked.
    #[gpui_kit::test]
    fn the_sign_stays_until_the_player_opens(cx: &mut TestAppContext) {
        let button = Clicked::Button(cx.new(|_| ()).entity_id(), "play");
        let waits = |cx: &mut TestAppContext| (cx.update(|cx| is_on(&button, cx)), signs(cx));
        ask(button.clone(), 1000, cx);
        later(400, cx);
        cx.update(|cx| plays(&button, Some("a"), cx));
        for ms in [0, 290] {
            later(ms, cx);
            assert_eq!(waits(cx), (true, [false; 2]));
        }
        cx.update(|cx| loads(Some("a"), cx));
        later(500, cx);
        assert_eq!(waits(cx), (true, [false; 2]));
        cx.update(|cx| loads(None, cx));
        assert_eq!(waits(cx), (false, [false; 2]));
        // What begins by itself has a sign on its card, and not on what was clicked long ago.
        cx.update(|cx| loads(Some("b"), cx));
        assert_eq!(waits(cx), (false, [false, true]));
        cx.update(|cx| loads(Some(""), cx));
        assert_eq!(waits(cx), (false, [false; 2]));
    }
}
