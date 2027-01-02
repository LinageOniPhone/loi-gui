//! Watches the phone and the disk from a background thread, from startup,
//! whatever screen is showing. What it finds lands in `AppState::device` and
//! `AppState::images`; `coach.rs` turns the device mode into guidance.

use std::time::Duration;

use rune::AppHandle;

use crate::state::{AppState, Board, Images};

/// Often enough to catch the phone dropping off USB as its screen goes
/// black, which is the coach's cue. `loi launch` polls at this rate too, and
/// one `orchard devices --json` takes about 50 ms.
const INTERVAL: Duration = Duration::from_millis(400);

/// Never returns, unless there is no workspace to poll from. Call from a
/// plain thread: `poll_device` blocks on a subprocess.
pub fn poll_forever(handle: AppHandle<AppState>, workspace: std::path::PathBuf) {
    let Ok(paths) = loi_cli::build::paths(Some(workspace)) else {
        return;
    };
    let mut round = 0u64;
    loop {
        let device = loi_cli::launch::poll_device(&paths.orchard);
        let images = round
            .is_multiple_of(5)
            .then(|| [Board::D221, Board::D22].map(|b| Images::check(&paths.out, b)));
        handle.update_if(move |s: &mut AppState, tx| {
            let images = images.map_or(s.images, Some);
            let changed = s.device != device || s.images != images;
            s.device = device;
            s.images = images;
            if changed {
                // Rune lands changes that no input caused without motion;
                // this one is the phone's doing, and should be seen.
                tx.animated();
            }
            changed
        });
        round = round.wrapping_add(1);
        std::thread::sleep(INTERVAL);
    }
}
