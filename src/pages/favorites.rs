//! What the user likes: a row for each kind.

use std::sync::Arc;

use essefin_engine::api::Client;
use essefin_engine::jellyfin::favorites::{Favorites, FavoritesState};
use essefin_engine::jellyfin::session::Session;
use essefin_engine::settings::home_screen::FAVOURITES_TAB;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::{Page, Said};
use super::item_rows::ItemRows;
use crate::look::cards::{Cards, Spot, Touched};
use crate::look::lists::problem;
use crate::look::material::Material as _;
use crate::look::pictures::Gallery;
use crate::look::shelves::{self, Shelf, Shelves};
use crate::look::walk::{self, Part, Walk};
use crate::look::widgets::{empty_state, headline, scroll_page};
use crate::shell;
use crate::words::tr;

pub struct FavoritesPage {
    favorites: Favorites,
    session: Arc<Session>,
    state: FavoritesState,
    rows: ItemRows,
    scroll: ScrollHandle,
    focus: FocusHandle,
    walk: Walk,
    _following: Task<()>,
}

impl EventEmitter<Said> for FavoritesPage {}

impl Focusable for FavoritesPage {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl FavoritesPage {
    pub fn new(session: Arc<Session>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Gallery::until_closed(cx);
        let favorites = Favorites::new(session.clone());
        let mut state = favorites.watch();
        let _following = cx.spawn_in(window, async move |this, cx| {
            loop {
                let now = state.borrow_and_update().clone();
                let told = this.update_in(cx, |this, window, cx| {
                    this.rows.follow(now.rows.clone(), &this.session, window.scale_factor());
                    this.state = now;
                    cx.notify();
                });
                if told.is_err() || state.changed().await.is_err() {
                    break;
                }
            }
        });
        let state = FavoritesState { loading: true, ..Default::default() };
        let focus = cx.focus_handle();
        Self { favorites, session, state, rows: ItemRows::default(), scroll: ScrollHandle::new(), walk: Walk::new(&focus), focus, _following }
    }
}

impl Cards for FavoritesPage {
    fn touched(&mut self, at: Spot, how: Touched, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(said) = self.rows.touched(&self.session, at, how) {
            cx.emit(said);
        }
    }
    fn walk(&self) -> &Walk {
        &self.walk
    }
    fn view(&self) -> (&ScrollHandle, Pixels) {
        (&self.scroll, px(0.))
    }
    fn part(&self, n: usize) -> Option<Part<'_>> {
        self.rows.shelves.get(n).map(Shelf::part)
    }
}

impl Shelves for FavoritesPage {
    fn shelf(&self, n: usize) -> Option<&Shelf> {
        self.rows.shelves.get(n)
    }
    fn client(&self) -> &Client {
        &self.session.client
    }
    fn all_of(&mut self, n: usize, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(route) = self.rows.link(n) {
            cx.emit(Said::Open(Box::new(route)));
        }
    }
}

impl Page for FavoritesPage {
    fn title(&self) -> Option<SharedString> {
        Some(tr("Favorites"))
    }
    fn in_front(&mut self, _: Option<SharedString>, _: &mut Context<Self>) {}
}

impl Render for FavoritesPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        Gallery::redrawn(cx);
        self.rows.resize(&self.session, window.scale_factor());
        let p = cx.m3();
        let bare = self.rows.shelves.is_empty();
        let problem = self.state.problem.filter(|_| !(bare && self.state.loading)).map(|what| {
            problem(what, bare, self.state.loading, p, cx.listener(|this, _, _, _| this.favorites.refresh()))
        });
        let nothing = self.state.nothing.map(|text| empty_state(Lucide::Heart, &tr(text), "", p).id("nothing").test_support());
        let rows: Vec<_> = (0..self.rows.shelves.len()).filter_map(|n| shelves::shelf(self, n, cx)).collect();
        // (As a tab its name may stand over the page already.)
        let named = shell::around(cx).named && !self.session.settings.app().tabs_off().iter().any(|tab| tab == FAVOURITES_TAB);
        let page = scroll_page("favorites", &self.scroll).children((!named).then(|| headline(tr("Favorites")))).children(problem).children(nothing).children(rows);
        div().size_full().min_h_0().flex().flex_col().track_focus(&self.focus).on_key_down(cx.listener(walk::key)).child(page)
    }
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use fake_server::{Answer, Rule};
    use gpui_kit::TestAppContext;
    use gpui_kit::test::TestWindowExt as _;

    use super::FavoritesPage;
    use crate::pages::Said;
    use crate::trial;

    #[gpui_kit::test]
    fn a_row_for_each_kind_leads_to_the_item_and_to_all(cx: &mut TestAppContext) {
        let fake = trial::server();
        let session = trial::session(&fake);
        let mut t = trial::page(cx, |window, cx| FavoritesPage::new(session, window, cx));
        let page = t.page.clone();
        t.until("the films", |cx| cx.update(|window, _| window.try_find(("fav-Movie", 0usize)).is_some()));
        let heard = std::rc::Rc::<std::cell::RefCell<Vec<String>>>::default();
        let into = heard.clone();
        t.cx.update(|_, cx| {
            cx.subscribe(&page, move |_, said: &Said, _| {
                if let Said::Open(route) = said {
                    into.borrow_mut().push(route.to_path());
                }
            })
            .detach();
        });
        page.update_in(t.cx, |page, window, cx| page.focus.focus(window, cx));
        t.cx.simulate_keystrokes("down");
        t.cx.update(|window, cx| {
            assert_eq!(window.find(("fav-Movie", 0usize)).focused(), Some(true));
            window.press("enter", cx);
        });
        t.until("the film", |_| heard.borrow().iter().any(|to| to.starts_with("/details")));
        t.cx.update(|window, cx| window.click(("see-all", 0usize), cx));
        t.until("the list", |_| heard.borrow().iter().any(|to| to.contains("Movie")));
    }

    #[gpui_kit::test]
    fn without_any_it_says_so_and_a_failure_can_be_tried_again(cx: &mut TestAppContext) {
        let fake = trial::server();
        let session = trial::session(&fake);
        for path in ["/Items", "/Persons", "/Studios"] {
            fake.rule(Rule { path: path.into(), answer: Answer::Status(500), ..Default::default() });
        }
        let mut t = trial::page(cx, |window, cx| FavoritesPage::new(session, window, cx));
        t.until("the failure", |cx| cx.update(|window, _| window.try_find("again").is_some()));
        fake.clear();
        for path in ["/Items", "/Persons", "/Studios"] {
            fake.rule(Rule { path: path.into(), answer: Answer::Json(serde_json::json!({ "Items": [] })), ..Default::default() });
        }
        t.cx.update(|window, cx| window.click("again", cx));
        t.until("nothing", |cx| cx.update(|window, _| window.try_find("nothing").is_some()));
    }
}
