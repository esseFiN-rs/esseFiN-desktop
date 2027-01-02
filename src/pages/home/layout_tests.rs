use essefin_engine::preferences::home_screen::BANNER;
use essefin_engine::settings::app::AppSettings;
use essefin_engine::settings::home_screen::{HomeLayout, Shape};
use essefin_engine::settings::user::HomeBanner;
use fake_server::Fake;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Bounds, ElementId, Entity, Modifiers, MouseButton, Pixels, Point, SharedString, TestAppContext, point, px, size};

use super::stand::SIDE;
use super::{HomePage, How};
use crate::shell::Shell;
use crate::trial::{self, Trial};

struct Seen<'a> {
    t: Trial<'a, Shell>,
    home: Entity<HomePage>,
    app: AppSettings,
}

fn open<'a>(fake: &Fake, cx: &'a mut TestAppContext) -> Seen<'a> {
    fake.more(60);
    let (storage, tokens) = trial::again(fake);
    let mut t = trial::open(storage, tokens, cx);
    let shell = t.page.clone();
    t.until("home", |cx| {
        let home = shell.read_with(cx, |shell, _| shell.home());
        home.is_some_and(|home| home.read_with(cx, |home, _| !home.state.loading && home.banner.is_some() && home.rows.len() > 2))
    });
    let home = shell.read_with(t.cx, |shell, _| shell.home()).unwrap();
    let app = home.read_with(t.cx, |home, _| home.session.settings.app().clone());
    let mut s = Seen { t, home, app };
    s.wide(1280.);
    s
}

impl Seen<'_> {
    fn wide(&mut self, wide: f32) {
        // (So high that all of it is seen.)
        self.t.cx.simulate_resize(size(px(wide), px(6000.)));
        self.again();
    }

    fn again(&mut self) {
        self.home.update(self.t.cx, |_, cx| cx.notify());
        self.t.cx.run_until_parked();
    }

    fn at(&mut self, id: impl Into<ElementId>) -> Option<Bounds<Pixels>> {
        let id = id.into();
        self.t.cx.update(|window, _| window.try_find(id).map(|found| found.bounds()))
    }

    fn click(&mut self, id: &str) {
        let id = SharedString::from(id.to_owned());
        self.t.cx.update(|window, cx| window.click(id, cx));
        self.t.cx.run_until_parked();
    }

    /// The rows in the order they stand in, and where the first thing of each is.
    fn rows(&mut self) -> Vec<(String, Bounds<Pixels>)> {
        let ids: Vec<(String, ElementId)> = self.home.read_with(self.t.cx, |home, _| {
            let id = |row: &super::Row| if matches!(row.how, How::Tiles) { ("tile", 0usize).into() } else if let How::Grid(grid) = &row.how { (grid.id.clone(), 0usize).into() } else { (row.shelf.id.clone(), 0usize).into() };
            home.rows.iter().map(|row| (row.shelf.id.to_string(), id(row))).collect()
        });
        ids.into_iter().map(|(name, id)| (name.clone(), self.at(id).unwrap_or_else(|| panic!("{name} is not there")))).collect()
    }

    fn row(&mut self, id: &str) -> Bounds<Pixels> {
        self.rows().into_iter().find(|(name, _)| name == id).unwrap_or_else(|| panic!("no {id}")).1
    }

    fn page(&self) -> Bounds<Pixels> {
        self.home.read_with(self.t.cx, |home, _| home.scroll.bounds())
    }

    fn parts(&self) -> Vec<String> {
        self.home.read_with(self.t.cx, |home, _| home.session.settings.home_parts())
    }

    fn arrange(&mut self) {
        self.home.update_in(self.t.cx, |home, window, cx| home.arrange_it(window, cx));
        self.t.cx.run_until_parked();
    }

    fn arranging(&self) -> bool {
        self.home.read_with(self.t.cx, |home, _| home.is_arranging())
    }

    fn section(&mut self, part: &str) -> Option<Bounds<Pixels>> {
        self.at(SharedString::from(format!("section:{part}")))
    }

    /// Takes it there, and says whether a line showed where it would land.
    fn drag(&mut self, from: Point<Pixels>, to: Point<Pixels>, let_go: bool) -> bool {
        self.t.cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        for part in [0.1, 0.5, 1.] {
            self.t.cx.simulate_mouse_move(from + (to - from) * part, MouseButton::Left, Modifiers::default());
            self.t.cx.run_until_parked();
        }
        let line = self.at("landing").is_some();
        if let_go {
            self.t.cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
            self.t.cx.run_until_parked();
        }
        line
    }
}

