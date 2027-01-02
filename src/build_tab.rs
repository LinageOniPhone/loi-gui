//! "Build from source" screen.
//!
//! The "Build" button starts `loi_cli::build::run` on a background thread
//! for the board/rom/root already chosen elsewhere in `AppState`; progress
//! comes back through `Progress` -> `apply_event` -> `AppHandle::update`
//! (the same cross-thread bridge `dfu.rs`'s poller and `app_handle.rs` set
//! up), landing in `AppState::build` for this screen to render. Real
//! `loi build` runs need ~300 GB of LineageOS sources and a phone to flash
//! against, so this is verified with a unit test on `apply_event` plus
//! headless snapshots of hand-built `BuildState`s, not a live build.

use anyhow::Context;
use loi_cli::build::{BuildRequest, Step};
use loi_cli::progress::{Event, Progress, StepState as Stage};
use rune::{El, ScrollSpec, Spring, col, el, icon, row, text};
use rune_kit::{Kit, Spinner};
use rune_theme_opencode::icons;

use crate::state::{AppState, Images};
use crate::style::{self, Tone};

/// The 7 canonical steps, in the order `loi build` reports them.
pub const STEPS: [Step; 7] = [
    Step::Kernel,
    Step::Firmware,
    Step::Vendor,
    Step::Recovery,
    Step::Lineage,
    Step::Images,
    Step::Boot,
];

/// Matches `loi-cli`'s own `build::step_label` (private to that crate, so
/// this is the same 7-arm match, not a different mapping).
fn step_label(step: Step) -> &'static str {
    match step {
        Step::Kernel => "kernel",
        Step::Firmware => "firmware",
        Step::Vendor => "vendor",
        Step::Recovery => "recovery",
        Step::Lineage => "lineage",
        Step::Images => "images",
        Step::Boot => "boot",
    }
}

fn step_title(step: Step) -> &'static str {
    match step {
        Step::Kernel => "Kernel",
        Step::Firmware => "Firmware",
        Step::Vendor => "Vendor",
        Step::Recovery => "Recovery",
        Step::Lineage => "LineageOS",
        Step::Images => "Images",
        Step::Boot => "Boot files",
    }
}

/// How many recent log lines are kept. A full Android build prints far more
/// than anyone scrolls back through.
const LOG_TAIL: usize = 2000;

#[derive(Debug, Clone, Default)]
pub struct StepProgressInfo {
    pub percent: Option<f64>,
    pub detail: Option<String>,
    pub eta_seconds: Option<u64>,
}

