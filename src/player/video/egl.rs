//! OpenGL on a part of a window, under Wayland and X11.

use std::ffi::{CStr, c_char, c_int, c_void};
use std::ptr::{null, null_mut};

use anyhow::{Context as _, ensure};
use essefin_engine::video::player::WindowSystem;
use libloading::Library;

use super::Fault;
use super::seal::Seal;

/// What is drawn on: a part of our window, and the connection it belongs to.
#[derive(Clone, Copy)]
pub enum Target {
    /// `wl_display*` and `wl_surface*`
    Wayland { display: *mut c_void, surface: *mut c_void },
    /// `xcb_connection_t*`, the number of the screen, the window, and how its colours are stored.
    Xcb { connection: *mut c_void, screen: c_int, window: u32, visual: Option<u32> },
}

// SAFETY: both connections may be used from any thread. Whoever makes one keeps it and the part of
// the window for as long as it is drawn on.
unsafe impl Send for Target {}

impl Target {
    /// What mpv has to know of it.
    pub fn system(&self) -> WindowSystem {
        match self {
            Self::Wayland { display, .. } => WindowSystem::Wayland(*display),
            // (mpv knows only the other kind of connection.)
            Self::Xcb { .. } => WindowSystem::Unknown,
        }
    }
}

type Ptr = *mut c_void;

macro_rules! calls {
    ($($name:ident($($t:ty),*) -> $r:ty;)*) => {
        #[allow(non_snake_case)]
        struct Calls { $($name: unsafe extern "C" fn($($t),*) -> $r,)* }
        impl Calls {
            /// # Safety
            /// `egl` is a library with the calls of EGL 1.5.
            unsafe fn new(egl: &Library) -> Result<Self, libloading::Error> {
                // SAFETY: the types are those of the specification.
                Ok(unsafe { Self { $($name: *egl.get(concat!(stringify!($name), "\0").as_bytes())?,)* } })
            }
        }
    };
}

calls! {
    eglGetPlatformDisplay(u32, Ptr, *const isize) -> Ptr;
    eglInitialize(Ptr, *mut c_int, *mut c_int) -> u32;
    eglBindAPI(u32) -> u32;
    eglChooseConfig(Ptr, *const c_int, *mut Ptr, c_int, *mut c_int) -> u32;
    eglGetConfigAttrib(Ptr, Ptr, c_int, *mut c_int) -> u32;
    eglCreateContext(Ptr, Ptr, Ptr, *const c_int) -> Ptr;
    eglDestroyContext(Ptr, Ptr) -> u32;
    eglCreatePlatformWindowSurface(Ptr, Ptr, Ptr, *const isize) -> Ptr;
    eglDestroySurface(Ptr, Ptr) -> u32;
    eglMakeCurrent(Ptr, Ptr, Ptr, Ptr) -> u32;
    eglSwapInterval(Ptr, c_int) -> u32;
    eglSwapBuffers(Ptr, Ptr) -> u32;
    eglGetError() -> c_int;
    eglGetProcAddress(*const c_char) -> *const c_void;
}

/// Wayland's own part: a window of a size, around a surface that has none.
struct Sized {
    window: Ptr,
    resize: unsafe extern "C" fn(Ptr, c_int, c_int, c_int, c_int),
    destroy: unsafe extern "C" fn(Ptr),
    _library: Library,
}

impl Sized {
    /// # Safety
    /// `surface` is a `wl_surface` and lives longer.
    unsafe fn new(surface: Ptr, (w, h): (i32, i32)) -> anyhow::Result<Self> {
        // SAFETY: the types are those of `wayland-egl.h`.
        unsafe {
            let library = Library::new("libwayland-egl.so.1").context("no Wayland for OpenGL")?;
            let create: unsafe extern "C" fn(Ptr, c_int, c_int) -> Ptr = *library.get(b"wl_egl_window_create\0")?;
            let (resize, destroy) = (*library.get(b"wl_egl_window_resize\0")?, *library.get(b"wl_egl_window_destroy\0")?);
            let window = create(surface, w, h);
            ensure!(!window.is_null(), "no window for OpenGL");
            Ok(Self { window, resize, destroy, _library: library })
        }
    }
}

impl Drop for Sized {
    fn drop(&mut self) {
        // SAFETY: made in `new`, and gone after this.
        unsafe { (self.destroy)(self.window) }
    }
}

/// What is drawn on.
pub struct On {
    surface: Ptr,
    display: Ptr,
    destroy: unsafe extern "C" fn(Ptr, Ptr) -> u32,
    // (After the surface that is made of it.)
    sized: Option<Sized>,
}

