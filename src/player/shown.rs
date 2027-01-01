//! What the engine's player says, as the controls draw it. Here and nowhere else.

use std::sync::Arc;

use essefin_engine::api::Client;
use essefin_engine::japanese::shown::Readings;
use essefin_engine::video::player::{self as engine, PlayerState, Position, Preview, Track};
use gpui_kit::{RenderImage, SharedString};

use super::fit::Has;
use super::offers::{Drop, Note, Question, Skip, UpNext};
use super::osd::{Bubble, Osd, Shift, Tile};
use super::signs::{Cover, Level as Loudness};
use super::tracks::{Level, Line, Tracks};
use crate::look::pictures::Source;
use crate::words::tr;

/// Before the ids of the tracks panel; the others are the engine's own.
pub const PANEL: &str = "panel:";
/// How wide the picture of the next title is asked for.
const NEXT: u32 = 440;

/// What the window knows beside the engine.
#[derive(Clone, Default)]
pub struct Here {
    pub client: Option<Client>,
    /// How times are written.
    pub locale: String,
    pub fullscreen: bool,
    /// The video can go to a small window.
    pub mini: bool,
    /// Where the pointer is over the seek bar.
    pub look: Option<f32>,
    /// How wide the screen is, in its own pixels.
    pub screen: f64,
    /// The picture for that place: its address, and it.
    pub sheet: Option<(String, Arc<RenderImage>)>,
    pub drop: Option<Drop>,
    /// This player is in a group of the server, and that waits for somebody for a while already.
    pub together: bool,
    pub waits: bool,
}

impl Here {
    /// How wide the picture behind a title is asked for.
    pub fn width(&self) -> u32 {
        self.screen.clamp(640., 1920.) as u32
    }
}

pub fn osd(state: &PlayerState, position: &Position, here: &Here) -> Osd {
    let none = engine::Playing::default();
    let p = state.playing.as_deref().unwrap_or(&none);
    let source = |url: &Option<String>, width| Some(Source { client: here.client.clone()?, url: url.clone()?, width });
    let long = p.length > 0.;
    let part = |secs: f64| (secs / p.length).clamp(0., 1.) as f32;
    let (back, on) = state.skip_lengths;
    Osd {
        title: p.name.clone().into(),
        sub: p.details.join(" • ").into(),
        secondary: SharedString::default(),
        fetching: state.tracks.fetching.clone().unwrap_or_default().into(),
        favourite: p.can_rate.then_some(p.favorite),
        cover: state.cover.as_ref().map(|c| Cover {
            backdrop: source(&c.backdrop, here.width()),
            blurhash: c.blurhash.clone(),
            text: c.text.clone().unwrap_or_default().into(),
        }),
        paused: state.paused,
        buffering: state.buffering,
        loading: state.loading.is_some(),
        dim: state.dim as f32,
        can_seek: p.can_seek,
        at: long.then(|| part(position.at)),
        position: position.time.clone().into(),
        duration: if state.show_remaining { &position.remaining } else { &position.whole }.clone().into(),
        whole: position.whole.clone().into(),
        show_remaining: state.show_remaining,
        ends_at: position.ends_at.clone().into(),
        chapter: position.chapter.clone().into(),
        chapters: if long { p.chapters.iter().filter(|c| c.start > 0.).map(|c| part(c.start)).collect() } else { Vec::new() },
        segments: p.segments.clone(),
        buffered: position.buffered.clone(),
        bubble: bubble(state, p, here),
        volume: state.volume.percent,
        volume_max: state.volume.max.max(100.),
        muted: state.volume.muted,
        skip_back: back.round() as u32,
        skip_forward: on.round() as u32,
        has: Has {
            tracks: state.tracks.any(),
            subtitles: state.tracks.subtitles.len() > 1,
            queue: state.queue.next || state.queue.previous,
            words: false,
            mini: here.mini,
            reset: p.can_reset,
        },
        previous: state.queue.previous,
        next: state.queue.next,
        subtitles_on: state.tracks.subtitles_on(),
        tracks: tracks(state),
        shift: state.delay.open.then(|| Shift { secs: state.delay.secs, text: state.delay.text.clone().into(), limit: state.delay.limit }),
        skip: state.skip.as_ref().map(|s| Skip { text: s.text.clone().into(), serial: s.serial, lasts: s.for_time }),
        skipped: state.skipped.clone().unwrap_or_default().into(),
        up_next: state.up_next.as_ref().map(|n| UpNext {
            heading: n.heading.clone().into(),
            title: n.title.clone().into(),
            info: n.info.clone().into(),
            picture: source(&n.picture, NEXT),
            progress: n.seconds.map(|_| n.progress),
            can_stop: n.can_stop,
            stopping: n.stopping,
        }),
        note: state.sleep.as_ref().map(|(text, button)| Note { text: text.clone().into(), button: button.clone().into() }).or_else(|| {
            let group = state.group.as_ref().filter(|group| here.waits && group.waiting)?;
            Some(Note { text: tr("TogetherWaiting"), button: if group.can_play_anyway { tr("TogetherPlayAnyway") } else { SharedString::default() } })
        }),
        question: state.question.as_ref().map(|q| Question {
            id: q.id,
            title: q.title.clone().unwrap_or_default().into(),
            text: q.text.clone().into(),
            yes: q.yes.clone().into(),
            no: q.no.clone().unwrap_or_default().into(),
        }),
        drop: here.drop.clone(),
        together: here.together,
        fullscreen: here.fullscreen,
    }
}

