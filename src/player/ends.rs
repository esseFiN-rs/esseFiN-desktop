//! The player tells the server where it stopped, also when the program ends.

use std::thread::JoinHandle;
use std::time::Duration;

use essefin_engine::video::player::Player;
use gpui_kit::{App, Global, WeakEntity};

use super::PlayerPage;

const LAST_WORDS: Duration = Duration::from_secs(3);

#[derive(Default)]
struct Ends {
    /// Players that are there.
    open: Vec<WeakEntity<PlayerPage>>,
    /// Those on their way out.
    going: Vec<JoinHandle<()>>,
}

impl Global for Ends {}

/// The program may end while this one plays.
pub fn opened(page: WeakEntity<PlayerPage>, cx: &mut App) {
    let open = &mut cx.default_global::<Ends>().open;
    open.retain(|page| page.upgrade().is_some());
    open.push(page);
}

/// Ends it, without waiting for that.
pub fn close(player: Player, cx: &mut App) {
    let end = std::thread::spawn(move || {
        if !player.close(LAST_WORDS) {
            log::warn!("the player did not end in time");
        }
    });
    let ends = &mut cx.default_global::<Ends>().going;
    ends.retain(|e| !e.is_finished());
    ends.push(end);
}

/// To be called when the program ends: it waits for all of them.
pub fn finish(cx: &mut App) {
    // (The windows are still there, and with them what plays.)
    for page in std::mem::take(&mut cx.default_global::<Ends>().open) {
        _ = page.update(cx, |page, cx| page.over(cx));
    }
    std::mem::take(&mut cx.default_global::<Ends>().going).into_iter().for_each(|end| _ = end.join());
}
