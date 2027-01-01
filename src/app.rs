//! App shell and routing. Beginner mode is a linear wizard over
//! `state::WizardStep`; Advanced mode is a single dashboard. Both read and
//! mutate the same `AppState` -- the split is presentation only. The four
//! screen modules (`dfu`, `build_tab`, `download_tab`, `install_tab`) each
//! own their own file; this file only routes to them and owns the simple
//! Board/ROM/Root/Source choice controls, which are plain `AppState`
//! mutations with no backend logic of their own.

use loi_cli::lineage::Rom;
use rune::tok::{self, type_, Theme};
use rune::{Cx, El, col, el, row, text};

use crate::state::{AppState, Board, BuildSource, Mode, RootChoice, WizardStep};
use crate::{build_tab, download_tab, dfu, install_tab};

/// A small "pick one of N" control: a row of togglable chips. All of this
/// app's selection widgets (board/rom/root/source) are built from this, so
/// later phases only need to add new choices here, not a new control type.
fn option_row<F>(t: &Theme, options: &[(&'static str, bool)], on_press: F) -> El
where
    F: Fn(&mut AppState, usize) + 'static + Clone,
{
    let mut r = row().gap(8.0);
    for (i, (label, selected)) in options.iter().enumerate() {
        let press = on_press.clone();
        let chip = el()
            .key(format!("choice-{i}-{label}"))
            .role("radio")
            .label(*label)
            .checked(*selected)
            .focusable(true)
            .fill(if *selected {
                tok::accent(0, true)
            } else {
                t.control_off
            })
            .radius(6.0)
            .on_press(move |s: &mut AppState| press(s, i))
            .child(text(*label).font(type_::LABEL).color(t.text));
        r = r.child(chip);
    }
    r
}

fn board_picker(s: &AppState, t: &Theme) -> El {
    let options = [
        ("iPhone X (d221)", s.board == Board::D221),
        ("iPhone X (d22)", s.board == Board::D22),
    ];
    col()
        .gap(4.0)
        .child(text(s.board.label()).font(type_::SECTION).color(t.text))
        .child(option_row(t, &options, |s: &mut AppState, i| {
            s.board = if i == 0 { Board::D221 } else { Board::D22 };
        }))
}

fn rom_picker(s: &AppState, t: &Theme) -> El {
    let options = [
        ("LineageOS", s.rom == Rom::Lineage),
        ("Evolution X", s.rom == Rom::Evolutionx),
    ];
    option_row(t, &options, |s: &mut AppState, i| {
        s.rom = if i == 0 { Rom::Lineage } else { Rom::Evolutionx };
    })
}

fn root_picker(s: &AppState, t: &Theme) -> El {
    let options = [
        ("None", s.root == RootChoice::None),
        ("KernelSU (experimental)", s.root == RootChoice::Kernelsu),
        ("Magisk", s.root == RootChoice::Magisk),
    ];
    option_row(t, &options, |s: &mut AppState, i| {
        s.root = match i {
            1 => RootChoice::Kernelsu,
            2 => RootChoice::Magisk,
            _ => RootChoice::None,
        };
    })
}

fn source_picker(s: &AppState, t: &Theme) -> El {
    let options = [
        ("Build from source", s.source == BuildSource::Build),
        ("Download prebuilt", s.source == BuildSource::Download),
    ];
    option_row(t, &options, |s: &mut AppState, i| {
        s.source = if i == 0 {
            BuildSource::Build
        } else {
            BuildSource::Download
        };
    })
}

fn mode_toggle(s: &AppState, t: &Theme) -> El {
    let advanced = s.mode == Mode::Advanced;
    let knob = el()
        .key("knob")
        .size(18.0, 18.0)
        .radius(9.0)
        .fill(t.knob)
        .absolute(if advanced { 18.0 } else { 2.0 }, 2.0);
    el()
        .key("mode-toggle")
        .role("switch")
        .label("Beginner or Advanced mode")
        .checked(advanced)
        .focusable(true)
        .size(38.0, 22.0)
        .radius(11.0)
        .fill(if advanced {
            tok::accent(0, true)
        } else {
            t.control_off
        })
        .on_press(|s: &mut AppState| {
            s.mode = if s.mode == Mode::Advanced {
                Mode::Beginner
            } else {
                Mode::Advanced
            };
        })
        .child(knob)
}

/// The content for one wizard step (Beginner mode) -- the same content
/// the Advanced dashboard shows for that concern, just one at a time.
fn wizard_step_content(s: &AppState, t: &Theme, step: WizardStep) -> El {
    match step {
        WizardStep::Board => board_picker(s, t),
        WizardStep::Rom => rom_picker(s, t),
        WizardStep::Root => root_picker(s, t),
        WizardStep::Source => col()
            .gap(8.0)
            .child(source_picker(s, t))
            .child(if s.source == BuildSource::Build {
                build_tab::screen(s)
            } else {
                download_tab::screen(s)
            }),
        WizardStep::Flash => install_tab::flash_screen(s),
        WizardStep::Boot => install_tab::boot_screen(s),
    }
}

fn beginner_view(s: &AppState, t: &Theme) -> El {
    let step = s.wizard_step;
    let back = el()
        .key("wizard-back")
        .role("button")
        .label("Back")
        .focusable(true)
        .on_press(|s: &mut AppState| {
            if let Some(prev) = s.wizard_step.prev() {
                s.wizard_step = prev;
            }
        })
        .child(text("Back").color(if step.prev().is_some() {
            t.text
        } else {
            t.text_secondary
        }));
    let next = el()
        .key("wizard-next")
        .role("button")
        .label("Next")
        .focusable(true)
        .on_press(|s: &mut AppState| {
            if let Some(next) = s.wizard_step.next() {
                s.wizard_step = next;
            }
        })
        .child(text("Next").color(if step.next().is_some() {
            t.text
        } else {
            t.text_secondary
        }));

    col()
        .gap(16.0)
        .key("beginner-root")
        .child(
            text(format!(
                "Step {} of {}: {}",
                step.index() + 1,
                WizardStep::ALL.len(),
                step.title()
            ))
            .font(type_::TITLE)
            .color(t.text)
            .key("wizard-title"),
        )
        .child(wizard_step_content(s, t, step).key("wizard-step"))
        .child(row().gap(8.0).key("wizard-nav").child(back).child(next))
}

fn advanced_view(s: &AppState, t: &Theme) -> El {
    col()
        .gap(16.0)
        .key("advanced-root")
        .child(text("Advanced").font(type_::TITLE).color(t.text).key("adv-title"))
        .child(board_picker(s, t).key("adv-board"))
        .child(text("ROM").font(type_::SECTION).color(t.text).key("adv-rom-label"))
        .child(rom_picker(s, t).key("adv-rom"))
        .child(text("Root").font(type_::SECTION).color(t.text).key("adv-root-label"))
        .child(root_picker(s, t).key("adv-root"))
        .child(text("Source").font(type_::SECTION).color(t.text).key("adv-source-label"))
        .child(source_picker(s, t).key("adv-source"))
        .child(
            if s.source == BuildSource::Build {
                build_tab::screen(s)
            } else {
                download_tab::screen(s)
            }
            .key("adv-source-screen"),
        )
        .child(install_tab::flash_screen(s).key("adv-flash"))
        .child(install_tab::boot_screen(s).key("adv-boot"))
        .child(
            text("Raw log (placeholder)")
                .font(type_::SECTION)
                .color(t.text_secondary)
                .key("adv-log"),
        )
}

pub fn view(s: &AppState, _: &mut Cx<AppState>) -> El {
    let t = tok::theme(true);
    let header = row()
        .gap(12.0)
        .key("header")
        .child(text("LinageOniPhone").font(type_::TITLE).color(t.text).key("app-title"))
        // `dfu::panel` and `mode_toggle` already key their own root element
        // ("dfu-panel" / "mode-toggle"); don't re-key here, or the
        // `rt.find("mode-toggle")` lookup the tests use would break.
        .child(dfu::panel(s))
        .child(mode_toggle(s, &t));
    let body = match s.mode {
        Mode::Beginner => beginner_view(s, &t),
        Mode::Advanced => advanced_view(s, &t),
    }
    .key("body");
    col()
        .w_full()
        .h_full()
        .gap(16.0)
        .fill(t.bg)
        .child(header)
        .child(body)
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
