//! Named states for `--scene NAME --snap out.png`, so the README's
//! screenshots can be regenerated without a phone or a build.

use loi_cli::build::Step;
use loi_cli::lineage::Rom;
use loi_cli::progress::{DeviceMode, StepState};

use crate::coach::{Coach, Miss, Phase, Stuck};
use crate::space::{FlashStage, Room};
use crate::state::{AppState, BuildSource, Images, Mode, WizardStep};

type Scene = (&'static str, fn(&mut AppState));

/// Whether this run renders to a file instead of a window.
pub fn headless() -> bool {
    std::env::args().any(|a| {
        matches!(
            a.as_str(),
            "--snap" | "--tree" | "--script" | "--frames" | "--strip" | "--trace" | "--list-scenes"
        )
    })
}

fn base(s: &mut AppState) {
    s.workspace = Some("loi-workspace".into());
    s.images = Some(
        [Images {
            have: [true; 6],
            rom: Some(Rom::Lineage),
        }; 2],
    );
}

fn at(s: &mut AppState, step: WizardStep, device: Option<DeviceMode>, coach: Coach) {
    base(s);
    s.wizard_step = step;
    s.advanced_step = step;
    s.device = device;
    s.coach = coach;
    s.room = Room::Said;
}

fn ios(s: &mut AppState, step: WizardStep) {
    at(
        s,
        step,
        Some(DeviceMode::Normal),
        Coach::frozen(Phase::Connect, 0.0),
    );
}

fn building(s: &mut AppState) {
    s.images = Some(
        [Images {
            have: [false, false, true, false, true, true],
            rom: None,
        }; 2],
    );
    s.build.running = true;
    for (step, state) in [
        ("kernel", StepState::Done),
        ("firmware", StepState::Done),
        ("vendor", StepState::Started),
    ] {
        debug_assert!(step != "vendor" || crate::build_tab::STEPS[2] == Step::Vendor);
        s.build.set_step(step, state);
    }
    s.build.log = [
        "==> kernel: loi-kernel-apple (d221)",
        "  CC      drivers/gpu/drm/apple/dcp.o",
        "  LD      vmlinux",
        "  GZIP    arch/arm64/boot/Image.gz",
        "==> kernel: done",
        "==> firmware: staging from orchard",
        "    speaker, camera and wifi firmware verified",
        "==> firmware: done",
        "==> vendor: loi-vendor-a11",
        "    packing vendor.img (erofs)",
    ]
    .map(String::from)
    .to_vec();
}

pub const ALL: &[Scene] = &[
    ("beginner-board", |s| ios(s, WizardStep::Board)),
    ("beginner-rom", |s| ios(s, WizardStep::Rom)),
    ("beginner-root", |s| ios(s, WizardStep::Root)),
    ("beginner-source", |s| {
        ios(s, WizardStep::Source);
        building(s);
    }),
    ("beginner-download", |s| {
        ios(s, WizardStep::Source);
        s.source = BuildSource::Download;
        s.releases = Some(Ok(vec![]));
    }),
    ("flash-make-room", |s| {
        ios(s, WizardStep::Flash);
        s.room = Room::Unasked;
    }),
    ("flash-make-room-detected", |s| {
        ios(s, WizardStep::Flash);
        s.room = Room::Unasked;
        s.ios_major = Some(17);
    }),
    ("flash-checking", |s| {
        at(
            s,
            WizardStep::Flash,
            None,
            Coach::frozen(Phase::Working, 1.0),
        );
        flashing(s);
        s.flash_stage = FlashStage::Check;
        s.flash.write = None;
        s.flash.log.truncate(2);
    }),
    ("flash-no-room", |s| {
        ios(s, WizardStep::Flash);
        no_room(s);
    }),
    ("flash-already-installed", |s| {
        ios(s, WizardStep::Flash);
        no_room(s);
        s.room = Room::Taken;
    }),
    ("dfu-connect", |s| {
        at(
            s,
            WizardStep::Flash,
            None,
            Coach::frozen(Phase::Connect, 0.0),
        );
    }),
    ("beginner-flash", |s| {
        at(
            s,
            WizardStep::Flash,
            Some(DeviceMode::Normal),
            Coach::frozen(Phase::Enter(1), 1.2),
        );
    }),
    ("dfu-hold-side", |s| {
        at(
            s,
            WizardStep::Flash,
            Some(DeviceMode::Normal),
            Coach::frozen(Phase::Enter(3), 4.0),
        );
    }),
    ("dfu-walkthrough", |s| {
        at(
            s,
            WizardStep::Flash,
            None,
            Coach::frozen(Phase::Enter(4), 1.9),
        );
    }),
    ("dfu-missed", |s| {
        let mut c = Coach::frozen(Phase::Missed(Miss::Rebooted), 2.0);
        c.misses = 1;
        at(s, WizardStep::Flash, Some(DeviceMode::Normal), c);
    }),
    ("dfu-recovery", |s| {
        at(
            s,
            WizardStep::Flash,
            Some(DeviceMode::Recovery),
            Coach::frozen(Phase::Escape(Stuck::Recovery, 2), 3.0),
        );
    }),
    ("dfu-ready", |s| {
        at(
            s,
            WizardStep::Flash,
            Some(DeviceMode::Dfu),
            Coach::frozen(Phase::Ready, 1.0),
        );
    }),
    ("flash-other-system", |s| {
        at(
            s,
            WizardStep::Flash,
            Some(DeviceMode::Dfu),
            Coach::frozen(Phase::Ready, 1.0),
        );
        s.rom = Rom::Evolutionx;
    }),
    ("flash-confirm", |s| {
        at(
            s,
            WizardStep::Flash,
            Some(DeviceMode::Dfu),
            Coach::frozen(Phase::Ready, 1.0),
        );
        s.flash.confirm_open = true;
    }),
    ("flash-running", |s| {
        at(
            s,
            WizardStep::Flash,
            None,
            Coach::frozen(Phase::Working, 1.0),
        );
        flashing(s);
    }),
    ("flash-failed", |s| {
        at(
            s,
            WizardStep::Flash,
            Some(DeviceMode::Normal),
            Coach::frozen(Phase::Enter(0), 2.0),
        );
        flashing(s);
        s.flash.running = false;
        s.flash.error = Some("writing loi_system: the phone left USB at 1411 MB".into());
        s.flash
            .log
            .push("error: writing loi_system: the phone left USB at 1411 MB".into());
    }),
    ("boot", |s| {
        at(
            s,
            WizardStep::Boot,
            Some(DeviceMode::Dfu),
            Coach::frozen(Phase::Ready, 1.0),
        );
        s.flash.done = true;
        s.flashed = Some((Rom::Lineage, true));
    }),
    ("advanced-dashboard", |s| {
        ios(s, WizardStep::Source);
        s.mode = Mode::Advanced;
        building(s);
    }),
    ("advanced-flash", |s| {
        at(
            s,
            WizardStep::Flash,
            None,
            Coach::frozen(Phase::Working, 1.0),
        );
        s.mode = Mode::Advanced;
        flashing(s);
    }),
    ("advanced-dfu", |s| {
        at(
            s,
            WizardStep::Flash,
            None,
            Coach::frozen(Phase::Enter(4), 1.9),
        );
        s.mode = Mode::Advanced;
    }),
    ("advanced-no-room", |s| {
        ios(s, WizardStep::Flash);
        no_room(s);
        s.mode = Mode::Advanced;
    }),
    ("advanced-boot", |s| {
        at(
            s,
            WizardStep::Boot,
            None,
            Coach::frozen(Phase::Enter(5), 3.4),
        );
        s.mode = Mode::Advanced;
        s.flash.done = true;
        s.flashed = Some((Rom::Lineage, true));
    }),
    ("no-workspace", |s| {
        s.workspace = None;
        s.wizard_step = WizardStep::Flash;
        s.coach = Coach::frozen(Phase::NoWorkspace, 0.0);
    }),
];

/// The wording of `loi_cli::install`'s own log.
fn flashing(s: &mut AppState) {
    s.flash.running = true;
    s.flash_stage = FlashStage::Write;
    s.flash.write = Some(("loi_system".into(), 1411 << 20, 2930 << 20));
    s.flash.log = [
        "Waiting for DFU mode (05ac:1227) without forcing Recovery Mode...",
        "DFU detected! Booting loi recovery...",
        "/dev/nvme0n1 (table sha256:4be1...):",
        "  keep   #1   Container      6..10485760",
        "  create      loi_boot       10486016..10748159    1024 MiB",
        "  create      loi_vendor     10748160..11010303    1024 MiB",
        "  create      loi_system     11010304..12583167    6144 MiB",
        "  create      loi_userdata   12583168..15624986   11882 MiB",
        "partitions created: loi_boot, loi_vendor, loi_system, loi_userdata",
    ]
    .map(String::from)
    .to_vec();
}

fn no_room(s: &mut AppState) {
    s.room = Room::Short {
        required: 14 << 30,
        available: (36 << 30) / 10,
    };
    s.flash.error = Some("insufficient free space".into());
}
