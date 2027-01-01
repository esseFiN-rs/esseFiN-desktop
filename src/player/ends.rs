//! The player tells the server where it stopped, also when the program ends.

use std::thread::JoinHandle;
use std::time::Duration;

use essefin_engine::jellyfin::last_words::LIMIT;
use essefin_engine::video::player::Player;
use gpui_kit::{App, Global, WeakEntity};

use super::PlayerPage;

/// The engine gives a server that does not answer so long itself, and ends mpv after that.
const LAST_WORDS: Duration = LIMIT.saturating_add(Duration::from_secs(1));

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

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use fake_server::{Answer, Rule};

    use super::LAST_WORDS;
    use crate::trial;

    /// The player is not left in the middle of its end: the engine gives up first.
    #[test]
    fn a_server_that_says_nothing_is_not_waited_for_longer_than_by_the_engine() {
        let fake = trial::server();
        let player = trial::player(trial::session(&fake));
        player.play(vec![trial::film(&fake, 1, 60)], Default::default());
        let end = Instant::now() + Duration::from_secs(5);
        while !fake.seen().iter().any(|r| r.path == "/Sessions/Playing") {
            assert!(Instant::now() < end, "waited for the film");
            std::thread::sleep(Duration::from_millis(5));
        }
        fake.rule(Rule { path: "/Sessions/Playing/Stopped".into(), answer: Answer::Never, ..Default::default() });
        assert!(player.close(LAST_WORDS));
    }
}
