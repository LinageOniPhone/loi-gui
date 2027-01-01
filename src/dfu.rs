//! Live device-state / DFU animation panel.
//!
//! Polled independently of whatever screen is on: `main.rs` starts a
//! background thread (`poll_forever`) at startup that calls
//! `loi_cli::launch::poll_device` roughly once a second and pushes the
//! result into `AppState::device` via `AppHandle::update`, so the phone's
//! real USB state is always visible here -- not just while a build/install/
//! boot flow is actively driving it. `panel` just renders whatever
//! `AppState::device` currently holds; it has no knowledge of polling.
//!
//! Styled as a `rune_kit::Badge` (semantic success/warning/neutral variant)
//! rather than a hand-picked colored dot, per `.claude/skills/rune-ui-style/
//! SKILL.md`'s "status dots" note: a bare dot with no semantic mapping is
//! the ugly version; a badge with one is fine.

use std::time::Duration;

use loi_cli::progress::DeviceMode;
use rune::{AppHandle, El};
use rune_kit::{Badge, BadgeVariant, Kit};

use crate::state::{self, AppState};

/// Badge variant, headline and guidance copy for one device state. The
/// guidance text mirrors `loi_cli::launch`'s own DFU-wait messages so the
/// GUI never contradicts what the CLI would have told you in the same
/// situation.
pub(crate) fn describe(device: Option<DeviceMode>) -> (BadgeVariant, &'static str, &'static str) {
    match device {
        None => (
            BadgeVariant::Neutral,
            "Workspace not found",
            "Run loi-gui inside a loi-workspace checkout to see live phone state.",
        ),
        Some(DeviceMode::Disconnected) => (
            BadgeVariant::Neutral,
            "Phone: not connected",
            "Plug in the iPhone X over USB.",
        ),
        Some(DeviceMode::Normal) => (
            BadgeVariant::Accent,
            "Phone: running iOS",
            "Put it into DFU mode: Vol Up -> Vol Down -> hold Side until black -> Side+Vol Down 5s -> Vol Down 10s.",
        ),
        Some(DeviceMode::Recovery) => (
            BadgeVariant::Warning,
            "Phone: Recovery Mode",
            "Run `orchard recovery auto-boot on` to boot iOS, then enter DFU.",
        ),
        Some(DeviceMode::M1n1) => (
            BadgeVariant::Warning,
            "Phone: bare m1n1",
            "Force-reboot to iOS (quick Vol Up, quick Vol Down, hold Side until Apple logo), then enter DFU.",
        ),
        Some(DeviceMode::Dfu) => (BadgeVariant::Success, "Phone: DFU mode", "Ready."),
        Some(DeviceMode::Unknown) => (
            BadgeVariant::Subtle,
            "Phone: unknown state",
            "Unrecognized USB mode; check `orchard devices --json` directly.",
        ),
    }
}

/// Renders the current device mode as a compact status badge: this sits in
/// the persistent header next to the mode toggle, so it must stay small
/// regardless of which state it's in, not grow with the longer guidance
/// text `describe` also returns (a Flash/Boot screen that wants that full
/// guidance can call `describe` itself). Reads `s.device`, which only the
/// background poll loop (`poll_forever`, driven from `main.rs`) writes.
pub fn panel(s: &AppState, k: &Kit) -> El {
    let (variant, label, _detail) = describe(s.device);
    Badge::new(label).variant(variant).build(k).key("dfu-panel")
}

/// Polls the phone's USB mode roughly once a second and pushes it into
/// `AppState::device`. Call from a plain `std::thread::spawn`, never from the
/// UI thread -- `loi_cli::launch::poll_device` shells out to `orchard
/// devices --json` and blocks on it. Returns (never loops) if no
/// loi-workspace checkout can be found, leaving `AppState::device` at its
/// `None` default so `panel` shows "Workspace not found" instead of a stale
/// or misleading phone state.
pub fn poll_forever(handle: AppHandle<AppState>) {
    let Some(workspace) = state::find_workspace_root(&std::env::current_dir().unwrap_or_default())
    else {
        return;
    };
    let Ok(paths) = loi_cli::build::paths(Some(workspace)) else {
        return;
    };
    loop {
        let mode = loi_cli::launch::poll_device(&paths.orchard);
        handle.update(move |s: &mut AppState, _| s.device = mode);
        std::thread::sleep(Duration::from_secs(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_renders_every_device_state_without_panicking() {
        let mut s = AppState::default();
        let k = crate::style::kit();
        for device in [
            None,
            Some(DeviceMode::Disconnected),
            Some(DeviceMode::Normal),
            Some(DeviceMode::Recovery),
            Some(DeviceMode::M1n1),
            Some(DeviceMode::Dfu),
            Some(DeviceMode::Unknown),
        ] {
            s.device = device;
            let _ = panel(&s, &k);
        }
    }

    #[test]
    fn each_device_state_gets_its_own_badge_variant() {
        let (disconnected, ..) = describe(Some(DeviceMode::Disconnected));
        let (normal, ..) = describe(Some(DeviceMode::Normal));
        let (dfu, ..) = describe(Some(DeviceMode::Dfu));
        assert_ne!(disconnected, normal);
        assert_ne!(normal, dfu);
    }
}
