//! What to go on with, as each layout of the page shows it.

use essefin_engine::jellyfin::route::route_for_item;
use essefin_engine::jellyfin::route::Route;
use essefin_engine::jellyfin::start::Start;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::{BANNER, Banner, HomePage, POSTER};
use crate::look::cards::progress_bar;
use crate::look::material::{DISPLAY_FONT, Palette};
use crate::look::pictures::picture;
use crate::look::wait::{self, Clicked};
use crate::pages::Said;
use crate::shell;
use crate::words::tr;

const CORNER: Pixels = px(24.);
/// The words over a picture that fills the top of the page, and how far it reaches under them.
const OVER: f32 = 400.;
const UNDER: f32 = 88.;
const LOW: f32 = 112.;
const TILE: f32 = 452.;

/// A click that opens this.
fn opens(route: &Route, cx: &mut Context<HomePage>) -> impl Fn(&ClickEvent, &mut Window, &mut App) + use<> {
    let (this, route) = (cx.weak_entity(), route.clone());
    move |_, _, cx| _ = this.update(cx, |_, cx| cx.emit(Said::Open(Box::new(route.clone()))))
}

/// Where it will be.
fn place(high: f32, p: Palette) -> AnyElement {
    div().flex_none().w_full().h(px(high)).rounded(CORNER).bg(p.surface_container_low).into_any_element()
}

/// A shade in the colour of the page, darker (or lighter) at the words, so that they stand out.
fn shade(angle: f32, (from, at): (f32, f32), (to, until): (f32, f32), p: Palette) -> Div {
    div().absolute().inset_0().bg(linear_gradient(angle, linear_color_stop(p.surface.opacity(from), at), linear_color_stop(p.surface.opacity(to), until)))
}

