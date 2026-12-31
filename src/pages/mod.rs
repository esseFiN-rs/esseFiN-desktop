//! What is shown in the window's panel.

pub mod home;
pub mod mpv;
pub mod servers;
pub mod settings;
pub mod sign_in;
pub mod welcome;

use essefin_engine::jellyfin::sign_in::Problem;
use gpui_kit::*;

use crate::look::material::Palette;
use crate::words::tr;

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
