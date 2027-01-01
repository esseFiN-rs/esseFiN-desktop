//! One line of a list: a small picture, what it is, and what is known about it at the right.

use std::cell::Cell;
use std::rc::Rc;

use essefin_engine::api::Client;
use essefin_engine::jellyfin::library::drawn::ListRow;
use essefin_engine::jellyfin::mediainfo::Chip;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::base::A11yDisabledExt as _;
use gpui_kit::component::menu::ShowContextMenu;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::cards::{Cards, Pick, Spot, Touched, progress_bar};
use super::icons::icon_for;
use super::material::Palette;
use super::pictures::{Source, picture};
use super::wait::{self, Clicked};
use super::walk::Walk;
use crate::words::tr;

/// How high a row is, and the words above the first one of a group.
pub const ROW: f32 = 56.;
pub const GROUP: f32 = 44.;

pub struct Row<'a> {
    pub id: ElementId,
    pub at: Spot,
    pub model: &'a ListRow,
    pub pick: Pick,
    pub client: &'a Client,
    pub walk: &'a Walk,
}

/// "A", "2011", "Unrated": what the rows under it have in common.
pub fn group_title(text: String, p: Palette) -> Div {
    h_flex().h(px(GROUP)).px_3().items_end().pb_1().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(p.primary).child(text)
}

/// What a row takes the keys with, and whether they are on it or on one of its buttons: only then
/// Tab goes to these.
pub fn keys_of(row: &ElementId, window: &mut Window, cx: &mut App) -> (FocusHandle, bool) {
    let keys = window.use_keyed_state((row.clone(), "keys"), cx, |_, cx| cx.focus_handle().tab_stop(true)).read(cx).clone();
    let here = window.last_input_was_keyboard() && keys.contains_focused(window, cx);
    (keys, here)
}

impl Row<'_> {
    pub fn draw<T: Cards>(self, p: Palette, window: &mut Window, cx: &mut Context<T>) -> impl IntoElement + use<T> {
        let Row { id, at, model, pick, client, walk } = self;
        let source = model.picture.clone().map(|url| Source { client: client.clone(), url, width: 0 });
        let (keys, here) = keys_of(&id, window, cx);
        walk.arrives(at, &keys, window, cx);
        let cx = &*cx;
        let mut lines = model.lines.iter().filter(|l| !l.is_empty()).cloned();
        let name = lines.clone().collect::<Vec<_>>().join(", ");
        let title = lines.next().unwrap_or_default();
        let more = lines.collect::<Vec<_>>().join(" · ");
        let selected = pick == Pick::Is(true);
        let touch = move |how: Touched| cx.listener(move |this: &mut T, _: &ClickEvent, window, cx| {
            cx.stop_propagation();
            this.touched(at, how, window, cx);
        });
        let place = Rc::new(Cell::new(Point::default()));
        let drawn = place.clone();
        let shade = || div().absolute().inset_0().flex().items_center().justify_center().bg(black().opacity(0.45));
        let face = div()
            .relative()
            .flex_none()
            .size(px(40.))
            .rounded(px(8.))
            .overflow_hidden()
            .bg(p.surface_container_high)
            .when(source.is_none(), |d| {
                d.flex().items_center().justify_center().child(Icon::new(icon_for(&model.icon)).with_size(px(20.)).text_color(p.on_surface_variant))
            })
            .child(div().absolute().inset_0().child(picture(source, model.blurhash.clone()).corners(px(8.))))
            .when_some(if let Pick::Is(on) = pick { Some(on) } else { None }, |d, on| {
                d.child(shade().when(on, |d| d.child(Icon::new(Lucide::Check).with_size(px(22.)).text_color(white()))))
            })
            .when(wait::is_on(&Clicked::Item(model.id.clone()), cx), |d| {
                d.child(shade().id("waits").child(Spinner::new().with_size(px(22.)).color(white())).test_support())
            });
        let buttons = h_flex()
            .flex_none()
            .gap_0p5()
            .when(model.played_button, |d| {
                let name = if model.played { "MarkUnplayed" } else { "MarkPlayed" };
                d.child(mark_button("mark-played", Lucide::Check, tr(name), model.played, here, p, touch(Touched::Played)))
            })
            .when(model.favorite_button, |d| {
                let name = if model.favorite { "RemoveFromFavorites" } else { "AddToFavorites" };
                d.child(mark_button("mark-favorite", Lucide::Heart, tr(name), model.favorite, here, p, touch(Touched::Favourite)))
            })
            .when(model.more_button, |d| {
                d.child(mark_button("row-more", Lucide::EllipsisVertical, tr("ButtonMore"), false, here, p, cx.listener(move |this, click: &ClickEvent, window, cx| {
                    cx.stop_propagation();
                    this.touched(at, Touched::Menu(click.position()), window, cx);
                })))
            });
        div()
            .on_children_prepainted(move |bounds, _, _| {
                if let Some(face) = bounds.first() {
                    drawn.set(face.center());
                }
            })
            .id(id)
            .test_support()
            .role(Role::ListItem)
            .aria_label(name)
            .group("row")
            .flex()
            .flex_none()
            .items_center()
            .h(px(ROW))
            .w_full()
            .px(px(10.))
            .gap_4()
            .rounded(px(12.))
            .cursor_pointer()
            .track_focus(&keys)
            .border_2()
            .border_color(transparent_black())
            .focus_visible(|s| s.border_color(p.primary))
            .when(selected, |d| d.bg(p.secondary_container))
            .when(!selected, |d| d.hover(|s| s.bg(p.hover())))
            .on_click(cx.listener(move |this, click: &ClickEvent, window, cx| this.touched(at, Touched::Open(click.modifiers()), window, cx)))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, press: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.touched(at, Touched::Menu(press.position), window, cx);
                }),
            )
            .on_action(cx.listener(move |this, _: &ShowContextMenu, window, cx| this.touched(at, Touched::Menu(place.get()), window, cx)))
            .child(face)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_sm().font_weight(FontWeight::MEDIUM).truncate().child(title))
                    .when(!more.is_empty(), |d| d.child(div().text_xs().text_color(p.on_surface_variant).truncate().child(more)))
                    .when(model.progress >= 0., |d| d.child(div().pt_1().max_w(px(180.)).child(progress_bar(model.progress, p)))),
            )
            .when(!model.badge.is_empty() && !model.played, |d| {
                d.child(div().flex_none().px_2().rounded_full().bg(p.primary).text_xs().font_weight(FontWeight::MEDIUM).text_color(p.surface).child(model.badge.clone()))
            })
            .child(chips(&model.info, p).flex_none().text_sm())
            .child(buttons)
            // (Scrolled to when Tab gets to it.)
            .a11y_disabled(false)
    }
}

