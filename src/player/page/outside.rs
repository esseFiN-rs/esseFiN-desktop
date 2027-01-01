//! What the desktop has to do with the player: its panels and media keys, and that the screen stays
//! on while something plays.

use gpui_kit::*;

use super::PlayerPage;
use crate::system::Bus;
use crate::system::media::Command;

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
pub(super) struct Outside {
    mpris: Option<crate::system::mpris::Mpris>,
    awake: crate::system::awake::Awake,
    /// The address of the picture of what plays, and its file as soon as that is there.
    picture: (Option<String>, Option<std::path::PathBuf>),
    _fetch: Task<()>,
    _tasks: [Task<()>; 2],
}

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
impl Outside {
    pub fn new(bus: Option<Bus>, window: &mut Window, cx: &mut Context<PlayerPage>) -> Self {
        use crate::system::awake::{Awake, Display, Idle};
        use crate::system::mpris::Mpris;
        let display = Display::of(window).filter(|_| bus.is_some());
        let (mpris, commands) = bus.clone().map(Mpris::new).unzip();
        let commanded = cx.spawn_in(window, async move |this, cx| {
            let Some(mut commands) = commands else { return };
            while let Ok(command) = commands.recv().await {
                if this.update_in(cx, |this, window, cx| this.commanded(command, window, cx)).is_err() {
                    break;
                }
            }
        });
        // SAFETY: the windows, and this with them, are gone before their connection is.
        let found = cx.background_spawn(async move { display.and_then(|display| unsafe { Idle::find(display) }) });
        let looked = cx.spawn_in(window, async move |this, cx| {
            let idle = found.await;
            _ = this.update_in(cx, |this, window, cx| {
                this.outside.awake.use_compositor(idle);
                this.tell_outside(window, cx);
            });
        });
        Self { mpris, awake: Awake::new(bus), picture: (None, None), _fetch: Task::ready(()), _tasks: [commanded, looked] }
    }
}

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
impl PlayerPage {
    /// What it does now. May be said as often as one likes.
    pub(super) fn tell_outside(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use crate::system::awake::Place;
        use crate::system::media::Shown;
        self.fetch_outside(window, cx);
        let small = self.small.as_ref().filter(|s| s.there).map(|s| s.window);
        let place = match small {
            Some(small) => small.update(cx, |_, window, _| Place::of(window)).unwrap_or(Place::Unknown),
            None => Place::of(window),
        };
        self.outside.awake.keep(self.runs(), place);
        if let Some(mpris) = &self.outside.mpris {
            mpris.show(Shown::of(&self.state, self.outside.picture.1.clone(), window.is_fullscreen()));
        }
    }

    /// The time runs.
    pub(super) fn tell_time(&self) {
        if let Some(mpris) = &self.outside.mpris {
            mpris.at(self.position.at);
        }
    }

    /// The desktop cannot ask the server for the picture: it gets a file.
    fn fetch_outside(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use essefin_engine::jellyfin::images::MEDIA_IMAGE_WIDTH;

        use crate::look::pictures::{Gallery, Source};
        let url = self.state.playing.as_ref().and_then(|p| p.picture.clone());
        if self.outside.mpris.is_none() || url == self.outside.picture.0 {
            return;
        }
        self.outside.picture = (url.clone(), None);
        self.outside._fetch = Task::ready(());
        let Some((client, url)) = self.here.client.clone().zip(url) else { return };
        let file = Gallery::file(Source { client, url, width: MEDIA_IMAGE_WIDTH }, cx);
        self.outside._fetch = cx.spawn_in(window, async move |this, cx| {
            let file = file.await;
            _ = this.update_in(cx, |this, window, cx| {
                this.outside.picture.1 = file;
                this.tell_outside(window, cx);
            });
        });
    }
}

/// On other systems it is only the screen.
#[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
pub(super) struct Outside {
    awake: crate::system::power::Awake,
}

#[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
impl Outside {
    pub fn new(_: Option<Bus>, _: &mut Window, _: &mut Context<PlayerPage>) -> Self {
        Self { awake: Default::default() }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
impl PlayerPage {
    /// What it does now. May be said as often as one likes.
    pub(super) fn tell_outside(&mut self, _: &mut Window, _: &mut Context<Self>) {
        self.outside.awake.keep(self.runs());
    }

    pub(super) fn tell_time(&self) {}
}

impl PlayerPage {
    /// The screen is to stay on for it. (While it asks something, nobody may be there.)
    fn runs(&self) -> bool {
        self.state.playing.is_some() && !self.state.paused && self.state.question.is_none()
    }

    /// Of the desktop, or of a media key.
    pub fn commanded(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        let p = &self.player;
        match command {
            Command::Play => p.set_paused(false),
            Command::Pause => p.set_paused(true),
            Command::PlayPause => p.play_pause(false),
            Command::Stop => {
                crate::look::wait::stops(cx);
                p.stop();
            }
            Command::Next => p.next_track(),
            Command::Previous => p.previous_track(),
            Command::Forward => p.skip(1),
            Command::Rewind => p.skip(-1),
            Command::SeekTo(at) => p.seek(at),
            Command::Volume(percent) => p.set_volume(percent),
            Command::Speed(speed) => p.set_speed(speed),
            Command::Repeat(mode) => p.set_repeat(mode),
            Command::Shuffle(on) => {
                use essefin_engine::video::queue::ShuffleMode;
                p.set_shuffle(if on { ShuffleMode::Shuffle } else { ShuffleMode::Sorted });
            }
            Command::Raise => window.activate_window(),
            Command::Fullscreen(on) if on != window.is_fullscreen() => {
                self.grow(true, window, cx);
                self.fullscreen(window, cx);
            }
            Command::Fullscreen(_) => {}
        }
    }
}
