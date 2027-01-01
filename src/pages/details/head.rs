//! The title, the poster beside it, the buttons, and what plays: version, sound, subtitles.

use essefin_engine::jellyfin::details::header::{Link, ProgramFact};
use essefin_engine::jellyfin::details::play::{Buttons, Played};
use essefin_engine::jellyfin::details::tracks::{Track, Tracks};
use essefin_engine::jellyfin::details::{Details, SeasonPicker};
use essefin_engine::jellyfin::marks::Mark;
use essefin_engine::jellyfin::route::DetailsTarget;
use essefin_engine::video::player::Finder;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Disableable as _, Icon, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::super::clicked;
use super::{DetailsPage, FROM_BEGINNING, Head};
use crate::look::cards::progress_on_picture;
use crate::look::icons::icon_for;
use crate::look::material::{DISPLAY_FONT, Palette};
use crate::look::pictures::{Source, picture};
use crate::look::rows::chips;
use crate::look::wait::{self, Clicked};
use crate::look::widgets::icon_button;
use crate::words::tr;

/// The largest a name is that is a picture.
pub const LOGO: (f32, f32) = (420., 88.);
/// Of the poster.
const CORNER: Pixels = px(20.);

/// How large the poster is, of this shape, in a page so wide and a window so high.
fn poster_size(aspect: f32, width: f32, high: f32) -> Size<f32> {
    let wide = match aspect {
        a if a > 3. => (width * 0.4).clamp(280., 480.),
        a if a > 1.2 => (width * 0.32).clamp(256., 420.),
        _ => (width * 0.2).clamp(168., 260.),
    };
    // In a low window the buttons are to be seen without scrolling.
    let wide = wide.min((high * 0.45).max(200.) * aspect);
    size(wide.round(), (wide / aspect).round())
}

/// One line of a menu: what it is, and what else is known about it.
fn choice(label: String, detail: String, on: bool, pick: impl Fn(&mut Window, &mut App) + 'static) -> PopupMenuItem {
    let said = SharedString::from(label.clone());
    PopupMenuItem::element(move |_, _| {
        h_flex().w_full().gap_4().child(div().flex_1().min_w_0().truncate().child(label.clone())).child(div().flex_none().text_xs().opacity(0.7).child(detail.clone()))
    })
    .accessibility_label(said)
    .checked(on)
    .on_click(move |_, window, cx| pick(window, cx))
}

fn menu_of_choices(menu: PopupMenu) -> PopupMenu {
    menu.min_w(px(260.)).max_w(px(460.)).max_h(px(480.)).scrollable(true)
}

/// A quiet button that opens a list.
fn opener(id: &'static str, icon: Lucide, label: &str, what: &str) -> Button {
    Button::new(id)
        .ghost()
        .rounded(ButtonRounded::Size(px(8.)))
        .h(px(32.))
        .px_2()
        .max_w(px(360.))
        .icon(Icon::new(icon))
        .label(label.to_owned())
        .dropdown_caret(true)
        .tooltip(tr(what))
}

impl DetailsPage {
    /// The poster, and beside it everything there is to say and to press.
    pub(super) fn title_block(&mut self, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.head.as_ref()?;
        let (width, high) = (self.frame.0, f32::from(window.viewport_size().height));
        let head = self.head.as_ref()?;
        let shape = poster_size(head.pictures.poster_aspect, width, high);
        let words = width - shape.width - 32.;
        // The picture at the top is seen above the title, where there is room for that.
        let down = if head.pictures.backdrop.shown && !head.pictures.backdrops.is_empty() { ((high - 640.) * 0.45).clamp(0., 200.) } else { 0. };
        let poster = self.poster(head, shape, p);
        let title = self.title(head, words, p, cx);
        let facts = (!head.header.info.is_empty()).then(|| chips(&head.header.info, p).flex_wrap().gap_y_1().text_sm());
        let program = self.program(head, p, cx);
        let buttons = self.buttons(&head.buttons, p, cx);
        let tracks = head.tracks.as_ref().and_then(|tracks| self.tracks(tracks, p, cx));
        let about = self.about(words, p, window, cx);
        let column = v_flex()
            .flex_1()
            .min_w_0()
            .gap_5()
            .child(v_flex().gap_2().child(title).children(facts).children(program))
            .child(v_flex().gap_2().children(buttons).children(tracks))
            .children(about);
        Some(h_flex().pt(px(down)).items_start().gap_8().child(poster).child(column).into_any_element())
    }

