//! The DFU coach: a state machine that walks someone through putting an
//! iPhone X into DFU mode, paced by a clock and corrected by what the phone
//! is really doing on USB.
//!
//! It is always running. Nothing opens it: `app::poll` ticks it every frame
//! with the device mode `dfu::poll_forever` last saw, and `coach_view.rs`
//! draws whatever phase it is in. There is no UI code in this file, so every
//! transition is unit-tested without a window.
//!
//! What USB can and cannot tell us: button presses are invisible, so the
//! short clicks and the two timed holds run on the clock. But the moment iOS
//! is forced off, the phone drops off the bus, and that is the same moment
//! the screen goes black. [`Coach::tick`] uses that drop to move from "hold
//! Side until black" to "add Volume Down" at the right time, instead of
//! guessing. Landing anywhere other than DFU (iOS back up, Recovery) is
//! equally visible, and becomes an explained miss followed by a retry.
//!
//! The sequence and timings are `loi_cli::launch`'s own: Vol Up, Vol Down,
//! hold Side until black, Side + Vol Down 5s, Vol Down 10s.

use loi_cli::progress::DeviceMode;
use rune::Live;

/// What a button is doing during one beat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Press {
    #[default]
    Idle,
    /// A quick click.
    Click,
    /// Pressed and held for the whole beat.
    Hold,
}

/// One instruction: what to do, with which buttons, for how long.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Beat {
    pub title: &'static str,
    pub detail: &'static str,
    /// The short form for the step list.
    pub short: &'static str,
    /// How long, in words, for the step list.
    pub length: &'static str,
    pub up: Press,
    pub down: Press,
    pub side: Press,
    pub secs: f64,
    /// Ends on something the phone does, so a countdown would be a lie.
    pub open_ended: bool,
}

const REST: Beat = Beat {
    title: "",
    detail: "",
    short: "",
    length: "",
    up: Press::Idle,
    down: Press::Idle,
    side: Press::Idle,
    secs: 0.0,
    open_ended: false,
};

/// Into DFU. Beat 0 is a breather before the first press; 1-5 are the steps.
pub const ENTER: [Beat; 6] = [
    Beat {
        title: "Get ready",
        detail: "Leave the cable in. The volume buttons are on the left edge, the Side button is on the right.",
        short: "Get ready",
        length: "",
        secs: 7.0,
        ..REST
    },
    Beat {
        title: "Click Volume Up",
        detail: "One quick press, then let go.",
        short: "Click Volume Up",
        length: "click",
        up: Press::Click,
        secs: 2.5,
        ..REST
    },
    Beat {
        title: "Click Volume Down",
        detail: "One quick press, then let go.",
        short: "Click Volume Down",
        length: "click",
        down: Press::Click,
        secs: 2.5,
        ..REST
    },
    Beat {
        title: "Hold Side",
        detail: "Keep holding until the screen goes black. Ignore the power-off slider. We'll spot the moment it drops.",
        short: "Hold Side",
        length: "until black",
        side: Press::Hold,
        secs: 10.0,
        open_ended: true,
        ..REST
    },
    Beat {
        title: "Add Volume Down",
        detail: "Don't let go of Side. Hold both together.",
        short: "Hold Side + Volume Down",
        length: "5 s",
        down: Press::Hold,
        side: Press::Hold,
        secs: 5.0,
        ..REST
    },
    Beat {
        title: "Let go of Side",
        detail: "Keep holding Volume Down. The screen should stay black the whole time.",
        short: "Keep only Volume Down",
        length: "10 s",
        down: Press::Hold,
        secs: 10.0,
        ..REST
    },
];

/// Back to iOS from Recovery or a bare m1n1, so DFU can be tried cleanly.
pub const ESCAPE: [Beat; 4] = [
    Beat {
        title: "Click Volume Up",
        detail: "One quick press, then let go.",
        short: "Click Volume Up",
        length: "click",
        up: Press::Click,
        secs: 2.5,
        ..REST
    },
    Beat {
        title: "Click Volume Down",
        detail: "One quick press, then let go.",
        short: "Click Volume Down",
        length: "click",
        down: Press::Click,
        secs: 2.5,
        ..REST
    },
    Beat {
        title: "Hold Side",
        detail: "Keep holding until the Apple logo shows up, then let go.",
        short: "Hold Side",
        length: "until logo",
        side: Press::Hold,
        secs: 12.0,
        open_ended: true,
        ..REST
    },
    Beat {
        title: "Waiting for iOS to start",
        detail: "Hands off the buttons. The DFU steps start by themselves once the phone is back.",
        short: "Let iOS start",
        length: "about 30 s",
        secs: 30.0,
        open_ended: true,
        ..REST
    },
];

