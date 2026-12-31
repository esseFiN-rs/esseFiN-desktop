//! What the page does for the playback info, and what it tells the engine about the window
//! (PLY-308 to 324).

use std::path::{Path, PathBuf};
use std::time::Duration;

use essefin_engine::video::player::{Menu, Player};
use essefin_engine::video::player::info::{InfoState, Program, Remedy, ScreenFacts, Tab, Window as Facts, WindowShape};
use gpui_kit::component::{ActiveTheme as _, Theme, WindowExt as _};
use gpui_kit::component::button::Button;
use gpui_kit::component::notification::Notification;
use gpui_kit::*;

use super::super::info::Press;
use super::super::menu::Row;
use super::{PlayerPage, row};
use crate::words::tr;

/// What makes the window. (Its test looks into Cargo.lock.)
const TOOLKIT: &str = "GPUI Kit 1.2.0";

/// What is said of a saved frame stays this long.
const SAVED: Duration = Duration::from_secs(5);

/// Once, when the page is made.
pub fn program(config: &Path, window: &Window) -> Program {
    let card = window.gpu_specs();
    let opengl = card.as_ref().is_some_and(|c| c.driver_name.is_empty() || c.driver_name.contains("OpenGL"));
    let graphics = if cfg!(target_os = "macos") {
        "Metal"
    } else if cfg!(windows) {
        "Direct3D 11"
    } else if opengl {
        "OpenGL"
    } else {
        "Vulkan"
    };
    Program {
        build_date: option_env!("ESSEFIN_BUILD_DATE").unwrap_or_default().into(),
        toolkit: TOOLKIT.into(),
        graphics: graphics.into(),
        software: card.is_some_and(|c| c.is_software_emulated),
        log_path: "standard error".into(),
        config_path: config.display().to_string(),
        ..Default::default()
    }
}

/// The window and the screens as they are now. A screen has no name here, so they are counted from the left.
pub fn facts(window: &Window, small: bool, cx: &App) -> Facts {
    let scale = window.scale_factor();
    let pixels = |b: Size<Pixels>| ((f32::from(b.width) * scale).round() as u32, (f32::from(b.height) * scale).round() as u32);
    let mut displays = cx.displays();
    displays.sort_by_key(|d| (f32::from(d.bounds().left()) as i32, f32::from(d.bounds().top()) as i32));
    let name = |n: usize| (n + 1).to_string();
    let (here, first) = (window.display(cx).map(|d| d.id()), cx.primary_display().map(|d| d.id()));
    let screens = displays.iter().enumerate().map(|(n, display)| {
        let b = display.bounds();
        ScreenFacts {
            name: name(n),
            at: ((f32::from(b.origin.x) * scale).round() as i32, (f32::from(b.origin.y) * scale).round() as i32),
            size: pixels(b.size),
            scale,
            primary: Some(display.id()) == first,
        }
    });
    Facts {
        size: pixels(window.viewport_size()),
        scale,
        shape: if window.is_fullscreen() {
            WindowShape::Fullscreen
        } else if window.is_maximized() {
            WindowShape::Maximised
        } else {
            WindowShape::Normal
        },
        screen: displays.iter().position(|d| Some(d.id()) == here).map(name).unwrap_or_default(),
        screens: screens.collect(),
        hidden: small || !window.visibility().is_visible(),
    }
}

