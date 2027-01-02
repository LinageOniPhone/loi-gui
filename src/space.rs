//! Is there room on the phone for Android?
//!
//! Android goes into space outside APFS, the container iOS lives in, and loi
//! never resizes that container. Making the room is the person's job, with the
//! separate Resize APFS tool (`space::start_resize` can run it for them). This
//! module asks for it before the DFU dance, and explains the result of the
//! real check.
//!
//! The partition table is only readable from the loi recovery, and booting
//! that takes DFU mode once. Two things can trigger that read: the flash
//! itself (`loi_cli::install::run`, which plans against the live table right
//! before writing and fails with `PartitionError::InsufficientFreeSpace` if
//! there's too little room -- `verdict` reads that error), or `start_check`
//! on its own, which asks for the same DFU dance just to find out, through
//! `loi_cli::install::check`, without writing anything either way. The
//! second lets someone confirm there's room (or how much more is needed)
//! before they go try Resize APFS at all, instead of only learning it as a
//! side effect of a flash that then has to be retried.

use std::path::PathBuf;
use std::thread;

use loi_cli::install::{CheckRequest, Device, Orchard};
use loi_cli::progress::{Event, Progress};
use loi_cli::resize::{ResizeAccess, ResizeRequest};
use loi_core::partition::PartitionError;
use loi_core::{DiskSnapshot, LABEL_SYSTEM, LABEL_USERDATA, LABEL_VENDOR, PartitionPlanRequest};
use rune::{El, ScrollSpec, Spring, col, el, icon, row, text};
use rune_kit::{CopyButton, Kit, Spinner};
use rune_theme_opencode::icons;

use crate::app_handle;
use crate::state::{AppState, TaskState};
use crate::style::{self, Tone};

pub const RESIZE_APFS: &str = "https://github.com/OrchardLinux/resize-apfs";

/// Orchard's ways to start Resize APFS on an iPhone X, by iOS version: the
/// `[access.*]` ranges for its chip (t8015) in `orchard/routes.toml`.
const ROUTES: [(&str, &str, ResizeAccess); 3] = [
    ("iOS 15 and later", "orchard resize --palera1n", ResizeAccess::Palera1n),
    ("iOS 14", "orchard resize --checkra1n", ResizeAccess::Checkra1n),
    ("iOS 12 and 13", "orchard resize --amethyst", ResizeAccess::Amethyst),
];

/// Runs Resize APFS for the person instead of making them paste the command
/// into a terminal themselves. Streams into `s.resize.log` the same way
/// `install_tab::start_flash` streams into `s.flash.log`.
pub fn start_resize(s: &mut AppState, access: ResizeAccess) {
    if s.busy() || s.workspace.is_none() {
        return;
    }
    s.resize = TaskState {
        running: true,
        ..TaskState::default()
    };
    let workspace = s.workspace.clone();
    thread::spawn(move || {
        let progress = Progress::new(apply_resize_event);
        let result = loi_cli::resize::run(ResizeRequest {
            workspace,
            access,
            // The checkm8 routes wait for DFU entry themselves; give the
            // person time to work through the button sequence.
            wait: access.needs_dfu().then_some(120),
            timeout: None,
            progress,
        });
        finish_resize(result);
    });
}

fn apply_resize_event(ev: Event) {
    let Some(handle) = app_handle::get() else {
        return;
    };
    handle.update(move |s, _| {
        if let Event::Log(line) = ev {
            s.resize.log.push(line);
        }
    });
}

fn finish_resize(result: anyhow::Result<()>) {
    let Some(handle) = app_handle::get() else {
        return;
    };
    handle.update(move |s, tx| {
        tx.animated();
        s.resize.running = false;
        match result {
            Ok(()) => s.resize.done = true,
            Err(e) => {
                let e = format!("{e:#}");
                s.resize.log.push(format!("error: {e}"));
                s.resize.error = Some(e);
            }
        }
    });
}

/// Goes through DFU on its own just to read the real free space via
/// `loi_cli::install::check` -- nothing is written either way, whether it
/// fits or not. Sets `s.room` from the real numbers when it's done, the same
/// as a flash attempt would, but without needing one.
pub fn start_check(s: &mut AppState) {
    if s.busy() || s.workspace.is_none() {
        return;
    }
    s.check = TaskState {
        running: true,
        ..TaskState::default()
    };
    let workspace = s.workspace.clone();
    let board = s.board.id().to_string();
    thread::spawn(move || {
        let progress = Progress::new(apply_check_event);
        let result = loi_cli::install::check(CheckRequest {
            workspace,
            board,
            layout: Default::default(),
            no_boot: false,
            busy_cpu: false,
            progress,
        });
        finish_check(result);
    });
}

