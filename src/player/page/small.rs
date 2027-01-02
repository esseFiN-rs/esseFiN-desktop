//! The video goes to a small window and comes back (PLY-291 to 298).

use std::rc::Rc;
use std::time::Duration;

use essefin_engine::settings::app::PlayerRightClick;
use essefin_engine::settings::desktop::SECTION_STATE;
use essefin_engine::video::player::{Asks, Level};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::super::mini::{Does, Mini, Rect, Saved, Stay};
use super::super::osd::{Ask, Osd};
use super::super::repeats::Repeats;
use super::super::shown;
use super::super::style::Style;
use super::PlayerPage;
use crate::shell::Quit;
use crate::words::tr;

/// Where its place is kept.
const PLACE: &str = "miniPlayer";
/// The picture has to be there by then, or it stays in the large player.
const IN_TIME: Duration = Duration::from_secs(5);
/// What is said of the volume stays this long, and other things.
const VOLUME: Duration = Duration::from_millis(1500);
const SAID: Duration = Duration::from_secs(3);

/// The window it is in.
pub(super) struct Small {
    pub view: Entity<Mini>,
    pub window: AnyWindowHandle,
    /// The video is in it. Until then the page keeps it.
    pub there: bool,
    /// The display it is on.
    display: Option<Rc<dyn PlatformDisplay>>,
    muted: bool,
    _heard: [Subscription; 3],
}

/// What a new window begins with.
struct New {
    osd: Osd,
    style: Style,
    by: f32,
    display: Option<Rc<dyn PlatformDisplay>>,
    /// Where it stood last time, and whether that was on this display.
    saved: Option<(Saved, bool)>,
    repeats: Repeats,
}

fn name_of(display: &Rc<dyn PlatformDisplay>) -> String {
    display.uuid().map(|id| id.to_string()).unwrap_or_default()
}

/// `ESSEFIN_NO_LAYERS=1`: as on a desktop that has none, such as GNOME, for trying that elsewhere.
fn layers() -> bool {
    std::env::var_os("ESSEFIN_NO_LAYERS").is_none()
}

/// How the window is asked for. None: there is nothing of this kind here.
#[cfg_attr(not(any(target_os = "linux", target_os = "freebsd")), allow(unused_variables))]
fn options(stay: Stay, new: &New, cx: &App) -> Option<WindowOptions> {
    let usual = WindowOptions {
        focus: false,
        display_id: new.display.as_ref().map(|d| d.id()),
        window_background: WindowBackgroundAppearance::Transparent,
        app_id: Some(crate::APP_ID.into()),
        titlebar: None,
        // The video needs every picture, whether the window has the keys or not.
        inactive_frame_interval: None,
        ..Default::default()
    };
    match stay {
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        Stay::Layer if cx.compositor_name() != "X11" && layers() => {
            use gpui_kit::layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions};
            let layer = LayerShellOptions {
                namespace: "essefin-mini".into(),
                layer: Layer::Overlay,
                anchor: Anchor::all(),
                exclusive_zone: Some(px(0.)),
                keyboard_interactivity: KeyboardInteractivity::OnDemand,
                ..Default::default()
            };
            // (No size: all that is free of the display.)
            let window_bounds = Some(WindowBounds::Windowed(Bounds::default()));
            Some(WindowOptions { kind: WindowKind::LayerShell(layer), window_bounds, ..usual })
        }
        Stay::Layer => None,
        Stay::Window => {
            let free = new.display.as_ref().map(|d| d.visible_bounds());
            let area = free.map_or(size(px(1920.), px(1080.)), |b| b.size);
            let r = Mini::window((f32::from(area.width), f32::from(area.height)), new.by, new.saved.as_ref()).bounds();
            let at = Bounds::new(free.map_or(r.origin, |b| b.origin + r.origin), r.size);
            let above = cfg!(not(any(target_os = "linux", target_os = "freebsd")));
            Some(WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(at)),
                window_min_size: Some(size(px(240.), px(100.))),
                titlebar: Some(TitlebarOptions { title: Some(tr("MiniPlayer")), appears_transparent: true, ..Default::default() }),
                window_decorations: Some(WindowDecorations::Client),
                kind: if above { WindowKind::PopUp } else { WindowKind::Normal },
                window_background: WindowBackgroundAppearance::Opaque,
                ..usual
            })
        }
    }
}

