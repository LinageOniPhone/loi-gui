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

use rune::{App, AppSpec};

use state::AppState;

fn main() {
    let app = App::new(AppSpec::<AppState> {
        scenes: &[("advanced", |s| s.mode = state::Mode::Advanced)],
        ..AppSpec::new("LinageOniPhone", (480.0, 320.0), AppState::default, app::view)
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
