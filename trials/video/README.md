# Video trial (throwaway)

Shows that mpv can draw between GPUI's page and its controls on Wayland, in a
window and in an always-on-top layer-shell window (`MINI=1`). Tried 2026-12-31
under niri with NVIDIA graphics. Not part of esseFiN and not to be built on.

To run it, copy `lib.rs`, `ffi.rs` and `node.rs` of Kurara's `crates/mpv/src` to
`src/mpv/` (`lib.rs` as `mod.rs`), change `crate::` in them to `crate::mpv::`,
then `cargo run -- some-video.mkv`.
