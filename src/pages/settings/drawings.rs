//! Small drawings: where the tabs can be, how Home can be laid out, and the window as it will look.

use essefin_engine::settings::home_screen::{HomeLayout, Shape, TabPlace};
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{Icon, Sizable as _};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::look::material::{DISPLAY_FONT, Palette};
use crate::look::pictures::{Source, picture};
use crate::pages::home::sight::{Seen, Sight};
use crate::pages::home::stand::{Stand, stand};

/// How large the drawing of a choice is.
pub const SMALL: Size<f32> = Size { width: 92., height: 58. };
/// The window as it will look, before it is made to fit.
pub const WINDOW: Size<f32> = Size { width: 460., height: 300. };

#[derive(Clone, Copy, Debug, PartialEq)]
enum Tone {
    /// What is chosen, or catches the eye.
    Bright,
    Plain,
    Dark,
    /// On something bright.
    On,
}

type Mark = (f32, f32, f32, f32, Tone);

fn colour(tone: Tone, p: Palette) -> Hsla {
    match tone {
        Tone::Bright => p.primary,
        Tone::Plain => p.on_surface_variant,
        Tone::Dark => p.surface_container_high,
        Tone::On => p.on_primary,
    }
}

fn marked(ground: Hsla, marks: Vec<Mark>, p: Palette) -> Div {
    let mark = |(x, y, w, h, tone): Mark| div().absolute().left(px(x)).top(px(y)).w(px(w)).h(px(h)).rounded(px((h / 2.).min(2.5))).bg(colour(tone, p));
    div().relative().flex_none().w(px(SMALL.width)).h(px(SMALL.height)).rounded(px(7.)).overflow_hidden().bg(ground).children(marks.into_iter().map(mark))
}

/// Five or six things beside each other, of which the first is lighter.
fn line(x: f32, y: f32, step: f32, many: usize) -> impl Iterator<Item = Mark> {
    (0..many).map(move |n| (x + n as f32 * step, y, step - 2., 9., if n == 0 { Tone::Plain } else { Tone::Dark }))
}

/// Tabs of this size, the first one open.
fn tabs(places: &[(f32, f32)], size: (f32, f32)) -> impl Iterator<Item = Mark> {
    places.iter().enumerate().map(move |(n, (x, y))| (*x, *y, size.0, size.1, if n == 0 { Tone::Bright } else { Tone::Plain }))
}

