//! Which pictures stay in memory: up to a budget, and none that is on screen is let go. As in
//! sympHH (`covers.rs`).

use std::collections::{HashMap, HashSet};
use std::hash::Hash;

/// What is held and what may go, apart from the pictures themselves. `K`
/// names a picture, `V` a part of the window that is drawn on its own.
pub struct Ledger<K, V> {
    budget: usize,
    /// Bytes of all the pictures whose size is known.
    held: usize,
    /// Counts the times a picture was asked for.
    clock: u64,
    /// For each picture, when it was last asked for and its size, 0 until it
    /// has been read.
    entries: HashMap<K, (u64, usize)>,
    /// What each part's latest drawing asked for. A part that is not drawn
    /// again goes on showing that, so it is on screen.
    shown: HashMap<V, HashSet<K>>,
}

impl<K: Clone + Eq + Hash, V: Eq + Hash> Ledger<K, V> {
    pub fn new(budget: usize) -> Self {
        Self { budget, held: 0, clock: 0, entries: HashMap::new(), shown: HashMap::new() }
    }

    /// `part` starts to be drawn again: what it showed before is forgotten.
    pub fn redrawn(&mut self, part: V) {
        self.shown.entry(part).or_default().clear();
    }

    /// `part` is not in the window any more, and holds nothing back.
    pub fn closed(&mut self, part: &V) {
        self.shown.remove(part);
    }

    /// A picture is asked for while `part` is drawn. Only parts that say
    /// when they are `redrawn` keep their pictures from going.
    pub fn asked(&mut self, key: &K, part: &V) {
        self.clock += 1;
        self.entries.entry(key.clone()).or_insert((0, 0)).0 = self.clock;
        if let Some(shown) = self.shown.get_mut(part) {
            shown.insert(key.clone());
        }
    }

    /// Whether the size of this picture is still to be told.
    #[cfg(test)]
    fn unsized_yet(&self, key: &K) -> bool {
        self.entries.get(key).is_some_and(|(_, bytes)| *bytes == 0)
    }

    /// The picture has been read, and takes this much.
    pub fn sized(&mut self, key: &K, bytes: usize) {
        if let Some(entry) = self.entries.get_mut(key) {
            self.held = self.held - entry.1 + bytes;
            entry.1 = bytes;
        }
    }

    /// Take out what has to go for the rest to fit the budget: the pictures
    /// asked for longest ago, but none that is on screen or still being read.
    pub fn surplus(&mut self) -> Vec<K> {
        if self.held <= self.budget {
            return Vec::new();
        }
        let on_screen: HashSet<&K> = self.shown.values().flatten().collect();
        let mut idle: Vec<(u64, usize, K)> = self
            .entries
            .iter()
            .filter(|(key, (_, bytes))| *bytes > 0 && !on_screen.contains(key))
            .map(|(key, (used, bytes))| (*used, *bytes, key.clone()))
            .collect();
        idle.sort_by_key(|(used, ..)| *used);
        let mut going = Vec::new();
        for (_, bytes, key) in idle {
            if self.held <= self.budget {
                break;
            }
            self.held -= bytes;
            self.entries.remove(&key);
            going.push(key);
        }
        going
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: usize = 1024 * 1024;

    /// A ledger for 3 MB, and one part of the window, "page", that says when it is drawn.
    fn ledger() -> Ledger<&'static str, &'static str> {
        let mut ledger = Ledger::new(3 * MB);
        ledger.redrawn("page");
        ledger
    }

    /// `part` draws these pictures, each of them 1 MB.
    fn draw(ledger: &mut Ledger<&'static str, &'static str>, part: &'static str, keys: &[&'static str]) {
        ledger.redrawn(part);
        for key in keys {
            ledger.asked(key, &part);
            if ledger.unsized_yet(key) {
                ledger.sized(key, MB);
            }
        }
    }

    #[test]
    fn pictures_stay_until_the_budget_is_full() {
        let mut ledger = ledger();
        draw(&mut ledger, "page", &["a", "b", "c"]);
        assert!(ledger.surplus().is_empty());
        assert_eq!(ledger.held, 3 * MB);
    }

    #[test]
    fn over_the_budget_the_ones_asked_for_longest_ago_go() {
        let mut ledger = ledger();
        draw(&mut ledger, "page", &["a", "b", "c"]);
        // Scrolled on: "a" is seen again, "b" and "c" are not.
        draw(&mut ledger, "page", &["a", "d", "e"]);
        assert_eq!(ledger.surplus(), ["b", "c"]);
        assert_eq!(ledger.held, 3 * MB);
        assert!(ledger.surplus().is_empty(), "nothing more once it fits");
    }

    #[test]
    fn what_is_on_screen_never_goes() {
        let mut ledger = ledger();
        // More on screen at once than the budget holds.
        draw(&mut ledger, "page", &["a", "b", "c", "d", "e"]);
        assert!(ledger.surplus().is_empty());
        // Another part of the window scrolls through many more while the page stands still.
        draw(&mut ledger, "queue", &["f", "g"]);
        draw(&mut ledger, "queue", &["h", "i"]);
        let mut gone = ledger.surplus();
        gone.sort();
        assert_eq!(gone, ["f", "g"], "only what the queue no longer shows");
        // The page is drawn again without two of them, and those can go.
        draw(&mut ledger, "page", &["c", "d", "e"]);
        let mut gone = ledger.surplus();
        gone.sort();
        assert_eq!(gone, ["a", "b"]);
    }

    #[test]
    fn a_picture_still_being_read_counts_nothing_and_stays() {
        let mut ledger = ledger();
        draw(&mut ledger, "page", &["a", "b", "c"]);
        ledger.redrawn("page");
        ledger.asked(&"slow", &"page");
        assert!(ledger.unsized_yet(&"slow"));
        assert!(ledger.surplus().is_empty());
        ledger.sized(&"slow", 2 * MB);
        assert_eq!(ledger.surplus(), ["a", "b"]);
        assert!(!ledger.unsized_yet(&"slow"));
    }

    #[test]
    fn a_part_that_never_says_it_is_drawn_holds_nothing_back() {
        let mut ledger = ledger();
        for key in ["a", "b", "c", "d"] {
            ledger.asked(&key, &"menu");
            ledger.sized(&key, MB);
        }
        assert_eq!(ledger.surplus(), ["a"]);
    }

    #[test]
    fn a_page_that_was_closed_holds_nothing_back() {
        let mut ledger = ledger();
        draw(&mut ledger, "page", &["a", "b", "c", "d"]);
        assert!(ledger.surplus().is_empty());
        ledger.closed(&"page");
        assert_eq!(ledger.surplus(), ["a"]);
    }
}
