//! Pictures of a server: a blurred stand-in until they are here, then a short fade.

use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use essefin_engine::api::Client;
use essefin_engine::jellyfin::details::pictures::without_margins;
use essefin_engine::jellyfin::images::blurhash_pixels;
use essefin_engine::jellyfin::pictures::{Picture, Pictures};
use essefin_engine::runtime;
use essefin_engine::settings::user::UserSettings;
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::ledger::Ledger;
use super::material::colour_from_pixels;

/// How much the unpacked pictures may take together.
const BUDGET: usize = 300 * 1024 * 1024;
/// Somebody can want it slower.
const FADE: Duration = Duration::from_millis(150);
const SLOW_FADE: Duration = Duration::from_millis(400);
/// One that could not be had is asked for again when it is drawn after this.
const AGAIN: Duration = Duration::from_secs(30);

/// Where a picture is, and how wide it is wanted at most.
#[derive(Clone)]
pub struct Source {
    pub client: Client,
    pub url: String,
    pub width: u32,
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum Key {
    Url(String, u32),
    Blurhash(String),
}

enum Held {
    /// On its way, for these parts of the window.
    Coming(HashSet<EntityId>),
    Here(Arc<RenderImage>, Instant),
    Missing(Instant),
}

/// All pictures in memory.
pub struct Gallery {
    loader: Pictures,
    ledger: Ledger<Key, EntityId>,
    held: HashMap<Key, Held>,
    /// Of who is signed in.
    settings: Option<UserSettings>,
}

impl Global for Gallery {}

impl Gallery {
    /// Those fetched are kept in this folder too, up to so many megabytes.
    pub fn open(folder: &Path, megabytes: u64, cx: &mut App) {
        let loader = Pictures::new(folder.to_owned());
        loader.set_limit(megabytes);
        cx.set_global(Self { loader, ledger: Ledger::new(BUDGET), held: HashMap::new(), settings: None });
    }

    /// Where they are fetched and kept.
    pub fn store(cx: &App) -> Pictures {
        cx.global::<Self>().loader.clone()
    }

    /// Pictures come as this user wants them to.
    pub fn of(settings: Option<UserSettings>, cx: &mut App) {
        cx.global_mut::<Self>().settings = settings;
    }

    /// Whether there are stand-ins, and how long a picture fades in.
    fn manner(cx: &App) -> (bool, Duration) {
        let settings = cx.global::<Self>().settings.as_ref();
        let fast = settings.is_none_or(UserSettings::enable_fast_fadein);
        (settings.is_none_or(UserSettings::enable_blurhash), if fast { FADE } else { SLOW_FADE })
    }

    /// A view that shows pictures says this first thing each time it is drawn. What it asks for
    /// after that is what it shows until the next time, and stays.
    pub fn redrawn<T: 'static>(cx: &mut Context<T>) {
        let part = cx.entity_id();
        cx.global_mut::<Self>().ledger.redrawn(part);
    }