impl PlayerPage {
    /// For looking for faults: `ESSEFIN_STATS_TOUR=<ms>` walks through an open panel, one step after so
    /// many milliseconds, and writes each into the log.
    pub(super) fn tour(window: &mut Window, cx: &mut Context<Self>) {
        let every = std::env::var("ESSEFIN_STATS_TOUR").ok().and_then(|ms| ms.parse::<u64>().ok());
        let Some(every) = every.map(|ms| Duration::from_millis(ms.max(500))) else { return };
        cx.spawn_in(window, async move |this, cx| {
            let mut n = 0;
            loop {
                cx.background_executor().timer(every).await;
                let walked = this.update_in(cx, |this, window, cx| {
                    let state = this.controls.read(cx).info_view().read(cx).state.clone();
                    let groups: Vec<_> = state.sections.iter().filter(|s| s.heading).map(|s| s.key).collect();
                    if let Some(press) = state.open.then(|| walk(&mut n, state.large, &groups)).flatten() {
                        log::warn!("playback info: {press:?}");
                        this.info_asked(&press, window, cx);
                    }
                });
                if walked.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// The engine says something new of it.
    pub(super) fn follow_info(&mut self, state: InfoState, window: &mut Window, cx: &mut Context<Self>) {
        let (open, view) = (state.open, self.controls.read(cx).info_view());
        self.controls.update(cx, |c, cx| c.show_info(state, cx));
        // What had the keys is gone with it.
        if !open && view.read(cx).has_keys(window) {
            let focus = self.controls.focus_handle(cx);
            window.focus(&focus, cx);
        }
        self.tell_window(window, cx);
    }

    pub(super) fn info_asked(&mut self, press: &Press, window: &mut Window, cx: &mut Context<Self>) {
        let info = self.player.info();
        match press {
            Press::Close => info.close(),
            Press::Size => info.toggle_size(),
            Press::Copy => self.copy_info(window, cx),
            Press::Select(tab) => info.select(*tab),
            Press::Step(by) => info.step(*by),
            Press::Open(tab) => info.open_on(*tab),
            Press::Fold(key) => info.toggle_section(key),
            Press::Pin => info.toggle_pin(),
            Press::MakeRoom => info.toggle_make_room(),
            Press::All => info.show_all(),
            Press::Remedy(Remedy::ResetPlayer) => self.player.reset(),
            Press::Remedy(Remedy::LowerQuality) => self.show_qualities(window, cx),
        }
    }

    /// The list of qualities alone, on the side of the panel (PLY-114).
    fn show_qualities(&self, window: &mut Window, cx: &mut Context<Self>) {
        let player = self.player.clone();
        cx.spawn_in(window, async move |this, cx| {
            let rows = player.menu(Menu::Quality).await;
            // (Without the row that opens them in the menu of the gear.)
            let rows: Vec<Row> = rows.into_iter().filter(|r| !r.opens).map(|r| Row { parent: String::new(), ..row(r) }).collect();
            _ = this.update_in(cx, |this, window, cx| {
                let right = this.controls.read(cx).info_edge();
                this.controls.update(cx, |c, cx| c.open_menu(tr("Quality"), rows, "info", right, window, cx));
            });
        })
        .detach();
    }

    /// Everything there is to know, for a report of a fault.
    pub(super) fn copy_info(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let info = self.player.info();
        cx.spawn_in(window, async move |this, cx| {
            let report = info.report().await;
            _ = this.update_in(cx, |this, window, cx| {
                let note = if let Some(report) = report {
                    cx.write_to_clipboard(ClipboardItem::new_string(report));
                    Notification::success(tr("StatsCopied"))
                } else {
                    Notification::error(tr("StatsCopyFailed"))
                };
                this.note(note, window, cx);
            });
        })
        .detach();
    }

    /// It is open, and Escape closes it.
    pub(super) fn close_info(&self, cx: &App) -> bool {
        let info = self.controls.read(cx).info_view();
        let state = &info.read(cx).state;
        let closes = state.open && !state.pinned;
        if closes {
            self.player.info().close();
        }
        closes
    }

    /// The window, and how the panel lies in it, whenever that is not what the engine knows.
    pub(super) fn tell_window(&mut self, window: &Window, cx: &App) {
        if !self.state.open {
            return;
        }
        let now = facts(window, self.is_small(), cx);
        if self.told_window.as_ref() != Some(&now) {
            self.player.info().window(now.clone());
            self.told_window = Some(now);
        }
        let layout = self.controls.read(cx).info_layout(window, cx);
        if self.told_layout != Some(layout) {
            let (large, wide, width) = layout;
            self.player.info().layout(large, wide, width);
            self.told_layout = Some(layout);
        }
    }

    // ------------------------------------------------------------------ notes

    /// Something to be read for a moment.
    pub fn note(&mut self, note: Notification, window: &mut Window, cx: &mut Context<Self>) {
        self.place_notes(window, cx);
        let note = if self.open() { note.placement(Anchor::BottomLeft) } else { note };
        window.push_notification(note, cx);
    }

    /// Something was done that can be undone for a while.
    /// A frame was saved in this file.
    pub(super) fn saved_note(&mut self, text: String, file: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let note = Notification::info(text).action(move |_, _, cx| {
            let file = file.clone();
            Button::new("show-in-folder").label(tr("DlShowInFolder")).on_click(cx.listener(move |note, _, window, cx| {
                cx.reveal_path(&file);
                note.dismiss(window, cx);
            }))
        });
        // (As below.)
        self.note(note.timeout(Some(SAVED)), window, cx);
    }

    pub(super) fn undo_note(&mut self, text: String, undo: String, for_time: Duration, takes_back: fn(&Player), window: &mut Window, cx: &mut Context<Self>) {
        let player = self.player.clone();
        let note = Notification::info(text).action(move |_, _, cx| {
            let player = player.clone();
            Button::new("undo").label(undo.clone()).on_click(cx.listener(move |note, _, window, cx| {
                takes_back(&player);
                note.dismiss(window, cx);
            }))
        });
        // (A note with a button would stay for ever.)
        self.note(note.timeout(Some(for_time)), window, cx);
    }

    /// Notes stand clear of the controls, and of two lines of subtitles. While one shows they only
    /// move up: it does not jump with every line.
    pub(super) fn place_notes(&self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.open() {
            return;
        }
        let c = self.controls.read(cx);
        let (edge, (taken, high)) = (c.info_side(), c.clearance());
        let lines = if self.state.tracks.subtitles_on() { (taken + high * 0.2).min(high * 0.6) } else { 0. };
        let need = taken.max(lines) as f32;
        let mut bottom = px(if need > 0. { need + 12. } else { edge });
        let shows = !window.notifications(cx).is_empty();
        let now = &cx.theme().notification.margins;
        if shows {
            bottom = bottom.max(now.bottom);
        }
        if (now.left, now.bottom) != (px(edge), bottom) {
            let margins = &mut Theme::global_mut(cx).notification.margins;
            (margins.left, margins.bottom) = (px(edge), bottom);
        }
    }
}

/// The next step of the walk through all of it, and that it begins anew. `groups`: those of "All
/// data", which is open when they are needed.
fn walk(n: &mut usize, large: bool, groups: &[&'static str]) -> Option<Press> {
    let at = *n;
    *n += 1;
    if at == 0 {
        return large.then_some(Press::Size);
    }
    let group = |at: usize| groups.get(at - Tab::ALL.len()).map(|key| Press::Fold(key));
    let step = Tab::ALL.get(at - 1).map(|tab| Press::Open(*tab)).or_else(|| group(at - 1));
    step.or_else(|| {
        *n = 0;
        Some(Press::Copy)
    })
}

#[cfg(test)]
mod tests {
    use super::{Press, Tab, walk};

    #[test]
    fn the_walk_sees_everything() {
        let mut n = 0;
        let steps: Vec<_> = (0..10).map(|_| walk(&mut n, true, &["group-video", "group-audio"])).collect();
        let tabs = Tab::ALL.iter().map(|tab| Some(Press::Open(*tab)));
        let groups = ["group-video", "group-audio"].map(|key| Some(Press::Fold(key)));
        let all: Vec<_> = [Some(Press::Size)].into_iter().chain(tabs).chain(groups).chain([Some(Press::Copy), Some(Press::Size)]).collect();
        assert_eq!(steps, all);
        // It is the small card already.
        assert_eq!(walk(&mut 0, false, &[]), None);
    }

    #[test]
    fn it_names_the_toolkit_that_is_built_in() {
        let version = super::TOOLKIT.rsplit(' ').next().unwrap();
        assert!(include_str!("../../../Cargo.lock").replace("\r\n", "\n").contains(&format!("name = \"gpui-kit\"\nversion = \"{version}\"\n")));
    }
}