impl On {
    /// # Safety
    /// What the target names is alive, and so are the display and the configuration.
    unsafe fn new(c: &Calls, display: Ptr, config: Ptr, target: Target, size: (i32, i32)) -> anyhow::Result<Self> {
        // SAFETY: as in `Gl::new`.
        unsafe {
            let (sized, mut window) = match target {
                Target::Wayland { surface, .. } => (Some(Sized::new(surface, size)?), 0),
                Target::Xcb { window, .. } => (None, window),
            };
            let on = sized.as_ref().map_or(std::ptr::from_mut(&mut window).cast(), |s| s.window);
            let surface = (c.eglCreatePlatformWindowSurface)(display, config, on, null());
            ensure!(!surface.is_null(), "nothing to draw on ({:#x})", (c.eglGetError)());
            Ok(Self { surface, display, destroy: c.eglDestroySurface, sized })
        }
    }

    fn clear(&mut self) {
        if !self.surface.is_null() {
            // SAFETY: made in `new`, and gone after this.
            unsafe { (self.destroy)(self.display, self.surface) };
            self.surface = null_mut();
        }
        self.sized = None;
    }
}

impl Drop for On {
    fn drop(&mut self) {
        self.clear();
    }
}

/// What the number of a failure means for the surface.
fn fault(error: c_int) -> Fault {
    // EGL_BAD_CURRENT_SURFACE, EGL_BAD_NATIVE_WINDOW, EGL_BAD_SURFACE
    if matches!(error, 0x3007 | 0x300B | 0x300D) { Fault::Surface } else { Fault::Other }
}

/// An OpenGL context on the thread that made it, and what it draws on.
pub struct Gl {
    calls: Calls,
    display: Ptr,
    config: Ptr,
    context: Ptr,
    /// Where the surface has an alpha channel.
    seal: Option<Seal>,
    target: Target,
    size: (i32, i32),
    on: On,
    // (Last: the calls are in it.)
    _library: Library,
}

const OPENGL: u32 = 0x30A2;
const WINDOW_VISUAL: c_int = 0x302E;
const WAYLAND: u32 = 0x31D8;
const XCB: u32 = 0x31DC;
const XCB_SCREEN: isize = 0x31DE;
const END: isize = 0x3038;

impl Gl {
    /// # Safety
    /// What the target names is alive, and stays so for as long as the result.
    pub unsafe fn new(target: Target, size: (i32, i32)) -> anyhow::Result<Self> {
        // SAFETY: the calls are used as EGL 1.5 says; what they are given is alive.
        unsafe {
            let library = Library::new("libEGL.so.1").context("no OpenGL here")?;
            let c = Calls::new(&library)?;
            let display = match target {
                Target::Wayland { display, .. } => (c.eglGetPlatformDisplay)(WAYLAND, display, null()),
                Target::Xcb { connection, screen, .. } => (c.eglGetPlatformDisplay)(XCB, connection, [XCB_SCREEN, screen as isize, END].as_ptr()),
            };
            ensure!(!display.is_null(), "no display for OpenGL ({:#x})", (c.eglGetError)());
            let (mut major, mut minor) = (0, 0);
            ensure!((c.eglInitialize)(display, &mut major, &mut minor) != 0, "OpenGL does not start ({:#x})", (c.eglGetError)());
            ensure!((c.eglBindAPI)(OPENGL) != 0, "only OpenGL ES here");
            // For windows, for OpenGL, eight bits a colour.
            let want = [0x3033, 4, 0x3040, 8, 0x3024, 8, 0x3023, 8, 0x3022, 8, 0x3038];
            let (mut configs, mut count) = ([null_mut(); 128], 0);
            (c.eglChooseConfig)(display, want.as_ptr(), configs.as_mut_ptr(), configs.len() as c_int, &mut count);
            let is = |config: Ptr, what: c_int, value: c_int| {
                let mut has = 0;
                (c.eglGetConfigAttrib)(display, config, what, &mut has) != 0 && has == value
            };
            let all = &configs[..count.max(0) as usize];
            let config = match target {
                // Under X11 it stores colours as the window does.
                Target::Xcb { visual: Some(visual), .. } => all.iter().find(|c| is(**c, WINDOW_VISUAL, visual as c_int)),
                // With an alpha channel, although nothing shows through the video ([`Seal`]). Without one
                // the desktop knows that nobody sees what is below, and that is the surface the window
                // gets its beat from: in fullscreen niri then has the controls drawn once a second.
                _ => all.iter().find(|c| is(**c, 0x3021, 8)).or(all.first()),
            };
            let config = *config.context("OpenGL cannot draw on this window")?;
            let on = On::new(&c, display, config, target, size)?;
            let context = (c.eglCreateContext)(display, config, null_mut(), [0x3098, 3, 0x30FB, 3, 0x3038].as_ptr());
            ensure!(!context.is_null(), "no OpenGL 3.3 ({:#x})", (c.eglGetError)());
            let mut made = Self { calls: c, display, config, context, seal: None, target, size, on, _library: library };
            made.current()?;
            if matches!(target, Target::Wayland { .. }) {
                made.seal = Some(Seal::new(&made.address())?);
            }
            Ok(made)
        }
    }