/// First beat that only makes sense once the screen is black.
const AFTER_BLACK: usize = 4;
/// Still in iOS this long into "hold Side": it isn't being held.
const SIDE_LIMIT: f64 = 16.0;
/// How long after the last hold to keep listening for DFU.
const GRACE: f64 = 4.0;
/// How long a miss stays up before the next try.
const MISS_SECS: f64 = 7.0;
/// Give up on a restarting phone coming back and ask for the cable.
const RESTART_LIMIT: f64 = 75.0;

/// Why an attempt didn't land in DFU.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Miss {
    /// The Side button never took: iOS is still up.
    StillOn,
    /// The phone restarted into iOS.
    Rebooted,
    /// It stopped in Recovery (or m1n1) instead.
    Recovery,
    /// The whole sequence ran and nothing showed up on USB.
    NoSignal,
}

/// A mode the phone has to be restarted out of before DFU.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stuck {
    Recovery,
    M1n1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    NoWorkspace,
    /// Nothing on USB.
    Connect,
    /// On [`ENTER`]'s beat `n`.
    Enter(usize),
    Missed(Miss),
    /// On [`ESCAPE`]'s beat `n`.
    Escape(Stuck, usize),
    /// In DFU.
    Ready,
    /// A flash or boot has the phone; it is meant to come and go on USB.
    Working,
    /// On USB in a mode we have no name for (a booted Android, for one).
    Unknown,
}

/// The phone as the coach sees it. Unlike `Option<DeviceMode>`, this keeps
/// "no checkout to poll from" and "no phone" apart: `orchard devices --json`
/// prints an empty list with nothing plugged in, which `poll_device` turns
/// into `None`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    NoWorkspace,
    Gone,
    Ios,
    Recovery,
    M1n1,
    Dfu,
    Unknown,
}

