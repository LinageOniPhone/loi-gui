//! The app's visual language: OpenCode's own theme, used flat.
//!
//! No gradients, glows or sheens. Depth is the theme's tonal ladder plus a
//! hairline border, and hierarchy is type, weight and space:
//!
//! - `well` is `bg_deep`, a step *below* the page (consoles, the phone stage)
//! - `page` is `bg_base`
//! - `card` is `layer_01`, a step above it
//! - `lifted` is `layer_02` and an accent border, for the selected card
//!
//! Every colour is a token of `rune_theme_opencode::kit`. Blue means "this is
//! where you are, or what to press". Green, amber and red only ever report
//! the state of the phone or a task.

use std::sync::OnceLock;

use rune::{Color, El, Icon, Spring, TextStyle, Transition, Tx, col, el, icon, row, text};
use rune_kit::Kit;
use rune_theme_opencode::icons;

use crate::state::AppState;

// The OpenCode theme's own fonts (Inter, IBM Plex Mono). `rune-kit`'s type
// scale stops at 13pt, so the larger sizes are this app's.
pub const DISPLAY: TextStyle = TextStyle::new(28.0, 620.0).lh(34.0).tracking(-0.56);
pub const HEADING: TextStyle = TextStyle::new(17.0, 600.0).lh(24.0).tracking(-0.2);
pub const LEAD: TextStyle = TextStyle::new(15.0, 420.0).lh(22.0).tracking(-0.1);
pub const BODY: TextStyle = TextStyle::new(13.0, 430.0).lh(19.0);
pub const LABEL: TextStyle = TextStyle::new(13.0, 560.0).lh(18.0);
pub const SMALL: TextStyle = TextStyle::new(12.0, 440.0).lh(16.0);
pub const SMALL_STRONG: TextStyle = TextStyle::new(12.0, 580.0).lh(16.0);
pub const NUMERAL: TextStyle = TextStyle::new(34.0, 560.0)
    .lh(38.0)
    .tracking(-1.0)
    .features("\"tnum\"");
pub const MONO: TextStyle = TextStyle::new(12.0, 430.0).mono().lh(18.0);

pub const RADIUS: f32 = 10.0;

/// OpenCode's shipped dark theme, with its own colours. The one switch lets
/// segmented controls give a long label more room than a short one.
pub fn kit() -> &'static Kit {
    static KIT: OnceLock<Kit> = OnceLock::new();
    KIT.get_or_init(|| {
        let mut k = rune_theme_opencode::kit(true).clone();
        k.segments_fit_labels = true;
        k
    })
}

/// What a piece of status is saying. Maps to exactly one colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Idle,
    Accent,
    Good,
    Warn,
    Bad,
}

impl Tone {
    pub fn color(self) -> Color {
        let c = &kit().c;
        match self {
            Tone::Idle => c.icon_faint,
            Tone::Accent => c.text_accent,
            Tone::Good => c.success.fg,
            Tone::Warn => c.warning.fg,
            Tone::Bad => c.danger.fg,
        }
    }
}

/// The window background.
pub fn page(k: &Kit) -> El {
    el().w_full().h_full().fill(k.c.bg_base)
}

/// A step below the page.
pub fn well(k: &Kit, content: El) -> El {
    content
        .radius(RADIUS)
        .fill(k.c.bg_deep)
        .border(1.0, k.c.border_muted)
}

/// A step above the page.
pub fn card(k: &Kit, content: El) -> El {
    content
        .radius(RADIUS)
        .fill(k.c.layer_01)
        .border(1.0, k.c.border_muted)
}

/// The selected card: one more step up, outlined in accent.
pub fn lifted(k: &Kit, content: El) -> El {
    content
        .radius(RADIUS)
        .fill(k.c.layer_02)
        .border(1.0, k.c.bg_accent)
}

