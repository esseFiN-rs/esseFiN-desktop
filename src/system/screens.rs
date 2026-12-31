//! The screen shows as many pictures a second as the film has, while it fills the screen. X11 lets
//! programs ask for that, with `xrandr`; Wayland does not.

use std::cell::RefCell;
use std::process::Command;
use std::sync::{Arc, Mutex, PoisonError};

use essefin_engine::video::player::Display;

/// Where the middle of the window is, as the window tells it.
#[derive(Clone, Default)]
pub struct Place(Arc<Mutex<(i32, i32)>>);

impl Place {
    pub fn set(&self, x: i32, y: i32) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = (x, y);
    }

    fn get(&self) -> (i32, i32) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Mode {
    width: u32,
    height: u32,
    rate: f64,
    interlaced: bool,
}

#[derive(Debug, PartialEq)]
struct Screen {
    name: String,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    modes: Vec<Mode>,
    /// Its place among those.
    now: Option<usize>,
}

/// Runs `xrandr` with these; what it said, if it did it.
type Ask = dyn Fn(&[&str]) -> anyhow::Result<String> + Send;

pub struct Screens {
    ask: Box<Ask>,
    at: Place,
    /// The screen that was changed, and how it was.
    before: RefCell<Option<(String, Mode)>>,
}

impl Screens {
    /// None where there is no such program.
    pub fn of_x11(at: Place) -> Option<Self> {
        let path = std::env::var_os("PATH")?;
        let program = std::env::split_paths(&path).map(|folder| folder.join("xrandr")).find(|file| file.is_file())?;
        let ask = move |what: &[&str]| {
            let out = Command::new(&program).args(what).output()?;
            anyhow::ensure!(out.status.success(), "{}: {}", out.status, String::from_utf8_lossy(&out.stderr).trim());
            Ok(String::from_utf8_lossy(&out.stdout).into_owned())
        };
        Some(Self::with(at, ask))
    }

    fn with(at: Place, ask: impl Fn(&[&str]) -> anyhow::Result<String> + Send + 'static) -> Self {
        Self { ask: Box::new(ask), at, before: RefCell::default() }
    }

    /// The one the window is on.
    fn screen(&self) -> Option<Screen> {
        // (Without `--current` it asks the hardware, which can take a second.)
        let said = (self.ask)(&["--query", "--current"]).inspect_err(|e| log::warn!("the screens: {e:#}")).ok()?;
        let (x, y) = self.at.get();
        let mut all = read(&said);
        let here = all.iter().position(|s| x >= s.x && y >= s.y && x < s.x + s.width && y < s.y + s.height);
        (!all.is_empty()).then(|| all.swap_remove(here.unwrap_or(0)))
    }

    fn set(&self, screen: &str, mode: &Mode) -> bool {
        let Mode { width, height, rate, interlaced } = mode;
        let size = format!("{width}x{height}{}", if *interlaced { "i" } else { "" });
        let done = (self.ask)(&["--output", screen, "--mode", &size, "--rate", &format!("{rate:.2}")]);
        match &done {
            Ok(_) => log::info!("the screen shows {size} at {rate:.2} Hz"),
            Err(e) => log::warn!("the screen does not go to {size} at {rate:.2} Hz: {e:#}"),
        }
        done.is_ok()
    }
}

impl Display for Screens {
    fn rate(&self) -> Option<f64> {
        let screen = self.screen()?;
        Some(screen.modes[screen.now?].rate)
    }

    fn switch_for(&self, fps: f64, avoid_low: bool) -> bool {
        let Some(screen) = self.screen() else { return false };
        let Some(now) = screen.now else { return false };
        let Some(best) = best(&screen.modes, now, fps, avoid_low).filter(|best| *best != now) else { return false };
        let done = self.set(&screen.name, &screen.modes[best]);
        if done {
            // (The next film changes it again: back is to how it was at first.)
            self.before.borrow_mut().get_or_insert((screen.name, screen.modes[now]));
        }
        done
    }

