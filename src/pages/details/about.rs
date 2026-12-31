//! What it is about, who made it, and where else there is something about it.

use std::hash::{DefaultHasher, Hash, Hasher};

use essefin_engine::jellyfin::details::header::Credit;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::text::TextView;
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::DetailsPage;
use crate::look::material::Palette;
use crate::words::tr;

/// Of a long description, so many lines are shown at first.
const LINES: usize = 5;
/// From here on the credits stand beside the description.
const BESIDE: f32 = 760.;
/// Wider lines are hard to read.
const WIDEST: f32 = 820.;

/// How many lines a text takes in the letters that are used here.
fn lines_of(text: &str, size: Pixels, width: f32, window: &Window) -> usize {
    let run = window.text_style().to_run(text.len());
    let shaped = window.text_system().shape_text(SharedString::from(text.to_owned()), size, &[run], Some(px(width)), None);
    shaped.map_or(1, |lines| lines.iter().map(|line| line.wrap_boundaries().len() + 1).sum())
}

fn fold(id: impl Into<ElementId>, name: SharedString) -> Button {
    Button::new(id).ghost().small().rounded(ButtonRounded::Size(px(14.))).label(name).ml(px(-8.))
}

impl DetailsPage {
    /// `width`: what there is beside the poster.
    pub(super) fn about(&mut self, width: f32, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let header = &self.head.as_ref()?.header;
        let credits = !header.credits.is_empty() || !header.web.is_empty();
        let words = !header.overview.is_empty() || !header.tagline.is_empty() || header.hidden || !header.air_time.is_empty();
        let beside = credits && words && width >= BESIDE;
        let own = if beside { ((width - 32.) * 0.6).floor() } else { width.min(WIDEST) };
        let credits = credits.then(|| self.credits(p, cx));
        let text = words.then(|| self.overview(own, p, window, cx));
        if text.is_none() && credits.is_none() {
            return None;
        }
        Some(if beside {
            let text = text.map(|text| div().flex_none().w(px(own)).child(text));
            h_flex().items_start().gap_8().children(text).children(credits.map(|c| c.flex_1().min_w_0())).into_any_element()
        } else {
            v_flex().gap_5().children(text.map(|text| div().w(px(own)).child(text))).children(credits).into_any_element()
        })
    }

    fn overview(&mut self, width: f32, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let Some(head) = &self.head else { return div() };
        let header = &head.header;
        let text = &header.overview;
        let mut name = DefaultHasher::new();
        text.plain.hash(&mut name);
        let of = (name.finish(), width.to_bits());
        if self.folds.0 != of {
            self.folds = (of, lines_of(&text.plain, px(14.), width, window) > LINES);
        }
        let (folds, open) = (self.folds.1, self.unfolded);
        let shown = (!text.is_empty()).then(|| {
            let block = div().id("overview").w_full().text_sm().line_height(px(22.)).text_color(p.on_surface);
            // Links and emphasis are only there where nothing is cut off.
            if folds && !open {
                block.line_clamp(LINES).child(SharedString::from(text.plain.clone())).test_support().into_any_element()
            } else {
                block.child(TextView::markdown(("overview-text", of.0), text.markdown.clone())).test_support().into_any_element()
            }
        });
        let more = (folds && !text.is_empty()).then(|| {
            fold("overview-more", tr(if open { "ShowLess" } else { "ShowMore" })).on_click(cx.listener(|this, _, _, cx| {
                this.unfolded = !this.unfolded;
                cx.notify();
            }))
        });
        let reveal = header.hidden.then(|| {
            fold("reveal", tr("FirstWordsShow")).tooltip(tr("SpoilerShow")).on_click(cx.listener(|this, _, _, cx| {
                if let Some(item) = &this.state.opened {
                    this.session.reveal(item);
                }
                cx.notify();
            }))
        });
        v_flex()
            .gap_2()
            .when(!header.tagline.is_empty(), |d| d.child(div().font_weight(FontWeight::MEDIUM).child(header.tagline.clone())))
            .children(shown)
            .children(more.or(reveal).map(|button| h_flex().child(button)))
            .when(!header.air_time.is_empty(), |d| d.child(div().text_sm().text_color(p.on_surface_variant).child(header.air_time.clone())))
    }

    fn credits(&self, p: Palette, cx: &mut Context<Self>) -> Div {
        let Some(head) = &self.head else { return div() };
        const IDS: [&str; 8] = ["credit-0", "credit-1", "credit-2", "credit-3", "credit-4", "credit-5", "credit-6", "credit-7"];
        let line = |(n, credit): (usize, &Credit)| {
            let few = credit.limit > 0 && credit.links.len() > credit.limit && !self.whole.contains(&n);
            let links = if few { &credit.links[..credit.limit] } else { &credit.links[..] };
            let more = few.then(|| {
                fold(("credit-more", n), tr("ShowMore")).ml_0().on_click(cx.listener(move |this, _, _, cx| {
                    this.whole.insert(n);
                    cx.notify();
                }))
            });
            h_flex()
                .items_start()
                .gap_3()
                .text_sm()
                .line_height(px(22.))
                .child(div().flex_none().w(px(88.)).text_color(p.on_surface_variant).child(credit.label.clone()))
                .child(v_flex().flex_1().min_w_0().child(self.parts(IDS[n % IDS.len()], links, ", ", p, cx)).children(more.map(|more| h_flex().child(more))))
        };
        let lines: Vec<_> = head.header.credits.iter().enumerate().map(line).collect();
        let web = head.header.web.iter().enumerate().map(|(n, link)| {
            let to = link.to.clone();
            h_flex()
                .id(("web", n))
                .role(Role::Link)
                .aria_label(link.text.clone())
                .h(px(28.))
                .px_3()
                .gap_1()
                .rounded(px(8.))
                .border_1()
                .border_color(p.outline)
                .text_xs()
                .text_color(p.on_surface_variant)
                .cursor_pointer()
                .focusable()
                .tab_stop(true)
                .hover(|s| s.bg(p.hover()))
                .focus_visible(|s| s.border_color(p.primary))
                .on_click(cx.listener(move |this, _, _, cx| to.iter().for_each(|to| this.leads(to, cx))))
                .child(link.text.clone())
                .child(Icon::new(assets::IconName::ExternalLink).with_size(px(12.)))
                .test_support()
        });
        let web: Vec<_> = web.collect();
        v_flex()
            .gap_1()
            .children(lines)
            .when(!web.is_empty(), |d| d.child(h_flex().pt_2().flex_wrap().gap_2().children(web)))
    }
}