/// The picture for the place under the pointer.
pub fn preview(state: &PlayerState, here: &Here) -> Option<Preview> {
    state.playing.as_ref()?.bubble(f64::from(here.look?), here.screen, &here.locale).preview
}

fn bubble(state: &PlayerState, p: &engine::Playing, here: &Here) -> Bubble {
    let Some(at) = here.look else { return Bubble::default() };
    let b = p.bubble(f64::from(at), here.screen, &here.locale);
    let sheet = b.preview.as_ref().and_then(|p| here.sheet.as_ref().filter(|(url, _)| *url == p.url).map(|(_, sheet)| (sheet.clone(), p.part)));
    let shape = b.preview.as_ref().and_then(|p| p.part).map(|(_, _, w, h)| h as f32 / w.max(1) as f32);
    Bubble {
        time: b.time.into(),
        remaining: b.remaining.into(),
        chapter: b.chapter.into(),
        expects_picture: b.preview.is_some(),
        picture: sheet.map(|(sheet, part)| {
            let all = sheet.size(0);
            let place = part.map_or((0, 0, 1, 1), |(x, y, w, h)| {
                let (x, y, w, h) = (x.max(0), y.max(0), w.max(1), h.max(1));
                ((x / w) as u32, (y / h) as u32, (all.width.0 / w).max(1) as u32, (all.height.0 / h).max(1) as u32)
            });
            Tile { sheet, place }
        }),
        aspect: shape.or_else(|| state.shape.map(|s| (1. / s) as f32)),
    }
}

/// Which readings show, and what that is called in an id.
pub const FURIGANA: [(Readings, &str); 3] = [(Readings::All, "all"), (Readings::Hover, "hover"), (Readings::Off, "off")];

fn furigana_name(which: Readings) -> SharedString {
    tr(match which {
        Readings::All => "FuriganaAll",
        Readings::Hover => "FuriganaOnHover",
        Readings::Off => "Off",
    })
}

