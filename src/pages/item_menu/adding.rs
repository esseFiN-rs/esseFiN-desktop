//! The dialog that puts items into a collection or a playlist: one that is there, found by its
//! name, or a new one.

use std::ops::Range;
use std::rc::Rc;

use essefin_engine::api::Client;
use essefin_engine::api::models::{BaseItemDto, ImageType};
use essefin_engine::jellyfin::adding::{AddTo, Added, Adding, Place, matching};
use essefin_engine::jellyfin::images::item_image_url;
use essefin_engine::jellyfin::item_menu::Failure;
use essefin_engine::runtime;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::dialog::DialogId;
use gpui_kit::component::input::{Input, InputEvent, InputState, MoveDown, MoveUp};
use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Disableable as _, Icon, Sizable as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::look::material::{Material as _, Palette};
use crate::look::pictures::{Gallery, Source, picture};
use crate::look::rows::ROW;
use crate::pages::field;
use crate::words::tr;

const WIDE: f32 = 480.;
/// So much of the window is not for the list: the title, the field, and what is free around them.
const BESIDE: f32 = 240.;
/// The list is not higher than so many lines.
const MOST: f32 = 7.;

/// Something to put somewhere, and what is done here once it is there.
#[derive(Clone)]
pub struct ToAdd {
    pub adding: Adding,
    pub done: Rc<dyn Fn()>,
}

/// What came of it, for the window around it.
pub enum Put {
    Added(Box<Added>),
    Queue(Vec<BaseItemDto>),
    /// It did not work, and the dialog that would say so is closed.
    Failed(Failure),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Line {
    Queue,
    New,
    /// Of the places there are.
    Place(usize),
}

pub struct AddDialog {
    what: ToAdd,
    client: Client,
    /// Something plays that this can come after.
    queues: bool,
    places: Option<Vec<Place>>,
    /// The name of a new one is typed, and not looked for one that is there.
    names: bool,
    search: Entity<InputState>,
    name: Entity<InputState>,
    lines: Vec<Line>,
    /// The line that Enter takes.
    marked: Option<usize>,
    /// This is being done.
    busy: Option<Line>,
    problem: Option<Failure>,
    scroll: UniformListScrollHandle,
    id: Option<DialogId>,
    _asking: Task<()>,
    _typed: [Subscription; 2],
}

impl EventEmitter<Put> for AddDialog {}

fn word(to: AddTo) -> (&'static str, &'static str, Lucide) {
    match to {
        AddTo::Collection => ("HeaderAddToCollection", "NewCollection", Lucide::LibraryBig),
        AddTo::Playlist => ("HeaderAddToPlaylist", "NewPlaylist", Lucide::ListVideo),
    }
}

/// How high the list is with so many lines.
fn high(lines: usize, window: f32) -> f32 {
    (lines as f32 * ROW).min(MOST * ROW).min(window - BESIDE).max(2. * ROW)
}

impl AddDialog {
    /// Opens it. `playing`: there is something to come after in the play queue.
    pub fn open(what: ToAdd, client: Client, playing: bool, window: &mut Window, cx: &mut App) -> Entity<Self> {
        let names = what.adding.count() == 0;
        let (title, new, _) = word(what.adding.to);
        let title = tr(if names { new } else { title });
        let this = cx.new(|cx| Self::new(what, client, playing, window, cx));
        let (shown, first) = (this.clone(), std::cell::Cell::new(true));
        let id = window.open_dialog(cx, move |dialog, window, cx| {
            if first.replace(false) {
                shown.update(cx, |this, cx| this.take_keys(window, cx));
            }
            // (Enter is for the line or the name.)
            dialog.title(title.clone()).w(px(WIDE)).on_ok(|_, _, _| false).child(shown.clone())
        });
        this.update(cx, |this, _| this.id = Some(id));
        this
    }