/// A card you can press, selected or not.
pub fn option_card(k: &Kit, key: String, label: &str, selected: bool, content: El) -> El {
    let e = if selected {
        lifted(k, content)
    } else {
        card(k, content)
            .hover_border(k.c.border_strong)
            .hover(k.c.hover)
    };
    focusable(k, e)
        .key(key)
        .role("radio")
        .label(label)
        .motion(Spring::new(0.35, 0.0))
        .press_scale(0.985)
}

/// The round mark in an option card's corner: empty, or a filled check.
pub fn radio_mark(k: &Kit, selected: bool) -> El {
    let e = el()
        .key("mark")
        .size(22.0, 22.0)
        .radius(11.0)
        .center()
        .motion(Spring::BOUNCY);
    if selected {
        e.fill(k.c.bg_accent).child(
            icon(&icons::CHECK, 14.0)
                .color(Color::WHITE)
                .transition(Transition::scale(0.9).combined(Transition::opacity())),
        )
    } else {
        e.fill(k.c.bg_deep).border(1.5, k.c.border_strong)
    }
}

/// Keyboard focus, and the pointer cursor, for hand-built controls.
pub fn focusable(k: &Kit, e: El) -> El {
    e.focusable(true)
        .focus_ring(2.0, 2.0, k.c.border_focus)
        .cursor(rune::Cursor::Pointer)
}

/// The one button on a screen that moves things forward.
pub fn primary(
    k: &Kit,
    key: &'static str,
    label: &str,
    glyph: Option<&'static Icon>,
    enabled: bool,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let ink = if enabled {
        Color::WHITE
    } else {
        k.c.text_faint
    };
    let mut e = row()
        .key(key)
        .role("button")
        .label(label)
        .h(36.0)
        .px(18.0)
        .gap(8.0)
        .radius(k.radius.md)
        .center()
        .motion(Spring::new(0.3, 0.0))
        .child(
            text(label)
                .font(TextStyle::new(14.0, 590.0).lh(20.0))
                .color(ink),
        );
    if let Some(glyph) = glyph {
        e = e.child(icon(glyph, 16.0).color(ink));
    }
    if !enabled {
        return e
            .fill(k.c.layer_01)
            .border(1.0, k.c.border_muted)
            .disabled(true);
    }
    let e = e
        .fill(k.c.bg_accent)
        .hover_brightness(1.1)
        .press_scale(0.97)
        .on_press(on_press);
    focusable(k, e)
}

/// Everything that isn't [`primary`].
pub fn secondary(
    k: &Kit,
    key: &'static str,
    label: &str,
    glyph: Option<&'static Icon>,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let mut e = row()
        .key(key)
        .role("button")
        .label(label)
        .h(32.0)
        .px(12.0)
        .gap(7.0)
        .radius(k.radius.md)
        .center()
        .fill(k.c.bg_button_neutral)
        .border(1.0, k.c.border_base)
        .hover(k.c.hover)
        .press_scale(0.97)
        .on_press(on_press);
    if let Some(glyph) = glyph {
        e = e.child(icon(glyph, 14.0).color(k.c.icon_muted));
    }
    focusable(k, e.child(text(label).font(LABEL).color(k.c.text_base)))
}

const BREATHE: &[rune::Beat] = &[
    rune::Beat::new(0.0).opacity(0.55).scale(1.0),
    rune::Beat::new(0.9).opacity(0.0).scale(2.4),
    rune::Beat::new(1.8).opacity(0.0).scale(2.4),
];

/// A state dot. `live` adds a slow sonar ping: this is being watched.
pub fn dot(tone: Tone, live: bool) -> El {
    let c = tone.color();
    let mut e = el().key("dot").size(8.0, 8.0);
    if live {
        e = e.child(
            el().key("ping")
                .absolute(0.0, 0.0)
                .size(8.0, 8.0)
                .radius(4.0)
                .fill(c)
                .sequence(rune::Sequence::new(BREATHE).repeating()),
        );
    }
    e.child(
        el().key("core")
            .absolute(0.0, 0.0)
            .size(8.0, 8.0)
            .radius(4.0)
            .fill(c)
            .motion(Spring::SMOOTH),
    )
}

