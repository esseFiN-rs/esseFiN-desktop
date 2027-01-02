//! Home is put in order on the page itself: sections are dragged to their places, shown in another way or
//! hidden. Nothing on them can be opened meanwhile.

use std::cell::RefCell;
use std::rc::Rc;

use essefin_engine::jellyfin::cards::CardModel;
use essefin_engine::preferences::home_screen::{self as card, BANNER, LAYOUTS, WHOLE_WIDTH, slider_of, width_at};
use essefin_engine::settings::home_screen::{HomeLayout, NARROWEST, PARTS, Shape, WIDTH_STEP, moved, part_of};
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::{Disableable as _, Icon, Selectable as _, Sizable as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::stand::{BESIDE, SIDE, Stand, hero, shape_in, stand};
use super::{Banner, HomePage, TILE};
use crate::look::cards::progress_on_picture;
use crate::look::icons::icon_for;
use crate::look::material::{DISPLAY_FONT, Palette};
use crate::look::pictures::{Source, picture};
use crate::look::widgets::{headline_text, scroll_page, segmented};
use crate::shell;
use crate::words::{TEXTS, tr, tr_with};

/// The bar on the edge of a section: half of it lies over the frame.
const BAR: f32 = 38.;
/// Between two sections.
const GAP: f32 = 20.;
/// So near the top or the foot the page scrolls while something is dragged, and so far with each frame.
const EDGE: f32 = 72.;
const PULL: f32 = 14.;

/// A section, as it is drawn here.
struct Piece {
    part: &'static str,
    name: SharedString,
    shape: Shape,
}

/// What is being dragged, and where in it the pointer is.
#[derive(Clone)]
struct Carried {
    part: &'static str,
    name: SharedString,
    offset: Point<Pixels>,
}

impl Render for Carried {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use crate::look::material::Material as _;
        let p = cx.m3();
        // (At the pointer, wherever the section was taken.)
        div().pl(self.offset.x - px(20.)).pt(self.offset.y - px(20.)).child(
            h_flex()
                .h(px(44.))
                .pl_3()
                .pr_5()
                .gap_2()
                .rounded_full()
                .bg(p.surface_container_high)
                .border_2()
                .border_color(p.primary)
                .text_color(p.on_surface)
                .shadow_lg()
                .font_weight(FontWeight::MEDIUM)
                .child(Icon::new(Lucide::GripVertical).with_size(px(18.)).text_color(p.on_surface_variant))
                .child(self.name.clone()),
        )
    }
}

/// Where a section was drawn last.
#[derive(Clone, Debug, PartialEq)]
struct Drawn {
    part: &'static str,
    at: Bounds<Pixels>,
    /// In the column at the right.
    side: bool,
}

/// Where what is dragged comes to stand: before or after this one.
#[derive(Clone, Debug, PartialEq)]
struct Land {
    beside: &'static str,
    after: bool,
    side: bool,
}

/// The section nearest to the pointer tells where that is. None: it stays where it was.
fn landing(all: &[Drawn], part: &str, at: Point<Pixels>) -> Option<Land> {
    let away = |d: &&Drawn| {
        let past = |x: Pixels, from: Pixels, to: Pixels| f32::from((from - x).max(x - to).max(px(0.)));
        past(at.x, d.at.left(), d.at.right()).hypot(past(at.y, d.at.top(), d.at.bottom()))
    };
    let near = all.iter().min_by(|a, b| away(a).total_cmp(&away(b)))?;
    // (Nothing stands before the banner.)
    let after = near.part == BANNER || at.y > near.at.center().y;
    (near.part != part).then_some(Land { beside: near.part, after, side: near.side })
}

/// How far the page moves with the next frame, for what is dragged at this height.
fn pull(at: Pixels, view: Bounds<Pixels>) -> f32 {
    let near = |far: Pixels| (1. - f32::from(far) / EDGE).clamp(0., 1.) * PULL;
    near(at - view.top()) - near(view.bottom() - at)
}

/// The sections after one was put there.
fn put(parts: &[String], part: &str, land: &Land) -> Vec<String> {
    if land.beside != BANNER {
        return moved(parts, part, land.beside, land.after);
    }
    let mut new: Vec<String> = parts.iter().filter(|other| *other != part).cloned().collect();
    new.insert(0, part.to_owned());
    new
}

