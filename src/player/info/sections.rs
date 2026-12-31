//! What a tab of the large panel is made of: comparisons, rows, tables and graphs, under a title
//! that can fold them (PLY-353, 359 to 364).

use essefin_engine::video::player::info::{GraphId, Pair, Row, Section, Tab, Table};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::super::button::{bubble, glyph};
use super::super::style::Style;
use super::parts::{BODY, CAPTION, SMALL};
use super::{Info, Press};
use crate::words::tr;

/// A comparison under this width has its names above the values.
const NARROW: f32 = 400.;

/// What stands beside a name of a table while the pointer rests on it.
struct Tip(SharedString, Style);

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        bubble(self.0.clone(), None, self.1)
    }
}

/// One of some columns that share the width.
fn column() -> Div {
    div().flex_1().min_w_0()
}

impl Info {
    /// How wide the names at the left are.
    fn names(&self) -> f32 {
        if self.place.width < 480. { 120. } else { 148. * self.k }
    }

    fn plot_height(&self) -> f32 {
        match self.state.tab {
            Tab::Summary => 40.,
            _ if self.place.width < 520. => 48.,
            _ => 64.,
        }
    }

    pub(super) fn section(&self, section: &Section, window: &Window, cx: &Context<Self>) -> AnyElement {
        let st = self.style;
        let shows = !section.collapsed;
        let mut parts: Vec<AnyElement> = Vec::new();
        if section.heading {
            parts.push(self.group(section, cx).into_any_element());
        } else if !section.name.is_empty() {
            parts.push(if section.collapsible { self.fold(section, cx).into_any_element() } else { self.name(section).into_any_element() });
        }
        if shows {
            if !section.empty.is_empty() {
                parts.push(self.text(SMALL, st.dim).child(section.empty.clone()).into_any_element());
            }
            if !section.pairs.is_empty() {
                parts.push(self.pairs(section).into_any_element());
            }
            if !section.rows.is_empty() {
                parts.push(v_flex().gap(px(3.)).children(section.rows.iter().map(|row| self.row(row))).into_any_element());
            }
            parts.extend(section.table.as_ref().filter(|t| !t.rows.is_empty()).map(|table| self.table(table).into_any_element()));
            parts.extend(section.graphs_toggle.map(|on| self.pass_graphs(on, cx).into_any_element()));
            parts.extend(self.graphs(section, window));
            if !section.note.is_empty() {
                parts.push(self.text(CAPTION, st.dim).child(section.note.clone()).into_any_element());
            }
        }
        if !section.heading {
            parts.push(div().h(px(6.)).into_any_element());
        }
        v_flex().id(SharedString::from(format!("info-section-{}", section.key))).test_support().flex_none().gap(px(4.)).children(parts).into_any_element()
    }

    fn name(&self, section: &Section) -> Div {
        self.strong(CAPTION, self.style.dim).h(px(26. * self.k)).flex().items_center().child(div().min_w_0().truncate().child(section.name.clone()))
    }

    /// The title of a whole group.
    fn group(&self, section: &Section, cx: &Context<Self>) -> impl IntoElement + use<> {
        let st = self.style;
        v_flex()
            .child(
                self.folds(section, cx)
                    .h(px(44. * self.k))
                    .child(self.strong(BODY, st.text).flex_1().min_w_0().truncate().child(section.name.clone()))
                    .child(glyph(if section.collapsed { "expand_more" } else { "expand_less" }, 22., st.dim)),
            )
            .child(self.line().mt(px(-1.)))
    }

    fn fold(&self, section: &Section, cx: &Context<Self>) -> impl IntoElement + use<> {
        let st = self.style;
        self.folds(section, cx)
            .h(px(40. * self.k))
            .gap(px(6.))
            .child(self.strong(CAPTION, st.dim).flex_1().min_w_0().truncate().child(section.name.clone()))
            .child(glyph(if section.collapsed { "expand_more" } else { "expand_less" }, 20., st.dim))
    }

    fn folds(&self, section: &Section, cx: &Context<Self>) -> gpui_kit::base::ObservedElement<Stateful<Div>> {
        self.wide_tap(format!("info-fold-{}", section.key), Role::Button, section.name.clone(), Press::Fold(section.key), cx).aria_expanded(!section.collapsed)
    }

    fn pairs(&self, section: &Section) -> impl IntoElement + use<> {
        let (st, narrow) = (self.style, self.place.width < NARROW);
        let titles = [&section.left_title, &section.right_title].map(|title| column().child(self.strong(SMALL, st.text).child(title.clone())));
        let head = h_flex().items_start().gap(px(12.)).children((!narrow).then(|| div().flex_none().w(px(self.names())))).children(titles);
        v_flex()
            .gap(px(if narrow { 8. } else { 6. }))
            .pb(px(6.))
            .child(head)
            .child(self.line())
            .children(section.pairs.iter().enumerate().map(|(n, pair)| self.pair(n, pair, narrow)))
    }

