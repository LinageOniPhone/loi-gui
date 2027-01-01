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
