//! Which page is shown, and the ones to go back to.

use std::collections::VecDeque;

use essefin_engine::jellyfin::route::{PrefsPage, Route};

pub const HOME: Route = Route::Home { tab: 0 };
pub const FAVOURITES: Route = Route::Home { tab: 1 };
pub const SETTINGS: Route = Route::Prefs(PrefsPage::Display { user_id: None });

/// Steps back that are kept.
const MOST: usize = 100;

pub struct Places {
    now: Route,
    before: VecDeque<Route>,
    after: Vec<Route>,
}

impl Default for Places {
    fn default() -> Self {
        Self { now: HOME, before: VecDeque::new(), after: Vec::new() }
    }
}

impl Places {
    pub fn now(&self) -> &Route {
        &self.now
    }

    /// False when that page is shown already.
    pub fn go(&mut self, to: Route) -> bool {
        if to == self.now {
            return false;
        }
        if self.before.len() == MOST {
            self.before.pop_front();
        }
        self.after.clear();
        self.before.push_back(std::mem::replace(&mut self.now, to));
        true
    }

    /// The page one came from.
    pub fn before(&self) -> Option<&Route> {
        self.before.back()
    }

    /// The page that is shown is another one now. Back leads where it led.
    pub fn became(&mut self, new: Route) {
        self.now = new;
        self.no_steps_that_do_nothing();
    }

    /// Another page in the place of this one, everywhere it stands.
    pub fn replace(&mut self, old: &Route, new: &Route) {
        let all = std::iter::once(&mut self.now).chain(&mut self.before).chain(&mut self.after);
        all.filter(|page| *page == old).for_each(|page| *page = new.clone());
        self.no_steps_that_do_nothing();
    }

    fn no_steps_that_do_nothing(&mut self) {
        let mut last = None;
        self.before.retain(|page| last.replace(page.clone()).as_ref() != Some(page));
        while self.before.back() == Some(&self.now) {
            self.before.pop_back();
        }
        // (Those ahead stand the other way round: the next one is the last.)
        self.after.dedup();
        while self.after.last() == Some(&self.now) {
            self.after.pop();
        }
    }

    /// False when nobody went back.
    pub fn forward(&mut self) -> bool {
        let after = self.after.pop();
        after.map(|page| self.before.push_back(std::mem::replace(&mut self.now, page))).is_some()
    }

    /// False when there is nowhere to go back to.
    pub fn back(&mut self) -> bool {
        let before = self.before.pop_back();
        before.map(|page| self.after.push(std::mem::replace(&mut self.now, page))).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(n: usize) -> Route {
        Route::NotFound(n.to_string())
    }

    #[test]
    fn forward_goes_where_back_came_from() {
        let mut p = Places::default();
        assert!(!p.forward());
        p.go(page(1));
        p.go(page(2));
        assert!(!p.forward());
        assert!(p.back() && p.back());
        assert!(p.forward());
        assert_eq!(*p.now(), page(1));
        // Another way: what was ahead is not any more.
        p.go(page(3));
        assert!(!p.forward());
        assert!(p.back());
        assert_eq!(*p.now(), page(1));
    }

    #[test]
    fn back_goes_the_way_one_came() {
        let mut p = Places::default();
        assert!(!p.back());
        assert!(p.go(FAVOURITES) && p.go(page(1)));
        assert!(p.back());
        assert_eq!(p.now(), &FAVOURITES);
        assert!(p.back());
        assert_eq!(p.now(), &HOME);
        assert!(!p.back());
    }

    #[test]
    fn the_page_that_is_shown_is_not_gone_to_again() {
        let mut p = Places::default();
        assert!(!p.go(HOME) && !p.back());
        p.go(page(1));
        assert!(!p.go(page(1)));
        p.back();
        assert_eq!(p.now(), &HOME);
    }

    #[test]
    fn another_page_takes_the_place_of_one() {
        let mut p = Places::default();
        for n in [1, 2, 1, 3] {
            p.go(page(n));
        }
        p.back();
        // 1 becomes 2: what was 1, 2, 1 is one step now.
        p.replace(&page(1), &page(2));
        assert_eq!(p.now(), &page(2));
        assert!(p.forward());
        assert_eq!(p.now(), &page(3));
        assert!(p.back() && p.back());
        assert_eq!(p.now(), &HOME);
        assert!(!p.back());
        // The one ahead as well.
        p.replace(&page(2), &HOME);
        assert!(p.forward());
        assert_eq!(p.now(), &page(3));
    }

    #[test]
    fn a_page_becomes_another_one_only_where_it_is_shown() {
        let mut p = Places::default();
        for n in [1, 2, 1] {
            p.go(page(n));
        }
        p.became(page(3));
        assert_eq!((p.now(), p.before()), (&page(3), Some(&page(2))));
        p.became(page(2));
        assert_eq!((p.now(), p.before()), (&page(2), Some(&page(1))));
    }

    #[test]
    fn an_evening_of_browsing_does_not_pile_up() {
        let mut p = Places::default();
        (0..10_000).for_each(|n| assert!(p.go(page(n))));
        let mut steps = 0;
        while p.back() {
            steps += 1;
        }
        assert_eq!(steps, 100);
        assert_eq!(p.now(), &page(9_899));
    }
}
