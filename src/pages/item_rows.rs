//! Rows that a service of the engine keeps, as shelves of cards.

use std::sync::Arc;

use chrono::Utc;
use essefin_engine::api::models::BaseItemDto;
use essefin_engine::jellyfin::cards::resolve_shape;
use essefin_engine::jellyfin::item_menu::Options;
use essefin_engine::jellyfin::library::drawn::{Draw, open_row_cards, row_cards};
use essefin_engine::jellyfin::route::Route;
use essefin_engine::jellyfin::rows::{ItemRow, Title};
use essefin_engine::jellyfin::session::Session;
use essefin_engine::settings::app::PictureSize;
use gpui_kit::SharedString;

use super::{Around, Said, dealt};
use crate::look::cards::{Spot, Touched};
use crate::look::shelves::{Shelf, picture_width};
use crate::words::TEXTS;

pub fn text(title: &Title) -> SharedString {
    title.text(&|key, args| TEXTS.tr_args(key, args)).into()
}

/// Asks for the drawing of `f`, with what only the window knows.
pub fn drawn<T>(width: f32, scale: f32, f: impl FnOnce(&Draw) -> T) -> T {
    let locale = TEXTS.datetime_locale();
    f(&Draw { width: f64::from(width), scale: f64::from(scale), locale: &locale, now: Utc::now(), tr_args: &|key, args| TEXTS.tr_args(key, args) })
}

#[derive(Default)]
pub struct ItemRows {
    pub rows: Arc<Vec<ItemRow>>,
    pub shelves: Vec<Shelf>,
    /// Nothing is covered, whatever was watched of it.
    open: bool,
    /// What each shelf was made of, and how many of it were covered.
    made_of: Vec<(Arc<Vec<BaseItemDto>>, usize)>,
    /// How dates were written then, and how large the pictures were.
    pub(super) locale: String,
    pictures: PictureSize,
}

impl ItemRows {
    /// Rows in which nothing is covered.
    pub fn open() -> Self {
        Self { open: true, ..Default::default() }
    }

    /// What did not change stays as it is: hundreds of genres take a while. A row that is still
    /// there keeps its place. False: everything is drawn in another way now.
    pub fn follow(&mut self, rows: Arc<Vec<ItemRow>>, session: &Session, scale: f32) -> bool {
        let before = std::mem::replace(&mut self.locale, TEXTS.datetime_locale());
        let pictures = session.settings.app().picture_size();
        let same = before == self.locale && pictures == std::mem::replace(&mut self.pictures, pictures);
        let mut old: Vec<_> = std::mem::take(&mut self.shelves).into_iter().zip(std::mem::take(&mut self.made_of)).collect();
        for row in rows.iter() {
            let covered = if self.open { 0 } else { row.items.iter().filter(|item| session.is_hidden(item)).count() };
            let before = old.iter().position(|(shelf, _)| shelf.id == row.id).map(|n| old.swap_remove(n));
            let shelf = match before {
                Some((shelf, (items, hidden))) if same && Arc::ptr_eq(&items, &row.items) && hidden == covered => shelf,
                before => {
                    let (shape, _) = resolve_shape(&row.items, &row.card);
                    let cards = drawn(picture_width(shape.aspect().unwrap_or(1.) as f32, pictures), scale, |draw| if self.open { open_row_cards(session, row, draw) } else { row_cards(session, row, draw) });
                    let before: Vec<Shelf> = before.into_iter().map(|(shelf, _)| shelf).collect();
                    Shelf::new(row.id.clone(), text(&row.title), row.link.clone(), cards, pictures, &before)
                }
            };
            self.shelves.push(shelf);
            self.made_of.push((row.items.clone(), covered));
        }
        self.rows = rows;
        same
    }

    /// Somebody may want the pictures larger or smaller by now. True: so they are drawn anew.
    pub fn resize(&mut self, session: &Session, scale: f32) -> bool {
        let other = self.pictures != session.settings.app().picture_size();
        if other {
            self.follow(self.rows.clone(), session, scale);
        }
        other
    }

    pub fn touched(&self, session: &Session, at: Spot, how: Touched) -> Option<Said> {
        let row = self.rows.get(at.row)?;
        dealt(session, row.items.get(at.n)?, how, Around { click: row.click, context: None, options: Options::default(), select: None })
    }

    pub fn link(&self, n: usize) -> Option<Route> {
        self.shelves.get(n)?.link.clone()
    }
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;
    use std::sync::Arc;

    use essefin_engine::api::models::{BaseItemDto, BaseItemKind};
    use essefin_engine::jellyfin::cards::CardOptions;
    use essefin_engine::jellyfin::rows::{CardAction, ItemRow, Title};

    use super::ItemRows;
    use crate::trial;

    fn row(items: Arc<Vec<BaseItemDto>>) -> Arc<Vec<ItemRow>> {
        let card = CardOptions { show_title: true, ..Default::default() };
        Arc::new(vec![ItemRow { id: "r".into(), title: Title::Text("Row".into()), link: None, items, card, click: CardAction::Link }])
    }

    #[test]
    fn a_covered_episode_is_drawn_anew_when_it_is_shown() {
        let fake = trial::server();
        let session = trial::session(&fake);
        session.settings.set_hide_spoilers(true);
        let episode = BaseItemDto {
            id: Some("e".into()),
            name: Some("The End".into()),
            series_name: Some("Show".into()),
            index_number: Some(3),
            r#type: Some(BaseItemKind::Episode),
            user_data: Some(Default::default()),
            ..Default::default()
        };
        let items = Arc::new(vec![episode.clone()]);
        let mut rows = ItemRows::default();
        let said = |rows: &ItemRows| rows.shelves[0].cards[0].lines.join("|");
        rows.follow(row(items.clone()), &session, 1.);
        assert!(!said(&rows).contains("The End"), "{}", said(&rows));
        rows.shelves[0].scroll.set_offset(gpui_kit::point(gpui_kit::px(-5.), gpui_kit::px(0.)));
        session.reveal(&episode);
        rows.follow(row(items), &session, 1.);
        assert!(said(&rows).contains("The End"), "{}", said(&rows));
        assert_eq!(rows.shelves[0].scroll.offset().x, gpui_kit::px(-5.), "it is still scrolled as far");
        // Only what would say the same stays as it was drawn: dates may be written in another way.
        rows.shelves[0].cards[0].lines = vec!["as it was".into()];
        let again = rows.rows.clone();
        rows.follow(again.clone(), &session, 1.);
        assert_eq!(said(&rows), "as it was");
        rows.locale = "de".into();
        rows.follow(again, &session, 1.);
        assert!(said(&rows).contains("The End"), "{}", said(&rows));
    }
}
