//! Flash and Boot.
//!
//! [`start_flash`] wraps `loi_cli::install::run` and [`start_boot`] wraps
//! `loi_cli::launch::run`. Each blocks on USB for minutes, so each runs on
//! its own thread with a `Progress` sink posting back through `app_handle`.
//! `install::run` normally asks for confirmation on stdin; a window has
//! none, so [`confirm_dialog`] asks first and the call passes `yes: true`.
//! The real partition plan is still logged before anything is written.
//!
//! Both tasks wait for DFU on their own, so either order works: get into DFU
//! and press the button, or press it and then follow the coach.
//!
//! [`focus`] decides what fills the screen beside the button, and with it
//! whether the coach is there at all: only while DFU mode is what's next.

use std::thread;

use loi_cli::install::InstallRequest;
use loi_cli::launch::LaunchRequest;
use loi_cli::lineage::Rom;
use loi_cli::progress::{Event, Progress};
use rune::{El, Icon, Spring, col, el, icon, row, text};
use rune_kit::{Button, ButtonVariant, Dialog, Kit};
use rune_theme_opencode::icons;

use crate::app_handle;
use crate::coach::Phase;
use crate::coach_view;
use crate::space::{self, FlashStage, Room};
use crate::state::{AppState, Stock, TaskState, WizardStep, rom_label};
use crate::style::{self, Tone};

/// Applies one `Progress` event to `task`'s state, on the UI thread, via the
/// global `AppHandle`.
fn apply_event(task: Task, ev: Event) {
    let Some(handle) = app_handle::get() else {
        return;
    };
    handle.update(move |s, tx| {
        if let Task::Flash = task {
            let stage = s.flash_stage.after(&ev);
            if stage != s.flash_stage {
                s.flash_stage = stage;
                tx.animated();
            }
        }
        let t = task.state_mut(s);
        match ev {
            Event::Log(line) => t.log.push(line),
            Event::Write {
                label,
                offset,
                total,
            } => t.write = Some((label, offset, total)),
            // `dfu::poll_forever` already watches the device, whether or
            // not a task runs; `Event::Step`/`Event::StepProgress` belong to the Build screen.
            Event::Device(_) | Event::Step { .. } | Event::StepProgress { .. } => {}
        }
    });
}

/// Ends `task`. `room` is what the flash found out about the phone's space.
fn finish(task: Task, result: anyhow::Result<()>, room: Option<Room>) {
    let Some(handle) = app_handle::get() else {
        return;
    };
    handle.update(move |s, tx| {
        tx.animated();
        s.room = room.unwrap_or(s.room);
        let t = task.state_mut(s);
        t.running = false;
        match result {
            Ok(()) => t.done = true,
            Err(e) => {
                let e = format!("{e:#}");
                t.log.push(format!("error: {e}"));
                t.error = Some(e);
            }
        }
    });
}

fn begin(t: &mut TaskState) {
    *t = TaskState {
        running: true,
        ..TaskState::default()
    };
}

fn start_flash(s: &mut AppState) {
    if s.busy() || s.workspace.is_none() {
        return;
    }
    // The button is off in these states; this is the last gate before a write.
    if matches!(s.stock(), Stock::Missing(_) | Stock::Other(_)) {
        return;
    }
    s.flashed = Some((s.rom, s.stock() == Stock::Ready));
    begin(&mut s.flash);
    s.flash_stage = FlashStage::default();
    let workspace = s.workspace.clone();
    let board = s.board.id().to_string();
    thread::spawn(move || {
        let progress = Progress::new(move |ev| apply_event(Task::Flash, ev));
        let result = loi_cli::install::run(InstallRequest {
            workspace: workspace.clone(),
            board,
            layout: Default::default(),
            dry_run_disk: None,
            no_boot: false,
            update_vendor: false,
            update_system: false,
            busy_cpu: false,
            yes: true,
            progress,
        });
        let room = result
            .as_ref()
            .err()
            .and_then(|e| space::verdict(e, || space::has_android(workspace)));
        finish(Task::Flash, result, room);
    });
}

