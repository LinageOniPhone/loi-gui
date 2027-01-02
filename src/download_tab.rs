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

use loi_cli::lineage::Rom;
use rune::{Color, El, ScrollSpec, col, el, icon, row, text};
use rune_kit::{Kit, Spinner};
use rune_theme_opencode::icons;

use crate::app_handle;
use crate::state::{AppState, Images, TaskState};
use crate::style::{self, Tone};

const REPO: &str = "LinageOniPhone/loi-workspace";

/// Asks GitHub for the release list, once. Runs when "Download" is picked.
pub fn fetch_releases(s: &mut AppState) {
    if s.releases.is_some() || s.releases_loading {
        return;
    }
    let Some(handle) = app_handle::get() else {
        return;
    };
    s.releases_loading = true;
    std::thread::spawn(move || {
        let result = loi_cli::release::list_releases(REPO).map_err(|e| e.to_string());
        handle.update(move |s: &mut AppState, tx| {
            s.releases_loading = false;
            s.releases = Some(result);
            tx.animated();
        });
    });
}

/// Which system a release is, if its name says so.
fn release_rom(release: &loi_cli::release::Release) -> Option<Rom> {
    let name = format!(
        "{} {}",
        release.tag_name,
        release.name.as_deref().unwrap_or("")
    )
    .to_lowercase();
    match (name.contains("lineage"), name.contains("evolution")) {
        (true, false) => Some(Rom::Lineage),
        (false, true) => Some(Rom::Evolutionx),
        _ => None,
    }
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
            Images::mark(&paths.out, board_id, release_rom(&release))?;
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

fn release_row(s: &AppState, k: &Kit, release: &loi_cli::release::Release) -> El {
    let title = release.name.as_deref().unwrap_or(&release.tag_name);
    let bytes: u64 = release.assets.iter().map(|a| a.size).sum();
    let chosen = release.clone();
    let detail = format!(
        "{}, {} files, {:.1} GB",
        release.tag_name,
        release.assets.len(),
        bytes as f64 / 1e9
    );
    let e = row()
        .w_full()
        .px(16.0)
        .py(13.0)
        .gap(14.0)
        .center_y()
        .child(icon(&icons::CUBE, 20.0).color(k.c.icon_muted))
        .child(
            col()
                .grow(1.0)
                .shrink()
                .gap(2.0)
                .child(
                    text(title)
                        .font(style::LABEL)
                        .color(k.c.text_base)
                        .truncate(),
                )
                .child(
                    text(detail)
                        .font(style::SMALL)
                        .color(k.c.text_muted)
                        .truncate(),
                ),
        )
        .child(icon(&icons::DOWNLOAD, 16.0).color(Tone::Accent.color()));
    let e = style::card(k, e);
    let e = if s.download.running {
        e.opacity(0.5)
    } else {
        style::focusable(k, e)
            .hover(Color::WHITE.alpha(0.04))
            .press_scale(0.99)
            .on_press(move |s: &mut AppState| start_download(s, chosen.clone()))
    };
    e.role("button")
        .label(format!("Download {title}"))
        .key(format!("release-{}", release.tag_name))
}

/// The middle of the panel when there is no list to show.
fn notice(k: &Kit, glyph: El, title: &str, detail: &str, action: Option<El>) -> El {
    let mut e = col()
        .key("release-notice")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .center()
        .gap(6.0)
        .child(
            el().size(44.0, 44.0)
                .radius(12.0)
                .center()
                .mb(6.0)
                .fill(k.c.layer_01)
                .border(1.0, k.c.border_muted)
                .child(glyph),
        )
        .child(text(title).font(style::HEADING).color(k.c.text_base))
        .child(
            style::prose(detail, style::BODY, k.c.text_muted)
                .max_w(360.0)
                .align(rune::Align::Center),
        );
    if let Some(action) = action {
        e = e.child(el().mt(10.0).child(action));
    }
    e
}

fn status(s: &AppState, k: &Kit) -> Option<El> {
    let t = &s.download;
    let bar = style::card(
        k,
        col()
            .key("download-status")
            .w_full()
            .padding(16.0)
            .gap(10.0),
    );
    if let Some(err) = &t.error {
        return Some(
            bar.child(
                text("Download failed")
                    .font(style::LABEL)
                    .color(Tone::Bad.color()),
            )
            .child(
                style::prose(err.clone(), style::SMALL, k.c.text_muted)
                    .max_lines(4)
                    .key("download-error"),
            ),
        );
    }
    if t.done {
        return Some(
            bar.child(
                text("Downloaded and checked. Continue to Flash.")
                    .font(style::LABEL)
                    .color(Tone::Good.color()),
            ),
        );
    }
    let (file, done, total) = t.write.as_ref()?;
    Some(
        bar.child(
            row()
                .w_full()
                .child(
                    text(file.as_str())
                        .font(style::LABEL)
                        .color(k.c.text_base)
                        .grow(1.0),
                )
                .child(
                    text(format!("{} of {} MB", done >> 20, total >> 20))
                        .font(style::SMALL)
                        .color(k.c.text_muted),
                ),
        )
        .child(style::progress(k, *done as f32 / (*total).max(1) as f32)),
    )
}

pub fn screen(s: &AppState, k: &Kit) -> El {
    let again = |label| {
        style::secondary(
            k,
            "download-refresh",
            label,
            Some(&icons::REFRESH),
            |s, _| {
                s.releases = None;
                fetch_releases(s);
            },
        )
    };
    let list = match &s.releases {
        None if s.releases_loading => notice(
            k,
            Spinner::new()
                .size(20.0)
                .color(Tone::Accent.color())
                .build(k),
            "Looking for releases",
            "Asking GitHub what's been published.",
            None,
        ),
        None => notice(
            k,
            icon(&icons::DOWNLOAD, 20.0).color(k.c.icon_muted),
            "See what's available",
            "Finished images are published on GitHub.",
            Some(again("Check for releases")),
        ),
        Some(Err(e)) => notice(
            k,
            icon(&icons::GLOBE, 20.0).color(Tone::Bad.color()),
            "Couldn't reach GitHub",
            e,
            Some(again("Try again")),
        ),
        Some(Ok(releases)) if releases.is_empty() => notice(
            k,
            icon(&icons::CUBE, 20.0).color(k.c.icon_muted),
            "Nothing published yet",
            "No release has been uploaded so far. Building on this computer is the way to go for now.",
            Some(again("Check again")),
        ),
        Some(Ok(releases)) => col()
            .key("release-list")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .padding(14.0)
            .gap(10.0)
            .scroll(ScrollSpec::default())
            .children(releases.iter().map(|r| release_row(s, k, r))),
    };
    let mut e = col()
        .key("download-tab")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(14.0)
        .child(style::well(
            k,
            col()
                .key("releases")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(list),
        ));
    if let Some(status) = status(s, k) {
        e = e.child(status);
    }
    e
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_renders_for_the_default_state() {
        let s = AppState::default();
        let _ = screen(&s, style::kit());
    }

    #[test]
    fn screen_renders_the_empty_release_list() {
        let s = AppState {
            releases: Some(Ok(vec![])),
            ..AppState::default()
        };
        let _ = screen(&s, style::kit());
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
        let _ = screen(&s, style::kit());
    }

    #[test]
    fn screen_renders_progress_and_error_states() {
        let mut s = AppState::default();
        s.download.write = Some(("system.img".into(), 1 << 20, 4 << 20));
        let _ = screen(&s, style::kit());
        s.download.write = None;
        s.download.error = Some("boom".into());
        let _ = screen(&s, style::kit());
    }
}
