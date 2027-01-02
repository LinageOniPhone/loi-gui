//! The iPhone X, drawn from plain elements: the frame, its real button
//! layout, and a screen showing what the real phone's screen should show.
//!
//! The coach needs someone to glance at this and know which finger to move,
//! so a pressed button lights up, visibly travels into the frame, and grows
//! a labelled callout on its own side. Buttons sit where they are seen from
//! the front: mute switch and both volume keys on the left, Side on the right.

use rune::{Beat, Color, El, Sequence, Spring, TextStyle, Transition, col, el, icon, row, text};
use rune_kit::Kit;
use rune_theme_opencode::icons;

use crate::coach::Press;
use crate::style::{self, Tone};

/// What is on the phone's screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Ios,
    /// Settings, About, with this model number: where to look it up.
    About(&'static str),
    Off,
    Recovery,
    M1n1,
    /// Off, with our own check over it: a real phone in DFU shows nothing.
    Dfu,
    /// Nothing is connected, so nothing is known.
    Absent,
    /// A flash or boot is using it.
    Busy,
    Lineage,
    Evolution,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Buttons {
    pub up: Press,
    pub down: Press,
    pub side: Press,
}

/// Height over width of the real phone.
const ASPECT: f32 = 143.6 / 70.9;

const CLICK_IN: f32 = 3.0;
const CLICK_LEFT: &[Beat] = &[
    Beat::new(0.0),
    Beat::new(0.35),
    Beat::new(0.5).translate(CLICK_IN, 0.0),
    Beat::new(0.65).translate(CLICK_IN, 0.0),
    Beat::new(0.85),
    Beat::new(1.25),
];
const CLICK_RIGHT: &[Beat] = &[
    Beat::new(0.0),
    Beat::new(0.35),
    Beat::new(0.5).translate(-CLICK_IN, 0.0),
    Beat::new(0.65).translate(-CLICK_IN, 0.0),
    Beat::new(0.85),
    Beat::new(1.25),
];
/// The ring leaving a pressed button.
const RIPPLE: &[Beat] = &[
    Beat::new(0.0).opacity(0.0).scale(0.5),
    Beat::new(0.45).opacity(0.0).scale(0.5),
    Beat::new(0.55).opacity(0.7).scale(0.6),
    Beat::new(1.25).opacity(0.0).scale(1.5),
];
/// Callouts nudge towards the button they name.
const NUDGE_RIGHT: &[Beat] = &[
    Beat::new(0.0),
    Beat::new(0.5).translate(5.0, 0.0),
    Beat::new(1.25),
];
const NUDGE_LEFT: &[Beat] = &[
    Beat::new(0.0),
    Beat::new(0.5).translate(-5.0, 0.0),
    Beat::new(1.25),
];
/// The cable looking for its port.
const PLUG_IN: &[Beat] = &[
    Beat::new(0.0).translate(0.0, 22.0).opacity(0.5),
    Beat::new(0.9).translate(0.0, 0.0),
    Beat::new(1.7).translate(0.0, 0.0),
    Beat::new(2.4).translate(0.0, 22.0).opacity(0.5),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Left,
    Right,
}

struct Key {
    name: &'static str,
    callout: &'static str,
    press: Press,
    side: Side,
    top: f32,
    height: f32,
}

/// The phone `h` points tall with `gutter` points each side for callouts.
/// `cable` draws the USB cable under it.
pub fn phone(k: &Kit, h: f32, gutter: f32, screen: Screen, b: Buttons, cable: bool) -> El {
    let w = h / ASPECT;
    let mut stage = el()
        .key("phone")
        .size(w + gutter * 2.0, if cable { h + 44.0 } else { h })
        .role("img")
        .label(alt(screen));

    if cable {
        stage = stage.child(usb_cable(k, w + gutter * 2.0, h, screen));
    }

    let keys = [
        Key {
            name: "mute",
            callout: "",
            press: Press::Idle,
            side: Side::Left,
            top: 0.165,
            height: 0.035,
        },
        Key {
            name: "vol-up",
            callout: "Volume Up",
            press: b.up,
            side: Side::Left,
            top: 0.235,
            height: 0.075,
        },
        Key {
            name: "vol-down",
            callout: "Volume Down",
            press: b.down,
            side: Side::Left,
            top: 0.33,
            height: 0.075,
        },
        Key {
            name: "side",
            callout: "Side",
            press: b.side,
            side: Side::Right,
            top: 0.245,
            height: 0.12,
        },
    ];
    for key in &keys {
        stage = stage.child(button(k, key, w, h, gutter));
    }
    stage = stage.child(body(k, w, h, screen).absolute(gutter, 0.0));
    for key in keys.iter().filter(|key| key.press != Press::Idle) {
        stage = stage.child(ripple(key, w, h, gutter));
        if gutter > 90.0 {
            stage = stage.child(callout(k, key, w, h, gutter));
        }
    }
    stage
}

fn alt(screen: Screen) -> &'static str {
    match screen {
        Screen::Ios => "iPhone showing its lock screen",
        Screen::About(_) => "iPhone showing its model number in Settings",
        Screen::Off => "iPhone with a black screen",
        Screen::Recovery => "iPhone showing the Recovery screen",
        Screen::M1n1 => "iPhone stopped in m1n1",
        Screen::Dfu => "iPhone in DFU mode, screen black",
        Screen::Absent => "iPhone, not connected",
        Screen::Busy => "iPhone, being written to",
        Screen::Lineage => "iPhone running LineageOS",
        Screen::Evolution => "iPhone running Evolution X",
    }
}

