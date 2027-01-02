//! A titled row of cards that scrolls sideways, with arrows and the way to all of them.

use std::ops::Range;
use std::rc::Rc;

use essefin_engine::api::Client;
use essefin_engine::jellyfin::cards::CardModel;
use essefin_engine::jellyfin::route::Route;
use essefin_engine::settings::app::PictureSize;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::{Disableable as _, Icon, VirtualListScrollHandle, h_flex, h_virtual_list, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::cards::{BETWEEN, Card, Cards, Dress, Pick, RIM, Spot, lines_of, size_of};
use super::material::{DISPLAY_FONT, Material as _};
use super::walk::Part;
use crate::words::tr;

pub struct Shelf {
    /// The same after a refresh: the row keeps its place then.
    pub id: SharedString,
    pub title: SharedString,
    pub link: Option<Route>,
    pub cards: Vec<CardModel>,
    pub picture: Size<f32>,
    /// How large somebody wants the pictures.
    pictures: PictureSize,
    pub sizes: Rc<Vec<Size<Pixels>>>,
    pub scroll: VirtualListScrollHandle,
    pub dress: Dress,
    /// "See all" does something else here than to open another page.
    pub more: bool,
}

/// A page with such rows.
pub trait Shelves: Cards + Render {
    fn shelf(&self, n: usize) -> Option<&Shelf>;
    fn client(&self) -> &Client;
    /// "See all" of this row.
    fn all_of(&mut self, n: usize, window: &mut Window, cx: &mut Context<Self>);
}

/// The round picture of a person.
pub const PORTRAIT: f32 = 128.;

/// The width of a card's picture in a row.
pub fn picture_width(aspect: f32, pictures: PictureSize) -> f32 {
    pictures.of(match aspect {
        a if a > 1.2 => 240.,
        a if a > 0.8 => 168.,
        _ => 152.,
    })
}

/// The same where the cards stand close together. (The buttons on a picture need some room.)
pub fn narrow_width(aspect: f32, pictures: PictureSize) -> f32 {
    pictures
        .of(match aspect {
            a if a > 1.2 => 172.,
            a if a > 0.8 => 112.,
            _ => 108.,
        })
        .max(104.)
}

impl Shelf {
    /// `old`: the rows that were here before. One with the same id is still scrolled as far.
    pub fn new(id: impl Into<SharedString>, title: SharedString, link: Option<Route>, cards: Vec<CardModel>, pictures: PictureSize, old: &[Shelf]) -> Self {
        let id = id.into();
        let aspect = cards.first().map_or(1., |c| c.aspect);
        let width = picture_width(aspect, pictures);
        let picture = size(width, (width / aspect).round());
        let card = size_of(picture, lines_of(&cards));
        let scroll = old.iter().find(|o| o.id == id).map_or_else(VirtualListScrollHandle::new, |o| o.scroll.clone());
        Self { id, title, link, sizes: Rc::new(vec![size(px(card.width), px(card.height)); cards.len()]), cards, picture, pictures, scroll, dress: Dress::Item, more: false }
    }

    pub fn dressed(mut self, dress: Dress) -> Self {
        self.dress = dress;
        if dress == Dress::Person {
            let wide = self.pictures.of(PORTRAIT);
            self.picture = size(wide, wide);
            let card = size_of(self.picture, lines_of(&self.cards));
            self.sizes = Rc::new(vec![size(px(card.width), px(card.height)); self.cards.len()]);
        }
        self
    }

    /// With small cards.
    pub fn narrow(mut self) -> Self {
        let aspect = self.picture.width / self.picture.height;
        let width = narrow_width(aspect, self.pictures);
        self.picture = size(width, (width / aspect).round());
        let card = size_of(self.picture, lines_of(&self.cards));
        self.sizes = Rc::new(vec![size(px(card.width), px(card.height)); self.cards.len()]);
        self
    }

    /// For the arrow keys. `from`: where the first card stands before anything is scrolled sideways.
    pub fn part_from(&self, from: Point<Pixels>) -> Part<'_> {
        Part {
            many: self.cards.len(),
            columns: self.cards.len(),
            from: from + point(self.scroll.offset().x, px(0.)),
            card: self.sizes.first().copied().unwrap_or_default(),
            lines: None,
            row: Some(&self.scroll),
        }
    }

    /// The same, where it was drawn last.
    pub fn part(&self) -> Part<'_> {
        self.part_from(self.scroll.bounds().origin)
    }

    /// Begins with this card.
    pub fn from(self, n: usize) -> Self {
        let before = self.sizes.first().map_or(0., |s| f32::from(s.width) + BETWEEN) * n as f32;
        self.scroll.set_offset(point(px(-before), px(0.)));
        self
    }
}

/// Where a row stands after a click on one of its arrows: as many whole cards on as are in view.
/// All in pixels; `at` is how far it has been scrolled.
fn turned(at: f32, view: f32, card: f32, count: usize, on: bool) -> f32 {
    let page = (view / card).floor().max(1.) * card;
    if on {
        let far = (count as f32 * card - BETWEEN - view).max(0.);
        ((at / card).floor() * card + page).min(far)
    } else {
        ((at / card).ceil() * card - page).max(0.)
    }
}

pub fn row_title(title: SharedString) -> Div {
    div().font_family(DISPLAY_FONT).text_lg().font_weight(FontWeight::MEDIUM).child(title)
}

/// How far a row has been scrolled, and how far it can be, as it was drawn last.
fn place_of(scroll: &VirtualListScrollHandle) -> (Pixels, Pixels) {
    (-scroll.offset().x, scroll.max_offset().x)
}

