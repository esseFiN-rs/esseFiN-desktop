//! The list of options, of profiles with their options, and of what a script can be told.

use std::ops::Range;
use std::rc::Rc;

use essefin_engine::video::player::ConfigState;
use essefin_engine::video::player::config::{ConfigRow, ConfigTab, Control, OptionRow, Place, Scope};
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::component::slider::Slider;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex, v_virtual_list};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::MpvPage;
use super::fields::When;
use super::parts::{HIGH, badge, field, in_one_line, mono, nothing, pick, pill, sign, warning};
use crate::look::material::{DISPLAY_FONT, Palette};
use crate::words::{tr, tr_with};

/// How high a row is: always the same, so that nothing jumps.
fn high(row: &ConfigRow) -> f32 {
    match row {
        ConfigRow::Title { .. } | ConfigRow::Add { .. } => 56.,
        ConfigRow::Nothing { .. } => 76.,
        ConfigRow::Group { .. } => 52.,
        ConfigRow::Option(_) => 88.,
        ConfigRow::Profile(_) => 160.,
    }
}

/// As it is written: without the noise of the arithmetic.
fn written(value: f32, step: f32) -> String {
    let whole = step.fract() == 0. && step > 0.;
    let value = f64::from(value);
    format!("{}", if whole { value.round() } else { (value * 1000.).round() / 1000. })
}

impl MpvPage {
    /// The first row that can be seen, and how far it is above the edge.
    pub(super) fn first_row(&self) -> (usize, f32) {
        let mut above = -f32::from(self.list.base_handle().offset().y);
        for (n, size) in self.sizes.iter().enumerate() {
            let high = f32::from(size.height);
            if above < high {
                return (n, above);
            }
            above -= high;
        }
        (0, 0.)
    }

    fn above(&self, row: usize) -> f32 {
        self.sizes.iter().take(row).map(|s| f32::from(s.height)).sum()
    }

    pub(super) fn scroll_to_row(&mut self, row: usize, cx: &mut Context<Self>) {
        self.list.base_handle().set_offset(point(px(0.), px(-self.above(row))));
        cx.notify();
    }

    /// Other rows than before. Who looks at one, or works in one, still does.
    pub(super) fn lay_out(&mut self, before: &ConfigState, other: bool) {
        let handle = self.list.base_handle().clone();
        let y = -f32::from(handle.offset().y);
        let seen = f32::from(handle.bounds().size.height);
        let hand = self.in_hand.take();
        let place = |row: usize| self.above(row) - y;
        let in_hand = hand.and_then(|id| before.rows.iter().position(|r| r.id() == id)).filter(|n| (-HIGH..seen).contains(&place(*n)));
        let kept = in_hand.unwrap_or_else(|| self.first_row().0);
        let at = place(kept);
        let id = before.rows.get(kept).map(ConfigRow::id);
        self.sizes = Rc::new(self.state.rows.iter().map(|r| size(px(0.), px(high(r)))).collect());
        if other {
            handle.set_offset(Point::default());
        } else if (y > 0. || in_hand.is_some())
            && let Some(row) = id.and_then(|id| self.state.rows.iter().position(|r| r.id() == id))
        {
            let all: f32 = self.above(self.sizes.len());
            handle.set_offset(point(px(0.), px(-(self.above(row) - at).clamp(0., (all - seen).max(0.)))));
        }
    }

    pub(super) fn options(&mut self, wide: f32, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let heard = |this: &mut MpvPage, text: String, when: When, _: &mut Window, _: &mut Context<MpvPage>| {
            if when == When::Typed {
                this.config.search(text);
            }
        };
        let search = self.field("search", &self.state.search.clone(), tr("MpvConfSearch"), heard, window, cx);
        let search = Input::new(&search)
            .appearance(false)
            .cleanable(true)
            .aria_label(tr("MpvConfSearch"))
            .prefix(Icon::new(Lucide::Search).small().text_color(p.on_surface_variant));
        v_flex()
            .size_full()
            .gap_3()
            .child(h_flex().id("mpv-search").test_support().flex_none().h(px(HIGH)).px_3().rounded_full().bg(p.surface_container_high).child(search))
            .child(self.rows(wide, 0., cx))
    }

