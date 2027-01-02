//! Draws the DFU coach (`coach.rs`), two ways:
//!
//! - [`stage`]: the whole main area, on the Flash and Boot steps.
//! - [`pane`]: the column beside everything else, always there.
//!
//! Neither has an "open" state. What is on screen follows from the phone.

use std::f32::consts::FRAC_PI_2;

use rune::{Color, El, LineCap, Path, Shape, Spring, Transition, canvas, col, el, icon, row, text};
use rune_kit::Kit;
use rune_theme_opencode::icons;

use crate::coach::{Beat, Coach, ENTER, ESCAPE, Link, Miss, Phase, Stuck};
use crate::phone_art::{Buttons, Screen, phone};
use crate::state::AppState;
use crate::style::{self, Tone};

/// The detected USB mode, in words.
pub fn mode(s: &AppState) -> (Tone, &'static str) {
    if s.coach.phase == Phase::Working {
        return (Tone::Accent, "In use");
    }
    // Follow the phase where it says more than the raw link: mid-sequence,
    // "off USB" is progress, not a missing phone.
    match s.coach.phase {
        Phase::Enter(4 | 5) if !s.coach.preview => return (Tone::Accent, "Screen off"),
        Phase::Escape(_, 3) => return (Tone::Accent, "Restarting"),
        _ => {}
    }
    match s.link() {
        Link::NoWorkspace => (Tone::Warn, "No workspace"),
        Link::Gone => (Tone::Idle, "Not connected"),
        Link::Ios => (Tone::Accent, "iOS"),
        Link::Recovery => (Tone::Warn, "Recovery mode"),
        Link::M1n1 => (Tone::Warn, "m1n1"),
        Link::Dfu => (Tone::Good, "DFU mode"),
        Link::Unknown => (Tone::Idle, "Unknown mode"),
    }
}

struct Says {
    tone: Tone,
    eyebrow: String,
    title: &'static str,
    detail: &'static str,
}

fn says(c: &Coach) -> Says {
    let attempt = if c.misses > 0 {
        format!(", try {}", c.misses + 1)
    } else {
        String::new()
    };
    let (tone, eyebrow, title, detail) = match c.phase {
        Phase::NoWorkspace => (
            Tone::Warn,
            "Can't see the phone".into(),
            "No loi-workspace found",
            "Start loi-gui from inside the checkout. It needs orchard from there to watch USB.",
        ),
        Phase::Connect => (
            Tone::Accent,
            "Watching USB".into(),
            "Plug in your iPhone",
            "Straight into this computer, not a hub. This moves on by itself as soon as it shows up.",
        ),
        Phase::Enter(i) if c.preview => (
            Tone::Accent,
            format!("Preview, step {i} of {}", ENTER.len() - 1),
            ENTER[i].title,
            ENTER[i].detail,
        ),
        Phase::Enter(0) => (
            Tone::Accent,
            format!("iPhone found in iOS{attempt}"),
            ENTER[0].title,
            ENTER[0].detail,
        ),
        Phase::Enter(i) => (
            Tone::Accent,
            format!("Step {i} of {}{attempt}", ENTER.len() - 1),
            ENTER[i].title,
            ENTER[i].detail,
        ),
        Phase::Missed(miss) => {
            let (title, detail) = match miss {
                Miss::StillOn => (
                    "It's still in iOS",
                    "Side wasn't held long enough. Click Volume Up and Volume Down first, then keep Side pressed.",
                ),
                Miss::Rebooted => (
                    "It restarted instead",
                    "That's the common one: Side was held a moment too long, or Volume Down was let go early.",
                ),
                Miss::Recovery => (
                    "It stopped in Recovery",
                    "Close. No harm done. We'll go back to iOS first, then try again.",
                ),
                Miss::NoSignal => (
                    "No DFU this time",
                    "If the screen is black, hold Side until the Apple logo. We'll pick up from there.",
                ),
            };
            (Tone::Warn, "Not quite".into(), title, detail)
        }
        Phase::Escape(stuck, i) => {
            let here = match stuck {
                Stuck::Recovery => "In Recovery: back to iOS first",
                Stuck::M1n1 => "Stuck in m1n1: back to iOS first",
            };
            (Tone::Warn, here.into(), ESCAPE[i].title, ESCAPE[i].detail)
        }
        Phase::Ready => (
            Tone::Good,
            "DFU detected".into(),
            "You're in DFU mode",
            "Let go of everything. A black screen is right.",
        ),
        Phase::Working => (
            Tone::Accent,
            "Connected".into(),
            "Working on the phone",
            "Leave the cable in. The phone will drop off USB and come back; that's normal.",
        ),
        Phase::Unknown => (
            Tone::Idle,
            "Connected".into(),
            "Not a mode we know",
            "If Android is running, that's expected. Otherwise restart it: click Volume Up, click Volume Down, hold Side.",
        ),
    };
    Says {
        tone,
        eyebrow,
        title,
        detail,
    }
}

