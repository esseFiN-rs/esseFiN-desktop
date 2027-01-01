//! The picture fails, and comes back. What draws is a pretence.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use futures_channel::oneshot::Sender;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{TestAppContext, WindowId};

use super::tests::{Watching, watch};
use crate::player::Ask;
use crate::player::mini::Does;
use crate::player::video::{Pretend, Video};

/// The windows the pictures were made in, and how the last one fails.
#[derive(Clone, Default)]
struct Made {
    windows: Rc<RefCell<Vec<WindowId>>>,
    last: Rc<RefCell<Option<Sender<String>>>>,
}

/// So many of the first ones fail at once.
fn draws(w: &mut Watching, bad: usize) -> Made {
    let made = Made::default();
    let to = made.clone();
    let pretend = Pretend(Rc::new(move |window| {
        let (video, fails, problem) = Video::pretend();
        to.windows.borrow_mut().push(window.window_handle().window_id());
        match to.windows.borrow().len() <= bad {
            true => _ = fails.send("gone".into()),
            false => _ = to.last.replace(Some(fails)),
        }
        Ok((video, problem))
    }));
    let page = w.t.page.clone();
    w.t.cx.update(|_, cx| {
        cx.set_global(pretend);
        page.update(cx, |page, _| page.drawn = true);
    });
    made
}

impl Made {
    fn count(&self) -> usize {
        self.windows.borrow().len()
    }
}

impl Watching<'_> {
    fn picture(&mut self) -> bool {
        self.t.page.read_with(self.t.cx, |page, _| page.video.is_some())
    }
    fn plays_on(&mut self) {
        let page = self.t.page.clone();
        let from = page.read_with(self.t.cx, |page, _| page.position.at);
        self.t.until("the time to run", |cx| page.read_with(cx, |page, _| page.position.at > from + 0.1));
    }
}

#[gpui_kit::test]
fn a_picture_that_failed_comes_back(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    let made = draws(&mut w, 0);
    w.film(1);
    assert!(made.count() == 1 && w.picture());
    _ = made.last.take().unwrap().send("gone".into());
    w.after(150);
    assert!(made.count() == 1 && !w.picture());
    w.plays_on();
    w.after(60);
    assert!(made.count() == 2 && w.picture());
    w.after(10_000);
    assert_eq!((made.count(), w.notes()), (2, 0));
}

#[gpui_kit::test]
fn one_that_always_fails_is_tried_three_times(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    let made = draws(&mut w, 5);
    w.film(1);
    assert_eq!(made.count(), 1);
    for (ms, count) in [(210, 2), (900, 2), (110, 3), (2900, 3), (110, 4), (60_000, 4)] {
        w.after(ms);
        assert_eq!(made.count(), count, "after {ms} ms");
    }
    assert!(w.notes() == 1 && !w.picture() && w.state().open);
    w.plays_on();
    // Its button begins again: the next one fails as well, and the one after it stays.
    w.t.cx.update(|window, cx| window.click("picture-again", cx));
    w.after(1000);
    assert!(made.count() == 6 && w.picture());
    w.after(1000);
    assert_eq!(w.notes(), 0);
}

/// The film did not fail: its sound goes on, and the note says so.
#[gpui_kit::test]
fn the_note_says_what_was_lost(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    let made = draws(&mut w, 5);
    w.film(1);
    w.shrinks();
    while made.count() < 4 {
        w.after(100);
    }
    assert_eq!(w.note(), "The picture of this video was lost. The sound goes on.");
}

/// The button can be clicked while the note goes, which is gone for all others by then.
#[gpui_kit::test]
fn the_button_brings_one_picture(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    let made = draws(&mut w, 4);
    w.film(1);
    w.after(10_000);
    assert_eq!((made.count(), w.notes()), (4, 1));
    let click = |w: &mut Watching| {
        w.t.cx.update(|window, cx| window.click("picture-again", cx));
        w.t.cx.run_until_parked();
    };
    click(&mut w);
    assert!(made.count() == 5 && w.notes() == 0);
    click(&mut w);
    assert!(made.count() == 5 && w.picture());
    // Nor is there one after the film.
    _ = made.last.take().unwrap().send("gone".into());
    let made = draws(&mut w, 3);
    w.after(10_000);
    assert_eq!((made.count(), w.notes()), (3, 1));
    w.ask(Ask::Stop);
    w.closes();
    assert_eq!(w.notes(), 0);
    click(&mut w);
    assert!(made.count() == 3 && !w.picture());
}

#[gpui_kit::test]
fn a_closed_player_tries_nothing(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    let made = draws(&mut w, 1);
    w.film(1);
    w.ask(Ask::Stop);
    w.closes();
    w.after(10_000);
    assert!(made.count() == 1 && !w.picture());
    // The next film begins with a picture, and without what was said of the last one.
    let made = draws(&mut w, 4);
    w.film(2);
    w.until("the next film", |s| s.open);
    w.after(10_000);
    assert_eq!((made.count(), w.notes()), (4, 1));
    w.ask(Ask::Stop);
    w.closes();
    w.after(Duration::from_secs(1).as_millis() as u64);
    assert_eq!(w.notes(), 0);
}

/// It was sent to the small window while there was none.
#[gpui_kit::test]
fn it_comes_back_where_the_video_is(cx: &mut TestAppContext) {
    let mut w = watch(cx);
    let made = draws(&mut w, 1);
    w.film(1);
    w.shrinks();
    w.after(300);
    let windows = made.windows.borrow().clone();
    assert!(windows.len() == 2 && windows[0] != windows[1] && w.picture());
    _ = made.last.take().unwrap().send("gone".into());
    w.after(1100);
    let windows = made.windows.borrow().clone();
    assert!(windows.len() == 3 && windows[2] == windows[1]);
    // One that cannot be carried to the large window is made anew there.
    w.does(Does::Full);
    assert!(!w.picture());
    w.after(3100);
    let windows = made.windows.borrow().clone();
    assert!(windows.len() == 4 && windows[3] == windows[0] && w.picture());
}
