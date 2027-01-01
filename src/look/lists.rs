//! What pages with long lists have in common: the list that dissolves at its top, chips, menus of
//! choices, and the words when something is missing.

use std::ops::Range;
use std::rc::Rc;

use essefin_engine::jellyfin::library::menus::{Kind, Menu};
use essefin_engine::rules::problem::LoadProblem;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::component::{Icon, Sizable as _, VirtualList, VirtualListScrollHandle, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::material::{Material as _, Palette};
use super::widgets::empty_state;
use crate::pages::load_problem_text;
use crate::words::{TEXTS, tr};

/// A list with a scrollbar beside it. Scrolled, its rows dissolve into the page at the top: cut
/// off in a line, they looked sliced under whatever stands above the list. As in sympHH.
pub fn scrolling(list: VirtualList, handle: &VirtualListScrollHandle, p: Palette) -> Div {
    let fade = (-f32::from(handle.offset().y) / 32.).clamp(0., 1.);
    div()
        .relative()
        .flex_1()
        .min_h_0()
        .w_full()
        .child(list.track_scroll(handle).size_full())
        // Painted over the rows and clear of the scrollbar; it takes no clicks.
        .children((fade > 0.).then(|| {
            div().absolute().top_0().left_0().right_4().h(px(28.)).bg(linear_gradient(
                180.,
                linear_color_stop(p.surface.opacity(fade), 0.),
                linear_color_stop(p.surface.opacity(0.), 1.),
            ))
        }))
        .child(Scrollbar::vertical(handle))
}

/// One of a few kinds of what is shown.
pub fn filter_chip(id: impl Into<ElementId>, label: SharedString, selected: bool, p: Palette) -> Stateful<Div> {
    h_flex()
        .id(id)
        .role(Role::Tab)
        .aria_label(label.clone())
        .aria_selected(selected)
        .flex_none()
        .h(px(32.))
        .px_3()
        .gap_1()
        .items_center()
        .rounded(px(8.))
        .text_sm()
        .cursor_pointer()
        .focusable()
        .tab_stop(true)
        .border_1()
        .border_color(if selected { p.secondary_container } else { p.outline })
        .focus_visible(|s| s.border_color(p.primary))
        .map(|d| {
            if selected {
                d.bg(p.secondary_container).text_color(p.on_secondary_container).child(Icon::new(Lucide::Check).small())
            } else {
                d.text_color(p.on_surface_variant).hover(|s| s.bg(p.hover()))
            }
        })
        .child(label)
}

/// Something did not come. The whole page says so where there is nothing else to show.
pub fn problem(what: LoadProblem, whole: bool, busy: bool, p: Palette, again: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Div {
    let again = Button::new("again").rounded(ButtonRounded::Size(px(20.))).label(tr("Retry")).loading(busy).on_click(again);
    let said = load_problem_text(what);
    let icon = if what == LoadProblem::NoAnswer { Lucide::WifiOff } else { Lucide::ServerOff };
    if whole {
        let words = empty_state(icon, &tr("LoadErrorTitle"), &said, p).flex_none();
        return v_flex().flex_1().items_center().justify_center().child(words).child(again.primary());
    }
    h_flex()
        .flex_none()
        .px_5()
        .py_3()
        .gap_4()
        .rounded(px(16.))
        .bg(p.surface_container)
        .child(Icon::new(icon).small().text_color(p.on_surface_variant))
        .child(div().flex_1().text_sm().child(said))
        .child(again.outline())
}

// ---------------------------------------------------------------- menus of choices

const LINE: f32 = 36.;
const HIGHEST: f32 = 540.;

/// Told the id of what was picked.
pub type OnPick = Rc<dyn Fn(&str, &mut Window, &mut App)>;
/// Told the id of a group that is to be folded or unfolded.
pub type OnFold = Rc<dyn Fn(&'static str, &mut Window, &mut App)>;

/// Some of its groups are open; all of them without `folds`.
pub struct Choices {
    pub menu: std::sync::Arc<Menu>,
    pub on_pick: OnPick,
    pub folds: Option<(Vec<&'static str>, OnFold)>,
}

enum Line {
    Title { group: usize, open: bool },
    Choice { group: usize, n: usize },
}

impl Choices {
    fn lines(&self) -> Vec<Line> {
        let mut lines = Vec::new();
        for (group, of) in self.menu.groups.iter().enumerate() {
            let open = self.folds.as_ref().is_none_or(|(open, _)| open.contains(&of.id));
            if of.title.is_some() {
                lines.push(Line::Title { group, open });
            }
            if open {
                lines.extend((0..of.choices.len()).map(|n| Line::Choice { group, n }));
            }
        }
        lines
    }

    /// `id`: of what holds the choices; the button that opens them is given. It stays open: one
    /// may want to pick several.
    pub fn hang(self, id: &'static str, button: Button, opened: impl Fn(&mut Window, &mut App) + 'static) -> Popover {
        let choices = Rc::new(self);
        Popover::new((ElementId::from(id), "popover"))
            .anchor(Anchor::TopRight)
            .trigger(button)
            .p_2()
            .rounded(px(16.))
            .on_open_change(move |open, window, cx| {
                if *open {
                    opened(window, cx);
                }
            })
            .content(move |_, window, cx| {
                let lines = Rc::new(choices.lines());
                let room = (f32::from(window.viewport_size().height) - 180.).clamp(LINE, HIGHEST);
                let high = (lines.len() as f32 * LINE).min(room);
                let p = cx.m3();
                let choices = choices.clone();
                let of = lines.clone();
                let list = uniform_list("choices", lines.len(), move |range: Range<usize>, _, _| {
                    range.map(|n| choices.line(&of[n], p)).collect::<Vec<_>>()
                });
                div().id(id).w(px(264.)).h(px(high)).text_color(p.on_surface).child(list.size_full()).test_support()
            })
    }

    fn line(&self, line: &Line, p: Palette) -> AnyElement {
        let row = |id: ElementId, name: SharedString| {
            h_flex()
                .id(id)
                .role(Role::MenuItem)
                .aria_label(name)
                .h(px(LINE))
                .w_full()
                .px_3()
                .gap_3()
                .rounded(px(8.))
                .text_sm()
                .cursor_pointer()
                .focusable()
                .tab_stop(true)
                .border_1()
                .border_color(transparent_black())
                .focus_visible(|s| s.border_color(p.primary))
                .hover(|s| s.bg(p.hover()))
        };
        let room = || div().flex_none().size(px(18.)).flex().items_center().justify_center();
        let sign = |icon: Lucide, colour: Hsla| Icon::new(icon).with_size(px(18.)).text_color(colour);
        match *line {
            Line::Title { group, open } => {
                let of = &self.menu.groups[group];
                let title = tr(of.title.unwrap_or_default());
                let Some((_, on_fold)) = &self.folds else {
                    return h_flex().h(px(LINE)).px_3().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(p.on_surface_variant).child(title).into_any_element();
                };
                let (on_fold, id) = (on_fold.clone(), of.id);
                let on = of.choices.iter().filter(|c| c.on).count();
                row(("fold", group).into(), title.clone())
                    .aria_expanded(open)
                    .font_weight(FontWeight::MEDIUM)
                    .child(div().flex_1().min_w_0().truncate().child(title))
                    .when(on > 0, |d| d.child(div().px_2().rounded_full().bg(p.primary).text_xs().text_color(p.surface).child(on.to_string())))
                    .child(sign(if open { Lucide::ChevronUp } else { Lucide::ChevronDown }, p.on_surface_variant))
                    .on_click(move |_, window, cx| on_fold(id, window, cx))
                    .test_support()
                    .into_any_element()
            }
            Line::Choice { group, n } => {
                let of = &self.menu.groups[group];
                let choice = &of.choices[n];
                let mark = match (of.kind, choice.on, choice.down) {
                    (Kind::One, true, Some(down)) => room().child(sign(if down { Lucide::ArrowDown } else { Lucide::ArrowUp }, p.primary)),
                    (Kind::One, true, None) => room().child(sign(Lucide::Check, p.primary)),
                    (Kind::One, false, _) => room(),
                    (Kind::Any, true, _) => room().rounded(px(4.)).bg(p.primary).child(Icon::new(Lucide::Check).with_size(px(14.)).text_color(p.surface)),
                    (Kind::Any, false, _) => room().rounded(px(4.)).border_2().border_color(p.outline),
                };
                let (on_pick, id) = (self.on_pick.clone(), choice.id.clone());
                let text = choice.text.text(&|key, args| TEXTS.tr_args(key, args));
                row(SharedString::from(choice.id.clone()).into(), text.clone().into())
                    .aria_toggled(if choice.on { Toggled::True } else { Toggled::False })
                    .when(choice.on && of.kind == Kind::One, |d| d.bg(p.secondary_container))
                    .child(mark)
                    .child(div().flex_1().min_w_0().truncate().child(text))
                    .on_click(move |_, window, cx| on_pick(&id, window, cx))
                    .test_support()
                    .into_any_element()
            }
        }
    }
}
