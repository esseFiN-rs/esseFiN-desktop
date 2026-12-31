//! For the tests: the controls in a window, and what was asked of them.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Bounds, Context, Focusable as _, KeyUpEvent, Keystroke, Modifiers, MouseButton, Pixels, SharedString, TestAppContext, point, px, size};

use super::controls::Controls;
use super::fit::Has;
use super::osd::{Ask, Bubble, Osd};
use crate::trial::{self, Trial};

pub const ALL: Has = Has { tracks: true, subtitles: true, queue: true, words: false, mini: true, reset: true };

pub fn osd() -> Osd {
    Osd {
        title: "Frieren".into(),
        sub: "S1:E12 A Real Hero".into(),
        favourite: Some(false),
        can_seek: true,
        at: Some(0.5),
        position: "12:05".into(),
        duration: "24:10".into(),
        whole: "24:10".into(),
        chapter: "The Forest".into(),
        bubble: Bubble { time: "6:02".into(), remaining: "-18:08".into(), ..Default::default() },
        volume: 80.,
        volume_max: 100.,
        skip_back: 10,
        skip_forward: 30,
        has: ALL,
        previous: true,
        next: true,
        ..Default::default()
    }
}

pub struct Seen<'a> {
    pub t: Trial<'a, Controls>,
    pub asked: Rc<RefCell<Vec<Ask>>>,
}

pub fn open(cx: &mut TestAppContext, osd: Osd, w: f32, h: f32) -> Seen<'_> {
    let t = trial::page(cx, |_, cx| Controls::new(osd, cx));
    let asked = Rc::new(RefCell::new(Vec::new()));
    let heard = asked.clone();
    let page = t.page.clone();
    // The page gives them the keys.
    t.cx.update(|window, cx| window.focus(&page.focus_handle(cx), cx));
    t.cx.update(|_, cx| cx.subscribe(&page, move |_, ask: &Ask, _| heard.borrow_mut().push(ask.clone())).detach());
    t.cx.simulate_resize(size(px(w), px(h)));
    t.cx.run_until_parked();
    Seen { t, asked }
}

impl Seen<'_> {
    pub fn place(&mut self, id: impl Into<SharedString>) -> Option<Bounds<Pixels>> {
        let id = id.into();
        self.t.cx.update(|window, _| window.try_find(id).map(|e| e.bounds()))
    }
    pub fn name(&mut self, id: &'static str) -> String {
        self.t.cx.update(|window, _| window.find(id).label().unwrap_or_default().to_owned())
    }
    /// So much later, with a frame drawn.
    pub fn after(&mut self, ms: u64) {
        self.t.cx.executor().advance_clock(Duration::from_millis(ms));
        self.t.cx.update(|window, _| window.refresh());
        self.t.cx.run_until_parked();
    }
    pub fn show(&mut self, osd: Osd) {
        self.tell(|c, cx| c.show(osd, cx));
    }
    pub fn tell(&mut self, what: impl FnOnce(&mut Controls, &mut Context<Controls>)) {
        self.t.page.update(self.t.cx, what);
        self.t.cx.run_until_parked();
    }
    pub fn resize(&mut self, w: f32, h: f32) {
        self.t.cx.simulate_resize(size(px(w), px(h)));
        self.t.cx.run_until_parked();
    }
    pub fn asked(&self) -> Vec<Ask> {
        self.asked.borrow_mut().drain(..).filter(|a| !matches!(a, Ask::Active)).collect()
    }
    /// Those of these that are there, from left to right.
    pub fn row(&mut self, ids: &[&'static str]) -> Vec<&'static str> {
        let mut there: Vec<_> = ids.iter().filter_map(|id| Some((f32::from(self.place(*id)?.origin.x), *id))).collect();
        there.sort_by(|a, b| a.0.total_cmp(&b.0));
        there.into_iter().map(|(_, id)| id).collect()
    }
    pub fn at(&mut self, id: &'static str, part: f32) -> gpui_kit::Point<Pixels> {
        let b = self.place(id).unwrap_or_else(|| panic!("no {id}"));
        point(b.origin.x + b.size.width * part, b.center().y)
    }
    pub fn to(&mut self, p: gpui_kit::Point<Pixels>, held: bool) {
        self.t.cx.simulate_mouse_move(p, held.then_some(MouseButton::Left), Modifiers::default());
        self.t.cx.run_until_parked();
    }
    /// Those of these rows that are there, from top to bottom, with a star at the one that is lit.
    pub fn list(&mut self, ids: &[String]) -> Vec<String> {
        let mut there: Vec<_> = ids
            .iter()
            .cloned()
            .filter_map(|id| {
                let e = self.t.cx.update(|window, _| window.try_find(SharedString::from(id.clone())))?;
                Some((f32::from(e.bounds().top()), if e.selected() == Some(true) { format!("{id}*") } else { id }))
            })
            .collect();
        there.sort_by(|a, b| a.0.total_cmp(&b.0));
        there.into_iter().map(|(_, id)| id).collect()
    }
    pub fn lit(&mut self, ids: &[String]) -> Option<String> {
        self.list(ids).into_iter().find_map(|id| id.strip_suffix('*').map(str::to_owned))
    }
    pub fn keys(&mut self, keys: &'static str) {
        for key in keys.split(' ') {
            self.t.cx.simulate_keystrokes(key);
            self.t.cx.simulate_event(KeyUpEvent { keystroke: Keystroke::parse(key).unwrap() });
            self.t.cx.run_until_parked();
        }
    }
    pub fn press(&mut self, id: &str) -> gpui_kit::Point<Pixels> {
        let at = self.t.cx.update(|window, _| window.find(SharedString::from(id.to_owned())).bounds().center());
        self.to(at, false);
        self.t.cx.simulate_click(at, Modifiers::default());
        self.t.cx.run_until_parked();
        at
    }
    /// Holds here, moves there and lets go.
    pub fn pull(&mut self, from: gpui_kit::Point<Pixels>, to: gpui_kit::Point<Pixels>) {
        self.to(from, false);
        self.t.cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        self.to(to, true);
        self.t.cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        self.t.cx.run_until_parked();
    }
    pub fn has_menu(&mut self) -> bool {
        self.t.page.read_with(self.t.cx, |c, _| c.has_menu())
    }
    /// This one is chosen.
    pub fn on(&mut self, id: &'static str) -> bool {
        self.t.cx.update(|window, _| window.find(id).checked() == Some(true))
    }
}
