//! "Watch together": the button in the title bar, and what opens under it. What a group does, the
//! engine says; over a video the same is in a menu of the player.

use std::sync::Arc;
use std::time::Duration;

use essefin_engine::jellyfin::session::Session;
use essefin_engine::settings::app::AppSettings;
use essefin_engine::video::player::{Access, Group, GroupState, Player};
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::look::material::{DISPLAY_FONT, Material as _, Palette};
use crate::look::wait;
use crate::look::widgets::{icon_button, setting_row};
use crate::words::{tr, tr_with};

/// The groups of the server are asked for anew this often, while somebody looks at them.
const AGAIN: Duration = Duration::from_secs(5);
const WIDE: f32 = 340.;
/// Both switches, and what sets them.
pub const SWITCHES: [(&str, &str, fn(&AppSettings) -> bool, fn(&AppSettings, bool)); 2] = [
    ("rejoin", "TogetherRejoin", AppSettings::group_rejoins, AppSettings::set_group_rejoins),
    ("signs", "TogetherSigns", AppSettings::group_signs, AppSettings::set_group_signs),
];

pub struct Together {
    session: Arc<Session>,
    player: Player,
    state: GroupState,
    /// None: the server was not asked yet.
    groups: Option<Vec<Group>>,
    open: bool,
    /// The panel has the keys once the button that had them does its work: that one goes.
    focus: FocusHandle,
    /// The server is asked for something, and did not do it the last time.
    busy: bool,
    failed: bool,
    _following: Task<()>,
    _looking: Task<()>,
    _asking: Task<()>,
}

impl Together {
    pub fn new(session: Arc<Session>, player: Player, cx: &mut Context<Self>) -> Self {
        let mut state = player.together().watch();
        let _following = cx.spawn(async move |this, cx| {
            loop {
                let now = state.borrow_and_update().clone();
                if this.update(cx, |this, cx| this.follow(now, cx)).is_err() || state.changed().await.is_err() {
                    break;
                }
            }
        });
        Self {
            session,
            player,
            state: GroupState::default(),
            groups: None,
            open: false,
            focus: cx.focus_handle(),
            busy: false,
            failed: false,
            _following,
            _looking: Task::ready(()),
            _asking: Task::ready(()),
        }
    }

    /// What this account may do.
    fn access(&self) -> Access {
        Access::from(self.session.policy().and_then(|p| p.sync_play_access).as_ref())
    }

    fn follow(&mut self, now: GroupState, cx: &mut Context<Self>) {
        if self.state == now {
            return;
        }
        let plays = |state: &GroupState| state.group.is_some() && state.following && state.playing.is_some();
        let (left, opens) = (self.state.group.is_some() && now.group.is_none(), !plays(&self.state) && plays(&now));
        self.state = now;
        // The player lies over it from now on.
        if opens {
            self.turn(false, cx);
        }
        if left && self.open {
            self.look(cx);
        }
        cx.notify();
    }

    fn turn(&mut self, open: bool, cx: &mut Context<Self>) {
        if self.open == open {
            return;
        }
        (self.open, self.failed) = (open, false);
        if open {
            self.look(cx);
        } else {
            self._looking = Task::ready(());
        }
        cx.notify();
    }

    /// Something else lies over the window from now on. True: it was open.
    pub fn close(&mut self, cx: &mut Context<Self>) -> bool {
        let open = self.open;
        self.turn(false, cx);
        open
    }

    /// Asks for the groups there are, again and again while they can be seen.
    fn look(&mut self, cx: &mut Context<Self>) {
        let player = self.player.clone();
        self._looking = cx.spawn(async move |this, cx| {
            while this.read_with(cx, |this, _| this.open && this.state.group.is_none()).unwrap_or(false) {
                let groups = player.together().groups().await;
                let told = this.update(cx, |this, cx| {
                    match groups {
                        Ok(groups) if this.groups.as_ref() != Some(&groups) => this.groups = Some(groups),
                        Ok(_) => return,
                        Err(e) => {
                            log::warn!("the groups did not come: {e}");
                            this.groups.get_or_insert_default();
                        }
                    }
                    cx.notify();
                });
                if told.is_err() {
                    break;
                }
                cx.background_executor().timer(AGAIN).await;
            }
        });
    }