    fn restore(&self) -> bool {
        let before = self.before.take();
        before.is_some_and(|(screen, mode)| self.set(&screen, &mode))
    }
}

/// The screens that show something, as `xrandr --query` lists them.
fn read(said: &str) -> Vec<Screen> {
    let mut all: Vec<Screen> = Vec::new();
    // Whether the lines with modes are those of the last one.
    let mut shows = false;
    for line in said.lines() {
        let mut words = line.split_whitespace();
        if !line.starts_with([' ', '\t']) {
            let screen = connected(&mut words);
            shows = screen.is_some();
            all.extend(screen);
            continue;
        }
        let Some(screen) = all.last_mut().filter(|_| shows) else { continue };
        let Some(size) = words.next() else { continue };
        let interlaced = size.ends_with('i');
        let Some((width, height)) = size.trim_end_matches('i').split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))) else { continue };
        for word in words {
            let Ok(rate) = word.trim_end_matches(['*', '+']).parse() else { continue };
            if word.contains('*') {
                screen.now = Some(screen.modes.len());
            }
            screen.modes.push(Mode { width, height, rate, interlaced });
        }
    }
    all
}

/// "HDMI-1 connected primary 1920x1080+0+0 …". One that is off has no place.
fn connected<'a>(words: &mut impl Iterator<Item = &'a str>) -> Option<Screen> {
    let (name, state) = (words.next()?, words.next()?);
    let (width, height, x, y) = words.find_map(|word| {
        let (size, place) = word.split_once('+')?;
        let ((width, height), (x, y)) = (size.split_once('x')?, place.split_once('+')?);
        Some((width.parse().ok()?, height.parse().ok()?, x.parse().ok()?, y.parse().ok()?))
    })?;
    (state == "connected").then(|| Screen { name: name.to_owned(), x, y, width, height, modes: Vec::new(), now: None })
}

/// The mode for a film of `fps` pictures a second, of those as large as the one now.
fn best(modes: &[Mode], now: usize, fps: f64, avoid_low: bool) -> Option<usize> {
    let mut best: Option<(i32, usize)> = None;
    for (n, mode) in modes.iter().enumerate() {
        let low = |rate: f64| (mode.rate - rate).abs() <= 0.5;
        if (mode.width, mode.height) != (modes[now].width, modes[now].height) || (avoid_low && (low(25.) || low(30.))) {
            continue;
        }
        let fits = if (mode.rate - fps).abs() <= 0.01 {
            200
        } else if is_multiple(mode.rate, fps, true) {
            75
        } else if (mode.rate - fps).abs() <= 0.5 {
            50
        } else if is_multiple(mode.rate, fps, false) {
            25
        } else {
            0
        };
        let points = fits + if mode.interlaced { 0 } else { 10 } + if n == now { 5 } else { 0 };
        if points > 0 && best.is_none_or(|(most, _)| points > most) {
            best = Some((points, n));
        }
    }
    best.map(|(_, n)| n)
}

