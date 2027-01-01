//! Install/Flash and Boot screens.
//!
//! `flash_screen` wraps `loi_cli::install::run`; `boot_screen` wraps
//! `loi_cli::launch::run`. Both spawn their call on a plain OS thread (it
//! blocks on `orchard`/USB I/O for minutes) with a `Progress` sink that
//! posts `AppState` mutations back onto the UI thread via `app_handle::get()`
//! -> `AppHandle::update`. `install::run`'s own partition-plan confirmation
//! reads from stdin (`yes: false`) or skips it outright (`yes: true`); a GUI
//! has no stdin, so `flash_screen` shows its own plain-language confirm
//! modal first and then calls `install::run` with `yes: true` -- the plan's
//! actual partition layout still reaches the user because `install()` logs
//! it (`Event::Log`) unconditionally before checking `yes`, so it shows up in
//! the log pane below once the recovery boots and computes it for real.
//!
//! Live DFU state during either screen's device-wait phase comes from the
//! same `dfu::panel` everyone else uses -- `dfu.rs`'s background poll runs
//! unconditionally from startup, independent of whether a flash/boot is
//! actually in progress, so this file never needs its own device polling.

use std::thread;

use loi_cli::install::InstallRequest;
use loi_cli::launch::LaunchRequest;
use loi_cli::progress::{Event, Progress};
use rune::tok::{self, type_};
use rune::{El, col, el, row, text};

use crate::app_handle;
use crate::dfu;
use crate::state::{AppState, TaskState};

fn flash_state(s: &mut AppState) -> &mut TaskState {
    &mut s.flash
}

fn boot_state(s: &mut AppState) -> &mut TaskState {
    &mut s.boot
}

/// Applies one `Progress` event to whichever `TaskState` `which` selects, on
/// the UI thread, via the global `AppHandle`. `which` is a plain `fn` pointer
/// (not a closure), so it's trivially `Send + Sync + 'static` without having
/// to smuggle anything else across the thread boundary.
fn apply_event(which: fn(&mut AppState) -> &mut TaskState, ev: Event) {
    let Some(handle) = app_handle::get() else {
        return;
    };
    handle.update(move |s, _tx| {
        let t = which(s);
        match ev {
            Event::Log(line) => t.log.push(line),
            Event::Write {
                label,
                offset,
                total,
            } => t.write = Some((label, offset, total)),
            // `dfu::panel` already shows live device state independent of
            // this run; `Event::Step` has no UI here (that's the Build tab's).
            Event::Device(_) | Event::Step { .. } => {}
        }
    });
}

fn finish(which: fn(&mut AppState) -> &mut TaskState, result: anyhow::Result<()>) {
    let Some(handle) = app_handle::get() else {
        return;
    };
    handle.update(move |s, _tx| {
        let t = which(s);
        t.running = false;
        match result {
            Ok(()) => t.done = true,
            Err(e) => t.error = Some(format!("{e:#}")),
        }
    });
}

/// A thin horizontal bar: a fixed-size track plus a fill sized by `offset /
/// total`. Not `Live`-animated (the skill's `Live<T>`/`Tx::live_only` path is
/// for per-frame values; `Event::Write` already arrives at a coarse,
/// chunk-by-chunk rate, so a plain re-rendered width is enough here).
fn progress_bar(offset: u64, total: u64) -> El {
    let t = tok::theme(true);
    const WIDTH: f32 = 220.0;
    let pct = if total == 0 {
        0.0
    } else {
        (offset as f32 / total as f32).clamp(0.0, 1.0)
    };
    el()
        .key("progress-track")
        .size(WIDTH, 8.0)
        .radius(4.0)
        .fill(t.control_off)
        .child(
            el()
                .key("progress-fill")
                .size(WIDTH * pct, 8.0)
                .radius(4.0)
                .fill(tok::accent(0, true))
                .motion(rune::Spring::new(0.3, 0.0)),
        )
}

fn log_pane(log: &[String]) -> El {
    let t = tok::theme(true);
    let mut pane = col().key("log-pane").gap(2.0);
    for (i, line) in log.iter().rev().take(12).rev().enumerate() {
        pane = pane.child(
            text(line.as_str())
                .font(type_::LABEL)
                .color(t.text_secondary)
                .key(format!("log-line-{i}")),
        );
    }
    pane
}

fn task_status(t: &TaskState) -> El {
    let theme = tok::theme(true);
    let mut status = col().key("task-status").gap(6.0);
    if let Some((label, offset, total)) = &t.write {
        status = status
            .child(
                text(format!(
                    "{label}: {} / {} MiB",
                    offset >> 20,
                    total >> 20
                ))
                .font(type_::LABEL)
                .color(theme.text)
                .key("write-label"),
            )
            .child(progress_bar(*offset, *total));
    }
    if let Some(err) = &t.error {
        status = status.child(
            text(format!("Failed: {err}"))
                .font(type_::BODY)
                .color(theme.text)
                .key("task-error"),
        );
    } else if t.done {
        status = status.child(
            text("Done.")
                .font(type_::BODY)
                .color(theme.text)
                .key("task-done"),
        );
    }
    status.child(log_pane(&t.log))
}

