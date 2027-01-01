//! LinageOniPhone GUI: build, flash and boot LineageOS/Evolution X on
//! iPhone X, with a guided Beginner wizard and a full Advanced dashboard
//! over the same `loi-cli` backend. See `app.rs` for the shell/routing and
//! `state.rs` for the shared `AppState`.

#![forbid(unsafe_code)]

mod app;
mod build_tab;
mod dfu;
mod download_tab;
mod install_tab;
mod state;

use rune::AppSpec;

use state::AppState;

fn main() {
    rune::run(AppSpec::<AppState> {
        scenes: &[("advanced", |s| s.mode = state::Mode::Advanced)],
        ..AppSpec::new("LinageOniPhone", (480.0, 320.0), AppState::default, app::view)
    });
}
