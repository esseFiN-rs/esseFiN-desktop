//! The card "Home screen": its rows are drawn here, with small drawings to choose from and a bar for
//! each tab and each section.

use essefin_engine::preferences::home_screen::{BANNER, EDIT, LAYOUT, LAYOUTS, LOOK, PLACE, PLACES, SECTIONS, TABS, WIDTH, order, shaped, shown, width_at};
use essefin_engine::preferences::{Bar, Choice, Kind, Row};
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::base::A11yDisabledExt as _;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Disableable as _, Icon, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use serde_json::Value;

use super::drawings::{self, Choices, WINDOW};
use super::SettingsPage;
use crate::look::icons::icon_for;
use crate::look::material::Palette;
use crate::look::rows::keys_of;
use crate::pages::home::arrange::{SHAPES, width_text};
use crate::pages::home::sight::Sight;
use crate::shell;
use crate::words::tr;

/// What is beside the page of the settings, and in a card of it.
const AROUND: f32 = 2. * 32. + 2. * 20.;

/// Somebody wants to arrange Home on the page itself.
pub struct Arrange;

/// What is said beside the slider of the width.
pub(super) fn says(id: &str, now: f64) -> Option<SharedString> {
    (id == WIDTH).then(|| width_text(width_at(now as u32)))
}

/// Whether this row is drawn here.
pub(super) fn is_drawn(id: &str) -> bool {
    [LOOK, PLACE, TABS, LAYOUT, SECTIONS].contains(&id)
}

/// The sign of a tab.
fn sign(bar: &Bar) -> Lucide {
    match bar.sign.as_str() {
        "home" => Lucide::House,
        "favorite" => Lucide::Heart,
        other => icon_for(other),
    }
}

impl SettingsPage {
    /// `place`: where it stands, when it was looked for.
    pub(super) fn home_row(&mut self, row: &Row, place: Option<&str>, narrow: bool, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let head = v_flex()
            .children(place.map(|place| div().text_xs().text_color(p.primary).child(place.to_owned())))
            .child(div().child(row.label.clone()))
            .when(!row.help.is_empty() && row.id != LOOK, |d| d.child(div().max_w(px(640.)).text_xs().text_color(p.on_surface_variant).child(row.help.clone())));
        match &row.kind {
            Kind::Actions { buttons, .. } => self.live(row, head, buttons, p, window, cx).into_any_element(),
            Kind::Choice { options, now } => v_flex().gap_3().child(head).child(self.drawn(row, options, *now, p, window, cx)).into_any_element(),
            Kind::Bars(all) => v_flex().gap_3().child(head).child(self.bars(row, all, narrow, p, cx)).into_any_element(),
            _ => head.into_any_element(),
        }
    }