    /// Said once by each such view when it is made.
    pub fn until_closed<T: 'static>(cx: &mut Context<T>) {
        let part = cx.entity_id();
        cx.on_release(move |_, cx| {
            cx.global_mut::<Self>().ledger.closed(&part);
            Self::tidy(cx);
        })
        .detach();
    }

    /// This view is not in the window now, but may come back: its pictures may go.
    pub fn left(part: EntityId, cx: &mut App) {
        cx.global_mut::<Self>().ledger.closed(&part);
        Self::tidy(cx);
    }

    fn ask(source: &Source, part: EntityId, cx: &mut App) -> Option<(Arc<RenderImage>, Instant)> {
        let key = Key::Url(source.url.clone(), source.width);
        let this = cx.global_mut::<Self>();
        this.ledger.asked(&key, &part);
        match this.held.get_mut(&key) {
            Some(Held::Here(image, since)) => return Some((image.clone(), *since)),
            Some(Held::Coming(parts)) => {
                parts.insert(part);
                return None;
            }
            Some(Held::Missing(since)) if since.elapsed() < AGAIN => return None,
            _ => {}
        }
        this.held.insert(key.clone(), Held::Coming(HashSet::from([part])));
        let (loader, Source { client, url, width }) = (this.loader.clone(), source.clone());
        let load = runtime::handle().spawn(async move { loader.load(client, url, width).await.map(|p| to_draw(&p)) });
        cx.spawn(async move |cx| {
            let image = load.await.ok().flatten();
            cx.update(|cx| Self::arrived(key, image, cx));
        })
        .detach();
        None
    }

    /// The colour to build a theme from, taken from a picture.
    pub fn colour(source: Source, cx: &App) -> impl Future<Output = Option<u32>> + use<> {
        let loader = cx.global::<Self>().loader.clone();
        let taken = runtime::handle().spawn(async move {
            let picture = loader.load(source.client, source.url, source.width).await?;
            runtime::handle().spawn_blocking(move || colour_from_pixels(&picture.rgba)).await.ok().flatten()
        });
        async move { taken.await.ok().flatten() }
    }

    /// A picture for whoever draws it himself, and lets go of it himself.
    pub fn whole(source: Source, cx: &App) -> impl Future<Output = Option<Arc<RenderImage>>> + use<> {
        let loader = cx.global::<Self>().loader.clone();
        let load = runtime::handle().spawn(async move { loader.load(source.client, source.url, source.width).await.map(|p| to_draw(&p)) });
        async move { load.await.ok().flatten() }
    }

    /// The same without the empty margins that logos have.
    pub fn trimmed(source: Source, cx: &App) -> impl Future<Output = Option<Arc<RenderImage>>> + use<> {
        let loader = cx.global::<Self>().loader.clone();
        let load = runtime::handle().spawn(async move {
            let picture = loader.load(source.client, source.url, source.width).await?;
            Some(to_draw(&without_margins(&picture).unwrap_or_else(|| Picture::clone(&picture))))
        });
        async move { load.await.ok().flatten() }
    }

    /// A picture as a file, for whoever draws it elsewhere.
    pub fn file(source: Source, cx: &App) -> impl Future<Output = Option<PathBuf>> + use<> {
        let loader = cx.global::<Self>().loader.clone();
        let load = runtime::handle().spawn(async move { loader.file(source.client, source.url, source.width).await });
        async move { load.await.ok().flatten() }
    }

    fn arrived(key: Key, image: Option<Arc<RenderImage>>, cx: &mut App) {
        let this = cx.global_mut::<Self>();
        let now = Instant::now();
        this.ledger.sized(&key, image.as_ref().map_or(1, |i| bytes_of(i)));
        let held = image.map_or(Held::Missing(now), |i| Held::Here(i, now));
        if let Some(Held::Coming(parts)) = this.held.insert(key, held) {
            parts.into_iter().for_each(|part| cx.notify(part));
        }
        Self::tidy(cx);
    }

    /// The stand-in for a picture.
    fn blurred(hash: &str, part: EntityId, cx: &mut App) -> Option<Arc<RenderImage>> {
        let key = Key::Blurhash(hash.to_owned());
        let this = cx.global_mut::<Self>();
        this.ledger.asked(&key, &part);
        match this.held.get(&key) {
            Some(Held::Here(image, _)) => return Some(image.clone()),
            Some(_) => return None,
            None => {}
        }
        let image = blurhash_pixels(hash).map(|p| to_draw(&p));
        this.ledger.sized(&key, image.as_ref().map_or(1, |i| bytes_of(i)));
        let now = Instant::now();
        this.held.insert(key, image.clone().map_or(Held::Missing(now), |i| Held::Here(i, now)));
        image
    }

    /// Lets go of what is too much.
    fn tidy(cx: &mut App) {
        let this = cx.global_mut::<Self>();
        let gone: Vec<_> = this.ledger.surplus().into_iter().filter_map(|key| this.held.remove(&key)).collect();
        for held in gone {
            // The windows have their own copies for drawing, which go too.
            if let Held::Here(image, _) = held {
                cx.drop_image(image, None);
            }
        }
    }
}

fn bytes_of(image: &RenderImage) -> usize {
    (0..image.frame_count()).filter_map(|frame| image.as_bytes(frame)).map(<[u8]>::len).sum::<usize>().max(1)
}

/// In the order GPUI wants its colours: blue first.
fn to_draw(picture: &Picture) -> Arc<RenderImage> {
    let mut pixels = picture.rgba.clone();
    pixels.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel.swap(0, 2));
    let image = image::RgbaImage::from_raw(picture.width, picture.height, pixels).unwrap_or_default();
    Arc::new(RenderImage::new(vec![image::Frame::new(image)]))
}

