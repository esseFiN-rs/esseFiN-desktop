//! X11 has no layers over the display. Its window manager is asked to keep the small window above
//! the others, out of the task bar and the window switcher, and to put it where it stood last time.

use essefin_engine::video::player::Display;
use gpui_kit::*;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ClientMessageEvent, ConfigureWindowAux, ConnectionExt, EventMask};
use x11rb::wrapper::ConnectionExt as _;

use crate::system::screens::{Place, Screens};

/// Two of them go into one message.
const STATES: [[&str; 2]; 2] =
    [["_NET_WM_STATE_ABOVE", "_KDE_NET_WM_STATE_SKIP_SWITCHER"], ["_NET_WM_STATE_SKIP_TASKBAR", "_NET_WM_STATE_SKIP_PAGER"]];

fn x11(window: &Window) -> Option<u32> {
    match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Xcb(handle)) => Some(handle.window.get()),
        _ => None,
    }
}

/// What changes the screens for a film, where programs may.
pub(super) fn screens(window: &Window, at: &Place) -> Option<Box<dyn Display>> {
    x11(window)?;
    Some(Box::new(Screens::of_x11(at.clone())?))
}

/// Asks for it, without waiting for the answer. Windows that are not X11's stay as they are.
pub(super) fn keep(window: &Window, at: Point<Pixels>, cx: &App) {
    let Some(id) = x11(window) else { return };
    let at = at.map(|v| (f32::from(v) * window.scale_factor()).round() as i32);
    cx.background_spawn(async move {
        if let Err(e) = ask(id, at) {
            log::warn!("the small window is not kept above the others: {e:#}");
        }
    })
    .detach();
}

/// (A connection of its own: GPUI's is not to be had.)
fn ask(window: u32, at: Point<i32>) -> anyhow::Result<()> {
    const ADD: u32 = 1;
    const FROM_A_PROGRAM: u32 = 1;
    let (x, screen) = x11rb::connect(None)?;
    let root = x.setup().roots[screen].root;
    let atom = |name: &str| anyhow::Ok(x.intern_atom(false, name.as_bytes())?.reply()?.atom);
    let state = atom("_NET_WM_STATE")?;
    for [one, two] in STATES {
        let event = ClientMessageEvent::new(32, window, state, [ADD, atom(one)?, atom(two)?, FROM_A_PROGRAM, 0]);
        x.send_event(false, root, EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY, event)?;
    }
    x.configure_window(window, &ConfigureWindowAux::new().x(at.x).y(at.y))?.check()?;
    x.sync()?;
    Ok(())
}