/// A layer over the display, or where there are none a window as others are.
async fn make(new: New, cx: &mut AsyncApp) -> anyhow::Result<(AnyWindowHandle, Entity<Mini>)> {
    let mut why = anyhow::anyhow!("no window for it here");
    for stay in [Stay::Layer, Stay::Window] {
        let asked = cx.update(|cx| {
            let options = options(stay, &new, cx)?;
            let at = options.window_bounds.map_or(Point::default(), |b| b.get_bounds().origin);
            let view = cx.new(|cx| Mini::new(new.osd.clone(), new.style, stay, new.by, new.saved.clone(), new.repeats.clone(), cx));
            let shown = view.clone();
            let window = cx.open_window(options, move |window, cx| {
                window.focus(&shown.focus_handle(cx), cx);
                shown
            });
            Some((window, view, at))
        });
        let Some((window, view, _at)) = asked else { continue };
        match window.await {
            Ok(window) => {
                #[cfg(any(target_os = "linux", target_os = "freebsd"))]
                window.update(cx, |_, window, cx| super::above::keep(window, _at, cx))?;
                return Ok((window.into(), view));
            }
            Err(e) => {
                log::info!("no {stay:?} for the small window: {e:#}");
                why = e;
            }
        }
    }
    Err(why)
}

impl PlayerPage {
    /// The video leaves the pages alone.
    pub(super) fn is_small(&self) -> bool {
        self.small.as_ref().is_some_and(|s| s.there)
    }

    pub(super) fn offers_small(&self) -> bool {
        self.state.playing.is_some() && !self.settings.get_bool("main", "forceAlwaysFS")
    }

    /// Into the small window, where it stood last time. False: it cannot go there now.
    pub(super) fn shrink(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.shrinks {
            return true;
        }
        if self.small.is_some() || !self.here.mini || !self.state.open || self.state.question.is_some() {
            return false;
        }
        self.shrinks = true;
        let saved = Saved::read(&self.settings.get(SECTION_STATE, PLACE));
        let own = saved.as_ref().and_then(|s| cx.displays().into_iter().find(|d| name_of(d) == s.display));
        let there = own.is_some();
        let new = New {
            osd: shown::osd(&self.state, &self.position, &self.here),
            style: self.style,
            by: self.state.shape.unwrap_or(16. / 9.) as f32,
            display: own.or_else(|| window.display(cx)),
            saved: saved.map(|s| (s, there)),
            repeats: self.repeats.clone(),
        };
        self.open_new(new, window, cx);
        true
    }

    /// It stays where it is. Who left the large player for it is done with it then.
    fn stays(&mut self, cx: &mut Context<Self>) {
        self.shrinks = false;
        if std::mem::take(&mut self.leaves) {
            self.leave(cx);
        }
    }

    fn open_new(&mut self, new: New, window: &mut Window, cx: &mut Context<Self>) {
        let display = new.display.clone();
        self._moves = cx.spawn_in(window, async move |this, cx| {
            let made = make(new, cx).await;
            _ = this.update_in(cx, |this, window, cx| match made {
                Ok((into, view)) => this.follow_into(into, view, display, window, cx),
                Err(e) => {
                    log::warn!("no small window: {e:#}");
                    this.stays(cx);
                }
            });
        });
    }

    /// The window is there: the picture follows, and then the page goes.
    pub(super) fn follow_into(&mut self, into: AnyWindowHandle, view: Entity<Mini>, display: Option<Rc<dyn PlatformDisplay>>, window: &mut Window, cx: &mut Context<Self>) {
        // (It may be over by now.)
        if !self.state.open {
            return close(into, cx);
        }
        let id = into.window_id();
        let page = cx.weak_entity();
        let main = window.window_handle();
        let _heard = [
            cx.subscribe_in(&view, window, |this, _, does: &Does, window, cx| this.does(does, window, cx)),
            cx.observe_in(&view, window, |this, _, window, cx| this.tell_around(window, cx)),
            cx.on_window_closed(move |cx, closed| {
                if closed == id {
                    _ = main.update(cx, |_, window, cx| page.update(cx, |this, cx| this.lost(id, window, cx)));
                }
            }),
        ];
        // The desktop closes it, or the user does with a key of the desktop.
        let shown = view.downgrade();
        _ = into.update(cx, |_, window, cx| {
            window.on_window_should_close(cx, move |_, cx| {
                _ = shown.update(cx, |_, cx| cx.emit(Does::Stop));
                false
            });
        });
        let small = Small { view: view.clone(), window: into, there: false, display, muted: self.state.volume.muted, _heard };
        let before = self.small.replace(small);
        self.keep_controls(cx);
        let Some(video) = &self.video else {
            return self.arrived(before, window, cx);
        };
        let went = into.update(cx, |_, window, cx| video.go(Some(IN_TIME), window, cx)).and_then(|went| went);
        let (spot, went) = match went {
            Ok(both) => both,
            Err(e) => return self.not_arrived(before, &e, window, cx),
        };
        view.update(cx, |m, cx| m.carry(Some(spot), cx));
        self._moves = cx.spawn_in(window, async move |this, cx| {
            let went = went.await;
            _ = this.update_in(cx, |this, window, cx| match went {
                Ok(()) => this.arrived(before, window, cx),
                Err(e) => this.not_arrived(before, &e, window, cx),
            });
        });
    }