fn apply_check_event(ev: Event) {
    let Some(handle) = app_handle::get() else {
        return;
    };
    handle.update(move |s, _| {
        if let Event::Log(line) = ev {
            s.check.log.push(line);
        }
    });
}

fn finish_check(result: anyhow::Result<loi_core::SpaceCheck>) {
    let Some(handle) = app_handle::get() else {
        return;
    };
    handle.update(move |s, tx| {
        tx.animated();
        s.check.running = false;
        match result {
            Ok(check) if check.fits() => {
                s.check.done = true;
                s.room = Room::Said;
            }
            Ok(check) => {
                s.check.done = true;
                s.room = Room::Short {
                    required: check.required_bytes,
                    available: check.available_bytes,
                };
            }
            Err(e) => {
                let e = format!("{e:#}");
                s.check.log.push(format!("error: {e}"));
                s.check.error = Some(e);
            }
        }
    });
}

/// What is known about the space for Android on the phone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Room {
    /// Nobody has said, and nothing has been checked.
    #[default]
    Unasked,
    /// The person says they made room. The phone hasn't been asked.
    Said,
    /// The check on the phone found too little.
    Short { required: u64, available: u64 },
    /// Too little, because an earlier install already took it.
    Taken,
}

/// Where a running flash is, told from what `install::run` reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FlashStage {
    /// Waiting for DFU mode.
    #[default]
    Dfu,
    /// Starting the recovery and reading the partition table. Nothing has
    /// been written.
    Check,
    /// The plan fits; partitions and images are being written.
    Write,
}

impl FlashStage {
    /// `install::run` has no event for these, so its log lines mark them. The
    /// plan, whose first line names the table, is printed once it fits and
    /// right before the first write.
    pub fn after(self, ev: &Event) -> Self {
        match ev {
            Event::Write { .. } => Self::Write,
            Event::Log(l) if l.contains(" (table ") => Self::Write,
            Event::Log(l) if l.starts_with("DFU detected!") => Self::Check,
            Event::Log(l) if l.starts_with("A11 checkm8 missed") => Self::Dfu,
            _ => self,
        }
    }
}

/// What a failed flash says about the space on the phone, if that is why it
/// failed. `taken` is only asked then.
pub fn verdict(err: &anyhow::Error, taken: impl FnOnce() -> bool) -> Option<Room> {
    match err.downcast_ref()? {
        PartitionError::InsufficientFreeSpace {
            required_bytes,
            available_bytes,
        } => Some(if taken() {
            Room::Taken
        } else {
            Room::Short {
                required: *required_bytes,
                available: *available_bytes,
            }
        }),
        _ => None,
    }
}

/// Whether Android partitions are on the phone already, in which case
/// shrinking iOS would be the wrong advice. Asks the recovery that the failed
/// check left running, with the same read-only `loi-agent inspect`.
pub fn has_android(workspace: Option<PathBuf>) -> bool {
    let inspect = || -> anyhow::Result<DiskSnapshot> {
        let checkout = loi_cli::build::paths(workspace)?.orchard;
        let line = Orchard { checkout }.agent(&["inspect".into()])?;
        Ok(serde_json::from_str(&line)?)
    };
    inspect().is_ok_and(|disk| is_android(&disk))
}

fn is_android(disk: &DiskSnapshot) -> bool {
    disk.partitions
        .iter()
        .any(|p| [LABEL_SYSTEM, LABEL_VENDOR, LABEL_USERDATA].contains(&p.label.as_str()))
}

/// What the layout `start_flash` asks for needs, in GiB.
pub fn needed_gib() -> u64 {
    let l = PartitionPlanRequest::default();
    (l.boot_mib + l.vendor_mib + l.system_mib).div_ceil(1024) + l.min_userdata_gib
}

/// Rounded so that "not enough" never reads as "exactly enough".
fn gib(bytes: u64, up: bool) -> String {
    let tenths = bytes as f64 / (1u64 << 30) as f64 * 10.0;
    format!(
        "{:.1}",
        if up { tenths.ceil() } else { tenths.floor() } / 10.0
    )
}