fn screen(phase: Phase) -> Screen {
    match phase {
        Phase::NoWorkspace | Phase::Connect => Screen::Absent,
        Phase::Enter(0..=3) | Phase::Missed(Miss::StillOn | Miss::Rebooted) => Screen::Ios,
        Phase::Missed(Miss::Recovery) | Phase::Escape(Stuck::Recovery, 0..=2) => Screen::Recovery,
        Phase::Escape(Stuck::M1n1, 0..=2) => Screen::M1n1,
        Phase::Ready => Screen::Dfu,
        Phase::Working => Screen::Busy,
        Phase::Enter(_) | Phase::Escape(..) | Phase::Missed(_) | Phase::Unknown => Screen::Off,
    }
}

fn picture(c: &Coach, k: &Kit, h: f32, gutter: f32) -> El {
    let b = c.beat().map_or(Buttons::default(), |b| Buttons {
        up: b.up,
        down: b.down,
        side: b.side,
    });
    let cable = c.phase != Phase::NoWorkspace;
    phone(k, h, gutter, screen(c.phase), b, cable)
}

/// Words that cross-fade when the instruction changes.
fn swap(e: El, key: String) -> El {
    e.key(key)
        .transition(Transition::offset(0.0, 10.0).combined(Transition::opacity()))
}

fn phase_key(phase: Phase) -> String {
    format!("{phase:?}")
}