    /// `before`: the small window it was in, on another display.
    fn arrived(&mut self, before: Option<Small>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(small) = &mut self.small else { return };
        small.there = true;
        (self.shrinks, self.leaves) = (false, false);
        if let Some(before) = before {
            close(before.window, cx);
        }
        self.spot = None;
        self.put_away(window, cx);
        self.keep_place(cx);
        self.show(cx);
        self.tell_around(window, cx);
        cx.notify();
    }

    pub(super) fn not_arrived(&mut self, before: Option<Small>, why: &anyhow::Error, window: &mut Window, cx: &mut Context<Self>) {
        log::warn!("the video does not come to the small window: {why:#}");
        if let Some(small) = std::mem::replace(&mut self.small, before) {
            close(small.window, cx);
        }
        self.stays(cx);
        self.tell_around(window, cx);
        cx.notify();
    }

    /// Back to the window of the pages. `by_hand`: it comes to the front.
    pub(super) fn grow(&mut self, by_hand: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(small) = &mut self.small else { return };
        if by_hand || window.visibility() == WindowVisibility::Hidden {
            window.activate_window();
        }
        if !std::mem::replace(&mut small.there, false) {
            return;
        }
        self.keep_place(cx);
        let went = self.video.as_ref().map(|video| {
            let (spot, went) = video.go(None, window, cx)?;
            // It may be long until this window is drawn.
            spot.assume(window);
            anyhow::Ok((spot, went))
        });
        match went {
            Some(Ok((spot, went))) => {
                self.spot = Some(spot);
                self._moves = cx.spawn_in(window, async move |this, cx| {
                    let went = went.await;
                    _ = this.update_in(cx, |this, window, cx| {
                        // (The small window takes along what it was drawn on. Without a video it is
                        // known already.)
                        if let Err(e) = went && this.video.is_some() {
                            this.picture_failed(&format!("{e:#}"), window, cx);
                        }
                        this.close_small(cx);
                    });
                });
            }
            Some(Err(e)) => {
                self.picture_failed(&format!("{e:#}"), window, cx);
                self.close_small(cx);
            }
            None => self.close_small(cx),
        }
        let focus = self.controls.focus_handle(cx);
        window.focus(&focus, cx);
        // It may have been changed in the settings meanwhile.
        self.dress(cx);
        self.controls.update(cx, |c, cx| c.activity(cx));
        self.show(cx);
        self.tell_around(window, cx);
        cx.notify();
    }

    pub(super) fn close_small(&mut self, cx: &mut Context<Self>) {
        if let Some(small) = self.small.take() {
            if small.there {
                self.keep_place_of(&small, cx);
            }
            small.view.update(cx, |m, cx| m.carry(None, cx));
            close(small.window, cx);
        }
    }

    /// The desktop took it away.
    fn lost(&mut self, id: WindowId, window: &mut Window, cx: &mut Context<Self>) {
        if self.small.as_ref().is_some_and(|s| s.window.window_id() == id) {
            self.grow(false, window, cx);
        }
    }

    // ------------------------------------------------------------------ while it is open

    fn does(&mut self, does: &Does, window: &mut Window, cx: &mut Context<Self>) {
        self.player.touched();
        match does {
            Does::Ask(ask) => self.asked(ask, window, cx),
            Does::Press(key, held) => self.player.press(*key, *held),
            Does::Notch(up) => self.notch(*up),
            // (It has no room for the menu.)
            Does::RightClick => {
                if self.app.player_right_click() == PlayerRightClick::PlayPause {
                    self.player.play_pause(true);
                }
            }
            Does::Full => self.grow(true, window, cx),
            Does::Stop => {
                if let Some(question) = &self.state.question {
                    self.player.answer(question.id, false);
                }
                self.asked(&Ask::Stop, window, cx);
            }
            // (The large window knows whether something has to be asked first.)
            Does::Quit => window.dispatch_action(Box::new(Quit), cx),
            Does::Moved(_) => self.keep_place(cx),
            Does::Away(at, r) => self.carry_on(*at, *r, window, cx),
            // The settings may be open beside it.
            Does::Stirred => self.keep_controls(cx),
        }
    }

