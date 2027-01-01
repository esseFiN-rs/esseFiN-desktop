//! The picture of the video: how it is made, and how it comes back after a failure. The sound goes on
//! meanwhile.

use std::time::{Duration, Instant};

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::Button;
use gpui_kit::component::notification::Notification;
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::super::video::{Fault, Then, Video, then};
use super::PlayerPage;
use crate::words::tr;

/// After a picture that stood this long it is counted from the beginning.
const STOOD: Duration = Duration::from_secs(60);

/// How often the picture was made anew, and since when there is one.
#[derive(Default)]
pub(super) struct Tries {
    count: usize,
    since: Option<Instant>,
}

impl Tries {
    fn made(&mut self, now: Instant) {
        self.since = Some(now);
    }

    /// How long to wait before the next one. None: that was often enough.
    fn failed(&mut self, now: Instant) -> Option<Duration> {
        if self.since.take().is_some_and(|since| now.duration_since(since) >= STOOD) {
            self.count = 0;
        }
        let Then::Renew(wait) = then(Fault::Other, self.count) else { return None };
        self.count += 1;
        Some(wait)
    }
}

/// The note that there is no picture.
struct NoPicture;

impl PlayerPage {
    /// Into the window the video is in.
    pub(super) fn bring_picture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // (The button of the note can be clicked until that is gone: twice, or after the film.)
        if self.video.is_some() || !self.state.open {
            return;
        }
        let player = self.player.clone();
        let small = self.small.as_ref().filter(|s| s.there).map(|s| (s.window, s.view.clone()));
        let made = match &small {
            Some((into, _)) => into.update(cx, |_, window, cx| Video::new(&player, window, cx)).and_then(|made| made),
            None => Video::new(&player, window, cx),
        };
        let (video, problem) = match made {
            Ok(made) => made,
            Err(e) => return self.picture_failed(&format!("{e:#}"), window, cx),
        };
        match small {
            Some((_, view)) => view.update(cx, |m, cx| m.carry(video.spot(), cx)),
            None => self.spot = video.spot(),
        }
        self.video = Some(video);
        self.tries.made(Instant::now());
        self._picture = cx.spawn_in(window, async move |this, cx| {
            if let Ok(why) = problem.await {
                _ = this.update_in(cx, |this, window, cx| this.picture_failed(&why, window, cx));
            }
        });
        cx.notify();
    }

    /// It is tried again by itself, a few times.
    pub(super) fn picture_failed(&mut self, why: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.spot = None;
        if let Some(small) = &self.small {
            small.view.update(cx, |m, cx| m.carry(None, cx));
        }
        if let Some(video) = self.video.take() {
            video.end(cx);
        }
        cx.notify();
        let Some(wait) = self.tries.failed(Instant::now()) else { return self.no_picture(why, window, cx) };
        log::warn!("the video is not drawn, the next try is in {wait:?}: {why}");
        self._picture = cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(wait).await;
            _ = this.update_in(cx, |this, window, cx| this.bring_picture(window, cx));
        });
    }

    /// The note stays: its button is the way back to the picture.
    fn no_picture(&mut self, why: &str, window: &mut Window, cx: &mut Context<Self>) {
        log::error!("the video cannot be shown: {why}");
        let text = tr("PlaybackError.PLAYER_ERROR");
        self.say_small(&text, cx);
        let page = cx.weak_entity();
        let note = Notification::error(text).id::<NoPicture>().action(move |_, _, cx| {
            let page = page.clone();
            Button::new("picture-again").label(tr("Retry")).on_click(cx.listener(move |note, _, window, cx| {
                note.dismiss(window, cx);
                _ = page.update(cx, |page, cx| {
                    page.tries = Tries::default();
                    page.bring_picture(window, cx);
                });
            }))
        });
        self.note(note, window, cx);
    }

    /// The video is over: nothing is tried any more.
    pub(super) fn forget_picture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self._picture = Task::ready(());
        self.tries = Tries::default();
        window.remove_notification::<NoPicture>(cx);
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::Tries;

    #[test]
    fn a_picture_that_stood_for_a_minute_counts_anew() {
        let (mut tries, start) = (Tries::default(), Instant::now());
        let at = |secs| start + Duration::from_secs(secs);
        let mut fails = |made, failed| {
            tries.made(at(made));
            tries.failed(at(failed)).map(|wait| wait.as_millis())
        };
        assert_eq!([fails(0, 1), fails(1, 5), fails(6, 7), fails(10, 11)], [Some(200), Some(1000), Some(3000), None]);
        assert_eq!([fails(20, 79), fails(80, 140), fails(141, 142)], [None, Some(200), Some(1000)]);
        // One that was not even made did not stand.
        assert_eq!(tries.failed(at(900)).map(|wait| wait.as_millis()), Some(3000));
    }
}
