//! The place of the video in the window: a surface of its own under the controls, and a thread
//! that draws on it. The window never waits for that thread: it may stand still while the window
//! is hidden.

#[cfg(target_os = "macos")]
mod cgl;
#[cfg(windows)]
mod chain;
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
mod egl;
#[cfg(not(windows))]
mod seal;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use essefin_engine::video::player::Player;
use futures_channel::oneshot;
use gpui_kit::prelude::*;
use gpui_kit::*;

/// Without word of a picture it looks this often whether something changed.
const LOOK: Duration = Duration::from_millis(100);

/// What a picture failed of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// What it is drawn on is out of date, and nothing else. (On Windows mpv sees to that.)
    #[cfg_attr(windows, allow(dead_code))]
    Surface,
    /// The graphics card was lost, or it is something nobody knows of.
    Other,
}

/// What comes after a failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Then {
    /// This picture is left out. The next one has something new to be drawn on.
    Skip,
    /// The thread is over, and another one begins this much later.
    Renew(Duration),
    GiveUp,
}

/// `tries`: so often it was tried anew already.
pub fn then(fault: Fault, tries: usize) -> Then {
    const WAITS: [Duration; 3] = [Duration::from_millis(200), Duration::from_secs(1), Duration::from_secs(3)];
    match (fault, WAITS.get(tries)) {
        (_, None) => Then::GiveUp,
        (Fault::Surface, _) => Then::Skip,
        (Fault::Other, Some(wait)) => Then::Renew(*wait),
    }
}

/// How large a part of a window is, in pixels of the screen.
#[derive(Default)]
struct Size(AtomicU64);

impl Size {
    /// True: it was another one.
    fn set(&self, width: i32, height: i32) -> bool {
        let size = (width.max(0) as u64) << 32 | height.max(0) as u64;
        self.0.swap(size, Ordering::Relaxed) != size
    }
    /// None: it has none yet.
    fn get(&self) -> Option<(i32, i32)> {
        let size = self.0.load(Ordering::Relaxed);
        Some(((size >> 32) as i32, size as u32 as i32)).filter(|(w, h)| *w > 0 && *h > 0)
    }
}

/// Another part of a window to draw on, and whom to tell when a picture is there.
struct Move {
    target: Target,
    size: Arc<Size>,
    done: oneshot::Sender<anyhow::Result<()>>,
}

#[derive(Default)]
struct Shared {
    ends: AtomicBool,
    next: Mutex<Option<Move>>,
    due: Mutex<bool>,
    wake: Condvar,
}

impl Shared {
    fn wake(&self) {
        *self.due.lock().unwrap_or_else(PoisonError::into_inner) = true;
        self.wake.notify_one();
    }
    fn wait(&self) {
        let due = self.due.lock().unwrap_or_else(PoisonError::into_inner);
        let (mut due, _) = self.wake.wait_timeout_while(due, LOOK, |due| !*due).unwrap_or_else(PoisonError::into_inner);
        *due = false;
    }
    fn ends(&self) -> bool {
        self.ends.load(Ordering::Relaxed)
    }
    fn next(&self) -> MutexGuard<'_, Option<Move>> {
        self.next.lock().unwrap_or_else(PoisonError::into_inner)
    }
    /// The place it is to go to, as soon as that has a size.
    fn move_to(&self) -> Option<(Move, (i32, i32))> {
        let mut next = self.next();
        let size = next.as_ref()?.size.get()?;
        Some((next.take()?, size))
    }
}

/// A part of a window that belongs to the video.
#[derive(Clone)]
pub struct Spot {
    surface: WindowCompositionSurface,
    window: AnyWindowHandle,
    size: Arc<Size>,
    shared: Arc<Shared>,
}

impl Spot {
    fn new(shared: Arc<Shared>, window: &mut Window, cx: &mut App) -> anyhow::Result<(Self, Target)> {
        let surface = window.enable_window_composition()?.create_native_surface()?;
        match target(&surface, window, cx) {
            Ok(target) => Ok((Self { surface, window: window.window_handle(), size: Arc::default(), shared }, target)),
            Err(e) => {
                window.enable_window_composition()?.remove_surface(surface.id())?;
                Err(e)
            }
        }
    }