pub(super) struct Arranging {
    drawn: Rc<RefCell<Vec<Drawn>>>,
    /// What is being dragged, and where it would come to stand.
    carried: Option<&'static str>,
    land: Option<Land>,
    width: Entity<SliderState>,
    scroll: ScrollHandle,
    _width: Subscription,
}

impl HomePage {
    pub fn is_arranging(&self) -> bool {
        self.arranging.is_some()
    }

    /// Puts frames around the sections, which can be dragged then.
    pub fn arrange_it(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = slider_of(self.session.settings.app().home_width());
        let slider = SliderState::new().min(NARROWEST as f32).max(WHOLE_WIDTH as f32).step(WIDTH_STEP as f32).default_value(now as f32);
        let width = cx.new(|_| slider);
        let _width = cx.subscribe(&width, |this, _, event: &SliderEvent, cx| {
            if let SliderEvent::Change(to) = event {
                this.session.settings.app().set_home_width(width_at(to.start() as u32));
                cx.notify();
            }
        });
        self.arranging = Some(Arranging { drawn: Rc::default(), carried: None, land: None, width, scroll: ScrollHandle::new(), _width });
        self.focus.focus(window, cx);
        cx.notify();
    }

    /// Everything is kept already. False: nobody was arranging.
    pub fn leave_it(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let was = self.arranging.take().is_some();
        if was {
            self.focus.focus(window, cx);
            cx.notify();
        }
        was
    }

    #[cfg(test)]
    pub fn arranged_by(&self) -> &ScrollHandle {
        &self.arranging.as_ref().expect("somebody arranges it").scroll
    }

    fn pieces(&self) -> Vec<Piece> {
        let piece = |(part, shape): &(String, Shape)| {
            let (part, name, _) = PARTS.iter().find(|(known, ..)| known == part)?;
            Some(Piece { part, name: tr(name), shape: *shape })
        };
        self.frame.parts.iter().filter_map(piece).collect()
    }

    fn drop_it(&mut self, what: &Carried, cx: &mut Context<Self>) {
        let Some(land) = self.arranging.as_mut().and_then(|a| a.land.take()) else { return };
        let (user, two) = (&self.session.settings, self.arranged().is_some_and(|stand| !stand.side.is_empty()));
        let (before, app) = (user.home_parts(), user.app());
        let shape = shape_in(self.frame.layout, land.side, card::shape_of(app, what.part)).filter(|_| two);
        if let Some(shape) = shape {
            app.set_home_shape(what.part, shape);
        }
        let now = put(&before, what.part, &land);
        if now != before {
            user.set_home_parts(&now);
        }
        cx.notify();
    }

    /// Where the sections stand here; none: nobody arranges them.
    fn arranged(&self) -> Option<Stand> {
        self.arranging.as_ref()?;
        let shapes: Vec<Shape> = self.pieces().iter().map(|piece| piece.shape).collect();
        Some(stand(self.frame.layout, self.frame.room, &shapes, self.frame.banner))
    }

    // ------------------------------------------------------------ drawing

