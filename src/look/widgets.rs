//! The pieces the pages are made of, as sympHH has them.

use std::rc::Rc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::base::{InteractiveElementExt as _, ScrollBounce};
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::component::{Disableable as _, Icon, IconName, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::material::{DISPLAY_FONT, Material as _, Palette};
use crate::shell::around;

/// How round the corners of the page's panel are.
pub const PANEL_CORNER: Pixels = px(24.);

/// How much of something is here, as a line that fills.
pub fn progress(percent: u8, width: Pixels, p: Palette) -> Div {
    let here = div().h_full().w(relative(f32::from(percent.min(100)) / 100.)).rounded_full().bg(p.primary);
    div().flex_none().w(width).h(px(4.)).rounded_full().overflow_hidden().bg(p.secondary_container).child(here)
}

pub fn headline(text: impl Into<SharedString>) -> Div {
    div().font_family(DISPLAY_FONT).text_size(px(32.)).line_height(px(40.)).child(text.into())
}

pub fn headline_text(text: String) -> Div {
    div().font_family(DISPLAY_FONT).text_size(px(32.)).line_height(px(40.)).truncate().child(text)
}

pub fn page_header(title: impl IntoElement, detail: impl Into<SharedString>, p: Palette) -> Div {
    v_flex()
        .flex_none()
        .px_8()
        .pt_8()
        .pb_4()
        .gap_1()
        .child(title)
        .child(div().text_sm().text_color(p.on_surface_variant).child(detail.into()))
}

pub fn empty_state(icon: Lucide, title: &str, body: &str, p: Palette) -> Div {
    v_flex()
        .flex_1()
        .items_center()
        .justify_center()
        .gap_3()
        .p_8()
        .child(
            div()
                .size(px(72.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(p.secondary_container)
                .child(Icon::new(icon).with_size(px(32.)).text_color(p.on_secondary_container)),
        )
        .child(div().text_xl().child(title.to_string()))
        .child(
            div()
                .max_w(px(420.))
                .text_sm()
                .text_center()
                .text_color(p.on_surface_variant)
                .child(body.to_string()),
        )
}

pub fn back_button(
    label: SharedString,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    h_flex().child(
        Button::new("back")
            .ghost()
            .rounded(ButtonRounded::Size(px(20.)))
            .icon(Icon::new(IconName::ArrowLeft))
            .label(label)
            .on_click(on_click),
    )
}

pub fn icon_button(id: &'static str, icon: impl Into<Icon>, tooltip: impl Into<SharedString>) -> Button {
    Button::new(id).ghost().rounded(ButtonRounded::Size(px(20.))).icon(icon.into()).tooltip(tooltip)
}

/// Told the place of what was picked.
type OnPick = Rc<dyn Fn(&Vec<usize>, &mut Window, &mut App)>;

/// One choice out of a few, as a rounded track with a pill for each: the
/// chosen one filled, the others plain.
#[derive(IntoElement)]
pub struct Choice {
    id: SharedString,
    labels: Vec<SharedString>,
    /// An icon for each, to show in place of its name, which is then the
    /// tooltip. Empty: the names are shown.
    icons: Vec<Lucide>,
    chosen: Option<usize>,
    usable: bool,
    /// The pills share the track's width evenly, where it is given more
    /// than it needs.
    even: bool,
    on_pick: OnPick,
    style: StyleRefinement,
}

impl Styled for Choice {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for Choice {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.m3();
        let pills = self.labels.iter().enumerate().map(|(n, label)| {
            let pill = Button::new(ElementId::named_usize(self.id.clone(), n)).rounded(ButtonRounded::Size(px(18.))).h(px(36.)).disabled(!self.usable);
            let pill = match self.icons.get(n) {
                Some(icon) => pill.w(px(44.)).icon(Icon::new(*icon)).tooltip(label.clone()),
                None => pill.px_3().label(label.clone()),
            };
            let pill = if self.chosen == Some(n) { pill.primary() } else { pill.ghost() };
            let on_pick = self.on_pick.clone();
            pill.when(self.even, |pill| pill.flex_1()).on_click(move |_, window, cx| on_pick(&vec![n], window, cx))
        });
        let mut track = h_flex().flex_none().p_1().gap_0p5().rounded(px(22.)).bg(p.surface_container_high).children(pills);
        track.style().refine(&self.style);
        track
    }
}

/// One choice out of a few, by its place among `labels`. None may be chosen.
pub fn segmented(
    id: impl Into<SharedString>,
    labels: &[SharedString],
    selected: impl Into<Option<usize>>,
    on_pick: impl Fn(&Vec<usize>, &mut Window, &mut App) + 'static,
) -> Choice {
    Choice {
        id: id.into(),
        labels: labels.to_vec(),
        icons: Vec::new(),
        chosen: selected.into(),
        usable: true,
        even: false,
        on_pick: Rc::new(on_pick),
        style: StyleRefinement::default(),
    }
}

/// One choice out of a few that are told apart by an icon, by its place
/// among `options`. Each has its name as a tooltip.
pub fn icon_choice(
    id: &'static str,
    options: &[(Lucide, SharedString)],
    selected: usize,
    on_pick: impl Fn(&Vec<usize>, &mut Window, &mut App) + 'static,
) -> Choice {
    Choice {
        icons: options.iter().map(|(icon, _)| *icon).collect(),
        ..segmented(id, &options.iter().map(|(_, name)| name.clone()).collect::<Vec<_>>(), selected, on_pick)
    }
}

/// One of `options`, each a value and its name.
pub fn choices<T: Copy + PartialEq + 'static>(
    id: &'static str,
    options: &[(T, SharedString)],
    selected: T,
    usable: bool,
    on_pick: impl Fn(&T, &mut Window, &mut App) + 'static,
) -> Choice {
    let values: Vec<T> = options.iter().map(|(value, _)| *value).collect();
    Choice {
        id: id.into(),
        labels: options.iter().map(|(_, label)| label.clone()).collect(),
        icons: Vec::new(),
        chosen: values.iter().position(|value| *value == selected),
        usable,
        // Of equal width where the track is given more room than it needs.
        even: true,
        on_pick: Rc::new(move |picked: &Vec<usize>, window: &mut Window, cx: &mut App| {
            if let Some(value) = picked.first().and_then(|&n| values.get(n)) {
                on_pick(value, window, cx);
            }
        }),
        style: StyleRefinement::default(),
    }
}

/// One row on the Settings page: label and detail on the left, control on the right.
pub fn setting_row(label: impl IntoElement, detail: impl IntoElement, control: impl IntoElement, p: Palette) -> Div {
    h_flex()
        .gap_6()
        .items_center()
        .justify_between()
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(div().child(label))
                .child(div().text_xs().text_color(p.on_surface_variant).child(detail)),
        )
        .child(control)
}

pub fn section(title: impl Into<SharedString>, content: impl IntoElement) -> impl IntoElement {
    v_flex()
        .w_full()
        .min_w_0()
        .gap_3()
        .child(div().font_family(DISPLAY_FONT).text_lg().font_weight(FontWeight::MEDIUM).child(title.into()))
        .child(content)
}

/// A page that scrolls as a whole, from the position kept in `scroll`.
pub fn scroll_page(id: &'static str, scroll: &ScrollHandle) -> ScrollPage {
    ScrollPage { id, scroll: scroll.clone(), content: v_flex().p_8().gap_8(), alone: false }
}

/// Like `overflow_y_scrollbar`, which keeps the position to itself and
/// forgets it when the page isn't drawn, as while a video covers it.
#[derive(IntoElement)]
pub struct ScrollPage {
    id: &'static str,
    scroll: ScrollHandle,
    content: Div,
    /// It stands over the pages: nothing floats over its foot.
    alone: bool,
}

impl ScrollPage {
    /// For what stands over the pages.
    pub fn padding(mut self, sides: Pixels, gap: Pixels) -> Self {
        (self.content, self.alone) = (self.content.p(sides).gap(gap), true);
        self
    }
}

impl ParentElement for ScrollPage {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.content.extend(elements);
    }
}