const LAYOUTS: [HomeLayout; 5] = [HomeLayout::Banner, HomeLayout::BigPicture, HomeLayout::TwoColumns, HomeLayout::Tiles, HomeLayout::Compact];

/// Everything is there in each of them, and nothing reaches over the edge of the page.
#[gpui_kit::test]
fn home_fits_in_every_layout(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut s = open(&fake, cx);
    assert_eq!(s.app.home_layout(), HomeLayout::Banner);
    let mut all: Vec<String> = s.rows().into_iter().map(|(name, _)| name).collect();
    all.sort();
    for layout in LAYOUTS {
        s.app.set_home_layout(layout);
        for wide in [960., 1280., 2560.] {
            s.wide(wide);
            let (page, rows) = (s.page(), s.rows());
            let mut names: Vec<String> = rows.iter().map(|(name, _)| name.clone()).collect();
            names.sort();
            assert_eq!(names, all, "{layout:?} {wide}");
            for (name, at) in &rows {
                assert!(at.left() >= page.left() + px(20.) && at.right() <= page.right() - px(20.), "{layout:?} {wide}: {name} at {at:?} of {page:?}");
            }
            for (n, (name, at)) in rows.iter().enumerate() {
                assert!(rows[n + 1..].iter().all(|(_, other)| !other.intersects(at)), "{layout:?} {wide}: {name}");
            }
            let banner = s.at("banner").expect("the banner");
            assert!(banner.left() >= page.left() && banner.right() <= page.right(), "{layout:?} {wide}");
            // (On the large picture the first row begins. Elsewhere nothing lies on the banner.)
            assert!(rows.iter().all(|(_, at)| !at.intersects(&banner)), "{layout:?} {wide}");
        }
    }
}

#[gpui_kit::test]
fn the_next_episodes_stand_at_the_right_of_two_columns(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut s = open(&fake, cx);
    let before = s.row("nextup");
    s.app.set_home_layout(HomeLayout::TwoColumns);
    s.again();
    let (next, banner) = (s.row("nextup"), s.at("banner").unwrap());
    assert!(next.left() > banner.right() && next.top() < banner.bottom(), "{next:?} {banner:?}");
    assert!(next.size.width < px(SIDE) && next.size.width > before.size.width, "a line, and no card");
    // Too narrow for two, and somebody who wants it as a row has it at the left.
    s.wide(960.);
    assert!(s.row("nextup").top() > s.at("banner").unwrap().bottom());
    s.wide(1280.);
    s.app.set_home_shape("nextup", Shape::Row);
    s.again();
    assert_eq!(s.row("nextup").left(), before.left());
    assert!(s.at("banner").unwrap().size.width > banner.size.width + px(300.), "nothing stands at the right");
}

#[gpui_kit::test]
fn two_sections_stand_beside_the_large_tile(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut s = open(&fake, cx);
    s.app.set_home_layout(HomeLayout::Tiles);
    s.again();
    let (banner, rows) = (s.at("banner").unwrap(), s.rows());
    assert!(rows[..2].iter().all(|(_, at)| at.left() > banner.right() && at.top() < banner.bottom()), "{rows:?}");
    assert!(rows[2..].iter().all(|(_, at)| at.left() < banner.right() && at.top() > banner.bottom()), "{rows:?}");
    assert!(banner.size.height >= px(452.));
    s.wide(960.);
    let banner = s.at("banner").unwrap();
    assert!(s.rows().iter().all(|(_, at)| at.top() > banner.bottom()));
    // Without a banner there is nothing to stand beside.
    s.wide(1280.);
    s.home.read_with(s.t.cx, |home, _| home.session.settings.set_home_banner(HomeBanner::Off));
    s.again();
    assert!(s.at("banner").is_none());
    let rows = s.rows();
    assert!(rows.iter().all(|(_, at)| at.left() == rows[1].1.left() || at.left() == rows[0].1.left()));
}