/// Row `n` of the page.
pub fn shelf<T: Shelves>(page: &T, n: usize, cx: &mut Context<T>) -> Option<AnyElement> {
    let shelf = page.shelf(n)?;
    let (at, far) = place_of(&shelf.scroll);
    let (scroll, this) = (shelf.scroll.clone(), cx.entity_id());
    let arrow = |id: &'static str, icon: Lucide, tip: &str, on: bool, cx: &mut Context<T>| {
        Button::new((id, n))
            .ghost()
            .rounded(ButtonRounded::Size(px(20.)))
            .icon(Icon::new(icon))
            .tooltip(tr(tip))
            .disabled(if on { at >= far } else { at <= px(0.) })
            .on_click(cx.listener(move |this, _, _, cx| {
                let Some(shelf) = this.shelf(n) else { return };
                let (now, view) = (shelf.scroll.offset(), shelf.scroll.bounds().size.width);
                let Some(card) = shelf.sizes.first().map(|s| f32::from(s.width) + BETWEEN) else { return };
                let to = turned(-f32::from(now.x), f32::from(view), card, shelf.cards.len(), on);
                shelf.scroll.set_offset(point(px(-to), now.y));
                cx.notify();
            }))
    };
    let link = (shelf.link.is_some() || shelf.more).then(|| {
        Button::new(("see-all", n))
            .ghost()
            .rounded(ButtonRounded::Size(px(20.)))
            .label(tr("SeeAll"))
            .on_click(cx.listener(move |this, _, window, cx| this.all_of(n, window, cx)))
    });
    let arrows = (far > px(0.)).then(|| {
        h_flex()
            .gap_1()
            .child(arrow("back", Lucide::ChevronLeft, "Previous", false, cx))
            .child(arrow("on", Lucide::ChevronRight, "Next", true, cx))
    });
    let id = shelf.id.clone();
    Some(
        v_flex()
            .id(id.clone())
            .w_full()
            .min_w_0()
            .gap_2()
            .child(
                h_flex()
                    .h(px(36.))
                    .justify_between()
                    .items_center()
                    .child(row_title(shelf.title.clone()).truncate())
                    // The arrows of all rows stand in one line, whether there is more to see or not.
                    .child(h_flex().flex_none().gap_1().children(link).children(arrows)),
            )
            .child(
                // The first picture lines up with the title.
                div()
                    .h(shelf.sizes.first().map_or(px(0.), |s| s.height))
                    .ml(px(-RIM))
                    // How far the row goes is known from here on. The arrows were drawn before that.
                    .on_children_prepainted(move |_, _, cx| {
                        let arrows = |(at, far): (Pixels, Pixels)| (far > px(0.), at <= px(0.), at >= far);
                        if arrows(place_of(&scroll)) != arrows((at, far)) {
                            cx.defer(move |cx| cx.notify(this));
                        }
                    })
                    .child(
                    h_virtual_list(cx.entity(), SharedString::from(format!("cards-{id}")), shelf.sizes.clone(), move |this, range: Range<usize>, window, cx| {
                        let p = cx.m3();
                        let Some(shelf) = this.shelf(n) else { return Vec::new() };
                        let card = |at: usize| {
                            let model = shelf.cards.get(at)?;
                            let id = ElementId::from((shelf.id.clone(), at));
                            let card = Card { id, at: Spot { row: n, n: at }, model, picture: shelf.picture, pick: Pick::Never, boxed: false, dress: shelf.dress, client: this.client(), walk: this.walk() };
                            Some(card.draw(p, window, cx).into_any_element())
                        };
                        range.filter_map(card).collect()
                    })
                    .gap(px(BETWEEN))
                    .track_scroll(&shelf.scroll),
                ),
            )
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use essefin_engine::jellyfin::cards::CardModel;
    use essefin_engine::settings::app::PictureSize::*;
    use gpui_kit::{px, size};

    use super::{Shelf, picture_width, turned};
    use crate::look::cards::Dress;

    #[test]
    fn pictures_are_as_large_as_somebody_wants_them() {
        let widths = |pictures| [16. / 9., 1., 2. / 3.].map(|aspect| picture_width(aspect, pictures));
        assert_eq!(widths(Normal), [240., 168., 152.]);
        assert_eq!([widths(Small), widths(Large), widths(VeryLarge)], [[192., 134., 122.], [300., 210., 190.], [360., 252., 228.]]);
        let person = |pictures| Shelf::new("cast", "".into(), None, vec![CardModel { aspect: 1., ..Default::default() }], pictures, &[]).dressed(Dress::Person);
        assert_eq!((person(Normal).picture, person(Large).picture), (size(128., 128.), size(160., 160.)));
        assert_eq!(person(Large).sizes[0], size(px(176.), px(176.)));
    }

    /// Ten cards of 100 px in a view of 350: three whole ones.
    #[test]
    fn an_arrow_turns_by_the_whole_cards_in_view() {
        assert_eq!(turned(0., 350., 100., 10, true), 300.);
        assert_eq!(turned(300., 350., 100., 10, false), 0.);
        // Scrolled by hand to the middle of a card: it is whole afterwards.
        assert_eq!(turned(150., 350., 100., 10, true), 400.);
        assert_eq!(turned(450., 350., 100., 10, false), 200.);
    }

    #[test]
    fn an_arrow_stops_at_the_ends() {
        // The last card ends where the view ends: there is no gap after it.
        assert_eq!(turned(600., 350., 100., 10, true), 650. - super::BETWEEN);
        assert_eq!(turned(100., 350., 100., 10, false), 0.);
        assert_eq!(turned(0., 350., 100., 2, true), 0.);
        // Not even one card fits.
        assert_eq!(turned(0., 60., 100., 10, true), 100.);
    }
}
