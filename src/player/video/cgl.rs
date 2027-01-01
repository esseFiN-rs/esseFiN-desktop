//! OpenGL on a part of a window on the Mac. mpv draws into pictures that lie in memory shared with the
//! system, and each finished one becomes the content of a layer at the video's place. The system puts
//! that together with the window.
//!
//! (`NSOpenGLView` and `CAOpenGLLayer` would have the window's thread draw, or wait for this one.)

use std::ffi::{CStr, c_int, c_void};
use std::ptr::{null, null_mut};
use std::sync::Arc;

use anyhow::{Context as _, anyhow, ensure};
use essefin_engine::video::player::WindowSystem;
use gpui_kit::{App, Window, WindowCompositionSurface};
use libloading::Library;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, MainThreadOnly as _};
use objc2_app_kit::{NSAutoresizingMaskOptions, NSView};
use objc2_core_foundation::{CFDictionary, CFNumber, CFRetained, CFString, CFType};
use objc2_core_graphics::kCGColorSpaceSRGB;
use objc2_io_surface::{
    IOSurfaceRef, kIOSurfaceBytesPerElement, kIOSurfaceColorSpace, kIOSurfaceHeight, kIOSurfacePixelFormat, kIOSurfaceWidth,
};
use objc2_quartz_core::{CALayer, CATransaction, kCAGravityResizeAspect};

use super::seal::{Seal, call};

type Context = *mut c_void;

#[link(name = "OpenGL", kind = "framework")]
unsafe extern "C" {
    fn CGLChoosePixelFormat(attributes: *const c_int, format: *mut *mut c_void, count: *mut c_int) -> c_int;
    fn CGLDestroyPixelFormat(format: *mut c_void) -> c_int;
    fn CGLCreateContext(format: *mut c_void, share: Context, context: *mut Context) -> c_int;
    fn CGLDestroyContext(context: Context) -> c_int;
    fn CGLSetCurrentContext(context: Context) -> c_int;
    fn CGLErrorString(error: c_int) -> *const std::ffi::c_char;
    #[allow(clippy::too_many_arguments)]
    fn CGLTexImageIOSurface2D(
        context: Context, target: u32, stored: u32, width: c_int, height: c_int, format: u32, kind: u32, surface: &IOSurfaceRef, plane: u32,
    ) -> c_int;
}

/// What an error of CGL means.
fn fine(error: c_int, what: &str) -> anyhow::Result<()> {
    // SAFETY: it has a text for every number, which stays.
    ensure!(error == 0, "{what}: {}", unsafe { CStr::from_ptr(CGLErrorString(error)) }.to_string_lossy());
    Ok(())
}

/// The layer at the video's place that shows its pictures.
pub struct Target(Retained<CALayer>);

// SAFETY: layers may be used from any thread. This one is in a view that nobody else knows, and after
// that was made only the thread that draws changes it.
unsafe impl Send for Target {}

impl Target {
    /// (mpv need not know it here.)
    pub fn system(&self) -> WindowSystem {
        WindowSystem::Unknown
    }
}

pub fn target(surface: &WindowCompositionSurface, _: &Window, _: &mut App) -> anyhow::Result<Target> {
    let here = MainThreadMarker::new().context("a window belongs to the first thread")?;
    let place = surface.platform_surface()?.platform_handle()?;
    let place = *place.downcast::<usize>().map_err(|_| anyhow!("the video's place is of an unknown kind"))? as *const NSView;
    // SAFETY: the view of the surface, which is there for as long as that.
    let place = unsafe { place.as_ref() }.context("the video has no place")?;
    let layer = CALayer::new();
    layer.setOpaque(true);
    // A window that grows has the last picture until there is one of its new size.
    // SAFETY: a constant.
    layer.setContentsGravity(unsafe { kCAGravityResizeAspect });
    // In a view of its own: that keeps the layer's size, and nobody else draws on it.
    let view = NSView::initWithFrame(NSView::alloc(here), place.bounds());
    view.setLayer(Some(&layer));
    view.setWantsLayer(true);
    view.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable);
    place.addSubview(&view);
    Ok(Target(layer))
}

/// The calls of OpenGL 3.2 that are needed for the pictures.
#[derive(Clone, Copy)]
struct Calls {
    textures: unsafe extern "C" fn(c_int, *mut u32),
    no_textures: unsafe extern "C" fn(c_int, *const u32),
    bind_texture: unsafe extern "C" fn(u32, u32),
    framebuffers: unsafe extern "C" fn(c_int, *mut u32),
    no_framebuffers: unsafe extern "C" fn(c_int, *const u32),
    bind: unsafe extern "C" fn(u32, u32),
    attach: unsafe extern "C" fn(u32, u32, u32, u32, c_int),
    state: unsafe extern "C" fn(u32) -> u32,
    flush: unsafe extern "C" fn(),
}