    pub(super) fn arrange(&mut self, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let pieces = self.pieces();
        let stand = self.arranged().unwrap_or_default();
        self.follow_the_pointer(window, cx);
        let layout = self.frame.layout;
        let Some(arranging) = &self.arranging else { return div().into_any_element() };
        arranging.drawn.borrow_mut().clear();
        let scroll = arranging.scroll.clone();
        let here = |n: usize, side: bool, cx: &mut Context<Self>| {
            // (The arrows lead past what stands over and under it.)
            let column = if side { &stand.side } else { &stand.main };
            let place = column.iter().position(|other| *other == n);
            let before = place.and_then(|at| at.checked_sub(1)).map(|at| column[at]).or_else(|| (layout == HomeLayout::Tiles && !side).then(|| stand.side.last().copied()).flatten());
            let after = place.and_then(|at| column.get(at + 1).copied()).or_else(|| (layout == HomeLayout::Tiles && side).then(|| stand.main.first().copied()).flatten());
            let wide = if side { stand.side_wide } else { stand.wide };
            self.piece(&pieces[n], [before, after].map(|n| n.map(|n| pieces[n].part)), side, wide, p, cx)
        };
        let main: Vec<_> = stand.main.iter().map(|n| here(*n, false, cx)).collect();
        let side: Vec<_> = stand.side.iter().map(|n| here(*n, true, cx)).collect();
        let banner = self.frame.banner.then(|| self.banner_piece(layout == HomeLayout::Tiles && !side.is_empty(), p, cx));
        let column = v_flex().w_full().max_w(px(self.frame.room)).mx_auto().gap(px(GAP));
        let under = |all: Vec<AnyElement>| v_flex().flex_1().min_w_0().gap(px(GAP)).children(all);
        let column = match layout {
            HomeLayout::TwoColumns if !side.is_empty() => {
                let left = under(banner.into_iter().chain(main).collect());
                column.child(div().flex().items_start().gap(px(BESIDE)).child(left).child(under(side).flex_none().w(px(SIDE))))
            }
            HomeLayout::Tiles if !side.is_empty() => {
                let left = div().flex().flex_none().w(px(hero(self.frame.room))).children(banner);
                column.child(div().flex().gap(px(16.)).child(left).child(under(side))).children(main)
            }
            _ => column.children(banner).children(main),
        };
        div()
            .id("arranging")
            .size_full()
            .min_h_0()
            .flex()
            .flex_col()
            .on_drag_move(cx.listener(|this, event: &DragMoveEvent<Carried>, _, cx| {
                let part = event.drag(cx).part;
                if let Some(arranging) = &mut this.arranging {
                    arranging.carried = Some(part);
                }
                cx.notify();
            }))
            .on_drop(cx.listener(|this, what: &Carried, _, cx| this.drop_it(what, cx)))
            .child(self.arranging_head(p, window, cx))
            .child(scroll_page("arrange", &scroll).padding(px(32.), px(0.)).child(column))
            .children(self.not_shown(p, cx))
            .test_support()
            .into_any_element()
    }

