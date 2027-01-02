//! Who is watching: users with their pictures, a name and a password, or Quick Connect.

use std::cell::Cell;
use std::rc::Rc;

use essefin_engine::api::Client;
use essefin_engine::api::models::UserDto;
use essefin_engine::jellyfin::connection::{ErrorKind, ServerInfo};
use essefin_engine::jellyfin::images::user_image_url;
use essefin_engine::jellyfin::sign_in::{Problem, QuickConnect, SignIn};
use essefin_engine::text::plain_text;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::{field, problem_line};
use crate::look::mark::large_mark;
use crate::look::material::{DISPLAY_FONT, Material as _, Palette};
use crate::look::pictures::{Gallery, Source, picture};
use crate::look::widgets::{empty_state, headline_text, scroll_page};
use crate::words::{tr, tr_with};

const FACE: Pixels = px(96.);

/// What the service says about the page.
pub struct Desk {
    pub server: ServerInfo,
    pub users: Vec<UserDto>,
    pub disclaimer: Option<String>,
    pub quick_connect: QuickConnect,
    pub busy: bool,
    pub problem: Option<Problem>,
}

/// What a click on a user does.
#[derive(Debug, PartialEq)]
enum WayIn {
    /// There is no password.
    AtOnce,
    Password,
}

fn way_in(user: &UserDto) -> WayIn {
    if user.has_password == Some(false) { WayIn::AtOnce } else { WayIn::Password }
}

/// The size of the window, and whether the fields and whether a code are there.
type Held = (Size<Pixels>, bool, bool);

pub struct Login {
    sign_in: SignIn,
    desk: Desk,
    client: Option<Client>,
    /// The fields instead of the users.
    typing: bool,
    remember: bool,
    /// A password was sent, and there is no answer yet.
    tried: bool,
    user: Entity<InputState>,
    password: Entity<InputState>,
    scroll: ScrollHandle,
    /// How much is free above it in a window of this size, with the fields or without them.
    held: Rc<Cell<Option<(Held, Pixels)>>>,
    _typed: [Subscription; 2],
}

impl Login {
    pub fn new(sign_in: SignIn, desk: Desk, remember: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Gallery::until_closed(cx);
        let user = cx.new(|cx| InputState::new(window, cx).placeholder(tr("LabelUsername")));
        let password = cx.new(|cx| InputState::new(window, cx).placeholder(tr("LabelPassword")).masked(true));
        let typed = |this: &mut Self, _: Entity<InputState>, event: &InputEvent, cx: &mut Context<Self>| match event {
            InputEvent::PressEnter { .. } => this.submit(cx),
            InputEvent::Change => cx.notify(),
            _ => {}
        };
        let _typed = [cx.subscribe(&user, typed), cx.subscribe(&password, typed)];
        let client = sign_in.client(&desk.server);
        let scroll = ScrollHandle::new();
        let mut this = Self { sign_in, desk, client, typing: false, remember, tried: false, user, password, scroll, held: Rc::default(), _typed };
        this.begin(window, cx);
        this
    }

    /// Without users to choose from the fields are all there is: the name can be typed at once.
    fn begin(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.typing && self.desk.users.is_empty() && !self.desk.busy && self.desk.problem.is_none() {
            self.typing = true;
            self.user.update(cx, |user, cx| user.focus(window, cx));
        }
    }

    pub fn server(&self) -> &ServerInfo {
        &self.desk.server
    }

    pub fn waits_for_code(&self) -> bool {
        matches!(self.desk.quick_connect, QuickConnect::Waiting { .. })
    }

    pub fn show(&mut self, desk: Desk, window: &mut Window, cx: &mut Context<Self>) {
        // It cannot be seen, so whoever mistyped it starts afresh.
        if desk.problem == Some(Problem::WrongPassword) && std::mem::take(&mut self.tried) {
            self.password.update(cx, |password, cx| {
                password.set_value("", window, cx);
                password.focus(window, cx);
            });
        }
        self.desk = desk;
        self.begin(window, cx);
        cx.notify();
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let user = self.user.read(cx).value().trim().to_owned();
        if !user.is_empty() && !self.desk.busy {
            let password = self.password.read(cx).value();
            self.tried = true;
            self.sign_in.password(&user, &password, self.remember);
        }
    }