fn start_boot(s: &mut AppState) {
    if s.busy() || s.workspace.is_none() {
        return;
    }
    begin(&mut s.boot);
    let workspace = s.workspace.clone();
    let board = s.board.id().to_string();
    thread::spawn(move || {
        let progress = Progress::new(move |ev| apply_event(Task::Boot, ev));
        // AGENTS.md: always boot with the USB serial console when
        // testing/debugging, so full kernel + early-init logs land in
        // out/<board>/last-boot.log as well as this log pane.
        let result = loi_cli::launch::run(LaunchRequest {
            workspace,
            board: Some(board),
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
        finish(Task::Boot, result, None);
    });
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Task {
    Flash,
    Boot,
}

impl Task {
    fn state(self, s: &AppState) -> &TaskState {
        match self {
            Task::Flash => &s.flash,
            Task::Boot => &s.boot,
        }
    }

    fn state_mut(self, s: &mut AppState) -> &mut TaskState {
        match self {
            Task::Flash => &mut s.flash,
            Task::Boot => &mut s.boot,
        }
    }
}

/// What a task's screen is about right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    /// Making room on the phone. DFU would be for nothing yet.
    Room,
    /// Getting the phone into DFU mode.
    Coach,
    /// The recovery is reading the phone's partition table.
    Check,
    /// Work on the phone, or its result.
    Log,
}

pub fn focus(s: &AppState, task: Task) -> Focus {
    let t = task.state(s);
    match task {
        Task::Flash if t.running => match s.flash_stage {
            FlashStage::Dfu => Focus::Coach,
            FlashStage::Check => Focus::Check,
            FlashStage::Write => Focus::Log,
        },
        Task::Flash if t.done && !outdated(s, task) => Focus::Log,
        Task::Flash if s.room != Room::Said || needs_images(s, task) => Focus::Room,
        // `loi launch` has no stage to follow, but the phone has to leave DFU
        // for it to get anywhere.
        Task::Boot if t.running && s.coach.phase == Phase::Working => Focus::Log,
        Task::Boot if t.done && !t.running => Focus::Log,
        _ => Focus::Coach,
    }
}

/// The line under the guided Flash title, which has to fit what's below it.
pub fn flash_subtitle(s: &AppState) -> &'static str {
    match focus(s, Task::Flash) {
        Focus::Room => "Android goes next to iOS, so the phone needs space for both.",
        Focus::Coach => WizardStep::Flash.subtitle(),
        Focus::Check => "Leave the cable in. The phone drops off USB and comes back.",
        Focus::Log if s.flash.running => "There's enough room. Leave the cable in until it's done.",
        Focus::Log => "All done here.",
    }
}

/// The flash in four parts, with the current one marked.
fn track(s: &AppState, k: &Kit) -> El {
    let (at, tone) = match focus(s, Task::Flash) {
        Focus::Room if matches!(s.room, Room::Short { .. } | Room::Taken) => (0, Tone::Warn),
        Focus::Room => (0, Tone::Accent),
        Focus::Coach => (1, Tone::Accent),
        Focus::Check => (2, Tone::Accent),
        Focus::Log if s.flash.running => (3, Tone::Accent),
        Focus::Log => (4, Tone::Good),
    };
    space::track(k, at, tone)
}

/// Flashing the selected system isn't possible with what's on disk.
fn needs_images(s: &AppState, task: Task) -> bool {
    task == Task::Flash && matches!(s.stock(), Stock::Missing(_) | Stock::Other(_))
}

/// The last flash was of the other system, so its outcome says nothing about
/// the one selected now.
fn outdated(s: &AppState, task: Task) -> bool {
    task == Task::Flash && !s.flash.running && s.flashed.is_some_and(|(rom, _)| rom != s.rom)
}

/// The task's own button. Flash asks first; Boot changes nothing on disk.
pub fn button(s: &AppState, k: &Kit, task: Task) -> El {
    let t = task.state(s);
    let enabled = s.workspace.is_some() && !s.busy() && !needs_images(s, task);
    let again = (t.done || t.error.is_some()) && !outdated(s, task);
    match task {
        Task::Flash => style::primary(
            k,
            "install-start",
            match (t.running, again) {
                (true, _) if s.flash_stage == FlashStage::Check => "Checking",
                (true, _) => "Flashing",
                (_, true) => "Flash again",
                _ => "Flash",
            },
            None,
            enabled,
            |s, _| s.flash.confirm_open = true,
        ),
        Task::Boot => style::primary(
            k,
            "boot-start",
            match (t.running, again) {
                (true, _) => "Booting",
                (_, true) => "Boot again",
                _ => "Boot Android",
            },
            None,
            enabled,
            |s, _| start_boot(s),
        ),
    }
}

/// Where a task stands, in one line and one sentence.
pub fn summary(s: &AppState, task: Task) -> (Tone, &'static Icon, String, String) {
    let t = task.state(s);
    let in_dfu = s.coach.phase == Phase::Ready;
    let rom = rom_label(s.rom);
    let current = !outdated(s, task);
    if task == Task::Flash && !t.running && !(t.done && current) && !needs_images(s, task) {
        match s.room {
            Room::Short { .. } => {
                return (
                    Tone::Warn,
                    &icons::WARNING,
                    "Stopped: not enough free space".into(),
                    "Nothing was written. Make room, then go through DFU mode again.".into(),
                );
            }
            Room::Taken => {
                return (
                    Tone::Warn,
                    &icons::WARNING,
                    "Stopped: Android is already there".into(),
                    "Nothing was written. To start it, skip to Boot.".into(),
                );
            }
            _ => {}
        }
    }
    if let Some(err) = t.error.as_ref().filter(|_| current) {
        let title = match task {
            Task::Flash => "Flashing stopped",
            Task::Boot => "Boot stopped",
        };
        return (Tone::Bad, &icons::WARNING, title.into(), err.clone());
    }
    if t.done && current {
        return match task {
            Task::Flash => (
                Tone::Good,
                &icons::CIRCLE_CHECK,
                match s.flashed {
                    Some((rom, true)) => format!("{} is on your iPhone", rom_label(rom)),
                    _ => "Android is on your iPhone".into(),
                },
                "iOS is still there too. Next, boot into Android.".into(),
            ),
            Task::Boot => (
                Tone::Good,
                &icons::CIRCLE_CHECK,
                "Handed over to Android".into(),
                "The first start can take a few minutes. Look at the phone.".into(),
            ),
        };
    }
    if let Some((label, offset, total)) = t.write.as_ref().filter(|_| t.running) {
        return (
            Tone::Accent,
            &icons::DOWNLOAD,
            format!("Writing {label}"),
            format!("{} of {} MB. Keep the cable in.", offset >> 20, total >> 20),
        );
    }
    if t.running && task == Task::Flash && s.flash_stage != FlashStage::Dfu {
        return if s.flash_stage == FlashStage::Check {
            (
                Tone::Accent,
                &icons::MAGNIFYING_GLASS,
                "Checking free space".into(),
                "Nothing is written until the phone has enough room.".into(),
            )
        } else {
            (
                Tone::Accent,
                &icons::DOWNLOAD,
                "Writing partitions".into(),
                "There's enough room. Keep the cable in.".into(),
            )
        };
    }
    if t.running {
        return if matches!(s.coach.phase, Phase::Working | Phase::Ready) {
            (
                Tone::Accent,
                &icons::LINK,
                "Talking to the phone".into(),
                "Keep the cable in.".into(),
            )
        } else {
            (
                Tone::Accent,
                &icons::LINK,
                "Armed and waiting for DFU".into(),
                "This starts by itself the moment the phone gets there.".into(),
            )
        };
    }
    if s.workspace.is_none() {
        return (
            Tone::Warn,
            &icons::FOLDER,
            "No loi-workspace found".into(),
            "Start loi-gui from inside the checkout.".into(),
        );
    }
    match task {
        Task::Flash => match s.stock() {
            Stock::Other(have) => (
                Tone::Warn,
                &icons::CUBE,
                format!("No {rom} images yet"),
                format!(
                    "The ones in out/{} are {}. Build or download {rom}, or pick {} to flash those.",
                    s.board.id(),
                    rom_label(have),
                    rom_label(have),
                ),
            ),
            Stock::Unmarked if s.room == Room::Said => (
                if in_dfu { Tone::Good } else { Tone::Accent },
                &icons::DOWNLOAD,
                format!("Flash the images in out/{}", s.board.id()),
                format!("They weren't made in this app, so check they really are {rom}."),
            ),
            Stock::Missing(i) => (
                Tone::Warn,
                &icons::CUBE,
                "No system images yet".into(),
                format!(
                    "{} of {} files are ready for {}. Build or download the rest first.",
                    i.present(),
                    i.total(),
                    s.board.id()
                ),
            ),
            _ if s.room != Room::Said => (
                Tone::Accent,
                &icons::SLIDERS,
                format!("Is there {} GiB free beside iOS?", space::needed_gib()),
                "If you've already shrunk iOS, go on to DFU mode.".into(),
            ),
            _ => (
                if in_dfu { Tone::Good } else { Tone::Accent },
                &icons::DOWNLOAD,
                if in_dfu {
                    format!("Ready to flash {rom}")
                } else {
                    format!("Flash {rom}")
                },
                "Checks the free space first. iOS and everything on it stays.".into(),
            ),
        },
        Task::Boot => (
            if in_dfu { Tone::Good } else { Tone::Accent },
            &icons::CONSOLE,
            if in_dfu {
                "Ready to boot".into()
            } else {
                "Boot Android".into()
            },
            format!(
                "Logs the whole start-up to out/{}/last-boot.log.",
                s.board.id()
            ),
        ),
    }
}

/// The task in one card: what it is, how far along, and its button.
pub fn action_card(s: &AppState, k: &Kit, task: Task) -> El {
    let t = task.state(s);
    let (tone, glyph, title, detail) = summary(s, task);
    let c = tone.color();
    let tile = el()
        .key("tile")
        .size(44.0, 44.0)
        .radius(12.0)
        .center()
        .fill(c.alpha(0.14))
        .border(1.0, c.alpha(0.3))
        .motion(Spring::SMOOTH)
        .child(icon(glyph, 20.0).color(c));
    let mut words = col()
        .key("words")
        .grow(1.0)
        .shrink()
        .gap(3.0)
        .child(text(title).font(style::HEADING).color(k.c.text_base))
        .child(
            style::prose(detail, style::BODY, k.c.text_muted)
                .max_lines(2)
                .key(if tone == Tone::Bad {
                    "task-error"
                } else {
                    "task-detail"
                }),
        );
    if let Some((_, offset, total)) = t.write.as_ref().filter(|_| t.running) {
        words = words.child(
            el().w_full()
                .pt(5.0)
                .child(style::progress(k, *offset as f32 / (*total).max(1) as f32)),
        );
    }
    let action = if !t.running && needs_images(s, task) {
        style::primary(k, "go-to-images", "Get the images", None, true, |s, _| {
            s.wizard_step = WizardStep::Source;
            s.advanced_step = WizardStep::Source;
        })
    } else if s.workspace.is_some() && focus(s, task) == Focus::Room {
        let label = match s.room {
            Room::Unasked | Room::Said => "Yes, continue",
            Room::Short { .. } => "I've made room",
            Room::Taken => "Try again",
        };
        style::primary(k, "room-made", label, None, !s.busy(), |s, _| {
            s.room = Room::Said;
            s.flash = TaskState::default();
        })
    } else {
        button(s, k, task)
    };
    let mut body = col().key("action-card").w_full();
    if task == Task::Flash && !t.running {
        body = body.child(system_picker(s, k));
    }
    style::card(
        k,
        body.child(
            row()
                .w_full()
                .px(18.0)
                .py(15.0)
                .gap(16.0)
                .items_center()
                .child(tile)
                .child(words)
                .child(action),
        ),
    )
}

/// Which system the button below will flash, changeable right there.
fn system_picker(s: &AppState, k: &Kit) -> El {
    row()
        .key("flash-system")
        .w_full()
        .pl(18.0)
        .pr(12.0)
        .py(9.0)
        .gap(12.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_muted)
        .child(
            text("System to flash")
                .font(style::LABEL)
                .color(k.c.text_muted)
                .grow(1.0),
        )
        .child(style::segmented(
            k,
            "flash-rom",
            &["LineageOS", "Evolution X"],
            (s.rom == Rom::Evolutionx) as usize,
            260.0,
            |s, i| s.rom = [Rom::Lineage, Rom::Evolutionx][i],
        ))
}

/// The guided Flash or Boot step: whatever [`focus`] says, then the button.
pub fn guided(s: &AppState, k: &Kit, task: Task, phone_h: f32) -> El {
    let mut e = col()
        .key("guided-task")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(14.0);
    let mut phone_h = phone_h;
    if task == Task::Flash {
        e = e.child(track(s, k));
        phone_h -= 38.0;
    }
    e.child(match focus(s, task) {
        Focus::Room => space::panel(s, k),
        Focus::Coach => coach_view::stage(s, k, phone_h),
        Focus::Check => space::checking(s, k),
        Focus::Log => console(s, k, task),
    })
    .child(action_card(s, k, task))
}

fn console(s: &AppState, k: &Kit, task: Task) -> El {
    let empty = match task {
        Task::Flash => "The flash log appears here",
        Task::Boot => "Kernel and Android start-up logs appear here",
    };
    style::console(k, "task-log", &task.state(s).log, empty)
}

/// Flash or Boot in Advanced: the button, then the log. The coach, when it's
/// needed, is beside them (`app::view`).
pub fn advanced(s: &AppState, k: &Kit, task: Task) -> El {
    let mut e = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(14.0)
        .child(action_card(s, k, task));
    if task == Task::Flash {
        e = e.child(track(s, k));
    }
    e.child(match focus(s, task) {
        Focus::Room => space::panel(s, k),
        _ => console(s, k, task),
    })
}

/// Asks before the only step that writes to the phone.
pub fn confirm_dialog(s: &AppState, k: &Kit, layer: &mut Vec<El>) {
    let fact = |glyph: &'static Icon, tone: Tone, line: &str| {
        row()
            .w_full()
            .gap(12.0)
            .items_start()
            .child(el().pt(1.0).child(icon(glyph, 16.0).color(tone.color())))
            .child(
                style::prose(line, style::BODY, k.c.text_base)
                    .grow(1.0)
                    .shrink(),
            )
    };
    let unmarked = s.stock() == Stock::Unmarked;
    let mut body = col().key("flash-confirm-modal").w_full().gap(12.0);
    if unmarked {
        body = body.child(fact(
            &icons::CUBE,
            Tone::Warn,
            &format!(
                "These images weren't made in this app, so it can't tell whether they are {}.",
                rom_label(s.rom)
            ),
        ));
    }
    let body = body
        .child(fact(
            &icons::MAGNIFYING_GLASS,
            Tone::Accent,
            "Starts a small recovery system over DFU and checks the phone's free space. If there isn't enough, it stops there with nothing written.",
        ))
        .child(fact(
            &icons::DOWNLOAD,
            Tone::Accent,
            "Then adds new partitions for Android (system, vendor and its data) in that space.",
        ))
        .child(fact(
            &icons::SHIELD,
            Tone::Good,
            "Leaves iOS, its data and every other partition alone.",
        ))
        .child(fact(
            &icons::WARNING,
            Tone::Warn,
            "Don't unplug the phone until it says it's done. Back up anything you can't lose first.",
        ));
    let footer = row()
        .key("flash-confirm-footer")
        .w_full()
        .justify_end()
        .center_y()
        .gap(8.0)
        .child(
            Button::new("Cancel")
                .variant(ButtonVariant::Ghost)
                .on_press(|s: &mut AppState| s.flash.confirm_open = false)
                .build(k)
                .key("flash-cancel"),
        )
        .child(style::primary(
            k,
            "flash-confirm",
            "Flash it",
            None,
            true,
            |s, _| {
                s.flash.confirm_open = false;
                start_flash(s);
            },
        ));
    Dialog::new(
        "flash-confirm-dialog",
        if unmarked {
            format!("Flash the images in out/{}?", s.board.id())
        } else {
            format!("Flash {} to your iPhone X?", rom_label(s.rom))
        },
    )
    .open(s.flash.confirm_open)
    .width(460.0)
    .fit()
    .body_padded(true)
    .child(body)
    .footer(footer)
    .on_close(|s: &mut AppState| s.flash.confirm_open = false)
    .build(k, layer);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Images;

    fn ready() -> AppState {
        let images = Images {
            have: [true; 6],
            rom: Some(Rom::Lineage),
        };
        AppState {
            workspace: Some("/nowhere".into()),
            images: Some([images; 2]),
            room: Room::Said,
            ..AppState::default()
        }
    }

    #[test]
    fn the_flash_card_says_what_is_missing_before_it_offers_to_flash() {
        let mut s = ready();
        assert_eq!(summary(&s, Task::Flash).2, "Flash LineageOS");
        s.images.as_mut().unwrap()[0].have = [false, false, true, true, true, true];
        let (tone, _, title, detail) = summary(&s, Task::Flash);
        assert_eq!((tone, title.as_str()), (Tone::Warn, "No system images yet"));
        assert!(detail.starts_with("4 of 6 files"));
    }

    #[test]
    fn picking_the_system_that_isnt_on_disk_never_offers_to_flash_the_other() {
        let mut s = ready();
        s.flashed = Some((Rom::Lineage, true));
        s.flash.done = true;
        assert_eq!(summary(&s, Task::Flash).2, "LineageOS is on your iPhone");
        s.rom = Rom::Evolutionx;
        let (tone, _, title, detail) = summary(&s, Task::Flash);
        assert_eq!(
            (tone, title.as_str()),
            (Tone::Warn, "No Evolution X images yet")
        );
        assert!(detail.contains("are LineageOS"));
        start_flash(&mut s);
        assert!(!s.flash.running);
        // Made by a terminal build: flashable, but not called Evolution X.
        s.images.as_mut().unwrap()[0].rom = None;
        assert_eq!(summary(&s, Task::Flash).2, "Flash the images in out/d221");
    }

    #[test]
    fn a_task_started_before_dfu_reads_as_armed_not_stuck() {
        let mut s = ready();
        s.boot.running = true;
        s.coach.phase = Phase::Enter(3);
        assert_eq!(summary(&s, Task::Boot).2, "Armed and waiting for DFU");
        s.coach.phase = Phase::Working;
        assert_eq!(summary(&s, Task::Boot).2, "Talking to the phone");
    }

    #[test]
    fn the_coach_is_only_the_focus_while_dfu_is_next() {
        let mut s = ready();
        s.room = Room::Unasked;
        assert_eq!(focus(&s, Task::Flash), Focus::Room);
        s.room = Room::Said;
        assert_eq!(focus(&s, Task::Flash), Focus::Coach);
        // No images to flash: nothing to be in DFU for.
        s.rom = Rom::Evolutionx;
        assert_eq!(focus(&s, Task::Flash), Focus::Room);
        s.rom = Rom::Lineage;
        s.flash.running = true;
        for (stage, want) in [
            (FlashStage::Dfu, Focus::Coach),
            (FlashStage::Check, Focus::Check),
            (FlashStage::Write, Focus::Log),
        ] {
            s.flash_stage = stage;
            assert_eq!(focus(&s, Task::Flash), want);
        }
        s.flash.running = false;
        s.flash.done = true;
        assert_eq!(focus(&s, Task::Flash), Focus::Log);
        // Boot needs DFU once more, until the phone has left it.
        assert_eq!(focus(&s, Task::Boot), Focus::Coach);
        s.boot.running = true;
        s.coach.phase = Phase::Working;
        assert_eq!(focus(&s, Task::Boot), Focus::Log);
    }

    #[test]
    fn too_little_space_is_explained_instead_of_quoted() {
        let mut s = ready();
        s.flash.error = Some("insufficient free space: need at least 15032385536 bytes".into());
        s.room = Room::Short {
            required: 14 << 30,
            available: 3 << 30,
        };
        let (tone, _, title, detail) = summary(&s, Task::Flash);
        assert_eq!(
            (tone, title.as_str()),
            (Tone::Warn, "Stopped: not enough free space")
        );
        assert!(detail.starts_with("Nothing was written"));
        assert_eq!(focus(&s, Task::Flash), Focus::Room);
    }

    #[test]
    fn an_error_outranks_leftover_progress() {
        let mut s = ready();
        s.flash.write = Some(("loi_vendor".into(), 1, 2));
        s.flash.error = Some("boom".into());
        let (tone, _, _, detail) = summary(&s, Task::Flash);
        assert_eq!((tone, detail.as_str()), (Tone::Bad, "boom"));
    }
}