    /// What it fills. The controls come after it, deferred: then they are over it.
    pub fn place(&self) -> impl IntoElement + use<> {
        let (surface, size, shared) = (self.surface.clone(), self.size.clone(), self.shared.clone());
        canvas(
            move |bounds, window, _| {
                let scale = window.scale_factor();
                let at = bounds.map(|v| DevicePixels((f32::from(v) * scale).round() as i32));
                match surface.platform_surface().and_then(|s| s.set_bounds(at)) {
                    Ok(()) if size.set(at.size.width.0, at.size.height.0) => shared.wake(),
                    Ok(()) => {}
                    Err(e) => log::warn!("the video has no place: {e:#}"),
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full()
    }

    /// It will be as large as this window. (Else it waits until that is drawn.)
    pub fn assume(&self, window: &Window) {
        let size = window.viewport_size().to_device_pixels(window.scale_factor());
        if self.size.set(size.width.0, size.height.0) {
            self.shared.wake();
        }
    }

    /// Takes it out of its window. Nothing may be drawn on it any more.
    fn remove(self, cx: &mut App) {
        // (Its window may be gone, and it with it.)
        _ = self.window.update(cx, |_, window, _| {
            if let Err(e) = window.enable_window_composition().and_then(|c| c.remove_surface(self.surface.id())) {
                log::warn!("the video's place stays: {e:#}");
            }
        });
    }
}

pub struct Video {
    /// Its places. There are two while it moves; the last one is the newest.
    spots: Rc<RefCell<Vec<Spot>>>,
    shared: Arc<Shared>,
    /// Comes when nothing is drawn any more.
    over: Option<oneshot::Receiver<()>>,
}

impl Video {
    /// It, and the word that it failed later on.
    pub fn new(player: &Player, window: &mut Window, cx: &mut App) -> anyhow::Result<(Self, oneshot::Receiver<String>)> {
        #[cfg(test)]
        if let Some(Pretend(made)) = cx.try_global::<Pretend>().cloned() {
            return made(window);
        }
        let shared = Arc::<Shared>::default();
        let (spot, target) = Spot::new(shared.clone(), window, cx)?;
        let (done, over) = oneshot::channel();
        let (failed, problem) = oneshot::channel();
        let (player, on, size) = (player.clone(), shared.clone(), spot.size.clone());
        std::thread::Builder::new().name("essefin-video".into()).spawn(move || {
            if let Err(e) = draw(&player, target, size, &on) {
                _ = failed.send(format!("{e:#}"));
            }
            // Whoever waits for a move hears that there is none.
            on.next().take();
            _ = done.send(());
        })?;
        Ok((Self { spots: Rc::new(RefCell::new(vec![spot])), shared, over: Some(over) }, problem))
    }

    pub fn spot(&self) -> Option<Spot> {
        self.spots.borrow().last().cloned()
    }

    /// Goes on in this window, without a gap: the old place shows its last picture until the new one
    /// has the next. For that the new place has to be drawn. The answer comes when it is over; after
    /// a failure it is still where it was. `within`: later than that it stays.
    pub fn go(&self, within: Option<Duration>, window: &mut Window, cx: &mut App) -> anyhow::Result<(Spot, Task<anyhow::Result<()>>)> {
        let (spot, target) = Spot::new(self.shared.clone(), window, cx)?;
        let (done, answer) = oneshot::channel();
        let spots = self.spots.clone();
        let old = spots.borrow().last().cloned();
        spots.borrow_mut().push(spot.clone());
        *self.shared.next() = Some(Move { target, size: spot.size.clone(), done });
        self.shared.wake();
        if let Some(within) = within {
            let (shared, size) = (self.shared.clone(), spot.size.clone());
            cx.spawn(async move |cx| {
                cx.background_executor().timer(within).await;
                shared.next().take_if(|m| Arc::ptr_eq(&m.size, &size));
            })
            .detach();
        }
        let new = spot.clone();
        let task = cx.spawn(async move |cx| {
            let went = answer.await.unwrap_or_else(|_| Err(anyhow::anyhow!("it was not drawn in time")));
            let left = if went.is_ok() { old } else { Some(new) };
            if let Some(left) = left {
                let count = spots.borrow().len();
                spots.borrow_mut().retain(|s| !Arc::ptr_eq(&s.size, &left.size));
                if spots.borrow().len() < count {
                    cx.update(|cx| left.remove(cx));
                }
            }
            went
        });
        Ok((spot, task))
    }

    /// Takes it out of its window as soon as nothing is drawn on it any more.
    pub fn end(mut self, cx: &mut App) {
        let Some(over) = self.over.take() else { return };
        self.shared.ends.store(true, Ordering::Relaxed);
        self.shared.wake();
        // (A move that was asked for after the last picture: nobody else would answer it.)
        self.shared.next().take();
        let spots = self.spots.clone();
        cx.spawn(async move |cx| {
            _ = over.await;
            cx.update(|cx| spots.take().into_iter().for_each(|spot| spot.remove(cx)));
        })
        .detach();
    }
}

/// What is made instead in a test, where there is nothing to draw on.
#[cfg(test)]
#[derive(Clone)]
pub struct Pretend(pub Rc<dyn Fn(&Window) -> Made>);

/// What [Video::new] says.
#[cfg(test)]
type Made = anyhow::Result<(Video, oneshot::Receiver<String>)>;

#[cfg(test)]
impl Global for Pretend {}

#[cfg(test)]
impl Video {
    /// It is nowhere. It fails when that is said.
    pub fn pretend() -> (Self, oneshot::Sender<String>, oneshot::Receiver<String>) {
        let (fails, problem) = oneshot::channel();
        (Self { spots: Rc::default(), shared: Arc::default(), over: None }, fails, problem)
    }
}

impl std::ops::Drop for Video {
    /// The window goes with it. What is drawn on is there until this is over.
    fn drop(&mut self) {
        self.shared.ends.store(true, Ordering::Relaxed);
        self.shared.wake();
        let Some(mut over) = self.over.take() else { return };
        for _ in 0..200 {
            if !matches!(over.try_recv(), Ok(None)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        log::warn!("the video was still drawn when its window went");
    }
}

#[cfg(target_os = "macos")]
pub use cgl::options;
#[cfg(target_os = "macos")]
use cgl::{Gl, Target, target};
#[cfg(windows)]
use chain::{Target, draw, target};
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
use egl::{Gl, Target};

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
fn target(surface: &WindowCompositionSurface, window: &Window, _: &mut App) -> anyhow::Result<egl::Target> {
    use raw_window_handle::{HasDisplayHandle, RawDisplayHandle, RawWindowHandle};
    let display = HasDisplayHandle::display_handle(window).map_err(|e| anyhow::anyhow!("no display: {e}"))?.as_raw();
    let handle = surface.platform_surface()?.platform_handle()?;
    match (display, handle.downcast_ref::<RawWindowHandle>()) {
        (RawDisplayHandle::Wayland(d), Some(RawWindowHandle::Wayland(s))) => {
            Ok(egl::Target::Wayland { display: d.display.as_ptr(), surface: s.surface.as_ptr() })
        }
        (RawDisplayHandle::Xcb(d), Some(RawWindowHandle::Xcb(s))) => {
            let connection = d.connection.ok_or_else(|| anyhow::anyhow!("no connection to X11"))?.as_ptr();
            Ok(egl::Target::Xcb { connection, screen: d.screen, window: s.window.get(), visual: s.visual_id.map(|v| v.get()) })
        }
        (display, _) => anyhow::bail!("no video on {display:?}"),
    }
}

/// The program draws, with mpv's calls for that.
#[cfg(not(windows))]
fn draw(player: &Player, mut target: Target, mut place: Arc<Size>, shared: &Arc<Shared>) -> anyhow::Result<()> {
    let mut told = None;
    let mut size = loop {
        if let Some((m, _)) = shared.move_to() {
            (target, place, told) = (m.target, m.size, Some(m.done));
        }
        match place.get() {
            _ if shared.ends() => return Ok(()),
            Some(size) => break size,
            None => shared.wait(),
        }
    };
    let system = target.system();
    // SAFETY: `Video` keeps the surface, and the window its connection, until this thread is over.
    let mut gl = unsafe { Gl::new(target, size)? };
    let due = shared.clone();
    // SAFETY: as above.
    let screen = unsafe { player.screen(system, gl.address(), move || due.wake())? };
    let mut new = true;
    let mut old = None;
    let mut skipped = 0;
    while !shared.ends() {
        if let Some((m, there)) = shared.move_to() {
            // SAFETY: the place it came from is taken away only after the answer.
            match unsafe { gl.turn(m.target, there) } {
                Ok(before) => {
                    (old, told) = (Some(before), Some(m.done));
                    (place, size, new) = (m.size, there, true);
                }
                Err(e) => _ = m.done.send(Err(e)),
            }
        }
        if let Some(now) = place.get().filter(|now| *now != size) {
            (size, new) = (now, true);
            gl.resize(size);
        }
        if screen.frame_waits() || new {
            new = false;
            screen.render(gl.framebuffer()?, size.0, size.1)?;
            if !gl.swap()? {
                anyhow::ensure!(then(Fault::Surface, skipped) == Then::Skip, "what it is drawn on is out of date again and again");
                (skipped, new) = (skipped + 1, true);
                continue;
            }
            skipped = 0;
            screen.swapped();
            drop(old.take());
            if let Some(told) = told.take() {
                _ = told.send(Ok(()));
            }
        }
        shared.wait();
    }
    // Before the context it draws with.
    drop(screen);
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{Fault, Then, then};

    #[test]
    fn a_surface_is_made_anew_and_all_of_it_later_and_later() {
        assert_eq!([0, 1, 2, 3, 9].map(|tries| then(Fault::Surface, tries)), [Then::Skip, Then::Skip, Then::Skip, Then::GiveUp, Then::GiveUp]);
        let later = |ms| Then::Renew(Duration::from_millis(ms));
        assert_eq!([0, 1, 2, 3, 9].map(|tries| then(Fault::Other, tries)), [later(200), later(1000), later(3000), Then::GiveUp, Then::GiveUp]);
    }
}