    fn choose(&mut self, user: &UserDto, window: &mut Window, cx: &mut Context<Self>) {
        let name = user.name.clone().unwrap_or_default();
        if way_in(user) == WayIn::AtOnce {
            return self.sign_in.password(&name, "", self.remember);
        }
        self.typing = true;
        self.user.update(cx, |field, cx| field.set_value(name, window, cx));
        self.password.update(cx, |field, cx| {
            field.set_value("", window, cx);
            field.focus(window, cx);
        });
        cx.notify();
    }

    fn faces(&self, p: Palette, cx: &mut Context<Self>) -> Div {
        h_flex().flex_wrap().justify_center().gap_6().children(self.desk.users.iter().enumerate().map(|(n, user)| {
            let source = self.client.as_ref().and_then(|client| {
                let url = user_image_url(client, user.id.as_deref()?, user.primary_image_tag.as_deref())?;
                Some(Source { client: client.clone(), url, width: 192 })
            });
            let chosen = user.clone();
            v_flex()
                .id(("user", n))
                .w(px(120.))
                .gap_2()
                .items_center()
                .when(!self.desk.busy, |d| {
                    d.cursor_pointer().on_click(cx.listener(move |this, _, window, cx| this.choose(&chosen, window, cx)))
                })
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
                        .hover(|s| s.opacity(0.85))
                        .child(Icon::new(Lucide::UserRound).with_size(px(40.)).text_color(p.on_secondary_container))
                        .children(source.map(|s| div().absolute().size_full().child(picture(Some(s), None).corners(FACE / 2.)))),
                )
                .child(
                    div()
                        .max_w_full()
                        .truncate()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .child(user.name.clone().unwrap_or_default()),
                )
        }))
    }

    fn fields(&self, p: Palette, cx: &mut Context<Self>) -> Div {
        let busy = self.desk.busy;
        let empty = self.user.read(cx).value().trim().is_empty();
        v_flex()
            .gap_4()
            .child(field(tr("LabelUsername"), Input::new(&self.user).disabled(busy), p).id("sign-in-user").test_support())
            .child(field(tr("LabelPassword"), Input::new(&self.password).mask_toggle().disabled(busy), p))
            .children(self.desk.problem.map(|problem| problem_line(problem, p)))
            .child(
                h_flex()
                    .justify_between()
                    .child(
                        Checkbox::new("remember")
                            .label(tr("RememberMe"))
                            .checked(self.remember)
                            .on_click(cx.listener(|this, on: &bool, _, cx| {
                                this.remember = *on;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("sign-in")
                            .primary()
                            .rounded(ButtonRounded::Size(px(20.)))
                            .label(tr("ButtonSignIn"))
                            .loading(busy)
                            .disabled(busy || empty)
                            .on_click(cx.listener(|this, _, _, cx| this.submit(cx))),
                    ),
            )
    }

    fn code(&self, code: &str, p: Palette, cx: &mut Context<Self>) -> Div {
        v_flex()
            .gap_4()
            .items_center()
            .child(div().font_family(DISPLAY_FONT).text_size(px(32.)).line_height(px(40.)).child(code.to_owned()))
            .child(div().text_sm().text_center().text_color(p.on_surface_variant).child(tr("QuickConnectEnterCode")))
            .child(
                Button::new("cancel-code")
                    .ghost()
                    .rounded(ButtonRounded::Size(px(20.)))
                    .label(tr("ButtonCancel"))
                    .on_click(cx.listener(|this, _, _, _| this.sign_in.cancel_quick_connect())),
            )
    }

    /// The other ways to get on, under the main one.
    fn others(&self, typing: bool, cx: &mut Context<Self>) -> Div {
        let busy = self.desk.busy;
        let button = |id: &'static str, key: &str| {
            Button::new(id).ghost().rounded(ButtonRounded::Size(px(20.))).label(tr(key)).disabled(busy)
        };
        h_flex()
            .flex_wrap()
            .justify_center()
            .gap_2()
            .when(self.desk.quick_connect == QuickConnect::Offered, |d| {
                d.child(button("quick-connect", "ButtonUseQuickConnect").on_click(cx.listener(|this, _, _, _| this.sign_in.quick_connect(this.remember))))
            })
            .when(!self.desk.users.is_empty(), |d| {
                let key = if typing { "ShowUsers" } else { "ButtonManualLogin" };
                d.child(button("typing", key).on_click(cx.listener(|this, _, window, cx| {
                    this.typing = !this.typing;
                    if this.typing {
                        this.user.update(cx, |user, cx| user.focus(window, cx));
                    }
                    cx.notify();
                })))
            })
            .child(button("other-server", "OtherServer").on_click(cx.listener(|this, _, _, _| this.sign_in.show_servers())))
    }
}

impl Render for Login {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        Gallery::redrawn(cx);
        let p = cx.m3();
        let typing = self.typing || self.desk.users.is_empty();
        let main = match &self.desk.quick_connect {
            QuickConnect::Waiting { code } => self.code(code, p, cx),
            _ if typing => self.fields(p, cx),
            _ => v_flex().gap_4().items_center().child(self.faces(p, cx)).children(self.desk.problem.map(|problem| problem_line(problem, p))),
        };
        let waiting = self.waits_for_code();
        let name = if self.desk.server.name.is_empty() { self.desk.server.display_address().unwrap_or_default() } else { &self.desk.server.name };
        let disclaimer = self.desk.disclaimer.as_deref().map(plain_text).filter(|text| !text.trim().is_empty());
        // In the middle at first. What the server says later stands under what is there, and moves
        // nothing: somebody may be typing.
        let (now, held) = ((window.viewport_size(), typing, waiting), self.held.clone());
        let above = held.get().filter(|(of, _)| *of == now).map(|(_, above)| above);
        scroll_page("sign-in", &self.scroll).child(
            v_flex()
                .flex_1()
                .w_full()
                .on_children_prepainted(move |parts, _, _| held.set(Some((now, parts[0].size.height))))
                .child(div().map(|d| if let Some(above) = above { d.flex_none().h(above) } else { d.flex_1() }))
                .child(
                    v_flex()
                        .flex_none()
                        .w_full()
                        .max_w(if typing || waiting { px(400.) } else { px(640.) })
                        .mx_auto()
                        .gap_8()
                        .child(
                            v_flex().items_center().gap_1().child(large_mark(px(72.), window).pb_4()).child(headline_text(tr_with("SignInTo", &[name]).to_string())).child(
                                div()
                                    .text_sm()
                                    .text_color(p.on_surface_variant)
                                    .child(self.desk.server.display_address().unwrap_or_default().to_owned()),
                            ),
                        )
                        .child(main)
                        .when(!waiting, |d| d.child(self.others(typing, cx)))
                        .children(disclaimer.map(|text| div().id("disclaimer").test_support().text_xs().text_center().text_color(p.on_surface_variant).child(text))),
                )
                .child(div().flex_1()),
        )
    }
}