/// A window with its tabs there.
pub fn place(of: TabPlace, p: Palette) -> Div {
    use Tone::*;
    let down = |x: f32, ys: &[f32]| ys.iter().map(|y| (x, *y)).collect::<Vec<_>>();
    // The panel, what is on it from side to side, and the tabs.
    let (panel, mut marks) = match of {
        TabPlace::Rail | TabPlace::Groups => ((13., 8., 76., 47.), vec![(17., 12., 68., 14., Dark), (17., 43., 68., 8., Dark)]),
        TabPlace::Slim => ((8., 8., 81., 47.), vec![(12., 12., 73., 14., Dark), (12., 43., 73., 8., Dark)]),
        TabPlace::WideList => ((27., 8., 62., 47.), vec![(31., 12., 54., 14., Dark), (31., 43., 54., 8., Dark)]),
        TabPlace::Top => ((3., 10., 86., 45.), vec![(7., 14., 78., 14., Dark), (7., 45., 78., 6., Dark)]),
        TabPlace::Title => ((3., 8., 86., 47.), vec![(7., 22., 78., 13., Dark), (7., 39., 78., 12., Dark)]),
        TabPlace::Dock => ((3., 8., 86., 47.), vec![(7., 12., 78., 14., Dark), (7., 43., 78., 8., Dark)]),
    };
    match of {
        TabPlace::Rail | TabPlace::Groups => marks.extend(line(17., 30., 13., 5)),
        TabPlace::Slim => marks.extend(line(12., 30., 13., 5)),
        TabPlace::WideList => marks.extend(line(31., 30., 13., 4)),
        TabPlace::Top => marks.extend(line(7., 32., 13., 6)),
        TabPlace::Dock => marks.extend(line(7., 30., 13., 6)),
        TabPlace::Title => {}
    }
    match of {
        TabPlace::Rail => marks.extend(tabs(&down(4., &[12., 19., 26., 33., 40.]), (5., 4.))),
        TabPlace::Groups => marks.extend(tabs(&down(4., &[11., 20., 26., 32., 44., 50.]), (5., 4.))),
        TabPlace::Slim => marks.extend(tabs(&down(3., &[12., 18., 24., 30., 36., 42.]), (3., 3.))),
        TabPlace::WideList => {
            marks.push((4., 11., 19., 4.5, Bright));
            marks.extend([18., 25., 32., 39., 46.].map(|y| (4., y, 14., 4.5, Plain)));
        }
        TabPlace::Top => marks.extend(tabs(&[13., 24., 35., 46., 57.].map(|x| (x, 3.5)), (9., 4.))),
        TabPlace::Title => {
            marks.push((7., 12., 16., 6., Bright));
            marks.extend([26., 39., 52., 65.].map(|x| (x, 13.5, 10., 4., Plain)));
        }
        TabPlace::Dock => {}
    }
    let (x, y, w, h) = panel;
    let ground = div().absolute().left(px(x)).top(px(y)).w(px(w)).h(px(h)).rounded(px(5.)).bg(p.surface);
    let window = marked(p.surface_container, Vec::new(), p).child(ground).child(marked(transparent_black(), marks, p).absolute().inset_0());
    // (The bar lies over everything else.)
    window.when(of == TabPlace::Dock, |d| {
        let bar = div().absolute().left(px(25.)).top(px(44.)).w(px(42.)).h(px(9.)).rounded(px(4.5)).bg(p.surface_container);
        let signs = [(29., 46.5, 6., 4., Bright), (36.5, 46.5, 5., 4., Plain), (44., 46.5, 5., 4., Plain), (51.5, 46.5, 5., 4., Plain), (59., 46.5, 5., 4., Plain)];
        d.child(bar).child(marked(transparent_black(), signs.to_vec(), p).absolute().inset_0())
    })
}

/// A page laid out so.
pub fn layout(of: HomeLayout, p: Palette) -> Div {
    use Tone::*;
    let marks: Vec<Mark> = match of {
        HomeLayout::Banner => {
            let four = |y: f32, h: f32, tone: Tone| [6., 26.5, 47., 67.5].map(|x| (x, y, 18., h, tone));
            [(6., 6., 80., 18., Bright)].into_iter().chain(four(29., 10., Plain)).chain(four(44., 9., Dark)).collect()
        }
        HomeLayout::BigPicture => {
            let words = [(0., 0., 92., 40., Bright), (8., 12., 30., 7., On), (8., 23., 13., 5., On)];
            words.into_iter().chain([6., 26.5, 47., 67.5].map(|x| (x, 35., 18., 16., Plain))).collect()
        }
        HomeLayout::TwoColumns => {
            let three = |y: f32, tone: Tone| [6., 24.3, 42.6].map(|x| (x, y, 16.4, 10., tone));
            let list = [11., 20., 29., 38.].map(|y| (66., y, 17., 4., Plain));
            [(6., 6., 53., 16., Bright), (63., 6., 23., 46., Dark)].into_iter().chain(three(27., Plain)).chain(three(42., Dark)).chain(list).collect()
        }
        HomeLayout::Tiles => vec![
            (6., 6., 38., 29., Bright),
            (48., 6., 38., 13., Plain),
            (48., 22., 38., 13., Dark),
            (6., 39., 80., 13., Dark),
        ],
        HomeLayout::Compact => {
            let six = |y: f32, tone: Tone| [6., 19.5, 33., 46.5, 60., 73.5].map(|x| (x, y, 11.5, 11., tone));
            let mut all: Vec<Mark> = six(6., Plain).into_iter().chain(six(22., Dark)).chain(six(38., Plain)).collect();
            all[0].4 = Bright;
            all
        }
    };
    marked(p.surface, marks, p)
}

/// What the small window is drawn from.
pub struct Choices<'a> {
    pub place: TabPlace,
    pub layout: HomeLayout,
    /// How wide Home gets at most, as a part of the window; none: as wide as the window.
    pub width: Option<f32>,
    /// The tabs that are shown: their signs and names. `open`: which one is Home.
    pub tabs: &'a [(Lucide, SharedString)],
    pub open: usize,
    pub sight: &'a Sight,
}