/// The flash in four parts, so the check is a step of its own. `at` is the
/// current one; 4 is finished.
pub fn track(k: &Kit, at: usize, tone: Tone) -> El {
    let names = ["Make room", "DFU mode", "Check space", "Write"];
    let mut e = row()
        .key("flash-track")
        .role("list")
        .w_full()
        .h(24.0)
        .gap(12.0)
        .center_y();
    for (i, name) in names.into_iter().enumerate() {
        if i > 0 {
            e = e.child(el().grow(1.0).h(1.0).fill(if i <= at {
                k.c.bg_accent
            } else {
                k.c.border_base
            }));
        }
        let mark = el()
            .key("mark")
            .size(18.0, 18.0)
            .radius(9.0)
            .center()
            .motion(Spring::SNAPPY);
        let (mark, font, ink) = if i < at {
            (
                mark.child(icon(&icons::CHECK, 15.0).color(k.c.text_accent)),
                style::SMALL,
                k.c.text_muted,
            )
        } else if i == at {
            (
                mark.child(el().size(8.0, 8.0).radius(4.0).fill(tone.color())),
                style::SMALL_STRONG,
                k.c.text_base,
            )
        } else {
            (
                mark.child(
                    el().size(8.0, 8.0)
                        .radius(4.0)
                        .border(1.5, k.c.border_strong),
                ),
                style::SMALL,
                k.c.text_faint,
            )
        };
        e = e.child(
            row()
                .key(format!("track-{i}"))
                .role("listitem")
                .gap(6.0)
                .center_y()
                .child(mark)
                .child(text(name).font(font).color(ink)),
        );
    }
    e
}

fn heading(k: &Kit, tone: Tone, eyebrow: &str, title: &str, detail: String) -> El {
    col()
        .w_full()
        .gap(6.0)
        .child(text(eyebrow).font(style::SMALL_STRONG).color(tone.color()))
        .child(style::prose(title, style::DISPLAY, k.c.text_base).key("room-title"))
        .child(style::prose(detail, style::LEAD, k.c.text_muted))
}

fn command(k: &Kit, label: &str, line: String, detected: bool) -> El {
    style::card(
        k,
        row()
            .key(line.clone())
            .w_full()
            .min_h(40.0)
            .pl(12.0)
            .pr(6.0)
            .py(6.0)
            .gap(10.0)
            .center_y()
            .child(
                text(line.as_str())
                    .font(style::MONO)
                    .color(k.c.text_base)
                    .grow(1.0)
                    .shrink()
                    .wrap(),
            )
            .child(
                text(if detected {
                    format!("{label} · this phone")
                } else {
                    label.into()
                })
                .font(if detected { style::SMALL_STRONG } else { style::SMALL })
                .color(if detected { k.c.text_accent } else { k.c.text_faint }),
            )
            .child(CopyButton::new(line).label("Copy command").build(k)),
    )
}

/// The one action for whichever route fits the phone that's plugged in, or
/// an explanation of why there isn't one yet (no phone, or an iOS version
/// nothing here is qualified for).
fn auto_resize_action(s: &AppState, k: &Kit) -> El {
    let running = s.resize.running;
    let enabled = !s.busy() && s.workspace.is_some();
    match s.ios_major.and_then(ResizeAccess::for_ios_major) {
        Some(access) => row().w_full().justify_end().child(style::primary(
            k,
            "resize-auto",
            if running {
                "Running..."
            } else {
                "Do it for me"
            },
            Some(&icons::TERMINAL),
            enabled,
            move |s, _| start_resize(s, access),
        )),
        None => row().w_full().justify_end().child(
            style::prose(
                match s.ios_major {
                    Some(major) => format!(
                        "iOS {major} isn't covered by an automatic route yet; copy the closest command above if it's right for this phone."
                    ),
                    None => "Connect the iPhone over USB, still running iOS (not DFU mode), to detect its version and do this automatically.".into(),
                },
                style::SMALL,
                k.c.text_faint,
            )
            .max_w(360.0),
        ),
    }
}

