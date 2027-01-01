//! The sheet "Keyboard shortcuts": over any page, and over a video that runs on.

use essefin_engine::video::player::shortcuts::{Os, ShortcutRow, Shows, rows};
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::look::material::{DISPLAY_FONT, Material as _};
use crate::look::widgets::icon_button;
use crate::words::tr;

actions!(shortcuts, [ShowShortcuts, CloseShortcuts]);

/// What the table of the engine has and this window does not yet.
pub const NOT_YET: &[&str] = &["Ctrl++", "Ctrl+-", "Ctrl+0"];


const WIDE: f32 = 600.;
const HEAD: f32 = 56.;
/// How much is left free around it.
const EDGE: f32 = 16.;
/// How far an arrow moves the list, and a page, of what is seen.
const STEP: f32 = 48.;
const PAGE: f32 = 0.85;

pub fn bind_keys(cx: &mut App) {
    let closes = ["escape", "backspace", "f1", "?", "enter", "alt-left"];
    cx.bind_keys(closes.map(|key| KeyBinding::new(key, CloseShortcuts, Some("Shortcuts"))));
    // The keys stay with it.
    cx.bind_keys(["tab", "shift-tab"].map(|key| KeyBinding::new(key, NoAction, Some("Shortcuts"))));
    for place in ["Shell", "Watching"] {
        cx.bind_keys([
            KeyBinding::new("f1", ShowShortcuts, Some(place)),
            KeyBinding::new("?", ShowShortcuts, Some(&format!("{place} && !Input"))),
        ]);
    }
}

/// It is to be closed.
pub struct Closed;

pub struct Shortcuts {
    rows: Vec<ShortcutRow>,
    scroll: ScrollHandle,
    focus: FocusHandle,
}

impl EventEmitter<Closed> for Shortcuts {}

impl Shortcuts {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let shows = Shows { japanese: true, without: NOT_YET, ..Default::default() };
        Self { rows: rows(&|key| tr(key).into(), shows, Os::current()), scroll: ScrollHandle::new(), focus: cx.focus_handle() }
    }

    fn key(&mut self, e: &KeyDownEvent, cx: &mut Context<Self>) {
        // Nothing behind it hears of them.
        cx.stop_propagation();
        let page = f32::from(self.scroll.bounds().size.height) * PAGE;
        let far = match e.keystroke.key.as_str() {
            "down" => STEP,
            "up" => -STEP,
            "pagedown" | "space" => page,
            "pageup" => -page,
            "home" => f32::MIN,
            "end" => f32::MAX,
            _ => return,
        };
        let (at, most) = (self.scroll.offset(), self.scroll.max_offset());
        self.scroll.set_offset(point(at.x, (at.y - px(far)).clamp(-most.y, px(0.))));
        cx.notify();
    }
}

impl Focusable for Shortcuts {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Shortcuts {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.m3();
        let room = window.viewport_size();
        let keys = px(if room.width < px(480.) { 110. } else { 168. });
        let list = self.rows.iter().enumerate().map(|(n, row)| {
            let line = h_flex().id(("shortcut", n)).items_start().gap_4().py(px(5.));
            if row.heading {
                return line
                    .pt(px(if n == 0 { 4. } else { 20. }))
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.on_surface_variant)
                    .child(row.text.clone());
            }
            line.child(div().w(keys).flex_none().font_weight(FontWeight::SEMIBOLD).child(row.keys.clone()))
                .child(div().flex_1().min_w_0().child(row.text.clone()))
        });
        let first = div().id("shortcut-0").test_support().w_full().h(px(0.));
        let card = v_flex()
            .id("shortcuts")
            .test_support()
            .w(px(WIDE).min(room.width - px(2. * EDGE)))
            .max_h(room.height - px(2. * EDGE))
            .pb_3()
            .rounded(px(28.))
            .bg(p.surface_container_high)
            .text_color(p.on_surface)
            .text_size(px(15.))
            .shadow_lg()
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                h_flex()
                    .h(px(HEAD))
                    .flex_none()
                    .pl_6()
                    .pr_3()
                    .justify_between()
                    .child(div().font_family(DISPLAY_FONT).text_lg().font_weight(FontWeight::MEDIUM).child(tr("KeyboardShortcuts")))
                    .child(icon_button("close-shortcuts", Lucide::X, tr("ButtonClose")).on_click(cx.listener(|_, _, _, cx| cx.emit(Closed)))),
            )
            .child(
                v_flex()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .id("shortcut-list")
                            .flex_1()
                            .min_h_0()
                            .track_scroll(&self.scroll)
                            .overflow_y_scroll()
                            .child(v_flex().px_6().pb_2().child(first).children(list)),
                    )
                    .child(Scrollbar::vertical(&self.scroll)),
            );
        div()
            .key_context("Shortcuts")
            .track_focus(&self.focus)
            .on_action(cx.listener(|_, _: &CloseShortcuts, _, cx| cx.emit(Closed)))
            .on_key_down(cx.listener(|this, e, _, cx| this.key(e, cx)))
            .on_key_up(|_, _, cx| cx.stop_propagation())
            .occlude()
            .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, cx| cx.emit(Closed)))
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(black().opacity(0.5))
            .child(card)
    }
}

#[cfg(test)]
mod tests {
    use essefin_engine::video::player::shortcuts::SHORTCUTS;
    use gpui_kit::component::input::InputState;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{Focusable as _, Modifiers, TestAppContext, point, px};

    use super::NOT_YET;
    use crate::shell::Shell;
    use crate::trial::{self, Trial};

    fn there(t: &mut Trial<'_, Shell>, id: &'static str) -> bool {
        t.cx.run_until_parked();
        t.cx.update(|window, _| window.try_find(id).is_some())
    }