#[gpui_kit::test]
fn compact_has_more_on_the_screen(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut s = open(&fake, cx);
    let before = (s.row("resume"), s.at("banner").unwrap().size.height, s.rows().last().unwrap().1.bottom());
    s.app.set_home_layout(HomeLayout::Compact);
    s.again();
    let after = (s.row("resume"), s.at("banner").unwrap().size.height, s.rows().last().unwrap().1.bottom());
    assert!(after.0.size.width < before.0.size.width && after.1 < before.1 / 2. && after.2 < before.2 - px(300.), "{before:?} {after:?}");
}

#[gpui_kit::test]
fn the_first_row_begins_on_the_big_picture(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut s = open(&fake, cx);
    s.app.set_home_layout(HomeLayout::BigPicture);
    s.again();
    let (page, first) = (s.page(), s.rows()[0].1);
    assert!(first.top() > page.top() + px(400.) && first.top() < page.top() + px(560.), "{first:?}");
}

/// Each section for itself, and the keys go through all of them.
#[gpui_kit::test]
fn a_section_is_a_row_a_grid_or_a_list(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut s = open(&fake, cx);
    let place = |s: &mut Seen, name: &str, n: usize| {
        let id = s.home.read_with(s.t.cx, |home, _| {
            let row = home.rows.iter().find(|row| row.shelf.id.as_ref() == name).unwrap();
            ElementId::from((if let How::Grid(grid) = &row.how { grid.id.clone() } else { row.shelf.id.clone() }, n))
        });
        s.at(id)
    };
    let many = s.home.read_with(s.t.cx, |home, _| home.rows.iter().find(|row| row.shelf.id.as_ref() == "resume").unwrap().shelf.cards.len());
    assert!(many > 4, "{many}");
    let [first, second] = [0, 1].map(|n| place(&mut s, "resume", n).unwrap());
    assert!(second.top() == first.top() && second.left() > first.right());
    s.app.set_home_shape("resume", Shape::List);
    s.again();
    let [first, second] = [0, 1].map(|n| place(&mut s, "resume", n).unwrap());
    assert!(second.left() == first.left() && second.top() > first.bottom() && first.size.width > px(900.));
    s.app.set_home_shape("resume", Shape::Grid);
    s.again();
    let at = |s: &mut Seen, n| place(s, "resume", n).unwrap();
    let below = (1..many).find(|n| at(&mut s, *n).top() > at(&mut s, 0).top()).expect("a second line");
    assert!(below > 2 && at(&mut s, below).left() == at(&mut s, 0).left());
    // The libraries are tiles at first, and can be cards or lines as well.
    for shape in [Shape::Row, Shape::List] {
        s.app.set_home_shape("smalllibrarytiles", shape);
        s.again();
        assert!(s.at(("tile", 0usize)).is_none() && place(&mut s, "smalllibrarytiles", 1).is_some(), "{shape:?}");
    }
    for shape in [Shape::Row, Shape::Grid, Shape::List] {
        for layout in LAYOUTS {
            s.app.set_home_layout(layout);
            for part in s.parts() {
                s.app.set_home_shape(&part, shape);
            }
            s.again();
            walk(&mut s, &format!("{shape:?} {layout:?}"));
        }
    }
}

/// Down from the first card to the last row, and up again. Each step leads to a card that is there.
fn walk(s: &mut Seen, what: &str) {
    s.t.cx.update(|window, cx| {
        window.blur(cx);
        cx.refresh_windows();
    });
    s.t.cx.run_until_parked();
    let rows = s.home.read_with(s.t.cx, |home, _| home.rows.len());
    let now = |s: &mut Seen| s.home.update_in(s.t.cx, |home, window, cx| home.walk.stay(window, cx)).map(|at| at.row);
    s.t.cx.simulate_keystrokes("down");
    let mut seen = vec![now(s).unwrap_or_else(|| panic!("{what}: no card"))];
    for (key, end) in [("down", rows - 1), ("up", 0)] {
        for _ in 0..200 {
            if *seen.last().unwrap() == end {
                break;
            }
            s.t.cx.simulate_keystrokes(key);
            seen.push(now(s).unwrap_or_else(|| panic!("{what}: no card after {key}")));
        }
        assert_eq!(seen.last(), Some(&end), "{what}: {key}");
    }
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen, (0..rows).collect::<Vec<_>>(), "{what}");
}