    fn new(what: ToAdd, client: Client, playing: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Gallery::until_closed(cx);
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Search")));
        let example = if what.adding.to == AddTo::Collection { tr("NewCollectionNameExample") } else { SharedString::default() };
        let name = cx.new(|cx| InputState::new(window, cx).placeholder(example));
        let _typed = [
            cx.subscribe_in(&search, window, |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => this.look(cx),
                InputEvent::PressEnter { .. } => this.enter(window, cx),
                _ => {}
            }),
            cx.subscribe_in(&name, window, |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    this.problem = None;
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => this.create(window, cx),
                _ => {}
            }),
        ];
        let (queues, names) = (what.adding.offers_queue(playing), what.adding.count() == 0);
        let mut this = Self {
            what,
            client,
            queues,
            places: None,
            names,
            search,
            name,
            lines: Vec::new(),
            marked: None,
            busy: None,
            problem: None,
            scroll: UniformListScrollHandle::new(),
            id: None,
            _asking: Task::ready(()),
            _typed,
        };
        if !names {
            this.ask(window, cx);
        }
        this
    }

    /// What there is to add to.
    fn ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.problem = None;
        let adding = self.what.adding.clone();
        let places = runtime::handle().spawn(async move { adding.places().await });
        self._asking = cx.spawn_in(window, async move |this, cx| {
            let Ok(places) = places.await else { return };
            _ = this.update(cx, |this, cx| {
                match places {
                    Ok(places) => this.places = Some(places),
                    Err(why) => this.problem = Some(why),
                }
                this.look(cx);
            });
        });
        self.look(cx);
    }

    fn take_keys(&self, window: &mut Window, cx: &mut Context<Self>) {
        let field = if self.names { &self.name } else { &self.search };
        field.update(cx, |field, cx| field.focus(window, cx));
    }

    /// The lines that fit what is typed. The first place among them is marked, as somebody looks for
    /// it; without a text none is, nor before it is known which places there are.
    fn look(&mut self, cx: &mut Context<Self>) {
        let text = self.search.read(cx).value();
        let places = self.places.as_deref().unwrap_or_default();
        // (They come in the same order.)
        let mut found = matching(places, &text).into_iter().peekable();
        let above = [(self.queues && text.trim().is_empty()).then_some(Line::Queue), Some(Line::New)];
        let fit = places.iter().enumerate().filter(|(_, p)| found.next_if(|f| std::ptr::eq(*f, *p)).is_some()).map(|(n, _)| Line::Place(n));
        self.lines = above.into_iter().flatten().chain(fit).collect();
        self.marked = (!text.trim().is_empty() && !self.waits()).then(|| usize::from(self.lines.len() > 1));
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        cx.notify();
    }

    /// The places are still on their way.
    fn waits(&self) -> bool {
        self.places.is_none() && self.problem.is_none()
    }

    fn mark(&mut self, by: isize, cx: &mut Context<Self>) {
        let last = self.lines.len().saturating_sub(1) as isize;
        let to = match self.marked {
            Some(now) => (now as isize + by).clamp(0, last),
            None if by > 0 => 0,
            None => last,
        } as usize;
        self.marked = Some(to);
        self.scroll.scroll_to_item(to, ScrollStrategy::Nearest);
        cx.notify();
    }

    fn enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(line) = self.marked.and_then(|n| self.lines.get(n).copied()) {
            self.take(line, window, cx);
        }
    }

    fn take(&mut self, line: Line, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy.is_some() {
            return;
        }
        let adding = self.what.adding.clone();
        match line {
            // What was looked for and is not there is the name of the new one.
            Line::New => {
                let text = self.search.read(cx).value();
                if self.name.read(cx).value().trim().is_empty() {
                    self.name.update(cx, |name, cx| name.set_value(text, window, cx));
                }
                self.turn(true, window, cx);
            }
            Line::Queue => self.does(line, async move { adding.items().await.map(Put::Queue) }, window, cx),
            Line::Place(n) => {
                let Some(place) = self.places.as_ref().and_then(|all| all.get(n)).cloned() else { return };
                self.does(line, async move { adding.add(&place).await.map(|added| Put::Added(Box::new(added))) }, window, cx);
            }
        }
    }

    fn create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.name.read(cx).value().trim().to_owned();
        if name.is_empty() || self.busy.is_some() {
            return;
        }
        let adding = self.what.adding.clone();
        self.does(Line::New, async move { adding.create(&name).await.map(|added| Put::Added(Box::new(added))) }, window, cx);
    }

    /// Between the list and the name of a new one.
    fn turn(&mut self, names: bool, window: &mut Window, cx: &mut Context<Self>) {
        (self.names, self.problem) = (names, None);
        self.take_keys(window, cx);
        cx.notify();
    }

    /// The dialog goes when it is done. What did not work is said in it, and everything typed stays.
    fn does(&mut self, line: Line, what: impl Future<Output = Result<Put, Failure>> + Send + 'static, window: &mut Window, cx: &mut Context<Self>) {
        (self.busy, self.problem) = (Some(line), None);
        let done = runtime::handle().spawn(what);
        // (It is done also for who closed the dialog meanwhile.)
        let this = cx.entity();
        cx.spawn_in(window, async move |_, cx| {
            let Ok(done) = done.await else { return };
            _ = this.update_in(cx, |this, window, cx| {
                this.busy = None;
                match done {
                    Ok(put) => {
                        if let Some(id) = this.id {
                            window.close_dialog_by_id(id, cx);
                        }
                        (this.what.done)();
                        cx.emit(put);
                    }
                    Err(why) if this.id.is_some_and(|id| window.active_dialog(cx) == Some(id)) => this.problem = Some(why),
                    Err(why) => cx.emit(Put::Failed(why)),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    // ------------------------------------------------------------ drawing

    fn line(&self, n: usize, p: Palette, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let line = *self.lines.get(n)?;
        let (_, new, icon) = word(self.what.adding.to);
        let (text, icon, source) = match line {
            Line::Queue => (tr("AddToPlayQueue"), Lucide::ListPlus, None),
            Line::New => (tr(new), Lucide::Plus, None),
            Line::Place(at) => {
                let place = self.places.as_ref()?.get(at)?;
                let width = (40. * window.scale_factor()).ceil() as u32;
                let url = item_image_url(&self.client, &place.item, ImageType::Primary, width);
                (place.name.clone().into(), icon, url.map(|url| Source { client: self.client.clone(), url, width }))
            }
        };
        let face = div()
            .relative()
            .flex_none()
            .size(px(40.))
            .rounded(px(8.))
            .overflow_hidden()
            .bg(p.surface_container)
            .flex()
            .items_center()
            .justify_center()
            .map(|d| match self.busy == Some(line) {
                true => d.child(Spinner::new().with_size(px(20.)).color(p.primary)),
                false => d
                    .child(Icon::new(icon).with_size(px(20.)).text_color(p.on_surface_variant))
                    .children(source.map(|source| div().absolute().inset_0().child(picture(Some(source), None).corners(px(8.))))),
            });
        let row = h_flex()
            .id(("add-to", n))
            .test_support()
            .role(Role::Button)
            .aria_label(text.clone())
            .aria_selected(self.marked == Some(n))
            .h(px(ROW))
            .w_full()
            .px_2()
            .gap_3()
            .rounded(px(12.))
            .cursor_pointer()
            .map(|d| if self.marked == Some(n) { d.bg(p.secondary_container).text_color(p.on_secondary_container) } else { d.hover(|s| s.bg(p.hover())) })
            // (The field keeps the keys.)
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(move |this, _, window, cx| this.take(line, window, cx)))
            .child(face)
            .child(div().flex_1().min_w_0().truncate().text_sm().font_weight(FontWeight::MEDIUM).child(text));
        Some(row.into_any_element())
    }

    fn list(&self, p: Palette, window: &Window, cx: &mut Context<Self>) -> Div {
        // (As high as all there are, so that nothing moves while somebody types.)
        let all = 1 + usize::from(self.queues) + self.places.as_ref().map_or(2, Vec::len);
        let high = high(all, f32::from(window.viewport_size().height));
        let draw = cx.processor(move |this: &mut Self, range: Range<usize>, window, cx| range.filter_map(|n| this.line(n, p, window, cx)).collect::<Vec<_>>());
        let none = self.places.is_some() && !self.search.read(cx).value().trim().is_empty() && !self.lines.iter().any(|line| matches!(line, Line::Place(_)));
        let under = div().absolute().left_0().right_0().bottom_0().top(px(self.lines.len() as f32 * ROW)).flex().items_center().justify_center();
        div()
            .relative()
            .w_full()
            .h(px(high))
            .child(uniform_list("add-to-places", self.lines.len(), draw).track_scroll(&self.scroll).size_full())
            .when(self.waits(), |d| d.child(under.child(Spinner::new().with_size(px(24.)).color(p.primary))))
            .when(none, |d| {
                let text = tr("NoResults");
                let none = div().id("add-to-none").test_support().role(Role::Status).aria_label(text.clone()).text_sm().text_color(p.on_surface_variant).child(text);
                d.child(div().absolute().left_0().right_0().bottom_0().top(px(ROW)).flex().items_center().justify_center().child(none))
            })
            .child(Scrollbar::vertical(&self.scroll))
    }

    fn naming(&self, p: Palette, cx: &mut Context<Self>) -> Div {
        let round = |id, label| Button::new(id).rounded(ButtonRounded::Size(px(20.))).label(tr(label));
        let (busy, empty) = (self.busy.is_some(), self.name.read(cx).value().trim().is_empty());
        let alone = self.what.adding.count() == 0;
        let leave = match alone {
            true => round("add-not", "ButtonCancel").on_click(|_, window, cx| window.close_dialog(cx)),
            false => round("add-back", "ButtonBack").disabled(busy).on_click(cx.listener(|this, _, window, cx| this.turn(false, window, cx))),
        };
        let go = round("add-new", "Create").primary().loading(busy).disabled(busy || empty).on_click(cx.listener(|this, _, window, cx| this.create(window, cx)));
        let label = if alone { tr("LabelName") } else { tr(word(self.what.adding.to).1) };
        v_flex()
            .gap_4()
            .child(field(label.clone(), Input::new(&self.name).aria_label(label), p))
            .child(h_flex().gap_2().justify_end().child(leave.ghost()).child(go))
    }
}

impl Render for AddDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        Gallery::redrawn(cx);
        let p = cx.m3();
        let problem = self.problem.map(|why| {
            let text = tr(why);
            let said = div().id("add-problem").test_support().role(Role::Alert).aria_label(text.clone()).flex_1().min_w_0().text_sm().text_color(p.error).child(text);
            let again = (self.places.is_none() && !self.names).then(|| {
                let again = Button::new("add-again").outline().rounded(ButtonRounded::Size(px(20.))).label(tr("Retry"));
                again.on_click(cx.listener(|this, _, window, cx| {
                    // (The button goes, and would take them with it.)
                    this.take_keys(window, cx);
                    this.ask(window, cx);
                }))
            });
            h_flex().gap_3().child(said).children(again)
        });
        let page = v_flex().id("add-dialog").test_support().w_full().gap_3().text_color(p.on_surface).children(problem);
        if self.names {
            return page.child(self.naming(p, cx));
        }
        // Before the field takes them for its own.
        page.capture_action(cx.listener(|this, _: &MoveUp, _, cx| this.mark(-1, cx)))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| this.mark(1, cx)))
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| match e.keystroke.key.as_str() {
                "pageup" => this.mark(-6, cx),
                "pagedown" => this.mark(6, cx),
                _ => {}
            }))
            .child(Input::new(&self.search).aria_label(tr("Search")).prefix(Icon::new(Lucide::Search).with_size(px(16.)).text_color(p.on_surface_variant)))
            .child(self.list(p, window, cx))
    }
}
