//! Audio & subtitles: two lists side by side, which stay open while one chooses (PLY-115 to 132).

use std::time::Duration;

use gpui_kit::component::{InteractiveElementExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::button::{bubble, glyph, hung};
use super::controls::{Controls, TEXT};
use super::fit::Fit;
use super::minimal::width_of;
use super::osd::Ask;
use super::over::{Over, Rest, What, surface};
use super::scroll_bar::{Scroll, WIDE};
use super::style::Style;
use crate::words::tr;

/// What the panel shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tracks {
    pub audio: Vec<Line>,
    /// "Off" and the tracks.
    pub subtitles: Vec<Line>,
    /// What else there is to do with subtitles, under a line.
    pub more: Vec<Line>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub id: SharedString,
    pub name: SharedString,
    pub detail: SharedString,
    pub icon: &'static str,
    pub chosen: bool,
    /// It does nothing now. Choosing it tells why.
    pub dim: bool,
    /// The list it opens in place of the subtitles.
    pub under: Option<Level>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Level {
    pub rows: Vec<Line>,
    /// Beside its name.
    pub value: SharedString,
    /// Under its rows.
    pub note: SharedString,
    /// The panel gets as low as it can: the subtitles it moves are to be seen above it.
    pub low: bool,
    /// It stands alone at the side: how the subtitles look in the middle is to be seen beside it.
    pub aside: bool,
}

/// A row, and with the gap to the next one.
const ROW: f32 = 40.;
const STEP: f32 = 42.;
/// The name of a list, with its gap.
const HEAD: f32 = 38.;
/// A line between two parts, with the room around it.
const LINE: f32 = 9.;
/// Around the lists: left and right together, above and under them together.
const SIDES: f32 = 24.;
const ENDS: f32 = 20.;
/// How wide a list is that stands alone at the side.
const ASIDE: f32 = 250.;
/// A detail is cut from here on.
const DETAIL: f32 = 120.;
const NAME: f32 = 15.;
const SMALL: f32 = 13.;
/// In a row: its edges, the icon and the gaps.
const LEFT: f32 = 8.;
const RIGHT: f32 = 10.;
const ICON: f32 = 20.;
const GAP: f32 = 10.;
/// How many rows Page Up and Page Down go.
const PAGE: isize = 8;
/// A name that is cut shows whole when its row has been lit this long.
const WAIT: Duration = Duration::from_millis(500);

impl Tracks {
    /// The row whose list is open.
    fn opened(&self, level: &Option<SharedString>) -> Option<(&Line, &Level)> {
        let row = self.more.iter().find(|row| Some(&row.id) == level.as_ref())?;
        Some((row, row.under.as_ref()?))
    }

    /// How many rows the list of subtitles has now.
    fn count(&self, level: &Option<SharedString>) -> usize {
        self.opened(level).map_or(self.subtitles.len() + self.more.len(), |(_, level)| level.rows.len() + 1)
    }
}

/// The panel while it is open.
pub(super) struct Panel {
    /// The row whose list shows in place of the subtitles.
    level: Option<SharedString>,
    /// The keys are in the list of sound.
    sound: bool,
    lit: Option<usize>,
    rest: Rest,
    /// Of the sound and the subtitles.
    lists: [Scroll; 2],
    /// The lit row has been lit for a while.
    whole: bool,
    _waiting: Task<()>,
    shape: Shape,
    /// Nobody has seen it yet: what is on is still to be brought into view.
    new: bool,
}

/// Where everything is in the panel, at its usual size. It is drawn `k` times as large.
#[derive(Clone, Copy, Default)]
struct Shape {
    k: f32,
    width: f32,
    /// The sound stands above the subtitles.
    stacked: bool,
    /// There is so little room that both scroll as one.
    one: bool,
    /// Width and height of the lists.
    audio: Option<(f32, f32)>,
    subtitles: (f32, f32),
}

impl Shape {
    fn new(t: &Tracks, level: &Option<SharedString>, fit: &Fit, window: &Window) -> Self {
        let k = fit.k;
        let opened = t.opened(level).map(|(_, level)| level);
        let low = opened.is_some_and(|level| level.low);
        let aside = opened.filter(|level| level.aside);
        let sound = !t.audio.is_empty() && aside.is_none();
        let stacked = sound && fit.narrow;
        // Every list counts, so that the panel keeps its width when another opens.
        let widest = |rows: &mut dyn Iterator<Item = &Line>| rows.map(|row| row.width(window) + 4.).fold(0., f32::max).clamp(220., 560.);
        let under = || t.more.iter().filter_map(|row| row.under.as_ref());
        let audio = if sound { widest(&mut t.audio.iter()) } else { 0. };
        let all = || widest(&mut t.subtitles.iter().chain(&t.more).chain(under().flat_map(|level| &level.rows)));
        let subtitles = aside.map_or_else(all, |level| widest(&mut level.rows.iter()).max(ASIDE));
        let between = if sound && !stacked { LINE } else { 0. };
        let wanted = SIDES + between + if stacked { audio.max(subtitles) } else { audio + subtitles };
        let width = wanted.min((fit.width - 2. * fit.gutter) / k);
        let room = width - SIDES - between;
        let audio_width = match (stacked, audio + subtitles <= room) {
            (true, _) => room,
            (_, true) if sound => audio + (room - audio - subtitles) / 2.,
            _ if audio <= subtitles => audio.min(room / 2.),
            _ => room - subtitles.min(room / 2.),
        };
        let subtitles_width = if stacked { room } else { room - audio_width };

        let note = opened.filter(|level| level.low).map_or(0., |level| level.note_height(subtitles_width, window));
        let most = ((fit.controls_top() - 140.).max(120.) / k).min(super::over::room(fit).1 / k - ENDS - HEAD - note);
        let rows = |n: usize| n as f32 * STEP;
        let sound = sound && !(stacked && low);
        let audio_rows = rows(t.audio.len());
        let above = audio_rows.min((2. * STEP).max(most * 0.3));
        let left = most - if stacked && sound { above + HEAD + LINE } else { 0. };
        // The lists of the subtitles share the height of the longest: opening one moves nothing.
        let own = rows(t.subtitles.len() + t.more.len()) + if t.more.is_empty() { 0. } else { LINE };
        let height = match opened {
            Some(level) if level.low => rows(level.rows.len() + 1),
            _ => under().map(|level| rows(level.rows.len() + 1)).fold(own, f32::max),
        };
        let one = stacked && sound && left < height.min(2. * STEP);
        let subtitles_height = height.min(left).max(0.);
        let audio_height = match (stacked, low) {
            (true, _) => above,
            (_, true) => audio_rows.min(subtitles_height.max(STEP)),
            _ => audio_rows.min(most),
        };
        Self {
            k,
            width,
            stacked,
            one,
            audio: sound.then_some((audio_width, audio_height)),
            subtitles: (subtitles_width, if one { most + HEAD } else { subtitles_height }),
        }
    }
}

impl Level {
    /// The line under its rows.
    fn note_height(&self, width: f32, window: &Window) -> f32 {
        if self.note.is_empty() {
            return 8.;
        }
        let lines = (width_of(&self.note, SMALL, window) / (width - 2. * LEFT)).ceil();
        lines * SMALL * TEXT + 14.
    }
}

impl Line {
    /// What it needs beside its name.
    fn beside(&self, window: &Window) -> f32 {
        let detail = if self.detail.is_empty() { 0. } else { GAP + width_of(&self.detail, SMALL, window).min(DETAIL) };
        LEFT + ICON + GAP + detail + if self.opens() { GAP + ICON } else { 0. } + RIGHT
    }

    fn width(&self, window: &Window) -> f32 {
        width_of(&self.name, NAME, window) + self.beside(window)
    }

    fn is_cut(&self, width: f32, window: &Window) -> bool {
        self.width(window) > width + 0.5 || width_of(&self.detail, SMALL, window) > DETAIL + 0.5
    }

    fn opens(&self) -> bool {
        self.under.is_some() && !self.dim
    }

    fn whole(&self, between: &str) -> SharedString {
        if self.detail.is_empty() { self.name.clone() } else { format!("{}{between}{}", self.name, self.detail).into() }
    }
}

impl Panel {
    fn new(t: &Tracks) -> Self {
        Self {
            level: None,
            sound: !t.audio.is_empty(),
            lit: None,
            rest: Rest::default(),
            lists: Default::default(),
            whole: false,
            _waiting: Task::ready(()),
            shape: Shape::default(),
            new: true,
        }
    }

    /// Scrolls this row into view.
    fn bring(&self, t: &Tracks, sound: bool, row: usize) {
        match (self.shape.one, sound) {
            (true, true) => self.lists[0].at.scroll_to_item(row + 1),
            (true, false) => self.lists[0].at.scroll_to_item(t.audio.len() + 2 + row),
            (false, true) => self.lists[0].at.scroll_to_item(row),
            (false, false) => self.lists[1].at.scroll_to_item(row),
        }
    }

    fn light(&mut self, t: &Tracks, sound: bool, row: usize) {
        (self.sound, self.lit) = (sound, Some(row));
        self.bring(t, sound, row);
    }

    fn step(&mut self, t: &Tracks, by: isize) {
        let last = if self.sound { t.audio.len() } else { t.count(&self.level) } as isize - 1;
        let from = self.lit.map_or(-1, |row| row as isize);
        if last >= 0 {
            self.light(t, self.sound, (from + by).clamp(0, last) as usize);
        }
    }

    /// Into the list of this row, or out of it.
    fn go(&mut self, t: &Tracks, level: Option<SharedString>, row: usize, at: Option<Point<Pixels>>) {
        (self.level, self.rest) = (level, Rest(at));
        if !self.shape.one {
            self.lists[1] = Scroll::default();
        }
        self.light(t, false, row);
    }

    /// One list back. False: there is none.
    pub(super) fn back(&mut self, t: &Tracks, at: Option<Point<Pixels>>) -> bool {
        let Some((opener, _)) = t.opened(&self.level) else { return false };
        let row = t.more.iter().position(|row| row.id == opener.id).unwrap_or_default();
        self.go(t, None, t.subtitles.len() + row, at);
        true
    }

    /// `at`: where the pointer chose it; none: a key. Gives the id of what somebody has to do.
    fn choose(&mut self, t: &Tracks, sound: bool, row: usize, at: Option<Point<Pixels>>) -> Option<SharedString> {
        if at.is_some() {
            if self.rest.rests() {
                return None;
            }
            (self.sound, self.lit) = (sound, Some(row));
        }
        if sound {
            return Some(t.audio.get(row)?.id.clone());
        }
        if let Some((_, level)) = t.opened(&self.level) {
            let Some(row) = row.checked_sub(1) else {
                self.back(t, at);
                return None;
            };
            return Some(level.rows.get(row)?.id.clone());
        }
        let line = t.subtitles.iter().chain(&t.more).nth(row)?;
        if !line.opens() {
            return Some(line.id.clone());
        }
        self.go(t, Some(line.id.clone()), 0, at);
        None
    }
}

fn panel(over: &mut Option<Over>) -> Option<&mut Panel> {
    match &mut over.as_mut()?.what {
        What::Tracks(panel) => Some(panel),
        What::Menu(_) => None,
    }
}

impl Controls {
    /// The rows for the times of the subtitles are open.
    pub fn has_timing(&self) -> bool {
        let Some(What::Tracks(panel)) = self.over_all.as_ref().map(|over| &over.what) else { return false };
        self.osd.tracks.opened(&panel.level).is_some_and(|(row, _)| row.id.ends_with("timing"))
    }

    /// A list is open that stands at the side.
    pub(super) fn tracks_aside(&self) -> bool {
        let Some(What::Tracks(panel)) = self.over_all.as_ref().map(|over| &over.what) else { return false };
        self.osd.tracks.opened(&panel.level).is_some_and(|(_, level)| level.aside)
    }

    /// Opens the tracks, their right edge at `right`.
    pub fn open_tracks(&mut self, right: f32, window: &mut Window, cx: &mut Context<Self>) {
        self.open_over("tracks", right, What::Tracks(Panel::new(&self.osd.tracks)), window, cx);
    }

    fn tracks_keys(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let (t, Some(panel)) = (&self.osd.tracks, panel(&mut self.over_all)) else { return };
        let Shape { stacked, audio, .. } = panel.shape;
        let (sound, lit, both) = (panel.sound, panel.lit, audio.is_some());
        let mut chosen = None;
        match e.keystroke.key.as_str() {
            "down" if stacked && sound && lit.is_some_and(|row| row + 1 >= t.audio.len()) => panel.light(t, false, 0),
            "up" if stacked && both && !sound && lit.unwrap_or(0) == 0 => panel.light(t, true, t.audio.len() - 1),
            "down" => panel.step(t, 1),
            "up" => panel.step(t, -1),
            "pagedown" => panel.step(t, PAGE),
            "pageup" => panel.step(t, -PAGE),
            "home" => panel.step(t, -(isize::MAX / 2)),
            "end" => panel.step(t, isize::MAX / 2),
            "left" if both && !sound => panel.light(t, true, lit.unwrap_or(0).min(t.audio.len() - 1)),
            "right" if sound => panel.light(t, false, lit.unwrap_or(0).min(t.count(&panel.level).saturating_sub(1))),
            "enter" | "space" => chosen = lit.and_then(|row| panel.choose(t, sound, row, None)),
            "escape" | "backspace" => {
                if !panel.back(t, None) {
                    self.close_menu(window, cx);
                }
            }
            // Nothing is there, and the video does not skip under the panel.
            "left" | "right" => {}
            _ => return,
        }
        self.tracks_lit(cx);
        if let Some(id) = chosen {
            cx.emit(Ask::Choose(id));
        }
        cx.stop_propagation();
    }

    /// Another row is lit: its name waits anew.
    fn tracks_lit(&mut self, cx: &mut Context<Self>) {
        if let Some(panel) = panel(&mut self.over_all) {
            panel.whole = false;
            panel._waiting = cx.spawn(async move |this, cx| {
                cx.background_executor().timer(WAIT).await;
                _ = this.update(cx, |this, cx| {
                    if let Some(panel) = self::panel(&mut this.over_all) {
                        panel.whole = true;
                    }
                    cx.notify();
                });
            });
        }
        cx.notify();
    }

    fn tracks_pointer(&mut self, sound: bool, row: usize, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(panel) = panel(&mut self.over_all) else { return };
        if panel.rest.moved(at) && (panel.sound, panel.lit) != (sound, Some(row)) {
            (panel.sound, panel.lit) = (sound, Some(row));
            self.tracks_lit(cx);
        }
    }

    fn tracks_click(&mut self, sound: bool, row: usize, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(panel) = panel(&mut self.over_all) else { return };
        if let Some(id) = panel.choose(&self.osd.tracks, sound, row, Some(at)) {
            cx.emit(Ask::Choose(id));
        }
        self.tracks_lit(cx);
    }

    /// It, and how wide it is.
    pub(super) fn tracks_panel(&mut self, fit: &Fit, window: &Window, cx: &mut Context<Self>) -> Option<(AnyElement, f32)> {
        let (st, k) = (self.style, fit.k);
        let t = &self.osd.tracks;
        let panel = panel(&mut self.over_all)?;
        let shape = Shape::new(t, &panel.level, fit, window);
        panel.shape = shape;
        if std::mem::take(&mut panel.new) {
            for (sound, rows) in [(true, &t.audio), (false, &t.subtitles)] {
                if let Some(row) = rows.iter().position(|row| row.chosen) {
                    panel.bring(t, sound, row);
                }
            }
        }

        let over = self.over_all.as_ref()?;
        let What::Tracks(panel) = &over.what else { return None };
        let opened = t.opened(&panel.level);
        let sound = shape.audio.map(|(width, height)| {
            let rows = t.audio.iter().enumerate().map(|(n, row)| self.track(panel, row, true, n, width, false, window, cx)).collect();
            (width, height, head("audio-head", tr("Audio"), "".into(), k, st), rows)
        });
        let width = shape.subtitles.0;
        let back = Line { id: "tracks-back".into(), name: tr("Subtitles"), icon: "arrow_back", ..Default::default() };
        let rows: Vec<AnyElement> = match opened {
            Some((_, level)) => std::iter::once(&back).chain(&level.rows).enumerate().map(|(n, row)| self.track(panel, row, false, n, width, false, window, cx)).collect(),
            None => t.subtitles.iter().chain(&t.more).enumerate().map(|(n, row)| self.track(panel, row, false, n, width, n == t.subtitles.len(), window, cx)).collect(),
        };
        let (name, value) = opened.map_or((tr("Subtitles"), "".into()), |(row, level)| (row.name.clone(), level.value.clone()));
        let title = head("subtitles-head", name, value, k, st);
        let note = opened.filter(|(_, level)| level.low).map(|(_, level)| {
            let note = div().id("level-note").test_support().role(Role::Label).aria_label(level.note.clone());
            let note = note.flex_none().h(px(level.note_height(width, window) * k)).px(px(LEFT * k)).flex().items_center();
            note.text_size(px(SMALL * k)).text_color(st.dim).child(div().w_full().child(level.note.clone()))
        });

        let surface = surface("tracks-panel", Role::Group, tr("PlayerAudioAndSubtitles"), &over.focus, st)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| this.tracks_keys(e, window, cx)))
            .text_size(px(NAME * k))
            // (Within its outline.)
            .px(px(SIDES / 2. * k - 1.))
            .pt(px(8. * k - 1.))
            .pb(px(12. * k - 1.));
        let list = |id: &'static str, n: usize, height: f32, rows: Vec<AnyElement>| {
            let scroll = &panel.lists[n];
            // Between the lists, or at the edge of the panel.
            let beside = if id == "audio-list" { -6. } else { -WIDE };
            let rows = div().id(id).size_full().flex().flex_col().overflow_y_scroll().lock_scroll_axis().track_scroll(&scroll.at).children(rows);
            let rows = rows.on_scroll(cx.listener(|this, _, _, cx| this.tracks_lit(cx)));
            div().relative().flex_none().h(px(height * k)).child(rows).child(scroll.bar(st).absolute().top_0().bottom_0().right(px(beside)))
        };
        let line = div().flex_none().bg(st.line);
        let panel = match sound {
            Some((_, _, sound_head, sound_rows)) if shape.one => {
                let line = div().flex_none().h(px((HEAD + LINE) * k)).child(line.h(px(1.)).mx(px(8. * k)).mt(px(4. * k)).mb(px(LINE * k - 1. - 4. * k))).child(title);
                let all = std::iter::once(sound_head.into_any_element()).chain(sound_rows).chain([line.into_any_element()]).chain(rows).collect();
                surface.child(list("tracks-list", 0, shape.subtitles.1, all))
            }
            sound => {
                let across = !shape.stacked;
                let sound = sound.map(|(width, height, head, rows)| {
                    let beside = (LINE * k - 1.) / 2.;
                    let line = if across { line.w(px(1.)).mx(px(beside)).my(px(8. * k)) } else { line.h(px(1.)).mx(px(8. * k)).my(px(beside)) };
                    (v_flex().flex_none().w(px(width * k)).child(head).child(list("audio-list", 0, height, rows)), line)
                });
                let subtitles = v_flex().flex_none().w(px(width * k)).child(title).child(list("subtitles-list", 1, shape.subtitles.1, rows)).children(note);
                let (sound, line) = sound.unzip();
                surface.child(div().flex().when(!across, |d| d.flex_col()).children(sound).children(line).child(subtitles))
            }
        };
        Some((panel.into_any_element(), shape.width * k))
    }

    /// `parted`: a line stands above it.
    #[expect(clippy::too_many_arguments)]
    fn track(&self, panel: &Panel, row: &Line, sound: bool, n: usize, width: f32, parted: bool, window: &Window, cx: &Context<Self>) -> AnyElement {
        let (st, k) = (self.style, panel.shape.k);
        let lit = (panel.sound, panel.lit) == (sound, Some(n));
        let icon = if row.icon.is_empty() && row.chosen { "check" } else { row.icon };
        let whole = (lit && panel.whole && row.is_cut(width, window)).then(|| {
            // Its text begins where the text of the row does.
            let (name, most) = (row.whole(" · "), f32::from(window.viewport_size().width) - 16.);
            let long = width_of(&name, SMALL, window) + 20. > most;
            let bubble = bubble(name, long.then_some(most), st);
            deferred(div().absolute().left(px((LEFT + ICON + GAP) * k - 18.)).top(px(ROW * k / 2.)).w(px(0.)).child(hung(Anchor::LeftCenter, 0., bubble)))
        });
        let face = h_flex()
            .id(row.id.clone())
            .test_support()
            .role(Role::ListItem)
            .aria_label(row.whole(", "))
            .aria_selected(lit)
            .aria_toggled(if row.chosen { Toggled::True } else { Toggled::False })
            .relative()
            .w_full()
            .h(px(ROW * k))
            .pl(px(LEFT * k))
            .pr(px(RIGHT * k))
            .gap(px(GAP * k))
            .rounded(px(st.row_corner))
            .cursor_pointer()
            .when(lit, |d| d.bg(st.hover))
            .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| this.tracks_pointer(sound, n, e.position, cx)))
            .on_click(cx.listener(move |this, e: &ClickEvent, _, cx| this.tracks_click(sound, n, e.position(), cx)))
            .child(
                h_flex()
                    .size_full()
                    .gap(px(GAP * k))
                    .when(row.dim, |d| d.opacity(0.55))
                    .child(div().flex_none().size(px(ICON * k)).when(!icon.is_empty(), |d| d.child(glyph(icon, ICON * k, st.text))))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(if row.chosen || lit { st.text } else { st.text.opacity(0.82) })
                            .when(row.chosen, |d| d.font_weight(FontWeight::SEMIBOLD))
                            .child(row.name.clone()),
                    )
                    .when(!row.detail.is_empty(), |d| {
                        d.child(div().flex_none().max_w(px(DETAIL * k)).truncate().text_size(px(SMALL * k)).text_color(st.dim).child(row.detail.clone()))
                    })
                    .when(row.opens(), |d| d.child(glyph("chevron_right", ICON * k, st.dim))),
            )
            .children(whole);
        let line = parted.then(|| div().absolute().top(px(3. * k)).left(px(8. * k)).right(px(8. * k)).h(px(1.)).bg(st.line));
        div().relative().flex_none().h(px(k * if parted { STEP + LINE } else { STEP })).when(parted, |d| d.pt(px(LINE * k))).children(line).child(face).into_any_element()
    }
}

