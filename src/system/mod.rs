//! What the operating system is asked for.

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
pub mod awake;
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
pub mod bus;
#[cfg(any(windows, target_os = "macos", test))]
pub mod library;
pub mod media;
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
pub mod mpris;
#[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
pub mod power;
pub mod profile;
#[cfg_attr(not(any(target_os = "linux", target_os = "freebsd")), allow(dead_code))]
pub mod screens;
pub mod updates;

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
pub use bus::Bus;
/// (There is none.)
#[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
#[derive(Clone)]
pub enum Bus {}

/// The message bus of the desktop, where there is such a thing.
pub fn bus() -> Option<Bus> {
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    return Some(Bus::session());
    #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
    None
}