impl HomePage {
    /// `high`: as on a page about a film.
    fn play_button(&self, b: &Banner, high: Option<f32>, cx: &mut Context<Self>) -> Button {
        // What was not watched yet begins at its beginning.
        let start = Start::resume(b.top.item.clone());
        let play = Clicked::Button(cx.entity_id(), "banner-play");
        Button::new("banner-play")
            .rounded(ButtonRounded::Size(px(high.unwrap_or(40.) / 2.)))
            .when_some(high, |d, high| d.h(px(high)))
            .primary()
            .icon(Icon::new(Lucide::Play))
            .loading(wait::is_on(&play, cx))
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(Said::Play(Box::new(start.clone()), play.clone()))))
    }

    fn buttons(&self, b: &Banner, high: Option<f32>, cx: &mut Context<Self>) -> Div {
        let details = Button::new("banner-details").rounded(ButtonRounded::Size(px(high.unwrap_or(40.) / 2.))).when_some(high, |d, high| d.h(px(high)).px_5());
        h_flex()
            .gap_2()
            .child(self.play_button(b, high, cx).label(b.play.clone()).when(high.is_some(), |d| d.px_5()))
            .child(details.outline().label(tr("ButtonDetails")).on_click(opens(&route_for_item(&b.top.item, None), cx)))
    }

    fn title(&self, b: &Banner, size: f32, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div()
            .id("banner-title")
            .font_family(DISPLAY_FONT)
            .font_weight(FontWeight::MEDIUM)
            .text_size(px(size))
            .line_height(px((size * 1.1).round()))
            .truncate()
            .cursor_pointer()
            .on_click(opens(&route_for_item(&b.top.item, None), cx))
            .child(b.title.clone())
    }

    /// Its poster on its own backdrop, as sympHH shows an album.
    pub(super) fn banner(&self, b: Option<&Banner>, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        let Some(b) = b else { return place(BANNER, p) };
        div()
            .id("banner")
            .test_support()
            .relative()
            .flex_none()
            .w_full()
            .h(px(BANNER))
            .rounded(CORNER)
            .bg(p.surface_container_low)
            .child(div().absolute().inset_0().child(picture(b.picture.clone(), b.blurhash.clone()).corners(CORNER)))
            .child(shade(90., (0.86, 0.25), (0.12, 1.), p).rounded(CORNER))
            .child(
                h_flex()
                    .absolute()
                    .inset_0()
                    .p_8()
                    .gap(px(28.))
                    .items_center()
                    .child(
                        div()
                            .id("banner-poster")
                            .relative()
                            .flex_none()
                            .w(px(POSTER.width))
                            .h(px(POSTER.height))
                            .rounded(px(16.))
                            .bg(p.surface_container_high)
                            .shadow_lg()
                            .cursor_pointer()
                            .on_click(opens(&route_for_item(&b.top.item, None), cx))
                            .child(picture(b.poster.clone(), b.poster_blurhash.clone()).corners(px(16.))),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_1()
                            .child(div().text_xs().font_weight(FontWeight::MEDIUM).child(b.eyebrow.to_uppercase()))
                            .child(self.title(b, 44., cx))
                            .when(!b.line.is_empty(), |d| d.child(div().text_sm().truncate().child(b.line.clone())))
                            .children(b.progress.map(|done| div().pt_2().w(px(280.)).child(progress_bar(done, p))))
                            .child(self.buttons(b, None, cx).pt_3()),
                    ),
            )
            .into_any_element()
    }

    /// How high the picture behind the top of the page is. On a very wide page it would be a strip.
    fn behind(window: &Window, cx: &App) -> f32 {
        (shell::room(window, cx) * 0.3).clamp(OVER + 32. + UNDER, 720.)
    }

    /// The picture over the whole width of the page. It fades into the page, where the first row begins
    /// on it.
    pub(super) fn picture_behind(&self, b: Option<&Banner>, p: Palette, window: &Window, cx: &App) -> AnyElement {
        let area = div().absolute().top_0().left_0().right_0().h(px(Self::behind(window, cx)));
        area.when_none(&b, |d| d.child(shade(180., (0., 0.), (1., 1.), p).bg(linear_gradient(180., linear_color_stop(p.surface_container_low, 0.), linear_color_stop(p.surface, 1.)))))
            .when_some(b, |d, b| {
                d.child(div().absolute().inset_0().child(picture(b.picture.clone(), b.blurhash.clone())))
                    .child(shade(90., (0.82, 0.05), (0., 0.85), p))
                    // (A little more than all of it, so that no edge is left at the foot.)
                    .child(shade(180., (0., 0.45), (1., 0.98), p))
            })
            .into_any_element()
    }

    /// The words on that picture.
    pub(super) fn over_the_picture(&self, b: Option<&Banner>, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        let words = v_flex().flex_none().w_full().h(px(OVER)).justify_end().pb(px(56.));
        let Some(b) = b else { return words.into_any_element() };
        let size = if self.frame.room < 900. { 52. } else { 72. };
        words
            .id("banner")
            .test_support()
            .gap_2()
            .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(b.eyebrow.to_uppercase()))
            .child(self.title(b, size, cx))
            .when(!b.line.is_empty(), |d| d.child(div().truncate().child(b.line.clone())))
            .children(b.progress.map(|done| div().pt_2().w(px(340.)).max_w_full().child(progress_bar(done, p))))
            .child(self.buttons(b, Some(48.), cx).pt_4())
            .into_any_element()
    }

    /// A tile as high as what stands beside it.
    pub(super) fn large_tile(&self, b: Option<&Banner>, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        let corner = px(28.);
        let tile = div().relative().w_full().h_full().min_h(px(TILE)).rounded(corner).bg(p.surface_container_low);
        let Some(b) = b else { return tile.into_any_element() };
        tile.id("banner")
            .test_support()
            .child(div().absolute().inset_0().child(picture(b.picture.clone(), b.blurhash.clone()).corners(corner)))
            .child(shade(180., (0., 0.45), (0.92, 1.), p).rounded(corner))
            .child(
                h_flex()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .p_5()
                    .gap_4()
                    .items_end()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_1()
                            .child(div().text_xs().font_weight(FontWeight::MEDIUM).child(b.eyebrow.to_uppercase()))
                            .child(self.title(b, 34., cx))
                            .when(!b.line.is_empty(), |d| d.child(div().text_sm().truncate().child(b.line.clone())))
                            .children(b.progress.map(|done| div().pt_2().w_full().child(progress_bar(done, p)))),
                    )
                    .child(self.play_button(b, Some(48.), cx).w(px(48.)).tooltip(b.play.clone())),
            )
            .into_any_element()
    }

    /// One line of it, over small cards.
    pub(super) fn low_banner(&self, b: Option<&Banner>, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        let Some(b) = b else { return place(LOW, p) };
        div()
            .id("banner")
            .test_support()
            .relative()
            .flex_none()
            .w_full()
            .h(px(LOW))
            .rounded(CORNER)
            .bg(p.surface_container_low)
            .child(div().absolute().inset_0().child(picture(b.picture.clone(), b.blurhash.clone()).corners(CORNER)))
            .child(shade(90., (0.86, 0.25), (0.3, 1.), p).rounded(CORNER))
            .child(
                h_flex()
                    .absolute()
                    .inset_0()
                    .px_6()
                    .gap_6()
                    .items_center()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_0p5()
                            .child(self.title(b, 26., cx))
                            .when(!b.line.is_empty(), |d| d.child(div().text_sm().truncate().child(b.line.clone())))
                            .children(b.progress.map(|done| div().pt_2().w(px(280.)).max_w_full().child(progress_bar(done, p)))),
                    )
                    .child(self.buttons(b, None, cx).flex_none()),
            )
            .into_any_element()
    }
}