/// What the check measured.
fn figures(k: &Kit, required: u64, available: u64) -> El {
    let figure = |name: &str, n: String, tone: Option<Tone>| {
        col()
            .grow(1.0)
            .w(0.0)
            .gap(2.0)
            .child(text(name).font(style::SMALL).color(k.c.text_faint))
            .child(
                text(format!("{n} GiB"))
                    .font(style::HEADING.features("\"tnum\""))
                    .color(tone.map_or(k.c.text_base, Tone::color)),
            )
    };
    col()
        .key("room-figures")
        .w_full()
        .gap(10.0)
        .child(
            row()
                .w_full()
                .child(figure(
                    "Free outside iOS",
                    gib(available, false),
                    Some(Tone::Warn),
                ))
                .child(figure("Needed", gib(required, true), None)),
        )
        .child(style::progress(
            k,
            available as f32 / required.max(1) as f32,
        ))
}

fn how_to_make_room(s: &AppState, k: &Kit) -> El {
    let mut e = col()
        .key("room-how")
        .w_full()
        .gap(10.0)
        .child(
            text("Shrink iOS with Resize APFS")
                .font(style::HEADING)
                .color(k.c.text_base),
        )
        .child(style::prose(
            "A separate tool, picked by your iOS version. Connect the iPhone and press \"Do it for me\" to run it from here, or copy a command for a terminal of your own. Either way it needs a jailbroken iOS, so back up the phone first.",
            style::BODY,
            k.c.text_muted,
        ))
        .children(ROUTES.iter().map(|(ios, line, access)| {
            command(
                k,
                ios,
                (*line).into(),
                s.ios_major.and_then(ResizeAccess::for_ios_major) == Some(*access),
            )
        }))
        .child(auto_resize_action(s, k));
    if s.resize.running || s.resize.done || s.resize.error.is_some() {
        e = e.child(style::console(
            k,
            "resize-log",
            &s.resize.log,
            "Waiting for the first line",
        ));
        if let Some(err) = &s.resize.error {
            e = e.child(text(err).font(style::SMALL).color(Tone::Bad.color()));
        } else if s.resize.done {
            e = e.child(
                text("Done. Check space to confirm there's room now.")
                    .font(style::SMALL_STRONG)
                    .color(Tone::Good.color()),
            );
        }
    }
    e.child(
        row().child(style::secondary(
            k,
            "open-resize-apfs",
            "Open Resize APFS on GitHub",
            Some(&icons::ARROW_UP_RIGHT),
            |_, tx| {
                // A fixed https link; failing to open it leaves the
                // commands above, so there is nothing to report.
                let _ = tx.open_url(RESIZE_APFS);
            },
        )),
    )
}

fn how_to_update(s: &AppState, k: &Kit) -> El {
    col()
        .key("room-how")
        .w_full()
        .gap(10.0)
        .child(
            text("Replace only the system")
                .font(style::HEADING)
                .color(k.c.text_base),
        )
        .child(style::prose(
            "This app only does first installs. Run this in a terminal instead. After DFU mode it writes system and vendor over the ones on the phone, and leaves Android's data, iOS and the partitions alone.",
            style::BODY,
            k.c.text_muted,
        ))
        .child(command(
            k,
            "",
            format!(
                "loi install --board {} --update-system --update-vendor",
                s.board.id()
            ),
            false,
        ))
}

