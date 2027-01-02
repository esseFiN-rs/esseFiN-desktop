//! The controls over a video: what the pointer does on them. How they look is in `minimal` and
//! `material`.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use essefin_engine::video::player::info::InfoState;
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::field::Field;
use super::finder::{Finding, Place};
use super::fit::Fit;
use super::glide::Glide;
use super::info::{Info, Press, Room, Wish};
use super::menu::{Menu, Row};
use super::osd::{Ask, Osd};
use super::offers::Offers;
use super::over::{Over, What};
use super::presence::Presence;
use super::rail::Rail;
use super::signs::Signs;
use super::style::Style;
use crate::notes::WIDEST;

/// How high a line of text is, beside its size.
pub(super) const TEXT: f32 = 1.36;
/// A name comes up after the pointer has rested this long.
const TIP: Duration = Duration::from_millis(500);

pub struct Controls {
    pub(super) osd: Osd,
    pub(super) style: Style,
    /// Which bar is held, and where.
    held: Option<(Rail, f32)>,
    /// Where the pointer is over the seek bar.
    pub(super) over_bar: Option<f32>,
    /// What the pointer is on, and whether its name shows.
    pub(super) over: Option<&'static str>,
    pub(super) tip: bool,
    over_volume: bool,
    /// Where the pointer is over the slider of the subtitles.
    pub(super) over_shift: Option<f32>,
    /// Where seconds are typed, while the subtitles are moved by hand.
    pub(super) shift: Option<Field>,
    /// The keyboard is on it.
    keys_volume: bool,
    pub(super) presence: Presence,
    /// How much of the window is above them, and how large they were drawn last.
    above: Pixels,
    room: (f32, f32),
    /// So many times as large as usual somebody wants them, and how many they were drawn.
    wish: f32,
    grown: f32,
    /// The seek bar grows under the pointer.
    pub(super) bar: Glide,
    /// The volume slides out of its button.
    pub(super) volume: Glide,
    /// The played part is a wave while the video runs.
    pub(super) wave: Glide,
    /// Where buttons end on the right, for the menus that open from them.
    edges: HashMap<&'static str, Rc<Cell<f32>>>,
    /// The menu or panel over them.
    pub(super) over_all: Option<Over>,
    pub(super) signs: Signs,
    pub(super) offers: Offers,
    pub(super) info: Entity<Info>,
    pub(super) finder: Entity<Finding>,
    /// The finder is open, and this had the keys before.
    pub(super) finder_from: Option<Option<FocusHandle>>,
    /// Where the playback info lies, and what is left beside it.
    pub(super) free: Room,
    _resting: Task<()>,
    _info: Subscription,
    _finder: Subscription,
}

impl EventEmitter<Ask> for Controls {}

impl Controls {
    pub fn new(osd: Osd, cx: &mut Context<Self>) -> Self {
        let info = cx.new(|cx| Info::new(Style::minimal(), cx));
        let finder = cx.new(|cx| Finding::new(Style::minimal(), cx));
        Self {
            _finder: cx.subscribe(&finder, |_, _, press: &super::finder::Press, cx| cx.emit(Ask::Finder(press.clone()))),
            finder,
            finder_from: None,
            _info: cx.subscribe(&info, |_, _, press: &Press, cx| cx.emit(Ask::Info(press.clone()))),
            info,
            free: Room::default(),
            presence: Presence::new(osd.cover.is_some(), cx),
            above: px(0.),
            room: (0., 0.),
            wish: 1.,
            grown: 1.,
            osd,
            style: Style::minimal(),
            held: None,
            over_bar: None,
            over: None,
            tip: false,
            over_volume: false,
            over_shift: None,
            shift: None,
            keys_volume: false,
            bar: Glide::new(Duration::from_millis(120)),
            volume: Glide::new(Duration::from_millis(200)),
            wave: Glide::new(Duration::from_millis(300)),
            edges: ["tracks", "settings", "together"].map(|id| (id, Rc::default())).into(),
            over_all: None,
            signs: Signs::default(),
            offers: Offers::default(),
            _resting: Task::ready(()),
        }
    }

    /// Another look, or other colours.
    pub fn dress(&mut self, style: Style, cx: &mut Context<Self>) {
        if self.style != style {
            self.style = style;
            self.info.update(cx, |info, cx| info.dress(style, cx));
            self.finder.update(cx, |finder, cx| finder.dress(style, cx));
            cx.notify();
        }
    }

