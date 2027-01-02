//! What stands above a library: its name, how much there is, and the ways to look at it.

use std::rc::Rc;

use essefin_engine::jellyfin::adding::AddTo;
use essefin_engine::jellyfin::library::service::{Library, View};
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::{Disableable as _, Icon, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::{LibraryPage, SHUFFLE, text};
use crate::look::lists::{Choices, OnPick, filter_chip};
use crate::look::material::Palette;
use crate::look::wait::{self, Clicked};
use crate::look::walk;
use crate::look::widgets::{headline_text, icon_button};
use crate::shell;
use crate::words::tr;

/// Below this the button of the order has no words.
const NARROW: f32 = 1000.;

impl LibraryPage {
    fn picks(&self, pick: impl Fn(&Library, &str) + 'static) -> OnPick {
        let library = self.library.clone();
        Rc::new(move |id, _, _| pick(&library, id))
    }

    pub fn head(&self, p: Palette, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let s = &self.state;
        let has = s.buttons;
        let items = s.view == View::Items;
        let none = s.total.unwrap_or(0) == 0;
        // It did not come: there is nothing to put in order or to add to, only the button to try again.
        let came = s.problem.is_none() || !self.is_bare();
        let button = |id, icon, tip: &str| icon_button(id, icon, tr(tip));
        let page = cx.entity_id();
        let waits = |id| wait::is_on(&Clicked::Button(page, id), cx);
        let (plays, shuffles) = (waits("play-all"), waits(SHUFFLE));
        let play = has.play_all.then(|| {
            button("play-all", Lucide::Play, "HeaderPlayAll").disabled(none).loading(plays).on_click(cx.listener(|this, _, window, cx| this.play_all("play-all", window, cx)))
        });
        let shuffle = has.shuffle.then(|| {
            button(SHUFFLE, Lucide::Shuffle, "Shuffle")
                .disabled(s.total.unwrap_or(0) < 2)
                .loading(shuffles)
                .on_click(cx.listener(|this, _, window, cx| this.play_all(SHUFFLE, window, cx)))
        });
        let new = [(has.new_collection, AddTo::Collection, "NewCollection"), (has.new_playlist, AddTo::Playlist, "NewPlaylist")];
        let new = new.into_iter().find(|(there, ..)| *there && came).map(|(_, to, name)| button("new-place", Lucide::Plus, name).on_click(cx.listener(move |this, _, _, cx| this.make(to, cx))));
        let queue = has.queue.then(|| button("queue-all", Lucide::ListPlus, "AddToPlayQueue").disabled(none).on_click(cx.listener(|this, _, window, cx| this.queue_all(window, cx))));
        let reset = has.reset.then(|| {
            Button::new("reset-filters")
                .ghost()
                .rounded(ButtonRounded::Size(px(20.)))
                .icon(Icon::new(Lucide::FunnelX))
                .when(window.viewport_size().width >= px(NARROW), |b| b.label(tr("ResetFilters")))
                .tooltip(tr("ResetFilters"))
                .on_click(cx.listener(|this, _, _, _| this.library.reset_filters()))
        });
        let sort = (has.sort && came).then(|| {
            let now = s.sort.choices().find(|c| c.on).filter(|_| window.viewport_size().width >= px(NARROW));
            let button = button("sort", Lucide::ArrowDownUp, "Sort").when_some(now, |b, now| b.label(text(&now.text)));
            Choices { menu: s.sort.clone(), on_pick: self.picks(Library::pick_sort), folds: None }.hang("sort-menu", button, |_, _| ())
        });
        let filter = (has.filter && came).then(|| {
            let this = cx.weak_entity();
            let on_fold = Rc::new(move |id: &'static str, _: &mut Window, cx: &mut App| {
                _ = this.update(cx, |this, cx| {
                    match this.open.iter().position(|open| *open == id) {
                        Some(n) => _ = this.open.remove(n),
                        None => this.open.push(id),
                    }
                    cx.notify();
                });
            });
            let library = self.library.clone();
            let button = button("filter", Lucide::ListFilter, "Filter").selected(has.filtered);
            Choices { menu: s.filters.clone(), on_pick: self.picks(Library::pick_filter), folds: Some((self.open.clone(), on_fold)) }
                .hang("filter-menu", button, move |_, _| library.ask_filters())
        });
        let look = (has.look && came).then(|| {
            let icon = if self.is_list() { Lucide::List } else { Lucide::LayoutGrid };
            Choices { menu: s.looks.clone(), on_pick: self.picks(Library::pick_look), folds: None }.hang("look-menu", button("look", icon, "ViewSettings"), |_, _| ())
        });
        let paging = s.paging.filter(|page| page.needed()).map(|page| {
            let turn = |id, icon, tip: &str, usable: bool, on: bool| {
                button(id, icon, tip).small().disabled(!usable).on_click(cx.listener(move |this, _, _, _| this.library.turn_page(on)))
            };
            h_flex()
                .child(turn("page-back", Lucide::ChevronLeft, "Previous", page.has_previous(), false))
                .child(turn("page-on", Lucide::ChevronRight, "Next", page.has_next(), true))
        });
        // (Over the page of a tab its name may stand already.)
        let named = self.from.is_none() && shell::around(cx).named;
        let count = h_flex().h(px(24.)).gap_2().text_sm().text_color(p.on_surface_variant).when(items, |d| d.child(text(&s.count())).children(paging));
        h_flex()
            .flex_none()
            .px_8()
            .pt(px(if named { 0. } else if self.from.is_some() { 16. } else { 32. }))
            .pb_3()
            .gap_4()
            .items_end()
            .justify_between()
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .when(!named, |d| d.child(headline_text(text(&s.title).into())))
                    .child(count),
            )
            .child(h_flex().flex_none().gap_1().items_center().children(reset).children(new).children(play).children(shuffle).children(queue).children(sort).children(filter).children(look))
    }

    /// The kinds of things in the library.
    pub fn tabs(&self, p: Palette, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let tabs = &self.state.tabs;
        (tabs.len() > 1).then(|| {
            let chips = tabs.iter().enumerate().map(|(n, name)| {
                filter_chip(("library-tab", n), tr(name), self.state.tab == n, p).on_click(cx.listener(move |this, _, _, _| this.library.show_tab(n))).test_support()
            });
            // From the one that was chosen the arrow leads to what it shows.
            let down = cx.listener(|this, press: &KeyDownEvent, window, cx| {
                if press.keystroke.key == "down" && !press.keystroke.modifiers.modified() && walk::enter(this, window, cx) {
                    cx.stop_propagation();
                }
            });
            h_flex().flex_none().px_8().pb_4().gap_2().flex_wrap().on_key_down(down).children(chips)
        })
    }
}
