//! Cards: how many go beside each other, how large they are, and how one is drawn.

use std::cell::Cell;
use std::rc::Rc;

use essefin_engine::api::Client;
use essefin_engine::jellyfin::cards::CardModel;
use essefin_engine::settings::app::PictureSize;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::base::A11yDisabledExt as _;
use gpui_kit::component::menu::ShowContextMenu;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::icons::icon_for;
use super::material::Palette;
use super::pictures::{Source, picture};
use super::rows::keys_of;
use super::wait::{self, Clicked};
use super::walk::{Part, Walk};
use crate::words::tr;

/// Around a card's picture, so that the hover tint shows.
pub const RIM: f32 = 8.;
/// Between two cards.
pub const BETWEEN: f32 = 8.;
/// Of a card's picture.
pub const CORNER: Pixels = px(16.);

/// The round button that plays, and its icon. Smaller on small lying pictures, or it would lie on the
/// buttons under it.
fn play_size(picture: Size<f32>) -> (f32, f32) {
    if picture.width < 240. && picture.height < 120. { (32., 18.) } else { (48., 22.) }
}

/// How narrow a card gets at most, by the shape of its picture. sympHH's covers are 184.
fn narrowest(aspect: f32) -> f32 {
    match aspect {
        a if a > 3. => 376.,
        a if a > 1.2 => 264.,
        _ => 184.,
    }
}

/// How the cards fill a list `room` wide: how many go in a row, and how wide each is. As many as
/// fit; what would be left over at the right is shared among them, so that a row ends where the
/// list does. `pictures`: how large somebody wants them.
pub fn grid(room: f32, aspect: f32, pictures: PictureSize) -> (usize, f32) {
    fill(room, narrowest(aspect), pictures)
}

/// The same with small cards.
pub fn narrow_grid(room: f32, aspect: f32, pictures: PictureSize) -> (usize, f32) {
    fill(room, if aspect > 1.2 { 188. } else { 124. }, pictures)
}

fn fill(room: f32, usual: f32, pictures: PictureSize) -> (usize, f32) {
    let room = room.max(0.);
    let fit = |narrowest: f32| ((room + BETWEEN) / (narrowest + BETWEEN)).floor().max(1.);
    // (Large ones never stand alone where two of the usual size fit.)
    let columns = fit(pictures.of(usual)).max(fit(usual).min(2.));
    (columns as usize, (room + BETWEEN) / columns - BETWEEN)
}

/// The picture of a card this wide.
pub fn picture_of(card: f32, aspect: f32) -> Size<f32> {
    let width = (card - 2. * RIM).max(0.);
    size(width, (width / aspect.max(0.1)).round())
}

/// A card with this picture and so many lines of words.
pub fn size_of(picture: Size<f32>, lines: usize) -> Size<f32> {
    let words = if lines == 0 { 0. } else { 8. + 20. + 16. * (lines - 1) as f32 };
    size(picture.width + 2. * RIM, picture.height + 2. * RIM + words)
}

/// How many lines the cards of one row need.
pub fn lines_of<'a>(cards: impl IntoIterator<Item = &'a CardModel>) -> usize {
    cards.into_iter().map(|c| c.lines.iter().filter(|l| !l.is_empty()).count()).max().unwrap_or(0)
}

/// Which card of a page: its row (or zero), and its place there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Spot {
    pub row: usize,
    pub n: usize,
}

/// What was done with a card.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Touched {
    /// Clicked, or Enter was pressed on it.
    Open(Modifiers),
    Play,
    /// The other way round.
    Played,
    Favourite,
    /// Its menu, there.
    Menu(Point<Pixels>),
    /// The tick that selects it.
    Pick,
}

/// A page that shows cards.
pub trait Cards: Sized + 'static {
    fn touched(&mut self, at: Spot, how: Touched, window: &mut Window, cx: &mut Context<Self>);
    /// Where the arrow keys are among them.
    fn walk(&self) -> &Walk;
    /// What scrolls the page, and how much of its foot is covered.
    fn view(&self) -> (&ScrollHandle, Pixels);
    /// Part `n` of the page, for the arrow keys; none: there are no more.
    fn part(&self, n: usize) -> Option<Part<'_>>;
    /// The arrow keys are at the end. Whether there will be more.
    fn more(&self) -> bool {
        false
    }
}

