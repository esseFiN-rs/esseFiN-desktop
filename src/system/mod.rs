//! What the operating system is asked for.

pub mod profile;
#[cfg_attr(not(any(target_os = "linux", target_os = "freebsd")), allow(dead_code))]
pub mod screens;
