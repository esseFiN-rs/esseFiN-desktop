//! The menu of an item, wherever a card, a row or a button opens it, and what comes of a choice:
//! questions, notes, media information. One for the whole window.

use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use essefin_engine::api::models::{BaseItemDto, MediaSourceInfo};
use essefin_engine::jellyfin::item_menu::media_info::{Block, blocks};
use essefin_engine::jellyfin::item_menu::{self, Action, Chosen, Delete, Entry, Env, Options, Refresh, RefreshMode, State};
use essefin_engine::jellyfin::marks::MarkEvent;
use essefin_engine::jellyfin::session::Session;
use essefin_engine::jellyfin::start::Remembered as _;
use essefin_engine::runtime;
use essefin_engine::video::player::Player;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::component::radio::Radio;
use gpui_kit::component::{Disableable as _, Icon, Sizable as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::{Said, clicked};
use crate::look::material::Material as _;
use crate::look::wait;
use crate::look::widgets::scroll_page;
use crate::notes::{self, Note};
use crate::words::{TEXTS, tr, tr_with};

pub mod adding;
#[cfg(test)]
mod tests;

use adding::{AddDialog, Put, ToAdd};

/// So long can something be taken back, or opened from where it is said.
const TO_UNDO: Duration = Duration::from_secs(6);

/// Begins to select several items on the page that opened the menu.
pub type Select = Rc<dyn Fn(&mut Window, &mut App)>;

/// A page wants the menu of an item.
#[derive(Clone)]
pub struct Asked {
    pub item: BaseItemDto,
    pub options: Options,
    pub at: Point<Pixels>,
    pub select: Option<Select>,
}

pub struct ItemMenus {
    session: Arc<Session>,
    player: Player,
    open: Option<Open>,
    _asking: Task<()>,
    _marks: Task<()>,
}

struct Open {
    at: Point<Pixels>,
    menu: Entity<PopupMenu>,
    /// What had the keys before.
    behind: Option<WeakFocusHandle>,
    _closing: Subscription,
}

impl EventEmitter<Said> for ItemMenus {}

/// Something to be read for a moment, also over a video.
impl EventEmitter<Note> for ItemMenus {}

fn icon(action: Action) -> Lucide {
    use Action::*;
    match action {
        Resume | PlayAllFromHere => Lucide::Play,
        PlayFromBeginning => Lucide::RotateCcw,
        MarkPlayed => Lucide::Check,
        MarkUnplayed | StopPlayback => Lucide::X,
        MarkEarlier => Lucide::CheckCheck,
        Favorite | Unfavorite => Lucide::Heart,
        GoToSeries | GoToSeason => Lucide::Tv,
        Reveal => Lucide::Eye,
        RemoveFromResume | RemoveFromPlaylist | RemoveFromCollection | CancelTimer | CancelSeriesTimer => Lucide::CircleMinus,
        ForgetShow => Lucide::Undo2,
        ClearQueue => Lucide::ListX,
        Queue => Lucide::ListPlus,
        AddToCollection => Lucide::LibraryBig,
        AddToPlaylist => Lucide::ListVideo,
        QueueNext => Lucide::ListStart,
        Shuffle => Lucide::Shuffle,
        InstantMix => Lucide::Sparkles,
        Select => Lucide::CircleCheck,
        DownloadAll | Download => Lucide::Download,
        CopyStream | Share => Lucide::Copy,
        HideDiscord => Lucide::EyeOff,
        ShowDiscord => Lucide::Eye,
        Delete => Lucide::Trash,
        EditPlaylist | Edit | Identify => Lucide::Pencil,
        EditImages => Lucide::Images,
        EditSubtitles => Lucide::Captions,
        EditLyrics | Lyrics | Artist => Lucide::MicVocal,
        MoreMediaInfo => Lucide::Info,
        Record => Lucide::Radio,
        Refresh => Lucide::RefreshCw,
        MoveToTop => Lucide::ArrowUpToLine,
        MoveToBottom => Lucide::ArrowDownToLine,
        Album => Lucide::Disc3,
    }
}

/// What is said of an address that was copied. `secret`: whoever has it can act as this user.
fn copied(secret: bool) -> &'static str {
    if secret { "CopyStreamURLHoldsSignIn" } else { "LinkCopied" }
}

/// What can be done now or once the server is back. What comes with a later stage is not offered.
fn offered(groups: &[Vec<Entry>]) -> Vec<Vec<Entry>> {
    let there = |group: &Vec<Entry>| group.iter().filter(|e| !matches!(e.state, State::Later(_))).cloned().collect::<Vec<_>>();
    groups.iter().map(there).filter(|g| !g.is_empty()).collect()
}