/// Whether several cards can be selected here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pick {
    #[default]
    Never,
    /// Nothing is selected yet.
    Can,
    /// Some are, and this one is or is not.
    Is(bool),
}

/// What the card is of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Dress {
    #[default]
    Item,
    /// The picture is round.
    Person,
    /// A place in a film: there is nothing to do with it but to go there.
    Scene,
}

/// One card as it is drawn.
pub struct Card<'a> {
    pub id: ElementId,
    pub at: Spot,
    pub model: &'a CardModel,
    pub picture: Size<f32>,
    pub pick: Pick,
    /// It lies on a surface of its own.
    pub boxed: bool,
    pub dress: Dress,
    pub client: &'a Client,
    pub walk: &'a Walk,
}

impl Card<'_> {
    pub fn draw<T: Cards>(self, p: Palette, window: &mut Window, cx: &mut Context<T>) -> impl IntoElement + use<T> {
        let Card { id, at, model, picture: shape, pick, boxed, dress, client, walk } = self;
        let (keys, _) = keys_of(&id, window, cx);
        walk.arrives(at, &keys, window, cx);
        let cx = &*cx;
        let person = dress == Dress::Person;
        let (round, icon) = play_size(shape);
        let corner = if person { px(shape.width.min(shape.height) / 2.) } else { CORNER };
        let source = model.image_url.clone().map(|url| Source { client: client.clone(), url, width: 0 });
        let mut lines = model.lines.iter().filter(|l| !l.is_empty()).cloned();
        let title = lines.next();
        let nothing = source.is_none().then(|| {
            v_flex()
                .absolute()
                .inset_0()
                .p_3()
                .gap_2()
                .items_center()
                .justify_center()
                .child(Icon::new(icon_for(&model.icon)).with_size(px(32.)).text_color(p.on_surface_variant))
                // Its name is under it already, if it has one there.
                .when(title.is_none(), |d| {
                    d.child(div().w_full().text_xs().text_center().text_color(p.on_surface_variant).line_clamp(2).child(model.fallback_text.clone()))
                })
        });
        let selected = pick == Pick::Is(true);
        let touch = move |how: Touched| cx.listener(move |this: &mut T, _: &ClickEvent, window, cx| {
            cx.stop_propagation();
            this.touched(at, how, window, cx);
        });
        // Where it was drawn, for a menu that is opened by a key.
        let place = Rc::new(Cell::new(Point::default()));
        let drawn = place.clone();
        div()
            .on_children_prepainted(move |bounds, _, _| {
                if let Some(picture) = bounds.first() {
                    drawn.set(picture.center());
                }
            })
            .id(id)
            .role(Role::ListItem)
            .aria_label(model.lines.join(", "))
            .group("card")
            .flex()
            .flex_col()
            .flex_none()
            .w(px(shape.width + 2. * RIM))
            // (The ring of the focus is part of the rim.)
            .p(px(RIM - 2.))
            .rounded(px(20.))
            .cursor_pointer()
            .border_2()
            .border_color(transparent_black())
            .focus_visible(|s| s.border_color(p.primary))
            .when(selected, |d| d.bg(p.secondary_container))
            .when(!selected, |d| d.when(boxed, |d| d.bg(p.surface_container)).hover(|s| s.bg(p.hover())))
            .on_click(cx.listener(move |this, click: &ClickEvent, window, cx| this.touched(at, Touched::Open(click.modifiers()), window, cx)))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, press: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.touched(at, Touched::Menu(press.position), window, cx);
                }),
            )
            .on_action(cx.listener(move |this, _: &ShowContextMenu, window, cx| this.touched(at, Touched::Menu(place.get()), window, cx)))
            .child(
                div()
                    .relative()
                    .flex_none()
                    .w_full()
                    .h(px(shape.height))
                    .rounded(corner)
                    .bg(p.surface_container_high)
                    .children(nothing)
                    .child(picture(source, model.blurhash.clone()).corners(corner).fit(if model.cover { ObjectFit::Cover } else { ObjectFit::Contain }))
                    .children(marks(model, p))
                    .when(model.progress >= 0., |d| {
                        d.child(div().absolute().left_2().right_2().bottom_2().child(progress_on_picture(model.progress, p)))
                    })
                    .map(|d| match pick {
                        Pick::Is(on) => d.child(tick(on, p)),
                        pick => {
                            let buttons = h_flex()
                                .absolute()
                                .right_1()
                                .bottom(px(if model.progress >= 0. { 14. } else { 4. }))
                                .when(model.can_mark_played, |d| {
                                    let name = if model.played { "MarkUnplayed" } else { "MarkPlayed" };
                                    d.child(on_picture("mark-played", Lucide::Check, tr(name), model.played, p, touch(Touched::Played)))
                                })
                                .when(model.can_rate, |d| {
                                    let name = if model.favorite { "RemoveFromFavorites" } else { "AddToFavorites" };
                                    d.child(on_picture("mark-favorite", Lucide::Heart, tr(name), model.favorite, p, touch(Touched::Favourite)))
                                })
                                .when(dress == Dress::Item, |d| {
                                    d.child(on_picture("card-more", Lucide::EllipsisVertical, tr("ButtonMore"), false, p, cx.listener(
                                        move |this, click: &ClickEvent, window, cx| {
                                            cx.stop_propagation();
                                            this.touched(at, Touched::Menu(click.position()), window, cx);
                                        },
                                    )))
                                });
                            let over = div()
                                .absolute()
                                .inset_0()
                                .rounded(corner)
                                .bg(black().opacity(if person { 0. } else { 0.45 }))
                                .invisible()
                                .group_hover("card", |s| s.visible())
                                .when(model.can_play, |d| {
                                    let play = div()
                                        .id("play-card")
                                        .size(px(round))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .rounded_full()
                                        .bg(p.primary)
                                        .hover(|s| s.opacity(0.9))
                                        .tooltip(says(tr("Play")))
                                        .child(Icon::new(Lucide::Play).with_size(px(icon)).text_color(p.on_primary))
                                        // (With Ctrl it is the card that is meant, to select it.)
                                        .on_click(cx.listener(move |this, click: &ClickEvent, window, cx| {
                                            cx.stop_propagation();
                                            let keys = click.modifiers();
                                            this.touched(at, if keys.secondary(cx) { Touched::Open(keys) } else { Touched::Play }, window, cx);
                                        }))
                                        .test_support();
                                    d.child(div().absolute().inset_0().flex().items_center().justify_center().child(play))
                                })
                                .when(pick == Pick::Can, |d| {
                                    let select = on_picture("pick-card", Lucide::CircleCheck, tr("Select"), false, p, touch(Touched::Pick));
                                    d.child(div().absolute().top_1().left_1().child(select))
                                })
                                .child(buttons);
                            d.child(over)
                        }
                    })
                    .when(wait::is_on(&Clicked::Item(model.id.clone()), cx), |d| d.child(wait::sign(round, icon, p))),
            )
            .child(
                v_flex()
                    .pt_2()
                    .px_1()
                    .when(person, |d| d.text_center())
                    .children(title.map(|t| div().text_sm().line_height(px(20.)).font_weight(FontWeight::MEDIUM).truncate().child(t)))
                    .children(lines.map(|t| div().text_xs().line_height(px(16.)).text_color(p.on_surface_variant).truncate().child(t))),
            )
            .test_support()
            .track_focus(&keys)
            // (Scrolled to when Tab gets to it.)
            .a11y_disabled(false)
    }
}

