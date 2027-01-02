//! What is on Home, for the small window that the settings draw of it.

use essefin_engine::jellyfin::cards::CardModel;
use essefin_engine::preferences::home_screen::shape_of;
use essefin_engine::settings::app::AppSettings;
use essefin_engine::settings::home_screen::{PARTS, Shape, part_of};
use essefin_engine::settings::user::{DEFAULT_HOME_SECTIONS, HomeBanner};
use gpui_kit::SharedString;

use super::HomePage;
use crate::look::pictures::Source;
use crate::words::tr;

type Face = (Option<Source>, Option<String>);

/// One row: what it is called, how it is shown, and its first pictures. There may be none yet.
pub struct Seen {
    pub name: SharedString,
    pub shape: Shape,
    pub libraries: bool,
    pub aspect: f32,
    pub pictures: Vec<Face>,
}

#[derive(Default)]
pub struct Sight {
    pub banner: bool,
    pub title: SharedString,
    pub picture: Option<Face>,
    pub poster: Option<Face>,
    pub parts: Vec<Seen>,
}

fn seen(part: &str, app: &AppSettings) -> Option<Seen> {
    let (_, name, _) = PARTS.iter().find(|(known, ..)| *known == part)?;
    let libraries = ["smalllibrarytiles", "librarybuttons"].contains(&part);
    let aspect = if part == "latestmedia" || part == "resumebook" { 2. / 3. } else if part == "resumeaudio" { 1. } else { 16. / 9. };
    Some(Seen { name: tr(name), shape: shape_of(app, part), libraries, aspect, pictures: Vec::new() })
}

impl Sight {
    /// Home as it is at first, for somebody who is not signed in.
    pub fn of_nobody(app: &AppSettings) -> Self {
        let parts = DEFAULT_HOME_SECTIONS.iter().filter_map(|part| seen(part, app)).collect();
        Self { banner: true, title: tr("Home"), parts, ..Self::default() }
    }
}

impl HomePage {
    /// As it is set now, with the pictures that are on the page. What there is nothing of is not there
    /// either.
    pub fn sight(&self) -> Sight {
        let (user, app) = (&self.session.settings, self.session.settings.app());
        let rows = |part: &str| {
            let Some(usual) = seen(part, app) else { return Vec::new() };
            let of = self.rows.iter().filter(|row| part_of(&row.shelf.id) == part);
            let face = |card: &CardModel| (card.image_url.clone().map(|url| Source { client: self.session.client.clone(), url, width: 0 }), card.blurhash.clone());
            of.map(|row| Seen {
                name: row.shelf.title.clone(),
                aspect: row.shelf.cards.first().map_or(usual.aspect, |card| card.aspect),
                pictures: row.shelf.cards.iter().take(24).map(face).collect(),
                ..usual
            })
            .collect()
        };
        let mut parts: Vec<Seen> = user.home_parts().iter().flat_map(|part| rows(part)).collect();
        // (Before anything came: what somebody chose, without pictures.)
        if parts.is_empty() {
            parts = user.home_parts().iter().filter_map(|part| seen(part, app)).collect();
        }
        let b = self.banner.as_ref();
        Sight {
            banner: user.home_banner() != HomeBanner::Off,
            title: b.map_or_else(|| tr("Home"), |b| b.title.clone()),
            picture: b.map(|b| (b.picture.clone(), b.blurhash.clone())),
            poster: b.map(|b| (b.poster.clone(), b.poster_blurhash.clone())),
            parts,
        }
    }
}