    /// How large somebody wants them, beside the usual size.
    pub fn size(&mut self, wish: f32, cx: &mut Context<Self>) {
        if self.wish != wish {
            self.wish = wish;
            cx.notify();
        }
    }

    pub fn show(&mut self, osd: Osd, cx: &mut Context<Self>) {
        // Its card is large, and whoever wants them brings them back.
        let comes = osd.up_next.is_some() && self.osd.up_next.is_none();
        self.osd = osd;
        if comes {
            self.sleep(cx);
        }
        cx.notify();
    }

    /// What the playback info says.
    pub fn show_info(&mut self, state: InfoState, cx: &mut Context<Self>) {
        self.info.update(cx, |info, cx| info.show(state, cx));
        cx.notify();
    }

    fn free(&self, fit: &Fit, window: &Window, cx: &App) -> Room {
        let info = self.info.read(cx);
        let finder = self.finder.read(cx).open().then(|| Place::new(fit));
        Room::new(fit, Wish {
            open: info.state.open,
            large: info.state.large,
            gives_way: self.has_tracks() || self.shifts() || self.finder.read(cx).open(),
            offer: self.offer_width(fit, window),
            card: info.high.get(),
            list: finder.filter(|p| !p.sheet).map_or(0., |p| fit.width - p.left),
            sheet: finder.filter(|p| p.sheet).map_or(0., |p| p.height),
        })
    }

    /// Whether it is drawn large, how wide it is then, and how wide everything is.
    pub fn info_layout(&self, window: &Window, cx: &App) -> (bool, f32, f32) {
        let fit = self.fit();
        let free = self.free(&fit, window, cx);
        (free.info.is_some_and(|p| p.large), free.wide, fit.width)
    }

    /// Where its right edge stands. The small card has the left edge of the window.
    pub fn info_edge(&self) -> f32 {
        self.free.info.filter(|p| p.large).map_or(0., |p| p.left + p.width)
    }

    /// How far it stays from the sides of the window, as the notes do.
    pub fn info_side(&self) -> f32 {
        self.fit().edge()
    }

    /// Puts it where it has room now.
    fn put_info(&mut self, fit: &Fit, window: &Window, cx: &mut Context<Self>) {
        self.free = self.free(fit, window, cx);
        self.free.taken.1 = self.free.taken.1.max(self.shift_takes(fit));
        if let Some(place) = self.free.info {
            self.info.update(cx, |info, cx| info.put(place, fit.s, cx));
        }
    }

    /// Under the row of buttons, over everything that shows on the video.
    pub(super) fn info_layer(&self) -> Option<impl IntoElement + use<>> {
        let place = self.free.info?;
        Some(div().absolute().left(px(place.left)).top(px(place.top)).child(self.info.clone()))
    }

    pub fn info_view(&self) -> Entity<Info> {
        self.info.clone()
    }

    /// So much of the window is not theirs: a bar over them.
    pub fn set_above(&mut self, above: Pixels, cx: &mut Context<Self>) {
        if self.above != above {
            self.above = above;
            cx.notify();
        }
    }

    fn fit(&self) -> Fit {
        self.usual().times(self.grown)
    }

    fn usual(&self) -> Fit {
        if self.style.material { Fit::with_panel(self.room.0, self.room.1) } else { Fit::new(self.room.0, self.room.1) }
    }

    /// As large as they are wanted, if there is room.
    fn grow(&mut self, window: &Window) {
        self.grown = if self.wish > 1. { self.usual().grows(self.wish, &self.time_widths(window), self.osd.has) } else { 1. };
    }

    /// How many times as large as usual messages are so far from the left edge. (Three lines are 84 high.)
    pub fn note_times(&self, side: f32) -> f32 {
        let fit = self.fit();
        fit.grown(WIDEST, 84.).min((fit.width - side - fit.edge()) / WIDEST).max(1.)
    }

    /// How much of the lower edge is taken, of how much there is: the subtitles stay above it.
    pub fn clearance(&self) -> (f64, f64) {
        let fit = self.fit();
        let controls = if self.shown() { fit.height - fit.controls_top() } else { 0. };
        let sheet = if self.free.sheet > 0. { self.free.sheet + 12. } else { 0. };
        (f64::from(controls.max(sheet).max(self.offers_top(&fit))), f64::from(fit.height))
    }

