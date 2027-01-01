# loi-gui

A beginner- and advanced-friendly GUI for [loi-workspace](https://github.com/LinageOniPhone/loi-workspace):
building, flashing and booting LineageOS or Evolution X on iPhone X
(Apple A11, boards `d22`/`d221`). Built on
[`anomalyco/rune`](https://github.com/anomalyco/rune), a native Rust
GPU-rendered UI framework.

## Status

Functional, depending directly on [loi-cli](https://github.com/LinageOniPhone/loi-cli)
(a sibling submodule, not a subprocess) for every real operation:

- Board (`d221`/`d22`), ROM (LineageOS / Evolution X) and root
  (none / KernelSU / Magisk) selection
- Build-from-source (`loi_cli::build::run`), with a live per-step checklist
  and log
- Download-a-prebuilt-release (`loi_cli::release`), against GitHub Releases
  on `loi-workspace` -- empty today until someone runs
  `scripts/publish-release.sh`
- A live, animated DFU/device-state panel, polling independently of any
  button press
- Flash (`loi_cli::install::run`) and Boot (`loi_cli::launch::run`), each
  with their own confirm modal / progress bar
- A guided Beginner wizard (one step at a time) and an Advanced dashboard
  (a persistent left rail, one section open at a time, every entry always
  clickable -- not six cards stacked on one scrolling page), both over the
  same `AppState`

No iPhone hardware or real build/flash run has exercised this GUI yet
(everything above is verified through the test suite and headless
rendering, per the section below) -- see `loi-workspace`'s `AGENTS.md` for
the project's on-device testing rules once you do have a phone attached.

## Screenshots

All four captured headlessly (see below) -- no display server involved.

| Beginner: pick your phone | Beginner: build or download |
| --- | --- |
| ![Beginner wizard, board step](docs/screenshots/beginner-board.png) | ![Beginner wizard, source step with build checklist](docs/screenshots/beginner-source.png) |

| Beginner: flash | Advanced dashboard |
| --- | --- |
| ![Beginner wizard, flash step](docs/screenshots/beginner-flash.png) | ![Advanced single-screen dashboard](docs/screenshots/advanced-dashboard.png) |

The "Workspace not found" phone-state label in these particular captures is
expected, not a bug: each is a single headless frame taken before the
background DFU-state poller (`dfu::poll_forever`, started from `main.rs`)
has had a chance to run its first tick; in the real app it resolves within
about a second of startup, or stays that way if no `loi-workspace.toml` is
found above the current directory.

Reproduce them yourself (or regenerate after a UI change) with:

```sh
cargo build
./target/debug/loi-gui --snap out.png --settle                        # Beginner, step 1 (default)
./target/debug/loi-gui --scene wizard-source --snap out.png --settle  # Beginner, Source step
./target/debug/loi-gui --scene wizard-flash --snap out.png --settle   # Beginner, Flash step
./target/debug/loi-gui --scene advanced --snap out.png --settle       # Advanced dashboard
./target/debug/loi-gui --list-scenes                                  # see all named scenes
```

## Building

This crate sits alongside `loi-cli` as a sibling submodule under the same
`loi-workspace` checkout and depends on it directly
(`loi-cli = { path = "../loi-cli/crates/loi-cli" }`).

```sh
cargo build
cargo run
```

Linux needs `libxkbcommon` and `wayland` at runtime (already present on
most desktop distros; on Arch: `pacman -S libxkbcommon wayland`).

## Headless verification

No display server is required for this. The built binary accepts Rune's
own headless flags directly (debug builds only; release builds need the
`tooling` feature):

```sh
cargo build
./target/debug/loi-gui --snap out.png --settle   # render one frame to a PNG
./target/debug/loi-gui --tree tree.json --settle # dump the accessibility/layout tree
./target/debug/loi-gui --script steps.json        # replay a scripted interaction
```

## Styling

Built on `rune-kit` (`Kit`, `Button`, `Card`, `Badge`, `Callout`, `ListRow`,
`SegmentedControl`, `Switch`), not bare `rune_core::tok` -- see
`.claude/skills/rune-ui-style/SKILL.md` at the `loi-workspace` root, grounded
in how [anomalyco/opencode](https://github.com/anomalyco/opencode)'s own
Rune UI styles itself. `src/style.rs` holds the one shared `kit()`/`panel()`
helper every screen reaches for.

`style::kit()` builds its `Kit` from **`rune-theme-opencode`**
(`rune_theme_opencode::kit(true)`), OpenCode's own shipped rune-kit theme --
not `Kit::neutral`, which is a grayscale placeholder with no accent color
and identical `bg_deep`/`layer_01` fills, and was the reason earlier
screenshots looked flat. `main.rs` also loads the theme's actual fonts
(`rune_theme_opencode::{FONTS, FAMILIES}`: Inter + IBM Plex Mono) via
`AppSpec`, and the window fills with `k.c.bg_deep` so panels (`layer_01`)
read as visibly raised above it. This mirrors how `oneios-gui`, a sibling
Rune app on the same OpenCode-derived look, themes itself.

`style::panel` is a flat `layer_01` fill plus a thin `border_muted` ring --
no drop shadow -- since stacking real elevation (`k.elevation.raised`) on
every section is what made the page read as a pile of separate floating
chips. Elevation is reserved for `style::overlay`, used only by things that
should actually look raised above the page (the Flash confirm modal).
`app.rs`'s `section()` also puts a section's heading *outside* its panel as
a quiet muted label, matching `opencode`'s own `Section` shape, instead of
baking the title into the card.

The Advanced dashboard's rail-plus-single-section layout follows Nielsen
Norman Group's wizard/tabs guidance (show a step list, keep the current
step visibly distinct, and don't force a strict order once jumping between
sections has real value) and the linear Device -> OS -> Storage -> ... flow
Raspberry Pi Imager uses for the same kind of "flash an OS image" task.

Depth comes from a ladder of *tonal* surfaces (`bg_deep` window -> `bg_base`
header/sidebar -> `layer_01` content panel -> `layer_02` nested/active
state), not drop shadows on ordinary content -- per
[Apple's HIG on materials and sidebars](https://developer.apple.com/design/human-interface-guidelines/materials)
("darker materials tend to hide shadows, which reduces depth"; a macOS
sidebar is its own full-height material, with rounded selected-item
highlights sized around a 28pt row), Material 3's surface-elevation system
(higher surfaces get a *lighter tone*, not just a bigger shadow), and
[Linear's own redesign writeup](https://linear.app/now/how-we-redesigned-the-linear-ui)
(they explored their whole elevation/hierarchy system in black-and-white
opacity before adding color, and deliberately restrained how much accent
color entered the palette). `style::sidebar` is the rail's own surface;
`style::TITLE` (17pt/600 weight, `opencode`'s own `H1`) is the one hand-
picked page-heading style `rune-kit`'s `Kit.ty` doesn't otherwise have
(it tops out at `ui_medium`, 13pt).

A horizontal numbered stepper (`app.rs::stepper_bar`, Material's "stepper"
convention) replaced the old plain "Step N of M" text in Beginner mode, and
both modes now show a persistent device-status card (`app.rs::
device_status_card`, a `rune_kit::Card`) beside the step/section content so
the window's full width is live information, not padding. A DFU-entry
walkthrough (`dfu_walkthrough.rs`, a real `rune_kit::Dialog` overlay
composed via `rune_kit::root`) opens automatically every time Flash is
reached while the phone isn't already in DFU mode, and is reopenable from
the device card; its six steps are the exact iPhone 8/X DFU sequence
(ElcomSoft's and Redmondpie's own guides, matching `dfu.rs`'s existing
single-line guidance broken into one action per step). Content transitions
(`Transition::offset(...).combined(Transition::opacity())`) animate step/
section swaps instead of hard-cutting.

One real layout bug worth remembering: `El::h_full()` is a rigid
`height: 100%` of the parent, **not** flex-grow -- giving it to a non-sole
child stacked in a `col()`/`row()` alongside fixed-size siblings makes it
ignore those siblings' space entirely (it was sizing against the *whole*
parent, not "parent minus my siblings"), silently pushing later siblings
(here, the wizard's Back/Next row) off the bottom of the window. The fix is
`El::grow(1.0)` (which the framework's own docs note sets flex-basis to 0
and enables shrinking) on every element that must share space with fixed
siblings, paired with `.min_h(0.0)` on it *and* on each nested child that
also carries `.h_full()`/`.grow()`, since a flex item's default minimum
content size is "auto" and can otherwise bubble up and force a larger size
than the available space regardless of `grow`. `h_full()` alone is only
safe on a container's sole/only child.

## Rune version pin

Every `rune`/`rune-kit` dependency in `Cargo.toml` must share the exact
same git URL and `rev` (Rune is pre-1.0 and not published to crates.io as
`rune`; see [anomalyco/rune](https://github.com/anomalyco/rune)'s own
README). When bumping the pin, update every such dependency in the same
change and re-run `cargo test` + a `--snap` render before committing.