/// A small tinted label: "Most tested", "Experimental", "Running".
pub fn tag(label: &str, tone: Tone) -> El {
    let c = if tone == Tone::Idle {
        kit().c.text_muted
    } else {
        tone.color()
    };
    row()
        .h(20.0)
        .px(8.0)
        .radius(10.0)
        .center()
        .fill(c.alpha(0.14))
        .child(text(label).font(SMALL_STRONG).color(c))
}

/// A horizontal bar filled to `done`, gliding between updates.
pub fn progress(k: &Kit, done: f32) -> El {
    el().key("track")
        .w_full()
        .h(6.0)
        .radius(3.0)
        .fill(k.c.layer_03)
        .clip_rounded(3.0)
        .child(
            el().key("fill")
                .absolute(0.0, 0.0)
                .h_full()
                .w_frac(done.clamp(0.0, 1.0))
                .radius(4.0)
                .fill(k.c.bg_accent)
                .motion(Spring::new(0.4, 0.0)),
        )
}

/// Text that wraps to its container.
pub fn prose(s: impl Into<String>, font: TextStyle, color: Color) -> El {
    text(s.into()).font(font).color(color).wrap().w_full()
}

/// A log in a well, following its last line.
pub fn console(k: &Kit, key: &'static str, log: &[String], empty: &str) -> El {
    /// Lines kept mounted; the full text stays in state for "Copy log".
    const SHOWN: usize = 200;
    let body = if log.is_empty() {
        col()
            .key("empty")
            .grow(1.0)
            .min_h(0.0)
            .center()
            .gap(8.0)
            .child(icon(&icons::TERMINAL, 18.0).color(k.c.icon_faint))
            .child(text(empty).font(SMALL).color(k.c.text_faint))
    } else {
        let first = log.len().saturating_sub(SHOWN);
        col()
            .key("lines")
            .grow(1.0)
            .min_h(0.0)
            .px(14.0)
            .py(10.0)
            .scroll(rune::ScrollSpec::stick_bottom())
            .children(log[first..].iter().enumerate().map(|(i, line)| {
                text(line.as_str())
                    .font(MONO)
                    .color(log_color(k, line))
                    .wrap()
                    .w_full()
                    .key(format!("line-{}", first + i))
            }))
    };
    let bar = row()
        .key("bar")
        .h(34.0)
        .px(14.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_muted)
        .child(
            text("Log")
                .font(SMALL_STRONG)
                .color(k.c.text_muted)
                .grow(1.0),
        )
        .child(if log.is_empty() {
            el()
        } else {
            rune_kit::CopyButton::new(log.join("\n"))
                .label("Copy log")
                .build(k)
        });
    well(
        k,
        col()
            .key(key)
            .grow(1.0)
            .min_h(0.0)
            .w_full()
            .child(bar)
            .child(body),
    )
}

/// Failures and successes stand out in a log that is otherwise quiet.
fn log_color(k: &Kit, line: &str) -> Color {
    let l = line.to_ascii_lowercase();
    if l.contains("error") || l.contains("failed") || l.contains("missing") {
        Tone::Bad.color()
    } else if l.contains("detected!") || l.contains("handed off") || l.contains("done") {
        Tone::Good.color()
    } else {
        k.c.text_muted
    }
}

/// A segmented "one of N" `width` points wide, with stable `{key}-{i}` keys.
pub fn segmented(
    k: &Kit,
    key: &str,
    labels: &[&'static str],
    selected: usize,
    width: f32,
    on_pick: fn(&mut AppState, usize),
) -> El {
    let mut sc = rune_kit::SegmentedControl::new(labels, Some(selected))
        .key(key)
        .width(Some(width))
        .on_pick(move |s: &mut AppState, i, _: &mut Tx| on_pick(s, i));
    for i in 0..labels.len() {
        sc = sc.segment_key(i, format!("{key}-{i}"));
    }
    sc.build(k)
}