    /// The same while nobody sees them: nothing is drawn for it.
    pub fn keep(&mut self, osd: Osd) {
        self.osd = osd;
    }

    /// Opens a menu whose right edge stands at `right`. `from`: the button it belongs to.
    pub fn open_menu(&mut self, title: SharedString, rows: Vec<Row>, from: &'static str, right: f32, window: &mut Window, cx: &mut Context<Self>) {
        self.open_over(from, right, What::Menu(Menu::new(title, rows)), window, cx);
    }

    /// The same at this place in the window.
    pub fn open_menu_at(&mut self, title: SharedString, rows: Vec<Row>, from: &'static str, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        self.open_menu(title, rows, from, 0., window, cx);
        self.put_menu(at);
    }

    pub(super) fn edge(&self, id: &str) -> Rc<Cell<f32>> {
        self.edges.get(id).cloned().unwrap_or_default()
    }

    /// Where the bar is held.
    pub(super) fn held(&self, rail: Rail) -> Option<f32> {
        self.held.filter(|(held, _)| *held == rail).map(|(_, at)| at)
    }

    /// Where it is, and how long or how much is left; and the first alone. While the bar is held: at
    /// that place.
    pub(super) fn time(&self) -> (SharedString, SharedString) {
        let (position, rest) = self.times();
        let whole = if rest.is_empty() { position.clone() } else { format!("{position} / {rest}").into() };
        (whole, position)
    }

    /// Where it is, and how long or how much is left.
    pub(super) fn times(&self) -> (SharedString, SharedString) {
        let (osd, held) = (&self.osd, self.held(Rail::Seek).is_some());
        let there = |there: &SharedString, now: &SharedString| if held && !there.is_empty() { there.clone() } else { now.clone() };
        let position = there(&osd.bubble.time, &osd.position);
        let rest = if osd.show_remaining { there(&osd.bubble.remaining, &osd.duration) } else { osd.duration.clone() };
        (position, rest)
    }

    pub(super) fn hover(&mut self, id: &'static str, over: bool, cx: &mut Context<Self>) {
        if over {
            (self.over, self.tip) = (Some(id), false);
            self._resting = cx.spawn(async move |this, cx| {
                cx.background_executor().timer(TIP).await;
                _ = this.update(cx, |this, cx| {
                    this.tip = !this.has_menu();
                    cx.notify();
                });
            });
        } else if self.over == Some(id) {
            self.over = None;
            self.no_tip(cx);
        }
        cx.notify();
    }

    /// Until the pointer comes again.
    pub(super) fn no_tip(&mut self, cx: &mut Context<Self>) {
        (self.tip, self._resting) = (false, Task::ready(()));
        cx.notify();
    }

    pub(super) fn hover_volume(&mut self, over: bool, cx: &mut Context<Self>) {
        self.over_volume = over;
        self.turn(cx);
    }

    pub(super) fn keys_on_volume(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.keys_volume != on {
            self.keys_volume = on;
            self.turn(cx);
        }
    }

    /// Somebody drags one of the bars.
    pub(super) fn holds(&self) -> bool {
        self.held.is_some()
    }

    /// They are gone, and the pointer with them.
    pub(super) fn leave_bars(&mut self, cx: &mut Context<Self>) {
        (self.over, self.over_volume, self.over_shift) = (None, false, None);
        self.no_tip(cx);
        self.look(None, cx);
        self.turn(cx);
    }

    fn turn(&mut self, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        self.bar.turn(self.osd.can_seek && (self.over_bar.is_some() || self.held(Rail::Seek).is_some()), now);
        self.volume.turn(self.over_volume || self.keys_volume || self.held(Rail::Volume).is_some(), now);
        cx.notify();
    }

    pub(super) fn grab(&mut self, rail: Rail, at: f32, cx: &mut Context<Self>) {
        self.held = Some((rail, at));
        cx.emit(Ask::Active);
        match rail {
            Rail::Seek => self.look(Some(at), cx),
            Rail::Volume => cx.emit(Ask::Volume(at)),
            Rail::Shift => {}
        }
        self.turn(cx);
    }