impl ItemMenus {
    pub fn new(session: Arc<Session>, player: Player, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut events = session.marks.events();
        let _marks = cx.spawn_in(window, async move |this, cx| {
            use tokio::sync::broadcast::error::RecvError;
            loop {
                match events.recv().await {
                    Ok(event) => {
                        if this.update_in(cx, |this, window, cx| this.told(event, window, cx)).is_err() {
                            break;
                        }
                    }
                    Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => break,
                }
            }
        });
        Self { session, player, open: None, _asking: Task::ready(()), _marks }
    }

    /// The menu comes within 150 ms, with what is known by then.
    pub fn ask(&mut self, asked: Asked, window: &mut Window, cx: &mut Context<Self>) {
        let env = Env {
            playing: self.player.watch().borrow().playing.is_some(),
            remembered: self.player.memories().show(&asked.item).is_some(),
            sharing: true,
            adds: true,
            ..Default::default()
        };
        let Asked { item, options, at, select } = asked;
        let session = self.session.clone();
        let menu = runtime::handle().spawn(async move { item_menu::open(session, item, options, &env).await });
        self._asking = cx.spawn_in(window, async move |this, cx| {
            let Ok(menu) = menu.await else { return };
            _ = this.update_in(cx, |this, window, cx| this.show(menu, at, select, window, cx));
        });
    }

    fn show(&mut self, menu: item_menu::Menu, at: Point<Pixels>, select: Option<Select>, window: &mut Window, cx: &mut Context<Self>) {
        let groups = offered(&menu.groups);
        if groups.is_empty() {
            return;
        }
        let behind = match self.open.take() {
            Some(open) => open.behind,
            None => window.focused(cx).map(|f| f.downgrade()),
        };
        let (menu, this) = (Rc::new(menu), cx.weak_entity());
        let locale = TEXTS.datetime_locale();
        let many: usize = groups.iter().map(Vec::len).sum();
        let popup = PopupMenu::build(window, cx, move |mut popup, _, _| {
            popup = popup.min_w(px(220.)).max_h(px(560.)).scrollable(many > 14);
            for (n, group) in groups.into_iter().enumerate() {
                if n > 0 {
                    popup = popup.separator();
                }
                for entry in group {
                    let args = |key: &str, args: &[&str]| TEXTS.tr_args(key, args);
                    let (text, aside) = (SharedString::from(entry.text(&args, &locale)), entry.aside(&args).map(SharedString::from));
                    let (menu, this, select, action) = (menu.clone(), this.clone(), select.clone(), entry.action);
                    let name = text.clone();
                    let line = PopupMenuItem::element(move |_, cx| {
                        let aside = aside.clone().map(|aside| div().text_xs().text_color(cx.m3().on_surface_variant).child(aside));
                        h_flex().w_full().gap_4().justify_between().child(text.clone()).children(aside)
                    });
                    let line = line.accessibility_label(name).icon(Icon::new(icon(action))).disabled(entry.state != State::Ready);
                    let line = if action == Action::Delete { line.danger() } else { line };
                    popup = popup.item(line.on_click(move |_, window, cx| {
                        let (menu, select) = (menu.clone(), select.clone());
                        _ = this.update(cx, |this, cx| this.choose(menu, action, select, window, cx));
                    }));
                }
            }
            popup
        });
        let _closing = cx.subscribe_in(&popup, window, |this, _, _: &DismissEvent, window, cx| {
            if let Some(behind) = this.open.take().and_then(|open| open.behind).and_then(|f| f.upgrade()) {
                behind.focus(window, cx);
            }
            cx.notify();
        });
        popup.focus_handle(cx).focus(window, cx);
        self.open = Some(Open { at, menu: popup, behind, _closing });
        cx.notify();
    }

    fn choose(&mut self, menu: Rc<item_menu::Menu>, action: Action, select: Option<Select>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(adding) = menu.adding(action) {
            // (Not in this turn: the menu that goes gives the keys back, and the dialog has them after that.)
            return cx.spawn_in(window, async move |this, cx| {
                _ = this.update_in(cx, |this, window, cx| this.add(ToAdd { adding, done: Rc::new(|| ()) }, window, cx));
            })
            .detach();
        }
        let item = menu.item.clone();
        // (On the engine's threads: the choice may ask the server.)
        let asked = menu.as_ref().clone();
        let chosen = runtime::handle().spawn(async move { asked.choose(action).await });
        let on = clicked(&item);
        let done = cx.spawn_in(window, async move |this, cx| {
            let Ok(chosen) = chosen.await else { return };
            _ = this.update_in(cx, |this, window, cx| this.done(chosen, item, select, window, cx));
        });
        match action {
            Action::Resume | Action::PlayFromBeginning | Action::PlayAllFromHere | Action::Shuffle | Action::InstantMix => {
                wait::asks(on, done, cx);
                cx.emit(Said::Asks);
            }
            _ => done.detach(),
        }
    }

