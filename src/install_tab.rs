//! Install/Flash and Boot screens.
//!
//! Stub for now: disabled-looking Install and Boot controls. A later phase
//! wires `flash_screen` to `loi_cli::install::run` (partition plan
//! confirmation as a modal, `Event::Write` driving a per-partition MiB
//! progress bar, `Event::Device` driving the same DFU panel as `dfu.rs`)
//! and `boot_screen` to `loi_cli::launch::run` plus a live tail of
//! `out/<board>/last-boot.log` via `loi_cli::console`; see the workspace
//! plan's Phase 6. Keep both signatures stable -- `app.rs` already calls
//! them from the Beginner Flash/Boot steps and the Advanced dashboard.

use rune::tok::{self, type_};
use rune::{El, col, el, text};

use crate::dfu;
use crate::state::AppState;

pub fn flash_screen(s: &AppState) -> El {
    let t = tok::theme(true);
    let button = el()
        .key("install-start")
        .role("button")
        .label("Install")
        .focusable(true)
        .child(text("Install").font(type_::BODY).color(t.text_secondary));
    col()
        .gap(8.0)
        .child(dfu::panel(s))
        .child(text("Nothing to flash yet -- build or download an image first.").color(t.text_secondary))
        .child(button)
}

pub fn boot_screen(s: &AppState) -> El {
    let t = tok::theme(true);
    let button = el()
        .key("boot-start")
        .role("button")
        .label("Boot")
        .focusable(true)
        .child(text("Boot").font(type_::BODY).color(t.text_secondary));
    col()
        .gap(8.0)
        .child(dfu::panel(s))
        .child(text("Nothing installed yet.").color(t.text_secondary))
        .child(button)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_screens_render_for_the_default_state() {
        let s = AppState::default();
        let _ = flash_screen(&s);
        let _ = boot_screen(&s);
    }
}