impl RenderOnce for ScrollPage {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        // (What floats over the foot of the page covers nothing once it is scrolled to its end.)
        let foot = if self.alone { 0. } else { around(cx).foot };
        let content = self.content.when(foot > 0., |d| d.child(div().flex_none().h(px(foot - 32.))));
        let area = div()
            .id(self.id)
            .size_full()
            .flex()
            .flex_col()
            .track_scroll(&self.scroll)
            .overflow_y_scroll()
            // Without it, sideways moves the page down where nothing scrolls sideways.
            .lock_scroll_axis()
            .child(content.flex_none().w_full().min_h_full());
        v_flex()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .child(ScrollBounce::new((ElementId::from(self.id), "bounce"), &self.scroll, area))
            .child(Scrollbar::vertical(&self.scroll))
    }
}

/// What lies outside a rounded top corner of the page's panel, painted over
/// the page. The panel clips what scrolls in it to a rectangle, not to its
/// rounding, so a picture that reaches its edges, as an artist's banner
/// does, would fill the corner square once it has scrolled past it.
pub fn corner_cover(right: bool, radius: Pixels, colour: Hsla) -> impl IntoElement {
    let cover = canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let top = bounds.top();
            let (edge, inward) = if right { (bounds.right(), -radius) } else { (bounds.left(), radius) };
            // The corner's square, less the quarter circle the panel fills.
            let mut shape = PathBuilder::fill();
            shape.move_to(point(edge, top + radius));
            shape.line_to(point(edge, top));
            shape.line_to(point(edge + inward, top));
            shape.arc_to(point(radius, radius), px(0.), false, right, point(edge, top + radius));
            shape.close();
            if let Ok(path) = shape.build() {
                window.paint_path(path, colour);
            }
        },
    )
    .absolute()
    .top_0()
    .size(radius);
    if right { cover.right_0() } else { cover.left_0() }
}

