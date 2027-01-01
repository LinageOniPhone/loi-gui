//! App shell and routing. Beginner mode is a linear wizard over
//! `state::WizardStep`; Advanced mode is a single dashboard. Both read and
//! mutate the same `AppState` -- the split is presentation only. The four
//! screen modules (`dfu`, `build_tab`, `download_tab`, `install_tab`) each
//! own their own file; this file only routes to them and owns the simple
//! Board/ROM/Root/Source choice controls. Styled with `rune-kit` per
//! `.claude/skills/rune-ui-style/SKILL.md` -- `style::kit()`/`style::panel()`
//! plus real `rune_kit` components (`SegmentedControl`, `Switch`), not bare
//! `rune_core::tok` and hand-rolled chips.

use loi_cli::lineage::Rom;
use loi_cli::progress::DeviceMode;
use rune::{Cx, El, Spring, Transition, Tx, col, el, row, text};
use rune_kit::{BadgeVariant, Button, ButtonVariant, Card, Kit, SegmentedControl, Switch};

use crate::state::{AppState, Board, BuildSource, Mode, RootChoice, WizardStep};
use crate::style::{self, StepState, kit};
use crate::{build_tab, download_tab, dfu, dfu_walkthrough, install_tab};

/// Fade+slide transition applied to whichever step/section content is currently mounted, so
/// swapping the Beginner wizard step or the Advanced rail's selected section reads as a real
/// transition rather than a hard cut.
fn content_transition(e: El) -> El {
    e.transition(Transition::offset(0.0, 8.0).combined(Transition::opacity()))
}

/// Opens the DFU walkthrough the moment Flash is reached, unless the phone is already sitting in
/// DFU mode -- the user's "walkthrough... each time" ask. Reopenable any time afterwards from
/// [`device_status_card`]'s own button, so this never has to be the only way in.
fn maybe_open_dfu_walkthrough(s: &mut AppState, entered: WizardStep) {
    if entered == WizardStep::Flash && s.device != Some(DeviceMode::Dfu) {
        s.dfu_walkthrough_open = true;
    }
}

/// A persistent device-status card: real-time DFU state plus a button back into the walkthrough,
/// shown beside the step content in both modes so the window's right-hand space is live
/// information, not dead padding, and so "am I in DFU mode yet" never requires leaving the
/// current screen.
fn device_status_card(s: &AppState, k: &Kit) -> El {
    let (variant, label, detail) = dfu::describe(s.device);
    let accent = match variant {
        BadgeVariant::Success => k.c.success.icon,
        BadgeVariant::Warning => k.c.warning.icon,
        BadgeVariant::Accent => k.c.bg_accent,
        BadgeVariant::Danger => k.c.danger.icon,
        BadgeVariant::Neutral | BadgeVariant::Subtle => k.c.icon_muted,
    };
    let card = Card::new()
        .accent(accent)
        .title(label, None)
        .description(detail)
        .action(
            Button::new("DFU walkthrough")
                .variant(ButtonVariant::Neutral)
                .on_press(|s: &mut AppState| s.dfu_walkthrough_open = true)
                .build(k)
                .key("dfu-walkthrough-open"),
        )
        .build(k)
        .key("device-card");
    // `Card::build` only hugs its own content's height; wrapping it in a fixed-width, full-height
    // panel is what makes the right-hand rail read as a real, persistent pane (filling the
    // window's height the way the rail/content panel beside it do) instead of a short label
    // floating above empty page.
    col()
        .key("device-card-col")
        .w(300.0)
        .h_full()
        .min_h(0.0)
        .padding(16.0)
        .radius(k.radius.lg)
        .fill(k.c.layer_01)
        .border(1.0, k.c.border_muted)
        .child(card)
}