/// Draws on a small window of which everything is placed by hand, and leaves out what would lie past
/// the foot of its page.
struct Pen {
    times: f32,
    foot: f32,
    p: Palette,
    all: Vec<AnyElement>,
}

impl Pen {
    fn at(&self, x: f32, y: f32, w: f32, h: f32) -> Div {
        let k = self.times;
        div().absolute().left(px(x * k)).top(px(y * k)).w(px(w * k)).h(px(h * k))
    }

    fn cut(&self, x: f32, y: f32, w: f32, h: f32, right: f32) -> Option<(f32, f32)> {
        let (wide, high) = ((x + w).min(right) - x, (y + h).min(self.foot) - y);
        (wide > 2. && high > 1.).then_some((wide, high))
    }

    fn rect(&mut self, (x, y, w, h): (f32, f32, f32, f32), right: f32, colour: Hsla, round: f32) {
        if let Some((w, h)) = self.cut(x, y, w, h, right) {
            self.all.push(self.at(x, y, w, h).rounded(px(round * self.times)).bg(colour).into_any_element());
        }
    }

    fn picture(&mut self, of: Option<&(Option<Source>, Option<String>)>, (x, y, w, h): (f32, f32, f32, f32), right: f32, round: f32) {
        let Some((w, h)) = self.cut(x, y, w, h, right) else { return };
        let corner = px(round * self.times);
        let drawn = of.map(|(source, blurhash)| div().absolute().inset_0().child(picture(source.clone(), blurhash.clone()).corners(corner)));
        self.all.push(self.at(x, y, w, h).rounded(corner).bg(self.p.surface_container_high).children(drawn).into_any_element());
    }

    fn word(&mut self, text: &SharedString, (x, y): (f32, f32), size: f32, wide: f32, colour: Hsla) {
        if y + size > self.foot {
            return;
        }
        let word = self.at(x, y, wide, size + 4.).text_size(px(size * self.times)).line_height(px((size + 4.) * self.times));
        self.all.push(word.font_family(DISPLAY_FONT).font_weight(FontWeight::MEDIUM).text_color(colour).truncate().child(text.clone()).into_any_element());
    }

    fn sign(&mut self, icon: Lucide, (x, y): (f32, f32), size: f32, colour: Hsla) {
        let k = self.times;
        self.all.push(self.at(x, y, size, size).child(Icon::new(icon).with_size(px(size * k)).text_color(colour)).into_any_element());
    }

    /// One section, and how high it was.
    fn section(&mut self, seen: &Seen, (x, y, w): (f32, f32, f32), small: bool) -> f32 {
        if y + 10. > self.foot {
            return 0.;
        }
        let (p, right) = (self.p, x + w);
        self.word(&seen.name, (x, y - 2.), if small { 8.5 } else { 9.5 }, w, p.on_surface);
        let top = y + if small { 13. } else { 15. };
        // (No more than there are; before any came, as many as there is room for.)
        let there = if seen.pictures.is_empty() { usize::MAX } else { seen.pictures.len() };
        let picture = |n: usize| seen.pictures.get(n);
        match (seen.shape, seen.libraries) {
            (Shape::List, _) => {
                for n in 0..3.min(there) {
                    let (line, shift) = (top + n as f32 * 15., n as f32);
                    self.picture(picture(n), (x, line, if seen.aspect > 1.2 { 21. } else { 12. }, 12.), right, 3.);
                    self.rect((x + 26., line + 2., 52. - shift * 7., 3.), right, p.on_surface, 1.5);
                    self.rect((x + 26., line + 8., 34. + shift * 4., 2.5), right, p.outline_variant, 1.);
                    self.rect((right - 16., line + 5., 14., 2.5), right, p.outline_variant, 1.);
                }
                21. + 3.min(there) as f32 * 15.
            }
            (Shape::Grid, true) => {
                let many = (w / 92.).floor().max(2.);
                let wide = (w - (many - 1.) * 6.) / many;
                for n in 0..(many as usize).min(there) {
                    let left = x + n as f32 * (wide + 6.);
                    self.rect((left, top, wide, 19.), right, p.surface_container_low, 5.);
                    self.picture(picture(n), (left, top, 32., 19.), right, 5.);
                    self.rect((left + 38., top + 8., wide * 0.34, 3.), right, p.on_surface_variant, 1.5);
                }
                44.
            }
            (shape, _) => {
                let k = if small { 0.72 } else { 1. };
                let (wide, high) = match seen.aspect {
                    a if a > 1.2 => (82. * k, 46. * k),
                    a if a > 0.8 => (50. * k, 50. * k),
                    _ => (46. * k, 69. * k),
                };
                let whole = ((w + 7.) / (wide + 7.)).floor().max(1.) as usize;
                let (lines, many) = if shape == Shape::Grid { (2.min(there.div_ceil(whole)), whole) } else { (1, whole + 1) };
                for n in 0..(lines * many).min(there) {
                    self.picture(picture(n), (x + (n % many) as f32 * (wide + 7.), top + (n / many) as f32 * (high + 7.), wide, high), right, 6.);
                }
                18. + lines as f32 * (high + 7.)
            }
        }
    }