/// Each picture is shown equally often. `exact`: as good as never one too many.
fn is_multiple(rate: f64, fps: f64, exact: bool) -> bool {
    let times = (rate.round() / fps.round()).round();
    times >= 1. && (rate - fps * times).abs() <= if exact { 0.01 * times } else { 1. }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAID: &str = "\
Screen 0: minimum 8 x 8, current 3840 x 1080, maximum 32767 x 32767
HDMI-1 connected primary 1920x1080+0+0 (normal left inverted right x axis y axis) 527mm x 296mm
\x20  1920x1080     60.00*+  59.94    50.00    23.98  \n\x20  1920x1080i    60.00    50.00  \n\x20  1280x720      60.00  
DP-1 disconnected (normal left inverted right x axis y axis)
DP-3 connected (normal left inverted right x axis y axis)
\x20  1024x768      60.00 +
DP-2 connected 1920x1080+1920+0 (normal) 0mm x 0mm
\x20  1920x1080     60.00 +  24.00*
";

    fn mode(width: u32, height: u32, rate: f64) -> Mode {
        Mode { width, height, rate, interlaced: false }
    }

    #[test]
    fn screens_are_read_as_xrandr_lists_them() {
        let all = read(SAID);
        assert_eq!(all.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["HDMI-1", "DP-2"], "those that show something");
        assert_eq!((all[0].modes.len(), all[0].now), (7, Some(0)));
        assert_eq!(all[0].modes[4], Mode { width: 1920, height: 1080, rate: 60., interlaced: true });
        assert_eq!((all[1].x, all[1].width, all[1].now), (1920, 1920, Some(1)));
        assert_eq!(best(&all[0].modes, 0, 23.976, true), Some(3));
    }

    #[test]
    fn the_same_rate_is_better_than_a_multiple() {
        let modes = [mode(3840, 2160, 60.), mode(3840, 2160, 23.976), mode(3840, 2160, 50.), mode(1920, 1080, 23.976)];
        assert_eq!(best(&modes, 0, 23.976, true), Some(1), "never another size");
        assert_eq!(best(&modes, 0, 25., true), Some(2));
        assert_eq!(best(&modes, 0, 29.97, true), Some(0));
    }

    #[test]
    fn low_rates_can_be_avoided() {
        let modes = [mode(1920, 1080, 60.), mode(1920, 1080, 25.), mode(1920, 1080, 50.)];
        assert_eq!(best(&modes, 0, 25., true), Some(2));
        assert_eq!(best(&modes, 0, 25., false), Some(1));
    }

    /// As `xrandr` keeps it: what was asked for, and the list with the star where it belongs.
    fn desk(refuses: bool) -> (Screens, Place, Arc<Mutex<Vec<String>>>) {
        let (at, asked) = (Place::default(), Arc::new(Mutex::new(Vec::new())));
        let seen = asked.clone();
        let screens = Screens::with(at.clone(), move |what| {
            if what[0] != "--query" {
                anyhow::ensure!(!refuses, "no");
                seen.lock().unwrap().push(what.join(" "));
            }
            let said = match seen.lock().unwrap().last() {
                Some(last) if last.starts_with("--output HDMI-1") => {
                    let rate = last.rsplit(' ').next().unwrap().to_owned();
                    SAID.replacen("60.00*+", "60.00 +", 1).replacen(&rate, &format!("{rate}*"), 1)
                }
                _ => SAID.to_owned(),
            };
            Ok(said)
        });
        (screens, at, asked)
    }

    #[test]
    fn the_screen_of_the_window_follows_the_film_and_goes_back() {
        let (screens, at, asked) = desk(false);
        let asked = || std::mem::take(&mut *asked.lock().unwrap());
        at.set(960, 540);
        assert_eq!(screens.rate(), Some(60.));
        assert!(!screens.switch_for(60., true), "it is so already");
        assert!(screens.switch_for(23.976, true));
        assert_eq!(screens.rate(), Some(23.98));
        assert!(screens.switch_for(25., true));
        assert!(screens.restore());
        assert_eq!(asked(), ["--output HDMI-1 --mode 1920x1080 --rate 23.98", "--output HDMI-1 --mode 1920x1080 --rate 50.00", "--output HDMI-1 --mode 1920x1080 --rate 60.00"]);
        assert!(!screens.restore(), "once is enough");

        at.set(2000, 10);
        assert_eq!(screens.rate(), Some(24.));
        assert!(screens.switch_for(60., true));
        assert_eq!(asked(), ["--output DP-2 --mode 1920x1080 --rate 60.00"]);
    }

    #[test]
    fn a_screen_that_does_not_follow_is_not_brought_back() {
        let (screens, _, _) = desk(true);
        assert!(!screens.switch_for(23.976, true));
        assert!(!screens.restore());
    }
}