/// Before DFU: ask for the room. After a check that failed: what it found.
pub fn panel(s: &AppState, k: &Kit) -> El {
    let need = needed_gib();
    let mut left = col().key("room-left").grow(1.0).w(0.0).gap(20.0);
    left = match s.room {
        Room::Unasked | Room::Said => left.child(heading(
            k,
            Tone::Accent,
            "Before you flash",
            "Make room beside iOS",
            format!(
                "Android needs {need} GiB of its own. Free space inside iOS doesn't count: the part of the disk iOS owns has to be made smaller first. This app never touches that part, so it can't do it for you."
            ),
        )),
        Room::Short {
            required,
            available,
        } => left
            .child(heading(
                k,
                Tone::Warn,
                "Checked on the phone, nothing written",
                "Not enough free space",
                "loi never touches APFS, the part of the disk iOS owns, so it can't make this room itself. Shrink iOS, then come back.".into(),
            ))
            .child(figures(k, required, available)),
        Room::Taken => left.child(heading(
            k,
            Tone::Warn,
            "Checked on the phone, nothing written",
            "Android is already on this phone",
            format!(
                "Its partitions are there from an earlier install. Flashing adds new ones beside them, which would take another {need} GiB. You don't need to shrink iOS."
            ),
        )),
    };
    if matches!(s.room, Room::Unasked | Room::Said) {
        left = left.child(
            row()
                .w_full()
                .gap(10.0)
                .items_start()
                .child(
                    el().pt(2.0)
                        .child(icon(&icons::INFO, 15.0).color(k.c.icon_muted)),
                )
                .child(
                    style::prose(
                        "The space can't be read while iOS is running, but you don't have to guess: going through DFU mode now (without writing anything) tells you the real number.",
                        style::BODY,
                        k.c.text_muted,
                    )
                    .grow(1.0)
                    .shrink(),
                ),
        );
        let can_press = !s.busy() && s.workspace.is_some();
        if can_press || s.check.running {
            left = left.child(row().child(style::secondary(
                k,
                "check-now",
                if s.check.running {
                    "Checking..."
                } else {
                    "Check now"
                },
                Some(&icons::MAGNIFYING_GLASS),
                move |s, _| {
                    if can_press {
                        start_check(s);
                    }
                },
            )));
        }
        if s.check.running || s.check.error.is_some() {
            left = left.child(style::console(
                k,
                "check-log",
                &s.check.log,
                "Waiting for DFU mode",
            ));
            if let Some(err) = &s.check.error {
                left = left.child(text(err).font(style::SMALL).color(Tone::Bad.color()));
            }
        }
    }
    let right = match s.room {
        Room::Taken => how_to_update(s, k),
        _ => how_to_make_room(s, k),
    };
    style::well(
        k,
        col()
            .key("room-panel")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec::default())
            .child(
                row()
                    .w_full()
                    .px(28.0)
                    .py(24.0)
                    .gap(36.0)
                    .items_start()
                    .child(left)
                    .child(col().grow(1.0).w(0.0).child(right)),
            ),
    )
}

