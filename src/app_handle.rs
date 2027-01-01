//! Global handle so background threads spawned by a tab's button (flashing,
//! booting, building, downloading) can post `AppState` mutations back onto
//! the UI thread via `AppHandle::update`. Registered once from `main.rs`
//! right after `App::new`, before `.run()`.

use std::sync::OnceLock;

use rune::AppHandle;

use crate::state::AppState;

static HANDLE: OnceLock<AppHandle<AppState>> = OnceLock::new();

/// Called once from `main.rs`. A second call is a no-op (there's only ever one app).
pub fn set(handle: AppHandle<AppState>) {
    let _ = HANDLE.set(handle);
}

/// `None` only before `main` registers the handle (never, in practice, once
/// the app has started) -- callers should treat `None` as "drop this update".
pub fn get() -> Option<AppHandle<AppState>> {
    HANDLE.get().cloned()
}