fn tracks(state: &PlayerState) -> Tracks {
    let t = &state.tracks;
    let id = |id: &str| SharedString::from(format!("{PANEL}{id}"));
    let lines = |kind: &str, all: &[Track]| -> Vec<Line> {
        let line = |t: &Track| Line {
            id: id(&format!("{kind}/{}", t.index)),
            name: t.name.clone().into(),
            detail: t.detail.clone().into(),
            chosen: t.chosen,
            ..Default::default()
        };
        all.iter().map(line).collect()
    };
    let row = |name: &str, text, icon, detail: &str| Line { id: id(name), name: tr(text), icon, detail: detail.to_owned().into(), ..Default::default() };
    let second = (!t.second.is_empty()).then(|| {
        let now = t.second.iter().find(|t| t.chosen && t.index >= 0).map(|t| t.name.clone()).unwrap_or_default();
        let under = Level { rows: lines("second", &t.second), value: now.into(), ..Default::default() };
        Line { under: Some(under), ..row("second", "PlayerSecondarySubtitles", "closed_caption", "") }
    });
    let furigana = state.furigana.map(|now| {
        let rows = FURIGANA.iter().map(|(which, name)| Line { id: id(&format!("furigana/{name}")), name: furigana_name(*which), chosen: *which == now, ..Default::default() });
        let under = Level { rows: rows.collect(), value: furigana_name(now), note: tr("FuriganaTip"), ..Default::default() };
        Line { under: Some(under), ..row("furigana", "Furigana", "subtitles", &furigana_name(now)) }
    });
    let timing = (!state.timing.rows.is_empty()).then(|| {
        let t = &state.timing;
        let rows = t.rows.iter().map(|r| Line {
            id: id(&format!("timing/{}", r.id)),
            name: r.name.clone().into(),
            detail: r.aside.clone().into(),
            icon: r.icon,
            dim: r.disabled,
            ..Default::default()
        });
        let note = [&t.note, &t.percent].into_iter().filter(|text| !text.is_empty()).cloned().collect::<Vec<_>>().join(" ");
        let under = Level { rows: rows.collect(), value: t.value.clone().into(), note: note.into(), low: true, ..Default::default() };
        Line { under: Some(under), ..row("timing", "SubTiming", "timer", &t.value) }
    });
    let size = (!state.subtitle_size.rows.is_empty()).then(|| {
        let s = &state.subtitle_size;
        let rows = s.rows.iter().map(|r| Line { id: id(&format!("size/{}", r.id)), name: r.name.clone().into(), icon: r.icon, dim: r.disabled, ..Default::default() });
        let under = Level { rows: rows.collect(), value: s.value.clone().into(), note: s.note.clone().into(), low: true, aside: true };
        Line { under: Some(under), ..row("size", "SubSize", "format_size", &s.value) }
    });
    let find = row("find", "SubFindRow", "search", "U");
    let add = row("add", "SubAddFile", "folder_open", "");
    Tracks { audio: lines("audio", &t.audio), subtitles: lines("subtitle", &t.subtitles), more: second.into_iter().chain(furigana).chain(size).chain(timing).chain([find, add]).collect() }
}

