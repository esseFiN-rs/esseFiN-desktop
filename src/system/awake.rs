//! The screen stays on, and the computer awake, while something plays.

use std::ffi::c_void;
use std::process::Command;
use std::time::Duration;

use essefin_engine::runtime;
use futures_channel::oneshot;
use gpui_kit::Window;
use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
use wayland_client::backend::{Backend, ObjectId};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle, delegate_noop};
use wayland_protocols::wp::idle_inhibit::zv1::client::zwp_idle_inhibit_manager_v1::ZwpIdleInhibitManagerV1;
use wayland_protocols::wp::idle_inhibit::zv1::client::zwp_idle_inhibitor_v1::ZwpIdleInhibitorV1;

use super::bus::Bus;

const SAVER: &str = "org.freedesktop.ScreenSaver";
const SAVER_PATH: &str = "/org/freedesktop/ScreenSaver";
/// X11 without a screen saver on the bus is told this often that somebody is there.
const AGAIN: Duration = Duration::from_secs(15);

/// A window of Wayland or X11, for asking about it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// Its surface.
    Wayland(usize),
    X11,
    Unknown,
}

impl Place {
    pub fn of(window: &Window) -> Self {
        match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
            Ok(RawWindowHandle::Wayland(s)) => Self::Wayland(s.surface.as_ptr() as usize),
            Ok(RawWindowHandle::Xcb(_)) => Self::X11,
            _ => Self::Unknown,
        }
    }
}

struct Held {
    /// Gone: the desktop may do as it likes again.
    _desktop: oneshot::Sender<()>,
    window: Option<(usize, Inhibitor)>,
}

#[derive(Default)]
pub struct Awake {
    bus: Option<Bus>,
    /// None: the compositor does not have it, or did not answer yet.
    idle: Option<Idle>,
    held: Option<Held>,
}

impl Awake {
    pub fn new(bus: Option<Bus>) -> Self {
        Self { bus, ..Self::default() }
    }

    pub fn use_compositor(&mut self, idle: Option<Idle>) {
        self.idle = idle;
    }

    /// Something plays in this window, or nothing does. May be said again and again.
    pub fn keep(&mut self, on: bool, window: Place) {
        let Some(bus) = self.bus.as_ref().filter(|_| on) else {
            self.held = None;
            return;
        };
        let held = self.held.get_or_insert_with(|| Held { _desktop: ask(bus.clone(), window == Place::X11), window: None });
        let Place::Wayland(surface) = window else { return };
        if held.window.as_ref().is_none_or(|(there, _)| *there != surface) {
            held.window = self.idle.as_ref().and_then(|idle| Some((surface, idle.inhibit(surface)?)));
        }
    }
}

/// Asks the screen saver to wait until the sender is dropped.
fn ask(bus: Bus, x11: bool) -> oneshot::Sender<()> {
    let (here, mut over) = oneshot::channel::<()>();
    runtime::handle().spawn(async move {
        let asked = async {
            // (It is asked by whoever is connected, for as long as they are.)
            let connection = bus.connect().await?;
            let answer = connection.call_method(Some(SAVER), SAVER_PATH, Some(SAVER), "Inhibit", &(crate::NAME, "playing")).await?;
            let cookie = answer.body().deserialize::<u32>()?;
            zbus::Result::Ok((connection, cookie))
        };
        match asked.await {
            Ok((connection, cookie)) => {
                _ = over.await;
                _ = connection.call_method(Some(SAVER), SAVER_PATH, Some(SAVER), "UnInhibit", &(cookie,)).await;
            }
            Err(e) => {
                log::debug!("no screen saver on the bus: {e}");
                if x11 {
                    let is_over = move || !matches!(over.try_recv(), Ok(None));
                    std::thread::spawn(move || still_there(AGAIN, is_over, reset));
                }
            }
        }
    });
    here
}

fn reset() -> bool {
    let done = Command::new("xdg-screensaver").arg("reset").status().is_ok_and(|status| status.success());
    if !done {
        log::warn!("the screen may go dark while a video plays: xdg-screensaver does not work here");
    }
    done
}

/// Says so at once and then this often, until it is over or cannot be said.
fn still_there(often: Duration, mut is_over: impl FnMut() -> bool, mut say: impl FnMut() -> bool) {
    const LOOK: Duration = Duration::from_millis(250);
    let mut left = Duration::ZERO;
    while !is_over() {
        if left.is_zero() {
            if !say() {
                return;
            }
            left = often;
        }
        let nap = left.min(LOOK);
        std::thread::sleep(nap);
        left -= nap;
    }
}

struct Events;