    fn done(&mut self, chosen: Chosen, item: BaseItemDto, select: Option<Select>, window: &mut Window, cx: &mut Context<Self>) {
        match chosen {
            Chosen::Done | Chosen::Nothing | Chosen::NotYet(_) => {}
            Chosen::Failed(key) => cx.emit(Note::error(tr(key))),
            Chosen::Play(start) => cx.emit(Said::Play(Box::new(start), clicked(&item))),
            Chosen::Open(route) => cx.emit(Said::Open(Box::new(route))),
            Chosen::Queue { item, next } => self.player.queue(vec![item], next),
            Chosen::StopPlayback => {
                wait::stops(cx);
                self.player.stop();
            }
            Chosen::ClearQueue => self.player.clear_queue(),
            Chosen::ForgetShow => self.player.forget_show(item),
            Chosen::Select => select.into_iter().for_each(|select| select(window, cx)),
            Chosen::Copy { text, secret } => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                cx.emit(Note::success(tr(copied(secret))));
            }
            Chosen::MediaInfo(versions) => self.media_info(&versions, window, cx),
            Chosen::AskDelete(delete) => self.ask_delete(delete, window, cx),
            Chosen::AskRefresh(refresh) => Self::ask_refresh(refresh, window, cx),
        }
    }

    // ------------------------------------------------------------ questions and notes

    fn ask_delete(&self, delete: Delete, window: &mut Window, cx: &mut Context<Self>) {
        let question = delete.question(&|key, args| TEXTS.tr_args(key, args));
        let this = cx.weak_entity();
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let (delete, this) = (delete.clone(), this.clone());
            dialog
                .title(question.title.clone())
                .description(question.text.clone())
                .ok_text(question.button.clone())
                .cancel_text(tr("ButtonCancel"))
                .show_cancel(true)
                .on_ok(move |_, _, cx| {
                    let done = runtime::handle().spawn(delete.clone().yes());
                    _ = this.update(cx, |_, cx| Self::say_failure(done, None, cx));
                    true
                })
        });
    }

    /// Asks where to put it. Where it is, the note leads to.
    pub fn add(&self, what: ToAdd, window: &mut Window, cx: &mut Context<Self>) {
        let playing = self.player.watch().borrow().playing.is_some();
        let dialog = AddDialog::open(what, self.session.client.clone(), playing, window, cx);
        cx.subscribe(&dialog, |_, _, put: &Put, cx| match put {
            Put::Added(added) => {
                let (this, route) = (cx.weak_entity(), added.route.clone());
                let show = move |_: &mut Window, cx: &mut App| {
                    _ = this.update(cx, |_, cx| cx.emit(Said::Open(Box::new(route.clone()))));
                };
                cx.emit(Note::success(tr_with(added.text_key, &[&added.name])).key("added").lasts(TO_UNDO).button("show-added", tr("FirstWordsShow"), show));
            }
            Put::Queue(items) => cx.emit(Said::Queue(items.clone())),
            Put::Failed(why) => cx.emit(Note::error(tr(why))),
        })
        .detach();
    }

    /// Says `text` when it is done, or why it is not.
    fn say_failure(done: tokio::task::JoinHandle<Result<(), item_menu::Failure>>, text: Option<&'static str>, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let said = match done.await {
                Ok(Ok(())) => text.map(|key| Note::info(tr(key))),
                Ok(Err(key)) => Some(Note::error(tr(key))),
                Err(_) => None,
            };
            if let Some(said) = said {
                _ = this.update(cx, |_, cx| cx.emit(said));
            }
        })
        .detach();
    }

    /// How the server is to look at it again.
    pub fn ask_refresh(refresh: Refresh, window: &mut Window, cx: &mut Context<Self>) {
        let ask = cx.new(|_| AskRefresh { mode: RefreshMode::default(), images: false, trickplay: false });
        let this = cx.weak_entity();
        window.open_dialog(cx, move |dialog, _, _| {
            let (ask, refresh, this) = (ask.clone(), refresh.clone(), this.clone());
            let go = {
                let ask = ask.clone();
                Button::new("refresh-now").primary().rounded(ButtonRounded::Size(px(20.))).label(tr("Refresh")).on_click(move |_, window, cx| {
                    let AskRefresh { mode, images, trickplay } = *ask.read(cx);
                    let done = runtime::handle().spawn(refresh.clone().yes(mode, images, trickplay));
                    _ = this.update(cx, |_, cx| Self::say_failure(done, Some("RefreshQueued"), cx));
                    window.close_dialog(cx);
                })
            };
            let leave = Button::new("refresh-not")
                .ghost()
                .rounded(ButtonRounded::Size(px(20.)))
                .label(tr("ButtonCancel"))
                .on_click(|_, window, cx| window.close_dialog(cx));
            dialog.title(tr("RefreshMetadata")).w(px(460.)).child(ask).child(h_flex().pt_4().gap_2().justify_end().child(leave).child(go))
        });
    }

    fn media_info(&self, versions: &[MediaSourceInfo], window: &mut Window, cx: &mut Context<Self>) {
        let all: Rc<Vec<Block>> = Rc::new(blocks(versions, self.session.is_admin(), &|key| TEXTS.tr(key)));
        let scroll = ScrollHandle::new();
        window.open_dialog(cx, move |dialog, window, cx| {
            let p = cx.m3();
            let line = |(name, value): &(String, String)| {
                h_flex()
                    .items_start()
                    .gap_4()
                    .text_sm()
                    .child(div().flex_none().w(px(150.)).text_color(p.on_surface_variant).child(name.clone()))
                    .child(div().flex_1().min_w_0().child(value.clone()))
            };
            let block = |(n, block): (usize, &Block)| {
                let text = block.copy();
                let copy = Button::new(("copy-block", n)).ghost().small().rounded(ButtonRounded::Size(px(16.))).icon(Icon::new(Lucide::Copy)).tooltip(tr("Copy")).on_click(
                    move |_, window, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                        notes::show(Note::success(tr("Copied")), window, cx);
                    },
                );
                let title = div().flex_1().min_w_0().truncate().font_weight(FontWeight::MEDIUM).child(block.title.clone());
                v_flex()
                    .gap_1()
                    .p_4()
                    .rounded(px(16.))
                    .bg(if block.is_version { p.surface_container_high } else { p.surface_container_low })
                    .child(h_flex().gap_2().child(title).child(copy))
                    .children(block.lines.iter().map(line))
            };
            let high = (window.viewport_size().height * 0.7).min(px(640.));
            let page = scroll_page("media-info", &scroll).padding(px(0.), px(12.)).children(all.iter().enumerate().map(block));
            dialog.title(tr("MoreMediaInfo")).w(px(620.)).child(div().h(high).flex().child(page))
        });
    }

    /// What the marks have to say: something was done that can be undone, or did not work.
    fn told(&mut self, event: MarkEvent, window: &mut Window, cx: &mut Context<Self>) {
        let marks = self.session.marks.clone();
        match event {
            MarkEvent::Say { text_key, args, undo } => {
                let text = tr_with(text_key, &args.iter().map(String::as_str).collect::<Vec<_>>());
                let said = Note::info(text).key("marks");
                let Some(undo) = undo else { return cx.emit(said) };
                cx.emit(said.lasts(TO_UNDO).button("undo-mark", tr("Undo"), move |_, _| marks.undo(undo)));
            }
            MarkEvent::Ask { question, text_key, episodes } => {
                window.open_alert_dialog(cx, move |dialog, _, _| {
                    let marks = marks.clone();
                    dialog
                        .title(tr("MarkPlayed"))
                        .description(tr_with(text_key, &[&episodes.to_string()]))
                        .ok_text(tr("MarkPlayed"))
                        .cancel_text(tr("ButtonCancel"))
                        .show_cancel(true)
                        .on_ok(move |_, _, _| {
                            marks.go_on(question);
                            true
                        })
                });
            }
        }
    }
}

