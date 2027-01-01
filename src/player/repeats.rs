//! Whether a key that goes down is only held and comes again.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::{App, KeyDownEvent, KeyUpEvent};

/// A key that is held comes again sooner than this. Later it was let go where nobody saw it.
const AGAIN: Duration = Duration::from_secs(2);
/// Now and then X11 lets a held key go and presses it in the same moment. No finger is that fast.
const AT_ONCE: Duration = Duration::from_millis(20);

/// Both windows of the player share one: a key may go down in the large one and be held in the small.
#[derive(Clone)]
pub struct Repeats {
    /// The desktop tells. X11 does not: there every press counts as a new one, and mostly no release
    /// comes between those of a key that is held.
    told: bool,
    /// What went down last, and until when it is a repeat if it comes again.
    last: Rc<RefCell<Option<(String, Instant)>>>,
}

/// Where Shift and a key type a sign, the key has another name without Shift.
fn same(down: &str, up: &str) -> bool {
    let one = |key: &str| key.chars().count() == 1;
    down == up || one(down) && one(up) && down.to_lowercase() == down.to_uppercase()
}

impl Repeats {
    pub fn new(told: bool) -> Self {
        Self { told, last: Rc::default() }
    }

    pub fn of(cx: &App) -> Self {
        Self::new(cx.compositor_name() != "X11")
    }

    /// To be asked once for every key that goes down.
    pub fn press(&self, e: &KeyDownEvent, now: Instant) -> bool {
        // (A key without a name is none: it hides the pointer.)
        if self.told || e.keystroke.key.is_empty() {
            return e.is_held;
        }
        let last = self.last.replace(Some((e.keystroke.key.clone(), now + AGAIN)));
        last.is_some_and(|(key, until)| key == e.keystroke.key && now < until)
    }

    pub fn release(&self, e: &KeyUpEvent, now: Instant) {
        if let Some((key, until)) = &mut *self.last.borrow_mut() && same(key, &e.keystroke.key) {
            *until = now + AT_ONCE;
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::Keystroke;

    use super::*;

    fn down(key: &'static str, is_held: bool) -> KeyDownEvent {
        KeyDownEvent { keystroke: Keystroke::parse(key).unwrap(), is_held, prefer_character_input: false }
    }
    fn up(key: &'static str) -> KeyUpEvent {
        KeyUpEvent { keystroke: Keystroke::parse(key).unwrap() }
    }

    #[test]
    fn where_the_desktop_tells_it_is_believed() {
        let (repeats, now) = (Repeats::new(true), Instant::now());
        // Twice without a release: it got lost.
        assert!(!repeats.press(&down("space", false), now) && !repeats.press(&down("space", false), now));
        assert!(repeats.press(&down("space", true), now));
    }

    #[test]
    fn on_x11_a_key_is_held_until_it_goes_up() {
        let (repeats, now) = (Repeats::new(false), Instant::now());
        let press = |key: &'static str, ms| repeats.press(&down(key, false), now + Duration::from_millis(ms));
        assert!(!press("space", 0));
        assert!(press("space", 660) && press("space", 700));
        // What hides the pointer is no key.
        let none = KeyDownEvent { keystroke: Keystroke { key_char: Some(String::new()), ..Default::default() }, is_held: false, prefer_character_input: false };
        assert!(!repeats.press(&none, now) && press("space", 740));
        // Another one goes up, and then this.
        repeats.release(&up("left"), now + Duration::from_millis(760));
        assert!(press("space", 820));
        // Let go by X11, which presses it at once.
        repeats.release(&up("space"), now + Duration::from_millis(860));
        assert!(press("space", 862) && press("space", 900));
        // Let go by hand.
        repeats.release(&up("space"), now + Duration::from_millis(930));
        assert!(!press("space", 990));
        // Another key takes its place.
        assert!(!press("f", 1040) && !press("space", 1080));
    }

    #[test]
    fn a_release_that_nobody_saw_does_not_last() {
        let (repeats, now) = (Repeats::new(false), Instant::now());
        assert!(!repeats.press(&down("space", false), now));
        assert!(!repeats.press(&down("space", false), now + AGAIN));
    }

    #[test]
    fn shift_may_go_up_first() {
        // (Of a sign the desktop does not say that Shift was down.)
        for (sign, key) in [(">", "."), ("}", "]"), ("!", "1")] {
            let (repeats, now) = (Repeats::new(false), Instant::now());
            assert!(!repeats.press(&down(sign, false), now));
            repeats.release(&up(key), now);
            assert!(!repeats.press(&down(sign, false), now + AT_ONCE), "{sign}");
        }
        // Another letter that goes up is not this one.
        let (repeats, now) = (Repeats::new(false), Instant::now());
        assert!(!repeats.press(&down("f", false), now));
        repeats.release(&up("m"), now);
        assert!(repeats.press(&down("f", false), now + AT_ONCE));
    }
}
