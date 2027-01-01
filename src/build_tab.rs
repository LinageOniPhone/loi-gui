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

use loi_cli::build::{BuildRequest, Step};
use loi_cli::progress::{Event, Progress, StepState as Stage};
use rune::tok::{self, type_};
use rune::{El, col, el, oklch, row, text};

use crate::state::AppState;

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

/// How many recent log lines the screen keeps on screen; older ones are
/// dropped rather than scrolled (no verified scroll-container API to build
/// against yet -- see the workspace plan's Phase 4 notes for a follow-up).
const LOG_TAIL: usize = 200;

#[derive(Debug, Clone, Default)]
pub struct BuildState {
    pub running: bool,
    pub done: bool,
    pub error: Option<String>,
    pub log: Vec<String>,
    /// Keyed by `step_label`; a step absent from this list hasn't started.
    steps: Vec<(&'static str, Stage)>,
}

impl BuildState {
    fn set_step(&mut self, label: &'static str, state: Stage) {
        if let Some(existing) = self.steps.iter_mut().find(|(l, _)| *l == label) {
            existing.1 = state;
        } else {
            self.steps.push((label, state));
        }
    }

    fn status_of(&self, step: Step) -> Option<Stage> {
        let label = step_label(step);
        self.steps
            .iter()
            .find(|(l, _)| *l == label)
            .map(|(_, s)| *s)
    }
}

/// Routes one `Progress` event into `BuildState`. Exposed (not just used
/// inline by `start`) so a unit test can exercise the routing logic without
/// running a real build.
pub fn apply_event(b: &mut BuildState, ev: Event) {
    match ev {
        Event::Step { step, state } => b.set_step(step, state),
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
        let result = loi_cli::build::run(BuildRequest {
            workspace: Some(workspace),
            boards: vec![board],
            steps: Vec::new(),
            jobs: None,
            generic_ramdisk: None,
            gsi: None,
            rom: Some(rom),
            root: Some(root),
            progress,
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

fn step_row(t: &rune::tok::Theme, step: Step, status: Option<Stage>) -> El {
    let gray: rune::Color = oklch(0.6, 0.0, 0.0);
    let blue: rune::Color = oklch(0.65, 0.18, 250.0);
    let green: rune::Color = oklch(0.7, 0.18, 145.0);
    let red: rune::Color = oklch(0.65, 0.2, 25.0);
    let (color, mark) = match status {
        None => (gray, "-"),
        Some(Stage::Started) => (blue, "..."),
        Some(Stage::Done) => (green, "done"),
        Some(Stage::Failed) => (red, "FAILED"),
    };
    let dot = el().key("step-dot").size(8.0, 8.0).radius(4.0).fill(color);
    row()
        .key(format!("step-{}", step_label(step)))
        .gap(8.0)
        .child(dot)
        .child(text(step_title(step)).font(type_::BODY).color(t.text))
        .child(text(mark).font(type_::LABEL).color(t.text_secondary))
}

fn checklist(s: &AppState, t: &rune::tok::Theme) -> El {
    let mut c = col().gap(4.0).key("build-checklist");
    for step in STEPS {
        c = c.child(step_row(t, step, s.build.status_of(step)));
    }
    c
}

fn log_pane(s: &AppState, t: &rune::tok::Theme) -> El {
    let mut c = col().gap(1.0).key("build-log");
    if s.build.log.is_empty() {
        c = c.child(text("No log yet.").color(t.text_secondary));
    } else {
        for line in &s.build.log {
            c = c.child(text(line.clone()).font(type_::LABEL).color(t.text_secondary));
        }
    }
    c
}

pub fn screen(s: &AppState) -> El {
    let t = tok::theme(true);
    let board = s.board.label();
    let status = if s.build.running {
        "Building..."
    } else if s.build.done {
        "Build finished."
    } else if s.build.error.is_some() {
        "Build failed."
    } else {
        "Not started."
    };
    let button = el()
        .key("build-start")
        .role("button")
        .label("Build")
        .focusable(true)
        .disabled(s.build.running)
        .on_press(|s: &mut AppState| start(s))
        .child(text("Build").font(type_::BODY).color(t.text));
    let mut body = col()
        .gap(8.0)
        .child(text(format!("Build {board} from source -- {status}")).color(t.text_secondary))
        .child(button)
        .child(checklist(s, &t));
    if let Some(err) = &s.build.error {
        body = body.child(text(format!("Error: {err}")).color(oklch(0.65, 0.2, 25.0)));
    }
    body.child(log_pane(s, &t))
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

        apply_event(&mut b, Event::Step { step: "kernel", state: Stage::Started });
        assert_eq!(b.status_of(Step::Kernel), Some(Stage::Started));
        assert_eq!(b.status_of(Step::Firmware), None);

        apply_event(&mut b, Event::Step { step: "kernel", state: Stage::Done });
        assert_eq!(b.status_of(Step::Kernel), Some(Stage::Done));

        apply_event(&mut b, Event::Log("hello".into()));
        assert_eq!(b.log, vec!["hello".to_string()]);

        apply_event(&mut b, Event::Device(loi_cli::progress::DeviceMode::Dfu));
        apply_event(
            &mut b,
            Event::Write { label: "loi_system".into(), offset: 0, total: 1 },
        );
        assert_eq!(b.log.len(), 1, "Device/Write events must not touch the log or steps");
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
        let _ = screen(&s);

        s.build.running = false;
        s.build.done = true;
        let _ = screen(&s);

        s.build.done = false;
        s.build.error = Some("boom".into());
        let _ = screen(&s);
    }
}
