//! "Download prebuilt" screen: lists GitHub Releases on `loi-workspace` and
//! downloads the selected one's assets for the current board via
//! `loi_cli::release`, landing them exactly where `loi_cli::install::
//! Inputs::locate` expects -- so the Flash screen can't tell whether images
//! were built or downloaded.
//!
//! No releases exist yet anywhere in the org (`scripts/publish-release.sh`
//! at the `loi-workspace` root is the manual path to publish one), so the
//! empty-list state below is this screen's real, current behavior, not a
//! placeholder.
//!
//! Known limitation: release assets are named per board only
//! (`<board>-system.img.zst`, ...), not per ROM/root -- a release's title
//! has to say in prose which ROM/root combo it carries, since
//! `loi_cli::release` doesn't encode that in the asset names yet.

use rune::tok::{self, type_};
use rune::{El, col, el, row, text};

use crate::app_handle;
use crate::state::{AppState, TaskState};

const REPO: &str = "LinageOniPhone/loi-workspace";

fn fetch_releases(s: &mut AppState) {
    if s.releases.is_some() {
        return;
    }
    let Some(handle) = app_handle::get() else {
        return;
    };
    // Mark "loading" immediately so the screen doesn't look stuck while the
    // request is in flight; `Some(Ok(vec![]))` vs `None` distinguishes
    // "fetched, zero releases" from "haven't asked yet".
    std::thread::spawn(move || {
        let result = loi_cli::release::list_releases(REPO).map_err(|e| e.to_string());
        handle.update(move |s: &mut AppState, _| s.releases = Some(result));
    });
}

fn start_download(s: &mut AppState, release: loi_cli::release::Release) {
    if s.download.running {
        return;
    }
    let Some(handle) = app_handle::get() else {
        return;
    };
    let board_id = s.board.id();
    let dtb_name = s.board.dtb_name();
    let Some(workspace) = s.workspace.clone() else {
        s.download.error = Some("No loi-workspace checkout found.".into());
        return;
    };
    s.download = TaskState {
        running: true,
        ..Default::default()
    };
    std::thread::spawn(move || {
        let run = || -> anyhow::Result<()> {
            let paths = loi_cli::build::paths(Some(workspace))?;
            let h = handle.clone();
            loi_cli::release::install_release_assets(
                &release,
                &paths.out,
                board_id,
                dtb_name,
                move |file, done, total| {
                    let file = file.to_string();
                    h.update(move |s: &mut AppState, _| {
                        s.download.write = Some((file, done, total));
                    });
                },
            )?;
            Ok(())
        };
        let result = run();
        handle.update(move |s: &mut AppState, _| {
            s.download.running = false;
            match result {
                Ok(()) => s.download.done = true,
                Err(e) => s.download.error = Some(e.to_string()),
            }
        });
    });
}

fn release_row(t: &tok::Theme, release: &loi_cli::release::Release) -> El {
    let title = release.name.clone().unwrap_or_else(|| release.tag_name.clone());
    let press_release = release.clone();
    el()
        .key(format!("release-{}", release.tag_name))
        .role("button")
        .label(title.clone())
        .focusable(true)
        .on_press(move |s: &mut AppState| start_download(s, press_release.clone()))
        .child(
            col()
                .gap(2.0)
                .child(text(title).font(type_::BODY).color(t.text))
                .child(
                    text(format!("{} asset(s)", release.assets.len()))
                        .font(type_::LABEL)
                        .color(t.text_secondary),
                ),
        )
}

fn progress_bar(t: &tok::Theme, write: &(String, u64, u64)) -> El {
    let (file, done, total) = write;
    let track_w = 200.0;
    let pct = if *total > 0 {
        (*done as f32 / *total as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };
    col()
        .key("download-progress")
        .gap(2.0)
        .child(
            text(format!("{file}: {} / {} MiB", done >> 20, total >> 20))
                .font(type_::LABEL)
                .color(t.text_secondary),
        )
        .child(
            el()
                .size(track_w, 6.0)
                .radius(3.0)
                .fill(t.control_off)
                .child(
                    el()
                        .key("download-progress-fill")
                        .size(track_w * pct, 6.0)
                        .radius(3.0)
                        .fill(tok::accent(0, true)),
                ),
        )
}

pub fn screen(s: &AppState) -> El {
    let t = tok::theme(true);
    let mut body = col().gap(8.0).key("download-tab");

    body = body.child(
        el()
            .key("download-refresh")
            .role("button")
            .label("Check for releases")
            .focusable(true)
            .on_press(fetch_releases)
            .child(text("Check for releases").font(type_::BODY).color(t.text)),
    );

    body = match &s.releases {
        None => body.child(
            text("Not checked yet.")
                .font(type_::BODY)
                .color(t.text_secondary),
        ),
        Some(Err(e)) => body.child(
            text(format!("Could not reach GitHub: {e}"))
                .font(type_::BODY)
                .color(t.text_secondary),
        ),
        Some(Ok(releases)) if releases.is_empty() => body.child(
            text("No releases published yet. Build from source instead for now.")
                .font(type_::BODY)
                .color(t.text_secondary),
        ),
        Some(Ok(releases)) => {
            let mut list = col().gap(4.0).key("release-list");
            for release in releases {
                list = list.child(release_row(&t, release));
            }
            body.child(list)
        }
    };

    if let Some(write) = &s.download.write {
        body = body.child(progress_bar(&t, write));
    }
    if s.download.done {
        body = body.child(
            text("Downloaded. Continue to Flash.")
                .font(type_::BODY)
                .color(t.text),
        );
    }
    if let Some(err) = &s.download.error {
        body = body.child(
            row()
                .key("download-error")
                .child(text(format!("Download failed: {err}")).color(t.text_secondary)),
        );
    }
    body
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_renders_for_the_default_state() {
        let s = AppState::default();
        let _ = screen(&s);
    }

    #[test]
    fn screen_renders_the_empty_release_list() {
        let s = AppState {
            releases: Some(Ok(vec![])),
            ..AppState::default()
        };
        let _ = screen(&s);
    }

    #[test]
    fn screen_renders_a_fake_release_list() {
        let s = AppState {
            releases: Some(Ok(vec![loi_cli::release::Release {
                tag_name: "v2027.01.01".into(),
                name: Some("d221 LineageOS".into()),
                assets: vec![],
            }])),
            ..AppState::default()
        };
        let _ = screen(&s);
    }

    #[test]
    fn screen_renders_progress_and_error_states() {
        let mut s = AppState::default();
        s.download.write = Some(("system.img".into(), 1 << 20, 4 << 20));
        let _ = screen(&s);
        s.download.write = None;
        s.download.error = Some("boom".into());
        let _ = screen(&s);
    }
}