impl Render for ItemMenus {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let menu = self.open.as_ref().map(|open| {
            deferred(anchored().position(open.at).snap_to_window_with_margin(px(8.)).child(div().occlude().child(open.menu.clone()))).with_priority(1)
        });
        div().children(menu)
    }
}

/// What the server does when it looks at an item again (ITEM-181, ITEM-182).
struct AskRefresh {
    mode: RefreshMode,
    images: bool,
    trickplay: bool,
}

impl Render for AskRefresh {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.m3();
        let modes = RefreshMode::EVERY.into_iter().enumerate().map(|(n, (mode, key))| {
            Radio::new(("refresh-mode", n)).label(tr(key)).checked(self.mode == mode).on_click(cx.listener(move |this, _, _, cx| {
                this.mode = mode;
                cx.notify();
            }))
        });
        let more = self.mode.can_replace();
        v_flex()
            .gap_3()
            .child(div().text_sm().text_color(p.on_surface_variant).child(tr("LabelRefreshMode")))
            .children(modes)
            .child(Checkbox::new("refresh-images").label(tr("ReplaceExistingImages")).disabled(!more).checked(more && self.images).on_click(cx.listener(|this, on: &bool, _, cx| {
                this.images = *on;
                cx.notify();
            })))
            .child(Checkbox::new("refresh-trickplay").label(tr("ReplaceTrickplayImages")).disabled(!more).checked(more && self.trickplay).on_click(cx.listener(
                |this, on: &bool, _, cx| {
                    this.trickplay = *on;
                    cx.notify();
                },
            )))
            .child(div().text_xs().text_color(p.on_surface_variant).child(tr("RefreshDialogHelp")))
    }
}