    fn current(&self) -> anyhow::Result<()> {
        let c = &self.calls;
        // SAFETY: all of them are alive, and belong to this thread.
        unsafe {
            let current = (c.eglMakeCurrent)(self.display, self.on.surface, self.on.surface, self.context) != 0;
            ensure!(current, "OpenGL does not come to this window ({:#x})", (c.eglGetError)());
            // Never waits for a window that nobody sees.
            (c.eglSwapInterval)(self.display, 0);
        }
        Ok(())
    }

    /// Draws on something else from now on, and gives back what it drew on: that shows its last
    /// picture until it is dropped. After a failure nothing has changed.
    ///
    /// # Safety
    /// As for `new`; and it is on the same connection.
    pub unsafe fn turn(&mut self, target: Target, size: (i32, i32)) -> anyhow::Result<On> {
        // SAFETY: as in `new`.
        let on = unsafe { On::new(&self.calls, self.display, self.config, target, size)? };
        let before = std::mem::replace(&mut self.on, on);
        if let Err(e) = self.current() {
            self.on = before;
            self.current()?;
            return Err(e);
        }
        (self.target, self.size) = (target, size);
        Ok(before)
    }

    /// Another surface on the same part of the window.
    fn renew(&mut self) -> anyhow::Result<()> {
        // SAFETY: as in `new`. A window has one surface at a time, so the old one goes first; until
        // the new one is there the context is current without any.
        unsafe {
            (self.calls.eglMakeCurrent)(self.display, null_mut(), null_mut(), self.context);
            self.on.clear();
            self.on = On::new(&self.calls, self.display, self.config, self.target, self.size)?;
        }
        self.current()
    }

    /// Under X11 it follows the window by itself.
    pub fn resize(&mut self, (w, h): (i32, i32)) {
        self.size = (w, h);
        if let Some(s) = &self.on.sized {
            // SAFETY: the window is alive.
            unsafe { (s.resize)(s.window, w, h, 0, 0) }
        }
    }

    /// What the next picture is to be drawn into: the window's own.
    pub fn framebuffer(&mut self) -> anyhow::Result<i32> {
        Ok(0)
    }

    /// What was drawn shows. False: it does not, what it was drawn on was out of date. The next one
    /// is drawn on something new.
    pub fn swap(&mut self) -> anyhow::Result<bool> {
        // SAFETY: both are alive, and current on this thread.
        let error = unsafe {
            if let Some(seal) = &self.seal {
                seal.close(0);
            }
            if (self.calls.eglSwapBuffers)(self.display, self.on.surface) != 0 {
                return Ok(true);
            }
            (self.calls.eglGetError)()
        };
        ensure!(fault(error) == Fault::Surface, "a picture was not shown ({error:#x})");
        log::info!("the video has a new surface ({error:#x})");
        self.renew()?;
        Ok(false)
    }

    pub fn address(&self) -> impl Fn(&CStr) -> *const c_void + 'static {
        let find = self.calls.eglGetProcAddress;
        // SAFETY: the call takes any name. (The library stays: drivers do not leave a process.)
        move |name| unsafe { find(name.as_ptr()) }
    }
}

impl Drop for Gl {
    fn drop(&mut self) {
        let c = &self.calls;
        // SAFETY: made in `new`, and gone after this. (The display is shared, and stays.)
        unsafe {
            (c.eglMakeCurrent)(self.display, null_mut(), null_mut(), null_mut());
            (c.eglDestroyContext)(self.display, self.context);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// EGL_CONTEXT_LOST, EGL_BAD_ALLOC and EGL_BAD_MATCH take more than another surface.
    #[test]
    fn only_a_lost_surface_is_made_anew() {
        assert_eq!([0x3007, 0x300B, 0x300D].map(fault), [Fault::Surface; 3]);
        assert_eq!([0x300E, 0x3003, 0x3009, 0].map(fault), [Fault::Other; 4]);
    }
}