/// What is known about it, at the top right: missing, a recording, versions, what kind it is, seen.
fn marks(model: &CardModel, p: Palette) -> Option<Div> {
    let pill = |fill: Hsla, text: Hsla| {
        h_flex()
            .h(px(22.))
            .min_w(px(22.))
            .px_1()
            .gap_0p5()
            .justify_center()
            .rounded_full()
            .bg(fill)
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(text)
    };
    let quiet = || pill(p.surface_container_high.opacity(0.9), p.on_surface);
    let icon = |icon: Lucide, colour: Hsla| Icon::new(icon).with_size(px(14.)).text_color(colour);
    let marks: Vec<Div> = [
        (!model.missing.is_empty()).then(|| quiet().px_2().child(tr(&model.missing))),
        model.recording.then(|| quiet().child(div().size(px(10.)).rounded_full().bg(p.error))),
        (model.versions > 0).then(|| quiet().child(icon(Lucide::Layers, p.on_surface)).child(model.versions.to_string())),
        (!model.type_icon.is_empty()).then(|| quiet().child(icon(icon_for(&model.type_icon), p.on_surface))),
        model.played.then(|| pill(p.primary, p.surface).child(icon(Lucide::Check, p.surface))),
        (!model.played && !model.badge.is_empty()).then(|| pill(p.primary, p.surface).child(model.badge.clone())),
    ]
    .into_iter()
    .flatten()
    .collect();
    (!marks.is_empty()).then(|| h_flex().absolute().top_2().right_2().gap_1().children(marks))
}

