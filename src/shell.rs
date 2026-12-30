//! The window: title bar, rail, and the panel the pages are shown in.

use std::sync::Arc;

use essefin_engine::jellyfin::connection::{ErrorKind, ServerInfo};
use essefin_engine::jellyfin::images::user_image_url;
use essefin_engine::jellyfin::route::Route;
use essefin_engine::jellyfin::session::Session;
use essefin_engine::jellyfin::sign_in::{SignIn, SignInState};
use essefin_engine::settings::app::AppSettings;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Icon, Sizable as _, TitleBar, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::look::material::{self, DISPLAY_FONT, Material as _, Palette};
use crate::look::pictures::{Gallery, Source, picture};
use crate::look::scroll::Momentum;
use crate::look::widgets::{PANEL_CORNER, corner_cover, empty_state, headline, page_header};
use crate::pages::servers::{List, Servers};
use crate::pages::sign_in::{Desk, Login, cannot_connect};
use crate::places::{FAVOURITES, HOME, Places};
use crate::words::tr;

actions!(essefin, [GoBack, ToggleFullscreen]);

const RAIL: Pixels = px(88.);

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("escape", GoBack, Some("Shell && !Input")),
        KeyBinding::new("alt-left", GoBack, Some("Shell")),
        KeyBinding::new("f11", ToggleFullscreen, Some("Shell")),
    ]);
}

/// What the window is for right now.
enum Stage {
    Starting,
    Servers(Entity<Servers>),
    Login(Entity<Login>),
    CannotConnect(Box<ServerInfo>, ErrorKind),
    SignedIn(Arc<Session>),
}

pub struct Shell {
    settings: AppSettings,
    sign_in: SignIn,
    stage: Stage,
    places: Places,
    focus: FocusHandle,
    momentum: Momentum,
    _following: Task<()>,
}

impl Shell {
    pub fn new(settings: AppSettings, sign_in: SignIn, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Gallery::until_closed(cx);
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let mut state = sign_in.watch();
        let _following = cx.spawn_in(window, async move |this, cx| {
            loop {
                let now = state.borrow_and_update().clone();
                if this.update_in(cx, |this, window, cx| this.follow(now, window, cx)).is_err() {
                    break;
                }
                if state.changed().await.is_err() {
                    break;
                }
            }
        });
        sign_in.start();
        let (places, momentum) = (Places::default(), Momentum::default());
        Self { settings, sign_in, stage: Stage::Starting, places, focus, momentum, _following }
    }

    /// Shows what the sign-in service says. A page that is there already stays, with what was
    /// typed into it.
    fn follow(&mut self, state: SignInState, window: &mut Window, cx: &mut Context<Self>) {
        let stage = match (state, &self.stage) {
            (SignInState::Starting, _) => Stage::Starting,
            (SignInState::Servers { saved, found, busy, problem }, stage) => {
                let list = List { saved, found, busy, problem };
                if let Stage::Servers(page) = stage {
                    return page.update(cx, |page, cx| page.show(list, cx));
                }
                let sign_in = self.sign_in.clone();
                Stage::Servers(cx.new(|cx| Servers::new(sign_in, list, window, cx)))
            }
            (SignInState::Login { server, users, disclaimer, quick_connect, busy, problem }, stage) => {
                let desk = Desk { server, users, disclaimer, quick_connect, busy, problem };
                match stage {
                    Stage::Login(page) if page.read(cx).server().id == desk.server.id => {
                        return page.update(cx, |page, cx| page.show(desk, window, cx));
                    }
                    _ => {
                        let (sign_in, remember) = (self.sign_in.clone(), self.settings.enable_auto_login());
                        Stage::Login(cx.new(|cx| Login::new(sign_in, desk, remember, window, cx)))
                    }
                }
            }
            (SignInState::CannotConnect { server, kind }, _) => Stage::CannotConnect(Box::new(server), kind),
            (SignInState::SignedIn(session), _) => {
                self.places = Places::default();
                Stage::SignedIn(session)
            }
        };
        self.stage = stage;
        self.shown_afresh(cx);
    }

    pub fn go(&mut self, to: Route, cx: &mut Context<Self>) {
        if self.places.go(to) {
            self.shown_afresh(cx);
        }
    }

    pub fn back(&mut self, cx: &mut Context<Self>) {
        match &self.stage {
            Stage::SignedIn(_) if self.places.back() => self.shown_afresh(cx),
            Stage::Login(page) if page.read(cx).waits_for_code() => self.sign_in.cancel_quick_connect(),
            Stage::Login(_) | Stage::CannotConnect(..) => self.sign_in.show_servers(),
            _ => {}
        }
    }

    fn shown_afresh(&mut self, cx: &mut Context<Self>) {
        // What still coasts belongs to the page before.
        self.momentum.stop();
        cx.notify();
    }

    fn title_bar(&self, p: Palette) -> impl IntoElement {
        let account = match &self.stage {
            Stage::SignedIn(session) => Some(self.account(session, p)),
            _ => None,
        };
        TitleBar::new().h(px(52.)).child(
            h_flex()
                .w_full()
                .min_w_0()
                .items_center()
                .gap_2()
                .child(
                    h_flex()
                        .flex_1()
                        .gap_2()
                        .items_center()
                        .font_family(DISPLAY_FONT)
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(logo(px(26.), p))
                        .child("esseFiN"),
                )
                // Around the button, not on it: that would keep the clicks from its menu.
                .children(account.map(|account| div().pr_2().occlude().child(account))),
        )
    }

