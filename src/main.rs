//! Early scaffolding for the LinageOniPhone GUI, built on `anomalyco/rune`.
//!
//! This phase only proves the Rune toolchain, git pin, and headless
//! (`--snap`/`--tree`/`--script`) verification pipeline work on this
//! machine. The beginner/advanced mode toggle below is a placeholder -- it
//! doesn't drive any real build/install/launch logic yet (see README.md for
//! what lands in later phases).

#![forbid(unsafe_code)]

use rune::tok::{self, motion, type_};
use rune::{AppSpec, Cx, El, col, el, text};

#[derive(Default)]
struct State {
    advanced: bool,
}

fn view(s: &State, _: &mut Cx<State>) -> El {
    let t = tok::theme(true);
    let title = text("LinageOniPhone").font(type_::TITLE).color(t.text);
    let subtitle = text(if s.advanced {
        "Advanced mode (placeholder -- the full flag panel lands in a later phase)"
    } else {
        "Beginner mode (placeholder -- the guided wizard lands in a later phase)"
    })
    .color(t.text);

    let knob = el()
        .key("knob")
        .size(18.0, 18.0)
        .radius(9.0)
        .fill(t.knob)
        .absolute(if s.advanced { 18.0 } else { 2.0 }, 2.0);
    // Screen readers hear "Beginner or Advanced mode, switch, on/off": the label names it, `checked` says its state.
    let toggle = el()
        .key("mode-toggle")
        .role("switch")
        .label("Beginner or Advanced mode")
        .checked(s.advanced)
        .focusable(true)
        .size(38.0, 22.0)
        .radius(11.0)
        .fill(if s.advanced {
            tok::accent(0, true)
        } else {
            t.control_off
        })
        .motion(motion::SNAPPY)
        .on_press(|s: &mut State| s.advanced = !s.advanced)
        .child(knob);

    col()
        .w_full()
        .h_full()
        .center()
        .gap(16.0)
        .fill(t.bg)
        .child(title)
        .child(subtitle)
        .child(toggle)
}

fn main() {
    rune::run(AppSpec::<State> {
        scenes: &[("advanced", |s| s.advanced = true)],
        ..AppSpec::new("LinageOniPhone", (480.0, 320.0), State::default, view)
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    #[test]
    fn a_tap_flips_the_mode_toggle_and_the_knob_springs_across() {
        let env = Env {
            system_dark: true,
            scale: 2.0,
        };
        let mut rt = Runtime::new(State::default(), view, (480.0, 320.0), env);
        rt.frame(0.0);
        let knob_x = |rt: &Runtime<State>| rt.presented("knob").unwrap().0[0];
        let off = knob_x(&rt);

        let (x, y) = rt.find("mode-toggle").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        for _ in 0..6 {
            rt.frame(1.0 / 60.0);
        }
        assert!(rt.state.advanced);
        let mid = knob_x(&rt);
        for _ in 0..60 {
            rt.frame(1.0 / 60.0);
        }
        let on = knob_x(&rt);
        assert!(off < mid && mid < on, "the knob travels: {off} -> {mid} -> {on}");
        assert!((on - off - 16.0).abs() < 0.01, "and lands 16 points over");
    }
}
