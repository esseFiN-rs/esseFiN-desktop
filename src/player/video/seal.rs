//! Nothing may show through the video, although what it is drawn on has an alpha channel.

use std::ffi::{CStr, c_void};

use anyhow::ensure;

/// The few calls of OpenGL itself that are needed for it.
#[derive(Clone, Copy)]
pub struct Seal {
    bind: unsafe extern "C" fn(u32, u32),
    disable: unsafe extern "C" fn(u32),
    mask: unsafe extern "C" fn(u8, u8, u8, u8),
    colour: unsafe extern "C" fn(f32, f32, f32, f32),
    clear: unsafe extern "C" fn(u32),
}

/// The call of OpenGL with this name.
///
/// # Safety
/// `find` finds the calls of OpenGL, and `name` has the type `F`.
pub unsafe fn call<F: Copy>(find: &dyn Fn(&CStr) -> *const c_void, name: &CStr) -> anyhow::Result<F> {
    let at = find(name);
    ensure!(!at.is_null(), "OpenGL has no {name:?}");
    const { assert!(size_of::<F>() == size_of::<*const c_void>()) };
    // SAFETY: as large as an address, and of the type the caller says.
    Ok(unsafe { std::mem::transmute_copy(&at) })
}

impl Seal {
    /// # Safety
    /// `find` finds the calls of OpenGL.
    pub unsafe fn new(find: &dyn Fn(&CStr) -> *const c_void) -> anyhow::Result<Self> {
        // SAFETY: the types are those of the specification.
        unsafe {
            Ok(Self {
                bind: call(find, c"glBindFramebuffer")?,
                disable: call(find, c"glDisable")?,
                mask: call(find, c"glColorMask")?,
                colour: call(find, c"glClearColor")?,
                clear: call(find, c"glClear")?,
            })
        }
    }

    /// Makes the picture in this framebuffer opaque everywhere; its colours stay.
    ///
    /// # Safety
    /// A context is current, and the framebuffer is one of it.
    pub unsafe fn close(&self, framebuffer: u32) {
        // SAFETY: as the caller says. The state is that of a new context again afterwards, as mpv
        // expects it.
        unsafe {
            (self.bind)(0x8D40, framebuffer);
            (self.disable)(0x0C11);
            (self.mask)(0, 0, 0, 1);
            (self.colour)(0., 0., 0., 1.);
            (self.clear)(0x4000);
            (self.colour)(0., 0., 0., 0.);
            (self.mask)(1, 1, 1, 1);
            (self.bind)(0x8D40, 0);
        }
    }
}