    fn banner(&mut self, sight: &Sight, (x, y, w): (f32, f32, f32), low: bool) -> f32 {
        let (p, right) = (self.p, x + w);
        let high = if low { 30. } else { (w * 0.3).min(74.) };
        self.picture(sight.picture.as_ref(), (x, y, w, high), right, 8.);
        self.shade((x, y, w, high), 90., (0.8, 0.1), (0.1, 1.), 8.);
        let words = if low { x + 10. } else { x + high * 0.67 + 8. };
        if !low {
            self.picture(sight.poster.as_ref(), (x + 8., y + 8., (high - 16.) * 0.67, high - 16.), right, 5.);
        }
        let middle = y + high / 2.;
        self.word(&sight.title, (words, if low { middle - 8. } else { middle - 18. }), if low { 11. } else { 15. }, right - words - 8., p.on_surface);
        self.rect(if low { (right - 44., middle - 5.5, 34., 11.) } else { (words, middle + 6., 34., 11.) }, right, p.primary, 6.);
        high + if low { 8. } else { 12. }
    }

    fn shade(&mut self, (x, y, w, h): (f32, f32, f32, f32), angle: f32, (from, at): (f32, f32), (to, until): (f32, f32), round: f32) {
        let Some((w, h)) = self.cut(x, y, w, h, x + w) else { return };
        let ground = linear_gradient(angle, linear_color_stop(self.p.surface.opacity(from), at), linear_color_stop(self.p.surface.opacity(to), until));
        self.all.push(self.at(x, y, w, h).rounded(px(round * self.times)).bg(ground).into_any_element());
    }

    /// The tabs beside the page or over it.
    fn tabs(&mut self, place: TabPlace, tabs: &[(Lucide, SharedString)], here: usize, left: f32) {
        let p = self.p;
        let (open, other) = (p.on_secondary_container, p.on_surface_variant);
        let fg = |n: usize| if n == here { open } else { other };
        // (No more than there is room for, as in the window itself.)
        match place {
            TabPlace::Rail | TabPlace::Groups | TabPlace::Slim => {
                let (middle, slim) = (left / 2., place == TabPlace::Slim);
                let (step, half) = if slim { (18., 8.) } else { (22., 11.) };
                let groups = place == TabPlace::Groups;
                // (There Home is first, and the favorites are at the foot, over the settings.)
                let (mut foot, mut line) = (Vec::new(), Vec::new());
                for (n, tab) in tabs.iter().enumerate() {
                    if groups && tab.0 == Lucide::Heart { foot.push((n, tab)) } else if groups && n == here { line.insert(0, (n, tab)) } else { line.push((n, tab)) }
                }
                for (at, (_, (icon, _))) in foot.iter().enumerate() {
                    self.sign(*icon, (middle - 5., WINDOW.height - 46. - at as f32 * step), 10., other);
                }
                for (at, (n, (icon, _))) in line.into_iter().enumerate().take(if groups { 9 } else if slim { 15 } else { 12 }) {
                    let y = 26. + at as f32 * step + if groups && at > 0 { 7. } else { 0. };
                    if n == here {
                        self.rect((middle - half, y - 3., 2. * half, 16.), left, p.secondary_container, 8.);
                    }
                    self.sign(*icon, (middle - 5., y), 10., fg(n));
                }
                if groups {
                    self.rect((middle - 6., 46., 12., 1.), left, p.outline_variant, 0.);
                    self.sign(Lucide::Settings, (middle - 5., WINDOW.height - 24.), 10., other);
                }
            }
            TabPlace::WideList => {
                for (n, (icon, name)) in tabs.iter().enumerate().take(13) {
                    let y = 26. + n as f32 * 19.;
                    if n == here {
                        self.rect((5., y - 4., 78., 18.), left, p.secondary_container, 9.);
                    }
                    self.sign(*icon, (12., y), 10., fg(n));
                    self.word(name, (27., y - 1.5), 9., 54., if n == here { open } else { p.on_surface });
                }
            }
            TabPlace::Top => {
                let mut x = 30.;
                for (n, (icon, name)) in tabs.iter().enumerate() {
                    let wide = 18. + name.chars().count() as f32 * 5.;
                    if x + wide > WINDOW.width - 104. {
                        break;
                    }
                    if n == here {
                        self.rect((x - 5., 3., wide + 6., 15.), WINDOW.width, p.secondary_container, 7.5);
                    }
                    self.sign(*icon, (x, 6.), 9., fg(n));
                    self.word(name, (x + 12., 4.), 8.5, wide, fg(n));
                    x += wide + 9.;
                }
            }
            TabPlace::Title | TabPlace::Dock => {}
        }
    }
}