/// Of a Wayland compositor: a window that shows it keeps its screen on.
pub struct Idle {
    connection: Connection,
    manager: ZwpIdleInhibitManagerV1,
    queue: QueueHandle<Events>,
    _events: EventQueue<Events>,
}

/// The connection of the windows.
#[derive(Clone, Copy)]
pub struct Display(*mut c_void);

// SAFETY: libwayland's connection may be used from every thread.
unsafe impl Send for Display {}

impl Display {
    pub fn of(window: &Window) -> Option<Self> {
        match HasDisplayHandle::display_handle(window).map(|h| h.as_raw()) {
            Ok(RawDisplayHandle::Wayland(d)) => Some(Self(d.display.as_ptr())),
            _ => None,
        }
    }
}

impl Idle {
    /// Waits for the compositor: not on the thread of the windows, which may be the one that reads
    /// what it answers.
    ///
    /// # Safety
    /// The connection stays until this is dropped.
    pub unsafe fn find(display: Display) -> Option<Self> {
        // SAFETY: a connection that is open, says the caller. It is not closed with this.
        let connection = Connection::from_backend(unsafe { Backend::from_foreign_display(display.0.cast()) });
        let (globals, events) = registry_queue_init::<Events>(&connection).inspect_err(|e| log::warn!("the compositor: {e}")).ok()?;
        let queue = events.handle();
        let manager = globals.bind(&queue, 1..=1, ()).inspect_err(|e| log::debug!("the compositor keeps no screen on: {e}")).ok()?;
        Some(Self { connection, manager, queue, _events: events })
    }

    /// On the thread of the windows: `surface` is of one that is there.
    fn inhibit(&self, surface: usize) -> Option<Inhibitor> {
        // SAFETY: a surface of this connection, and it is not destroyed meanwhile.
        let id = unsafe { ObjectId::from_ptr(WlSurface::interface(), (surface as *mut c_void).cast()) }.ok()?;
        let surface = WlSurface::from_id(&self.connection, id).ok()?;
        let inhibitor = self.manager.create_inhibitor(&surface, &self.queue, ());
        _ = self.connection.flush();
        Some(Inhibitor(inhibitor, self.connection.clone()))
    }
}

/// The screen may go dark again when it is dropped.
struct Inhibitor(ZwpIdleInhibitorV1, Connection);

impl Drop for Inhibitor {
    fn drop(&mut self) {
        self.0.destroy();
        _ = self.1.flush();
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for Events {
    fn event(_: &mut Self, _: &WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}
delegate_noop!(Events: ZwpIdleInhibitManagerV1);
delegate_noop!(Events: ZwpIdleInhibitorV1);

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::sync::mpsc::{Receiver, channel};

    use super::*;
    use crate::system::bus::pair::{self, Saver};

    fn next(heard: &Receiver<String>) -> Option<String> {
        heard.recv_timeout(Duration::from_secs(1)).ok()
    }

    #[test]
    fn the_screen_saver_waits_while_something_plays() {
        let ((bus, ends), (tell, heard)) = (pair::bus(), channel());
        let mut awake = Awake::new(Some(bus));
        awake.keep(false, Place::Unknown);
        awake.keep(true, Place::Unknown);
        let _there = ends.next(|b| b.serve_at(SAVER_PATH, Saver(tell))).expect("a connection");
        assert_eq!(next(&heard).as_deref(), Some("esseFiN playing"));
        // Said again it is the same.
        awake.keep(true, Place::Unknown);
        assert!(heard.recv_timeout(Duration::from_millis(100)).is_err());
        awake.keep(false, Place::Unknown);
        assert_eq!(next(&heard).as_deref(), Some("over 7"));
    }

    #[test]
    fn it_ends_with_the_player() {
        let ((bus, ends), (tell, heard)) = (pair::bus(), channel());
        let mut awake = Awake::new(Some(bus));
        awake.keep(true, Place::Unknown);
        let _there = ends.next(|b| b.serve_at(SAVER_PATH, Saver(tell))).expect("a connection");
        next(&heard).unwrap();
        drop(awake);
        assert_eq!(next(&heard).as_deref(), Some("over 7"));
    }

    #[test]
    fn without_a_bus_nobody_is_asked() {
        let mut awake = Awake::new(None);
        awake.keep(true, Place::Unknown);
        assert!(awake.held.is_none());
    }

    #[test]
    fn x11_is_told_again_and_again_until_it_is_over_or_does_not_work() {
        let said = Cell::new(0);
        still_there(Duration::from_millis(2), || said.get() == 3, || {
            said.set(said.get() + 1);
            true
        });
        assert_eq!(said.get(), 3);
        still_there(Duration::from_millis(2), || said.get() == 9, || {
            said.set(said.get() + 1);
            false
        });
        assert_eq!(said.get(), 4);
    }
}