/// A long list begins with a few lines.
#[gpui_kit::test]
fn a_long_list_is_unfolded(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut s = open(&fake, cx);
    let (name, many) = s.home.read_with(s.t.cx, |home, _| home.rows.iter().map(|row| (row.shelf.id.clone(), row.shelf.cards.len())).max_by_key(|(_, many)| *many).unwrap());
    assert!(many > super::LINES + 1, "{name}: {many}");
    for part in s.parts() {
        s.app.set_home_shape(&part, Shape::List);
    }
    s.again();
    let last = (name.clone(), many - 1);
    assert!(s.at(last.clone()).is_none() && s.at((name.clone(), super::LINES - 1)).is_some());
    let n = s.home.read_with(s.t.cx, |home, _| home.rows.iter().position(|row| row.shelf.id == name).unwrap());
    s.t.cx.update(|window, cx| window.click(("unfold", n), cx));
    s.t.cx.run_until_parked();
    assert!(s.at(last).is_some());
}

// ------------------------------------------------------------------ putting it in order

#[gpui_kit::test]
fn nothing_can_be_opened_while_home_is_arranged(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut s = open(&fake, cx);
    s.arrange();
    assert!(s.at("arranging").is_some() && s.at("banner-play").is_none());
    let at = s.section("resume").unwrap().center();
    s.t.cx.simulate_click(at, Modifiers::default());
    s.t.cx.simulate_keystrokes("down enter");
    s.t.cx.run_until_parked();
    assert!(s.arranging() && s.section("resume").is_some());
}

/// Done, Escape, Back and going elsewhere all end it, and what was changed is kept.
#[gpui_kit::test]
fn there_are_four_ways_out(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut s = open(&fake, cx);
    for way in ["done", "escape", "back", "elsewhere"] {
        s.arrange();
        assert!(s.arranging());
        match way {
            "done" => s.click("arrange-done"),
            "escape" => s.t.cx.simulate_keystrokes("escape"),
            "back" => s.t.cx.simulate_keystrokes("alt-left"),
            _ => s.t.cx.update(|window, cx| window.click(("tab", 1usize), cx)),
        }
        s.t.cx.run_until_parked();
        assert!(!s.arranging(), "{way}");
        if way != "elsewhere" {
            assert!(s.at("banner-play").is_some(), "{way}: it is still Home");
        }
    }
}

#[gpui_kit::test]
fn a_section_is_dragged_to_another_place(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut s = open(&fake, cx);
    s.arrange();
    let before = s.parts();
    assert_eq!(before[..2], ["smalllibrarytiles", "resume"].map(str::to_owned));
    let (last, first) = (s.section("nextup").unwrap(), s.section("smalllibrarytiles").unwrap());
    // Let go over the upper half of the first one: before it.
    assert!(s.drag(last.center(), point(first.center().x, first.top() + px(30.)), true), "a line shows where");
    assert_eq!(s.parts()[..3], ["nextup", "smalllibrarytiles", "resume"].map(str::to_owned));
    assert!(s.section("nextup").unwrap().top() < s.section("smalllibrarytiles").unwrap().top());
    assert!(s.at("landing").is_none());
    // Onto itself it stays.
    let at = s.section("resume").unwrap();
    assert!(!s.drag(at.center(), at.center() + point(px(30.), px(10.)), true));
    // Over the banner it is the first one after it.
    let (at, banner) = (s.section("resume").unwrap(), s.section(BANNER).unwrap());
    s.drag(at.center(), banner.center(), true);
    assert_eq!(s.parts()[0], "resume");
    // The page itself has it too.
    s.click("arrange-done");
    let rows = s.rows();
    assert_eq!(rows[0].0, "resume");
}

#[gpui_kit::test]
fn a_bar_moves_hides_and_shapes_its_section(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut s = open(&fake, cx);
    s.arrange();
    s.click("down:smalllibrarytiles");
    assert_eq!(s.parts()[..2], ["resume", "smalllibrarytiles"].map(str::to_owned));
    s.click("up:smalllibrarytiles");
    assert_eq!(s.parts()[0], "smalllibrarytiles");
    s.click("list:resume");
    assert_eq!(s.app.home_shape("resume"), Some(Shape::List));
    s.click("hide:resume");
    assert!(s.section("resume").is_none() && !s.parts().contains(&"resume".to_owned()));
    s.click("show:resume");
    assert!(s.section("resume").is_some());
    // Carried down to the others that are not shown, it is one of them.
    let (from, to) = (s.section("resume").unwrap(), s.at("arrange-not-shown").unwrap());
    assert!(!s.drag(from.center(), to.center(), true) && s.section("resume").is_none());
    s.click("show:resume");
    assert_eq!(s.parts().last().unwrap(), "resume");
    s.click("hide:banner");
    assert!(s.section(BANNER).is_none());
    s.click("show:banner");
    assert!(s.section(BANNER).is_some());
}