/// The whole window, this wide.
pub fn window(choices: &Choices, wide: f32, p: Palette) -> Div {
    let Choices { place, layout, tabs, open, sight, .. } = *choices;
    let times = wide / WINDOW.width;
    let left = match place {
        TabPlace::Rail | TabPlace::Groups => 32.,
        TabPlace::Slim => 22.,
        TabPlace::WideList => 88.,
        _ => 6.,
    };
    let (top, foot) = (20., WINDOW.height - 6.);
    let page = (left, top, WINDOW.width - left - 6., foot - top);
    let mut pen = Pen { times, foot: WINDOW.height, p, all: Vec::new() };
    pen.tabs(place, tabs, open, left);
    pen.rect((6., 5., 10., 10.), WINDOW.width, p.primary, 3.);
    let search = if place == TabPlace::Top { (WINDOW.width - 96., 4., 76., 12.) } else { (WINDOW.width / 2. - 78., 4., 156., 12.) };
    pen.rect(search, WINDOW.width, p.surface_container_high, 6.);
    pen.rect(page, WINDOW.width, p.surface, 10.);
    pen.foot = foot;
    // As wide as chosen, in the middle of the page.
    let room = page.2 - 24.;
    let inner = choices.width.map_or(room, |part| (part * WINDOW.width).min(room));
    let x = page.0 + 12. + (room - inner) / 2.;
    let mut y = top + 10.;
    if place == TabPlace::Title {
        let mut left = x;
        for (n, (_, name)) in tabs.iter().enumerate() {
            let size = if n == open { 15. } else { 10. };
            let wide = name.chars().count() as f32 * size * 0.6 + 4.;
            if left + wide > x + inner {
                break;
            }
            pen.word(name, (left, if n == open { y - 2. } else { y + 2. }), size, wide, if n == open { p.on_surface } else { p.on_surface_variant });
            left += wide + 8.;
        }
        y += 24.;
    }
    sections(&mut pen, layout, sight, (x, y, inner), page);
    if place == TabPlace::Dock {
        let many = tabs.len().min(14);
        let name = tabs.get(open).map_or(0., |(_, name)| name.chars().count() as f32 * 5.);
        let wide = many as f32 * 17. + name + 14.;
        let (x, y) = ((WINDOW.width - wide) / 2., foot - 26.);
        let bar = pen.at(x, y, wide, 20.).rounded_full().bg(p.surface_container_high).shadow_lg();
        pen.all.push(bar.into_any_element());
        pen.rect((x + 3. + open as f32 * 17., y + 3., name + 20., 14.), WINDOW.width, p.secondary_container, 7.);
        for (n, (icon, name_)) in tabs.iter().enumerate().take(many) {
            let at = x + 8. + n as f32 * 17. + if n > open { name + 2. } else { 0. };
            pen.sign(*icon, (at, y + 5.), 10., if n == open { p.on_secondary_container } else { p.on_surface_variant });
            if n == open {
                pen.word(name_, (at + 12., y + 3.5), 8.5, name + 6., p.on_secondary_container);
            }
        }
    }
    let corner = px(14. * times);
    div().relative().flex_none().w(px(wide)).h(px(WINDOW.height * times)).rounded(corner).overflow_hidden().bg(p.surface_container).children(pen.all).child(
        // (Over what is drawn: it reaches to the edge.)
        div().absolute().inset_0().rounded(corner).border_1().border_color(p.outline_variant),
    )
}