/// The name of a list, and what is set.
fn head(id: &'static str, name: SharedString, value: SharedString, k: f32, st: Style) -> impl IntoElement {
    let label = if value.is_empty() { name.clone() } else { format!("{name}, {value}").into() };
    h_flex()
        .id(id)
        .test_support()
        .role(Role::Label)
        .aria_label(label)
        .flex_none()
        .h(px(36. * k))
        .mb(px(2. * k))
        .pl(px(LEFT * k))
        .pr(px(RIGHT * k))
        .gap(px(8. * k))
        .text_size(px(SMALL * k))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(st.dim)
        .child(name)
        .child(div().text_color(st.text).child(value))
}

#[cfg(test)]
mod tests {
    use gpui_kit::{Modifiers, ScrollDelta, ScrollEvent, TestAppContext, point, px, size};

    use super::super::osd::{Ask, Osd};
    use super::super::seen::{Seen, open, osd};
    use super::{Level, Line, Tracks};

    fn line(id: &str, name: &str, detail: &str) -> Line {
        Line { id: id.to_owned().into(), name: name.to_owned().into(), detail: detail.to_owned().into(), ..Default::default() }
    }

    fn tracks() -> Tracks {
        let second = Level { rows: vec![Line { chosen: true, ..line("second/-1", "Off", "") }, line("second/4", "German", "")], ..Default::default() };
        let timing = Level {
            rows: vec![line("earlier", "Earlier 0.1 s", "G"), line("later", "Later 0.1 s", "H"), line("by-hand", "Adjust by hand…", "")],
            value: "+0.5 s".into(),
            note: "Checking the timing… 12 %".into(),
            low: true,
            ..Default::default()
        };
        Tracks {
            audio: vec![Line { chosen: true, ..line("audio/1", "Japanese", "") }, line("audio/2", "English", "Commentary")],
            subtitles: vec![line("subtitle/-1", "Off", ""), Line { chosen: true, ..line("subtitle/3", "English", "") }, line("subtitle/4", "German", ""), line("subtitle/5", "French", "")],
            more: vec![
                Line { icon: "closed_caption", under: Some(second), ..line("second", "Secondary subtitles", "") },
                Line { icon: "timer", under: Some(timing), ..line("timing", "Subtitle timing", "+0.5 s") },
                Line { icon: "search", ..line("find", "Find subtitles…", "U") },
                Line { icon: "folder_open", ..line("file", "Add a subtitle file…", "") },
            ],
        }
    }