    /// Who is signed in, and the way out.
    fn account(&self, session: &Session, p: Palette) -> impl IntoElement + use<> {
        const FACE: Pixels = px(32.);
        let user = &session.user;
        let url = user.id.as_deref().and_then(|id| user_image_url(&session.client, id, user.primary_image_tag.as_deref()));
        let source = url.map(|url| Source { client: session.client.clone(), url, width: 64 });
        let name: SharedString = user.name.clone().unwrap_or_default().into();
        let server: SharedString = session.server.name.clone().into();
        let sign_in = self.sign_in.clone();
        Button::new("account")
            .ghost()
            .rounded(ButtonRounded::Size(FACE))
            .tooltip(name.clone())
            .p_0()
            .size(FACE)
            .child(
                div()
                    .relative()
                    .size(FACE)
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .overflow_hidden()
                    .bg(p.secondary_container)
                    .child(Icon::new(Lucide::UserRound).with_size(px(16.)).text_color(p.on_secondary_container))
                    .children(source.map(|s| div().absolute().size_full().child(picture(Some(s), None).corners(FACE / 2.)))),
            )
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                let (change, out) = (sign_in.clone(), sign_in.clone());
                menu.min_w(px(200.))
                    .label(name.clone())
                    .label(server.clone())
                    .separator()
                    .item(PopupMenuItem::new(tr("ButtonChangeServer")).icon(Icon::new(Lucide::Server)).on_click(move |_, _, _| change.show_servers()))
                    .item(PopupMenuItem::new(tr("ButtonSignOut")).icon(Icon::new(Lucide::LogOut)).on_click(move |_, _, _| out.sign_out()))
            })
    }

    fn rail(&self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let tabs = [("home", tr("Home"), Lucide::House, HOME), ("favourites", tr("Favorites"), Lucide::Heart, FAVOURITES)];
        v_flex().w(RAIL).h_full().flex_none().items_center().pt_3().gap_4().children(tabs.into_iter().map(
            |(id, label, icon, route)| {
                let selected = *self.places.now() == route;
                let fg = if selected { p.on_secondary_container } else { p.on_surface_variant };
                v_flex()
                    .id(id)
                    .items_center()
                    .gap_1()
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| this.go(route.clone(), cx)))
                    .child(
                        div()
                            .w(px(56.))
                            .h(px(32.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .when(selected, |d| d.bg(p.secondary_container))
                            .when(!selected, |d| d.hover(|s| s.bg(p.hover())))
                            .child(Icon::new(icon).with_size(px(22.)).text_color(fg)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_weight(if selected { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                            .text_color(if selected { p.on_surface } else { p.on_surface_variant })
                            .child(label),
                    )
            },
        ))
    }

    fn page(&self, p: Palette) -> AnyElement {
        match &self.stage {
            Stage::Starting => v_flex().flex_1().items_center().justify_center().child(Spinner::new().large()).into_any_element(),
            Stage::Servers(page) => page.clone().into_any_element(),
            Stage::Login(page) => page.clone().into_any_element(),
            Stage::CannotConnect(server, kind) => cannot_connect(&self.sign_in, server, *kind, p).into_any_element(),
            Stage::SignedIn(_) => self.place(p).into_any_element(),
        }
    }

    fn place(&self, p: Palette) -> impl IntoElement {
        let (title, icon) = match self.places.now() {
            Route::Home { tab: 1 } => (tr("Favorites"), Lucide::Heart),
            _ => (tr("Home"), Lucide::House),
        };
        v_flex()
            .flex_1()
            .min_h_0()
            .child(page_header(headline(title), "", p))
            .child(empty_state(icon, &tr("MessageNotBuiltYet"), "This page comes with one of the next steps.", p))
    }
}

/// Until esseFiN has a mark of its own.
fn logo(size: Pixels, p: Palette) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(size)
        .rounded(size * 0.28)
        .bg(p.primary)
        .child(Icon::new(Lucide::Clapperboard).with_size(size * 0.62).text_color(p.surface))
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // A colour scheme change fades in over a few frames.
        if material::animate(cx) {
            window.request_animation_frame();
        }
        Gallery::redrawn(cx);
        let p = cx.m3();
        let inside = matches!(self.stage, Stage::SignedIn(_));
        // Shortcuts need focus somewhere inside the window.
        if window.focused(cx).is_none() {
            self.focus.focus(window, cx);
        }
        v_flex()
            .relative()
            .key_context("Shell")
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &GoBack, _, cx| this.back(cx)))
            .on_action(|_: &ToggleFullscreen, window, _| window.toggle_fullscreen())
            .on_mouse_down(MouseButton::Navigate(NavigationDirection::Back), cx.listener(|this, _, _, cx| this.back(cx)))
            .size_full()
            .bg(p.surface_container)
            .text_color(p.on_surface)
            // First, so that it sees scrolling before the lists do.
            .child(self.momentum.catcher())
            .child(self.title_bar(p))
            .child(
                h_flex().flex_1().min_h_0().pb_3().when(inside, |d| d.child(self.rail(p, cx))).child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .mr_3()
                        .when(!inside, |d| d.ml_3())
                        .relative()
                        .rounded(PANEL_CORNER)
                        .bg(p.surface)
                        .overflow_hidden()
                        .child(self.page(p))
                        .child(corner_cover(false, PANEL_CORNER, p.surface_container))
                        .child(corner_cover(true, PANEL_CORNER, p.surface_container)),
                ),
            )
    }
}