impl Link {
    pub fn new(has_workspace: bool, device: Option<DeviceMode>) -> Self {
        if !has_workspace {
            return Link::NoWorkspace;
        }
        match device {
            None | Some(DeviceMode::Disconnected) => Link::Gone,
            Some(DeviceMode::Normal) => Link::Ios,
            Some(DeviceMode::Recovery) => Link::Recovery,
            Some(DeviceMode::M1n1) => Link::M1n1,
            Some(DeviceMode::Dfu) => Link::Dfu,
            Some(DeviceMode::Unknown) => Link::Unknown,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Coach {
    pub phase: Phase,
    /// Clock time the phase began. Slides forward while paused.
    since: f64,
    /// The clock at the last tick.
    now: f64,
    pub paused: bool,
    /// Misses so far; 0 on the first try.
    pub misses: u32,
    /// Started by hand with nothing on USB, so there is no drop to wait for.
    blind: bool,
    /// The phone isn't needed yet; see [`Coach::rehearse`].
    rehearsing: bool,
    /// What's on screen is a demonstration: nobody should press anything.
    pub preview: bool,
    /// Ignore the phone and the clock (documentation scenes).
    frozen: bool,
    /// The current beat's progress, 0 to 1. Live, so the bars and the ring
    /// move every frame without rebuilding the view.
    pub progress: Live<f32>,
    /// The same number as a stroke span, for the ring.
    pub ring: Live<[f32; 2]>,
}

impl Default for Coach {
    fn default() -> Self {
        Self {
            phase: Phase::Connect,
            since: 0.0,
            now: 0.0,
            paused: false,
            misses: 0,
            blind: false,
            rehearsing: false,
            preview: false,
            frozen: false,
            progress: Live::new(0.0),
            ring: Live::new([0.0, 0.0]),
        }
    }
}

impl Coach {
    /// A coach stopped `secs` into `phase`, for screenshots.
    pub fn frozen(phase: Phase, secs: f64) -> Self {
        let coach = Self {
            phase,
            now: secs,
            frozen: true,
            ..Self::default()
        };
        coach.publish();
        coach
    }

    /// Seconds into the current phase.
    fn elapsed(&self) -> f64 {
        (self.now - self.since).max(0.0)
    }

    /// The beat being shown, if this phase has one.
    pub fn beat(&self) -> Option<&'static Beat> {
        match self.phase {
            Phase::Enter(i) => ENTER.get(i),
            Phase::Escape(_, i) => ESCAPE.get(i),
            _ => None,
        }
    }

    /// Whole seconds left on a countdown, or `None` where the phone decides.
    pub fn seconds_left(&self) -> Option<u32> {
        if self.preview {
            return None;
        }
        let secs = match self.phase {
            Phase::Missed(_) => MISS_SECS,
            _ => self.beat().filter(|b| !b.open_ended)?.secs,
        };
        Some((secs - self.elapsed()).ceil().max(0.0) as u32)
    }

    /// Whether the clock is driving this phase (so frames are needed).
    pub fn is_timed(&self) -> bool {
        !self.paused
            && !self.frozen
            && matches!(
                self.phase,
                Phase::Enter(_) | Phase::Escape(..) | Phase::Missed(_)
            )
    }

    /// Before the Flash step there is nothing to put the phone in DFU for, so
    /// with an iPhone sitting in iOS the steps loop as a demonstration rather
    /// than as orders with a countdown. Anything the phone really does (DFU,
    /// Recovery, going black under someone following along) is still live.
    /// Leaving rehearsal starts the real thing from the top.
    pub fn rehearse(&mut self, on: bool) {
        if self.frozen || self.rehearsing == on {
            return;
        }
        self.rehearsing = on;
        if self.preview || matches!(self.phase, Phase::Enter(_)) {
            self.preview = false;
            self.paused = false;
            self.enter(if on { Phase::Connect } else { Phase::Enter(0) });
        }
    }

    pub fn toggle_pause(&mut self) {
        self.paused = !self.paused;
    }

    /// From the top, now. `blind` when nothing is on USB to react to.
    pub fn restart(&mut self, blind: bool) {
        self.paused = false;
        self.blind = blind;
        self.enter(Phase::Enter(0));
    }

    fn enter(&mut self, phase: Phase) {
        self.phase = phase;
        self.since = self.now;
        self.publish();
    }

    fn publish(&self) {
        let secs = match self.phase {
            Phase::Missed(_) => MISS_SECS,
            _ => self.beat().map_or(0.0, |b| b.secs),
        };
        let done = if secs > 0.0 {
            (self.elapsed() / secs).min(1.0) as f32
        } else {
            0.0
        };
        self.progress.set(done);
        self.ring.set([0.0, done]);
    }

    /// Advances to `now` given what is on USB and whether a flash or boot is
    /// running. True when the phase changed.
    pub fn tick(&mut self, now: f64, link: Link, busy: bool) -> bool {
        if self.frozen {
            return false;
        }
        if self.paused {
            self.since += now - self.now;
        }
        self.now = now;
        if link == Link::Ios {
            self.blind = false;
        }
        let was_preview = self.preview;
        self.preview = self.rehearsing && link == Link::Ios;
        let next = self.next(link, busy, was_preview);
        if next == self.phase {
            self.publish();
            return false;
        }
        match next {
            Phase::Missed(_) => self.misses += 1,
            Phase::Ready => {
                self.misses = 0;
                self.paused = false;
            }
            _ => {}
        }
        self.enter(next);
        true
    }

    fn next(&self, link: Link, busy: bool, was_preview: bool) -> Phase {
        use Phase::*;
        let t = self.elapsed();
        let here = self.phase;
        // The phone leaves DFU on purpose once a flash or boot takes it.
        let handed_over = busy && matches!(here, Ready | Working);
        match link {
            Link::NoWorkspace => NoWorkspace,
            Link::Dfu => Ready,
            Link::Gone | Link::Unknown | Link::M1n1 if handed_over => Working,
            Link::Ios if self.preview => match here {
                Enter(i) if t < ENTER[i].secs => here,
                Enter(i) if i + 1 < ENTER.len() => Enter(i + 1),
                _ => Enter(1),
            },
            // The demonstration had its screen black, not the phone.
            Link::Gone if was_preview && !matches!(here, Enter(2 | 3)) => Connect,
            Link::Ios => match here {
                Enter(i) if i >= AFTER_BLACK => Missed(Miss::Rebooted),
                Enter(3) if t >= SIDE_LIMIT => Missed(Miss::StillOn),
                Enter(i) if i < 3 && t >= ENTER[i].secs => Enter(i + 1),
                Enter(_) => here,
                Missed(_) if t < MISS_SECS => here,
                _ => Enter(0),
            },
            Link::Recovery | Link::M1n1 => {
                let stuck = if link == Link::M1n1 {
                    Stuck::M1n1
                } else {
                    Stuck::Recovery
                };
                match here {
                    Enter(i) if i >= 3 => Missed(Miss::Recovery),
                    Missed(Miss::Recovery) if t < MISS_SECS => here,
                    Escape(was, i) if was == stuck => {
                        let limit = if i == 2 { SIDE_LIMIT } else { ESCAPE[i].secs };
                        if t >= limit {
                            Escape(stuck, (i + 1) % ESCAPE.len())
                        } else {
                            here
                        }
                    }
                    _ => Escape(stuck, 0),
                }
            }
            Link::Unknown if !matches!(here, Enter(3..) | Missed(_) | Escape(..)) => Unknown,
            Link::Gone | Link::Unknown => match here {
                // The drop: iOS just went down, so the screen just went black.
                // From beat 2 too, for someone a little ahead of the pace.
                Enter(2 | 3) if !self.blind => Enter(AFTER_BLACK),
                Enter(i) if i < AFTER_BLACK => {
                    if !self.blind {
                        Connect
                    } else if t >= ENTER[i].secs {
                        Enter(i + 1)
                    } else {
                        here
                    }
                }
                Enter(4) if t >= ENTER[4].secs => Enter(5),
                Enter(5) if t >= ENTER[5].secs + GRACE => Missed(Miss::NoSignal),
                Enter(_) => here,
                Missed(_) if t < MISS_SECS => here,
                Escape(_, 3) if t < RESTART_LIMIT => here,
                Escape(_, 3) => Connect,
                Escape(stuck, _) => Escape(stuck, 3),
                _ => Connect,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ticks at 10 Hz for `secs`, returning each phase entered.
    fn run(c: &mut Coach, now: &mut f64, secs: f64, link: Link) -> Vec<Phase> {
        run_busy(c, now, secs, link, false)
    }

    fn run_busy(c: &mut Coach, now: &mut f64, secs: f64, link: Link, busy: bool) -> Vec<Phase> {
        let mut seen = Vec::new();
        for _ in 0..(secs * 10.0).round() as usize {
            *now += 0.1;
            if c.tick(*now, link, busy) {
                seen.push(c.phase);
            }
        }
        seen
    }

    #[test]
    fn plugging_in_starts_the_steps_with_no_click() {
        let (mut c, mut now) = (Coach::default(), 0.0);
        assert_eq!(run(&mut c, &mut now, 1.0, Link::Gone), []);
        assert_eq!(run(&mut c, &mut now, 0.1, Link::Ios), [Phase::Enter(0)]);
        assert_eq!(
            run(&mut c, &mut now, 13.0, Link::Ios),
            [Phase::Enter(1), Phase::Enter(2), Phase::Enter(3)]
        );
    }

    #[test]
    fn rehearsal_loops_without_misses_and_real_life_still_interrupts_it() {
        let (mut c, mut now) = (Coach::default(), 0.0);
        c.rehearse(true);
        let seen = run(&mut c, &mut now, 70.0, Link::Ios);
        assert!(seen.iter().all(|p| matches!(p, Phase::Enter(1..=5))));
        assert!(seen.iter().filter(|p| **p == Phase::Enter(1)).count() > 1);
        assert!(c.preview && c.misses == 0 && c.seconds_left().is_none());
        // Unplugging mid-demonstration is just unplugging.
        while c.phase != Phase::Enter(5) {
            run(&mut c, &mut now, 0.1, Link::Ios);
        }
        assert_eq!(run(&mut c, &mut now, 0.1, Link::Gone), [Phase::Connect]);
        assert_eq!(run(&mut c, &mut now, 0.1, Link::Dfu), [Phase::Ready]);
    }

    #[test]
    fn reaching_the_flash_step_starts_the_real_thing_from_the_top() {
        let (mut c, mut now) = (Coach::default(), 0.0);
        c.rehearse(true);
        run(&mut c, &mut now, 20.0, Link::Ios);
        c.rehearse(false);
        assert_eq!(c.phase, Phase::Enter(0));
        run(&mut c, &mut now, 0.1, Link::Ios);
        assert!(!c.preview && c.seconds_left().is_some());
    }

    #[test]
    fn the_usb_drop_is_what_ends_hold_side() {
        let (mut c, mut now) = (Coach::default(), 0.0);
        run(&mut c, &mut now, 14.0, Link::Ios);
        assert_eq!(c.phase, Phase::Enter(3));
        assert_eq!(run(&mut c, &mut now, 0.1, Link::Gone), [Phase::Enter(4)]);
        assert_eq!(run(&mut c, &mut now, 5.2, Link::Gone), [Phase::Enter(5)]);
        assert_eq!(run(&mut c, &mut now, 0.1, Link::Dfu), [Phase::Ready]);
    }

    #[test]
    fn dfu_is_recognised_from_any_phase_even_paused() {
        for phase in [
            Phase::Connect,
            Phase::Enter(1),
            Phase::Missed(Miss::Rebooted),
            Phase::Escape(Stuck::Recovery, 2),
            Phase::Unknown,
        ] {
            let mut c = Coach {
                phase,
                paused: true,
                ..Coach::default()
            };
            assert!(c.tick(0.1, Link::Dfu, false));
            assert_eq!(c.phase, Phase::Ready);
            assert!(!c.paused);
        }
    }

    #[test]
    fn a_restart_into_ios_is_explained_then_retried() {
        let (mut c, mut now) = (Coach::default(), 0.0);
        run(&mut c, &mut now, 14.0, Link::Ios);
        run(&mut c, &mut now, 8.0, Link::Gone);
        assert_eq!(
            run(&mut c, &mut now, 8.0, Link::Ios),
            [Phase::Missed(Miss::Rebooted), Phase::Enter(0)]
        );
        assert_eq!(c.misses, 1);
    }

    #[test]
    fn never_pressing_anything_is_a_miss_not_a_hang() {
        let (mut c, mut now) = (Coach::default(), 0.0);
        let seen = run(&mut c, &mut now, 40.0, Link::Ios);
        assert!(seen.contains(&Phase::Missed(Miss::StillOn)));
        assert_eq!(seen.last(), Some(&Phase::Enter(0)));
    }

    #[test]
    fn recovery_mid_attempt_is_a_miss_then_the_way_back_out() {
        let (mut c, mut now) = (Coach::default(), 0.0);
        run(&mut c, &mut now, 14.0, Link::Ios);
        run(&mut c, &mut now, 2.0, Link::Gone);
        assert_eq!(
            run(&mut c, &mut now, 8.0, Link::Recovery),
            [
                Phase::Missed(Miss::Recovery),
                Phase::Escape(Stuck::Recovery, 0)
            ]
        );
        run(&mut c, &mut now, 6.0, Link::Recovery);
        assert_eq!(
            run(&mut c, &mut now, 1.0, Link::Gone),
            [Phase::Escape(Stuck::Recovery, 3)]
        );
        assert_eq!(run(&mut c, &mut now, 0.1, Link::Ios), [Phase::Enter(0)]);
    }

    #[test]
    fn a_flash_taking_the_phone_out_of_dfu_is_not_an_unplug() {
        let (mut c, mut now) = (Coach::default(), 0.0);
        run(&mut c, &mut now, 0.1, Link::Dfu);
        assert_eq!(
            run_busy(&mut c, &mut now, 3.0, Link::Gone, true),
            [Phase::Working]
        );
        assert_eq!(run_busy(&mut c, &mut now, 3.0, Link::M1n1, true), []);
        // checkm8 lost the race: iOS is back, so ask for DFU again.
        assert_eq!(
            run_busy(&mut c, &mut now, 0.1, Link::Ios, true),
            [Phase::Enter(0)]
        );
        // And once nothing is running, a missing phone is a missing phone.
        run(&mut c, &mut now, 0.1, Link::Dfu);
        assert_eq!(run(&mut c, &mut now, 0.1, Link::Gone), [Phase::Connect]);
    }

    #[test]
    fn pausing_stops_the_clock_and_resuming_continues_it() {
        let (mut c, mut now) = (Coach::default(), 0.0);
        run(&mut c, &mut now, 3.0, Link::Ios);
        let left = c.seconds_left();
        c.toggle_pause();
        assert_eq!(run(&mut c, &mut now, 60.0, Link::Ios), []);
        assert_eq!(c.seconds_left(), left);
        c.toggle_pause();
        assert_eq!(run(&mut c, &mut now, 5.0, Link::Ios), [Phase::Enter(1)]);
    }

    #[test]
    fn started_by_hand_with_no_phone_runs_on_the_clock_alone() {
        let (mut c, mut now) = (Coach::default(), 0.0);
        c.restart(true);
        let seen = run(&mut c, &mut now, 60.0, Link::Gone);
        assert_eq!(
            seen,
            [
                Phase::Enter(1),
                Phase::Enter(2),
                Phase::Enter(3),
                Phase::Enter(4),
                Phase::Enter(5),
                Phase::Missed(Miss::NoSignal),
                Phase::Connect
            ]
        );
    }

    #[test]
    fn no_phone_and_no_workspace_are_different_things() {
        assert_eq!(Link::new(false, None), Link::NoWorkspace);
        assert_eq!(Link::new(true, None), Link::Gone);
        assert_eq!(Link::new(true, Some(DeviceMode::Normal)), Link::Ios);
    }
}
