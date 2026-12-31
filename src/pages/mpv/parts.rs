//! Pieces the tabs and the sheets have in common.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonRounded};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{ActiveTheme as _, Icon, h_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::look::material::Palette;

/// The manual has its texts in several.
pub fn in_one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// How high a control is.
pub const HIGH: f32 = 40.;

pub fn warning(cx: &App) -> Hsla {
    cx.theme().warning
}

pub fn mono(cx: &App) -> SharedString {
    cx.theme().mono_font_family.clone()
}

/// A button with words, as every page has them. Which kind is up to who asks.
pub fn pill(id: impl Into<ElementId>, icon: Option<Lucide>, label: impl Into<SharedString>) -> Button {
    let button = Button::new(id).rounded(ButtonRounded::Size(px(20.))).label(label);
    match icon {
        Some(icon) => button.icon(Icon::new(icon)),
        None => button,
    }
}

/// A button that is only a sign, for a row.
pub fn sign(id: impl Into<ElementId>, icon: Lucide, tooltip: SharedString) -> Button {
    Button::new(id).rounded(ButtonRounded::Size(px(20.))).icon(Icon::new(icon)).tooltip(tooltip)
}

/// A text field. `code`: what is in it is for mpv.
pub fn field<I: Into<ElementId>>(id: I, state: &Entity<InputState>, name: SharedString, code: bool, wrong: bool, p: Palette, cx: &App) -> impl IntoElement + use<I> {
    let input = Input::new(state).h(px(HIGH)).w_full().aria_label(name);
    let input = if code { input.font_family(mono(cx)).text_size(px(14.)) } else { input };
    let input = if wrong { input.border_color(p.error) } else { input };
    div().id(id).test_support().flex_1().min_w_0().child(input)
}

/// Shows a value, and opens what it can be chosen from.
#[derive(IntoElement)]
pub struct Pick {
    id: ElementId,
    name: SharedString,
    value: SharedString,
    /// Instead of a value.
    hint: SharedString,
    wrong: bool,
    p: Palette,
    on_click: Pressed,
}

type Pressed = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

pub fn pick(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    value: impl Into<SharedString>,
    hint: impl Into<SharedString>,
    wrong: bool,
    p: Palette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Pick {
    Pick { id: id.into(), name: name.into(), value: value.into(), hint: hint.into(), wrong, p, on_click: Box::new(on_click) }
}

impl RenderOnce for Pick {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = self.p;
        let focus = window.use_keyed_state((self.id.clone(), "keys"), cx, |_, cx| cx.focus_handle().tab_stop(true)).read(cx).clone();
        let lit = focus.is_focused(window);
        let (text, colour) = if self.value.is_empty() { (self.hint, p.on_surface_variant) } else { (self.value, p.on_surface) };
        h_flex()
            .id(self.id)
            .test_support()
            .role(Role::Button)
            .aria_label(self.name)
            .track_focus(&focus)
            .flex_1()
            .min_w_0()
            .h(px(HIGH))
            .pl_3()
            .pr_2()
            .gap_2()
            .rounded(cx.theme().radius)
            .bg(cx.theme().input_background())
            .border_1()
            .border_color(if self.wrong { p.error } else if lit { p.primary } else { p.outline })
            .cursor_pointer()
            .hover(move |d| d.bg(p.hover()))
            .child(div().flex_1().min_w_0().truncate().font_family(mono(cx)).text_size(px(14.)).text_color(colour).child(text))
            .child(Icon::new(Lucide::ChevronsUpDown).size(px(16.)).text_color(p.on_surface_variant))
            .on_click(self.on_click)
    }
}

pub fn badge(text: impl Into<SharedString>, strong: bool, p: Palette) -> Div {
    let (back, letters) = if strong { (p.primary, p.on_primary) } else { (p.secondary_container, p.on_secondary_container) };
    div().flex_none().h(px(20.)).px_2().rounded_full().bg(back).text_color(letters).text_xs().line_height(px(20.)).child(text.into())
}

/// What is said where there is nothing.
pub fn nothing(id: impl Into<ElementId>, icon: Lucide, text: impl Into<SharedString>, p: Palette) -> AnyElement {
    h_flex()
        .id(id)
        .test_support()
        .flex_none()
        .h(px(64.))
        .px_4()
        .gap_3()
        .rounded(px(16.))
        .bg(p.surface_container_low)
        .child(Icon::new(icon).size(px(20.)).flex_none().text_color(p.on_surface_variant))
        .child(div().flex_1().min_w_0().text_sm().text_color(p.on_surface_variant).child(text.into()))
        .into_any_element()
}