/// The countdown: a ring that closes over the beat, with the seconds inside,
/// or what ends it where the phone decides.
fn ring(k: &Kit, c: &Coach, tone: Tone) -> Option<El> {
    const D: f32 = 104.0;
    const W: f32 = 7.0;
    let missed = matches!(c.phase, Phase::Missed(_));
    if c.beat().is_none() && !missed {
        return None;
    }
    let circle = Path::arc([D / 2.0; 2], (D - W) / 2.0, -FRAC_PI_2, FRAC_PI_2 * 3.0);
    let arc = |color: Color| {
        canvas(Shape::new().stroke_path(&circle, W, LineCap::Round, color))
            .absolute(0.0, 0.0)
            .size(D, D)
    };
    let middle = match c.seconds_left() {
        Some(n) => text(n.to_string())
            .font(style::NUMERAL)
            .color(k.c.text_base),
        None => col()
            .center()
            .child(icon(&icons::EYE, 20.0).color(tone.color()))
            .child(
                text(c.beat().map_or("", |b| b.length))
                    .font(style::SMALL_STRONG)
                    .color(k.c.text_muted),
            ),
    };
    Some(
        el().key("ring")
            .size(D, D)
            .center()
            .role("timer")
            .child(arc(k.c.layer_02).key("ring-track"))
            .child(arc(tone.color()).key("ring-arc").live_trim(&c.ring))
            .child(middle.key("ring-middle")),
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum At {
    Done,
    Now,
    Later,
}

fn step_row(k: &Kit, c: &Coach, n: usize, beat: &Beat, at: At, tone: Tone) -> El {
    let accent = tone.color();
    let badge = el()
        .key("badge")
        .size(22.0, 22.0)
        .radius(11.0)
        .center()
        .motion(Spring::SNAPPY);
    let badge = match at {
        At::Done => badge
            .fill(Tone::Good.color().alpha(0.18))
            .child(icon(&icons::CHECK, 14.0).color(Tone::Good.color())),
        At::Now => badge.fill(accent).child(
            text(n.to_string())
                .font(style::SMALL_STRONG)
                .color(k.c.bg_deep),
        ),
        At::Later => badge
            .border(1.0, k.c.border_strong)
            .child(text(n.to_string()).font(style::SMALL).color(k.c.text_faint)),
    };
    let ink = match at {
        At::Now => k.c.text_base,
        At::Done => k.c.text_muted,
        At::Later => k.c.text_faint,
    };
    let mut e = row()
        .key(format!("dfu-step-{n}"))
        .role("listitem")
        .w_full()
        .h(36.0)
        .px(10.0)
        .gap(12.0)
        .center_y()
        .radius(9.0)
        .clip_rounded(9.0)
        .motion(Spring::SMOOTH);
    if at == At::Now {
        // The row itself is the progress bar.
        e = e.fill(accent.alpha(0.12)).child(
            el().key("sweep")
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .origin(0.0, 0.5)
                .fill(accent.alpha(0.2))
                .live_w_frac(&c.progress),
        );
    }
    e.child(badge)
        .child(
            text(beat.short)
                .font(if at == At::Now {
                    style::LABEL
                } else {
                    style::BODY
                })
                .color(ink)
                .grow(1.0),
        )
        .child(text(beat.length).font(style::SMALL).color(ink))
}

/// The five steps into DFU (or the four back to iOS), checked off as they
/// happen. Shown before there is a phone as well, so it can be read ahead.
fn steps(k: &Kit, c: &Coach, tone: Tone) -> El {
    let (beats, at): (&[Beat], usize) = match c.phase {
        Phase::Escape(_, i) => (&ESCAPE, i + 1),
        Phase::Enter(i) => (&ENTER[1..], i),
        Phase::Ready | Phase::Working => (&ENTER[1..], usize::MAX),
        _ => (&ENTER[1..], 0),
    };
    let set = if matches!(c.phase, Phase::Escape(..)) {
        "escape"
    } else {
        "enter"
    };
    col()
        .key(format!("dfu-steps-{set}"))
        .role("list")
        .w_full()
        .gap(3.0)
        .children(beats.iter().enumerate().map(|(i, beat)| {
            let n = i + 1;
            let state = match n.cmp(&at) {
                std::cmp::Ordering::Less => At::Done,
                std::cmp::Ordering::Equal => At::Now,
                std::cmp::Ordering::Greater => At::Later,
            };
            step_row(k, c, n, beat, state, tone)
        }))
}

/// Pause and start over, when there is something to pause.
fn controls(k: &Kit, c: &Coach) -> Option<El> {
    if c.preview {
        return Some(
            row()
                .key("coach-preview")
                .w_full()
                .gap(9.0)
                .items_start()
                .child(
                    el().pt(2.0)
                        .child(icon(&icons::INFO, 14.0).color(k.c.icon_muted)),
                )
                .child(
                    style::prose(
                        "No need to press anything yet. We'll do this together at Flash.",
                        style::SMALL,
                        k.c.text_faint,
                    )
                    .grow(1.0)
                    .shrink(),
                ),
        );
    }
    let bar = row().key("coach-controls").gap(8.0);
    match c.phase {
        Phase::Enter(_) | Phase::Escape(..) | Phase::Missed(_) => Some(
            bar.child(style::secondary(
                k,
                "coach-pause",
                if c.paused { "Resume" } else { "Pause" },
                None,
                |s, _| s.coach.toggle_pause(),
            ))
            .child(style::secondary(
                k,
                "coach-restart",
                "Start over",
                Some(&icons::RESET),
                |s, _| {
                    let blind = s.link() == Link::Gone;
                    s.coach.restart(blind);
                },
            )),
        ),
        Phase::Connect => Some(bar.child(style::secondary(
            k,
            "coach-restart",
            "It's plugged in, start anyway",
            None,
            |s, _| s.coach.restart(true),
        ))),
        _ => None,
    }
}

/// The big one. `phone_h` is how tall the phone may be; `lower` replaces the
/// step list (a running task's log, say).
pub fn stage(s: &AppState, k: &Kit, phone_h: f32, lower: Option<El>) -> El {
    let c = &s.coach;
    let says = says(c);
    let key = phase_key(c.phase);

    let words = swap(
        col()
            .grow(1.0)
            .shrink()
            .gap(6.0)
            .child(
                text(says.eyebrow)
                    .font(style::SMALL_STRONG)
                    .color(says.tone.color()),
            )
            .child(style::prose(says.title, style::DISPLAY, k.c.text_base).key("coach-title"))
            .child(style::prose(says.detail, style::LEAD, k.c.text_muted)),
        format!("says-{key}"),
    );
    let mut top = row()
        .key("coach-top")
        .w_full()
        .min_h(128.0)
        .gap(24.0)
        .items_center()
        .child(words);
    if let Some(ring) = ring(k, c, says.tone) {
        top = top.child(ring);
    }

    let has_lower = lower.is_some();
    let mut right = col()
        .key("coach-right")
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .h_full()
        .justify_center()
        .gap(18.0)
        .child(top)
        .child(lower.unwrap_or_else(|| steps(k, c, says.tone)));
    if let Some(bar) = controls(k, c).filter(|_| !has_lower) {
        right = right.child(bar);
    }

    style::well(
        k,
        row()
            .key("dfu-stage")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .pl(4.0)
            .pr(32.0)
            .py(20.0)
            .gap(12.0)
            .items_center()
            .child(picture(c, k, phone_h, 138.0))
            .child(right),
    )
}

/// The one that is always there.
pub fn pane(s: &AppState, k: &Kit, phone_h: f32) -> El {
    let c = &s.coach;
    let says = says(c);
    let key = phase_key(c.phase);
    let (tone, mode) = mode(s);

    let head = row()
        .key("pane-head")
        .w_full()
        .gap(9.0)
        .center_y()
        .child(style::dot(tone, s.workspace.is_some()))
        .child(
            text("Your iPhone")
                .font(style::LABEL)
                .color(k.c.text_base)
                .grow(1.0),
        )
        .child(style::tag(mode, tone).key(format!("mode-{mode}")));

    let words = swap(
        col()
            .w_full()
            .gap(4.0)
            .child(
                text(says.eyebrow)
                    .font(style::SMALL_STRONG)
                    .color(says.tone.color()),
            )
            .child(
                row()
                    .w_full()
                    .gap(8.0)
                    .child(
                        style::prose(says.title, style::HEADING, k.c.text_base)
                            .grow(1.0)
                            .shrink(),
                    )
                    .child(match c.seconds_left() {
                        Some(n) => text(n.to_string())
                            .font(style::HEADING.features("\"tnum\""))
                            .color(says.tone.color()),
                        None => el(),
                    }),
            )
            .child(style::prose(says.detail, style::BODY, k.c.text_muted)),
        format!("pane-says-{key}"),
    );

    let mut body = col()
        .key("phone-pane")
        .w(300.0)
        .h_full()
        .min_h(0.0)
        .padding(18.0)
        .gap(16.0)
        .child(head)
        .child(
            col()
                .key("pane-phone")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .center()
                .child(picture(c, k, phone_h, 40.0)),
        )
        .child(beads(k, c, says.tone))
        .child(words.min_h(106.0));
    if let Some(bar) = controls(k, c) {
        body = body.child(bar);
    }
    style::well(k, body)
}

/// The step list, squeezed into five short bars.
fn beads(k: &Kit, c: &Coach, tone: Tone) -> El {
    let (count, at) = match c.phase {
        Phase::Enter(i) => (ENTER.len() - 1, i),
        Phase::Escape(_, i) => (ESCAPE.len(), i + 1),
        Phase::Ready | Phase::Working => (ENTER.len() - 1, usize::MAX),
        _ => (ENTER.len() - 1, 0),
    };
    row()
        .key("beads")
        .w_full()
        .gap(5.0)
        .children((1..=count).map(|n| {
            let track = el()
                .key(format!("bead-{n}"))
                .grow(1.0)
                .h(4.0)
                .radius(2.0)
                .clip_rounded(2.0)
                .motion(Spring::SMOOTH);
            match n.cmp(&at) {
                std::cmp::Ordering::Less => track.fill(Tone::Good.color()),
                std::cmp::Ordering::Equal => track.fill(tone.color().alpha(0.25)).child(
                    el().key("sweep")
                        .absolute(0.0, 0.0)
                        .w_full()
                        .h_full()
                        .origin(0.0, 0.5)
                        .fill(tone.color())
                        .live_w_frac(&c.progress),
                ),
                std::cmp::Ordering::Greater => track.fill(k.c.layer_02),
            }
        }))
}