#[derive(Debug, Clone, Default)]
pub struct BuildState {
    pub running: bool,
    pub done: bool,
    pub error: Option<String>,
    pub log: Vec<String>,
    /// Keyed by `step_label`; a step absent from this list hasn't started.
    steps: Vec<(&'static str, Stage)>,
    /// Live percentage, ETA, and detail per step from `Event::StepProgress`.
    progress: Vec<(&'static str, StepProgressInfo)>,
}

impl BuildState {
    pub fn set_step(&mut self, label: &'static str, state: Stage) {
        if let Some(existing) = self.steps.iter_mut().find(|(l, _)| *l == label) {
            existing.1 = state;
        } else {
            self.steps.push((label, state));
        }
    }

    pub fn set_step_progress(
        &mut self,
        label: &'static str,
        percent: Option<f64>,
        detail: Option<String>,
        eta_seconds: Option<u64>,
    ) {
        let info = StepProgressInfo {
            percent,
            detail,
            eta_seconds,
        };
        if let Some(existing) = self.progress.iter_mut().find(|(l, _)| *l == label) {
            existing.1 = info;
        } else {
            self.progress.push((label, info));
        }
    }

    fn status_of(&self, step: Step) -> Option<Stage> {
        let label = step_label(step);
        self.steps
            .iter()
            .find(|(l, _)| *l == label)
            .map(|(_, s)| *s)
    }

    fn progress_of(&self, step: Step) -> Option<&StepProgressInfo> {
        let label = step_label(step);
        self.progress
            .iter()
            .find(|(l, _)| *l == label)
            .map(|(_, info)| info)
    }
}

/// Routes one `Progress` event into `BuildState`. Exposed (not just used
/// inline by `start`) so a unit test can exercise the routing logic without
/// running a real build.
pub fn apply_event(b: &mut BuildState, ev: Event) {
    match ev {
        Event::Step { step, state } => b.set_step(step, state),
        Event::StepProgress {
            step,
            percent,
            detail,
            eta_seconds,
        } => b.set_step_progress(step, percent, detail, eta_seconds),
        Event::Log(line) => {
            b.log.push(line);
            if b.log.len() > LOG_TAIL {
                let drop = b.log.len() - LOG_TAIL;
                b.log.drain(..drop);
            }
        }
        Event::Device(_) | Event::Write { .. } => {}
    }
}

/// Starts a build for the board/rom/root already selected in `AppState`, on
/// a background thread. No-op if one is already running, no loi-workspace
/// checkout was found, or the app handle (set by `main.rs`) isn't ready yet.
fn start(s: &mut AppState) {
    if s.build.running {
        return;
    }
    let Some(workspace) = s.workspace.clone() else {
        return;
    };
    let Some(handle) = crate::app_handle::get() else {
        return;
    };
    s.build = BuildState {
        running: true,
        ..BuildState::default()
    };

    let board = s.board.id().to_string();
    let rom = s.rom;
    let root = s.root.build_flag().to_string();
    std::thread::spawn(move || {
        let progress_handle = handle.clone();
        let progress = Progress::new(move |ev: Event| {
            progress_handle.update(move |s: &mut AppState, _| apply_event(&mut s.build, ev));
        });
        let out = loi_cli::build::paths(Some(workspace.clone())).map(|p| p.out);
        let result = loi_cli::build::run(BuildRequest {
            workspace: Some(workspace),
            boards: vec![board.clone()],
            steps: Vec::new(),
            jobs: None,
            generic_ramdisk: None,
            gsi: None,
            rom: Some(rom),
            root: Some(root),
            progress,
        });
        // So the Flash screen can say which system these images are.
        let result = result.and_then(|()| {
            Images::mark(&out?, &board, Some(rom)).context("noting which system was built")
        });
        handle.update(move |s: &mut AppState, _| {
            s.build.running = false;
            match result {
                Ok(()) => s.build.done = true,
                Err(e) => s.build.error = Some(format!("{e:#}")),
            }
        });
    });
}

/// A step's mark: waiting, turning, done or failed.
fn stage_mark(status: Option<Stage>, k: &Kit) -> El {
    let e = el().key("mark").size(20.0, 20.0).radius(10.0).center();
    match status {
        None => e.border(1.5, k.c.border_base),
        Some(Stage::Started) => e.child(
            Spinner::new()
                .size(18.0)
                .color(Tone::Accent.color())
                .build(k),
        ),
        Some(Stage::Done) => e
            .fill(Tone::Good.color().alpha(0.18))
            .child(icon(&icons::CHECK, 13.0).color(Tone::Good.color())),
        Some(Stage::Failed) => e
            .fill(Tone::Bad.color().alpha(0.18))
            .child(icon(&icons::CLOSE, 13.0).color(Tone::Bad.color())),
    }
}

fn format_eta_short(secs: u64) -> String {
    if secs < 60 {
        format!("{secs}s")
    } else if secs < 3600 {
        format!("{}m {:02}s", secs / 60, secs % 60)
    } else {
        format!("{}h {:02}m", secs / 3600, (secs % 3600) / 60)
    }
}

fn checklist(s: &AppState, k: &Kit) -> El {
    col()
        .key("build-checklist")
        .w_full()
        .gap(1.0)
        .children(STEPS.iter().map(|&step| {
            let status = s.build.status_of(step);
            let ink = match status {
                None => k.c.text_faint,
                Some(Stage::Done) => k.c.text_muted,
                Some(_) => k.c.text_base,
            };
            let title_text = if status == Some(Stage::Started)
                && let Some(info) = s.build.progress_of(step)
            {
                match (info.percent, info.eta_seconds) {
                    (Some(p), Some(eta)) if eta > 0 => {
                        format!("{} ({p:.0}% · {})", step_title(step), format_eta_short(eta))
                    }
                    (Some(p), _) => format!("{} ({p:.0}%)", step_title(step)),
                    _ => step_title(step).to_owned(),
                }
            } else {
                step_title(step).to_owned()
            };
            row()
                .key(format!("step-{}", step_label(step)))
                .h(34.0)
                .gap(12.0)
                .center_y()
                .motion(Spring::SMOOTH)
                .child(stage_mark(status, k))
                .child(
                    text(title_text)
                        .font(if status == Some(Stage::Started) {
                            style::LABEL
                        } else {
                            style::BODY
                        })
                        .color(ink)
                        .truncate(),
                )
        }))
}

/// How many of the steps are done, for the pipeline and the button's caption.
pub fn steps_done(s: &AppState) -> usize {
    STEPS
        .iter()
        .filter(|&&step| s.build.status_of(step) == Some(Stage::Done))
        .count()
}

pub fn build_button(s: &AppState, k: &Kit) -> El {
    let label = match (s.build.running, s.build.done || s.build.error.is_some()) {
        (true, _) => "Building",
        (false, true) => "Build again",
        (false, false) => "Start build",
    };
    style::primary(
        k,
        "build-start",
        label,
        None,
        !s.build.running && s.workspace.is_some(),
        |s, _| start(s),
    )
}

/// Steps on the left, log on the right.
pub fn screen(s: &AppState, k: &Kit) -> El {
    let (tone, note) = if s.build.running {
        let active_detail = STEPS.iter().find_map(|&step| {
            (s.build.status_of(step) == Some(Stage::Started))
                .then(|| s.build.progress_of(step)?.detail.as_deref())
                .flatten()
        });
        let summary = match active_detail {
            Some(detail) => format!("{} of {} steps done · {detail}", steps_done(s), STEPS.len()),
            None => format!("{} of {} steps done", steps_done(s), STEPS.len()),
        };
        (k.c.text_muted, summary)
    } else if s.build.done {
        (Tone::Good.color(), "Build finished".to_owned())
    } else if let Some(err) = &s.build.error {
        (Tone::Bad.color(), err.clone())
    } else {
        (
            k.c.text_muted,
            "Needs about 300 GB free and a few hours.".to_owned(),
        )
    };
    let plan = style::card(
        k,
        col()
            .key("build-plan")
            .w(224.0)
            .h_full()
            .min_h(0.0)
            .padding(16.0)
            .gap(12.0)
            .child(
                col()
                    .key("build-plan-list")
                    .w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .scroll(ScrollSpec::default())
                    .gap(10.0)
                    .child(checklist(s, k))
                    .child(
                        style::prose(note, style::SMALL, tone)
                            .max_lines(4)
                            .key("build-note"),
                    ),
            )
            .child(build_button(s, k)),
    );
    row()
        .key("build-screen")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(14.0)
        .child(plan)
        .child(
            col()
                .grow(1.0)
                .shrink()
                .h_full()
                .min_h(0.0)
                .child(style::console(
                    k,
                    "build-log",
                    &s.build.log,
                    "The build log appears here",
                )),
        )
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
    fn start_is_a_harmless_no_op_without_a_workspace_or_app_handle() {
        // Neither a test process nor a headless `Runtime` calls `main()`, so
        // `app_handle::get()` is always `None` here -- `start` must bail out
        // quietly (no panic, no thread spawned) rather than assume it's set.
        let mut s = AppState {
            workspace: None,
            ..AppState::default()
        };
        start(&mut s);
        assert!(!s.build.running);
    }

    #[test]
    fn apply_event_routes_step_log_and_ignores_device_and_write() {
        let mut b = BuildState::default();

        apply_event(
            &mut b,
            Event::Step {
                step: "kernel",
                state: Stage::Started,
            },
        );
        assert_eq!(b.status_of(Step::Kernel), Some(Stage::Started));
        assert_eq!(b.status_of(Step::Firmware), None);

        apply_event(
            &mut b,
            Event::Step {
                step: "kernel",
                state: Stage::Done,
            },
        );
        assert_eq!(b.status_of(Step::Kernel), Some(Stage::Done));

        apply_event(&mut b, Event::Log("hello".into()));
        assert_eq!(b.log, vec!["hello".to_string()]);

        apply_event(&mut b, Event::Device(loi_cli::progress::DeviceMode::Dfu));
        apply_event(
            &mut b,
            Event::Write {
                label: "loi_system".into(),
                offset: 0,
                total: 1,
            },
        );
        assert_eq!(
            b.log.len(),
            1,
            "Device/Write events must not touch the log or steps"
        );
    }

    #[test]
    fn apply_event_caps_the_log_at_its_tail_length() {
        let mut b = BuildState::default();
        for i in 0..(LOG_TAIL + 10) {
            apply_event(&mut b, Event::Log(format!("line {i}")));
        }
        assert_eq!(b.log.len(), LOG_TAIL);
        assert_eq!(b.log.first().unwrap(), &format!("line {}", 10));
        assert_eq!(b.log.last().unwrap(), &format!("line {}", LOG_TAIL + 9));
    }

    #[test]
    fn screen_renders_mid_build_finished_and_failed_states() {
        let mut s = AppState::default();
        s.build.running = true;
        s.build.set_step("kernel", Stage::Done);
        s.build.set_step("firmware", Stage::Started);
        let _ = screen(&s, style::kit());

        s.build.running = false;
        s.build.done = true;
        let _ = screen(&s, style::kit());

        s.build.done = false;
        s.build.error = Some("boom".into());
        let _ = screen(&s, style::kit());
    }
}
