//! What opens over the controls: one thing at a time, in the room above them (PLY-089, 091, 115).

use gpui_kit::base::ObservedElement;
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::controls::{Controls, TEXT};
use super::fit::Fit;
use super::menu::{Menu, Row};
use super::style::Style;
use super::tracks::Panel;

/// The least height that is of any use.
const LEAST: f32 = 160.;
/// How far a pointer moves before it means the list that came under it.
const MOVED: f32 = 4.;

pub(super) struct Over {
    /// The button it belongs to, and where its right edge stands.
    pub from: &'static str,
    pub right: f32,
    /// Where in the window a right click asked for it. None: its button did.
    at: Option<Point<Pixels>>,
    pub focus: FocusHandle,
    /// What had the keys before.
    before: Option<FocusHandle>,
    pub what: What,
}

pub(super) enum What {
    Menu(Menu),
    Tracks(Panel),
}

/// Where a click changed a list. What came under the pointer there waits until it moves.
#[derive(Default)]
pub(super) struct Rest(pub Option<Point<Pixels>>);

impl Rest {
    pub fn rests(&self) -> bool {
        self.0.is_some()
    }

    /// The pointer is here. True: it means what is under it.
    pub fn moved(&mut self, at: Point<Pixels>) -> bool {
        self.0 = self.0.filter(|from| f32::from((at.x - from.x).abs() + (at.y - from.y).abs()) <= MOVED);
        !self.rests()
    }
}

/// How far above the foot of the window it stands, and how high it may be. With hardly any room over
/// the controls it covers them.
pub(super) fn room(fit: &Fit) -> (f32, f32) {
    let above = fit.controls_top() - 16.;
    if above < LEAST { (8., fit.height - 16.) } else { (fit.height - fit.controls_top() + 8., above) }
}

/// What a menu and the tracks are drawn on. Nothing gets through it.
pub(super) fn surface(id: &'static str, role: Role, name: SharedString, focus: &FocusHandle, st: Style) -> ObservedElement<Stateful<Div>> {
    div()
        .id(id)
        .test_support()
        .role(role)
        .aria_label(name)
        .track_focus(focus)
        .flex()
        .flex_col()
        .min_h_0()
        .rounded(px(st.corner))
        .border_1()
        .border_color(st.line)
        .bg(st.panel)
        .shadow(vec![BoxShadow { color: black().opacity(0.5), offset: point(px(0.), px(10.)), blur_radius: px(28.), spread_radius: px(0.), inset: false }])
        .text_size(px(15.))
        .line_height(relative(TEXT))
        .occlude()
        .on_click(|_, _, cx| cx.stop_propagation())
}

impl Controls {
    pub(super) fn open_over(&mut self, from: &'static str, right: f32, what: What, window: &mut Window, cx: &mut Context<Self>) {
        let (focus, before) = (cx.focus_handle(), window.focused(cx));
        window.focus(&focus, cx);
        self.over_all = Some(Over { from, right, at: None, focus, before, what });
        self.no_tip(cx);
    }

    /// The menu that opens now stands at the pointer instead of over its button.
    pub(super) fn put_menu(&mut self, at: Point<Pixels>) {
        if let Some(over) = &mut self.over_all {
            over.at = Some(at);
        }
    }

    pub fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(over) = self.over_all.take() {
            match over.before {
                Some(before) => window.focus(&before, cx),
                None => window.blur(cx),
            }
        }
        cx.notify();
    }

    /// A menu or the tracks.
    pub fn has_menu(&self) -> bool {
        self.over_all.is_some()
    }

    /// What the menu of this button says now, while it is open.
    pub fn renew_menu(&mut self, from: &str, title: SharedString, rows: Vec<Row>, cx: &mut Context<Self>) {
        if let Some(Over { from: of, what: What::Menu(menu), .. }) = &mut self.over_all
            && *of == from
        {
            menu.renew(title, rows);
            cx.notify();
        }
    }

    pub fn menu_of(&self) -> Option<&'static str> {
        self.over_all.as_ref().map(|over| over.from)
    }

    /// The rows of the menu that is open.
    #[cfg(test)]
    pub fn menu_ids(&self) -> Vec<String> {
        match self.over_all.as_ref().map(|over| &over.what) {
            Some(What::Menu(menu)) => menu.rows.iter().map(|r| r.id.clone()).collect(),
            _ => Vec::new(),
        }
    }

    #[cfg(test)]
    pub fn menu_names(&self) -> Vec<String> {
        match self.over_all.as_ref().map(|over| &over.what) {
            Some(What::Menu(menu)) => menu.rows.iter().map(|r| r.name.clone()).collect(),
            _ => Vec::new(),
        }
    }

    pub(super) fn has_tracks(&self) -> bool {
        self.over_all.as_ref().is_some_and(|over| matches!(over.what, What::Tracks(_)))
    }

    /// What is open, and under it what a click beside it falls on.
    pub(super) fn over_layer(&mut self, fit: &Fit, window: &Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let (right, at) = self.over_all.as_ref().map(|over| (over.right, over.at))?;
        let (panel, width) = match &self.over_all.as_ref()?.what {
            What::Menu(_) => self.menu_panel(fit, cx)?,
            What::Tracks(_) => self.tracks_panel(fit, window, cx)?,
        };
        // Beside the playback info, where there is room.
        let first = if self.has_tracks() && self.free.left + width + fit.gutter <= fit.width { self.free.left.max(fit.gutter) } else { fit.gutter };
        // What the playback info opens ends where that does.
        let side = if self.over_all.as_ref()?.from == "info" { fit.edge() } else { fit.gutter };
        let right = if self.tracks_aside() { fit.width } else { right };
        let left = (right - width).min(fit.width - width - side).max(first.min(first - fit.gutter + side));
        let (foot, height) = room(fit);
        // (The button of the group is at the top there, and its menu hangs from it.)
        let hangs = (self.over_all.as_ref()?.from == "together" && !fit.has_head()).then(|| fit.button() + 14.);
        let panel = div().w(px(width)).flex().flex_col().child(panel);
        let beside = div()
            .id("beside")
            .absolute()
            .size_full()
            .occlude()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|this, _, window, cx| this.close_menu(window, cx)));
        Some(match (at, hangs) {
            (None, Some(top)) => beside.child(panel.absolute().left(px(left)).top(px(top)).max_h(px((fit.height - top - 8.).max(0.)))),
            (None, None) => beside.child(panel.absolute().left(px(left)).bottom(px(foot)).max_h(px(height))),
            // Down and to the right of the pointer, and where that has no room as far up and to the
            // left as it must.
            (Some(at), _) => beside
                .on_mouse_down(MouseButton::Right, cx.listener(|this, _, window, cx| this.close_menu(window, cx)))
                .child(anchored().position(at).snap_to_window_with_margin(px(8.)).child(panel.max_h(px(fit.height - 16.)))),
        })
    }
}