    fn every(t: &Tracks) -> Vec<String> {
        let under = t.more.iter().filter_map(|l| l.under.as_ref()).flat_map(|u| &u.rows);
        let all = t.audio.iter().chain(&t.subtitles).chain(&t.more).chain(under);
        all.map(|l| l.id.to_string()).chain(["tracks-back".to_owned()]).collect()
    }

    impl Seen<'_> {
        fn tracks(&mut self) {
            // (The smallest windows have no button for it, but may get that small while it is open.)
            let right = self.place("tracks").map_or(0., |b| f32::from(b.right()));
            let page = self.t.page.clone();
            self.t.cx.update(|window, cx| page.update(cx, |c, cx| c.open_tracks(right, window, cx)));
            self.t.cx.run_until_parked();
        }
        fn there(&mut self, t: &Tracks) -> Vec<String> {
            self.list(&every(t))
        }
        fn lit_line(&mut self, t: &Tracks) -> Option<String> {
            self.lit(&every(t))
        }
    }

    fn with(t: Tracks) -> Osd {
        Osd { tracks: t, ..osd() }
    }

    #[gpui_kit::test]
    fn two_lists_stand_over_the_button(cx: &mut TestAppContext) {
        let mut s = open(cx, with(tracks()), 1280., 720.);
        s.tracks();
        let (panel, bar) = (s.place("tracks-panel").unwrap(), s.place("seek").unwrap());
        assert_eq!(panel.bottom(), bar.top() - px(8.));
        assert!(panel.right() <= px(1256.));
        let (sound, off, on) = (s.place("audio/1").unwrap(), s.place("subtitle/-1").unwrap(), s.place("subtitle/3").unwrap());
        assert!(sound.right() < off.left() && sound.top() == off.top(), "{sound:?} {off:?}");
        assert_eq!((on.top() - off.top(), off.size.height), (px(42.), px(40.)));
        for column in [sound, off] {
            assert!(column.size.width >= px(219.) && column.size.width <= px(560.), "{column:?}");
        }
        assert_eq!((s.name("audio-head"), s.name("subtitles-head")), ("Audio".into(), "Subtitles".into()));
        assert_eq!(s.lit_line(&tracks()), None);
    }

    #[gpui_kit::test]
    fn without_a_choice_of_sound_there_is_one_list(cx: &mut TestAppContext) {
        let mut s = open(cx, with(Tracks { audio: vec![], ..tracks() }), 1280., 720.);
        s.tracks();
        assert!(s.place("audio-head").is_none());
        s.keys("down left");
        assert_eq!(s.lit_line(&tracks()).as_deref(), Some("subtitle/-1"));
    }

    /// In a narrow window they stand one above the other, and every row can be reached and seen.
    #[gpui_kit::test]
    fn every_row_can_be_reached_at_any_size(cx: &mut TestAppContext) {
        let t = tracks();
        let mut s = open(cx, with(t.clone()), 1280., 720.);
        let all: Vec<_> = t.audio.iter().chain(&t.subtitles).chain(&t.more).map(|l| l.id.to_string()).collect();
        for (w, h) in [(600., 900.), (600., 480.), (400., 300.), (213., 120.)] {
            s.t.cx.simulate_resize(size(px(w), px(h)));
            s.t.cx.run_until_parked();
            s.tracks();
            for (id, key) in all.iter().zip(["down"; 20]).chain(all.iter().rev().skip(1).zip(["up"; 20])).chain([(&all[2], "right")]) {
                s.keys(key);
                assert_eq!(s.lit_line(&t).as_deref(), Some(id.as_str()), "{w} × {h}");
                let row = s.place(id.clone()).unwrap_or_else(|| panic!("no {id} at {w} × {h}"));
                let panel = s.place("tracks-panel").unwrap_or_else(|| panic!("no panel at {w} × {h}"));
                assert!(panel.left() >= px(16.) && panel.right() <= px(w - 16.) && panel.top() >= px(0.) && panel.bottom() <= px(h), "{w} × {h}: {panel:?}");
                assert!(row.top() >= panel.top() && row.bottom() <= panel.bottom() && row.right() <= panel.right(), "{id} at {w} × {h}: {row:?} in {panel:?}");
            }
            // The timing, with its note, fits as well.
            s.keys("home end up up enter");
            assert_eq!(s.lit_line(&t).as_deref(), Some("tracks-back"), "{w} × {h}");
            let (note, panel) = (s.place("level-note").unwrap(), s.place("tracks-panel").unwrap());
            assert!(panel.top() >= px(0.) && note.bottom() <= panel.bottom(), "{w} × {h}: {note:?} in {panel:?}");
            s.keys("escape escape");
            assert!(!s.has_menu());
        }
    }

    #[gpui_kit::test]
    fn keys_walk_through_the_tracks(cx: &mut TestAppContext) {
        let t = tracks();
        let mut s = open(cx, with(t.clone()), 1280., 720.);
        s.tracks();
        for (keys, lit) in [
            ("down", "audio/1"),
            ("down down down", "audio/2"),
            ("right", "subtitle/3"),
            ("pagedown", "file"),
            ("home", "subtitle/-1"),
            ("end", "file"),
            ("pageup", "subtitle/-1"),
            ("end left", "audio/2"),
            ("up up left", "audio/1"),
        ] {
            s.keys(keys);
            assert_eq!(s.lit_line(&t).as_deref(), Some(lit), "after {keys}");
        }
        // Enter and Space choose, and the panel stays.
        s.keys("down enter right space");
        assert_eq!(s.asked(), [Ask::Choose("audio/2".into()), Ask::Choose("subtitle/3".into())]);
        s.keys("backspace");
        assert!(!s.has_menu());
    }

    #[gpui_kit::test]
    fn the_panel_shows_what_became_of_a_choice(cx: &mut TestAppContext) {
        let mut t = tracks();
        let mut s = open(cx, with(t.clone()), 1280., 720.);
        s.tracks();
        s.press("audio/2");
        assert_eq!((s.asked(), s.has_menu()), (vec![Ask::Choose("audio/2".into())], true));
        assert_eq!((s.on("audio/1"), s.on("audio/2")), (true, false));
        (t.audio[0].chosen, t.audio[1].chosen) = (false, true);
        let page = s.t.page.clone();
        s.t.cx.update(|_, cx| page.update(cx, |c, cx| c.show(with(t), cx)));
        s.t.cx.run_until_parked();
        assert_eq!((s.on("audio/1"), s.on("audio/2"), s.has_menu()), (false, true, true));
    }

    #[gpui_kit::test]
    fn a_row_opens_its_list_in_place(cx: &mut TestAppContext) {
        let t = tracks();
        let mut s = open(cx, with(t.clone()), 1280., 720.);
        s.tracks();
        let before = s.place("tracks-panel").unwrap();
        s.keys("right end up up up enter");
        // Nothing moves, and the first row leads back.
        assert_eq!(s.place("tracks-panel").unwrap(), before);
        assert_eq!(s.there(&t), ["audio/1", "tracks-back*", "audio/2", "second/-1", "second/4"]);
        assert_eq!(s.name("subtitles-head"), "Secondary subtitles");
        s.keys("down down enter");
        assert_eq!(s.asked(), [Ask::Choose("second/4".into())]);
        s.keys("home enter");
        assert_eq!(s.lit_line(&t).as_deref(), Some("second"));
        // For the timing it gets low.
        s.keys("down enter");
        let low = s.place("tracks-panel").unwrap();
        assert!(low.bottom() == before.bottom() && low.top() > before.top() && low.size.width == before.size.width, "{low:?}, {before:?}");
        assert_eq!((s.name("subtitles-head"), s.name("level-note")), ("Subtitle timing, +0.5 s".into(), "Checking the timing… 12 %".into()));
        s.keys("down enter enter");
        assert_eq!(s.asked(), [Ask::Choose("earlier".into()), Ask::Choose("earlier".into())]);
        s.keys("escape");
        assert_eq!((s.lit_line(&t).as_deref(), s.has_menu()), (Some("timing"), true));
        // Its row may go while it is open.
        s.keys("enter");
        let page = s.t.page.clone();
        s.t.cx.update(|_, cx| page.update(cx, |c, cx| c.show(with(Tracks { more: vec![], ..tracks() }), cx)));
        s.t.cx.run_until_parked();
        assert_eq!(s.there(&t).len(), 6);
        s.keys("down up enter");
        assert_eq!(s.asked().len(), 1);
    }

    /// What one presses there stays in its place, whatever is said beside its name.
    #[gpui_kit::test]
    fn the_size_is_chosen_beside_the_subtitles(cx: &mut TestAppContext) {
        let with_size = |value: &str| {
            let rows = vec![line("larger", "Larger", ""), line("higher", "Higher", "")];
            let size = Level { rows, value: value.to_owned().into(), low: true, aside: true, ..Default::default() };
            let mut t = tracks();
            t.more.insert(1, Line { under: Some(size), ..line("size", "Size and height", value) });
            t
        };
        let mut s = open(cx, with(with_size("Normal")), 1280., 720.);
        s.tracks();
        let whole = s.place("tracks-panel").unwrap();
        s.press("size");
        let side = s.place("tracks-panel").unwrap();
        assert!(s.place("audio-head").is_none() && side.left() > px(900.) && side.right() > whole.right() && side.right() <= px(1280. - 16.), "{side:?}, {whole:?}");
        let page = s.t.page.clone();
        s.t.cx.update(|_, cx| page.update(cx, |c, cx| c.show(with(with_size("130%, 10% higher")), cx)));
        s.t.cx.run_until_parked();
        assert_eq!(s.place("tracks-panel").unwrap(), side);
        s.keys("escape");
        assert_eq!(s.place("tracks-panel").unwrap().right(), whole.right());
        assert!(s.place("audio-head").is_some());
        // It fits into the smallest windows too.
        for (w, h) in [(600., 480.), (213., 120.)] {
            s.t.cx.simulate_resize(size(px(w), px(h)));
            s.t.cx.run_until_parked();
            s.keys("enter");
            let side = s.place("tracks-panel").unwrap();
            assert!(side.left() >= px(0.) && side.right() <= px(w) && side.top() >= px(0.) && side.bottom() <= px(h), "{w} × {h}: {side:?}");
            s.keys("escape");
        }
    }

    #[gpui_kit::test]
    fn a_new_list_waits_for_the_pointer(cx: &mut TestAppContext) {
        let t = tracks();
        let mut s = open(cx, with(t.clone()), 1280., 720.);
        s.tracks();
        let at = s.press("second");
        assert_eq!(s.lit_line(&t).as_deref(), Some("tracks-back"));
        s.t.cx.simulate_click(at, Modifiers::default());
        s.press("second/4");
        assert_eq!(s.asked(), [Ask::Choose("second/4".into())]);
        let at = s.press("tracks-back");
        assert_eq!(s.there(&t).len(), 10);
        // "Off" lies there now.
        s.to(point(at.x + px(2.), at.y), false);
        s.t.cx.simulate_click(at, Modifiers::default());
        assert_eq!((s.asked(), s.lit_line(&t).as_deref()), (vec![], Some("second")));
        s.to(point(at.x + px(9.), at.y), false);
        assert_eq!(s.lit_line(&t).as_deref(), Some("subtitle/-1"));
    }

    #[gpui_kit::test]
    fn a_dim_row_is_asked_why(cx: &mut TestAppContext) {
        let mut t = tracks();
        t.more[1].dim = true;
        let mut s = open(cx, with(t.clone()), 1280., 720.);
        s.tracks();
        s.press("timing");
        assert_eq!((s.asked(), s.there(&t).len()), (vec![Ask::Choose("timing".into())], 10));
    }

    #[gpui_kit::test]
    fn a_long_list_opens_at_what_is_on(cx: &mut TestAppContext) {
        let mut t = tracks();
        t.subtitles.extend((10..60).map(|n| line(&format!("subtitle/{n}"), &format!("Language {n}"), "")));
        (t.subtitles[1].chosen, t.subtitles[40].chosen) = (false, true);
        let on = t.subtitles[40].id.clone();
        let mut s = open(cx, with(t), 1280., 720.);
        s.tracks();
        let (row, panel) = (s.place(on).unwrap(), s.place("tracks-panel").unwrap());
        assert!(panel.top() >= px(8.) && row.top() > panel.top() && row.bottom() < panel.bottom(), "{row:?} in {panel:?}");
    }

    #[gpui_kit::test]
    fn a_list_that_goes_on_has_a_bar(cx: &mut TestAppContext) {
        let mut s = open(cx, with(tracks()), 600., 480.);
        s.tracks();
        let panel = s.place("tracks-panel").unwrap();
        let (x, last) = (panel.right() - px(7.), |s: &mut Seen| s.place("file").unwrap().bottom());
        assert!(last(&mut s) > panel.bottom());
        let top = s.place("subtitle/-1").unwrap().top();
        s.pull(point(x, top + px(4.)), point(x, panel.bottom()));
        assert!(last(&mut s) <= panel.bottom());
        assert_eq!((s.has_menu(), s.asked()), (true, vec![]));
    }

    #[gpui_kit::test]
    fn a_name_that_is_cut_shows_whole(cx: &mut TestAppContext) {
        let mut t = tracks();
        t.subtitles[2].name = "A name that nobody can read ".repeat(6).into();
        let mut s = open(cx, with(t), 1280., 720.);
        s.tracks();
        let (short, long) = (s.at("subtitle/3", 0.5), s.at("subtitle/4", 0.5));
        s.to(short, false);
        s.after(510);
        assert!(s.place("tip").is_none());
        s.to(long, false);
        assert!(s.place("tip").is_none());
        s.after(510);
        let tip = s.place("tip").expect("the whole name");
        assert!(tip.left() >= px(7.5) && tip.right() <= px(1272.5) && tip.size.width > px(560.), "{tip:?}");
        s.t.cx.simulate_event(ScrollEvent { position: long, delta: ScrollDelta::Pixels(point(px(0.), px(-40.))), ..Default::default() });
        s.t.cx.run_until_parked();
        assert!(s.place("tip").is_none());
    }

    #[gpui_kit::test]
    fn a_click_beside_the_tracks_only_closes_them(cx: &mut TestAppContext) {
        let mut s = open(cx, with(tracks()), 1280., 720.);
        s.tracks();
        let (panel, over) = (s.place("tracks-panel").unwrap(), s.at("tracks", 0.5));
        s.t.cx.simulate_click(point(panel.left() + px(3.), panel.top() + px(3.)), Modifiers::default());
        assert!(s.has_menu());
        s.t.cx.simulate_click(over, Modifiers::default());
        s.t.cx.run_until_parked();
        assert_eq!((s.asked(), s.has_menu()), (vec![], false));
    }
}
