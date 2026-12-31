//! The small card: is it doing well, and the five things people look for (PLY-325 to 335).

use essefin_engine::video::player::info::{Fact, Tab};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::super::button::glyph;
use super::parts::{BODY, SMALL};
use super::{Info, Press};
use crate::words::tr;

/// The column of the sign.
const SIGN: f32 = 30.;

impl Info {
    /// The names take so much of it that values need two lines.
    fn tall(&self) -> bool {
        self.place.width < 400. * self.k
    }

    pub(super) fn card_head(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (st, k, high) = (self.style, self.k, 44. * self.s);
        let state = self.state.states.first();
        let sign = state.map(|s| glyph(s.icon, 22. * k, if s.problem { st.warn } else { st.text }));
        let title = SharedString::from(state.map(|s| s.title.clone()).unwrap_or_default());
        h_flex()
            .flex_none()
            .items_start()
            .pt(px(2.))
            .pl(px(14. * k))
            .pr(px(4.))
            .child(h_flex().flex_none().w(px(SIGN * k)).h(px(high)).children(sign))
            .child(
                self.strong(BODY, st.text)
                    .id("info-state-0")
                    .test_support()
                    .role(Role::Status)
                    .aria_label(title.clone())
                    .flex_1()
                    .min_w_0()
                    .min_h(px(high))
                    .flex()
                    .items_center()
                    .child(div().w_full().child(title)),
            )
            .child(self.button("info-size", "open_in_full", format!("{} (Shift+I)", tr("StatsExpand")), Press::Size, cx))
            .child(self.button("info-close", "close", format!("{} (I)", tr("ButtonClose")), Press::Close, cx))
    }

    pub(super) fn card_body(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (st, k) = (self.style, self.k);
        let state = self.state.states.first();
        let remedy = state.and_then(|s| s.remedy.as_ref());
        let more = &self.state.line;
        // The reason and the line under it: there is always room for both, so that nothing jumps.
        let line = if remedy.is_some() { 36. * k + 12. } else { 24. * k };
        let under = (remedy.is_some() || !more.is_empty()).then(|| {
            h_flex()
                .when(remedy.is_some(), |d| d.pt(px(4.)))
                .gap(px(18.))
                .children(remedy.map(|remedy| self.remedy(0, remedy, cx)))
                .children((!more.is_empty()).then(|| self.link("info-link", more, Press::Open(Tab::Summary), cx)))
        });
        let reason = v_flex()
            .pl(px(SIGN * k))
            .min_h(px(if self.tall() { 40. } else { 20. } * k + line))
            .child(self.text(SMALL, st.dim).children(state.map(|s| s.text.clone())))
            .children(under);
        let facts = self.state.facts.iter().enumerate().map(|(n, fact)| self.fact(n, fact, cx));
        v_flex().pl(px(14. * k)).pr(px(4. + 10. * k)).pb(px(8.)).child(reason).child(self.line()).child(div().h(px(6.))).children(facts)
    }

    /// Name, value, and for some the last minute as a small graph.
    fn fact(&self, n: usize, fact: &Fact, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (st, k, tall) = (self.style, self.k, self.tall());
        let two = tall && fact.graph.is_none();
        let spark = fact.graph.map(|id| {
            div()
                .id(SharedString::from(format!("info-spark-{id:?}")))
                .test_support()
                .flex_none()
                .w(px(if tall { 72. } else { 132. } * k))
                .h(px(18. * k))
                .children(self.spark(id))
        });
        self.wide_tap(format!("info-fact-{n}"), Role::Button, format!("{}: {}", fact.label, fact.value), Press::Open(fact.tab), cx)
            .h(px(if two { 42. } else { 28. } * k))
            .gap(px(8.))
            .child(self.text(SMALL, st.dim).flex_none().w(px(84. * k)).truncate().child(fact.label.clone()))
            .child(self.text(SMALL, st.text).flex_1().min_w_0().map(|d| if two { d.line_clamp(2) } else { d.truncate() }).child(fact.value.clone()))
            .children(spark)
    }
}
