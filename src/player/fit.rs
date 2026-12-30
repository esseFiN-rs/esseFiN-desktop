//! Kurara's measures: how large the controls are, where they begin, and which have room
//! (PLY-003 to 011 and 027).

/// The controls in a window of one size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    pub width: f32,
    pub height: f32,
    /// How large buttons, texts and bars are, beside a window of 1280 × 720.
    pub s: f32,
    /// Between the edge of the window and the ink of the first glyph.
    pub gutter: f32,
    /// No slider for the volume and no chapter.
    pub narrow: bool,
    pub tiny: bool,
}

pub const BUTTON: f32 = 44.;
const SEEK_BAR: f32 = 20.;
const ROW: f32 = 48.;
/// What slides out beside the volume button.
pub const SLIDER: f32 = 80.;

/// What a title and this computer could have in the row, besides Play, the time, Settings and Full
/// screen, which are always there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Has {
    pub tracks: bool,
    pub subtitles: bool,
    pub queue: bool,
    pub words: bool,
    pub mini: bool,
    pub reset: bool,
}

/// What of it has room.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Row {
    /// The time tells how long it is, and not only where.
    pub length: bool,
    pub tracks: bool,
    pub subtitles: bool,
    pub volume: bool,
    pub slider: bool,
    pub queue: bool,
    pub skip: bool,
    pub words: bool,
    pub mini: bool,
    pub reset: bool,
    pub chapter: bool,
}

impl Fit {
    pub fn new(width: f32, height: f32) -> Self {
        let s = (1. + ((width / 1280.).min(height / 720.) - 1.) * 0.67).clamp(1., 1.6);
        Self { width, height, s, gutter: if width < 900. { 16. } else { 24. }, narrow: width < 640., tiny: width < 480. }
    }

    pub fn button(&self) -> f32 {
        BUTTON * self.s
    }

    /// Left and right of the row of buttons: the ink stands at the gutter, not the box around it.
    pub fn row_edges(&self) -> (f32, f32) {
        ((self.gutter - 17. * self.s).max(0.), (self.gutter - 15. * self.s).max(0.))
    }

    /// Left and right of the top bar.
    pub fn top_edges(&self) -> (f32, f32) {
        ((self.gutter - 14. * self.s).max(0.), (self.gutter - 11. * self.s).max(0.))
    }

    pub fn seek_bar(&self) -> f32 {
        SEEK_BAR * self.s
    }

    pub fn row_height(&self) -> f32 {
        ROW * self.s
    }

    /// Under the row.
    pub fn foot(&self) -> f32 {
        if self.tiny { 2. } else { 6. * self.s }
    }

    /// How high the top bar is.
    pub fn top_bar(&self) -> f32 {
        16. + self.button()
    }

    /// Where the controls at the foot of the window begin.
    pub fn controls_top(&self) -> f32 {
        self.height - self.seek_bar() - self.row_height() - self.foot()
    }