    fn pair(&self, n: usize, pair: &Pair, narrow: bool) -> impl IntoElement + use<> {
        let st = self.style;
        let (left, right) = (pair.left.clone(), if pair.same { tr("StatsSame") } else { pair.right.clone().into() });
        let spoken = if pair.same { format!("{}: {left}", pair.label) } else { format!("{}: {left} / {right}", pair.label) };
        v_flex()
            .id(SharedString::from(format!("info-pair-{n}")))
            .test_support()
            .role(Role::ListItem)
            .aria_label(spoken)
            .gap(px(1.))
            .children(narrow.then(|| self.text(CAPTION, st.dim).child(pair.label.clone())))
            .child(
                h_flex()
                    .items_start()
                    .gap(px(12.))
                    .children((!narrow).then(|| self.text(SMALL, st.dim).flex_none().w(px(self.names())).child(pair.label.clone())))
                    .child(column().child(self.text(SMALL, st.text).child(left)))
                    .child(column().child(self.text(SMALL, if pair.same { st.dim } else { st.text }).child(right))),
            )
    }

    fn row(&self, row: &Row) -> impl IntoElement + use<> {
        let st = self.style;
        let mono = self.mono.clone();
        let label = (!row.label.is_empty()).then(|| {
            if row.value.is_empty() {
                // The name of a group of options.
                return self.strong(SMALL, st.text).child(row.label.clone());
            }
            let name = self.text(SMALL, st.dim).flex_none().w(px(self.names())).child(row.label.clone());
            if row.mono && row.strong { name.font_family(mono.clone()) } else { name }
        });
        let value = (!row.value.is_empty()).then(|| {
            self.text(if row.mono { CAPTION } else { SMALL }, self.tone(row.tone))
                .flex_1()
                .min_w_0()
                .when(row.mono, |d| d.font_family(mono))
                .when(row.strong, |d| d.font_weight(FontWeight::BOLD))
                .child(row.value.clone())
        });
        h_flex().items_start().gap(px(12.)).children(label).children(value)
    }

    /// What is seen of the video at each stage, or how long each step of the drawing takes.
    fn table(&self, table: &Table) -> impl IntoElement + use<> {
        let st = self.style;
        let names = self.names() * 0.82;
        let mono = self.mono.clone();
        let head = table.columns.iter().map(|title| column().child(self.strong(CAPTION, st.dim).truncate().child(title.clone())));
        let rows = table.rows.iter().enumerate().map(|(n, (label, cells))| {
            let share = table.shares.get(n).copied().filter(|part| *part > 0.);
            let share = share.map(|part| div().absolute().left_0().top_0().h_full().w(relative(part.min(1.))).rounded(px(2.)).bg(st.accent.opacity(0.25)));
            let spark = table.sparks.get(n).filter(|line| !line.is_empty()).map(|line| div().h(px(12.)).child(self.trace(line.clone())));
            let tip = table.tips.get(n).filter(|tip| !tip.is_empty()).map(|tip| SharedString::from(tip.clone()));
            let name = self
                .text(CAPTION, st.dim)
                .id(SharedString::from(format!("info-cell-{n}")))
                .child(label.clone())
                .when_some(tip, |d, tip| d.tooltip(move |_, cx| cx.new(|_| Tip(tip.clone(), st)).into()));
            let cells = cells.iter().map(|(text, tone)| {
                column().child(self.text(CAPTION, self.tone(*tone)).font_family(mono.clone()).child(text.clone())).into_any_element()
            });
            let name = v_flex().flex_none().w(px(names)).gap(px(2.)).child(name).children(spark);
            div().relative().children(share).child(h_flex().relative().items_start().gap(px(8.)).child(name).children(cells))
        });
        v_flex()
            .id("info-table")
            .test_support()
            .gap(px(2.))
            .child(h_flex().items_start().gap(px(8.)).child(div().flex_none().w(px(names))).children(head))
            .child(self.line())
            .children(rows)
    }

    fn pass_graphs(&self, on: bool, cx: &Context<Self>) -> impl IntoElement + use<> {
        let text = tr(if on { "StatsHidePassGraphs" } else { "StatsShowPassGraphs" });
        let words = self.strong(SMALL, self.style.accent).child(text.clone());
        let tap = self.tap("info-pass-graphs", Role::Button, text, Press::Fold("graphics-pass-graphs"), cx);
        h_flex().child(tap.aria_toggled(if on { Toggled::True } else { Toggled::False }).flex_none().h(px(44. * self.k)).px(px(8.)).flex().items_center().child(words))
    }

    fn graphs(&self, section: &Section, window: &Window) -> Option<AnyElement> {
        if section.graphs.is_empty() {
            return None;
        }
        let high = self.plot_height();
        let graph = |id: &GraphId| self.graph(*id, high, section.one_card, window);
        Some(if section.one_card {
            let graphs = section.graphs.iter().enumerate().map(|(n, id)| v_flex().gap(px(8.)).children((n > 0).then(|| self.line())).children(graph(id)));
            self.graph_card().gap(px(8.)).children(graphs).into_any_element()
        } else {
            v_flex().gap(px(8.)).children(section.graphs.iter().filter_map(graph)).into_any_element()
        })
    }
}