pub fn flash_screen(s: &AppState) -> El {
    let t = tok::theme(true);
    let board = s.board;
    let workspace = s.workspace.clone();
    let disabled = s.flash.running || workspace.is_none();

    let flash_button = el()
        .key("install-start")
        .role("button")
        .label("Flash")
        .focusable(true)
        .on_press(move |s: &mut AppState| {
            if !s.flash.running && s.workspace.is_some() {
                s.flash.confirm_open = true;
            }
        })
        .child(
            text(if disabled { "Flashing..." } else { "Flash" })
                .font(type_::BODY)
                .color(if disabled { t.text_secondary } else { t.text }),
        );

    let mut column = col()
        .gap(8.0)
        .child(dfu::panel(s))
        .child(
            text(format!(
                "{} -- {}",
                board.label(),
                if s.workspace.is_some() {
                    "ready to flash the images in out/<board>/images and boot/"
                } else {
                    "no loi-workspace checkout found -- run loi-gui from inside one"
                }
            ))
            .color(t.text_secondary),
        )
        .child(flash_button)
        .child(task_status(&s.flash));

    if s.flash.confirm_open {
        column = column.child(confirm_modal(board));
    }
    column
}

fn confirm_modal(board: crate::state::Board) -> El {
    let t = tok::theme(true);
    let cancel = el()
        .key("flash-cancel")
        .role("button")
        .label("Cancel")
        .focusable(true)
        .on_press(|s: &mut AppState| s.flash.confirm_open = false)
        .child(text("Cancel").color(t.text));
    let confirm = el()
        .key("flash-confirm")
        .role("button")
        .label("Confirm")
        .focusable(true)
        .on_press(move |s: &mut AppState| {
            s.flash.confirm_open = false;
            s.flash.running = true;
            s.flash.done = false;
            s.flash.error = None;
            s.flash.log.clear();
            s.flash.write = None;
            let workspace = s.workspace.clone();
            let board_id = board.id().to_string();
            thread::spawn(move || {
                let progress = Progress::new(move |ev| apply_event(flash_state, ev));
                let result = loi_cli::install::run(InstallRequest {
                    workspace,
                    board: board_id,
                    layout: Default::default(),
                    dry_run_disk: None,
                    no_boot: false,
                    update_vendor: false,
                    update_system: false,
                    busy_cpu: false,
                    yes: true,
                    progress,
                });
                finish(flash_state, result);
            });
        })
        .child(text("Confirm").color(t.text));
    col()
        .key("flash-confirm-modal")
        .gap(8.0)
        .fill(t.control_off)
        .radius(8.0)
        .child(
            text(format!(
                "This boots the loi recovery over DFU and writes loi_vendor + \
                 loi_system for {} in free space. APFS, iOS, and every other \
                 partition are left untouched. Continue?",
                board.label()
            ))
            .color(t.text),
        )
        .child(row().gap(8.0).child(cancel).child(confirm))
}

pub fn boot_screen(s: &AppState) -> El {
    let t = tok::theme(true);
    let board = s.board;
    let disabled = s.boot.running || s.workspace.is_none();

    let boot_button = el()
        .key("boot-start")
        .role("button")
        .label("Boot")
        .focusable(true)
        .on_press(move |s: &mut AppState| {
            if s.boot.running || s.workspace.is_none() {
                return;
            }
            s.boot.running = true;
            s.boot.done = false;
            s.boot.error = None;
            s.boot.log.clear();
            s.boot.write = None;
            let workspace = s.workspace.clone();
            let board_id = board.id().to_string();
            thread::spawn(move || {
                let progress = Progress::new(move |ev| apply_event(boot_state, ev));
                // AGENTS.md: always boot with the USB serial console when
                // testing/debugging, so full kernel + early-init logs land in
                // out/<board>/last-boot.log as well as this log pane.
                let result = loi_cli::launch::run(LaunchRequest {
                    workspace,
                    board: Some(board_id),
                    entry: None,
                    proxy: false,
                    console: true,
                    usb_console: true,
                    busy_cpu: false,
                    stock_m1n1: false,
                    no_cpuidle: false,
                    dry_run: false,
                    progress,
                });
                finish(boot_state, result);
            });
        })
        .child(
            text(if disabled { "Booting..." } else { "Boot" })
                .font(type_::BODY)
                .color(if disabled { t.text_secondary } else { t.text }),
        );

    col()
        .gap(8.0)
        .child(dfu::panel(s))
        .child(
            text(format!(
                "{} -- boots with the USB serial console on, logging to \
                 out/<board>/last-boot.log",
                board.label()
            ))
            .color(t.text_secondary),
        )
        .child(boot_button)
        .child(task_status(&s.boot))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_screens_render_for_the_default_state() {
        let s = AppState::default();
        let _ = flash_screen(&s);
        let _ = boot_screen(&s);
    }

    #[test]
    fn flash_screen_renders_the_confirm_modal_when_open() {
        let mut s = AppState::default();
        s.flash.confirm_open = true;
        let _ = flash_screen(&s);
    }

    #[test]
    fn task_status_renders_write_progress_error_and_done_states() {
        let mut t = TaskState {
            write: Some(("loi_vendor".into(), 512 << 20, 1024 << 20)),
            ..Default::default()
        };
        let _ = task_status(&t);
        t.error = Some("boom".into());
        let _ = task_status(&t);
        let done = TaskState {
            done: true,
            ..Default::default()
        };
        let _ = task_status(&done);
    }

    #[test]
    fn progress_bar_clamps_when_total_is_zero_or_offset_exceeds_it() {
        let _ = progress_bar(0, 0);
        let _ = progress_bar(5, 4);
    }
}