/// The layout is chosen at its head, and in the other column a section becomes what stands there.
#[gpui_kit::test]
fn a_section_changes_columns(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut s = open(&fake, cx);
    s.arrange();
    s.t.cx.update(|window, cx| window.click(("arrange-layout", 2usize), cx));
    s.again();
    assert_eq!(s.app.home_layout(), HomeLayout::TwoColumns);
    let (next, resume) = (s.section("nextup").unwrap(), s.section("resume").unwrap());
    assert!(next.left() > resume.right());
    s.drag(resume.center(), next.center() + point(px(0.), px(20.)), true);
    assert_eq!(s.app.home_shape("resume"), Some(Shape::List));
    let resume = s.section("resume").unwrap();
    assert!(resume.left() == next.left() && resume.top() > next.top(), "{resume:?} {next:?}");
    let tiles = s.section("smalllibrarytiles").unwrap();
    s.drag(resume.center(), tiles.center() + point(px(0.), px(20.)), true);
    assert_eq!(s.app.home_shape("resume"), Some(Shape::Row));
    assert_eq!(s.section("resume").unwrap().left(), tiles.left());
    for layout in 0..5usize {
        for wide in [960., 1280., 2560.] {
            s.t.cx.update(|window, cx| window.click(("arrange-layout", layout), cx));
            s.wide(wide);
            let parts = s.parts();
            let all: Vec<_> = parts.iter().map(String::as_str).chain([BANNER]).filter_map(|part| s.section(part)).collect();
            assert!(all.len() > 5);
            for (n, at) in all.iter().enumerate() {
                assert!(at.left() >= px(88.) && at.right() <= px(wide - 12.), "{layout} {wide}: {at:?}");
                assert!(all[n + 1..].iter().all(|other| !other.intersects(at)), "{layout} {wide}: {at:?}");
            }
        }
    }
}

/// A long way: near its foot the page goes on by itself.
#[gpui_kit::test]
fn the_page_scrolls_while_something_is_dragged(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut s = open(&fake, cx);
    s.t.cx.simulate_resize(size(px(1280.), px(700.)));
    s.arrange();
    let scroll = s.home.read_with(s.t.cx, |home, _| home.arranged_by().clone());
    let (from, view) = (s.section("smalllibrarytiles").unwrap(), scroll.bounds());
    assert_eq!(scroll.offset().y, px(0.));
    s.drag(point(from.left() + px(200.), from.bottom() - px(20.)), point(from.center().x, view.bottom() - px(4.)), false);
    for _ in 0..30 {
        s.t.cx.update(|window, cx| window.simulate_next_frame(cx));
        s.t.cx.run_until_parked();
    }
    assert!(scroll.offset().y < px(-100.), "{:?}", scroll.offset());
    let to = point(from.center().x, view.bottom() - px(4.));
    s.t.cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    s.t.cx.run_until_parked();
    assert_ne!(s.parts()[0], "smalllibrarytiles");
}

#[gpui_kit::test]
fn arranging_can_be_undone_as_a_whole(cx: &mut TestAppContext) {
    let fake = trial::server();
    let mut s = open(&fake, cx);
    let before = s.parts();
    s.app.set_home_layout(HomeLayout::Tiles);
    s.app.set_home_width(Some(800));
    s.arrange();
    s.click("hide:resume");
    s.click("arrange-reset");
    assert_ne!(s.parts(), before, "it asks first");
    let yes = s.t.cx.update(|window, _| window.find("ok").bounds().center());
    s.t.cx.simulate_click(yes, Modifiers::default());
    s.t.cx.run_until_parked();
    assert_eq!((s.parts(), s.app.home_layout(), s.app.home_width()), (before, HomeLayout::Banner, Some(1320)));
    assert!(s.arranging());
}
