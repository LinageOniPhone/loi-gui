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
use rune::{Cx, El, Tx, col, row, text};
use rune_kit::{Kit, SegmentedControl, Switch};

use crate::state::{AppState, Board, BuildSource, Mode, RootChoice, WizardStep};
use crate::style::{self, kit};
use crate::{build_tab, download_tab, dfu, install_tab};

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
        }
    });

    let header = text(format!(
        "Step {} of {}: {}",
        step.index() + 1,
        WizardStep::ALL.len(),
        step.title()
    ))
    .font(k.ty.ui_medium)
    .color(k.c.text_base)
    .key("wizard-title");

    col()
        .gap(16.0)
        .key("beginner-root")
        .child(header)
        .child(style::panel(k, wizard_step_content(s, k, step)).key("wizard-step"))
        .child(row().gap(8.0).key("wizard-nav").child(back).child(next))
}

fn section(k: &Kit, title: &str, key: &'static str, content: El) -> El {
    style::panel(
        k,
        col()
            .gap(8.0)
            .child(text(title).font(k.ty.small_medium).color(k.c.text_muted))
            .child(content),
    )
    .key(key)
}

fn advanced_view(s: &AppState, k: &Kit) -> El {
    col()
        .gap(12.0)
        .key("advanced-root")
        .child(
            text("Advanced")
                .font(k.ty.ui_medium)
                .color(k.c.text_base)
                .key("adv-title"),
        )
        .child(section(k, "Board", "adv-board", board_picker(s, k)))
        .child(section(k, "ROM", "adv-rom", rom_picker(s, k)))
        .child(section(k, "Root", "adv-root", root_picker(s, k)))
        .child(section(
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
        ))
        .child(section(k, "Flash", "adv-flash", install_tab::flash_screen(s)))
        .child(section(k, "Boot", "adv-boot", install_tab::boot_screen(s)))
}

pub fn view(s: &AppState, _: &mut Cx<AppState>) -> El {
    let k = kit();
    let header = row()
        .gap(12.0)
        .padding(12.0)
        .key("header")
        .fill(k.c.layer_02)
        .child(
            text("LinageOniPhone")
                .font(k.ty.ui_medium)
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
    col()
        .w_full()
        .h_full()
        .gap(16.0)
        .fill(k.c.bg_deep)
        .child(header)
        .child(col().padding(16.0).gap(16.0).child(body))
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
        let mut rt = Runtime::new(AppState::default(), view, (480.0, 320.0), env);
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
        let mut rt = Runtime::new(AppState::default(), view, (480.0, 320.0), env);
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
        let mut rt = Runtime::new(AppState::default(), view, (480.0, 320.0), env);
        rt.frame(0.0);
        assert_eq!(rt.state.board, Board::D221);

        let (x, y) = rt.find("choice-1-iPhone X (d22)").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.board, Board::D22);
    }
}
