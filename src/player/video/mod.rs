//! The place of the video in the window: a surface of its own under the controls, and a thread
//! that draws on it. The window never waits for that thread: it may stand still while the window
//! is hidden.

#[cfg(windows)]
mod chain;
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
mod egl;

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
        let spots = self.spots.clone();
        cx.spawn(async move |cx| {
            _ = over.await;
            cx.update(|cx| spots.take().into_iter().for_each(|spot| spot.remove(cx)));
        })
        .detach();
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

#[cfg(windows)]
use chain::{Target, draw, target};
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
use egl::Target;
#[cfg(not(any(windows, target_os = "linux", target_os = "freebsd")))]
type Target = ();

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

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
fn draw(player: &Player, mut target: Target, mut place: Arc<Size>, shared: &Arc<Shared>) -> anyhow::Result<()> {
    use essefin_engine::video::player::WindowSystem;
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
    // SAFETY: `Video` keeps the surface, and the window its connection, until this thread is over.
    let mut egl = unsafe { egl::Egl::new(target, size)? };
    let system = match target {
        Target::Wayland { display, .. } => WindowSystem::Wayland(display),
        // (mpv knows only the other kind of connection.)
        Target::Xcb { .. } => WindowSystem::Unknown,
    };
    let due = shared.clone();
    // SAFETY: as above.
    let screen = unsafe { player.screen(system, egl.address(), move || due.wake())? };
    let mut new = true;
    let mut old = None;
    while !shared.ends() {
        if let Some((m, there)) = shared.move_to() {
            // SAFETY: the place it came from is taken away only after the answer.
            match unsafe { egl.turn(m.target, there) } {
                Ok(before) => {
                    (old, told) = (Some(before), Some(m.done));
                    (place, size, new) = (m.size, there, true);
                }
                Err(e) => _ = m.done.send(Err(e)),
            }
        }
        if let Some(now) = place.get().filter(|now| *now != size) {
            (size, new) = (now, true);
            egl.resize(size);
        }
        if screen.frame_waits() || new {
            new = false;
            screen.render(0, size.0, size.1)?;
            egl.swap()?;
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

#[cfg(not(any(windows, target_os = "linux", target_os = "freebsd")))]
fn target(_: &WindowCompositionSurface, _: &Window, _: &mut App) -> anyhow::Result<()> {
    anyhow::bail!("esseFiN shows videos on Linux and Windows only so far")
}

#[cfg(not(any(windows, target_os = "linux", target_os = "freebsd")))]
fn draw(_: &Player, _: (), _: Arc<Size>, _: &Arc<Shared>) -> anyhow::Result<()> {
    Ok(())
}
