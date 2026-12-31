//! Which server: the saved ones, those the network answers with, and a field for any other.

use essefin_engine::jellyfin::connection::ServerInfo;
use essefin_engine::jellyfin::sign_in::{Problem, SignIn};
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::{field, problem_line};
use crate::look::mark::large_mark;
use crate::look::material::{Material as _, Palette};
use crate::look::widgets::{headline, scroll_page, section};
use crate::words::tr;

/// What the service says about them.
#[derive(Default)]
pub struct List {
    pub saved: Vec<ServerInfo>,
    pub found: Vec<ServerInfo>,
    pub busy: bool,
    pub problem: Option<Problem>,
}

pub struct Servers {
    sign_in: SignIn,
    list: List,
    address: Entity<InputState>,
    /// The server that was chosen last; without one it was the field.
    tried: Option<String>,
    /// Asked once whether to forget this one.
    forgetting: Option<String>,
    scroll: ScrollHandle,
    _typed: Subscription,
}

impl Servers {
    pub fn new(sign_in: SignIn, list: List, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let address = cx.new(|cx| InputState::new(window, cx).placeholder(tr("LabelServerHostHelp")));
        let _typed = cx.subscribe(&address, |this, _, event: &InputEvent, cx| match event {
            InputEvent::PressEnter { .. } => this.connect(cx),
            // What was wrong is about what was there before.
            InputEvent::Change if this.tried.is_none() => {
                this.list.problem = None;
                cx.notify();
            }
            InputEvent::Change => cx.notify(),
            _ => {}
        });
        if list.saved.is_empty() {
            address.update(cx, |address, cx| address.focus(window, cx));
        }
        Self { sign_in, list, address, tried: None, forgetting: None, scroll: ScrollHandle::new(), _typed }
    }

    pub fn show(&mut self, list: List, cx: &mut Context<Self>) {
        self.list = list;
        cx.notify();
    }

    pub fn busy(&self) -> bool {
        self.list.busy
    }

    fn connect(&mut self, cx: &mut Context<Self>) {
        let address = self.address.read(cx).value().trim().to_owned();
        if !address.is_empty() && !self.list.busy {
            self.tried = None;
            self.sign_in.add_server(&address);
        }
    }

    fn row(&self, server: &ServerInfo, saved: bool, p: Palette, cx: &mut Context<Self>) -> Div {
        let id = server.id.clone();
        let (confirming, tried) = (self.forgetting.as_ref() == Some(&id), self.tried.as_ref() == Some(&id));
        let forget = saved.then(|| {
            let button = Button::new(SharedString::from(format!("forget-{id}")))
                .rounded(ButtonRounded::Size(px(20.)))
                .label(tr(if confirming { "ForgetServerConfirm" } else { "ForgetServer" }))
                .disabled(self.list.busy);
            let button = if confirming { button.danger() } else { button.ghost() };
            let id = id.clone();
            button.on_click(cx.listener(move |this, _, _, cx| {
                if this.forgetting.take().as_ref() == Some(&id) {
                    this.sign_in.forget_server(&id);
                } else {
                    this.forgetting = Some(id.clone());
                }
                cx.notify();
            }))
        });
        let name = if server.name.is_empty() { server.display_address().unwrap_or_default() } else { &server.name };
        h_flex()
            .gap_2()
            .pr_4()
            .rounded(px(16.))
            .bg(p.surface_container_low)
            .child(
                h_flex()
                    .id(SharedString::from(format!("server-{id}")))
                    .flex_1()
                    .min_w_0()
                    .gap_4()
                    .p_4()
                    .rounded(px(16.))
                    .when(!self.list.busy, |d| {
                        d.cursor_pointer().hover(|s| s.bg(p.hover())).on_click(cx.listener(move |this, _, _, cx| {
                            this.tried = Some(id.clone());
                            this.forgetting = None;
                            this.sign_in.choose_server(&id);
                            cx.notify();
                        }))
                    })
                    .child(
                        div()
                            .size(px(40.))
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(p.secondary_container)
                            .child(Icon::new(Lucide::Server).small().text_color(p.on_secondary_container)),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_sm().font_weight(FontWeight::MEDIUM).truncate().child(name.to_owned()))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(p.on_surface_variant)
                                    .truncate()
                                    .child(server.display_address().unwrap_or_default().to_owned()),
                            )
                            .children(self.list.problem.filter(|_| tried).map(|problem| problem_line(problem, p))),
                    ),
            )
            .children(forget)
    }
}

impl Render for Servers {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (p, busy) = (cx.m3(), self.list.busy);
        let empty = self.address.read(cx).value().trim().is_empty();
        let saved: Vec<_> = self.list.saved.iter().map(|s| self.row(s, true, p, cx)).collect();
        let found: Vec<_> = self.list.found.iter().map(|s| self.row(s, false, p, cx)).collect();
        let about_field = self.list.problem.filter(|_| self.tried.is_none());
        scroll_page("servers", &self.scroll).child(
            v_flex()
                .w_full()
                .max_w(px(640.))
                .mx_auto()
                .gap_8()
                .child(v_flex().gap_5().child(large_mark(px(72.), window)).child(headline(tr("ChooseServer"))))
                .when(!saved.is_empty(), |d| d.child(v_flex().gap_2().children(saved)))
                .when(!found.is_empty(), |d| d.child(section(tr("FoundOnNetwork"), v_flex().gap_2().children(found))))
                .child(
                    v_flex()
                        .p_5()
                        .gap_4()
                        .rounded(px(16.))
                        .bg(p.surface_container_low)
                        .child(field(tr("LabelServerHost"), Input::new(&self.address).disabled(busy), p))
                        .children(about_field.map(|problem| problem_line(problem, p)))
                        .child(
                            h_flex().justify_end().child(
                                Button::new("connect")
                                    .primary()
                                    .rounded(ButtonRounded::Size(px(20.)))
                                    .label(tr("Connect"))
                                    .loading(busy)
                                    .disabled(busy || empty)
                                    .on_click(cx.listener(|this, _, _, cx| this.connect(cx))),
                            ),
                        ),
                ),
        )
    }
}