pub fn loudness(level: engine::Level) -> Loudness {
    let engine::Level { icon, percent, slider, mark, dimmed } = level;
    Loudness { icon, percent, at: slider, mark: (mark >= 0.).then_some(mark), dimmed }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use essefin_engine::japanese::shown::Readings;
    use essefin_engine::video::player::{
        self as engine, Asks, Chapter, Playing, PlayerState, Position, Queue, SkipOffer, SubtitleDelay, SubtitleSize, Timing, Track, Tracks, Volume,
    };

    use super::super::fit::Has;
    use super::super::tracks::Line;
    use super::{Here, loudness, osd};

    fn here() -> Here {
        Here { locale: "en-US".into(), mini: true, screen: 1920., ..Default::default() }
    }

    fn film() -> Playing {
        let chapter = |name: &str, start| Chapter { name: name.into(), start, picture: None };
        Playing {
            name: "Frieren".into(),
            details: vec!["S1:E12".into(), "A Real Hero".into()],
            length: 100.,
            can_seek: true,
            can_rate: true,
            can_reset: true,
            favorite: true,
            chapters: vec![chapter("One", 0.), chapter("Two", 25.)],
            segments: vec![(0.1, 0.2)],
            ..Default::default()
        }
    }

    fn plays() -> PlayerState {
        PlayerState {
            open: true,
            playing: Some(Arc::new(film())),
            volume: Volume { percent: 80., max: 130., ..Default::default() },
            skip_lengths: (10., 30.),
            ..Default::default()
        }
    }

    fn at() -> Position {
        Position {
            at: 50.,
            length: 100.,
            time: "0:50".into(),
            whole: "1:40".into(),
            remaining: "-0:50".into(),
            chapter: "Two".into(),
            ends_at: "Ends at 21:40".into(),
            buffered: vec![(0.5, 0.7)],
            ..Default::default()
        }
    }

    #[test]
    fn what_plays_and_where() {
        let o = osd(&plays(), &at(), &here());
        assert_eq!([&o.title, &o.sub, &o.chapter, &o.ends_at], ["Frieren", "S1:E12 • A Real Hero", "Two", "Ends at 21:40"]);
        assert_eq!((o.at, o.position.as_ref(), o.duration.as_ref(), o.can_seek), (Some(0.5), "0:50", "1:40", true));
        // The first begins where the bar does.
        assert_eq!((o.chapters, o.segments, o.buffered), (vec![0.25], vec![(0.1, 0.2)], vec![(0.5, 0.7)]));
        assert_eq!((o.volume, o.volume_max, o.skip_back, o.skip_forward, o.favourite), (80., 130., 10, 30, Some(true)));
        let rest = osd(&PlayerState { show_remaining: true, ..plays() }, &at(), &here());
        assert_eq!((rest.duration.as_ref(), rest.show_remaining), ("-0:50", true));
    }

    #[test]
    fn without_a_length_there_is_no_place_on_the_bar() {
        let live = Playing { length: 0., can_seek: false, can_rate: false, ..film() };
        let o = osd(&PlayerState { playing: Some(Arc::new(live)), ..plays() }, &Position { at: 50., time: "0:50".into(), ..Default::default() }, &here());
        assert_eq!((o.at, o.can_seek, o.chapters.len(), o.favourite), (None, false, 0, None));
    }

    #[test]
    fn a_title_that_is_on_its_way_is_covered() {
        let cover = engine::Cover { blurhash: Some("L6PZ".into()), text: Some("Please wait".into()), ..Default::default() };
        let o = osd(&PlayerState { cover: Some(Arc::new(cover)), playing: None, ..plays() }, &Position::default(), &here());
        let cover = o.cover.unwrap();
        assert_eq!((cover.blurhash.as_deref(), cover.text.as_ref(), o.can_seek, o.at), (Some("L6PZ"), "Please wait", false, None));
    }

    #[test]
    fn only_buttons_that_do_something() {
        let track = |index, chosen| Track { index, name: format!("t{index}"), chosen, ..Default::default() };
        let none = Has { tracks: false, subtitles: false, queue: false, words: false, mini: true, reset: true };
        assert_eq!(osd(&plays(), &at(), &here()).has, none);
        let tracks = Tracks { audio: vec![track(1, true)], subtitles: vec![track(-1, false), track(3, true)], ..Default::default() };
        let more = PlayerState { tracks: Arc::new(tracks), queue: Queue { next: true, ..Default::default() }, ..plays() };
        let o = osd(&more, &at(), &Here { mini: false, ..here() });
        assert_eq!((o.has, o.subtitles_on), (Has { tracks: true, subtitles: true, queue: true, mini: false, ..none }, true));
        assert_eq!((o.previous, o.next), (false, true));
    }

    fn ids(lines: &[Line]) -> Vec<&str> {
        lines.iter().map(|l| l.id.as_ref()).collect()
    }

    #[test]
    fn the_panel_has_the_tracks_and_what_is_possible_now() {
        let track = |index, chosen| Track { index, name: format!("t{index}"), detail: "External".into(), chosen };
        let tracks = Tracks {
            audio: vec![track(1, true), track(2, false)],
            subtitles: vec![track(-1, false), track(3, true)],
            second: vec![track(-1, true), track(4, false)],
            fetching: Some("Fetching".into()),
        };
        let state = PlayerState { tracks: Arc::new(tracks), ..plays() };
        let o = osd(&state, &at(), &here());
        assert_eq!(o.fetching, "Fetching");
        assert_eq!((ids(&o.tracks.audio), ids(&o.tracks.subtitles)), (vec!["panel:audio/1", "panel:audio/2"], vec!["panel:subtitle/-1", "panel:subtitle/3"]));
        assert_eq!((o.tracks.subtitles[1].detail.as_ref(), o.tracks.subtitles[1].chosen), ("External", true));
        assert_eq!(ids(&o.tracks.more), ["panel:second", "panel:find", "panel:add"]);
        assert_eq!(ids(&o.tracks.more[0].under.as_ref().unwrap().rows), ["panel:second/-1", "panel:second/4"]);
        // A file whose times can be changed.
        let row = |id: &str, disabled| engine::Row { id: id.into(), name: id.to_uppercase(), icon: "tune", disabled, ..Default::default() };
        let timing = Timing {
            value: "Checking…".into(),
            rows: vec![row("match-stop", false), row("match-track", true)],
            note: "Checking the timing…".into(),
            percent: "12 %".into(),
        };
        let o = osd(&PlayerState { timing: Arc::new(timing), ..state.clone() }, &at(), &here());
        assert_eq!(ids(&o.tracks.more), ["panel:second", "panel:timing", "panel:find", "panel:add"]);
        assert_eq!(o.tracks.more[1].detail, "Checking…");
        let level = o.tracks.more[1].under.clone().unwrap();
        assert_eq!((ids(&level.rows), level.value.as_ref(), level.low), (vec!["panel:timing/match-stop", "panel:timing/match-track"], "Checking…", true));
        assert_eq!((level.rows[0].name.as_ref(), level.rows[0].icon, level.rows[0].dim, level.rows[1].dim), ("MATCH-STOP", "tune", false, true));
        assert_eq!(level.note, "Checking the timing… 12 %");
        // It is moved by hand as long as the bar for it is open.
        let delay = |open| SubtitleDelay { secs: 0.5, text: "+0.5 s".into(), limit: 30., possible: true, open };
        let moved = |open| osd(&PlayerState { delay: delay(open), ..state.clone() }, &at(), &here()).shift;
        assert!(moved(false).is_none());
        let shift = moved(true).unwrap();
        assert_eq!((shift.secs, shift.text.as_ref(), shift.limit), (0.5, "+0.5 s", 30.));
    }

    /// Where a subtitle is on. The panel gets low, so that it is seen.
    #[test]
    fn the_size_of_subtitles_has_a_row() {
        let more = |size| osd(&PlayerState { subtitle_size: Arc::new(size), ..plays() }, &at(), &here()).tracks.more;
        assert!(more(SubtitleSize::default()).iter().all(|l| l.id != "panel:size"));
        let row = |id: &str, disabled| engine::Row { id: id.into(), name: id.to_uppercase(), icon: "add", disabled, ..Default::default() };
        let size = SubtitleSize { value: "120%".into(), rows: vec![row("larger", false), row("lower", true)], note: "Pictures".into() };
        let line = more(size).into_iter().find(|l| l.id == "panel:size").unwrap();
        assert_eq!((line.name.as_ref(), line.detail.as_ref()), ("Size and height", "120%"));
        let under = line.under.unwrap();
        assert_eq!((under.value.as_ref(), under.note.as_ref(), under.low && under.aside), ("120%", "Pictures", true));
        let rows: Vec<_> = under.rows.iter().map(|l| (l.id.as_ref(), l.name.as_ref(), l.icon, l.dim)).collect();
        assert_eq!(rows, [("panel:size/larger", "LARGER", "add", false), ("panel:size/lower", "LOWER", "add", true)]);
    }

    #[test]
    fn what_is_offered_and_asked() {
        let skip = SkipOffer { text: "Skip Intro".into(), serial: 4, for_time: Some(Duration::from_secs(8)) };
        let next = engine::UpNext { heading: "Next".into(), title: "13".into(), seconds: Some(9), progress: 0.5, can_stop: true, ..Default::default() };
        let question = engine::Question { id: 7, asks: Asks::Nothing, title: None, text: "Read".into(), yes: "OK".into(), no: None };
        let state = PlayerState {
            skip: Some(skip),
            skipped: Some("Skipped Intro".into()),
            up_next: Some(Arc::new(next.clone())),
            sleep: Some(("Pausing in 0:30".into(), "Not yet".into())),
            question: Some(Arc::new(question)),
            ..plays()
        };
        let o = osd(&state, &at(), &here());
        let (skip, up, note, question) = (o.skip.unwrap(), o.up_next.unwrap(), o.note.unwrap(), o.question.unwrap());
        assert_eq!((skip.text.as_ref(), skip.serial, skip.lasts, o.skipped.as_ref()), ("Skip Intro", 4, Some(Duration::from_secs(8)), "Skipped Intro"));
        assert_eq!((up.progress, up.can_stop, up.stopping), (Some(0.5), true, false));
        assert_eq!((note.text.as_ref(), note.button.as_ref()), ("Pausing in 0:30", "Not yet"));
        assert_eq!((question.id, question.title.as_ref(), question.no.as_ref()), (7, "", ""));
        // It does not start by itself: there is no countdown.
        let waits = PlayerState { up_next: Some(Arc::new(engine::UpNext { seconds: None, ..next })), ..plays() };
        assert_eq!(osd(&waits, &at(), &here()).up_next.unwrap().progress, None);
    }

    #[test]
    fn the_bubble_tells_the_place_under_the_pointer() {
        assert_eq!(osd(&plays(), &at(), &here()).bubble.time, "");
        let o = osd(&plays(), &at(), &Here { look: Some(0.75), ..here() });
        assert_eq!([&o.bubble.time, &o.bubble.remaining, &o.bubble.chapter], ["1:15", "-0:25", "Two"]);
        assert!(!o.bubble.expects_picture);
    }

    #[test]
    fn a_hundred_has_a_mark_where_there_is_more() {
        let level = engine::Level { icon: "volume_up", percent: 120., slider: 0.9, mark: 0.75, dimmed: true };
        let l = loudness(level);
        assert_eq!((l.icon, l.percent, l.at, l.mark, l.dimmed), ("volume_up", 120., 0.9, Some(0.75), true));
        assert_eq!(loudness(engine::Level { mark: -1., ..level }).mark, None);
    }

    /// Only a Japanese track that is drawn here has readings.
    #[test]
    fn the_readings_have_a_row() {
        let more = |furigana| osd(&PlayerState { furigana, ..plays() }, &at(), &here()).tracks.more;
        assert!(more(None).iter().all(|l| l.name != "Furigana"));
        let row = more(Some(Readings::Hover)).into_iter().find(|l| l.name == "Furigana").unwrap();
        assert_eq!(row.detail, "On hover");
        let under = row.under.unwrap();
        assert_eq!((under.value.as_ref(), under.note.as_ref()), ("On hover", "Shift+F switches furigana on and off."));
        let rows: Vec<_> = under.rows.iter().map(|l| (l.id.as_ref(), l.name.as_ref(), l.chosen)).collect();
        assert_eq!(rows, [("panel:furigana/all", "All", false), ("panel:furigana/hover", "On hover", true), ("panel:furigana/off", "Off", false)]);
    }
}
