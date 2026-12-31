//! The screen stays on, and the computer awake, while something plays: what macOS and Windows are
//! asked for. (`awake` does it on the other systems.)

use asked::Asked;

#[derive(Default)]
pub struct Awake(Option<Asked>);

impl Awake {
    /// Something plays, or nothing does. May be said again and again.
    pub fn keep(&mut self, on: bool) {
        if !on {
            self.0 = None;
        } else if self.0.is_none() {
            self.0 = Some(Asked::new());
        }
    }
}

#[cfg(target_os = "macos")]
mod asked {
    use objc2_core_foundation::CFString;

    #[link(name = "IOKit", kind = "framework")]
    unsafe extern "C" {
        fn IOPMAssertionCreateWithName(kind: &CFString, level: u32, name: &CFString, id: *mut u32) -> i32;
        fn IOPMAssertionRelease(id: u32) -> i32;
    }

    const ON: u32 = 255;

    /// The screen may go dark again when it is dropped. (Or when the program ends.)
    pub struct Asked(Option<u32>);

    impl Asked {
        pub fn new() -> Self {
            // (While the screen is on the computer does not sleep either.)
            let kind = CFString::from_static_str("PreventUserIdleDisplaySleep");
            let name = CFString::from_str(&format!("{} playing", crate::NAME));
            let mut id = 0;
            // SAFETY: two strings that are there, and a place for the number.
            let error = unsafe { IOPMAssertionCreateWithName(&kind, ON, &name, &mut id) };
            if error != 0 {
                log::warn!("the screen may go dark while a video plays: error {error:#x}");
            }
            Self((error == 0).then_some(id))
        }
    }

    impl Drop for Asked {
        fn drop(&mut self) {
            if let Some(id) = self.0 {
                // SAFETY: it was given to us, and is given back once.
                unsafe { IOPMAssertionRelease(id) };
            }
        }
    }
}

#[cfg(windows)]
mod asked {
    use std::marker::PhantomData;

    use windows::Win32::System::Power::{ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState};

    /// The screen may go dark again when it is dropped. (Or when the program ends.)
    ///
    /// Windows knows it of the thread that asked, so it stays on that one.
    pub struct Asked(PhantomData<*const ()>);

    impl Asked {
        pub fn new() -> Self {
            // SAFETY: it only takes a number.
            let before = unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED) };
            if before.0 == 0 {
                log::warn!("the screen may go dark while a video plays: Windows does not keep it on");
            }
            Self(PhantomData)
        }
    }

    impl Drop for Asked {
        fn drop(&mut self) {
            // SAFETY: as above.
            unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
        }
    }
}
