//! What is shown in the window's panel.

pub mod favorites;
pub mod home;
pub mod item_menu;
pub mod item_rows;
pub mod library;
pub mod mpv;
pub mod servers;
pub mod settings;
pub mod sign_in;
pub mod welcome;

use essefin_engine::api::Client;
use essefin_engine::api::models::BaseItemDto;
use essefin_engine::jellyfin::images::{backdrop_image_url, backdrop_max_width};
use essefin_engine::jellyfin::marks::{Mark, marked};
use essefin_engine::jellyfin::route::{Route, route_for_item};
use essefin_engine::jellyfin::rows::{CardAction, item_action};
use essefin_engine::jellyfin::session::Session;
use essefin_engine::jellyfin::sign_in::Problem;
use essefin_engine::jellyfin::start::Start;
use essefin_engine::rules::problem::LoadProblem;
use gpui_kit::*;

use crate::look::cards::Touched;
use crate::look::material::Palette;
use crate::look::pictures::Source;
use crate::words::tr;
use item_menu::{Asked, Select};

/// What a page asks of the window around it.
pub enum Said {
    Open(Box<Route>),
    Play(Box<Start>),
    /// After what plays.
    Queue(Vec<BaseItemDto>),
    /// A mix that begins with this item.
    Mix(String),
    Menu(Box<Asked>),
    /// The colour of what is at the top; none: the usual one.
    Colour(Option<u32>),
}

/// Where a card stands, as far as it matters for what is done with it.
pub struct Around {
    /// What a click does.
    pub click: CardAction,
    /// Goes with an item when it is opened.
    pub context: Option<String>,
    pub options: essefin_engine::jellyfin::item_menu::Options,
    pub select: Option<Select>,
}

/// What comes of a touch on a card. The list it stands in, from this one on, is the page's own
/// business: none here for [`CardAction::PlayAllFromHere`].
pub fn dealt(session: &Session, item: &BaseItemDto, how: Touched, around: Around) -> Option<Said> {
    let play = || Said::Play(Box::new(Start::resume(item.clone())));
    match how {
        Touched::Open(_) => match item_action(around.click, item) {
            CardAction::Link => Some(Said::Open(Box::new(route_for_item(item, around.context.as_deref())))),
            CardAction::Play => Some(play()),
            CardAction::InstantMix => item.id.clone().map(Said::Mix),
            CardAction::PlayAllFromHere | CardAction::None => None,
        },
        Touched::Play => Some(play()),
        Touched::Played => {
            session.marks.played(item, !marked(item, Mark::Played));
            None
        }
        Touched::Favourite => {
            session.marks.favorite(item, !marked(item, Mark::Favorite));
            None
        }
        Touched::Menu(at) => Some(Said::Menu(Box::new(Asked { item: item.clone(), options: around.options, at, select: around.select }))),
        Touched::Pick => None,
    }
}

/// The picture to lie behind a page about this item.
pub fn backdrop(client: &Client, item: &BaseItemDto, window: &Window) -> Option<Source> {
    let (view, scale) = (window.viewport_size(), window.scale_factor());
    let width = backdrop_max_width(f64::from(view.width * scale), f64::from(view.height * scale));
    backdrop_image_url(client, item, Some(width)).map(|url| Source { client: client.clone(), url, width })
}

/// Why something did not come.
pub fn load_problem_text(problem: LoadProblem) -> SharedString {
    tr(match problem {
        LoadProblem::NoAnswer => "LoadErrorNoAnswer",
        LoadProblem::Server => "LoadErrorServer",
        LoadProblem::NotAllowed => "LoadErrorNotAllowed",
        LoadProblem::Gone => "ItemGone",
    })
}

/// Which text says so.
pub fn problem_text(problem: Problem) -> SharedString {
    tr(match problem {
        Problem::WrongPassword => "MessageInvalidUser",
        Problem::NotAllowed => "MessageUnauthorizedUser",
        Problem::NoAnswer => "MessageUnableToConnectToServer",
        Problem::TooOld => "MessageServerTooOld",
        Problem::NotAServer => "MessageNotAServer",
        Problem::QuickConnectEnded => "QuickConnectDeactivated",
    })
}

fn problem_line(problem: Problem, p: Palette) -> Div {
    div().text_sm().text_color(p.error).child(problem_text(problem))
}

/// A text field with its name above it.
fn field(label: SharedString, input: impl IntoElement, p: Palette) -> Div {
    div().flex().flex_col().gap_1().child(div().text_xs().text_color(p.on_surface_variant).child(label)).child(input)
}