/// In place of any page: the server used last does not answer, or is another one.
pub fn cannot_connect(sign_in: &SignIn, server: &ServerInfo, kind: ErrorKind, p: Palette) -> Div {
    let (title, text) = match kind {
        ErrorKind::Mismatch => ("HeaderServerMismatch", "MessageServerMismatch"),
        ErrorKind::UpdateNeeded => ("HeaderUpdateRequired", "MessageServerTooOld"),
        ErrorKind::Unavailable => ("HeaderServerUnavailable", "MessageUnableToConnectToServer"),
    };
    let button = |id: &'static str, key: &str| Button::new(id).rounded(ButtonRounded::Size(px(20.))).label(tr(key));
    let (again, other, anyway) = (sign_in.clone(), sign_in.clone(), sign_in.clone());
    let name = [server.name.as_str(), server.display_address().unwrap_or_default()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
    v_flex()
        .flex_1()
        .items_center()
        .justify_center()
        .pb_8()
        .child(empty_state(Lucide::ServerOff, &tr(title), &tr(text), p).flex_none())
        .child(div().pb_6().text_sm().text_color(p.on_surface_variant).child(name))
        .child(
            h_flex()
                .gap_2()
                .child(button("other-server", "OtherServer").outline().on_click(move |_, _, _| other.show_servers()))
                .when(kind == ErrorKind::Mismatch, |d| {
                    d.child(button("anyway", "ConnectAnyway").outline().on_click(move |_, _, _| anyway.connect_anyway()))
                })
                .child(button("again", "Retry").primary().on_click(move |_, _, _| again.try_again())),
        )
}

#[cfg(test)]
mod tests {
    use super::{UserDto, WayIn, way_in};

    /// Older servers leave the question out: then a password is asked for, and may be left empty.
    #[test]
    fn only_a_user_without_a_password_is_signed_in_by_a_click() {
        let user = |has_password| UserDto { has_password, ..Default::default() };
        assert_eq!(way_in(&user(Some(false))), WayIn::AtOnce);
        assert_eq!(way_in(&user(Some(true))), WayIn::Password);
        assert_eq!(way_in(&user(None)), WayIn::Password);
    }
}
