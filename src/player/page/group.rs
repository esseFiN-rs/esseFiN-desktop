//! The group this player is in: its menu over the video, and what it says.

use std::time::Duration;

use essefin_engine::video::player::{GroupSigns, GroupState};
use gpui_kit::*;

use super::PlayerPage;
use crate::look::wait;
use crate::notes::Note;
use crate::player::menu::Row;
use crate::player::shown::PANEL;
use crate::together::SWITCHES;
use crate::words::tr;

/// A group waits for a moment after every seek. Only longer waits are said.
const WAITS: Duration = Duration::from_millis(800);
/// How long one can join what somebody else has started.
const STARTED: Duration = Duration::from_secs(20);
/// The button, and the menu that belongs to it.
const BUTTON: &str = "together";

impl PlayerPage {
    pub(super) fn follow_group(&mut self, now: GroupState, cx: &mut Context<Self>) {
        self.group = now;
        self.here.together = self.group.group.is_some();
        if self.controls.read(cx).menu_of() == Some(BUTTON) {
            let (title, rows) = self.group_rows();
            self.controls.update(cx, |c, cx| c.renew_menu(BUTTON, title, rows, cx));
        }
        self.show(cx);
    }

    /// Says after a while that the group waits, when such signs are wanted.
    pub(super) fn follow_waiting(&mut self, before: Option<GroupSigns>, cx: &mut Context<Self>) {
        let waits = |signs: &Option<GroupSigns>| signs.as_ref().is_some_and(|s| s.waiting);
        match (waits(&before), waits(&self.state.group)) {
            (false, true) if self.app.group_signs() => {
                self._waits = cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(WAITS).await;
                    _ = this.update(cx, |this, cx| {
                        this.here.waits = true;
                        this.show(cx);
                    });
                });
            }
            (_, false) => (self.here.waits, self._waits) = (false, Task::ready(())),
            _ => {}
        }
    }

    pub(super) fn open_group(&mut self, right: f32, window: &mut Window, cx: &mut Context<Self>) {
        let (title, rows) = self.group_rows();
        self.controls.update(cx, |c, cx| c.open_menu(title, rows, BUTTON, right, window, cx));
    }

    fn group_rows(&self) -> (SharedString, Vec<Row>) {
        let row = |id: &str, name: &str, icon| Row { id: format!("{PANEL}group/{id}"), name: tr(name).into(), icon, ..Default::default() };
        let mut rows = Vec::new();
        if let Some(group) = &self.group.group {
            rows.push(Row { name: group.people.join(", "), disabled: true, ..row("people", "TogetherTitle", "groups") });
            if self.group.can_play_anyway {
                rows.push(row("anyway", "TogetherPlayAnyway", "play_arrow"));
            }
            if self.group.playing.is_some() && !self.group.following {
                rows.push(row("back", "TogetherComeBack", "groups"));
            }
            rows.push(row("leave", "TogetherLeave", "logout"));
        }
        rows.extend(SWITCHES.map(|(id, name, now, _)| Row { chosen: now(&self.app), ..row(id, name, "") }));
        (self.group.group.as_ref().map(|group| group.name.clone().into()).unwrap_or_else(|| tr("TogetherTitle")), rows)
    }

    pub(super) fn group_chosen(&mut self, what: &str, cx: &mut Context<Self>) {
        let together = self.player.together();
        // What was clicked before this was for the group, or is not wanted any more.
        if ["back", "leave"].contains(&what) {
            wait::stops(cx);
        }
        match what {
            "anyway" => together.play_anyway(),
            "back" => together.come_back(),
            "leave" => together.leave(),
            _ => {
                if let Some((.., now, set)) = SWITCHES.iter().find(|(id, ..)| *id == what) {
                    set(&self.app, !now(&self.app));
                }
                // (What shows now goes with them, too.)
                if !self.app.group_signs() {
                    (self.here.waits, self._waits) = (false, Task::ready(()));
                    self.show(cx);
                }
            }
        }
    }

    /// Somebody started something while this player was closed.
    pub(super) fn started_note(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        let player = self.player.clone();
        let note = Note::info(text)
            .key("group started")
            .lasts(STARTED)
            .button("group-started-join", tr("TogetherJoin"), move |_, cx| {
                wait::stops(cx);
                player.together().come_back();
            })
            .button("group-started-not", tr("TogetherNotNow"), |_, _| ());
        self.note(note, window, cx);
    }
}
