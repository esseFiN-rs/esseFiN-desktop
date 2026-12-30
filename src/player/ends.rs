//! The player tells the server where it stopped, also when the program ends.

use std::thread::JoinHandle;
use std::time::Duration;

use essefin_engine::video::player::Player;
use gpui_kit::{App, Global};

const LAST_WORDS: Duration = Duration::from_secs(3);

/// Players that are on their way out.
#[derive(Default)]
struct Ends(Vec<JoinHandle<()>>);

impl Global for Ends {}

/// Ends it, without waiting for that.
pub fn close(player: Player, cx: &mut App) {
    let end = std::thread::spawn(move || {
        if !player.close(LAST_WORDS) {
            log::warn!("the player did not end in time");
        }
    });
    let ends = &mut cx.default_global::<Ends>().0;
    ends.retain(|e| !e.is_finished());
    ends.push(end);
}

/// To be called when the program ends: it waits for those that are not over.
pub fn finish(cx: &mut App) {
    std::mem::take(&mut cx.default_global::<Ends>().0).into_iter().for_each(|end| _ = end.join());
}