/// What is on the page, as it is laid out there.
fn sections(pen: &mut Pen, layout: HomeLayout, sight: &Sight, (x, mut y, inner): (f32, f32, f32), page: (f32, f32, f32, f32)) {
    let p = pen.p;
    let shapes: Vec<Shape> = sight.parts.iter().map(|seen| seen.shape).collect();
    // (A window this small stands for one with room for two columns.)
    let Stand { main, side, .. } = stand(layout, 1200., &shapes, sight.banner);
    match layout {
        HomeLayout::BigPicture if sight.banner => {
            let high = 190.;
            pen.picture(sight.picture.as_ref(), (page.0, page.1, page.2, high), WINDOW.width, 10.);
            pen.shade((page.0, page.1, page.2, high + 1.), 90., (0.7, 0.), (0., 0.8), 10.);
            pen.shade((page.0, page.1, page.2, high + 1.), 180., (0., 0.4), (1., 0.98), 0.);
            pen.word(&sight.title, (x + 4., y + 26.), 26., inner - 8., p.on_surface);
            pen.rect((x + 4., y + 64., 46., 15.), WINDOW.width, p.primary, 7.5);
            y += 108.;
            for n in main {
                y += pen.section(&sight.parts[n], (x, y, inner), false);
            }
        }
        HomeLayout::TwoColumns if !side.is_empty() => {
            let beside = inner * 0.3;
            let wide = inner - beside - 10.;
            let (left, mut at) = (x + wide + 10., y);
            if sight.banner {
                y += pen.banner(sight, (x, y, wide), false);
            }
            for n in main {
                y += pen.section(&sight.parts[n], (x, y, wide), false);
            }
            for n in side {
                pen.rect((left, at, beside, 78.), WINDOW.width, p.surface_container_low, 9.);
                pen.section(&sight.parts[n], (left + 8., at + 8., beside - 16.), false);
                at += 85.;
            }
        }
        HomeLayout::Tiles => {
            let (gap, half, high) = (7., (inner - 7.) / 2., 74.);
            let on_a_tile = |pen: &mut Pen, seen: &Seen, (x, y, w): (f32, f32, f32)| {
                pen.rect((x, y, w, high), WINDOW.width, p.surface_container_low, 9.);
                // (What is longer than the tile goes on in the page itself.)
                let foot = std::mem::replace(&mut pen.foot, (y + high - 6.).min(page.1 + page.3));
                pen.section(seen, (x + 8., y + 7., w - 16.), true);
                pen.foot = foot;
            };
            if sight.banner {
                let (wide, tall) = (if side.is_empty() { inner } else { half }, if side.len() > 1 { 2. * high + gap } else { high });
                pen.picture(sight.picture.as_ref(), (x, y, wide, tall), WINDOW.width, 9.);
                pen.shade((x, y, wide, tall), 180., (0., 0.45), (0.9, 1.), 9.);
                pen.word(&sight.title, (x + 10., y + tall - 27.), 15., wide - 44., p.on_surface);
                pen.rect((x + wide - 28., y + tall - 28., 18., 18.), WINDOW.width, p.primary, 9.);
                for (line, n) in side.iter().enumerate() {
                    on_a_tile(pen, &sight.parts[*n], (x + half + gap, y + line as f32 * (high + gap), half));
                }
                y += tall + gap;
            }
            for n in main {
                on_a_tile(pen, &sight.parts[n], (x, y, inner));
                y += high + gap;
            }
        }
        _ => {
            let small = layout == HomeLayout::Compact;
            if sight.banner {
                y += pen.banner(sight, (x, y, inner), small);
            }
            for n in main {
                y += pen.section(&sight.parts[n], (x, y, inner), small);
            }
        }
    }
}