    fn at(t: &mut Trial<'_, Shell>, id: &'static str) -> f32 {
        t.cx.run_until_parked();
        t.cx.update(|window, _| f32::from(window.find(id).bounds().top()))
    }

    /// What stands behind it has the keys again afterwards, and a question mark is one in a field.
    #[gpui_kit::test]
    fn it_opens_anywhere_and_gives_the_keys_back(cx: &mut TestAppContext) {
        let fake = trial::server();
        let (storage, tokens) = trial::again(&fake);
        let mut t = trial::open(storage, tokens, cx);
        t.until("home", |cx| cx.update(|window, _| window.try_find("settings").is_some()));
        t.cx.simulate_keystrokes("?");
        assert!(there(&mut t, "shortcuts"));
        t.cx.simulate_keystrokes("escape");
        assert!(!there(&mut t, "shortcuts"));

        let search = t.page.read_with(t.cx, |shell, _| shell.search());
        search.update_in(t.cx, |search: &mut InputState, window, cx| search.focus(window, cx));
        t.cx.simulate_input("?");
        assert!(!there(&mut t, "shortcuts"));
        assert_eq!(search.read_with(t.cx, |search, _| search.value().to_string()), "?");
        for close in ["f1", "?", "enter", "backspace", "escape", "alt-left"] {
            t.cx.simulate_keystrokes("f1");
            assert!(there(&mut t, "shortcuts"), "{close}");
            // It keeps them, too.
            t.cx.simulate_keystrokes("tab a");
            t.cx.simulate_keystrokes(close);
            assert!(!there(&mut t, "shortcuts"), "{close}");
            assert!(t.cx.update(|window, cx| search.focus_handle(cx).is_focused(window)), "{close}");
        }
        assert_eq!(search.read_with(t.cx, |search, _| search.value().to_string()), "?");
    }

    #[gpui_kit::test]
    fn it_scrolls_and_closes_beside_itself(cx: &mut TestAppContext) {
        let fake = trial::server();
        let mut t = trial::open(trial::again(&fake).0, std::sync::Arc::new(trial::Asking), cx);
        t.cx.simulate_keystrokes("f1");
        let top = at(&mut t, "shortcut-0");
        let mut last = top;
        for (key, far) in [("down", 48.), ("up", 0.), ("pagedown", 400.), ("home", 0.), ("space", 400.), ("pageup", 0.), ("end", 400.)] {
            t.cx.simulate_keystrokes(key);
            last = top - at(&mut t, "shortcut-0");
            assert!(if far < 100. { (last - far).abs() < 1. } else { last >= far }, "{key}: {last}");
        }
        assert!(last > 0.);
        let card = t.cx.update(|window, _| window.find("shortcuts").bounds());
        t.cx.simulate_click(card.center(), Modifiers::default());
        assert!(there(&mut t, "shortcuts"));
        t.cx.simulate_click(point(card.left() - px(20.), card.center().y), Modifiers::default());
        assert!(!there(&mut t, "shortcuts"));
        t.cx.simulate_keystrokes("f1");
        t.cx.update(|window, cx| window.click("close-shortcuts", cx));
        assert!(!there(&mut t, "shortcuts"));
    }

    /// The film runs on, and hears none of the keys.
    #[gpui_kit::test]
    fn a_film_runs_on_behind_it(cx: &mut TestAppContext) {
        let fake = trial::server();
        trial::begun(&fake, trial::film(&fake, 1, 60), 10);
        let (storage, tokens) = trial::again(&fake);
        let mut t = trial::open(storage, tokens, cx);
        t.until("the large button", |cx| cx.update(|window, _| window.try_find("banner-play").is_some()));
        t.cx.update(|window, cx| window.click("banner-play", cx));
        let player = t.page.read_with(t.cx, |shell, _| shell.player().unwrap());
        t.until("the film", |cx| player.read_with(cx, |p, _| p.plays()));
        t.cx.simulate_keystrokes("shift-f1 f1");
        assert!(there(&mut t, "shortcuts"));
        assert!(player.read_with(t.cx, |p, _| p.covered()));
        t.cx.simulate_keystrokes("space k f escape");
        assert!(!there(&mut t, "shortcuts"));
        assert!(player.read_with(t.cx, |p, _| p.plays() && !p.covered()));
        assert!(!t.cx.update(|window, _| window.is_fullscreen()));
        // The same from the gear's menu.
        t.cx.update(|window, cx| window.click("settings", cx));
        t.until("the row", |cx| cx.update(|window, _| window.try_find("shortcuts").is_some()));
        t.wheel_to("menu", "shortcuts");
        t.cx.update(|window, cx| window.click("shortcuts", cx));
        t.until("the sheet", |cx| cx.update(|window, _| window.try_find("close-shortcuts").is_some()));
        t.cx.simulate_keystrokes("escape");
        assert!(there(&mut t, "play") && !there(&mut t, "close-shortcuts"));
    }

    /// Whoever adds a key takes it out of the list of what is missing.
    #[test]
    fn only_keys_of_the_table_are_missing() {
        assert!(NOT_YET.iter().all(|key| SHORTCUTS.iter().any(|s| s.key == *key)));
    }

    #[gpui_kit::test]
    fn the_window_closes_by_key(cx: &mut TestAppContext) {
        let fake = trial::server();
        let t = trial::open(trial::again(&fake).0, std::sync::Arc::new(trial::Asking), cx);
        assert_eq!(t.cx.windows().len(), 1);
        t.cx.simulate_keystrokes("ctrl-w");
        assert_eq!(t.cx.windows().len(), 0);
    }
}