/// A horizontal numbered stepper spanning the Beginner wizard's full width (Material's
/// "stepper" convention -- a filled indicator per step -- applied with this app's own
/// [`style::step_badge`] rather than a borrowed widget), replacing the old plain
/// "Step N of M" text with something that shows the whole journey at a glance.
fn stepper_bar(k: &Kit, current: WizardStep) -> El {
    let steps = WizardStep::ALL;
    let mut circles = row().key("stepper-circles").w_full().center_y().gap(0.0);
    let mut labels = row().key("stepper-labels").w_full().gap(0.0);
    for (i, step) in steps.into_iter().enumerate() {
        let state = if i < current.index() {
            StepState::Done
        } else if step == current {
            StepState::Active
        } else {
            StepState::Upcoming
        };
        circles = circles.child(style::step_badge(k, i + 1, state).key(format!("stepper-circle-{i}")));
        if i + 1 < steps.len() {
            let line_done = i < current.index();
            circles = circles.child(
                el()
                    .key(format!("stepper-line-{i}"))
                    .grow(1.0)
                    .h(2.0)
                    .radius(1.0)
                    .fill(if line_done { k.c.bg_accent } else { k.c.border_muted })
                    .motion(Spring::SNAPPY),
            );
        }
        labels = labels.child(
            col().key(format!("stepper-label-{i}")).grow(1.0).center().child(
                text(step.rail_label())
                    .font(k.ty.small_medium)
                    .color(if step == current { k.c.text_base } else { k.c.text_muted }),
            ),
        );
    }
    col().key("stepper").w_full().gap(6.0).child(circles).child(labels)
}