    /// While something is dragged: where it would land, and whether the page has to move.
    fn follow_the_pointer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(arranging) = &mut self.arranging else { return };
        // (What was let go elsewhere stays where it was.)
        arranging.carried = arranging.carried.filter(|_| cx.has_active_drag());
        let Some(part) = arranging.carried else {
            arranging.land = None;
            return;
        };
        let at = window.mouse_position();
        // (Under the page is what is not shown.)
        if at.y > arranging.scroll.bounds().bottom() {
            arranging.land = None;
            return;
        }
        arranging.land = landing(&arranging.drawn.borrow(), part, at);
        let (scroll, by) = (&arranging.scroll, pull(at.y, arranging.scroll.bounds()));
        let (now, far) = (scroll.offset(), scroll.max_offset().y);
        let to = (now.y + px(by)).clamp(-far, px(0.));
        if to != now.y {
            scroll.set_offset(point(now.x, to));
            window.request_animation_frame();
        }
    }

    fn arranging_head(&self, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let named = shell::around(cx).named;
        let pill = |id: &'static str, name: &str| Button::new(id).rounded(ButtonRounded::Size(px(20.))).h(px(40.)).px_5().label(tr(name));
        let reset = pill("arrange-reset", "Reset").outline().on_click(cx.listener(|this, _, window, cx| this.ask_to_reset(window, cx)));
        let done = pill("arrange-done", "HomeScreenDone").primary().on_click(cx.listener(|this, _, window, cx| {
            this.leave_it(window, cx);
        }));
        let names: Vec<SharedString> = LAYOUTS.iter().map(|(_, name)| tr(name)).collect();
        let now = LAYOUTS.iter().position(|(layout, _)| *layout == self.frame.layout);
        let layouts = segmented("arrange-layout", &names, now, cx.listener(|this, picked: &Vec<usize>, _, cx| {
            if let Some((layout, _)) = picked.first().and_then(|n| LAYOUTS.get(*n)) {
                this.session.settings.app().set_home_layout(*layout);
                cx.notify();
            }
        }));
        let width = self.session.settings.app().home_width();
        let slider = self.arranging.as_ref().map(|a| div().id("arrange-width").test_support().w(px(200.)).child(Slider::new(&a.width).accessibility_label(tr("HomeScreenWidth"))));
        let wide = h_flex()
            .gap_3()
            .text_sm()
            .child(div().text_color(p.on_surface_variant).child(tr("HomeScreenWidth")))
            .children(slider)
            .child(div().whitespace_nowrap().child(width_text(width)));
        let words = v_flex()
            .flex_1()
            .min_w_0()
            .when(!named, |d| d.child(headline_text(tr("HomeScreenArranging").into())))
            .when(named, |d| d.child(div().font_family(DISPLAY_FONT).text_lg().font_weight(FontWeight::MEDIUM).child(tr("HomeScreenArranging"))))
            .child(div().text_sm().text_color(p.on_surface_variant).child(tr("HomeScreenArrangingHelp")));
        let room = self.wide(window, cx);
        div().flex_none().w_full().px_8().pt(px(if named { 0. } else { 24. })).pb_2().child(
            v_flex()
                .w_full()
                .max_w(px(room))
                .mx_auto()
                .gap_4()
                .child(h_flex().gap_2().child(words).child(reset).child(done))
                .child(h_flex().flex_wrap().gap_x_6().gap_y_2().items_center().child(layouts).child(wide)),
        )
    }

    fn ask_to_reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (ask, this) = (card::ask(&TEXTS, true), cx.weak_entity());
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let this = this.clone();
            dialog.title(ask.title.clone()).description(ask.text.clone()).ok_text(ask.yes.clone()).cancel_text(tr("ButtonCancel")).show_cancel(true).on_ok(move |_, window, cx| {
                _ = this.update(cx, |this, cx| {
                    card::reset(&this.session);
                    let now = slider_of(this.session.settings.app().home_width());
                    if let Some(arranging) = &this.arranging {
                        arranging.width.update(cx, |state, cx| state.set_value(now as f32, window, cx));
                    }
                    cx.notify();
                });
                true
            })
        });
    }

    /// The sections that are hidden. A click brings one back, and what is let go here is hidden too.
    fn not_shown(&self, p: Palette, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let user = &self.session.settings;
        let banner = (!self.frame.banner).then(|| (BANNER, card::banner_names(user).0));
        let parts = card::parts(user).into_iter().filter(|(_, on)| !on).map(|((part, name, _), _)| (*part, *name));
        let chips: Vec<_> = banner.into_iter().chain(parts).map(|(part, name)| {
            Button::new(SharedString::from(format!("show:{part}")))
                .outline()
                .rounded(ButtonRounded::Size(px(18.)))
                .h(px(36.))
                .icon(Icon::new(Lucide::Plus))
                .label(tr(name))
                .on_click(cx.listener(move |this, _, _, cx| this.show_part(part, true, cx)))
        }).collect();
        let carried = self.arranging.as_ref().is_some_and(|a| a.carried.is_some());
        (carried || !chips.is_empty()).then(|| {
            let foot = shell::around(cx).foot;
            h_flex()
                .id("arrange-not-shown")
                .flex_none()
                .w_full()
                .px_8()
                .pt_3()
                .pb(px(12. + foot))
                .gap_2()
                .flex_wrap()
                .border_t_1()
                .border_color(p.outline_variant)
                .bg(p.surface)
                .child(div().pr_2().text_sm().text_color(p.on_surface_variant).child(tr("HomeScreenNotShown")))
                .children(chips)
                .drag_over::<Carried>(move |style, _, _, _| style.bg(p.secondary_container))
                .on_drop(cx.listener(|this, what: &Carried, _, cx| this.show_part(what.part, false, cx)))
                .test_support()
        })
    }

    fn show_part(&mut self, part: &str, shown: bool, cx: &mut Context<Self>) {
        let user = &self.session.settings;
        if part == BANNER { user.set_home_banner_shown(shown) } else { user.set_home_part_shown(part, shown) }
        cx.notify();
    }

    /// The frame around a section, with its bar on the edge and a line where something would land.
    fn framed(&self, part: &'static str, side: bool, bar: Div, sketch: AnyElement, p: Palette) -> Stateful<Div> {
        let arranging = self.arranging.as_ref();
        let (drawn, land) = (arranging.map(|a| a.drawn.clone()).unwrap_or_default(), arranging.and_then(|a| a.land.as_ref()));
        let carried = arranging.is_some_and(|a| a.carried == Some(part));
        let line = land.filter(|land| land.beside == part).map(|land| {
            let line = h_flex().absolute().left(px(-5.)).right_0().h(px(10.)).gap_1();
            let line = if land.after { line.bottom(px(-GAP / 2. - 5.)) } else { line.top(px(-GAP / 2. - 5.)) };
            line.child(div().flex_none().size(px(10.)).rounded_full().bg(p.primary)).child(div().flex_1().h(px(3.)).rounded_full().bg(p.primary)).id("landing").test_support()
        });
        div()
            .id(SharedString::from(format!("section:{part}")))
            .relative()
            .flex_none()
            .w_full()
            .min_w_0()
            .pt(px(BAR / 2.))
            .child(canvas(move |at, _, _| drawn.borrow_mut().push(Drawn { part, at, side }), |_, _, _, _| ()).absolute().inset_0())
            .child(
                div()
                    .w_full()
                    .h_full()
                    .pt(px(BAR / 2. + 11.))
                    .px(px(14.))
                    .pb(px(14.))
                    .rounded(px(22.))
                    .border_1()
                    .when(!carried, |d| d.border_dashed().border_color(p.outline))
                    .when(carried, |d| d.border_color(p.primary).bg(p.surface_container_low).opacity(0.5))
                    .child(sketch),
            )
            .child(
                bar.absolute()
                    .top_0()
                    .left(px(18.))
                    .max_w(relative(0.92))
                    .h(px(BAR))
                    .px(px(6.))
                    .rounded_full()
                    .border_1()
                    .border_color(p.outline_variant)
                    .bg(p.surface_container_high),
            )
            .children(line)
    }

    fn name_on_bar(icon: Lucide, name: SharedString, p: Palette) -> Div {
        h_flex()
            .min_w_0()
            .pl_2()
            .pr_1()
            .gap_2()
            .child(Icon::new(icon).with_size(px(16.)).text_color(p.on_surface_variant))
            .child(div().min_w_0().truncate().text_sm().font_weight(FontWeight::MEDIUM).child(name))
    }

    /// `beside`: what stands over it and under it.
    fn piece(&self, piece: &Piece, beside: [Option<&'static str>; 2], side: bool, wide: f32, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        let part = piece.part;
        let name = piece.name.clone();
        let button = |id: &str, icon: Lucide, says: SharedString| {
            let whole = format!("{says}: {name}");
            Button::new(SharedString::from(format!("{id}:{part}"))).ghost().p_0().size(px(28.)).rounded(ButtonRounded::Size(px(14.))).icon(Icon::new(icon)).tooltip(says).accessibility_label(whole)
        };
        let [up, down] = [("up", Lucide::ChevronUp, "MoveUp", beside[0], false), ("down", Lucide::ChevronDown, "MoveDown", beside[1], true)].map(|(id, icon, says, to, after)| {
            button(id, icon, tr(says)).disabled(to.is_none()).on_click(cx.listener(move |this, _, _, cx| {
                if let Some(to) = to {
                    let user = &this.session.settings;
                    user.set_home_parts(&moved(&user.home_parts(), part, to, after));
                    cx.notify();
                }
            }))
        });
        let shapes = SHAPES.map(|(shape, id, icon, says)| {
            button(id, icon, tr(says)).selected(piece.shape == shape).on_click(cx.listener(move |this, _, _, cx| {
                this.session.settings.app().set_home_shape(part, shape);
                cx.notify();
            }))
        });
        let hide = button("hide", Lucide::EyeOff, tr("Hide")).on_click(cx.listener(move |this, _, _, cx| this.show_part(part, false, cx)));
        let line = || div().flex_none().mx_1().w(px(1.)).h(px(18.)).bg(p.outline_variant);
        let bar = h_flex()
            .child(Self::name_on_bar(Lucide::GripVertical, name.clone(), p))
            .child(h_flex().flex_none().child(up).child(down))
            .child(line())
            .child(h_flex().flex_none().gap_0p5().children(shapes))
            .child(line())
            .child(div().flex_none().child(hide));
        let what = Carried { part, name: name.clone(), offset: Point::default() };
        self.framed(part, side, bar, self.sketch(part, piece.shape, wide - 30., p), p)
            .cursor_grab()
            .on_drag(what, |what, offset, _, cx| cx.new(|_| Carried { offset, ..what.clone() }))
            .test_support()
            .into_any_element()
    }

    fn banner_piece(&self, tall: bool, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        let name = tr(card::banner_names(&self.session.settings).0);
        let hide = Button::new("hide:banner")
            .ghost()
            .p_0()
            .size(px(28.))
            .rounded(ButtonRounded::Size(px(14.)))
            .icon(Icon::new(Lucide::EyeOff))
            .tooltip(tr("Hide"))
            .accessibility_label(format!("{}: {name}", tr("Hide")))
            .on_click(cx.listener(|this, _, _, cx| this.show_part(BANNER, false, cx)));
        let first = div().px_1().text_xs().text_color(p.on_surface_variant).whitespace_nowrap().child(tr("HomeScreenPartFirst"));
        let bar = h_flex().child(Self::name_on_bar(Lucide::Pin, name, p)).child(first).child(hide);
        let high = match self.frame.layout {
            HomeLayout::BigPicture => 260.,
            HomeLayout::Compact => 84.,
            HomeLayout::Tiles => 280.,
            _ => 150.,
        };
        let b = self.banner.as_ref();
        let sketch = div().relative().w_full().h(px(high)).when(tall, |d| d.h_full().min_h(px(high))).rounded(px(16.)).bg(p.surface_container_low).children(b.map(|b| still(b, p)));
        self.framed(BANNER, false, bar, sketch.into_any_element(), p).when(tall, |d| d.h_full()).test_support().into_any_element()
    }

    /// What is in a section, as pictures that nobody can click on.
    fn sketch(&self, part: &str, shape: Shape, wide: f32, p: Palette) -> AnyElement {
        let Some(row) = self.rows.iter().find(|row| part_of(&row.shelf.id) == part) else {
            return h_flex().h(px(56.)).px_2().text_sm().text_color(p.on_surface_variant).child(tr("HomeScreenEmptyPart")).into_any_element();
        };
        let cards = &row.shelf.cards;
        let small = self.frame.layout == HomeLayout::Compact || wide < 560.;
        let tiles = shape == Shape::Grid && ["smalllibrarytiles", "librarybuttons"].contains(&part);
        let high = match cards.first().map_or(1., |card| card.aspect) {
            _ if tiles => TILE.height,
            a if a > 1.2 => if small { 76. } else { 107. },
            _ => if small { 108. } else { 150. },
        };
        let face = |card: &CardModel, high: f32| {
            let source = card.image_url.clone().map(|url| Source { client: self.session.client.clone(), url, width: 0 });
            div()
                .relative()
                .flex_none()
                .w(px((high * card.aspect.max(0.1)).round()))
                .h(px(high))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(12.))
                .bg(p.surface_container_high)
                .child(Icon::new(icon_for(&card.icon)).with_size(px(20.)).text_color(p.on_surface_variant))
                .child(div().absolute().inset_0().child(picture(source, card.blurhash.clone()).corners(px(12.))))
                .when(card.progress >= 0., |d| d.child(div().absolute().left_2().right_2().bottom_2().child(progress_on_picture(card.progress, p))))
        };
        let one = high * cards.first().map_or(1., |card| card.aspect.max(0.1)) + 12.;
        let in_a_line = (wide / one).ceil().max(1.) as usize;
        match shape {
            Shape::Row => h_flex().w_full().gap_3().overflow_hidden().children(cards.iter().take(in_a_line).map(|card| face(card, high))).into_any_element(),
            Shape::Grid => {
                // (Only whole ones, in two lines.)
                let whole = ((wide + 12.) / one).floor().max(1.) as usize;
                v_flex().w_full().gap_3().children(cards.chunks(whole).take(2).map(|line| h_flex().gap_3().children(line.iter().map(|card| face(card, high))))).into_any_element()
            }
            Shape::List => {
                let line = |card: &CardModel| {
                    let name = card.lines.iter().find(|l| !l.is_empty()).unwrap_or(&card.fallback_text).clone();
                    h_flex().gap_3().child(face(card, 36.)).child(div().flex_1().min_w_0().truncate().text_sm().child(name))
                };
                v_flex().w_full().gap_2().children(cards.iter().take(3).map(line)).into_any_element()
            }
        }
    }
}

