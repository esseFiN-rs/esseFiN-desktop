//! What a developer looks at while something is wrong: plain text over the whole window, on the left
//! the program and what it runs on, on the right what mpv says of the playback (DESK-088, PLY-421).

use std::path::PathBuf;
use std::time::Duration;

use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::player::{Player, facts, program};

/// So often it is read while it shows.
const EVERY: Duration = Duration::from_secs(1);
const EDGE: f32 = 12.;
/// So many lines the window is high.
const LINES: f32 = 65.;

pub struct Debug {
    left: SharedString,
    right: SharedString,
    _reads: Task<()>,
}

impl Debug {
    /// `player`: that of whoever is signed in at the moment.
    pub fn new(config: PathBuf, player: impl Fn(&App) -> Option<Player> + 'static, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let _reads = cx.spawn_in(window, async move |this, cx| {
            loop {
                let Ok(player) = cx.update(|_, cx| player(cx)) else { break };
                let (mut left, right) = match player {
                    Some(player) => player.info().plain_text().await,
                    None => Default::default(),
                };
                let read = this.update_in(cx, |this, window, cx| {
                    if left.is_empty() {
                        left = alone(&config, window, cx);
                    }
                    (this.left, this.right) = (left.into(), right.into());
                    cx.notify();
                });
                if read.is_err() {
                    break;
                }
                cx.background_executor().timer(EVERY).await;
            }
        });
        Self { left: SharedString::default(), right: SharedString::default(), _reads }
    }
}

/// What there is to say without a player.
fn alone(config: &std::path::Path, window: &Window, cx: &App) -> String {
    let p = program(config, window);
    let built = if p.build_date.is_empty() { "unknown" } else { &p.build_date };
    let own = facts(window, false, cx);
    let screens: String = own.screens.iter().map(|s| format!("  Screen {}\n", s.text())).collect();
    format!(
        "{}\n  Version: {} built: {built}\n  Toolkit: {} ({})\n\nFiles\n  Log file: {}\n  Config file: {}\n\nWindow\n  {}\n{screens}",
        crate::NAME,
        env!("CARGO_PKG_VERSION"),
        p.toolkit,
        p.graphics,
        p.log_path,
        p.config_path,
        own.text().unwrap_or_default(),
    )
}

impl Render for Debug {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let high = f32::from(window.viewport_size().height);
        let column = |id: &'static str, text: &SharedString| {
            div().id(id).test_support().role(Role::Label).aria_label(text.clone()).flex_1().min_w_0().h_full().overflow_hidden().child(text.clone())
        };
        div()
            .id("debug")
            .test_support()
            .size_full()
            .p(px(EDGE))
            .flex()
            .gap(px(2. * EDGE))
            .bg(black().opacity(0.7))
            .text_color(white())
            .text_size(px((high / LINES).max(10.)))
            .line_height(relative(1.25))
            // Nothing under it hears of the pointer.
            .occlude()
            .child(column("debug-left", &self.left))
            .child(column("debug-right", &self.right))
    }
}