    fn poster(&self, head: &Head, shape: Size<f32>, p: Palette) -> impl IntoElement + use<> {
        let pictures = &head.pictures;
        let source = pictures.poster.clone().map(|url| Source { client: self.session.client.clone(), url, width: 0 });
        let done = head.buttons.play.as_ref().and_then(|play| play.progress).filter(|done| *done > 0. && *done < 1.);
        let empty = source.is_none() && pictures.poster_hash.is_none();
        div()
            .id("poster")
            .relative()
            .flex_none()
            .w(px(shape.width))
            .h(px(shape.height))
            .rounded(CORNER)
            .bg(p.surface_container_high)
            .when(empty && !pictures.poster_icon.is_empty(), |d| {
                d.flex().items_center().justify_center().child(Icon::new(icon_for(pictures.poster_icon)).with_size(px(56.)).text_color(p.on_surface_variant))
            })
            .child(div().absolute().inset_0().child(picture(source, pictures.poster_hash.clone()).corners(CORNER)))
            .children(done.map(|done| div().absolute().left_3().right_3().bottom_3().child(progress_on_picture(done, p))))
            .test_support()
    }

    // ------------------------------------------------------------ what it is called

    fn title(&self, head: &Head, width: f32, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let header = &head.header;
        let name = header.title.iter().map(|link| link.text.as_str()).collect::<Vec<_>>().join(" / ");
        let drawn = head.pictures.logo.is_some() && !self.logo.missing;
        let name_block = div().id("details-title").role(Role::Heading).aria_label(name).max_w_full();
        let name_block = if drawn {
            let image = self.logo.image.clone().map(|image| {
                let of = image.size(0);
                let (w, h) = (of.width.0.max(1) as f32, of.height.0.max(1) as f32);
                let k = (LOGO.0.min(width) / w).min(LOGO.1 / h);
                img(ImageSource::Render(image)).w(px(w * k)).h(px(h * k)).with_animation("logo", Animation::new(std::time::Duration::from_millis(200)), |image, t| image.opacity(t))
            });
            let to = header.title.first().and_then(|link| link.to.clone());
            // (The room is kept until it is here.)
            name_block
                .h(px(LOGO.1))
                .flex()
                .items_end()
                .children(image)
                .when_some(to, |d, to| d.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| this.leads(&to, cx))))
        } else {
            let parts = self.parts("title", &header.title, " / ", p, cx);
            name_block.font_family(DISPLAY_FONT).text_size(px(32.)).line_height(px(40.)).line_clamp(2).child(parts)
        };
        let below = header.subtitle.iter().map(|part| part.iter().map(|link| link.text.as_str()).collect::<Vec<_>>().join(" / ")).collect::<Vec<_>>().join(" - ");
        let subtitle = if let Some(seasons) = &head.seasons {
            Some(self.seasons(seasons, p, cx).into_any_element())
        } else {
            (!below.is_empty()).then(|| {
                let all = header.subtitle.iter().enumerate().flat_map(|(n, part)| {
                    let dash = (n > 0).then(|| div().child("–").into_any_element());
                    dash.into_iter().chain([self.parts(["subtitle-0", "subtitle-1", "subtitle-2"][n.min(2)], part, " / ", p, cx).into_any_element()])
                });
                let all: Vec<_> = all.collect();
                h_flex().id("details-subtitle").role(Role::Heading).aria_label(below).flex_wrap().gap_x_2().text_lg().text_color(p.on_surface).children(all).test_support().into_any_element()
            })
        };
        let original = (!header.original_title.is_empty()).then(|| div().text_sm().text_color(p.on_surface_variant).truncate().child(header.original_title.clone()));
        v_flex().gap_1().child(name_block.test_support()).children(subtitle).children(original)
    }

    /// Texts one after the other, those that lead somewhere as links.
    pub(super) fn parts(&self, id: &'static str, links: &[Link], between: &'static str, p: Palette, cx: &mut Context<Self>) -> Div {
        let last = links.len().saturating_sub(1);
        let one = |(n, link): (usize, &Link)| {
            let after = if n < last { between } else { "" };
            let text = SharedString::from(link.text.clone());
            let Some(to) = link.to.clone() else { return div().min_w_0().child(format!("{text}{after}")).into_any_element() };
            h_flex()
                .min_w_0()
                .max_w_full()
                .child(
                    div()
                        .id((id, n))
                        .role(Role::Link)
                        .aria_label(text.clone())
                        .min_w_0()
                        .cursor_pointer()
                        .focusable()
                        .tab_stop(true)
                        .rounded(px(4.))
                        .hover(|s| s.underline())
                        .focus_visible(|s| s.bg(p.secondary_container))
                        .on_click(cx.listener(move |this, _, _, cx| this.leads(&to, cx)))
                        .child(text)
                        .test_support(),
                )
                .when(!after.is_empty(), |d| d.child(div().flex_none().whitespace_nowrap().child(SharedString::from(after.replace(' ', "\u{a0}")))))
                .into_any_element()
        };
        h_flex().flex_wrap().min_w_0().max_w_full().children(links.iter().enumerate().map(one))
    }

    /// When a program is on, where, and whether it is recorded.
    fn program(&self, head: &Head, p: Palette, cx: &mut Context<Self>) -> Option<Div> {
        let facts = &head.header.program;
        let one = |fact: &ProgramFact| match fact {
            ProgramFact::Text(text) => div().child(text.clone()).into_any_element(),
            ProgramFact::Channel(link) => self.parts("channel", std::slice::from_ref(link), "", p, cx).into_any_element(),
            ProgramFact::Timer { cancelled } => Icon::new(Lucide::Radio).with_size(px(16.)).text_color(p.error.opacity(if *cancelled { 0.4 } else { 1. })).into_any_element(),
            ProgramFact::SeriesTimer => Icon::new(Lucide::Layers).with_size(px(16.)).text_color(p.error).into_any_element(),
        };
        let all: Vec<_> = facts.iter().map(one).collect();
        (!all.is_empty()).then(|| h_flex().flex_wrap().gap_3().text_sm().text_color(p.on_surface_variant).children(all))
    }

    // ------------------------------------------------------------ what can be done

    fn buttons(&self, b: &Buttons, p: Palette, cx: &mut Context<Self>) -> Option<Div> {
        let button = |id, icon, name: SharedString| icon_button(id, icon, name).size(px(40.));
        let page = cx.entity_id();
        let waits = |id| wait::is_on(&Clicked::Button(page, id), cx);
        let (again, trails, mixes, shuffles) = (waits(FROM_BEGINNING), waits("trailer"), waits("mix"), waits("shuffle"));
        // (A choice in the item's menu has no place of its own here.)
        let plays = waits("play") || self.state.item.as_ref().is_some_and(|item| wait::is_on(&clicked(item), cx));
        let mut all: Vec<AnyElement> = Vec::new();
        if let Some(play) = &b.play {
            let text = if !play.text.is_empty() { play.text.clone().into() } else { tr(if play.resume { "ButtonResume" } else { "Play" }) };
            all.push(
                Button::new("play")
                    .primary()
                    .rounded(ButtonRounded::Size(px(20.)))
                    .h(px(40.))
                    .px_5()
                    .icon(Icon::new(Lucide::Play))
                    .label(text)
                    .loading(plays)
                    .on_click(cx.listener(|this, _, window, cx| this.play("play", window, cx)))
                    .into_any_element(),
            );
            if !play.left.is_empty() {
                all.push(div().flex_none().px_2().text_sm().text_color(p.on_surface_variant).child(play.left.clone()).into_any_element());
            }
            if play.resume {
                let again = button(FROM_BEGINNING, Lucide::RotateCcw, tr("PlayFromBeginning")).loading(again);
                all.push(again.on_click(cx.listener(|this, _, window, cx| this.play(FROM_BEGINNING, window, cx))).into_any_element());
            }
        }
        if b.trailer {
            let trailer = button("trailer", Lucide::Clapperboard, tr("ButtonTrailer")).loading(trails).on_click(cx.listener(|this, _, _, cx| {
                if let Some(item) = &this.state.item {
                    wait::plays(&Clicked::Button(cx.entity_id(), "trailer"), item.id.as_deref(), cx);
                    this.player.play_trailers((**item).clone());
                }
            }));
            all.push(trailer.into_any_element());
        }
        if b.instant_mix {
            all.push(button("mix", Lucide::Sparkles, tr("InstantMix")).loading(mixes).on_click(cx.listener(|this, _, window, cx| this.mix(window, cx))).into_any_element());
        }
        if b.shuffle {
            let shuffle = button("shuffle", Lucide::Shuffle, tr("Shuffle")).loading(shuffles).on_click(cx.listener(|this, _, _, cx| {
                if let Some(start) = this.state.shuffled() {
                    cx.emit(super::Said::Play(Box::new(start), Clicked::Button(cx.entity_id(), "shuffle")));
                }
            }));
            all.push(shuffle.into_any_element());
        }
        if let Some(Played { played, text_key }) = &b.played {
            let tick = button("played", Lucide::Check, tr(text_key)).selected(*played);
            all.push(tick.on_click(cx.listener(|this, _, _, _| this.mark(Mark::Played))).into_any_element());
        }
        if let Some(on) = b.favorite {
            let heart = button("favorite", Lucide::Heart, tr(if on { "RemoveFromFavorites" } else { "AddToFavorites" })).selected(on);
            all.push(heart.on_click(cx.listener(|this, _, _, _| this.mark(Mark::Favorite))).into_any_element());
        }
        if b.split {
            all.push(button("split", Lucide::Split, tr("ButtonSplit")).on_click(cx.listener(|this, _, window, cx| this.split(window, cx))).into_any_element());
        }
        if self.state.timer.is_none() {
            let more = button("more", Lucide::EllipsisVertical, tr("ButtonMore"));
            all.push(more.on_click(cx.listener(|this, click: &ClickEvent, _, cx| this.menu(click.position(), cx))).into_any_element());
        }
        (!all.is_empty()).then(|| h_flex().flex_wrap().gap_1().children(all))
    }

    /// What Play begins with. What there is only one of is not a choice.
    fn tracks(&self, tracks: &Tracks, p: Palette, cx: &mut Context<Self>) -> Option<Div> {
        let mut all: Vec<AnyElement> = Vec::new();
        let page = cx.entity().downgrade();
        if tracks.versions.len() > 1 {
            let now = tracks.versions.iter().find(|v| v.selected).or(tracks.versions.first()).map(|v| v.label.clone()).unwrap_or_default();
            let (versions, page) = (tracks.versions.clone(), page.clone());
            all.push(
                opener("pick-version", Lucide::Film, &now, "LabelVersion")
                    .dropdown_menu(move |menu, _, _| {
                        versions.iter().fold(menu_of_choices(menu), |menu, v| {
                            let (page, id) = (page.clone(), v.id.clone());
                            menu.item(choice(v.label.clone(), String::new(), v.selected, move |_, cx| _ = page.update(cx, |this, _| this.details.pick_version(&id))))
                        })
                    })
                    .into_any_element(),
            );
        }
        let fact = |id: &'static str, icon: Lucide, text: &str, whole: String| {
            h_flex()
                .id(id)
                .h(px(32.))
                .px_2()
                .gap_2()
                .max_w(px(360.))
                .text_sm()
                .text_color(p.on_surface_variant)
                .child(Icon::new(icon).with_size(px(16.)))
                .child(div().min_w_0().truncate().child(text.to_owned()))
                .tooltip(move |window, cx| Tooltip::new(whole.clone()).build(window, cx))
                .into_any_element()
        };
        if !tracks.video.is_empty() {
            all.push(fact("video-track", Lucide::Clapperboard, &tracks.video, tracks.video_in_full.clone()));
        }
        let picker = |id: &'static str, icon: Lucide, list: &[Track], what: &'static str, find: bool, pick: fn(&Details, i32)| {
            let now = list.iter().find(|t| t.selected).map_or_else(|| tr(if find { "SubFind" } else { what }).to_string(), |t| t.label.clone());
            let (list, page) = (list.to_vec(), page.clone());
            opener(id, icon, &now, what)
                .dropdown_menu(move |menu, _, _| {
                    let menu = list.iter().fold(menu_of_choices(menu), |menu, t| {
                        let (page, index) = (page.clone(), t.index);
                        menu.item(choice(t.label.clone(), t.detail.clone(), t.selected, move |_, cx| _ = page.update(cx, |this, _| pick(&this.details, index))))
                    });
                    if !find {
                        return menu;
                    }
                    let page = page.clone();
                    let search = PopupMenuItem::new(tr("SubFindRow")).icon(Icon::new(Lucide::Search)).on_click(move |_, _, cx| _ = page.update(cx, |this, _| this.find_subtitles()));
                    if list.is_empty() { menu.item(search) } else { menu.separator().item(search) }
                })
                .into_any_element()
        };
        match &tracks.audio[..] {
            [] => {}
            [only] => all.push(fact("audio-track", Lucide::Music, &only.label, format!("{}: {}", tr("Audio"), only.label))),
            list => all.push(picker("pick-audio", Lucide::Music, list, "Audio", false, |details, n| details.pick_audio(n))),
        }
        let find = self.state.opened.as_ref().is_some_and(|item| Finder::offered(item));
        if !tracks.subtitles.is_empty() || find {
            all.push(picker("pick-subtitle", Lucide::Captions, &tracks.subtitles, "Subtitles", find, |details, n| details.pick_subtitle(n)));
        }
        (!all.is_empty()).then(|| h_flex().flex_wrap().gap_1().ml(px(-8.)).children(all))
    }

    // ------------------------------------------------------------ from season to season

    fn seasons(&self, seasons: &SeasonPicker, _: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let now = seasons.seasons.iter().find(|s| s.selected).map(|s| s.name.clone()).unwrap_or_default();
        let (list, page) = (seasons.seasons.clone(), cx.entity().downgrade());
        let server = self.state.target.server_id.clone();
        let step = |id, icon, name: &str, there: bool, by: i32| {
            icon_button(id, icon, tr(name)).disabled(!there).on_click(cx.listener(move |this, _, _, cx| this.show_season(this.state.season_beside(by), cx)))
        };
        h_flex()
            .ml(px(-8.))
            .gap_1()
            .child(opener("pick-season", Lucide::Tv, &now, "GoToSeason").dropdown_menu(move |menu, _, _| {
                list.iter().fold(menu_of_choices(menu), |menu, s| {
                    let (page, target) = (page.clone(), DetailsTarget::item(s.id.clone(), server.clone()));
                    menu.item(choice(s.name.clone(), s.watched.clone(), s.selected, move |_, cx| {
                        _ = page.update(cx, |this, cx| {
                            if this.state.target != target {
                                this.show_season(Some(target.clone()), cx);
                            }
                        });
                    }))
                })
            }))
            .child(step("season-before", Lucide::ChevronLeft, "PreviousSeason", seasons.before, -1))
            .child(step("season-after", Lucide::ChevronRight, "NextSeason", seasons.after, 1))
    }
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use super::poster_size;

    #[test]
    fn posters_leave_room_for_the_words() {
        // sympHH's usual window, the smallest one, and a large one.
        for (width, high) in [(1116., 800.), (796., 600.), (2396., 1440.)] {
            for aspect in [2. / 3., 1., 16. / 9., 1000. / 185.] {
                let s = poster_size(aspect, width, high);
                assert!(width - s.width - 32. >= 340., "{width} {aspect}: {s:?}");
                assert!(s.height <= high * 0.5 && (s.width / s.height - aspect).abs() < 0.1 * aspect, "{high} {aspect}: {s:?}");
            }
        }
    }
}