impl Calls {
    /// # Safety
    /// `find` finds the calls of OpenGL.
    unsafe fn new(find: &dyn Fn(&CStr) -> *const c_void) -> anyhow::Result<Self> {
        // SAFETY: the types are those of the specification.
        unsafe {
            Ok(Self {
                textures: call(find, c"glGenTextures")?,
                no_textures: call(find, c"glDeleteTextures")?,
                bind_texture: call(find, c"glBindTexture")?,
                framebuffers: call(find, c"glGenFramebuffers")?,
                no_framebuffers: call(find, c"glDeleteFramebuffers")?,
                bind: call(find, c"glBindFramebuffer")?,
                attach: call(find, c"glFramebufferTexture2D")?,
                state: call(find, c"glCheckFramebufferStatus")?,
                flush: call(find, c"glFlush")?,
            })
        }
    }
}

const RECTANGLE: u32 = 0x84F5;
const FRAMEBUFFER: u32 = 0x8D40;
const COLOUR: u32 = 0x8CE0;
const COMPLETE: u32 = 0x8CD5;
const RGBA8: u32 = 0x8058;
const BGRA: u32 = 0x80E1;
const BYTES_OF_BGRA: u32 = 0x8367;

/// One picture: memory that the system can show, and OpenGL draw into.
struct Picture {
    memory: CFRetained<IOSurfaceRef>,
    texture: u32,
    framebuffer: u32,
    calls: Calls,
}

/// Memory for a picture of this size, eight bits a colour.
fn memory((width, height): (i32, i32)) -> anyhow::Result<CFRetained<IOSurfaceRef>> {
    let numbers = [width, height, 4, i32::from_be_bytes(*b"BGRA")].map(CFNumber::new_i32);
    // SAFETY: constants.
    let names: [&CFString; 4] = unsafe { [kIOSurfaceWidth, kIOSurfaceHeight, kIOSurfaceBytesPerElement, kIOSurfacePixelFormat] };
    let asked = CFDictionary::<CFString, CFNumber>::from_slices(&names, &numbers.each_ref().map(|n| &**n));
    // SAFETY: names and values are of the kinds it takes.
    let memory = unsafe { IOSurfaceRef::new(asked.as_opaque()) }.with_context(|| format!("no memory for a picture of {width}x{height}"))?;
    // What mpv makes of every film, HDR too. Unsaid, a screen with stronger colours would show them stronger.
    // SAFETY: the name of a colour space is a value it takes.
    unsafe { memory.set_value(kIOSurfaceColorSpace, AsRef::<CFType>::as_ref(kCGColorSpaceSRGB)) };
    Ok(memory)
}

impl Picture {
    /// # Safety
    /// `context` is current, and `calls` are those of OpenGL.
    unsafe fn new(context: Context, calls: Calls, size: (i32, i32)) -> anyhow::Result<Self> {
        let mut new = Self { memory: memory(size)?, texture: 0, framebuffer: 0, calls };
        // SAFETY: as the caller says. The state is that of a new context again afterwards.
        unsafe {
            (calls.textures)(1, &mut new.texture);
            (calls.bind_texture)(RECTANGLE, new.texture);
            let tied = CGLTexImageIOSurface2D(context, RECTANGLE, RGBA8, size.0, size.1, BGRA, BYTES_OF_BGRA, &new.memory, 0);
            (calls.framebuffers)(1, &mut new.framebuffer);
            (calls.bind)(FRAMEBUFFER, new.framebuffer);
            (calls.attach)(FRAMEBUFFER, COLOUR, RECTANGLE, new.texture, 0);
            let state = (calls.state)(FRAMEBUFFER);
            (calls.bind)(FRAMEBUFFER, 0);
            (calls.bind_texture)(RECTANGLE, 0);
            fine(tied, "OpenGL cannot draw into shared memory")?;
            ensure!(state == COMPLETE, "OpenGL cannot draw into a picture ({state:#x})");
        }
        Ok(new)
    }

    fn is(&self, size: (i32, i32)) -> bool {
        (self.memory.width(), self.memory.height()) == (size.0 as usize, size.1 as usize)
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        // SAFETY: made in `new`; its context is current ([`Gl`]). What still shows it keeps the memory.
        unsafe {
            (self.calls.no_framebuffers)(1, &self.framebuffer);
            (self.calls.no_textures)(1, &self.texture);
        }
    }
}

/// So many wait at most to be drawn into again: the system lets go of a picture a little later than it
/// shows the next one.
const SPARE: usize = 3;

/// An OpenGL context on the thread that made it, and what it draws on.
pub struct Gl {
    context: Context,
    on: Target,
    size: (i32, i32),
    /// The one that is drawn now, the one that shows, and those from before, the oldest first.
    next: Option<Picture>,
    shown: Option<Picture>,
    spare: Vec<Picture>,
    seal: Seal,
    calls: Calls,
    library: Arc<Library>,
}

fn find(library: &Library, name: &CStr) -> *const c_void {
    // SAFETY: only its address is taken.
    unsafe { library.get::<*const c_void>(name.to_bytes_with_nul()) }.map_or(null(), |call| *call)
}