    /// The window as it will look, and the way to Home itself.
    fn live(&self, row: &Row, head: Div, buttons: &[Choice], p: Palette, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let room = (shell::room(window, cx) - AROUND).max(200.);
        let wide = room.min(WINDOW.width);
        let sight = self.home.as_ref().and_then(WeakEntity::upgrade).map_or_else(|| Sight::of_nobody(&self.app), |home| home.read(cx).sight());
        let rows = || self.shown.iter().flat_map(|page| &page.cards).flat_map(|card| &card.rows);
        let bars = rows().find_map(|row| if let (TABS, Kind::Bars(all)) = (row.id.as_str(), &row.kind) { Some(all) } else { None });
        let mut tabs: Vec<(Lucide, SharedString)> = bars.into_iter().flatten().filter(|bar| bar.on != Some(false)).map(|bar| (sign(bar), bar.label.clone().into())).collect();
        if tabs.is_empty() {
            tabs = vec![(Lucide::House, tr("Home")), (Lucide::Heart, tr("Favorites"))];
        }
        // (Home is the page that is drawn.)
        let home = tabs.iter().position(|(icon, _)| *icon == Lucide::House).unwrap_or(0);
        let choices = Choices {
            place: self.app.tab_place(),
            layout: self.app.home_layout(),
            width: self.app.home_width().map(|wide| wide as f32 / f32::from(window.viewport_size().width)),
            tabs: &tabs,
            open: home,
            sight: &sight,
        };
        let small = div().id("home-preview").test_support().role(Role::Image).aria_label(row.label.clone()).flex_none().child(drawings::window(&choices, wide, p));
        let button = buttons.iter().map(|button| {
            let (id, value) = (row.id.clone(), button.value.clone());
            let name = SharedString::from(format!("{id}:{}", value.as_str().unwrap_or_default()));
            let button = Button::new(name).primary().rounded(ButtonRounded::Size(px(20.))).icon(Icon::new(Lucide::GripVertical)).label(button.label.clone());
            h_flex().child(button.on_click(cx.listener(move |this, _, _, cx| this.set(&id, &value, cx))))
        });
        let words = v_flex()
            .flex_1()
            .min_w_0()
            .gap_4()
            .child(head.child(div().pt_1().text_xs().text_color(p.on_surface_variant).child(row.help.clone())))
            .children(button);
        let beside = room >= WINDOW.width + 260.;
        div().id(SharedString::from(row.id.clone())).test_support().flex().when(!beside, |d| d.flex_col()).items_start().gap_5().child(small).child(words)
    }

    /// Small drawings, one of which is chosen.
    fn drawn(&self, row: &Row, options: &[Choice], now: Option<usize>, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        // (In a narrow window they stand closer, so that none is alone in a second line.)
        let room = shell::room(window, cx) - AROUND;
        let (around, between) = if room < 7. * 112. + 6. * 10. { (4., 4.) } else { (8., 10.) };
        let one = |(n, option): (usize, &Choice)| {
            let id = ElementId::from((SharedString::from(row.id.clone()), n));
            let (keys, _) = keys_of(&id, window, cx);
            let (of, value, chosen) = (row.id.clone(), option.value.clone(), now == Some(n));
            let drawing = match row.id.as_str() {
                PLACE => drawings::place(PLACES[n].0, p),
                _ => drawings::layout(LAYOUTS[n].0, p),
            };
            v_flex()
                .id(id)
                .role(Role::RadioButton)
                .aria_label(option.label.clone())
                .aria_toggled(if chosen { Toggled::True } else { Toggled::False })
                .items_center()
                .gap(px(7.))
                .p(px(around))
                .rounded(px(14.))
                .border_2()
                .border_color(if chosen { p.primary } else { p.outline_variant })
                .when(chosen, |d| d.bg(p.secondary_container).text_color(p.on_secondary_container))
                .when(!chosen, |d| d.hover(|s| s.bg(p.hover())))
                .cursor_pointer()
                .focus_visible(|s| s.shadow(vec![BoxShadow { color: p.primary, offset: Point::default(), blur_radius: px(0.), spread_radius: px(2.), inset: false }]))
                .child(drawing)
                .child(div().text_size(px(13.)).line_height(px(17.)).font_weight(FontWeight::MEDIUM).child(option.label.clone()))
                .on_click(cx.listener(move |this, _, _, cx| this.set(&of, &value, cx)))
                .test_support()
                .track_focus(&keys)
                .a11y_disabled(false)
        };
        let all: Vec<_> = options.iter().enumerate().map(one).collect();
        h_flex().id(SharedString::from(row.id.clone())).test_support().role(Role::RadioGroup).aria_label(row.label.clone()).flex_wrap().gap(px(between)).children(all)
    }