    /// The pointer moved, over this bar or elsewhere.
    pub(super) fn slide(&mut self, rail: Rail, at: f32, over: bool, cx: &mut Context<Self>) {
        let held = self.held(rail);
        if held.is_some() && held != Some(at) {
            self.held = Some((rail, at));
            if rail == Rail::Volume {
                cx.emit(Ask::Volume(at));
            }
            cx.notify();
        }
        let there = (over || held.is_some()).then_some(at);
        match rail {
            Rail::Seek => self.look(there, cx),
            Rail::Shift if self.over_shift != there => {
                self.over_shift = there;
                cx.notify();
            }
            Rail::Shift | Rail::Volume => {}
        }
    }

    pub(super) fn let_go(&mut self, rail: Rail, at: f32, over: bool, cx: &mut Context<Self>) {
        if self.held(rail).is_none() {
            return;
        }
        self.held = None;
        if rail == Rail::Seek {
            cx.emit(Ask::SeekTo(at));
            self.look(over.then_some(at), cx);
        }
        if let (Rail::Shift, Some(secs)) = (rail, self.shift_at(at)) {
            self.over_shift = over.then_some(at);
            cx.emit(Ask::Shift(secs));
        }
        self.turn(cx);
    }

    /// True: it moves, and somebody sees it.
    fn follow_wave(&mut self, now: Instant, cx: &App) -> bool {
        let runs = !self.osd.paused && !self.osd.buffering && self.osd.cover.is_none() && !self.holds();
        self.wave.turn(runs, now);
        self.style.material && self.shown() && (self.wave.moves(now) || runs && !cx.reduce_motion())
    }

    fn look(&mut self, at: Option<f32>, cx: &mut Context<Self>) {
        if self.over_bar != at {
            self.over_bar = at;
            cx.emit(Ask::Look(at));
            self.turn(cx);
        }
    }

    pub(super) fn wheel(&mut self, e: &ScrollEvent, cx: &mut Context<Self>) {
        if e.delta.pixel_delta(px(20.)).y != px(0.) {
            let steps = self.steps(e.delta, cx);
            (0..steps.abs()).for_each(|_| cx.emit(Ask::Louder(steps > 0)));
        }
        self.activity(cx);
        cx.emit(Ask::Active);
        cx.stop_propagation();
    }
}

impl Render for Controls {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = cx.background_executor().now();
        self.follow_question(window, cx);
        let presence = self.follow_presence(now, window, cx);
        let (signs, menu) = (self.signs.follow(&self.osd, now), self.has_menu());
        let offers = self.offers.follow(&self.osd, menu, self.shown(), now);
        self.follow_offer(window, cx);
        self.follow_shift(window, cx);
        self.follow_finder(window, cx);
        let waves = self.follow_wave(now, cx);
        if presence || signs || offers || waves || self.bar.moves(now) || self.volume.moves(now) {
            window.request_animation_frame();
        }
        let view = window.viewport_size();
        self.room = (f32::from(view.width), f32::from(view.height - self.above));
        self.grow(window);
        let fit = self.fit();
        self.put_info(&fit, window, cx);
        let all = self.all(&fit, window, cx);
        self.surface(fit, all.into_any_element(), cx)
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{Modifiers, MouseButton, ScrollDelta, ScrollEvent, TestAppContext, point, px, size};

    use super::super::osd::{Ask, Osd, Side};
    use super::super::seen::{Seen, open, osd};
    use super::super::menu::Row;
    use super::super::style::Style;
    use super::super::tracks::{Line, Tracks};

    const ROW: [&str; 14] = [
        "play", "back", "forward", "previous", "next", "volume", "time", "chapter", "tracks", "subtitles", "reset", "settings", "mini", "fullscreen",
    ];