fn button(k: &Kit, key: &Key, w: f32, h: f32, gutter: f32) -> El {
    let on = key.press != Press::Idle;
    let accent = Tone::Accent.color();
    let thick = (h * 0.018).max(4.0);
    // Half of it hides behind the frame; a held button sits further in.
    let travel = if key.press == Press::Hold { 1.5 } else { 0.0 };
    let (x, inward, click) = match key.side {
        Side::Left => (gutter - thick * 0.6, travel, CLICK_LEFT),
        Side::Right => (gutter + w - thick * 0.4, -travel, CLICK_RIGHT),
    };
    let mut e = el()
        .key(key.name)
        .absolute(x, h * key.top)
        .size(thick, h * key.height)
        .radius(thick * 0.35)
        .offset(inward, 0.0)
        .motion(Spring::new(0.3, 0.1));
    e = if on {
        e.fill(accent)
    } else {
        e.fill(k.c.border_strong)
    };
    if key.press == Press::Click {
        e.sequence(Sequence::new(click).repeating())
    } else {
        e
    }
}

/// Where a button's outer edge meets the air.
fn edge_of(key: &Key, w: f32, h: f32, gutter: f32) -> (f32, f32) {
    let y = h * (key.top + key.height / 2.0);
    match key.side {
        Side::Left => (gutter - 4.0, y),
        Side::Right => (gutter + w + 4.0, y),
    }
}

fn ripple(key: &Key, w: f32, h: f32, gutter: f32) -> El {
    const D: f32 = 52.0;
    let (x, y) = edge_of(key, w, h, gutter);
    el().key(format!("ripple-{}", key.name))
        .absolute(x - D / 2.0, y - D / 2.0)
        .size(D, D)
        .radius(D / 2.0)
        .border(2.0, Tone::Accent.color())
        .inert()
        .sequence(Sequence::new(RIPPLE).repeating())
}

fn callout(k: &Kit, key: &Key, w: f32, h: f32, gutter: f32) -> El {
    let (x, y) = edge_of(key, w, h, gutter);
    let verb = match key.press {
        Press::Hold => "Hold",
        _ => "Click",
    };
    let pill = col()
        .key("pill")
        .px(11.0)
        .py(6.0)
        .radius(10.0)
        .fill(k.c.bg_accent)
        .child(
            text(verb)
                .font(style::SMALL)
                .color(Color::WHITE.alpha(0.85)),
        )
        .child(
            text(key.callout)
                .font(style::SMALL_STRONG)
                .color(Color::WHITE),
        );
    let (glyph, nudge) = match key.side {
        Side::Left => (&icons::ARROW_RIGHT, NUDGE_RIGHT),
        Side::Right => (&icons::ARROW_LEFT, NUDGE_LEFT),
    };
    let arrow = icon(glyph, 16.0).color(Tone::Accent.color());
    let line = row()
        .key(format!("callout-{}", key.name))
        .gap(4.0)
        .center_y();
    let line = match key.side {
        Side::Left => line
            .pin(
                None,
                Some(y - 24.0),
                Some(gutter + w + (gutter - x) + 8.0),
                None,
            )
            .child(pill)
            .child(arrow),
        Side::Right => line
            .pin(Some(x + 8.0), Some(y - 24.0), None, None)
            .child(arrow)
            .child(pill),
    };
    line.h(48.0)
        .transition(Transition::scale(0.92).combined(Transition::opacity()))
        .sequence(Sequence::new(nudge).repeating())
}