/// Fills what it is put in, which rounds its corners the same way.
#[derive(IntoElement)]
pub struct Shown {
    source: Option<Source>,
    blurhash: Option<String>,
    fit: ObjectFit,
    radius: Pixels,
}

pub fn picture(source: Option<Source>, blurhash: Option<String>) -> Shown {
    Shown { source, blurhash, fit: ObjectFit::Cover, radius: px(0.) }
}

impl Shown {
    pub fn fit(self, fit: ObjectFit) -> Self {
        Self { fit, ..self }
    }
    pub fn corners(self, radius: Pixels) -> Self {
        Self { radius, ..self }
    }
}

impl RenderOnce for Shown {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let part = window.current_view();
        let (fit, radius) = (self.fit, self.radius);
        let filling = move |image, fit| img(ImageSource::Render(image)).absolute().size_full().rounded(radius).object_fit(fit);
        let here = self.source.as_ref().and_then(|source| Gallery::ask(source, part, cx).map(|got| (source, got)));
        // (Most pictures are there: then nothing has to be asked.)
        let fading = here.as_ref().is_none_or(|(_, (_, since))| since.elapsed() < SLOW_FADE);
        let (stand_ins, fade) = if fading { Gallery::manner(cx) } else { (false, FADE) };
        let blurred = self.blurhash.filter(|_| stand_ins).and_then(|hash| Gallery::blurred(&hash, part, cx));
        let shown = here.map(|(source, (image, since))| {
            let image = filling(image, fit);
            if since.elapsed() >= fade || cx.reduce_motion() {
                return image.into_any_element();
            }
            let mut name = DefaultHasher::new();
            source.url.hash(&mut name);
            image.with_animation(("fade", name.finish()), Animation::new(fade), |image, t| image.opacity(t)).into_any_element()
        });
        div().relative().size_full().children(blurred.map(|image| filling(image, ObjectFit::Fill))).children(shown)
    }
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;
    use std::time::Duration;

    use gpui_kit::TestAppContext;

    use super::{Gallery, Picture, to_draw};
    use crate::trial;

    #[gpui_kit::test]
    fn pictures_come_as_somebody_wants_them(cx: &mut TestAppContext) {
        let fake = trial::server();
        let session = trial::session(&fake);
        let t = trial::page(cx, |_, _| gpui_kit::Empty);
        let manner = |cx: &mut gpui_kit::VisualTestContext| cx.update(|_, cx| Gallery::manner(cx));
        assert_eq!(manner(t.cx), (true, Duration::from_millis(150)));
        t.cx.update(|_, cx| Gallery::of(Some(session.settings.clone()), cx));
        assert_eq!(manner(t.cx), (true, Duration::from_millis(150)));
        session.settings.set_enable_blurhash(false);
        session.settings.set_enable_fast_fadein(false);
        assert_eq!(manner(t.cx), (false, Duration::from_millis(400)));
    }

    /// The program starts with what was chosen.
    #[gpui_kit::test]
    fn the_folder_holds_what_was_chosen_from_the_start(cx: &mut TestAppContext) {
        let fake = trial::server();
        let (client, url) = (trial::session(&fake).client.clone(), format!("http://{}/Items/{:032x}/Images/Primary?tag=a", fake.addr, 1));
        let t = trial::page(cx, |_, _| gpui_kit::Empty);
        let folder = t.pictures();
        for (megabytes, kept) in [(0, false), (256, true)] {
            let store = t.cx.update(|_, cx| {
                Gallery::open(&folder, megabytes, cx);
                Gallery::store(cx)
            });
            let (client, url) = (client.clone(), url.clone());
            let file = essefin_engine::runtime::handle().block_on(store.file(client, url, 100));
            assert_eq!((file.is_some(), folder.exists()), (kept, kept), "{megabytes} MB");
        }
    }

    #[test]
    fn colours_are_in_the_order_they_are_drawn_in() {
        let red_and_half_blue = vec![255, 0, 0, 255, 0, 0, 255, 128];
        let drawn = to_draw(&Picture { width: 2, height: 1, rgba: red_and_half_blue });
        assert_eq!(drawn.as_bytes(0).unwrap(), [0, 0, 255, 255, 255, 0, 0, 128]);
    }
}