    #[gpui_kit::test]
    fn the_row_is_kuraras(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 1280., 720.);
        assert_eq!(s.row(&ROW), ROW);
        assert_eq!(s.row(&["go-back", "title", "favourite"]), ["go-back", "title", "favourite"]);
        // The seek bar goes from gutter to gutter, right above the row.
        let bar = s.place("seek").unwrap();
        assert_eq!((bar.left(), bar.right(), bar.top(), bar.size.height), (px(24.), px(1256.), px(646.), px(20.)));
        let play = s.place("play").unwrap();
        assert_eq!((play.left(), play.top(), play.size.width), (px(7.), px(668.), px(44.)));
        assert_eq!(s.place("fullscreen").unwrap().right(), px(1271.));
        assert_eq!(s.place("go-back").unwrap().origin, point(px(10.), px(10.)));
    }

    #[gpui_kit::test]
    fn a_narrow_window_keeps_what_matters_most(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 640., 360.);
        assert_eq!(s.row(&ROW), ["play", "back", "forward", "previous", "next", "volume", "time", "tracks", "subtitles", "settings", "mini", "fullscreen"]);
        s.t.cx.simulate_resize(size(px(400.), px(300.)));
        s.t.cx.run_until_parked();
        assert_eq!(s.row(&ROW), ["play", "volume", "time", "tracks", "subtitles", "settings", "fullscreen"]);
        assert!(s.place("favourite").is_none());
    }

    /// Whatever the size and however long the names, nothing leaves the window or lies on another.
    #[gpui_kit::test]
    fn nothing_overlaps_at_any_size(cx: &mut TestAppContext) {
        let long = "A very long name ".repeat(12);
        let long = Osd { title: long.clone().into(), sub: long.clone().into(), chapter: long.into(), ..osd() };
        let mut s = open(cx, long, 1280., 720.);
        for (w, h) in [(213., 120.), (320., 180.), (479., 270.), (640., 360.), (900., 506.), (1384., 1077.), (2560., 1440.)] {
            s.t.cx.simulate_resize(size(px(w), px(h)));
            s.t.cx.run_until_parked();
            let mut before = px(0.);
            for id in s.row(&ROW) {
                let b = s.place(id).unwrap();
                assert!(b.left() >= before - px(0.5) && b.right() <= px(w + 0.5) && b.bottom() <= px(h + 0.5), "{id} at {w} × {h}: {b:?}, the one before ends at {before:?}");
                before = b.right();
            }
            let (top, bar) = (s.place("title").unwrap(), s.place("seek").unwrap());
            assert!(top.right() <= px(w) && top.bottom() <= bar.top(), "{w} × {h}: {top:?}, {bar:?}");
        }
    }

    /// Somebody wants them larger: they are, and nothing leaves, is cut or lies on something else.
    #[gpui_kit::test]
    fn larger_ones_have_their_room(cx: &mut TestAppContext) {
        let material = Style::material(&crate::look::material::on_video(0xb3261e, essefin_engine::settings::ColorStyle::Faithful));
        let buttons: Vec<_> = ROW.into_iter().filter(|id| !["time", "chapter"].contains(id)).collect();
        let tracks = Tracks { audio: lines("audio", 3), subtitles: lines("subtitle", 9), ..Default::default() };
        let mut s = open(cx, Osd { whole: "1:24:10".into(), tracks, ..osd() }, 1280., 720.);
        for style in [Style::minimal(), material] {
            s.tell(|c, cx| c.dress(style, cx));
            for (w, h) in [(320., 180.), (640., 360.), (720., 900.), (960., 540.), (1280., 400.), (1280., 720.), (1920., 1080.), (2560., 1440.)] {
                let mut usual = None;
                for wish in [1., 1.25, 1.5] {
                    s.tell(|c, cx| c.size(wish, cx));
                    s.resize(w, h);
                    let at = format!("{w} × {h}, {wish} times, material: {}", style.material);
                    let (row, high) = (s.row(&buttons), s.place("settings").unwrap().size.height);
                    let (had, before) = usual.get_or_insert((row.clone(), high)).clone();
                    assert_eq!(row, had, "{at}");
                    assert!(high >= before && (w < 1280. || h < 720. || (high - before * wish).abs() < px(1.)), "{at}: {high:?} after {before:?}");
                    let mut end = px(0.);
                    for id in row {
                        let b = s.place(id).unwrap();
                        assert!(b.left() >= end - px(0.5) && b.right() <= px(w + 0.5) && b.bottom() <= px(h + 0.5), "{id} at {at}: {b:?}, the one before ends at {end:?}");
                        end = b.right();
                    }
                    let (title, bar, back) = (s.place("title").unwrap(), s.place("seek").unwrap(), s.place("go-back").unwrap());
                    assert!(title.bottom() <= bar.top() + px(0.5) && title.right() <= px(w) && back.bottom() <= bar.top(), "{at}: {title:?}, {back:?}, {bar:?}");
                    let taken = s.t.page.read_with(s.t.cx, |c, _| c.clearance().0 as f32);
                    assert!(wish == 1. || taken <= h / 2. || high == before, "{at}: {taken} of {h}");
                    // The tracks and the gear's menu stay in the window, and over the controls where they can.
                    for (panel, first) in [("tracks-panel", "audio/1"), ("menu", "row/0")] {
                        let right = f32::from(s.place("settings").unwrap().right());
                        s.t.page.update_in(s.t.cx, |c, window, cx| match panel {
                            "menu" => c.open_menu("Settings".into(), menu_rows(), "settings", right, window, cx),
                            _ => c.open_tracks(right, window, cx),
                        });
                        s.t.cx.run_until_parked();
                        let b = s.place(panel).unwrap();
                        assert!(b.left() >= px(0.) && b.top() >= px(0.) && b.right() <= px(w) && b.bottom() <= px(h), "{panel} at {at}: {b:?}");
                        let row = s.place(first).unwrap();
                        assert!(h < 360. || row.top() >= b.top() && row.bottom() <= b.bottom() && row.right() <= b.right(), "{panel} at {at}: {row:?} in {b:?}");
                        s.keys("escape");
                    }
                }
            }
        }
    }

    fn lines(kind: &str, n: usize) -> Vec<Line> {
        (1..=n).map(|n| Line { id: format!("{kind}/{n}").into(), name: format!("English {n}").into(), detail: "AAC".into(), chosen: n == 1, ..Default::default() }).collect()
    }

    fn menu_rows() -> Vec<Row> {
        (0..12).map(|n| Row { id: format!("row/{n}"), name: format!("Row {n}"), aside: "Some value".into(), icon: "palette", opens: true, ..Default::default() }).collect()
    }

    #[gpui_kit::test]
    fn every_button_asks_for_its_own(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 1280., 720.);
        let right = |s: &mut Seen, id| f32::from(s.place(id).unwrap().right());
        let (tracks, settings) = (right(&mut s, "tracks"), right(&mut s, "settings"));
        for (id, ask) in [
            ("go-back", Ask::Back),
            ("favourite", Ask::ToggleFavourite),
            ("play", Ask::PlayPause),
            ("back", Ask::Skip(Side::Back)),
            ("forward", Ask::Skip(Side::Forward)),
            ("previous", Ask::Previous),
            ("next", Ask::Next),
            ("time", Ask::ToggleRemaining),
            ("tracks", Ask::Tracks(tracks)),
            ("subtitles", Ask::ToggleSubtitles),
            ("reset", Ask::Reset),
            ("settings", Ask::Settings(settings)),
            ("mini", Ask::Mini),
            ("fullscreen", Ask::Fullscreen),
        ] {
            s.t.cx.update(|window, cx| window.click(id, cx));
            assert_eq!(s.asked(), [ask], "{id}");
        }
        s.t.cx.update(|window, cx| window.click("volume-button", cx));
        assert_eq!(s.asked(), [Ask::ToggleMute]);
    }

    /// The video plays on while the bar is dragged, and moves once, when it is let go.
    #[gpui_kit::test]
    fn dragging_the_bar_seeks_once_at_the_end(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 1280., 720.);
        let (from, to) = (s.at("seek", 0.25), s.at("seek", 0.75));
        s.to(from, false);
        assert_eq!(s.asked(), [Ask::Look(Some(0.25))]);
        s.t.cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        // Also far above the bar.
        s.to(point(to.x, px(200.)), true);
        assert!(s.asked().iter().all(|a| matches!(a, Ask::Look(_))));
        // The time tells the place under the pointer meanwhile.
        assert_eq!(s.t.page.read_with(s.t.cx, |c, _| c.time().0).as_ref(), "6:02 / 24:10");
        s.t.cx.simulate_mouse_up(point(to.x, px(200.)), MouseButton::Left, Modifiers::default());
        let asked = s.asked();
        assert_eq!(asked[0], Ask::SeekTo(0.75), "{asked:?}");
        assert!(!asked[1..].iter().any(|a| matches!(a, Ask::SeekTo(_))));
        assert_eq!(s.t.page.read_with(s.t.cx, |c, _| c.time().0).as_ref(), "12:05 / 24:10");
    }

    #[gpui_kit::test]
    fn what_cannot_be_moved_in_has_a_bar_that_does_nothing(cx: &mut TestAppContext) {
        let mut s = open(cx, Osd { can_seek: false, at: None, duration: "".into(), ..osd() }, 1280., 720.);
        let at = s.at("seek", 0.5);
        s.to(at, false);
        s.t.cx.simulate_click(at, Modifiers::default());
        s.t.cx.update(|window, cx| {
            window.click("back", cx);
            window.click("forward", cx);
        });
        assert_eq!(s.asked(), []);
        assert_eq!(s.t.page.read_with(s.t.cx, |c, _| c.time().0).as_ref(), "12:05");
    }

    #[gpui_kit::test]
    fn at_an_end_of_the_queue_one_button_leads_nowhere(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 1280., 720.);
        let both = |s: &mut Seen| {
            s.press("previous");
            s.press("next");
            s.asked().into_iter().filter(|a| matches!(a, Ask::Previous | Ask::Next)).collect::<Vec<_>>()
        };
        for style in [None, Some(Style::material(&crate::look::material::on_video(0xb3261e, essefin_engine::settings::ColorStyle::Faithful)))] {
            if let Some(style) = style {
                s.tell(|c, cx| c.dress(style, cx));
            }
            for (previous, next, asks) in [(true, true, vec![Ask::Previous, Ask::Next]), (false, true, vec![Ask::Next]), (true, false, vec![Ask::Previous])] {
                s.show(Osd { previous, next, ..osd() });
                assert_eq!(both(&mut s), asks);
            }
        }
    }

    #[gpui_kit::test]
    fn the_volume_slides_out_and_the_wheel_turns_it(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 1280., 720.);
        let time = s.place("time").unwrap().left();
        assert!(s.place("volume-slider").is_none());
        let over = s.at("volume-button", 0.5);
        s.to(over, false);
        s.after(400);
        assert_eq!(s.place("time").unwrap().left(), time + px(88.));
        let half = s.at("volume-slider", 0.5);
        s.t.cx.simulate_click(half, Modifiers::default());
        assert_eq!(s.asked(), [Ask::Volume(0.5)]);
        for (dy, louder) in [(40., true), (-40., false)] {
            let position = s.at("tracks", 0.5);
            s.t.cx.simulate_event(ScrollEvent { position, delta: ScrollDelta::Pixels(point(px(0.), px(dy))), ..Default::default() });
            assert_eq!(s.asked(), [Ask::Louder(louder)]);
        }
    }

    /// Its name comes after half a second, above the seek bar, and goes with a click.
    #[gpui_kit::test]
    fn a_button_tells_its_name_and_key(cx: &mut TestAppContext) {
        let mut s = open(cx, osd(), 1280., 720.);
        let over = s.at("fullscreen", 0.5);
        s.to(over, false);
        assert!(s.place("tip").is_none());
        s.after(510);
        let tip = s.place("tip").expect("a name");
        assert!(tip.bottom() <= s.place("seek").unwrap().top() && tip.right() <= px(1272.), "{tip:?}");
        assert_eq!(s.name("fullscreen"), "Full screen (F)");
        assert_eq!(s.name("back"), "Rewind 10 seconds (J)");
        s.t.cx.simulate_click(over, Modifiers::default());
        assert!(s.place("tip").is_none());
    }

    /// Never at the very edge, though it would just fit there.
    #[gpui_kit::test]
    fn a_name_keeps_away_from_the_edge(cx: &mut TestAppContext) {
        let mut s = open(cx, Osd { favourite: Some(true), ..osd() }, 1280., 720.);
        for w in (1280..2560).step_by(80) {
            let (w, h) = (w as f32, w as f32 * 9. / 16.);
            s.t.cx.simulate_resize(size(px(w), px(h)));
            for id in ["go-back", "favourite", "play", "fullscreen"] {
                let over = s.at(id, 0.5);
                s.to(over, false);
                s.after(510);
                let tip = s.place("tip").expect("a name");
                // (Whole pixels, so half a one may be missing.)
                assert!(tip.left() >= px(7.5) && tip.right() <= px(w - 7.5), "{id} at {w}: {tip:?}");
            }
        }
    }
}
