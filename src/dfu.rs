//! Live device-state / DFU animation panel.
//!
//! Polled independently of whatever screen is on: `main.rs` starts a
//! background thread (`poll_forever`) at startup that calls
//! `loi_cli::launch::poll_device` roughly once a second and pushes the
//! result into `AppState::device` via `AppHandle::update`, so the phone's
//! real USB state is always visible here -- not just while a build/install/
//! boot flow is actively driving it. `panel` just renders whatever
//! `AppState::device` currently holds; it has no knowledge of polling.

use std::time::Duration;

use loi_cli::progress::DeviceMode;
use rune::tok::{self, type_};
use rune::{AppHandle, Color, El, Spring, el, oklch, row, text};

use crate::state::{self, AppState};

/// Color, headline and guidance copy for one device state. The guidance text
/// mirrors `loi_cli::launch`'s own DFU-wait messages so the GUI never
/// contradicts what the CLI would have told you in the same situation.
fn describe(device: Option<DeviceMode>) -> (Color, &'static str, &'static str) {
    let gray: Color = oklch(0.6, 0.0, 0.0);
    let blue: Color = oklch(0.65, 0.18, 250.0);
    let amber: Color = oklch(0.75, 0.15, 80.0);
    let green: Color = oklch(0.7, 0.18, 145.0);
    match device {
        None => (
            gray,
            "Workspace not found",
            "Run loi-gui inside a loi-workspace checkout to see live phone state.",
        ),
        Some(DeviceMode::Disconnected) => (
            gray,
            "Phone: not connected",
            "Plug in the iPhone X over USB.",
        ),
        Some(DeviceMode::Normal) => (
            blue,
            "Phone: running iOS",
            "Put it into DFU mode: Vol Up -> Vol Down -> hold Side until black -> Side+Vol Down 5s -> Vol Down 10s.",
        ),
        Some(DeviceMode::Recovery) => (
            amber,
            "Phone: Recovery Mode",
            "Run `orchard recovery auto-boot on` to boot iOS, then enter DFU.",
        ),
        Some(DeviceMode::M1n1) => (
            amber,
            "Phone: bare m1n1",
            "Force-reboot to iOS (quick Vol Up, quick Vol Down, hold Side until Apple logo), then enter DFU.",
        ),
        Some(DeviceMode::Dfu) => (green, "Phone: DFU mode", "Ready."),
        Some(DeviceMode::Unknown) => (
            gray,
            "Phone: unknown state",
            "Unrecognized USB mode; check `orchard devices --json` directly.",
        ),
    }
}

/// Renders the current device mode as a compact status chip (dot + one short
/// label): this sits in the persistent header next to the mode toggle, so it
/// must stay small regardless of which state it's in, not grow with the
/// longer guidance text `describe` also returns (a Flash/Boot screen that
/// wants that full guidance can call `describe` itself). Reads `s.device`,
/// which only the background poll loop (`poll_forever`, driven from
/// `main.rs`) writes.
pub fn panel(s: &AppState) -> El {
    let t = tok::theme(true);
    let (color, label, _detail) = describe(s.device);
    let dot = el()
        .key("dfu-dot")
        .size(10.0, 10.0)
        .radius(5.0)
        .fill(color)
        .motion(Spring::new(0.4, 0.0));
    row()
        .key("dfu-panel")
        .gap(8.0)
        .shrink()
        .child(dot)
        .child(
            text(label)
                .font(type_::BODY)
                .color(t.text)
                .key("dfu-label")
                .truncate(),
        )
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
            let _ = panel(&s);
        }
    }

    #[test]
    fn each_device_state_gets_its_own_color() {
        let (disconnected, ..) = describe(Some(DeviceMode::Disconnected));
        let (normal, ..) = describe(Some(DeviceMode::Normal));
        let (dfu, ..) = describe(Some(DeviceMode::Dfu));
        assert_ne!(format!("{disconnected:?}"), format!("{normal:?}"));
        assert_ne!(format!("{normal:?}"), format!("{dfu:?}"));
    }
}