    pub(super) fn profiles(&mut self, wide: f32, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let _ = p;
        let new = pill("mpv-new-profile", Some(Lucide::Plus), tr("MpvConfNewProfile")).outline();
        v_flex()
            .size_full()
            .gap_3()
            .child(h_flex().flex_none().child(new.on_click(cx.listener(|this, _, _, _| this.config.new_profile()))))
            .child(self.rows(wide, 20., cx))
    }

    /// `indent`: how far options stand in from what they belong to.
    pub(super) fn rows(&self, wide: f32, indent: f32, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let control = if wide < 820. { 200. } else { 300. };
        let draw = move |this: &mut Self, range: Range<usize>, window: &mut Window, cx: &mut Context<Self>| {
            let rows = this.state.rows.clone();
            range.filter_map(|n| rows.get(n)).map(|row| this.row(row, control, indent, window, cx)).collect()
        };
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(v_virtual_list(cx.entity(), "mpv-rows", self.sizes.clone(), draw).track_scroll(&self.list))
            .child(Scrollbar::vertical(&self.list))
    }

    fn row(&mut self, row: &ConfigRow, control: f32, indent: f32, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        use crate::look::material::Material as _;
        let p = cx.m3();
        let id = SharedString::from(format!("mpv:{}", row.id()));
        let line = div().h(px(high(row))).w_full().pr_3();
        match row {
            ConfigRow::Title { name, count } => line
                .child(
                    h_flex()
                        .id(id)
                        .test_support()
                        .h_full()
                        .pt_4()
                        .gap_3()
                        .items_center()
                        .child(div().font_family(DISPLAY_FONT).text_lg().font_weight(FontWeight::MEDIUM).child(name.clone()))
                        .child(div().min_w_0().truncate().text_sm().text_color(p.on_surface_variant).child(count.clone())),
                )
                .into_any_element(),
            ConfigRow::Nothing { text, .. } => line.pl(px(indent)).py(px(6.)).child(nothing(id, Lucide::Info, text.clone(), p)).into_any_element(),
            ConfigRow::Group { id: group, name, count, open } => {
                let group = *group;
                let head = h_flex()
                    .id(id)
                    .test_support()
                    .role(Role::Button)
                    .aria_label(name.clone())
                    .aria_expanded(*open)
                    .tab_index(0)
                    .h_full()
                    .px_3()
                    .gap_3()
                    .rounded(px(12.))
                    .cursor_pointer()
                    .hover(move |d| d.bg(p.hover()))
                    .focus_visible(move |d| d.bg(p.hover()))
                    .child(Icon::new(if *open { Lucide::ChevronDown } else { Lucide::ChevronRight }).size(px(18.)).text_color(p.on_surface_variant))
                    .child(div().flex_1().min_w_0().truncate().font_weight(FontWeight::MEDIUM).child(name.clone()))
                    .child(div().text_sm().text_color(p.on_surface_variant).child(count.to_string()))
                    .on_click(cx.listener(move |this, _, _, _| {
                        this.in_hand = Some(format!("group {group}"));
                        this.config.toggle_group(group);
                    }));
                line.py(px(3.)).child(head).into_any_element()
            }
            ConfigRow::Add { scope, text } => {
                let scope = scope.clone();
                let add = pill(id, Some(Lucide::Plus), text.clone()).outline().on_click(cx.listener(move |this, _, _, _| this.config.add_option(scope.clone())));
                line.pl(px(indent)).child(h_flex().h_full().child(add)).into_any_element()
            }
            ConfigRow::Option(o) => line.pl(px(indent)).py(px(2.)).child(self.option(id, row.id(), o, control, p, window, cx)).into_any_element(),
            ConfigRow::Profile(profile) => line.pt_3().pb_1().child(self.profile(profile, p, window, cx)).into_any_element(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn option(&mut self, id: SharedString, key: String, o: &OptionRow, control: f32, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let named = |what: &str| SharedString::from(format!("mpv-{what}:{key}"));
        let of_a_script = matches!(o.at.scope, Scope::Script(_));
        let managed = o.control == Control::Managed;
        let (below, colour) = match () {
            _ if !o.error.is_empty() => (&o.error, p.error),
            _ if !o.warning.is_empty() => (&o.warning, warning(cx)),
            _ => (&o.summary, p.on_surface_variant),
        };
        let more = {
            let at = o.at.clone();
            cx.listener(move |this: &mut Self, _: &ClickEvent, _: &mut Window, _: &mut Context<Self>| this.config.more(at.clone()))
        };
        let (name_more, line_more) = (more, {
            let at = o.at.clone();
            cx.listener(move |this: &mut Self, _: &ClickEvent, _: &mut Window, _: &mut Context<Self>| this.config.more(at.clone()))
        });
        let default = match o.default.as_deref() {
            None | Some("") => tr("MpvConfDefaultEmpty"),
            Some(default) => tr_with("MpvConfDefault", &[default]),
        };
        let name = div()
            .min_w_0()
            .truncate()
            .font_family(mono(cx))
            .text_size(px(15.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(if managed { p.on_surface_variant } else { p.on_surface })
            .child(o.at.name.clone());
        let about = v_flex()
            .id(named("about"))
            .flex_1()
            .min_w_0()
            .h_full()
            .justify_center()
            .gap(px(2.))
            .child(h_flex().gap_2().child(name).when(!o.badge.is_empty(), |d| d.child(badge(o.badge.clone(), false, p))))
            .child(div().truncate().text_sm().text_color(colour).child(in_one_line(below)))
            .when(!of_a_script, |d| {
                let link = div()
                    .id(named("more"))
                    .test_support()
                    .role(Role::Button)
                    .aria_label(format!("{} {}", tr("MpvConfMore"), o.at.name))
                    .tab_index(0)
                    .flex_none()
                    .text_color(p.primary)
                    .hover(|d| d.underline())
                    .focus_visible(|d| d.underline())
                    .cursor_pointer()
                    .child(tr("MpvConfMore"))
                    .on_click(line_more);
                d.cursor_pointer().on_click(name_more).child(
                    h_flex().gap_3().text_xs().child(div().min_w_0().truncate().text_color(p.on_surface_variant).child(default)).child(link),
                )
            });
        // Always as wide, so that the controls stand in one line.
        let unset = div().w(px(HIGH)).flex_none().when(o.is_set(), |d| {
            let (at, key) = (o.at.clone(), key.clone());
            d.child(sign(named("unset"), Lucide::X, tr("MpvConfResetOption")).ghost().on_click(cx.listener(move |this, _, _, _| {
                this.in_hand = Some(key.clone());
                this.config.unset(at.clone());
            })))
        });
        let yours = o.is_set() && o.at.scope == Scope::Top;
        h_flex()
            .id(id)
            .test_support()
            .h_full()
            .pl_4()
            .pr_1()
            .gap_4()
            .rounded(px(16.))
            .when(yours, |d| d.bg(p.surface_container_low))
            .hover(move |d| d.bg(p.hover()))
            .child(about)
            .child(h_flex().w(px(control)).flex_none().gap_2().justify_end().child(self.control(&key, o, p, window, cx)))
            .child(unset)
    }

    /// A value for an option, from the row with this name.
    fn set(&mut self, key: &str, at: &Place, value: String) {
        self.in_hand = Some(key.to_owned());
        self.config.set(at.clone(), value);
    }

    fn types(&mut self, key: &str, at: &Place, text: String, when: When) {
        let name = Place { line: None, ..at.clone() };
        match when {
            When::Typed => {
                if at.line.is_none() {
                    self.fresh.insert(name);
                }
                self.set(key, at, text);
            }
            // Begun and given up: it adds nothing.
            _ if text.is_empty() && self.fresh.remove(&name) => {
                self.in_hand = Some(key.to_owned());
                self.config.unset(at.clone());
            }
            _ => {
                self.fresh.remove(&name);
            }
        }
    }

    fn control(&mut self, key: &str, o: &OptionRow, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let id = SharedString::from(format!("mpv-set:{key}"));
        let name = SharedString::from(o.at.name.clone());
        let default = o.default.clone().unwrap_or_default();
        let holds = if o.is_set() { o.value.clone() } else { default.clone() };
        let wrong = !o.error.is_empty();
        let (at, row) = (o.at.clone(), key.to_owned());
        match o.control {
            Control::Managed => div().min_w_0().truncate().text_sm().text_color(p.on_surface_variant).child(tr("MpvConfManaged")).into_any_element(),
            Control::Flag => Switch::new(id)
                .checked(holds == "yes")
                .accessibility_label(name)
                .on_click(cx.listener(move |this, on: &bool, _, _| this.set(&row, &at, if *on { "yes" } else { "no" }.into())))
                .into_any_element(),
            Control::Choice { .. } => pick(id, name, holds, "", wrong, p, cx.listener(move |this, _, _, _| {
                this.in_hand = Some(row.clone());
                this.config.choose(at.clone());
            }))
            .into_any_element(),
            Control::List | Control::KeyValue => {
                let hint = if default.is_empty() { tr("MpvConfNotSet") } else { default.into() };
                pick(id, name, if o.is_set() { o.value.clone() } else { String::new() }, hint, wrong, p, cx.listener(move |this, _, _, _| this.config.more(at.clone()))).into_any_element()
            }
            Control::Range { .. } | Control::Number { .. } | Control::Text { .. } => {
                let value = if o.is_set() { o.value.as_str() } else { "" };
                let typed = {
                    let (row, at) = (row.clone(), at.clone());
                    move |this: &mut MpvPage, text: String, when: When, _: &mut Window, _: &mut Context<MpvPage>| this.types(&row, &at, text, when)
                };
                let state = self.field(&format!("set {key}"), value, default, typed, window, cx);
                let box_ = field(id, &state, name.clone(), true, wrong, p, cx);
                let ends = o.range.filter(|_| matches!(o.control, Control::Range { .. }));
                let slider = ends.map(|(least, most)| {
                    let now = holds.parse().unwrap_or(least as f32);
                    let step = if o.step > 0. { o.step as f32 } else { 1. };
                    let moved = {
                        let (row, at) = (row.clone(), at.clone());
                        move |this: &mut MpvPage, to: f32, _: When, _: &mut Window, _: &mut Context<MpvPage>| this.set(&row, &at, written(to, step))
                    };
                    let state = self.slide(&format!("slide {key}"), &holds, now, (least as f32, most as f32, step), written, moved, window, cx);
                    let slider = Slider::new(&state).accessibility_label(name);
                    div().id(SharedString::from(format!("mpv-slide:{key}"))).test_support().flex_1().min_w_0().child(slider)
                });
                let browse = matches!(o.control, Control::Text { path: true }).then(|| {
                    let id = SharedString::from(format!("mpv-browse:{key}"));
                    sign(id, Lucide::FolderOpen, tr("MpvConfBrowse")).ghost().on_click(cx.listener(move |this, _, _, cx| {
                        let what = PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some(tr("MpvConfBrowse")) };
                        let at = at.clone();
                        this.in_hand = Some(row.clone());
                        this.browse(what, move |config, file| config.set(at, file.to_string_lossy().into_owned()), cx);
                    }))
                });
                let box_ = match slider {
                    Some(_) => div().w(px(92.)).flex_none().child(box_).into_any_element(),
                    None => box_.into_any_element(),
                };
                h_flex().w_full().gap_2().children(slider).child(box_).children(browse).into_any_element()
            }
        }
    }
}

/// Which icon the list has where nothing of a tab is there.
pub(super) fn icon_of(tab: ConfigTab) -> Lucide {
    match tab {
        ConfigTab::Options => Lucide::SlidersHorizontal,
        ConfigTab::Bindings => Lucide::Keyboard,
        ConfigTab::Scripts => Lucide::Puzzle,
        ConfigTab::Profiles => Lucide::List,
    }
}

#[cfg(test)]
mod tests {
    use super::written;

    #[test]
    fn numbers_are_written_as_somebody_would() {
        assert_eq!(written(9.0001, 1.), "9");
        assert_eq!(written(0.1 + 0.2, 0.1), "0.3");
        assert_eq!(written(-100., 1.), "-100");
    }
}
