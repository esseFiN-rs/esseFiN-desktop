//! vulkan-1.dll for computers without Vulkan, such as those with an old graphics card and virtual
//! ones. mpv's library names it among what it needs, and Windows does not load it without, though
//! it draws with Direct3D. Here are the functions that it names, and each says that there is no
//! Vulkan. `build.rs` compiles this, and `src/system/library.rs` uses it where the system has none.

#![no_std]
#![allow(non_snake_case)]

use core::ffi::c_void;

/// VK_ERROR_INITIALIZATION_FAILED
const FAILED: i32 = -3;

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}

/// The way to everything else: there is nothing.
#[unsafe(no_mangle)]
pub extern "system" fn vkGetInstanceProcAddr(_: *mut c_void, _: *const u8) -> *const c_void {
    core::ptr::null()
}

#[unsafe(no_mangle)]
pub extern "system" fn vkEnumeratePhysicalDevices(_: *mut c_void, _: *mut u32, _: *mut c_void) -> i32 {
    FAILED
}

#[unsafe(no_mangle)]
pub extern "system" fn vkGetPhysicalDeviceProperties(_: *mut c_void, _: *mut c_void) {}

#[unsafe(no_mangle)]
pub extern "system" fn vkGetPhysicalDeviceProperties2(_: *mut c_void, _: *mut c_void) {}

#[unsafe(no_mangle)]
pub extern "system" fn vkGetPhysicalDeviceDisplayPropertiesKHR(_: *mut c_void, _: *mut u32, _: *mut c_void) -> i32 {
    FAILED
}

#[unsafe(no_mangle)]
pub extern "system" fn vkGetPhysicalDeviceDisplayPlanePropertiesKHR(_: *mut c_void, _: *mut u32, _: *mut c_void) -> i32 {
    FAILED
}

#[unsafe(no_mangle)]
pub extern "system" fn vkGetDisplayPlaneSupportedDisplaysKHR(_: *mut c_void, _: u32, _: *mut u32, _: *mut c_void) -> i32 {
    FAILED
}

#[unsafe(no_mangle)]
pub extern "system" fn vkGetDisplayModePropertiesKHR(_: *mut c_void, _: u64, _: *mut u32, _: *mut c_void) -> i32 {
    FAILED
}

#[unsafe(no_mangle)]
pub extern "system" fn vkCreateDisplayPlaneSurfaceKHR(_: *mut c_void, _: *const c_void, _: *const c_void, _: *mut u64) -> i32 {
    FAILED
}