    /// `time`: how wide the time is with its padding, and how wide without the length.
    pub fn row(&self, (time, short): (f32, f32), has: Has) -> Row {
        let (left, right) = self.row_edges();
        let (room, button) = (self.width - left - right, self.button());
        // Kurara's row would run out of the window from here on.
        let length = time + button * if has.tracks { 4. } else { 3. } <= room;
        let tracks = has.tracks && (length || short + button * 4. <= room);
        // Everything that stays longer is in the sum of what goes earlier.
        let mut need = time + button * if has.tracks { 4. } else { 3. };
        let mut fits = |there: bool, buttons: f32| {
            need += if there { buttons * button } else { 0. };
            there && need <= room
        };
        let subtitles = fits(has.subtitles, 1.);
        let volume = fits(true, 1.);
        let queue = fits(has.queue, 2.);
        let skip = fits(true, 2.);
        let words = fits(has.words, 1.);
        let mini = fits(has.mini, 1.);
        let reset = fits(has.reset, 1.);
        let slider = !self.narrow && need + SLIDER * self.s + 8. <= room;
        // The chapter takes what is left, if some of its name can be read there.
        let there = [has.tracks, subtitles, volume, queue, queue, skip, skip, words, mini, reset];
        let buttons = 3. + there.iter().filter(|b| **b).count() as f32;
        let chapter = !self.narrow && room - time - buttons * button >= 60. * self.s;
        Row { length, tracks, subtitles, volume, slider, queue, skip, words, mini, reset, chapter }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "12:05 / 24:10", and "12:05".
    const TIME: (f32, f32) = (101., 51.);
    const ALL: Has = Has { tracks: true, subtitles: true, queue: true, words: true, mini: true, reset: true };

    #[test]
    fn the_controls_grow_with_the_window() {
        let s = |w, h| (Fit::new(w, h).s * 100.).round() / 100.;
        assert_eq!((s(1280., 720.), s(1920., 1080.), s(2560., 1440.)), (1., 1.34, 1.6));
        // The smaller side counts, and they do not shrink.
        assert_eq!((s(3840., 720.), s(640., 360.), s(213., 120.)), (1., 1., 1.));
    }

    #[test]
    fn a_small_window_has_less_around_the_controls() {
        let f = |w: f32| (Fit::new(w, 720.).gutter, Fit::new(w, 720.).narrow, Fit::new(w, 720.).tiny);
        assert_eq!(f(900.), (24., false, false));
        assert_eq!(f(899.), (16., false, false));
        assert_eq!(f(639.), (16., true, false));
        assert_eq!(f(479.), (16., true, true));
    }

    #[test]
    fn the_ink_stands_at_the_gutter() {
        let f = Fit::new(1280., 720.);
        assert_eq!((f.row_edges(), f.top_edges()), ((7., 9.), (10., 13.)));
        let small = Fit::new(480., 360.);
        assert_eq!((small.row_edges(), small.top_edges()), ((0., 1.), (2., 5.)));
    }

    #[test]
    fn the_controls_begin_at_the_seek_bar() {
        assert_eq!(Fit::new(1280., 720.).controls_top(), 720. - 74.);
        assert_eq!(Fit::new(470., 360.).controls_top(), 360. - 70.);
    }

    /// One after the other leaves, from the least wanted to the most.
    #[test]
    fn buttons_leave_in_kuraras_order() {
        let mut left = Vec::new();
        let mut before = Fit::new(1280., 720.).row(TIME, ALL);
        assert_eq!(before, Row { length: true, tracks: true, subtitles: true, volume: true, slider: true, queue: true, skip: true, words: true, mini: true, reset: true, chapter: true });
        for width in (213..1280).rev() {
            let now = Fit::new(width as f32, 720.).row(TIME, ALL);
            for (name, was, is) in [
                ("slider", before.slider, now.slider),
                ("reset", before.reset, now.reset),
                ("mini", before.mini, now.mini),
                ("words", before.words, now.words),
                ("skip", before.skip, now.skip),
                ("queue", before.queue, now.queue),
                ("volume", before.volume, now.volume),
                ("subtitles", before.subtitles, now.subtitles),
                ("length", before.length, now.length),
                ("tracks", before.tracks, now.tracks),
            ] {
                assert!(was || !is, "{name} came back at {width}");
                if was && !is {
                    left.push(name);
                }
            }
            before = now;
        }
        assert_eq!(left, ["slider", "reset", "mini", "words", "skip", "queue", "volume", "subtitles", "length", "tracks"]);
    }

    /// Its name takes what the buttons leave, and needs enough of it to be read.
    #[test]
    fn a_chapter_needs_room() {
        let chapter = |w| Fit::new(w, 720.).row(TIME, ALL).chapter;
        assert_eq!([1280., 800., 640., 639., 400.].map(chapter), [true, true, false, false, false]);
        assert!(Fit::new(640., 720.).row(TIME, Has::default()).chapter);
    }

    #[test]
    fn what_a_title_does_not_have_takes_no_room() {
        let row = |has| Fit::new(420., 300.).row(TIME, has);
        assert!(!row(ALL).skip);
        assert!(row(Has { tracks: true, ..Default::default() }).skip);
        let plain = Fit::new(1280., 720.).row(TIME, Has::default());
        assert_eq!(plain, Row { length: true, volume: true, slider: true, skip: true, chapter: true, ..Default::default() });
    }
}