/// What a page's things lie on.
pub fn card(p: Palette) -> Div {
    div().rounded(px(20.)).bg(p.surface_container)
}

#[cfg(test)]
mod tests {
    use gpui_kit::component::h_flex;
    use gpui_kit::prelude::*;
    use gpui_kit::{
        Context, Modifiers, ScrollDelta, ScrollEvent, ScrollHandle, TestAppContext, VisualTestContext, Window, div, point, px, size,
    };

    use super::scroll_page;

    /// A page twice as high as the window, with a row that has 300 px more than it shows and one
    /// that has nothing more.
    struct Page {
        page: ScrollHandle,
        row: ScrollHandle,
    }

    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let row = |id, wide| h_flex().id(id).w_full().flex_none().h(px(100.)).overflow_x_scroll().child(div().flex_none().w(px(wide)).h_full());
            div().size_full().flex().child(
                scroll_page("page", &self.page)
                    .child(row("long", 836.).track_scroll(&self.row))
                    .child(row("short", 100.))
                    .child(div().flex_none().h(px(1000.))),
            )
        }
    }

    fn page(cx: &mut TestAppContext) -> (ScrollHandle, ScrollHandle, &mut VisualTestContext) {
        cx.update(gpui_kit::init);
        let (page, row) = (ScrollHandle::new(), ScrollHandle::new());
        let view = Page { page: page.clone(), row: row.clone() };
        let (_, cx) = cx.add_window_view(|_, _| view);
        cx.simulate_resize(size(px(600.), px(500.)));
        cx.run_until_parked();
        (page, row, cx)
    }

    fn wheel(cx: &mut VisualTestContext, y: f32, by: (f32, f32)) {
        cx.simulate_mouse_move(point(px(100.), px(y)), None, Modifiers::default());
        cx.simulate_event(ScrollEvent {
            position: point(px(100.), px(y)),
            delta: ScrollDelta::Pixels(point(px(by.0), px(by.1))),
            ..Default::default()
        });
        cx.run_until_parked();
    }

    #[gpui_kit::test]
    fn sideways_moves_a_row_and_never_the_page(cx: &mut TestAppContext) {
        let (page, row, cx) = page(cx);
        // The row that has nothing more to show.
        wheel(cx, 210., (-50., 0.));
        assert_eq!(page.offset().y, px(0.));
        // The one that has, to its end and past it.
        wheel(cx, 80., (-50., 0.));
        assert_eq!((row.offset().x, page.offset().y), (px(-50.), px(0.)));
        wheel(cx, 80., (-900., 0.));
        wheel(cx, 80., (-50., 0.));
        assert_eq!((row.offset().x, page.offset().y), (px(-300.), px(0.)));
        // Over nothing at all.
        wheel(cx, 400., (-50., 0.));
        assert_eq!(page.offset().y, px(0.));
        // Down is still down.
        wheel(cx, 400., (0., -40.));
        assert_eq!(page.offset().y, px(-40.));
    }
}