fn body(k: &Kit, w: f32, h: f32, screen: Screen) -> El {
    let absent = screen == Screen::Absent;
    let r = w * 0.165;
    let rim = (w * 0.022).max(2.0);
    let bezel = (w * 0.03).max(3.0);
    let inset = rim + bezel;
    let glass = el()
        .key("glass")
        .absolute(inset, inset)
        .size(w - inset * 2.0, h - inset * 2.0)
        .radius(r - inset)
        .clip_rounded(r - inset)
        .fill(Color::BLACK)
        .child(display(k, w - inset * 2.0, h - inset * 2.0, screen));

    let notch_w = w * 0.5;
    let notch_h = h * 0.034;
    let notch = el()
        .key("notch")
        .absolute((w - notch_w) / 2.0, inset - 1.0)
        .size(notch_w, notch_h)
        .corners([0.0, 0.0, notch_h * 0.6, notch_h * 0.6])
        .fill(Color::BLACK)
        .center()
        .child(
            el().size(notch_w * 0.3, (h * 0.006).max(1.5))
                .radius(2.0)
                .fill(k.c.layer_03),
        );

    el().key("body")
        .size(w, h)
        .radius(r)
        .fill(k.c.border_strong)
        .opacity(if absent { 0.45 } else { 1.0 })
        .motion(Spring::SMOOTH)
        .child(
            el().key("bezel")
                .absolute(rim, rim)
                .size(w - rim * 2.0, h - rim * 2.0)
                .radius(r - rim)
                .fill(Color::BLACK),
        )
        .child(glass)
        .child(notch)
}

fn display(k: &Kit, w: f32, h: f32, screen: Screen) -> El {
    let fade = Transition::opacity();
    let e = el().absolute(0.0, 0.0).size(w, h).transition(fade);
    match screen {
        Screen::Ios => lock_screen(e, w, h).key("ios"),
        Screen::About(model) => about(k, e.key("about"), w, h, model),
        Screen::Off => e.key("off"),
        Screen::Dfu => {
            let good = Tone::Good.color();
            let d = w * 0.42;
            e.key("dfu").center().child(
                el().key("check")
                    .size(d, d)
                    .radius(d / 2.0)
                    .center()
                    .fill(good.alpha(0.14))
                    .border(2.0, good)
                    .transition(Transition::scale(0.9).combined(Transition::opacity()))
                    .child(icon(&icons::CHECK, d * 0.6).color(good)),
            )
        }
        Screen::Absent => e.key("absent"),
        Screen::Recovery => e.key("recovery").child(
            col()
                .absolute(0.0, 0.0)
                .size(w, h)
                .center()
                .gap(h * 0.03)
                .child(icon(&icons::MONITOR, w * 0.36).color(Color::WHITE.alpha(0.9)))
                .child(el().size(2.0, h * 0.11).fill(Color::WHITE.alpha(0.6)))
                .child(
                    el().size(w * 0.06, h * 0.045)
                        .radius(2.0)
                        .border(1.5, Color::WHITE.alpha(0.9)),
                ),
        ),
        Screen::M1n1 => e.key("m1n1").child(
            col()
                .absolute(0.0, 0.0)
                .size(w, h)
                .center()
                .gap(6.0)
                .child(
                    text("m1n1")
                        .font(TextStyle::new(w * 0.13, 600.0).mono())
                        .color(Color::WHITE),
                )
                .child(
                    text("waiting for proxy")
                        .font(TextStyle::new((w * 0.058).max(7.0), 430.0).mono())
                        .color(Color::WHITE.alpha(0.55)),
                ),
        ),
        Screen::Busy => e.key("busy").center().child(
            rune_kit::Spinner::new()
                .size(w * 0.24)
                .color(Tone::Accent.color())
                .build(k),
        ),
        Screen::Lineage => home_screen(e.key("lineage"), w, h, Color::srgb(0x14585B)),
        Screen::Evolution => home_screen(e.key("evolution"), w, h, Color::srgb(0x34407E)),
    }
}

fn home_bar(w: f32, h: f32) -> El {
    el().key("home-bar")
        .absolute(w * 0.32, h * 0.972)
        .size(w * 0.36, (h * 0.007).max(1.5))
        .radius(2.0)
        .fill(Color::WHITE.alpha(0.85))
}