/// While the recovery starts and the partition table is read.
pub fn checking(s: &AppState, k: &Kit) -> El {
    col()
        .key("space-check")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(14.0)
        .child(style::well(
            k,
            row()
                .w_full()
                .px(28.0)
                .py(24.0)
                .gap(24.0)
                .items_center()
                .child(
                    heading(
                        k,
                        Tone::Accent,
                        "Nothing written yet",
                        "Checking the phone's free space",
                        format!(
                            "A small recovery system is starting in the phone's memory to read its partition table. With {} GiB free outside iOS, writing starts by itself. With less, it stops here.",
                            needed_gib()
                        ),
                    )
                    .grow(1.0)
                    .shrink(),
                )
                .child(
                    Spinner::new()
                        .size(28.0)
                        .color(Tone::Accent.color())
                        .build(k),
                ),
        ))
        .child(style::console(
            k,
            "task-log",
            &s.flash.log,
            "Waiting for the first line",
        ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use loi_cli::install::{InstallRequest, run};
    use loi_cli::progress::Progress;
    use std::fs;
    use std::sync::{Arc, Mutex};

    const GIB: u64 = 1 << 30;

    /// A 64 GiB phone whose iOS container ends at `apfs_gib`.
    fn disk(apfs_gib: u64) -> serde_json::Value {
        serde_json::json!({
            "device_path": "/dev/nvme0n1",
            "block_size": 4096,
            "total_lbas": 64 * GIB / 4096,
            "first_usable_lba": 6,
            "last_usable_lba": 64 * GIB / 4096 - 6,
            "table_fingerprint": "sha256:test",
            "partitions": [{
                "index": 1,
                "label": "Container",
                "type_guid": loi_core::APFS_PARTITION_TYPE_GUID,
                "start_lba": 6,
                "end_lba": apfs_gib * GIB / 4096,
            }],
        })
    }

    /// The real `install::run`, simulated by loi-cli itself against `disk`.
    fn dry_run(name: &str, disk: serde_json::Value) -> (anyhow::Result<()>, Vec<Event>) {
        let ws = std::env::temp_dir().join(format!("loi-gui-space-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&ws);
        let out = ws.join("out/d221");
        fs::create_dir_all(out.join("images")).unwrap();
        fs::create_dir_all(out.join("boot")).unwrap();
        fs::write(
            ws.join(loi_cli::build::MANIFEST),
            "[components]\ncli='c'\nkernel='k'\nvendor='v'\ndevice='d'\norchard='o'\n[build]\nout='out'\nboards=['d221']\n",
        )
        .unwrap();
        for file in crate::state::Images::names(crate::state::Board::D221) {
            fs::write(out.join(file), "x").unwrap();
        }
        let json = ws.join("disk.json");
        fs::write(&json, disk.to_string()).unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = seen.clone();
        let result = run(InstallRequest {
            workspace: Some(ws.clone()),
            board: "d221".into(),
            layout: Default::default(),
            dry_run_disk: Some(json),
            no_boot: false,
            update_vendor: false,
            update_system: false,
            busy_cpu: false,
            yes: true,
            progress: Progress::new(move |ev| sink.lock().unwrap().push(ev)),
        });
        let _ = fs::remove_dir_all(&ws);
        let events = seen.lock().unwrap().clone();
        (result, events)
    }

    #[test]
    fn loi_clis_own_shortage_becomes_numbers_and_never_reaches_the_write_stage() {
        let (result, events) = dry_run("short", disk(60));
        let err = result.unwrap_err();
        let Some(Room::Short {
            required,
            available,
        }) = verdict(&err, || false)
        else {
            panic!("{err:#}");
        };
        assert_eq!(required, needed_gib() * GIB);
        assert!(available < 4 * GIB && available > 3 * GIB);
        assert_eq!(verdict(&err, || true), Some(Room::Taken));
        let stage = events.iter().fold(FlashStage::Check, |s, e| s.after(e));
        assert_eq!(stage, FlashStage::Check);
    }

    /// The plan has to end the "nothing written yet" stage by itself, since
    /// partitions are created before the first `Event::Write`.
    #[test]
    fn a_plan_that_fits_moves_on_to_writing_before_anything_is_created() {
        let (result, events) = dry_run("fits", disk(40));
        result.unwrap();
        let first = |f: &dyn Fn(&Event) -> bool| events.iter().position(f).unwrap();
        let writing = first(&|e| FlashStage::Check.after(e) == FlashStage::Write);
        let created = first(&|e| matches!(e, Event::Log(l) if l.starts_with("partitions created")));
        assert!(writing < created, "{events:#?}");
    }

    #[test]
    fn other_failures_say_nothing_about_space() {
        let err = anyhow::anyhow!("orchard run failed");
        assert_eq!(verdict(&err, || panic!("not asked")), None);
    }

    #[test]
    fn a_missed_race_goes_back_to_dfu() {
        let log = |l: &str| Event::Log(l.into());
        let s = FlashStage::Dfu.after(&log("DFU detected! Booting loi recovery..."));
        assert_eq!(s, FlashStage::Check);
        assert_eq!(s.after(&log("waiting for the recovery: no answer")), s);
        let missed = "A11 checkm8 missed the race; re-enter DFU to retry automatically...";
        assert_eq!(s.after(&log(missed)), FlashStage::Dfu);
    }

    #[test]
    fn earlier_installs_are_told_from_plain_ios() {
        let mut table = disk(40);
        let plain: DiskSnapshot = serde_json::from_value(table.clone()).unwrap();
        assert!(!is_android(&plain));
        table["partitions"][0]["label"] = LABEL_SYSTEM.into();
        assert!(is_android(&serde_json::from_value(table).unwrap()));
    }

    #[test]
    fn a_near_miss_never_rounds_to_enough() {
        assert_eq!(gib(14 * GIB - 1, false), "13.9");
        assert_eq!(gib(14 * GIB, true), "14.0");
    }

    #[test]
    fn start_resize_does_nothing_without_a_workspace_or_while_busy() {
        let mut s = AppState {
            workspace: None,
            ..AppState::default()
        };
        start_resize(&mut s, ResizeAccess::Palera1n);
        assert!(!s.resize.running, "no workspace: nothing should start");

        s.workspace = Some("/nowhere".into());
        s.flash.running = true;
        start_resize(&mut s, ResizeAccess::Palera1n);
        assert!(!s.resize.running, "busy flashing: resize shouldn't start too");
    }

    #[test]
    fn start_check_does_nothing_without_a_workspace_or_while_busy() {
        let mut s = AppState {
            workspace: None,
            ..AppState::default()
        };
        start_check(&mut s);
        assert!(!s.check.running, "no workspace: nothing should start");

        s.workspace = Some("/nowhere".into());
        s.resize.running = true;
        start_check(&mut s);
        assert!(!s.check.running, "busy resizing: check shouldn't start too");
    }
}