/// A round button in a row. What is on is seen always, the others while the pointer is there or,
/// with `here`, the keys.
pub fn mark_button(id: &'static str, icon: Lucide, name: SharedString, on: bool, here: bool, p: Palette, click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> impl IntoElement {
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(name.clone())
        .size(px(32.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .focusable()
        .tab_stop(here)
        .border_2()
        .border_color(transparent_black())
        .focus_visible(|s| s.border_color(p.primary))
        .when(!on && !here, |d| d.invisible().group_hover("row", |s| s.visible()))
        .hover(|s| s.bg(p.hover()))
        .tooltip(move |window, cx| Tooltip::new(name.clone()).build(window, cx))
        .child(Icon::new(icon).with_size(px(18.)).text_color(if on { p.primary } else { p.on_surface_variant }))
        .on_click(click)
        .test_support()
}

/// Year, length, ratings …
pub fn chips(all: &[Chip], p: Palette) -> Div {
    let framed = |text: SharedString| div().px_1p5().rounded(px(4.)).border_1().border_color(p.outline).text_xs().child(text);
    let with = |icon: Lucide, colour: Hsla, text: String| h_flex().gap_1().child(Icon::new(icon).with_size(px(14.)).text_color(colour)).child(text);
    h_flex().gap_3().items_center().text_color(p.on_surface_variant).children(all.iter().map(|chip| match chip {
        Chip::Text(text) | Chip::EndsAt(text) => div().child(text.clone()),
        Chip::OfficialRating(text) => framed(text.clone().into()),
        Chip::ClosedCaptions => framed("CC".into()),
        Chip::Star(text) => with(Lucide::Star, p.primary, text.clone()),
        Chip::Critic { value, fresh } => with(if *fresh { Lucide::ThumbsUp } else { Lucide::ThumbsDown }, p.on_surface_variant, format!("{value}%")),
        Chip::Attribute(text) => div().px_1p5().rounded(px(4.)).bg(p.secondary_container).text_color(p.on_secondary_container).text_xs().child(text.clone()),
        Chip::Missing(text) => div().px_1p5().rounded(px(4.)).bg(p.error).text_color(p.surface).text_xs().child(text.clone()),
    }))
}
