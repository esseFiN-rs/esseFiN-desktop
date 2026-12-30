//! The window: title bar, rail, and the panel the pages are shown in.

use essefin_engine::jellyfin::route::Route;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{Icon, Sizable as _, TitleBar, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::look::material::{self, DISPLAY_FONT, Material as _, Palette};
use crate::look::scroll::Momentum;
use crate::look::widgets::{PANEL_CORNER, corner_cover, empty_state, headline, page_header};
use crate::places::{FAVOURITES, HOME, Places};

actions!(essefin, [GoBack, ToggleFullscreen]);

const RAIL: Pixels = px(88.);

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("escape", GoBack, Some("Shell && !Input")),
        KeyBinding::new("alt-left", GoBack, Some("Shell")),
        KeyBinding::new("f11", ToggleFullscreen, Some("Shell")),
    ]);
}

pub struct Shell {
    places: Places,
    focus: FocusHandle,
    momentum: Momentum,
}

impl Shell {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        Self { places: Places::default(), focus, momentum: Momentum::default() }
    }

    pub fn go(&mut self, to: Route, cx: &mut Context<Self>) {
        if self.places.go(to) {
            self.shown_afresh(cx);
        }
    }

    pub fn back(&mut self, cx: &mut Context<Self>) {
        if self.places.back() {
            self.shown_afresh(cx);
        }
    }

    fn shown_afresh(&mut self, cx: &mut Context<Self>) {
        // What still coasts belongs to the page before.
        self.momentum.stop();
        cx.notify();
    }

    fn title_bar(&self, p: Palette) -> impl IntoElement {
        TitleBar::new().h(px(52.)).child(
            h_flex().w_full().min_w_0().items_center().gap_2().child(
                h_flex()
                    .flex_1()
                    .gap_2()
                    .items_center()
                    .font_family(DISPLAY_FONT)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(logo(px(26.), p))
                    .child("esseFiN"),
            ),
        )
    }

    fn rail(&self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let tabs = [("Home", Lucide::House, HOME), ("Favourites", Lucide::Heart, FAVOURITES)];
        v_flex().w(RAIL).h_full().flex_none().items_center().pt_3().gap_4().children(tabs.into_iter().map(
            |(label, icon, route)| {
                let selected = *self.places.now() == route;
                let fg = if selected { p.on_secondary_container } else { p.on_surface_variant };
                v_flex()
                    .id(label)
                    .items_center()
                    .gap_1()
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| this.go(route.clone(), cx)))
                    .child(
                        div()
                            .w(px(56.))
                            .h(px(32.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .when(selected, |d| d.bg(p.secondary_container))
                            .when(!selected, |d| d.hover(|s| s.bg(p.hover())))
                            .child(Icon::new(icon).with_size(px(22.)).text_color(fg)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_weight(if selected { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                            .text_color(if selected { p.on_surface } else { p.on_surface_variant })
                            .child(label),
                    )
            },
        ))
    }

    fn page(&self, p: Palette) -> impl IntoElement {
        let (title, icon) = match self.places.now() {
            Route::Home { tab: 1 } => ("Favourites", Lucide::Heart),
            _ => ("Home", Lucide::House),
        };
        v_flex()
            .flex_1()
            .min_h_0()
            .child(page_header(headline(title), "", p))
            .child(empty_state(icon, "Not built yet", "This page comes with one of the next steps.", p))
    }
}

/// Until esseFiN has a mark of its own.
fn logo(size: Pixels, p: Palette) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(size)
        .rounded(size * 0.28)
        .bg(p.primary)
        .child(Icon::new(Lucide::Clapperboard).with_size(size * 0.62).text_color(p.surface))
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // A colour scheme change fades in over a few frames.
        if material::animate(cx) {
            window.request_animation_frame();
        }
        let p = cx.m3();
        // Shortcuts need focus somewhere inside the window.
        if window.focused(cx).is_none() {
            self.focus.focus(window, cx);
        }
        v_flex()
            .relative()
            .key_context("Shell")
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &GoBack, _, cx| this.back(cx)))
            .on_action(|_: &ToggleFullscreen, window, _| window.toggle_fullscreen())
            .on_mouse_down(MouseButton::Navigate(NavigationDirection::Back), cx.listener(|this, _, _, cx| this.back(cx)))
            .size_full()
            .bg(p.surface_container)
            .text_color(p.on_surface)
            // First, so that it sees scrolling before the lists do.
            .child(self.momentum.catcher())
            .child(self.title_bar(p))
            .child(
                h_flex().flex_1().min_h_0().pb_3().child(self.rail(p, cx)).child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .mr_3()
                        .relative()
                        .rounded(PANEL_CORNER)
                        .bg(p.surface)
                        .overflow_hidden()
                        .child(self.page(p))
                        .child(corner_cover(false, PANEL_CORNER, p.surface_container))
                        .child(corner_cover(true, PANEL_CORNER, p.surface_container)),
                ),
            )
    }
}
