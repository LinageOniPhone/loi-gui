//! "Build from source" screen.
//!
//! Stub for now: a disabled-looking Build button and an empty checklist. A
//! later phase wires this to `loi_cli::build::run` on a background task,
//! with `Progress` events driving a per-`build::Step` checklist and a raw
//! log pane; see the workspace plan's Phase 4. Keep this function's
//! signature stable -- `app.rs` already calls it from both the Beginner
//! Source step and the Advanced dashboard.

use rune::tok::{self, type_};
use rune::{El, col, el, text};

use crate::state::AppState;

pub fn screen(s: &AppState) -> El {
    let t = tok::theme(true);
    let board = s.board.label();
    let button = el()
        .key("build-start")
        .role("button")
        .label("Build")
        .focusable(true)
        .child(text("Build").font(type_::BODY).color(t.text_secondary));
    col()
        .gap(8.0)
        .child(text(format!("Build {board} from source (not started)")).color(t.text_secondary))
        .child(button)
        .child(text("No build steps yet.").color(t.text_secondary))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_renders_for_the_default_state() {
        let s = AppState::default();
        let _ = screen(&s);
    }
}