/// The three ways to show a section, with the ids of their buttons, their signs and what they are called.
pub const SHAPES: [(Shape, &str, Lucide, &str); 3] = [
    (Shape::Row, "row", Lucide::GalleryHorizontal, "HomeScreenShapeRow"),
    (Shape::Grid, "grid", Lucide::LayoutGrid, "HomeScreenShapeGrid"),
    (Shape::List, "list", Lucide::List, "HomeScreenShapeList"),
];

/// How wide Home gets, in words.
pub fn width_text(width: Option<u32>) -> SharedString {
    width.map_or_else(|| tr("HomeScreenAsWindow"), |width| tr_with("HomeScreenPixels", &[&width.to_string()]))
}

/// The banner without its buttons.
fn still(b: &Banner, p: Palette) -> Div {
    let corner = px(16.);
    div()
        .absolute()
        .inset_0()
        .child(div().absolute().inset_0().child(picture(b.picture.clone(), b.blurhash.clone()).corners(corner)))
        .child(div().absolute().inset_0().rounded(corner).bg(linear_gradient(90., linear_color_stop(p.surface.opacity(0.8), 0.1), linear_color_stop(p.surface.opacity(0.1), 1.))))
        .child(
            v_flex()
                .absolute()
                .inset_0()
                .px_6()
                .justify_center()
                .child(div().font_family(DISPLAY_FONT).text_size(px(30.)).line_height(px(36.)).font_weight(FontWeight::MEDIUM).truncate().child(b.title.clone()))
                .child(div().text_sm().truncate().child(b.line.clone())),
        )
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use gpui_kit::{Bounds, point, px, size};

    use super::{BANNER, Drawn, Land, PULL, landing, pull, put};

    fn at(part: &'static str, x: f32, y: f32, side: bool) -> Drawn {
        Drawn { part, at: Bounds::new(point(px(x), px(y)), size(px(300.), px(100.))), side }
    }

    #[test]
    fn a_section_lands_beside_the_nearest_one() {
        let all = [at(BANNER, 0., 0., false), at("resume", 0., 120., false), at("nextup", 0., 240., false), at("livetv", 400., 0., true)];
        let to = |x: f32, y: f32| landing(&all, "nextup", point(px(x), px(y))).map(|land| (land.beside, land.after, land.side));
        assert_eq!(to(100., 130.), Some(("resume", false, false)));
        assert_eq!(to(100., 200.), Some(("resume", true, false)));
        // Between two it is the nearer one, and where it was it stays.
        assert_eq!(to(100., 225.), Some(("resume", true, false)));
        assert_eq!((to(100., 235.), to(100., 900.)), (None, None));
        // The banner stays first, and the other column counts as well.
        assert_eq!(to(100., 5.), Some((BANNER, true, false)));
        assert_eq!(to(500., 90.), Some(("livetv", true, true)));
        assert_eq!(landing(&[], "nextup", point(px(0.), px(0.))), None);
    }

    #[test]
    fn what_lands_is_put_there() {
        let parts = ["a", "b", "c"].map(str::to_owned);
        let to = |part: &str, beside: &'static str, after: bool| put(&parts, part, &Land { beside, after, side: false }).join("");
        assert_eq!([to("c", "a", false), to("a", "b", true), to("a", "c", true), to("b", BANNER, true)], ["cab", "bac", "bca", "bac"]);
    }

    /// Faster the nearer to the edge, and not at all elsewhere.
    #[test]
    fn the_page_moves_near_its_edges() {
        let view = Bounds::new(point(px(0.), px(100.)), size(px(500.), px(600.)));
        assert_eq!([pull(px(400.), view), pull(px(100.), view), pull(px(700.), view)], [0., PULL, -PULL]);
        assert!(pull(px(120.), view) > pull(px(150.), view) && pull(px(50.), view) == PULL);
    }
}
