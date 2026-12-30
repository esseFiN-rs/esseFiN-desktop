//! Sizes that change over a moment instead of at once.

use std::time::{Duration, Instant};

/// Between 0 and 1, fast at first and slower at the end.
#[derive(Clone, Copy, Debug)]
pub struct Glide {
    from: f32,
    to: f32,
    since: Option<Instant>,
    comes: Duration,
    goes: Duration,
}

impl Glide {
    pub fn new(lasts: Duration) -> Self {
        Self::uneven(lasts, lasts)
    }

    pub fn uneven(comes: Duration, goes: Duration) -> Self {
        Self { from: 0., to: 0., since: None, comes, goes }
    }

    /// It is at this end from the start.
    pub fn starts(self, on: bool) -> Self {
        Self { to: if on { 1. } else { 0. }, ..self }
    }

    fn lasts(&self) -> Duration {
        if self.to > 0. { self.comes } else { self.goes }
    }

    /// Turns to this end, from wherever it is.
    pub fn turn(&mut self, on: bool, now: Instant) {
        let to = if on { 1. } else { 0. };
        if to != self.to {
            (self.from, self.to, self.since) = (self.at(now), to, Some(now));
        }
    }

    pub fn at(&self, now: Instant) -> f32 {
        let Some(since) = self.since.filter(|_| self.moves(now)) else { return self.to };
        let part = now.saturating_duration_since(since).as_secs_f32() / self.lasts().as_secs_f32();
        self.from + (self.to - self.from) * (1. - (1. - part).powi(3))
    }

    /// Where it goes, or is.
    pub fn on(&self) -> bool {
        self.to > 0.
    }

    pub fn moves(&self, now: Instant) -> bool {
        self.since.is_some_and(|since| now.saturating_duration_since(since) < self.lasts())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_may_come_faster_than_it_goes() {
        let (start, ms) = (Instant::now(), Duration::from_millis);
        let mut g = Glide::uneven(ms(0), ms(200));
        g.turn(true, start);
        assert_eq!((g.at(start), g.moves(start)), (1., false));
        g.turn(false, start + ms(500));
        assert!(g.at(start + ms(600)) > 0. && g.moves(start + ms(600)));
        assert_eq!((g.at(start + ms(700)), g.moves(start + ms(700))), (0., false));
    }

    #[test]
    fn it_may_be_there_from_the_start() {
        let (start, g) = (Instant::now(), Glide::new(Duration::from_millis(200)));
        assert_eq!((g.starts(true).at(start), g.starts(true).moves(start)), (1., false));
        assert_eq!(g.starts(false).at(start), 0.);
    }

    #[test]
    fn it_turns_back_from_where_it_is() {
        let (start, ms) = (Instant::now(), Duration::from_millis);
        let mut g = Glide::new(ms(200));
        assert_eq!((g.at(start), g.moves(start)), (0., false));
        g.turn(true, start);
        let half = g.at(start + ms(100));
        assert!(half > 0.5 && half < 1. && g.moves(start + ms(100)));
        g.turn(false, start + ms(100));
        assert_eq!(g.at(start + ms(100)), half);
        assert_eq!((g.at(start + ms(300)), g.moves(start + ms(300))), (0., false));
    }
}
