//! The large panel: its head, its tabs, and the page of one of them (PLY-347 to 358).

use essefin_engine::video::player::info::Tab;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::super::minimal::width_of;
use super::parts::{BODY, SMALL};
use super::{Info, Press};
use crate::words::tr;

/// How far an arrow scrolls a page, and Page Up and Page Down.
const STEP: f32 = 80.;
const LEAP: f32 = 360.;

/// The room beside each name of so many, and how large they are written: first the room gives way,
/// then the letters shrink a little.
fn tabs_in(width: f32, names: f32, count: usize) -> (f32, f32) {
    let count = count.max(1) as f32;
    let room = ((width - names) / count).clamp(8., 20.);
    (room, ((width - count * room) / names.max(1.)).clamp(0.8, 1.))
}

pub(super) fn tab_id(n: usize) -> SharedString {
    format!("info-tab-{n}").into()
}

impl Info {
    pub(super) fn panel_head(&self, window: &Window, cx: &Context<Self>) -> impl IntoElement + use<> {
        let head = h_flex()
            .mt(px(2.))
            .pl(px(14. * self.k))
            .pr(px(4.))
            .h(px(44. * self.s))
            .child(self.strong(BODY, self.style.text).flex_1().min_w_0().truncate().child(tr("PlaybackData")))
            .child(self.button("info-copy", "content_copy", format!("{} (Ctrl+C)", tr("StatsCopy")), Press::Copy, cx))
            .child(self.button("info-size", "close_fullscreen", format!("{} (Shift+I)", tr("StatsCollapse")), Press::Size, cx))
            .child(self.button("info-close", "close", format!("{} (I)", tr("ButtonClose")), Press::Close, cx));
        // (The head comes last: the names of its buttons hang over the tabs.)
        div().flex_none().flex().flex_col_reverse().child(self.line()).child(self.tabs(window, cx)).child(head)
    }

    fn tabs(&self, window: &Window, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (st, k) = (self.style, self.k);
        // As wide as the bold name, whichever is open: so nothing moves.
        let names: Vec<_> = self.state.tabs.iter().map(|(tab, name)| (*tab, SharedString::from(name.clone()))).collect();
        let wide: Vec<_> = names.iter().map(|(_, name)| width_of(name, SMALL * k, window)).collect();
        let (room, small) = tabs_in(self.place.width - 2. - 12., wide.iter().sum(), names.len());
        let tabs = names.into_iter().zip(wide).enumerate().map(|(n, ((tab, name), wide))| {
            let on = tab == self.state.tab;
            let wide = wide * small;
            self.tap(tab_id(n), Role::Tab, name.clone(), Press::Select(tab), cx)
                .aria_selected(on)
                .relative()
                .flex_none()
                .w(px(wide + room))
                .h(px(44. * k))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    self.text(SMALL * small, if !on { st.dim } else if st.material { st.accent } else { st.text })
                        .whitespace_nowrap()
                        .when(on, |d| d.font_weight(FontWeight::SEMIBOLD))
                        .child(name),
                )
                // (From inside of the ring.)
                .children(on.then(|| div().absolute().bottom(px(-1.)).left(px(room / 2. - 2.)).w(px(wide)).h(px(2.)).rounded(px(1.)).bg(st.accent)))
        });
        h_flex().id("info-tabs").role(Role::TabList).px(px(6.)).children(tabs)
    }

    pub(super) fn page(&self, window: &Window, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (k, state) = (self.k, &self.state);
        let summary = state.tab == Tab::Summary;
        let calm = state.happened.is_empty();
        let states = summary.then(|| {
            let states = state.states.iter().enumerate().map(|(n, state)| self.state_view(n, state, cx));
            v_flex().pb(px(8.)).gap(px(12.)).children(states)
        });
        let sections: Vec<_> = state.sections.iter().map(|section| self.section(section, window, cx)).collect();
        let switches = summary.then(|| {
            v_flex()
                .child(self.line().mt(px(8.)).mb(px(4.)))
                .child(self.switch("info-pin", tr("StatsPin"), state.pinned, Press::Pin, cx))
                .children(state.can_make_room.then(|| self.switch("info-room", tr("StatsMakeRoom"), state.make_room, Press::MakeRoom, cx)))
        });
        v_flex()
            .px(px(14. * k))
            .pt(px(10.))
            .pb(px(8.))
            .gap(px(4.))
            .children(states)
            // Who opens it after a fault looks for this: before the graphs.
            .children((summary && !calm).then(|| div().pb(px(10.)).child(self.happened(cx))))
            .children(sections)
            .children((summary && calm).then(|| self.happened(cx)))
            .children(switches)
    }

    /// What went wrong since the video started.
    fn happened(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (st, k, state) = (self.style, self.k, &self.state);
        let problem = state.states.first().is_some_and(|s| s.problem);
        let nothing = state.happened.is_empty().then(|| tr(if problem { "StatsHappenedNothingElse" } else { "StatsHappenedNothing" }));
        let entries = state.happened.iter().map(|(time, what)| {
            h_flex()
                .items_start()
                .gap(px(12.))
                .child(self.text(SMALL, st.dim).flex_none().w(px(56. * k)).child(time.clone()))
                .child(self.text(SMALL, st.text).flex_1().min_w_0().child(what.clone()))
        });
        v_flex()
            .id("info-happened")
            .test_support()
            .role(Role::Group)
            .aria_label(nothing.clone().unwrap_or_else(|| tr("StatsHappened")))
            .gap(px(4.))
            .child(self.strong(SMALL, st.dim).h(px(26. * k)).flex().items_center().child(tr("StatsHappened")))
            .children(nothing.map(|text| self.text(SMALL, st.text).child(text)))
            .children(entries)
            .children((!state.happened_more.is_empty()).then(|| h_flex().child(self.link("info-all", &state.happened_more, Press::All, cx))))
    }

    /// The keys on a tab. False: it has nothing for this one.
    pub(super) fn tab_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        match key {
            "left" => cx.emit(Press::Step(-1)),
            "right" => cx.emit(Press::Step(1)),
            "down" => self.scroll_by(STEP),
            "up" => self.scroll_by(-STEP),
            "pagedown" => self.scroll_by(LEAP),
            "pageup" => self.scroll_by(-LEAP),
            _ => return false,
        }
        cx.notify();
        true
    }

    fn scroll_by(&self, way: f32) {
        let list = &self.scroll().at;
        let (at, far) = (list.offset(), list.max_offset().y);
        list.set_offset(point(at.x, (at.y - px(way)).clamp(-far, px(0.))));
    }
}

#[cfg(test)]
mod tests {
    use super::tabs_in;

    #[test]
    fn room_gives_way_before_the_letters_shrink() {
        assert_eq!(tabs_in(600., 300., 5), (20., 1.));
        assert_eq!(tabs_in(350., 300., 5), (10., 1.));
        assert_eq!(tabs_in(310., 300., 5), (8., 0.9));
        assert_eq!(tabs_in(200., 300., 5), (8., 0.8));
        assert_eq!(tabs_in(200., 0., 0), (20., 1.));
    }
}
