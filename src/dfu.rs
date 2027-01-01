//! Live device-state / DFU animation panel.
//!
//! Stub for now: always reports `Disconnected`. A later phase wires this to
//! `loi_cli::launch::poll_device` on a background poll loop and animates
//! the transitions (Disconnected -> Normal/Recovery/M1n1 -> AwaitingDfu ->
//! Dfu -> Uploading -> HandoffDone); see the workspace plan's Phase 3.
//! Keep this function's signature stable -- `app.rs` already calls it from
//! both the Beginner Flash step and the Advanced dashboard.

use loi_cli::progress::DeviceMode;
use rune::tok::{self, type_};
use rune::{El, el, text};

use crate::state::AppState;

/// Renders the current device mode. `_s` is unused by the stub but kept so
/// the real implementation can read `s.workspace` (to find the `orchard`
/// checkout to poll) without changing this function's signature.
pub fn panel(_s: &AppState) -> El {
    let t = tok::theme(true);
    let mode = DeviceMode::Disconnected;
    let label = match mode {
        DeviceMode::Disconnected => "Phone: not connected",
        DeviceMode::Normal => "Phone: running iOS",
        DeviceMode::Recovery => "Phone: Recovery Mode",
        DeviceMode::M1n1 => "Phone: bare m1n1",
        DeviceMode::Dfu => "Phone: DFU mode",
        DeviceMode::Unknown => "Phone: unknown state",
    };
    el()
        .key("dfu-panel")
        .child(text(label).font(type_::BODY).color(t.text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_renders_disconnected_by_default() {
        let s = AppState::default();
        let _ = panel(&s);
    }
}