/// Whether it is selected, while some are.
fn tick(on: bool, p: Palette) -> Div {
    let round = div().size(px(24.)).flex().items_center().justify_center().rounded_full();
    div().absolute().top_2().left_2().child(if on {
        round.bg(p.primary).child(Icon::new(Lucide::Check).with_size(px(16.)).text_color(p.surface))
    } else {
        round.bg(black().opacity(0.4)).border_2().border_color(white())
    })
}

/// A round button on a picture, which may be light or dark.
fn on_picture(id: &'static str, icon: Lucide, name: SharedString, on: bool, p: Palette, click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> impl IntoElement {
    // The colour of what is on is light on every picture, and the shade under it is dark.
    let light = if p.primary.l > p.surface.l { p.primary } else { p.surface };
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(name.clone())
        .size(px(32.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .hover(|s| s.bg(white().opacity(0.2)))
        .tooltip(says(name))
        .child(Icon::new(icon).with_size(px(18.)).text_color(if on { light } else { white().opacity(0.9) }))
        .when(on, |d| d.bg(white().opacity(0.24)))
        .on_click(click)
        .test_support()
}

fn says(text: SharedString) -> impl Fn(&mut Window, &mut App) -> AnyView {
    move |window, cx| Tooltip::new(text.clone()).build(window, cx)
}

/// How much was watched, on something of the page's own colours.
pub fn progress_bar(done: f32, p: Palette) -> Div {
    bar(done, p.primary, p.on_surface.opacity(0.2))
}

/// The same on a picture, which may be light or dark: a light bar in a dark one.
pub fn progress_on_picture(done: f32, p: Palette) -> Div {
    let light = if p.primary.l > p.surface.l { p.primary } else { p.surface };
    bar(done, light, black().opacity(0.55))
}

fn bar(done: f32, full: Hsla, empty: Hsla) -> Div {
    div()
        .w_full()
        .h(px(4.))
        .rounded_full()
        .bg(empty)
        .child(div().h_full().w(relative(done.clamp(0., 1.))).rounded_full().bg(full))
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use essefin_engine::jellyfin::cards::CardModel;

    use essefin_engine::settings::app::PictureSize::{self, *};

    use super::{BETWEEN, RIM, grid, lines_of, picture_of, play_size, size_of};
    use crate::look::shelves::picture_width;

    /// What the list of a page is wide at sympHH's usual window, half a screen and a whole one.
    #[test]
    fn posters_stand_as_the_covers_of_symphh_do() {
        assert_eq!(grid(1856., 2. / 3., Normal), (9, 1864. / 9. - 8.));
        assert_eq!(grid(1144., 2. / 3., Normal), (6, 184.));
        assert_eq!(grid(1144., 1., Normal), (6, 184.));
    }

    #[test]
    fn a_row_ends_where_the_list_does() {
        for pictures in [Small, Normal, Large, VeryLarge] {
            for room in [300., 816., 951., 1144., 1240., 1856., 2496., 3800.] {
                for aspect in [2. / 3., 1., 16. / 9., 1000. / 185.] {
                    let (columns, card) = grid(room, aspect, pictures);
                    let row = columns as f32 * (card + BETWEEN) - BETWEEN;
                    assert!((row - room).abs() < 0.01, "{room} {aspect}: {columns} of {card}");
                }
            }
        }
    }

    /// The lists of windows 960, 1280 and 2560 wide, without the letters beside them and with them.
    #[test]
    fn larger_pictures_are_fewer() {
        let columns = |aspect: f32, pictures: PictureSize| [812., 784., 1132., 1104., 2412., 2384.].map(|room| grid(room, aspect, pictures).0);
        assert_eq!(columns(2. / 3., Small), [5, 5, 7, 7, 15, 15]);
        assert_eq!(columns(2. / 3., Normal), [4, 4, 5, 5, 12, 12]);
        assert_eq!(columns(2. / 3., Large), [3, 3, 4, 4, 10, 10]);
        assert_eq!(columns(2. / 3., VeryLarge), [2, 2, 4, 3, 8, 8]);
        assert_eq!(columns(16. / 9., VeryLarge), [2, 2, 2, 2, 5, 5]);
        assert_eq!(columns(5.4, VeryLarge), [2, 2, 2, 2, 4, 4]);
        // Where there was one before, there is one.
        assert_eq!(grid(300., 16. / 9., VeryLarge), (1, 300.));
    }

    /// Three of 32 end 4 from the right, and 14 from below, over the bar of what was watched.
    #[test]
    fn the_round_button_covers_no_other() {
        for pictures in [Small, Normal, Large, VeryLarge] {
            for aspect in [2. / 3., 1., 16. / 9.] {
                let wide = picture_width(aspect, pictures);
                let picture = gpui_kit::size(wide, (wide / aspect).round());
                let (x, y) = (picture.width / 2. - 84., picture.height / 2. - 30.);
                // (From its middle to that of the nearest one, which has an icon of 18.)
                let apart = x.max(0.).hypot(y);
                assert!(apart >= play_size(picture).0 / 2. + 9., "{pictures:?} {aspect}: {apart}");
            }
        }
        assert_eq!(play_size(gpui_kit::size(240., 135.)), (48., 22.));
    }

    /// Lying pictures are wider, or they would be stamps.
    #[test]
    fn lying_pictures_get_more_room() {
        for room in [816., 1144., 1856.] {
            let (posters, wide, banners) = (grid(room, 2. / 3., Normal), grid(room, 16. / 9., Normal), grid(room, 5.4, Normal));
            assert!(wide.1 >= 256. && wide.0 < posters.0, "{room}: {wide:?}");
            assert!(banners.1 >= 360. && banners.0 <= wide.0, "{room}: {banners:?}");
        }
    }

    #[test]
    fn there_is_always_one_card() {
        assert_eq!(grid(100., 2. / 3., Normal), (1, 100.));
        assert_eq!(grid(0., 16. / 9., Normal).0, 1);
        assert!(grid(-20., 1., Normal).1 >= 0.);
    }

    #[test]
    fn a_card_is_its_picture_and_its_words() {
        let picture = picture_of(184., 2. / 3.);
        assert_eq!(picture, gpui_kit::size(184. - 2. * RIM, 252.));
        assert_eq!(size_of(picture, 0), gpui_kit::size(184., 252. + 2. * RIM));
        // The title is 20 px high, each line under it 16, and 8 are between them and the picture.
        assert_eq!(size_of(picture, 1).height, 252. + 2. * RIM + 28.);
        assert_eq!(size_of(picture, 3).height, 252. + 2. * RIM + 60.);
    }

    #[test]
    fn empty_lines_take_no_room_unless_a_neighbour_has_them() {
        let card = |lines: &[&str]| CardModel { lines: lines.iter().map(|l| l.to_string()).collect(), ..Default::default() };
        assert_eq!(lines_of([&card(&["Aurora", ""]), &card(&["Bell", "2011"])]), 2);
        assert_eq!(lines_of([&card(&["Aurora", ""])]), 1);
        assert_eq!(lines_of([]), 0);
    }
}
