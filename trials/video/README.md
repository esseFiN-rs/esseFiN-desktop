# Video trial (throwaway)

Shows that mpv can draw between GPUI's page and its controls on Wayland, in a
window and in an always-on-top layer-shell window, that clicks reach the
controls, and that the playing video can go to the other window and back
("Move"). Tried 2026-12-31 under niri and KWin with NVIDIA graphics. Not part of
esseFiN and not to be built on.

What came of it:

- **Clicks:** Play / pause works through the overlay in both windows.
- **Moving:** the new window makes its surface, the drawing thread takes it with
  the same GL context and lets go of the old one, and only then does the old
  window remove its surface. mpv notices nothing: 1.2 to 1.7 ms, at most 33 ms
  between two frames, no jump in time (`moved.png`). The mini player can use it.
- **Out of view:** a hidden window's frames can take 2 seconds each
  (`eglSwapBuffers` waits). Only the drawing thread may wait for that.

To run it, copy `lib.rs`, `ffi.rs` and `node.rs` of Kurara's `crates/mpv/src` to
`src/mpv/` (`lib.rs` as `mod.rs`), change `crate::` in them to `crate::mpv::`,
then `cargo run -- some-video.mkv`.