    /// It was let go over another display: it goes on in a window there.
    fn carry_on(&mut self, at: (f32, f32), r: Rect, window: &mut Window, cx: &mut Context<Self>) {
        let Some(small) = self.small.as_ref().filter(|s| s.there) else { return };
        let Some(from) = small.display.as_ref().map(|d| d.visible_bounds().origin) else { return self.keep_place(cx) };
        let at = from + point(px(at.0), px(at.1));
        let here = small.display.as_ref().map(|d| d.id());
        let Some(to) = cx.displays().into_iter().find(|d| Some(d.id()) != here && d.bounds().contains(&at)) else {
            return self.keep_place(cx);
        };
        let away = from - to.visible_bounds().origin;
        let saved = Saved { x: r.x + f32::from(away.x), y: r.y + f32::from(away.y), w: r.w, display: name_of(&to) };
        let new = New {
            osd: shown::osd(&self.state, &self.position, &self.here),
            style: self.style,
            by: self.state.shape.unwrap_or(16. / 9.) as f32,
            display: Some(to),
            saved: Some((saved, true)),
            repeats: self.repeats.clone(),
        };
        self.open_new(new, window, cx);
    }

    fn keep_place(&self, cx: &mut App) {
        if let Some(small) = &self.small {
            self.keep_place_of(small, cx);
        }
    }

    fn keep_place_of(&self, small: &Small, cx: &mut App) {
        let Some(r) = small.view.read(cx).place() else { return };
        let display = small.display.as_ref().map(name_of).unwrap_or_default();
        let mut saved = Saved { x: r.x, y: r.y, w: r.w, display };
        if small.view.read(cx).stay() == Stay::Window {
            // The view fills it: only the window knows where that is, and under Wayland not even that.
            if cx.compositor_name() == "Wayland" {
                let before = Saved::read(&self.settings.get(SECTION_STATE, PLACE));
                (saved.x, saved.y, saved.display) = before.map(|s| (s.x, s.y, s.display)).unwrap_or_default();
            } else {
                let free = small.display.as_ref().map_or(Point::default(), |d| d.visible_bounds().origin);
                let Ok(at) = small.window.update(cx, |_, window, _| window.bounds().origin - free) else { return };
                (saved.x, saved.y) = (f32::from(at.x), f32::from(at.y));
            }
        }
        self.settings.set(SECTION_STATE, PLACE, saved.write());
    }

    /// What it shows follows the engine. A question that is more than "Still watching?" needs the
    /// large player.
    pub(super) fn follow_small(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let asks = self.state.question.as_ref().is_some_and(|q| q.asks != Asks::StillWatching);
        if asks && self.small.is_some() {
            return self.grow(false, window, cx);
        }
        if let (Some(small), Some(shape)) = (&self.small, self.state.shape) {
            small.view.update(cx, |m, cx| m.shape(shape as f32, cx));
        }
    }

    /// Says it there. False: the video is in the large player.
    pub(super) fn say_small(&self, text: &str, cx: &mut Context<Self>) -> bool {
        self.note_small(text.to_owned().into(), SAID, cx)
    }

    pub(super) fn level_small(&mut self, level: &Level, cx: &mut Context<Self>) -> bool {
        let Some(small) = self.small.as_mut().filter(|s| s.there) else { return false };
        // (The brightness is no news there.)
        if !level.icon.starts_with("volume") {
            return true;
        }
        // Muted just now reads as nothing; a level changed while muted is shown as it is.
        let muted = std::mem::replace(&mut small.muted, level.dimmed);
        let percent = if level.dimmed && !muted { 0. } else { level.percent.round() };
        self.note_small(format!("{} {percent} %", tr("PlayerVolume")).into(), VOLUME, cx)
    }

    fn note_small(&self, text: SharedString, lasts: Duration, cx: &mut Context<Self>) -> bool {
        let Some(small) = self.small.as_ref().filter(|s| s.there) else { return false };
        small.view.update(cx, |m, cx| m.note(text, lasts, cx));
        true
    }
}

/// Not from within what it does itself.
pub(super) fn close(window: AnyWindowHandle, cx: &mut App) {
    cx.defer(move |cx| _ = window.update(cx, |_, window, _| window.remove_window()));
}
