//! The DFU-entry walkthrough dialog: a numbered, illustrated-in-text stepper modal over the
//! exact button sequence `dfu.rs::describe` already tells the user about in one line, broken
//! out one action per step -- the same "guided wizard" shape Raspberry Pi Imager 2.0 moved its
//! whole app to, and the same sequence ElcomSoft's and Redmondpie's own iPhone 8/X DFU guides
//! describe (screen goes black -> hold Volume Down ~5s -> release Side -> keep holding).
//! Opened automatically every time Flash is reached while the phone isn't already in DFU mode
//! (see `app.rs`'s Flash nav/rail handlers), and reopenable any time from the device card.

use rune::{El, col, row, text};
use rune_kit::{Button, ButtonVariant, Dialog, Kit};

use crate::state::AppState;
use crate::style;

/// One action in the real iPhone X DFU-entry sequence, in order. Matches `dfu.rs::describe`'s
/// `DeviceMode::Normal` guidance string word-for-word, just one step per line instead of one
/// run-on sentence.
const STEPS: [(&str, &str); 6] = [
    (
        "Connect and unlock",
        "Plug the iPhone X into USB. Make sure it's booted into iOS and unlocked.",
    ),
    ("Press Volume Up", "Quickly press and release Volume Up."),
    ("Press Volume Down", "Quickly press and release Volume Down."),
    (
        "Hold Side until black",
        "Press and hold the Side button until the screen goes completely black.",
    ),
    (
        "Add Volume Down",
        "Keep holding Side, and also hold Volume Down, for 5 seconds.",
    ),
    (
        "Release Side, keep Volume Down",
        "Let go of Side but keep holding Volume Down for 10 more seconds. If the Apple logo \
         appears, it didn't work -- start over. A black screen means you're in DFU mode.",
    ),
];

fn step_row(k: &Kit, index: usize, title: &str, detail: &str) -> El {
    row()
        .key(format!("dfu-step-{index}"))
        .gap(12.0)
        .child(style::step_badge(k, index + 1, style::StepState::Upcoming))
        .child(
            col()
                .gap(2.0)
                .grow(1.0)
                .child(text(title).font(k.ty.ui_medium).color(k.c.text_base))
                .child(text(detail).font(k.ty.small).color(k.c.text_muted).wrap().w_full()),
        )
}

/// Pushes the walkthrough dialog onto `layer` when `AppState::dfu_walkthrough_open` is set;
/// `app.rs::view` collects `layer` into `rune_kit::root`. A no-op (and cheap) when closed --
/// `Dialog::build` itself returns early on `open(false)`.
pub fn dialog(s: &AppState, k: &Kit, layer: &mut Vec<El>) {
    let (_, status_label, _) = crate::dfu::describe(s.device);
    let body = col()
        .key("dfu-steps")
        .gap(14.0)
        .children(STEPS.iter().enumerate().map(|(i, (title, detail))| step_row(k, i, title, detail)));

    let footer = row()
        .key("dfu-footer")
        .gap(8.0)
        .child(text(status_label).font(k.ty.small_medium).color(k.c.text_muted).grow(1.0))
        .child(
            Button::new("Got it")
                .variant(ButtonVariant::Contrast)
                .on_press(|s: &mut AppState| s.dfu_walkthrough_open = false)
                .build(k)
                .key("dfu-dismiss"),
        );

    Dialog::new("dfu-walkthrough", "Put the phone into DFU mode")
        .description("This is the one finicky manual step -- follow it exactly, in order.")
        .open(s.dfu_walkthrough_open)
        .width(420.0)
        .fit()
        .child(body)
        .footer(footer)
        .on_close(|s: &mut AppState| s.dfu_walkthrough_open = false)
        .build(k, layer);
}

#[cfg(test)]
mod tests {
    use crate::state::AppState;
    use rune::{Env, Runtime};

    #[test]
    fn dialog_is_absent_when_closed_and_present_when_open() {
        let env = Env { system_dark: true, scale: 2.0 };
        let mut rt = Runtime::new(AppState::default(), crate::app::view, (1180.0, 760.0), env);
        rt.frame(0.0);
        assert!(rt.find("dfu-dismiss").is_none());

        rt.update(|s: &mut AppState, _| s.dfu_walkthrough_open = true);
        rt.frame(1.0 / 60.0);
        assert!(rt.find("dfu-dismiss").is_some());

        let (x, y) = rt.find("dfu-dismiss").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(!rt.state.dfu_walkthrough_open);
        assert!(rt.find("dfu-dismiss").is_none());
    }
}
