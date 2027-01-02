//! LinageOniPhone GUI: build, flash and boot LineageOS/Evolution X on
//! iPhone X, guided one step at a time or as an Advanced workbench over the
//! same `loi-cli` backend. See `app.rs` for the shell and `coach.rs` for the
//! DFU walkthrough.

#![forbid(unsafe_code)]

mod app;
mod app_handle;
mod build_tab;
mod coach;
mod coach_view;
mod dfu;
mod download_tab;
mod install_tab;
mod phone_art;
mod scenes;
mod space;
mod state;
mod style;

use rune::{App, AppSpec};

use state::AppState;

const SIZE: (f32, f32) = (1240.0, 800.0);
const MIN_SIZE: (f32, f32) = (1180.0, 760.0);

fn main() {
    let app = App::new(AppSpec::<AppState> {
        scenes: scenes::ALL,
        // The fonts `style::kit()`'s base theme was designed against.
        fonts: rune_theme_opencode::FONTS,
        families: rune_theme_opencode::FAMILIES,
        min_size: Some(MIN_SIZE),
        poll: Some(app::poll),
        ..AppSpec::new("LinageOniPhone", SIZE, AppState::default, app::view)
    });
    // Background threads post `AppState` updates through this.
    app_handle::set(app.handle());
    // Screenshots show the scene they name, not whatever is plugged in.
    if !scenes::headless()
        && let Some(workspace) = AppState::default().workspace
    {
        let handle = app.handle();
        std::thread::spawn(move || dfu::poll_forever(handle, workspace));
    }
    app.run();
}
