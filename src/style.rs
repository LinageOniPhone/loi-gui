//! Shared `rune-kit` styling, per `.claude/skills/rune-ui-style/SKILL.md`
//! (grounded in how `anomalyco/opencode`'s own Rune UI styles itself): a
//! semantic `Kit` token set and real components (`Button`, `Card`, `Badge`,
//! `Callout`, `ListRow`, `SegmentedControl`, `Switch`) instead of bare
//! `rune_core::tok` plus hand-rolled chips. Every tab reaches for `kit()` and
//! `panel()` rather than re-deriving fill/radius/border per call site.

use rune::{El, col};
use rune_kit::Kit;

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
/// `opencode`'s `dialog_card` shape (`widgets.rs:207-214`): radius + semantic
/// fill + a named elevation stack, not an ad hoc one-off
/// fill/radius/border/padding call. Use for "one logical section of a
/// screen" (a wizard step's body, a dashboard section, a confirm dialog) --
/// not for a flagged single item, which is `rune_kit::Card`'s job instead.
pub fn panel(k: &Kit, content: El) -> El {
    let body = col().gap(12.0).padding(16.0).child(content);
    k.elevate(
        body.radius(k.radius.lg).fill(k.c.layer_01),
        &k.elevation.raised,
    )
}