    fn asks(&mut self, what: impl Future<Output = Result<(), String>> + 'static, cx: &mut Context<Self>) {
        (self.busy, self.failed) = (true, false);
        self._asking = cx.spawn(async move |this, cx| {
            let done = what.await;
            _ = this.update(cx, |this, cx| {
                if let Err(e) = &done {
                    log::warn!("the group: {e}");
                }
                (this.busy, this.failed) = (false, done.is_err());
                cx.notify();
            });
        });
        cx.notify();
    }

    fn create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        let (player, user) = (self.player.clone(), self.session.user());
        let name = tr_with("SyncPlayGroupDefaultTitle", &[user.name.as_deref().unwrap_or_default()]);
        self.asks(async move { player.together().create(name.into()).await }, cx);
    }

    /// What was clicked before was for this one alone, and does not break into what the group plays.
    fn join(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        wait::stops(cx);
        let player = self.player.clone();
        self.asks(async move { player.together().join(id).await }, cx);
    }

    /// The player opens over all this. What was clicked before does not come after it.
    fn come_back(&mut self, cx: &mut Context<Self>) {
        wait::stops(cx);
        self.player.together().come_back();
        self.turn(false, cx);
    }

    /// What was clicked was meant for the group, as the engine has it too.
    fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        wait::stops(cx);
        self.player.together().leave();
    }

    /// Those there are, and a way to one more.
    fn outside(&self, p: Palette, cx: &mut Context<Self>) -> Div {
        let said = |text: SharedString| div().id(text.clone()).role(Role::Label).aria_label(text.clone()).text_sm().text_color(p.on_surface_variant).child(text);
        let groups: Vec<_> = self.groups.iter().flatten().enumerate().map(|(n, group)| {
            let id = group.id.clone();
            line(Lucide::Users, group.name.clone().into(), group.people.join(", ").into(), p)
                .id(("group", n))
                .test_support()
                .child(pill(("group-join", n), tr("TogetherJoin")).accessibility_label(format!("{}: {}", tr("TogetherJoin"), group.name)).disabled(self.busy).on_click(cx.listener(move |this, _, window, cx| this.join(id.clone(), window, cx))))
        }).collect();
        let none = self.groups.as_ref().is_some_and(Vec::is_empty).then(|| said(tr("TogetherNoGroups")).id("no-groups").role(Role::Status).test_support());
        let create = (self.access() == Access::CreateAndJoin).then(|| {
            let create = pill("group-create", tr("TogetherCreate")).loading(self.busy).on_click(cx.listener(|this, _, window, cx| this.create(window, cx)));
            h_flex().child(create.primary())
        });
        v_flex().gap_3().child(said(tr("TogetherIntro"))).children(none).children(groups).children(create)
    }

    fn inside(&self, group: &Group, p: Palette, cx: &mut Context<Self>) -> Div {
        let plays = self.state.playing.is_some();
        let hint = match () {
            () if self.state.waiting && plays => Some(tr("TogetherWaiting")),
            () if !plays => Some(tr("TogetherNothingPlays")),
            () => None,
        };
        let hint = hint.map(|text| div().id("group-hint").test_support().role(Role::Status).aria_label(text.clone()).text_sm().text_color(p.on_surface_variant).child(text));
        let back = (plays && !self.state.following)
            .then(|| pill("group-back", tr("TogetherComeBack")).primary().on_click(cx.listener(|this, _, _, cx| this.come_back(cx))));
        let anyway = self.state.can_play_anyway
            .then(|| pill("group-anyway", tr("TogetherPlayAnyway")).outline().on_click(cx.listener(|this, _, window, cx| {
                this.focus.focus(window, cx);
                this.player.together().play_anyway();
            })));
        let leave = pill("group-leave", tr("TogetherLeave")).outline().on_click(cx.listener(|this, _, window, cx| this.leave(window, cx)));
        v_flex()
            .gap_3()
            .child(line(Lucide::Users, group.name.clone().into(), group.people.join(", ").into(), p).id("group-here").test_support())
            .children(hint)
            .child(h_flex().flex_wrap().gap_2().children(back).children(anyway).child(leave))
    }
}

