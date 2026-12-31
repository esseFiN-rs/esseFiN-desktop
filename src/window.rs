//! The program's window: it opens where it stood last time, and fills the screen when the settings
//! say so (PLY-451, DESK-059, DESK-071 to 074, DESK-076).

use std::time::Duration;

use essefin_engine::settings::desktop::{DesktopSettings, SECTION_STATE};
use futures_channel::mpsc;
use gpui_kit::*;
use serde_json::{Map, Value, json};

/// Where its place is kept, for each arrangement of displays.
const PLACE: &str = "window";
/// While it is being moved nothing is written.
const RESTS: Duration = Duration::from_secs(1);
pub const LEAST: Size<Pixels> = size(px(960.), px(600.));

/// How large it is when it was never there.
const USUAL: Size<Pixels> = size(px(1200.), px(800.));

const WHOLE: (&str, &str) = ("main", "fullscreen");
/// It is never anything else than full screen.
const ALWAYS: (&str, &str) = ("main", "forceAlwaysFS");

/// Whether programs may say and know where their windows are.
fn placed(cx: &App) -> bool {
    !cfg!(any(target_os = "linux", target_os = "freebsd")) || cx.compositor_name() == "X11"
}

fn displays(cx: &App) -> Vec<Bounds<Pixels>> {
    let mut all = cx.displays();
    let first = cx.primary_display().map(|d| d.id());
    all.sort_by_key(|d| Some(d.id()) != first);
    all.iter().map(|d| d.bounds()).collect()
}

fn arrangement(displays: &[Bounds<Pixels>]) -> String {
    match displays {
        [one] => format!("{}x{}", f32::from(one.size.width), f32::from(one.size.height)),
        more => format!("{} displays", more.len()),
    }
}

pub fn opens(settings: &DesktopSettings, cx: &App) -> WindowBounds {
    opens_on(settings, placed(cx), &displays(cx))
}

fn opens_on(settings: &DesktopSettings, placed: bool, displays: &[Bounds<Pixels>]) -> WindowBounds {
    // (Asked for alone it is missed aloud at the first start.)
    let kept = &settings.all_values(SECTION_STATE)[PLACE][arrangement(displays)];
    let number = |key: &str| kept[key].as_f64().map(|v| px(v as f32));
    let was = number("width").zip(number("height")).map(|(w, h)| size(w, h).max(&LEAST));
    let at = number("x").zip(number("y")).filter(|_| placed).map(|(x, y)| point(x, y));
    let there = was.zip(at).map(|(size, at)| Bounds::new(at, size));
    let bounds = match there {
        Some(there) if displays.iter().any(|d| d.intersects(&there)) => there,
        _ => {
            // (Where it stood is gone: it begins anew.)
            let size = was.filter(|_| there.is_none()).unwrap_or(USUAL);
            displays.first().map_or(Bounds::new(Point::default(), size), |d| Bounds::centered_at(d.center(), size))
        }
    };
    if settings.get_bool(WHOLE.0, WHOLE.1) || settings.get_bool(ALWAYS.0, ALWAYS.1) {
        WindowBounds::Fullscreen(bounds)
    } else if kept["maximized"] == true {
        WindowBounds::Maximized(bounds)
    } else {
        WindowBounds::Windowed(bounds)
    }
}

fn keep(settings: &DesktopSettings, now: WindowBounds, placed: bool, displays: &[Bounds<Pixels>]) {
    let mut all = match settings.all_values(SECTION_STATE)[PLACE].take() {
        Value::Object(all) => all,
        _ => Map::new(),
    };
    let before = all.get(&arrangement(displays)).cloned();
    let kept = match now {
        WindowBounds::Fullscreen(_) => return,
        // What it goes back to stays.
        WindowBounds::Maximized(_) => {
            let mut kept = before.clone().filter(Value::is_object).unwrap_or_else(|| json!({}));
            kept["maximized"] = json!(true);
            kept
        }
        WindowBounds::Windowed(b) => {
            let whole = |v: Pixels| f32::from(v).round() as i64;
            let mut kept = json!({ "width": whole(b.size.width), "height": whole(b.size.height) });
            if placed {
                (kept["x"], kept["y"]) = (json!(whole(b.origin.x)), json!(whole(b.origin.y)));
            }
            kept
        }
    };
    if before.as_ref() != Some(&kept) {
        all.insert(arrangement(displays), kept);
        settings.set(SECTION_STATE, PLACE, Value::Object(all));
    }
}

/// Full screen as the user wants it for the program, and not only for a film.
pub struct Stand {
    settings: DesktopSettings,
    /// What the setting said when it was last looked at.
    whole: bool,
    /// Whether it was full screen, for one that always is.
    was: bool,
    /// How large it is when it is neither that nor maximized. Not every desktop knows, least of all
    /// of one that began in full screen.
    back: Size<Pixels>,
    unsaved: Option<WindowBounds>,
    _save: Task<()>,
    _wishes: Task<()>,
    _seen: [Subscription; 3],
}

