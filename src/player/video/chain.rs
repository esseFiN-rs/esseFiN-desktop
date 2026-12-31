//! Windows: mpv draws by itself, into a swap chain, and that is hung into the window at the video's
//! place. The system puts the two together.

use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use essefin_engine::video::player::{Chain, Player};
use futures_channel::mpsc::{UnboundedSender, unbounded};
use gpui_kit::*;
use windows::Win32::Graphics::DirectComposition::IDCompositionVisual;
use windows::Win32::Graphics::Dxgi::IDXGISwapChain1;
use windows::core::{IUnknown, Interface as _};

use super::{Shared, Size};

/// mpv's swap chain, with a reference of our own: it is there for as long as this is.
#[derive(Clone)]
struct Picture(IDXGISwapChain1);

// SAFETY: DXGI's objects may be used on any thread.
unsafe impl Send for Picture {}

impl Picture {
    fn of(chain: &Chain) -> Option<Self> {
        let at = chain.address()? as *mut std::ffi::c_void;
        // SAFETY: mpv said just now that it is there. (Between its answer and this it could take it
        // away, which it does only when it makes another output.)
        unsafe { IDXGISwapChain1::from_raw_borrowed(&at) }.cloned().map(Self)
    }
}

/// Takes what is to be seen at the video's place. The window's own thread hangs it there.
pub struct Target(UnboundedSender<Option<Picture>>);

impl Target {
    fn show(&self, picture: Option<Picture>) {
        _ = self.0.unbounded_send(picture);
    }
}

fn hang(visual: Box<dyn Any>, picture: Option<&Picture>) -> anyhow::Result<()> {
    let visual = visual.downcast::<IUnknown>().map_err(|_| anyhow::anyhow!("the video's place is of an unknown kind"))?;
    let visual: IDCompositionVisual = visual.cast()?;
    // SAFETY: a visual of this window, on its thread.
    unsafe {
        match picture {
            Some(picture) => visual.SetContent(&picture.0)?,
            None => visual.SetContent(None::<&IUnknown>)?,
        }
    }
    Ok(())
}

pub fn target(surface: &WindowCompositionSurface, _: &Window, cx: &mut App) -> anyhow::Result<Target> {
    let shown = Rc::<RefCell<Option<Picture>>>::default();
    let place = surface.platform_surface()?;
    hang(place.platform_handle()?, None)?;
    // (After the graphics card was lost the place is another one.)
    let last = shown.clone();
    place.set_compositor_recreated_callback(Rc::new(move |visual| hang(visual, last.borrow().as_ref())))?;
    let (send, mut comes) = unbounded();
    let surface = surface.clone();
    cx.spawn(async move |_| {
        while let Ok(picture) = comes.recv().await {
            *shown.borrow_mut() = picture;
            let hung = surface.platform_surface().and_then(|place| {
                hang(place.platform_handle()?, shown.borrow().as_ref())?;
                // What was hung counts from the next change of the place on, and the same bounds are
                // no change: the picture would be missing until the window gets another size.
                place.set_visible(false)?;
                if shown.borrow().is_some() { place.set_visible(true) } else { Ok(()) }
            });
            if let Err(e) = hung {
                log::warn!("the video cannot be shown: {e:#}");
            }
        }
    })
    .detach();
    Ok(Target(send))
}

pub fn draw(player: &Player, mut target: Target, mut place: Arc<Size>, shared: &Arc<Shared>) -> anyhow::Result<()> {
    let chain = player.chain()?;
    let mut size = None;
    let mut shown = None::<Picture>;
    let mut told = None;
    while !shared.ends() {
        if let Some((m, _)) = shared.move_to() {
            // (It hangs in one window at a time.)
            target.show(None);
            (target, place, told, shown) = (m.target, m.size, Some(m.done), None);
        }
        if let Some((width, height)) = place.get().filter(|now| size != Some(*now)) {
            size = Some((width, height));
            chain.resize(width, height);
        }
        let picture = Picture::of(&chain);
        if picture.as_ref().map(|p| p.0.as_raw()) != shown.as_ref().map(|p| p.0.as_raw()) {
            log::info!("video: mpv's picture {}", if picture.is_some() { "is there" } else { "went" });
            target.show(picture.clone());
            shown = picture;
        }
        if let Some(told) = told.take() {
            _ = told.send(Ok(()));
        }
        shared.wait();
    }
    target.show(None);
    Ok(())
}
