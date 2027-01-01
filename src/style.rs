//! Shared `rune-kit` styling, per `.claude/skills/rune-ui-style/SKILL.md`
//! (grounded in how `anomalyco/opencode`'s own Rune UI styles itself): a
//! semantic `Kit` token set and real components (`Button`, `Card`, `Badge`,
//! `Callout`, `ListRow`, `SegmentedControl`, `Switch`) instead of bare
//! `rune_core::tok` plus hand-rolled chips. Every tab reaches for `kit()` and
//! `panel()` rather than re-deriving fill/radius/border per call site.

use rune::{El, Spring, TextStyle, col, el, icon, text};
use rune_kit::Kit;

/// A page-level heading (the app title, "Advanced", a wizard step header):
/// `rune-kit`'s own `Kit.ty` tops out at `ui_medium` (13/20, see
/// `rune-kit-core`'s `Type` doc comments) -- there's no headline size in the
/// shared token set, so this mirrors `opencode`'s own hand-picked `H1`
/// (`opencode-ui/src/style.rs:19-33`, 17pt/600 weight/24 line height) to get
/// real size+weight contrast against body/control text, not just a bigger
/// version of the same style.
pub const TITLE: TextStyle = TextStyle::new(17.0, 600.0).lh(24.0);

/// This app's one `Kit` instance: OpenCode's *actual* shipped rune-kit theme
/// (`rune-theme-opencode`), not `Kit::neutral`. `neutral` is a grayscale
/// placeholder with no accent color and identical `bg_deep`/`layer_01` fills
/// (confirmed in `rune-kit-core`'s own source) -- using it is why this app
/// looked flat despite already using real `rune-kit` components. This is the
/// same theme crate `oneios-gui` (a sibling Rune app on this machine) uses to
/// get its opencode-accurate look.
pub fn kit() -> Kit {
    rune_theme_opencode::kit(true).clone()
}

/// The generic section container every screen wraps its content in --
/// `opencode`'s own `Section` shape (a flat `layer_01` fill, a thin outer
/// ring, no drop shadow): plain inline content gets a quiet border, not a
/// floating card. Stacking several of these with `k.elevation.raised`'s
/// shadow on *every one* is what made earlier screenshots look like a pile
/// of separate floating chips instead of one coherent page -- reserve real
/// elevation (`raised`/`floating`) for [`overlay`], which actually sits
/// above the page (a confirm dialog), not for ordinary page content.
pub fn panel(k: &Kit, content: El) -> El {
    col()
        .gap(12.0)
        .padding(16.0)
        .h_full()
        .min_h(0.0)
        .child(content)
        .radius(k.radius.lg)
        .fill(k.c.layer_01)
        .border(1.0, k.c.border_muted)
}

/// A panel that should read as raised above the page -- an actual overlay
/// (a confirm modal), not routine section content. See [`panel`].
pub fn overlay(k: &Kit, content: El) -> El {
    let body = col().gap(12.0).padding(16.0).child(content);
    k.elevate(
        body.radius(k.radius.lg).fill(k.c.layer_02),
        &k.elevation.floating,
    )
}

/// A macOS-style source-list sidebar: its own full-height tonal surface
/// (`bg_base` -- one step lighter than the `bg_deep` window, one step
/// darker than a `layer_01` content panel), not a bare column of buttons
/// floating on the same background as the page. Per Apple HIG's sidebar
/// guidance (a sidebar runs the full window height and is visually its own
/// material) and the shared depth principle across Material 3, HIG and
/// Linear's own redesign writeup: in a dark theme, depth comes from a
/// ladder of *tonal* surfaces, not from stacking drop shadows (dark
/// materials wash shadows out).
pub fn sidebar(k: &Kit, content: El) -> El {
    col()
        .gap(2.0)
        .padding(12.0)
        .h_full()
        .child(content)
        .radius(k.radius.lg)
        .fill(k.c.bg_base)
        .border(1.0, k.c.border_muted)
}

/// Where one step of a multi-step flow (the Beginner stepper bar, the DFU walkthrough's
/// numbered list) sits relative to the user's current position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepState {
    Upcoming,
    Active,
    Done,
}

/// A small numbered circle that fills solid and shows a checkmark once [`StepState::Done`] --
/// the Material "stepper" convention (each step gets its own indicator, filled in as you
/// progress), built from this app's own tokens rather than a borrowed widget. `.motion` lets the
/// fill/border animate (not just snap) as a step's state changes underneath an unchanged key.
pub fn step_badge(k: &Kit, n: usize, state: StepState) -> El {
    let filled = state != StepState::Upcoming;
    let circle = el()
        .key("badge")
        .size(22.0, 22.0)
        .radius(11.0)
        .center()
        .fill(if filled { k.c.bg_accent } else { k.c.layer_02 })
        .border(1.0, if state == StepState::Active { k.c.bg_accent } else { k.c.border_muted })
        .motion(Spring::SNAPPY);
    if state == StepState::Done {
        circle.child(icon(k.glyph.check_small, 12.0).color(k.c.text_inverse))
    } else {
        circle.child(text(n.to_string()).font(k.ty.small_medium).color(if filled { k.c.text_inverse } else { k.c.text_muted }))
    }
}
