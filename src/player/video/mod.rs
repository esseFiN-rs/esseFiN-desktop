//! The place of the video in the window: a surface of its own under the controls, and a thread
//! that draws on it. The window never waits for that thread: it may stand still while the window
//! is hidden.

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
mod egl;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

use essefin_engine::video::player::Player;
use futures_channel::oneshot;
use gpui_kit::prelude::*;
use gpui_kit::*;

/// Without word of a picture it looks this often whether something changed.
const LOOK: Duration = Duration::from_millis(100);

#[derive(Default)]
struct Shared {
    /// In pixels of the screen: width in the upper half, height in the lower.
    size: AtomicU64,
    ends: AtomicBool,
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
    fn resize(&self, width: i32, height: i32) {
        let size = (width.max(0) as u64) << 32 | height.max(0) as u64;
        if self.size.swap(size, Ordering::Relaxed) != size {
            self.wake();
        }
    }
    /// None: it has no size yet.
    fn size(&self) -> Option<(i32, i32)> {
        let size = self.size.load(Ordering::Relaxed);
        Some(((size >> 32) as i32, size as u32 as i32)).filter(|(w, h)| *w > 0 && *h > 0)
    }
    fn ends(&self) -> bool {
        self.ends.load(Ordering::Relaxed)
    }
}

pub struct Video {
    surface: WindowCompositionSurface,
    shared: Arc<Shared>,
    /// Comes when nothing is drawn any more.
    over: Option<oneshot::Receiver<()>>,
}

impl Video {
    /// It, and the word that it failed later on.
    pub fn new(player: &Player, window: &mut Window) -> anyhow::Result<(Self, oneshot::Receiver<String>)> {
        let surface = window.enable_window_composition()?.create_native_surface()?;
        let target = match target(&surface, window) {
            Ok(target) => target,
            Err(e) => {
                window.enable_window_composition()?.remove_surface(surface.id())?;
                return Err(e);
            }
        };
        let shared = Arc::<Shared>::default();
        let (done, over) = oneshot::channel();
        let (failed, problem) = oneshot::channel();
        let (player, on) = (player.clone(), shared.clone());
        std::thread::Builder::new().name("essefin-video".into()).spawn(move || {
            if let Err(e) = draw(&player, target, &on) {
                _ = failed.send(format!("{e:#}"));
            }
            _ = done.send(());
        })?;
        Ok((Self { surface, shared, over: Some(over) }, problem))
    }

    /// What it fills. The controls come after it, deferred: then they are over it.
    pub fn place(&self) -> impl IntoElement + use<> {
        let (surface, shared) = (self.surface.clone(), self.shared.clone());
        canvas(
            move |bounds, window, _| {
                let scale = window.scale_factor();
                let at = bounds.map(|v| DevicePixels((f32::from(v) * scale).round() as i32));
                match surface.platform_surface().and_then(|s| s.set_bounds(at)) {
                    Ok(()) => shared.resize(at.size.width.0, at.size.height.0),
                    Err(e) => log::warn!("the video has no place: {e:#}"),
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full()
    }

    /// Takes it out of the window as soon as nothing is drawn on it any more.
    pub fn end(mut self, window: &mut Window, cx: &mut App) {
        let Some(over) = self.over.take() else { return };
        self.shared.ends.store(true, Ordering::Relaxed);
        self.shared.wake();
        window
            .spawn(cx, async move |cx| {
                _ = over.await;
                _ = cx.update(|window, _| {
                    if let Err(e) = window.enable_window_composition().and_then(|c| c.remove_surface(self.surface.id())) {
                        log::warn!("the video's place stays: {e:#}");
                    }
                });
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

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
fn target(surface: &WindowCompositionSurface, window: &Window) -> anyhow::Result<egl::Target> {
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
fn draw(player: &Player, target: egl::Target, shared: &Arc<Shared>) -> anyhow::Result<()> {
    use essefin_engine::video::player::WindowSystem;
    let mut size = loop {
        match shared.size() {
            _ if shared.ends() => return Ok(()),
            Some(size) => break size,
            None => shared.wait(),
        }
    };
    // SAFETY: `Video` keeps the surface, and the window its connection, until this thread is over.
    let egl = unsafe { egl::Egl::new(target, size)? };
    let system = match target {
        egl::Target::Wayland { display, .. } => WindowSystem::Wayland(display),
        // (mpv knows only the other kind of connection.)
        egl::Target::Xcb { .. } => WindowSystem::Unknown,
    };
    let due = shared.clone();
    // SAFETY: as above.
    let screen = unsafe { player.screen(system, egl.address(), move || due.wake())? };
    let mut new = true;
    while !shared.ends() {
        if let Some(now) = shared.size().filter(|now| *now != size) {
            (size, new) = (now, true);
            egl.resize(size);
        }
        if screen.frame_waits() || new {
            new = false;
            screen.render(0, size.0, size.1)?;
            egl.swap()?;
            screen.swapped();
        }
        shared.wait();
    }
    // Before the context it draws with.
    drop(screen);
    Ok(())
}

#[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
fn target(_: &WindowCompositionSurface, _: &Window) -> anyhow::Result<()> {
    anyhow::bail!("esseFiN shows videos on Linux only so far")
}

#[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
fn draw(_: &Player, _: (), _: &Arc<Shared>) -> anyhow::Result<()> {
    Ok(())
}