fn pill(id: impl Into<ElementId>, label: SharedString) -> Button {
    Button::new(id).rounded(ButtonRounded::Size(px(20.))).h(px(32.)).px_4().text_sm().label(label)
}

/// A group and who is in it.
fn line(icon: Lucide, name: SharedString, people: SharedString, p: Palette) -> Stateful<Div> {
    let sign = div().flex_none().size(px(36.)).flex().items_center().justify_center().rounded_full().bg(p.secondary_container);
    let said = format!("{name}, {people}");
    h_flex().id("line").role(Role::Group).aria_label(said).gap_3().items_center().child(sign.child(Icon::new(icon).small().text_color(p.on_secondary_container))).child(
        v_flex()
            .flex_1()
            .min_w_0()
            .child(div().truncate().child(name))
            .child(div().text_xs().line_clamp(3).text_color(p.on_surface_variant).child(people)),
    )
}

impl Render for Together {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.m3();
        let now = match self.state.group.clone() {
            Some(group) => self.inside(&group, p, cx),
            None => self.outside(p, cx),
        };
        let failed = self.failed.then(|| {
            let text = tr("TogetherFailed");
            div().id("group-failed").test_support().role(Role::Alert).aria_label(text.clone()).text_sm().text_color(p.error).child(text)
        });
        let app = self.session.settings.app();
        let switches = SWITCHES.map(|(id, name, now, set)| {
            let switch = Switch::new(SharedString::from(format!("group-{id}"))).checked(now(app)).accessibility_label(tr(name)).on_click(cx.listener(move |this, on: &bool, _, cx| {
                set(this.session.settings.app(), *on);
                cx.notify();
            }));
            setting_row(div().text_sm().child(tr(name)), tr(&format!("{name}Help")), switch, p)
        });
        v_flex()
            .id("together-panel")
            .test_support()
            .role(Role::Group)
            .aria_label(tr("TogetherTitle"))
            .track_focus(&self.focus)
            .w(px(WIDE))
            .p_4()
            .gap_4()
            .text_color(p.on_surface)
            .child(div().font_family(DISPLAY_FONT).text_lg().font_weight(FontWeight::MEDIUM).child(tr("TogetherTitle")))
            .child(now)
            .children(failed)
            .child(div().h(px(1.)).w_full().bg(p.outline_variant))
            .children(switches)
    }
}

/// The button with its panel. Nothing where the account may not use groups.
pub fn button(together: &Entity<Together>, p: Palette, cx: &App) -> Option<impl IntoElement + use<>> {
    let (panel, this) = (together.clone(), together.read(cx));
    if this.access() == Access::None {
        return None;
    }
    let dot = this.state.group.is_some().then(|| {
        div().id("together-dot").test_support().absolute().top(px(3.)).right(px(3.)).size(px(8.)).rounded_full().bg(p.primary)
    });
    let change = together.clone();
    // The dot says it to whoever sees it.
    let name = this.state.group.as_ref().map_or_else(|| tr("TogetherTitle"), |group| tr_with("TogetherIn", &[&group.name]));
    let shown = Popover::new("together-popover")
        .anchor(Anchor::TopRight)
        .trigger(icon_button("together", Lucide::Users, tr("TogetherTitle")).accessibility_label(name))
        .open(this.open)
        .on_open_change(move |open, _, cx| change.update(cx, |this, cx| this.turn(*open, cx)))
        .p_0()
        .rounded(px(16.))
        .content(move |_, _, _| panel.clone());
    Some(div().relative().occlude().child(shown).children(dot))
}

#[cfg(test)]
mod tests;