impl Stand {
    pub fn new(settings: DesktopSettings, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // (It is told in the middle of a change, on any thread.)
        let (tell, mut told) = mpsc::unbounded();
        settings.on_change(move |section, key, _| {
            if (section, key) == WHOLE {
                _ = tell.unbounded_send(());
            }
        });
        let _wishes = cx.spawn_in(window, async move |this, cx| {
            while told.recv().await.is_ok() {
                if this.update_in(cx, |this, window, _| this.wished(window)).is_err() {
                    break;
                }
            }
        });
        let _seen = [
            cx.observe_window_bounds(window, Self::moved),
            cx.on_release(|this, cx| this.save(cx)),
            cx.on_app_quit(|this, cx| {
                this.save(cx);
                async {}
            }),
        ];
        let back = opens(&settings, cx).get_bounds().size;
        Self { whole: settings.get_bool(WHOLE.0, WHOLE.1), settings, was: false, back, unsaved: None, _save: Task::ready(()), _wishes, _seen }
    }

    /// With the key, on any page.
    pub fn toggle(&mut self, window: &mut Window) {
        if always(&self.settings) && window.is_fullscreen() {
            return;
        }
        self.whole = !window.is_fullscreen();
        window.toggle_fullscreen();
        // Not for the next start: that is what the setting is for.
        self.settings.set_no_save(WHOLE.0, WHOLE.1, Value::Bool(self.whole));
    }

    fn wished(&mut self, window: &mut Window) {
        let whole = self.settings.get_bool(WHOLE.0, WHOLE.1);
        if std::mem::replace(&mut self.whole, whole) != whole && window.is_fullscreen() != whole && !always(&self.settings) {
            window.toggle_fullscreen();
        }
    }

    fn moved(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // (Not before it was: that comes a moment after the window.)
        let left = std::mem::replace(&mut self.was, window.is_fullscreen()) && !self.was;
        if left && always(&self.settings) {
            window.toggle_fullscreen();
        }
        let now = window.inner_window_bounds();
        if matches!(now, WindowBounds::Windowed(_)) && !window.is_fullscreen() {
            if left {
                return window.resize(self.back);
            }
            if self.whole {
                // It is on its way there.
                return;
            }
            self.back = window.bounds().size;
        }
        self.unsaved = Some(now);
        self._save = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(RESTS).await;
            _ = this.update(cx, |this, cx| this.save(cx));
        });
    }

    fn save(&mut self, cx: &App) {
        if let Some(now) = self.unsaved.take() {
            keep(&self.settings, now, placed(cx), &displays(cx));
        }
    }
}