fn lock_screen(e: El, w: f32, h: f32) -> El {
    e.fill(Color::srgb(0x2B3A4F))
        .child(
            col()
                .absolute(0.0, h * 0.13)
                .w(w)
                .items_center()
                .child(
                    text("9:41")
                        .font(TextStyle::new(w * 0.27, 300.0).lh(w * 0.31))
                        .color(Color::WHITE),
                )
                .child(
                    text("Tuesday 12 September")
                        .font(TextStyle::new((w * 0.066).max(6.0), 480.0))
                        .color(Color::WHITE.alpha(0.9)),
                ),
        )
        .child(home_bar(w, h))
}

/// Settings, General, About, with the row that matters lit up.
fn about(k: &Kit, e: El, w: f32, h: f32, model: &'static str) -> El {
    // d22 has two; either will do as an example.
    let model = model.split(' ').next().unwrap_or(model);
    let size = (w * 0.062).max(7.0);
    let plain = TextStyle::new(size, 430.0);
    let strong = TextStyle::new(size, 650.0);
    let rows = [
        ("Name", "iPhone", false),
        ("Model Name", "iPhone X", false),
        ("Model Number", model, true),
    ];
    let list = col()
        .absolute(w * 0.05, h * 0.2)
        .w(w * 0.9)
        .radius(w * 0.05)
        .clip_rounded(w * 0.05)
        .fill(k.c.layer_02)
        .children(rows.into_iter().map(|(name, value, lit)| {
            let (font, ink) = if lit {
                (strong, Color::WHITE)
            } else {
                (plain, k.c.text_muted)
            };
            let line = row()
                .w_full()
                .h(h * 0.075)
                .px(w * 0.045)
                .center_y()
                .child(text(name).font(font).color(Color::WHITE).grow(1.0))
                .child(text(value).font(font).color(ink));
            if lit { line.fill(k.c.bg_accent) } else { line }
        }));
    e.child(
        row().absolute(0.0, h * 0.105).w(w).justify_center().child(
            text("About")
                .font(TextStyle::new(w * 0.075, 650.0))
                .color(Color::WHITE),
        ),
    )
    .child(list)
    .child(home_bar(w, h))
}

/// A launcher: a clock widget, a grid of app icons, and a dock.
fn home_screen(e: El, w: f32, h: f32, paper: Color) -> El {
    let cell = w * 0.155;
    let gap = (w * 0.86 - cell * 4.0) / 3.0;
    let tile = || {
        el().size(cell, cell)
            .radius(cell * 0.5)
            .fill(Color::WHITE.alpha(0.3))
    };
    let line = |_| row().gap(gap).children((0..4).map(|_| tile()));
    e.fill(paper)
        .child(
            col().absolute(w * 0.07, h * 0.11).child(
                text("10:30")
                    .font(TextStyle::new(w * 0.2, 340.0).lh(w * 0.24))
                    .color(Color::WHITE),
            ),
        )
        .child(
            col()
                .absolute(w * 0.07, h * 0.5)
                .gap(gap)
                .children((0..2).map(line)),
        )
        .child(
            row()
                .absolute(w * 0.035, h * 0.83)
                .size(w * 0.93, cell * 1.45)
                .radius(cell * 0.6)
                .fill(Color::WHITE.alpha(0.16))
                .center()
                .gap(gap)
                .children((0..4).map(|_| tile())),
        )
        .child(home_bar(w, h))
}

/// A Lightning plug under the port: reaching for it, or plugged in.
fn usb_cable(k: &Kit, stage_w: f32, h: f32, screen: Screen) -> El {
    let absent = screen == Screen::Absent;
    let tint = if absent {
        Tone::Accent.color()
    } else {
        k.c.icon_muted
    };
    let plug = col()
        .key("cable")
        .absolute(stage_w / 2.0 - 9.0, h - 3.0)
        .w(18.0)
        .items_center()
        .child(el().size(9.0, 9.0).radius(1.5).fill(k.c.icon_faint))
        .child(
            el().size(18.0, 18.0)
                .radius(4.0)
                .fill(tint)
                .motion(Spring::SMOOTH),
        )
        .child(el().size(5.0, 22.0).fill(tint.mix(k.c.bg_deep, 0.35)));
    if absent {
        plug.sequence(Sequence::new(PLUG_IN).repeating())
    } else {
        plug
    }
}