    /// A bar for each tab or section: what it is, its place, and whether it is there.
    fn bars(&self, row: &Row, all: &[Bar], narrow: bool, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let moving: Vec<&Bar> = all.iter().filter(|bar| bar.moves).collect();
        let line = |bar: &Bar| {
            let name: SharedString = bar.label.clone().into();
            let button = |id: &str, icon: Lucide, says: SharedString, value: Option<Value>, cx: &mut Context<Self>| {
                let of = row.id.clone();
                Button::new(SharedString::from(format!("{id}:{}", bar.value)))
                    .ghost()
                    .p_0()
                    .size(px(32.))
                    .rounded(ButtonRounded::Size(px(16.)))
                    .icon(Icon::new(icon))
                    .accessibility_label(format!("{says}: {name}"))
                    .tooltip(says)
                    .disabled(value.is_none())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(value) = &value {
                            this.set(&of, value, cx);
                        }
                    }))
            };
            let at = moving.iter().position(|other| other.value == bar.value);
            let moved = |to: Option<usize>| {
                let mut new: Vec<String> = moving.iter().map(|bar| bar.value.clone()).collect();
                new.swap(at?, to?);
                Some(order(&new))
            };
            let arrows = bar.moves.then(|| {
                let up = button("up", Lucide::ChevronUp, tr("MoveUp"), moved(at.and_then(|n| n.checked_sub(1))), cx);
                let down = button("down", Lucide::ChevronDown, tr("MoveDown"), moved(at.map(|n| n + 1).filter(|n| *n < moving.len())), cx);
                h_flex().flex_none().child(up).child(down)
            });
            let shapes = bar.shape.map(|now| {
                let shapes = SHAPES.map(|(shape, id, icon, says)| button(id, icon, tr(says), Some(shaped(&bar.value, shape)), cx).selected(shape == now));
                h_flex().flex_none().gap_0p5().children(shapes)
            });
            let on = bar.on != Some(false);
            let small = |text: &str| div().flex_none().text_xs().text_color(p.on_surface_variant).child(tr(text));
            let (of, value) = (row.id.clone(), bar.value.clone());
            let switch = bar.on.map(|on| {
                Switch::new(SharedString::from(format!("{}:{}", row.id, bar.value)))
                    .checked(on)
                    .accessibility_label(bar.label.clone())
                    .on_click(cx.listener(move |this, on: &bool, _, cx| this.set(&of, &shown(&value, *on), cx)))
            });
            let words = v_flex()
                .flex_1()
                .min_w_0()
                .child(div().text_sm().font_weight(FontWeight::MEDIUM).truncate().child(bar.label.clone()))
                .when(!narrow && !bar.what.is_empty(), |d| d.child(div().text_xs().text_color(p.on_surface_variant).truncate().child(bar.what.clone())));
            h_flex()
                // (By what it is, so that the keys go with it.)
                .id(SharedString::from(format!("bar:{}", bar.value)))
                .test_support()
                .role(Role::ListItem)
                .aria_label(bar.label.clone())
                .min_h(px(if bar.what.is_empty() { 46. } else { 52. }))
                .pl_4()
                .pr_3()
                .gap_3()
                .rounded(px(16.))
                .border_1()
                .border_color(if on { transparent_black() } else { p.outline_variant })
                .when(on, |d| d.bg(p.surface_container))
                .when(!bar.sign.is_empty(), |d| d.child(Icon::new(sign(bar)).with_size(px(20.)).text_color(p.on_surface_variant)))
                .child(words)
                .children((bar.value == BANNER).then(|| small("HomeScreenPartFirst")))
                .children(shapes)
                .children(arrows)
                .children((bar.on.is_none()).then(|| small("HomeScreenPartStays").w(px(36.)).text_right()))
                .children(switch)
        };
        let lines: Vec<_> = all.iter().map(line).collect();
        v_flex().id(SharedString::from(row.id.clone())).test_support().role(Role::List).aria_label(row.label.clone()).w_full().gap(px(7.)).children(lines)
    }

    /// The button that leads to Home was clicked.
    pub(super) fn is_edit(id: &str, value: &Value) -> bool {
        id == LOOK && value == EDIT
    }
}