/// How to draw with OpenGL 3.2 or newer: with a graphics card, or with whatever there is.
fn format(card: bool) -> anyhow::Result<*mut c_void> {
    // The version; any card, without waking a second one for it; and nothing but a card.
    let asked = [99, 0x3200, 96, 101, if card { 73 } else { 0 }, 0];
    let (mut format, mut count) = (null_mut(), 0);
    // SAFETY: the list ends with 0.
    fine(unsafe { CGLChoosePixelFormat(asked.as_ptr(), &mut format, &mut count) }, "no OpenGL 3.2")?;
    ensure!(!format.is_null(), "no OpenGL 3.2 here");
    Ok(format)
}

/// What mpv starts with here. The user's own settings win.
///
/// Without a graphics card, as in a virtual machine, the system draws with the processor. mpv's
/// better ways to scale go wrong with that: in every second start or so the picture is black, or
/// has gaps (seen on macOS 15 and 26). They would be too slow for it too.
pub fn options() -> Vec<(String, String)> {
    match format(true) {
        Ok(format) => {
            // SAFETY: made just now, and gone after this.
            unsafe { CGLDestroyPixelFormat(format) };
            Vec::new()
        }
        Err(_) => ["scale", "cscale", "dscale"].map(|name| (name.to_owned(), "bilinear".to_owned())).into(),
    }
}

fn context() -> anyhow::Result<Context> {
    let format = format(true).or_else(|_| {
        log::info!("video: no graphics card for OpenGL");
        format(false)
    })?;
    let mut context = null_mut();
    // SAFETY: made here, and gone after this.
    let made = unsafe {
        let made = CGLCreateContext(format, null_mut(), &mut context);
        CGLDestroyPixelFormat(format);
        made
    };
    fine(made, "OpenGL does not start")?;
    Ok(context)
}

impl Gl {
    /// # Safety
    /// (None here. Elsewhere the place has to stay.)
    pub unsafe fn new(on: Target, size: (i32, i32)) -> anyhow::Result<Self> {
        // SAFETY: a library of the system.
        let library = Arc::new(unsafe { Library::new("/System/Library/Frameworks/OpenGL.framework/OpenGL") }.context("no OpenGL here")?);
        let context = context()?;
        let calls = |name: &CStr| find(&library, name);
        // SAFETY: the context is new, and of this thread.
        let made = unsafe { fine(CGLSetCurrentContext(context), "OpenGL does not come to this thread").and_then(|()| Ok((Seal::new(&calls)?, Calls::new(&calls)?))) };
        match made {
            Ok((seal, calls)) => Ok(Self { context, on, size, next: None, shown: None, spare: Vec::new(), seal, calls, library }),
            Err(e) => {
                // SAFETY: made above, and gone after this.
                unsafe { (CGLSetCurrentContext(null_mut()), CGLDestroyContext(context)) };
                Err(e)
            }
        }
    }

    /// Draws on something else from now on, and gives back what it drew on: that shows its last
    /// picture.
    ///
    /// # Safety
    /// As for `new`.
    pub unsafe fn turn(&mut self, on: Target, size: (i32, i32)) -> anyhow::Result<Target> {
        self.size = size;
        Ok(std::mem::replace(&mut self.on, on))
    }

    pub fn resize(&mut self, size: (i32, i32)) {
        self.size = size;
    }

    /// What the next picture is to be drawn into.
    pub fn framebuffer(&mut self) -> anyhow::Result<i32> {
        // (What still shows a picture of another size keeps its memory.)
        self.spare.retain(|p| p.is(self.size));
        let next = match self.spare.iter().position(|p| !p.memory.is_in_use()) {
            Some(free) => self.spare.remove(free),
            None if self.spare.len() >= SPARE => self.spare.remove(0),
            // SAFETY: the context is current since `new`.
            None => unsafe { Picture::new(self.context, self.calls, self.size)? },
        };
        Ok(self.next.insert(next).framebuffer as i32)
    }

    /// What was drawn shows. (Always: the pictures are made here, and never out of date.)
    pub fn swap(&mut self) -> anyhow::Result<bool> {
        let picture = self.next.take().context("nothing was drawn")?;
        // SAFETY: the context is current, and the framebuffer one of it.
        unsafe {
            self.seal.close(picture.framebuffer);
            // (The system waits by itself until it is drawn.)
            (self.calls.flush)();
        }
        autoreleasepool(|_| {
            CATransaction::begin();
            CATransaction::setDisableActions(true);
            let memory: *const IOSurfaceRef = &*picture.memory;
            // SAFETY: a layer takes such memory as its content, and keeps it.
            unsafe { self.on.0.setContents(Some(&*memory.cast::<AnyObject>())) };
            CATransaction::commit();
            // (No event loop on this thread would do it.)
            CATransaction::flush();
        });
        self.spare.extend(self.shown.replace(picture));
        Ok(true)
    }

    pub fn address(&self) -> impl Fn(&CStr) -> *const c_void + 'static {
        let library = self.library.clone();
        move |name| find(&library, name)
    }
}

impl Drop for Gl {
    fn drop(&mut self) {
        // While the context is there.
        (self.next, self.shown) = (None, None);
        self.spare.clear();
        // SAFETY: made in `new`, and gone after this.
        unsafe {
            CGLSetCurrentContext(null_mut());
            CGLDestroyContext(self.context);
        }
    }
}
