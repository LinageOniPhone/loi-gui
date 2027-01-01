//! LinageOniPhone GUI: build, flash and boot LineageOS/Evolution X on
//! iPhone X, with a guided Beginner wizard and a full Advanced dashboard
//! over the same `loi-cli` backend. See `app.rs` for the shell/routing and
//! `state.rs` for the shared `AppState`.

#![forbid(unsafe_code)]

mod app;
mod app_handle;
mod build_tab;
mod dfu;
mod download_tab;
mod install_tab;
mod state;
mod style;

use rune::{App, AppSpec};

use state::AppState;

fn main() {
    let app = App::new(AppSpec::<AppState> {
        // Named scenes so `--scene NAME --snap out.png` can jump straight to
        // a representative screen for documentation screenshots, without
        // scripting clicks through the wizard every time; see README.md.
        scenes: &[
            ("advanced", |s| s.mode = state::Mode::Advanced),
            ("wizard-source", |s| s.wizard_step = state::WizardStep::Source),
            ("wizard-flash", |s| s.wizard_step = state::WizardStep::Flash),
        ],
        // The actual fonts `style::kit()`'s OpenCode theme was designed
        // against (Inter + IBM Plex Mono) -- without these the theme's
        // `k.ty.*` text styles fall back to a system font and don't read the
        // same way. See `rune_theme_opencode::{FONTS, FAMILIES}`.
        fonts: rune_theme_opencode::FONTS,
        families: rune_theme_opencode::FAMILIES,
        ..AppSpec::new("LinageOniPhone", (980.0, 640.0), AppState::default, app::view)
    });
    // Let background threads (Flash/Boot/Build/Download) post `AppState`
    // updates from off the UI thread; see app_handle.rs.
    app_handle::set(app.handle());
    // Live phone-state polling runs on its own, from startup, independent of
    // any button press -- see dfu.rs.
    std::thread::spawn(|| {
        if let Some(handle) = app_handle::get() {
            dfu::poll_forever(handle);
        }
    });
    app.run();
}