/// A segmented "pick one of N" control, keyed the same way every picker in
/// this app needs it (`choice-{i}-{label}`, stable across a `rune-kit`
/// version bump) so existing `rt.find("choice-...")` tests keep working.
fn segmented<F>(k: &Kit, key: &str, labels: &[&'static str], selected: usize, on_pick: F) -> El
where
    F: Fn(&mut AppState, usize, &mut Tx) + Clone + 'static,
{
    let mut sc = SegmentedControl::new(labels, Some(selected))
        .key(key)
        .fit()
        .on_pick(on_pick);
    for (i, label) in labels.iter().enumerate() {
        sc = sc.segment_key(i, format!("choice-{i}-{label}"));
    }
    sc.build(k)
}

fn board_picker(s: &AppState, k: &Kit) -> El {
    let labels = ["iPhone X (d221)", "iPhone X (d22)"];
    let selected = if s.board == Board::D221 { 0 } else { 1 };
    col()
        .gap(4.0)
        .child(text(s.board.label()).font(k.ty.ui_medium).color(k.c.text_base))
        .child(segmented(
            k,
            "board-picker",
            &labels,
            selected,
            |s: &mut AppState, i, _tx| {
                s.board = if i == 0 { Board::D221 } else { Board::D22 };
            },
        ))
}

fn rom_picker(s: &AppState, k: &Kit) -> El {
    let labels = ["LineageOS", "Evolution X"];
    let selected = if s.rom == Rom::Lineage { 0 } else { 1 };
    segmented(k, "rom-picker", &labels, selected, |s: &mut AppState, i, _tx| {
        s.rom = if i == 0 { Rom::Lineage } else { Rom::Evolutionx };
    })
}

fn root_picker(s: &AppState, k: &Kit) -> El {
    let labels = ["None", "KernelSU (experimental)", "Magisk"];
    let selected = match s.root {
        RootChoice::None => 0,
        RootChoice::Kernelsu => 1,
        RootChoice::Magisk => 2,
    };
    segmented(k, "root-picker", &labels, selected, |s: &mut AppState, i, _tx| {
        s.root = match i {
            1 => RootChoice::Kernelsu,
            2 => RootChoice::Magisk,
            _ => RootChoice::None,
        };
    })
}

fn source_picker(s: &AppState, k: &Kit) -> El {
    let labels = ["Build from source", "Download prebuilt"];
    let selected = if s.source == BuildSource::Build { 0 } else { 1 };
    segmented(k, "source-picker", &labels, selected, |s: &mut AppState, i, _tx| {
        s.source = if i == 0 {
            BuildSource::Build
        } else {
            BuildSource::Download
        };
    })
}

fn mode_toggle(s: &AppState, k: &Kit) -> El {
    let advanced = s.mode == Mode::Advanced;
    Switch::new(advanced)
        .key("mode-toggle")
        .label("Beginner or Advanced mode")
        .on_toggle(|s: &mut AppState| {
            s.mode = if s.mode == Mode::Advanced {
                Mode::Beginner
            } else {
                Mode::Advanced
            };
        })
        .build(k)
}

/// The content for one wizard step (Beginner mode) -- the same content
/// the Advanced dashboard shows for that concern, just one at a time.
fn wizard_step_content(s: &AppState, k: &Kit, step: WizardStep) -> El {
    match step {
        WizardStep::Board => board_picker(s, k),
        WizardStep::Rom => rom_picker(s, k),
        WizardStep::Root => root_picker(s, k),
        WizardStep::Source => col()
            .gap(8.0)
            .child(source_picker(s, k))
            .child(if s.source == BuildSource::Build {
                build_tab::screen(s)
            } else {
                download_tab::screen(s)
            }),
        WizardStep::Flash => install_tab::flash_screen(s),
        WizardStep::Boot => install_tab::boot_screen(s),
    }
}

fn nav_button(key: &'static str, label: &'static str, enabled: bool, k: &Kit, on_press: fn(&mut AppState)) -> El {
    let variant = if enabled {
        rune_kit::ButtonVariant::Neutral
    } else {
        rune_kit::ButtonVariant::Ghost
    };
    rune_kit::Button::new(label)
        .variant(variant)
        .disabled(!enabled)
        .on_press(on_press)
        .build(k)
        .key(key)
}

fn beginner_view(s: &AppState, k: &Kit) -> El {
    let step = s.wizard_step;
    let back = nav_button("wizard-back", "Back", step.prev().is_some(), k, |s| {
        if let Some(prev) = s.wizard_step.prev() {
            s.wizard_step = prev;
        }
    });
    let next = nav_button("wizard-next", "Next", step.next().is_some(), k, |s| {
        if let Some(next) = s.wizard_step.next() {
            s.wizard_step = next;
            maybe_open_dfu_walkthrough(s, next);
        }
    });

    let header = text(step.title()).font(style::TITLE).color(k.c.text_base).key("wizard-title");

    let step_panel = content_transition(style::panel(k, wizard_step_content(s, k, step)))
        .key(format!("wizard-step-{}", step.index()));

    col()
        .gap(16.0)
        .h_full()
        .key("beginner-root")
        .child(stepper_bar(k, step))
        .child(header)
        .child(
            row()
                .key("wizard-body")
                .gap(20.0)
                .grow(1.0)
                .shrink()
                .min_h(0.0)
                .items_stretch()
                .child(col().key("wizard-step-col").grow(1.0).min_h(0.0).child(step_panel))
                .child(device_status_card(s, k)),
        )
        .child(row().gap(8.0).key("wizard-nav").child(back).child(next))
}

/// `opencode`'s actual `Section` shape: the heading sits *outside* the panel
/// as a quiet muted label, not inside it -- the card holds only the
/// interactive content, so a page of several sections reads as one
/// typography-led list, not a stack of separately-titled boxes.
fn section(k: &Kit, title: &str, key: &'static str, content: El) -> El {
    col()
        .gap(6.0)
        .h_full()
        .min_h(0.0)
        .key(key)
        .child(text(title).font(k.ty.small_medium).color(k.c.text_muted))
        .child(style::panel(k, content).grow(1.0).min_h(0.0))
}

/// One clickable rail entry: the short `rail_label`, bold and accent-colored
/// when it's the active section, muted otherwise -- no separate
/// selected/unselected variant struct needed, just two token choices. Row
/// sizing follows Apple HIG's macOS sidebar convention (a "medium" source-
/// list row is 28pt tall) and its rounded selected-item highlight.
fn rail_item(k: &Kit, step: WizardStep, active: WizardStep) -> El {
    let is_active = step == active;
    let label = rune_kit::ListRow::new(step.rail_label())
        .on_press(move |s: &mut AppState| {
            s.advanced_step = step;
            maybe_open_dfu_walkthrough(s, step);
        })
        .build(k)
        .key(format!("adv-rail-{}", step.rail_label()));
    if is_active {
        label.fill(k.c.layer_02).radius(k.radius.md)
    } else {
        label
    }
}

/// Advanced mode: a persistent left rail (one entry per `WizardStep`, per
/// NN/g's "step list" wizard guidance) plus a single section panel for
/// whichever one is selected -- not all six stacked on one scrolling page.
/// Unlike Beginner's wizard this rail is non-linear: every entry is always
/// clickable, since an advanced user jumping straight to Flash or back to
/// Root is exactly the "arbitrary step order" case NN/g says a strict wizard
/// shouldn't force.
fn advanced_view(s: &AppState, k: &Kit) -> El {
    let step = s.advanced_step;
    let rail = style::sidebar(
        k,
        col()
            .gap(2.0)
            .key("adv-rail")
            .child(
                text("Advanced")
                    .font(style::TITLE)
                    .color(k.c.text_base)
                    .key("adv-title"),
            )
            .child(rail_item(k, WizardStep::Board, step))
            .child(rail_item(k, WizardStep::Rom, step))
            .child(rail_item(k, WizardStep::Root, step))
            .child(rail_item(k, WizardStep::Source, step))
            .child(rail_item(k, WizardStep::Flash, step))
            .child(rail_item(k, WizardStep::Boot, step)),
    );

    let content = match step {
        WizardStep::Board => section(k, "Board", "adv-board", board_picker(s, k)),
        WizardStep::Rom => section(k, "ROM", "adv-rom", rom_picker(s, k)),
        WizardStep::Root => section(k, "Root", "adv-root", root_picker(s, k)),
        WizardStep::Source => section(
            k,
            "Source",
            "adv-source-screen",
            col()
                .gap(8.0)
                .child(source_picker(s, k))
                .child(if s.source == BuildSource::Build {
                    build_tab::screen(s)
                } else {
                    download_tab::screen(s)
                }),
        ),
        WizardStep::Flash => section(k, "Flash", "adv-flash", install_tab::flash_screen(s)),
        WizardStep::Boot => section(k, "Boot", "adv-boot", install_tab::boot_screen(s)),
    };
    let content = content_transition(content).key(format!("adv-content-{}", step.index()));

    row()
        .gap(20.0)
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .items_stretch()
        .key("advanced-root")
        .child(rail)
        .child(col().key("adv-content-col").grow(1.0).min_h(0.0).child(content))
        .child(device_status_card(s, k))
}

pub fn view(s: &AppState, _: &mut Cx<AppState>) -> El {
    let k = kit();
    // A breadcrumb-style bar, one tonal step above the `bg_deep` window
    // (per HIG: "a material separates foreground from background" -- in a
    // dark theme that's a lighter tone, not a shadow, which dark materials
    // wash out) rather than either a loud filled block or being perfectly
    // flush with the page.
    let header = row()
        .gap(12.0)
        .padding(14.0)
        .key("header")
        .fill(k.c.bg_base)
        .border(1.0, k.c.border_muted)
        .child(
            text("LinageOniPhone")
                .font(style::TITLE)
                .color(k.c.text_base)
                .key("app-title"),
        )
        // `dfu::panel` and `mode_toggle` already key their own root element
        // ("dfu-panel" / "mode-toggle"); don't re-key here, or the
        // `rt.find("mode-toggle")` lookup the tests use would break.
        .child(dfu::panel(s, &k))
        .child(mode_toggle(s, &k));
    let body = match s.mode {
        Mode::Beginner => beginner_view(s, &k),
        Mode::Advanced => advanced_view(s, &k),
    }
    .key("body");
    let root = col()
        .w_full()
        .h_full()
        .fill(k.c.bg_deep)
        .child(header)
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .padding(20.0)
                .gap(20.0)
                .child(body),
        );

    // The DFU walkthrough is a real modal overlay (`rune_kit::Dialog`), not inline content --
    // `rune_kit::root` composes it as its own top-level layer above everything else, per
    // `examples/kit-gallery`'s own `stories::render(&s, k, &mut layer)` / `rune_kit::root(frame,
    // overlays)` pattern, rather than conditionally nesting it inside `body`.
    let mut layer = Vec::new();
    dfu_walkthrough::dialog(s, &k, &mut layer);
    rune_kit::root(root, layer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    #[test]
    fn mode_toggle_switches_between_beginner_and_advanced() {
        let env = Env {
            system_dark: true,
            scale: 2.0,
        };
        let mut rt = Runtime::new(AppState::default(), view, (1180.0, 760.0), env);
        rt.frame(0.0);
        assert_eq!(rt.state.mode, Mode::Beginner);

        let (x, y) = rt.find("mode-toggle").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.mode, Mode::Advanced);
    }

    #[test]
    fn wizard_next_and_back_walk_the_steps() {
        let env = Env {
            system_dark: true,
            scale: 2.0,
        };
        let mut rt = Runtime::new(AppState::default(), view, (1180.0, 760.0), env);
        rt.frame(0.0);
        assert_eq!(rt.state.wizard_step, WizardStep::Board);

        let (x, y) = rt.find("wizard-next").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.wizard_step, WizardStep::Rom);

        let (x, y) = rt.find("wizard-back").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.wizard_step, WizardStep::Board);
    }

    #[test]
    fn board_picker_switches_the_selected_board() {
        let env = Env {
            system_dark: true,
            scale: 2.0,
        };
        let mut rt = Runtime::new(AppState::default(), view, (1180.0, 760.0), env);
        rt.frame(0.0);
        assert_eq!(rt.state.board, Board::D221);

        let (x, y) = rt.find("choice-1-iPhone X (d22)").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.board, Board::D22);
    }
}
