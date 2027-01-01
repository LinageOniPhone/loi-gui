//! "Download prebuilt" screen.
//!
//! Stub for now: no releases exist yet anywhere in the org. A later phase
//! lists and downloads GitHub Releases for the selected board/rom/root
//! combo (`loi_cli::release`, not written yet) and lays the files out
//! exactly where `loi_cli::install::Inputs::locate` expects them; see the
//! workspace plan's Phase 5. Keep this function's signature stable --
//! `app.rs` already calls it from both the Beginner Source step and the
//! Advanced dashboard.

use rune::tok::{self, type_};
use rune::{El, col, text};

use crate::state::AppState;

pub fn screen(_s: &AppState) -> El {
    let t = tok::theme(true);
    col().gap(8.0).child(
        text("No releases published yet. Build from source instead for now.")
            .font(type_::BODY)
            .color(t.text_secondary),
    )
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