pub fn always(settings: &DesktopSettings) -> bool {
    settings.get_bool(ALWAYS.0, ALWAYS.1)
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use super::*;
    use crate::trial::{self, Trial};

    fn at(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
    }

    #[test]
    fn it_opens_where_it_stood_on_these_displays() {
        let settings = DesktopSettings::in_memory();
        let (one, two) = (vec![at(0., 0., 1920., 1080.)], vec![at(0., 0., 1920., 1080.), at(1920., 0., 2560., 1440.)]);
        let opens = |displays: &Vec<_>| opens_on(&settings, true, displays);
        let middle = WindowBounds::Windowed(at(360., 140., 1200., 800.));
        assert_eq!(opens(&one), middle);
        let there = WindowBounds::Windowed(at(100., 50., 1000., 700.));
        keep(&settings, there, true, &one);
        assert_eq!((opens(&one), opens(&two)), (there, middle));
        let right = WindowBounds::Windowed(at(2000., 50., 1500., 900.));
        keep(&settings, right, true, &two);
        assert_eq!((opens(&one), opens(&two)), (there, right));
        // That display is on the other side now.
        assert_eq!(opens(&vec![at(0., 0., 1920., 1080.), at(-2560., 0., 2560., 1440.)]), middle);
    }

    /// Wayland tells no program where its window is.
    #[test]
    fn without_a_place_it_keeps_its_size() {
        let (settings, one) = (DesktopSettings::in_memory(), [at(0., 0., 1920., 1080.)]);
        keep(&settings, WindowBounds::Windowed(at(0., 0., 1000., 700.)), false, &one);
        assert_eq!(opens_on(&settings, false, &one), WindowBounds::Windowed(at(460., 190., 1000., 700.)));
        // Also when the same computer has them later.
        assert_eq!(opens_on(&settings, true, &one), WindowBounds::Windowed(at(460., 190., 1000., 700.)));
        // Smaller than it can be.
        keep(&settings, WindowBounds::Windowed(at(0., 0., 100., 100.)), false, &one);
        assert_eq!(opens_on(&settings, false, &one).get_bounds().size, LEAST);
    }

    #[test]
    fn a_large_window_goes_back_to_what_it_was() {
        let (settings, one) = (DesktopSettings::in_memory(), [at(0., 0., 1920., 1080.)]);
        let there = at(100., 50., 1000., 700.);
        keep(&settings, WindowBounds::Windowed(there), true, &one);
        keep(&settings, WindowBounds::Maximized(at(0., 0., 1920., 1080.)), true, &one);
        assert_eq!(opens_on(&settings, true, &one), WindowBounds::Maximized(there));
        // Full screen is a setting, and no place.
        keep(&settings, WindowBounds::Fullscreen(at(0., 0., 1920., 1080.)), true, &one);
        assert_eq!(opens_on(&settings, true, &one), WindowBounds::Maximized(there));
        settings.set("main", "fullscreen", json!(true));
        assert_eq!(opens_on(&settings, true, &one), WindowBounds::Fullscreen(there));
        settings.set("main", "fullscreen", json!(false));
        settings.set("main", "forceAlwaysFS", json!(true));
        assert_eq!(opens_on(&settings, true, &one), WindowBounds::Fullscreen(there));
    }

    fn stand<'a>(settings: &DesktopSettings, cx: &'a mut TestAppContext) -> Trial<'a, Holder> {
        let settings = settings.clone();
        trial::page(cx, move |window, cx| Holder(cx.new(|cx| Stand::new(settings, window, cx))))
    }

    struct Holder(Entity<Stand>);
    impl Render for Holder {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    fn whole(t: &mut Trial<Holder>) -> bool {
        t.cx.run_until_parked();
        t.cx.update(|window, _| window.is_fullscreen())
    }

    fn key(t: &mut Trial<Holder>) {
        let stand = t.page.read_with(t.cx, |h, _| h.0.clone());
        t.cx.update(|window, cx| stand.update(cx, |s, _| s.toggle(window)));
    }

    #[gpui_kit::test]
    fn the_key_and_the_setting_agree(cx: &mut TestAppContext) {
        let settings = DesktopSettings::in_memory();
        let mut t = stand(&settings, cx);
        let says = || settings.get_bool("main", "fullscreen");
        key(&mut t);
        assert_eq!((whole(&mut t), says()), (true, true));
        key(&mut t);
        assert_eq!((whole(&mut t), says()), (false, false));
        // On the settings page.
        settings.set("main", "fullscreen", json!(true));
        assert!(whole(&mut t));
        settings.set("main", "fullscreen", json!(false));
        assert!(!whole(&mut t));
        // A film has filled it already.
        t.cx.update(|window, _| window.toggle_fullscreen());
        settings.set("main", "fullscreen", json!(true));
        assert!(whole(&mut t));
    }

    /// The desktop does not know how large it was, when it was never anything else.
    #[gpui_kit::test]
    fn one_that_began_in_full_screen_gets_its_size(cx: &mut TestAppContext) {
        let settings = DesktopSettings::in_memory();
        keep(&settings, WindowBounds::Windowed(at(0., 0., 1000., 700.)), false, &[at(0., 0., 1920., 1080.)]);
        settings.set("main", "fullscreen", json!(true));
        let mut t = stand(&settings, cx);
        t.cx.update(|window, _| window.toggle_fullscreen());
        t.cx.simulate_resize(size(px(1920.), px(1080.)));
        assert!(whole(&mut t));
        let large = |t: &mut Trial<Holder>| t.cx.update(|window, _| window.bounds().size);
        assert_eq!(large(&mut t), size(px(1920.), px(1080.)));
        key(&mut t);
        assert_eq!((whole(&mut t), large(&mut t)), (false, size(px(1000.), px(700.))));
        // And later that which it had then.
        t.cx.simulate_resize(size(px(1500.), px(900.)));
        key(&mut t);
        t.cx.simulate_resize(size(px(1920.), px(1080.)));
        key(&mut t);
        assert_eq!((whole(&mut t), large(&mut t)), (false, size(px(1500.), px(900.))));
    }

    #[gpui_kit::test]
    fn one_that_is_always_full_screen_stays_so(cx: &mut TestAppContext) {
        let settings = DesktopSettings::in_memory();
        settings.set("main", "forceAlwaysFS", json!(true));
        let mut t = stand(&settings, cx);
        key(&mut t);
        assert!(whole(&mut t));
        key(&mut t);
        assert!(whole(&mut t));
        // The desktop takes it back.
        t.cx.update(|window, _| window.toggle_fullscreen());
        assert!(whole(&mut t));
    }

    #[gpui_kit::test]
    fn its_size_is_kept_when_it_rests(cx: &mut TestAppContext) {
        let settings = DesktopSettings::in_memory();
        let t = stand(&settings, cx);
        let kept = || settings.get("state", "window")["1920x1080"]["width"].as_i64();
        t.cx.executor().advance_clock(RESTS);
        t.cx.simulate_resize(size(px(1111.), px(700.)));
        t.cx.run_until_parked();
        assert_ne!(kept(), Some(1111));
        t.cx.executor().advance_clock(RESTS);
        t.cx.run_until_parked();
        assert_eq!(kept(), Some(1111));
        // Closed before that.
        t.cx.simulate_resize(size(px(1222.), px(700.)));
        t.cx.update(|window, _| window.remove_window());
        drop(t);
        cx.update(|_| ());
        assert_eq!(kept(), Some(1222));
    }
}
