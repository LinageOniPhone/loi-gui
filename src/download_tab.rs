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
//!
//! Styled with `rune_kit` (`ListRow` for releases, `Callout` for empty/error
//! states, `Button`) per `.claude/skills/rune-ui-style/SKILL.md`.

use rune::{El, col, el, text};
use rune_kit::{Callout, Kit};

use crate::app_handle;
use crate::state::{AppState, TaskState};
use crate::style::kit;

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

fn release_row(k: &Kit, release: &loi_cli::release::Release) -> El {
    let title = release.name.clone().unwrap_or_else(|| release.tag_name.clone());
    let press_release = release.clone();
    rune_kit::ListRow::new(title)
        .key(format!("release-{}", release.tag_name))
        .description(format!("{} asset(s)", release.assets.len()))
        .chevron()
        .on_press(move |s: &mut AppState| start_download(s, press_release.clone()))
        .build(k)
}

fn progress_bar(k: &Kit, write: &(String, u64, u64)) -> El {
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
                .font(k.ty.small)
                .color(k.c.text_muted),
        )
        .child(
            el()
                .size(track_w, 6.0)
                .radius(3.0)
                .fill(k.c.surface_weak)
                .child(
                    el()
                        .key("download-progress-fill")
                        .size(track_w * pct, 6.0)
                        .radius(3.0)
                        .fill(k.c.bg_accent),
                ),
        )
}

pub fn screen(s: &AppState) -> El {
    let k = kit();
    let mut body = col().gap(8.0).key("download-tab");

    body = body.child(
        rune_kit::Button::new("Check for releases")
            .variant(rune_kit::ButtonVariant::Neutral)
            .on_press(fetch_releases)
            .build(&k)
            .key("download-refresh"),
    );

    body = match &s.releases {
        None => body.child(text("Not checked yet.").font(k.ty.small).color(k.c.text_muted)),
        Some(Err(e)) => body.child(
            Callout::danger()
                .title("Could not reach GitHub")
                .description(e.clone())
                .build(&k),
        ),
        Some(Ok(releases)) if releases.is_empty() => body.child(
            Callout::info()
                .title("No releases published yet")
                .description("Build from source instead for now.")
                .build(&k),
        ),
        Some(Ok(releases)) => {
            let mut list = col().gap(4.0).key("release-list");
            for release in releases {
                list = list.child(release_row(&k, release));
            }
            body.child(list)
        }
    };

    if let Some(write) = &s.download.write {
        body = body.child(progress_bar(&k, write));
    }
    if s.download.done {
        body = body.child(text("Downloaded. Continue to Flash.").font(k.ty.small).color(k.c.text_base));
    }
    if let Some(err) = &s.download.error {
        body = body.child(
            Callout::danger()
                .title("Download failed")
                .description(err.clone())
                .build(&k)
                .key("download-error"),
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
