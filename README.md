# loi-gui

A beginner- and advanced-friendly GUI for [loi-workspace](https://github.com/LinageOniPhone/loi-workspace):
building, flashing and booting LineageOS or Evolution X on iPhone X
(Apple A11, boards `d22`/`d221`). Built on
[`anomalyco/rune`](https://github.com/anomalyco/rune), a native Rust
GPU-rendered UI framework.

## Status

Functional, depending directly on [loi-cli](https://github.com/LinageOniPhone/loi-cli)
(a sibling submodule, not a subprocess) for every real operation:

- **Guided** asks one question at a time: Phone, System, Root, Images, Flash,
  Boot. The sidebar is the journey, with every answer so far written on it;
  earlier steps can be pressed to go back.
- **Advanced** is a workbench: the target is always editable in the sidebar,
  Images, Flash and Boot sit side by side with their state, and the log, the
  equivalent `loi` command and the files in `out/<board>/` stay in view.
- Both are the same `AppState`, so switching loses nothing.

What runs underneath:

- Images from source (`loi_cli::build::run`) with a live checklist and log, or
  from GitHub Releases (`loi_cli::release`) -- empty today until someone runs
  `scripts/publish-release.sh`
- Flash (`loi_cli::install::run`), after making room and a confirmation, and Boot
  (`loi_cli::launch::run`, always with the USB console)
- A watcher (`dfu.rs`) that reads the phone's USB mode every 400 ms from startup

No iPhone hardware or real build/flash run has exercised this GUI yet
(everything above is verified through the test suite and headless
rendering, per the section below) -- see `loi-workspace`'s `AGENTS.md` for
the project's on-device testing rules once you do have a phone attached.

## The DFU walkthrough

It is on screen only while getting into DFU mode is the next thing to do:

- **Flash**, once the images are there and you've said there is room on the
  phone, until the phone is in DFU and the flash has it.
- **Boot**, because `loi launch` starts from DFU mode too, until the phone has
  left DFU for Android.

Guided gives it the whole stage, Advanced a column beside the log. It shows
which button to press, with a countdown and the five steps checking themselves
off. On every other screen the coach is neither drawn nor running, and the
phone is one still line in the sidebar: connected or not, and in what mode.
`install_tab::focus` is the one place that decides this.

`coach.rs` is the state machine, and it follows the real phone:

| On USB | What happens |
| --- | --- |
| Nothing | Asks for the cable, and moves on when the phone appears |
| iOS | Runs the steps |
| iOS drops off during "hold Side" | That is the screen going black: moves on to Volume Down |
| DFU | Success, from any step |
| iOS comes back | Says what went wrong, then starts the next try |
| Recovery or m1n1 | Walks back out to iOS first, then starts again |

Button presses can't be seen over USB, so the clicks and the two timed holds
run on the clock. The sequence and timings are the ones `loi_cli::launch`
prints.

## Making room, and checking it

Android goes into space outside APFS, the container iOS lives in. loi never
resizes that container, so making the room is up to you, with the separate
[Resize APFS](https://github.com/OrchardLinux/resize-apfs) tool on a jailbroken
iOS. Flash is four parts, always shown above it:

1. **Make room.** Says how much is needed (14 GiB with the default layout),
   how to start Resize APFS for your iOS version (`orchard resize --amethyst`
   and its siblings, from `orchard/routes.toml`), and asks whether it's done.
   No DFU instructions before that. The commands are listed for copying into
   your own terminal, but you don't have to pick one yourself: while the phone
   is connected and still running iOS, `dfu::poll_forever` reads its version
   over USB via `ideviceinfo` (no DFU, no jailbreak -- `loi_cli::resize::detect_ios_major`)
   into `AppState.ios_major`, tags the matching command "this phone", and
   turns that route into a single "Do it for me" button. `loi_cli::resize`
   (`loi-cli/crates/loi-cli/src/resize.rs`) then shells out to that same
   `orchard resize` for you, in-process on a background thread, streaming its
   output the same way Flash's own log does (`space::start_resize`, mirroring
   `install_tab::start_flash`). loi still never touches the APFS container
   itself -- it only drives the separate Resize APFS app through `orchard`,
   the same boundary `loi-core::partition`'s `APFS_PARTITION_TYPE_GUID` doc
   comment describes.

   A "Check now" button sits right under that, for going through DFU on its
   own just to read the real free space (`loi_cli::install::check`, via
   `space::start_check`) -- before committing to Resize APFS at all, or to
   confirm a shrink actually worked without going all the way to a flash
   attempt. Nothing is written either way, whether it fits or not; only
   `s.room` changes, from the real numbers instead of a guess.
2. **DFU mode.** The walkthrough.
3. **Check space.** `loi install` starts the loi recovery in the phone's memory
   and plans against the real partition table. Nothing has been written.
4. **Write.** Only if the plan fits.

If it doesn't fit, Flash stops at part 1 with what the phone has against what
it needs, and how to fix it. If the space is gone because Android is already
installed, it says that instead and names the `loi install --update-system
--update-vendor` command, since shrinking iOS would be the wrong advice.

The partition table can only be read by `loi-agent inspect`, which runs in
the recovery, which starts from DFU mode -- so both "Check now" and the real
flash's part 3 pay that same one-time cost, through the same
`install::enter_recovery` helper (shared so the exact same DFU-wait and
"DFU detected!" log lines drive both). What's different is only whether
anything gets written afterward: "Check now" (`install::check`) never does;
the flash's part 4 does, once part 3's own fresh read confirms it still fits
(the disk could have changed since). `ideviceinfo`'s disk-usage domain (the
same mechanism behind iOS-version detection) can be read while iOS is still
running, but it reports free space *inside* iOS's own filesystem, not free
space *outside* the APFS container -- that distinction, and why it can't
replace the real GPT read, is the reasoning "Check now" exists to act on
rather than a heuristic layered on top of it.

`space.rs` holds all of this. It plans nothing itself: it reads loi-cli's own
`InsufficientFreeSpace` error, and tells part 3 from part 4 by loi-cli's log
lines, as `install::run` has no event for them. A test runs loi-cli's own dry
run to catch a change in the line that ends "nothing written".

## Choosing what to flash

LineageOS or Evolution X can be picked on the Flash screen itself, in both
modes. `loi build` and release downloads both write to the same
`out/<board>/`, and `loi install` flashes whatever is there, so the GUI also
records which system it put there (`images/.loi-gui-rom`, tied to that exact
`system.img`):

- It matches the pick: Flash is offered.
- It's the other system: Flash is replaced by "Get the images".
- It was built from a terminal: Flash is offered, and both the screen and the
  confirmation say the app can't tell which system it is.

## Screenshots

All captured headlessly (see below), from scenes with made-up state.

| `beginner-board` | `beginner-rom` |
| --- | --- |
| ![Guided, choosing the phone](docs/screenshots/beginner-board.png) | ![Guided, choosing the system](docs/screenshots/beginner-rom.png) |

| `beginner-source` | `flash-make-room` |
| --- | --- |
| ![Guided, building the images](docs/screenshots/beginner-source.png) | ![Flash asking for free space before anything else](docs/screenshots/flash-make-room.png) |

| `beginner-flash` | `flash-checking` |
| --- | --- |
| ![Guided, Flash with the walkthrough on its first step](docs/screenshots/beginner-flash.png) | ![Checking the phone's free space, with nothing written yet](docs/screenshots/flash-checking.png) |

| `flash-no-room` | `flash-already-installed` |
| --- | --- |
| ![Not enough free space, and how to make it](docs/screenshots/flash-no-room.png) | ![No space because Android is already installed](docs/screenshots/flash-already-installed.png) |

| `dfu-walkthrough` | `dfu-ready` |
| --- | --- |
| ![The walkthrough asking for two buttons at once](docs/screenshots/dfu-walkthrough.png) | ![DFU detected](docs/screenshots/dfu-ready.png) |

| `dfu-recovery` | `flash-other-system` |
| --- | --- |
| ![The way back out of Recovery](docs/screenshots/dfu-recovery.png) | ![Evolution X picked while the images are LineageOS](docs/screenshots/flash-other-system.png) |

| `advanced-dashboard` | `advanced-dfu` |
| --- | --- |
| ![Advanced, mid-build, with no phone pane](docs/screenshots/advanced-dashboard.png) | ![Advanced, Flash with the walkthrough beside the log](docs/screenshots/advanced-dfu.png) |

| `advanced-flash` | |
| --- | --- |
| ![Advanced, mid-flash](docs/screenshots/advanced-flash.png) | |

Each file is named after its scene in `src/scenes.rs`. To regenerate them all:

```sh
cargo build
for f in docs/screenshots/*.png; do
  ../target/debug/loi-gui --scene "$(basename "$f" .png)" --snap "$f" --settle
done
../target/debug/loi-gui --list-scenes   # the rest
```

## Building

This crate sits alongside `loi-cli` as a sibling submodule under the same
`loi-workspace` checkout and depends on it directly
(`loi-cli = { path = "../loi-cli/crates/loi-cli" }`, and `loi-core` beside it).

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
../target/debug/loi-gui --snap out.png --settle   # render one frame to a PNG
../target/debug/loi-gui --tree tree.json --settle # dump the accessibility/layout tree
../target/debug/loi-gui --script steps.json        # replay a scripted interaction
```

## Styling

OpenCode's own shipped theme, `rune_theme_opencode::kit(true)`, used flat: no
gradients, glows or sheens. `src/style.rs` is the only place surfaces and
buttons are defined, and every colour in the interface is a theme token
(`phone_art.rs` has three more, for the pictures on the drawn phone's screen).

Depth is the theme's tonal ladder plus a 1 pt border:

| Surface | Token | Used for |
| --- | --- | --- |
| `well` | `bg_deep` | The phone stage, logs, the sidebar |
| `page` | `bg_base` | The window |
| `card` | `layer_01` | Options, action cards |
| `lifted` | `layer_02`, `bg_accent` border | The selected card |

Blue means "this is where you are, or what to press". Green, amber and red only
report the state of the phone or a task. Hierarchy comes from type and space,
in the fonts the theme was designed with (Inter, IBM Plex Mono).

Motion explains a change: steps slide in, the sidebar highlight travels,
buttons on the drawn phone move and ripple when they should be pressed, and
progress bars follow a live value. Changes that come from the phone rather than
a click need `tx.animated()`, or Rune lands them without motion.

Ideas came from:

- [Linear's redesign](https://linear.app/now/how-we-redesigned-the-linear-ui):
  a quiet "inverted L" of navigation around the work, and very little accent
  colour.
- Raspberry Pi Imager 2.0
  ([Linuxiac](https://linuxiac.com/raspberry-pi-imager-2-0-debuts-with-a-complete-ui-redesign/),
  [The Register](https://www.theregister.com/2025/11/27/new_raspberry_pi_imager/)):
  the same kind of job as a step-by-step wizard with the steps down the side.
- `.claude/skills/rune-ui-style/SKILL.md` at the `loi-workspace` root, on how
  [anomalyco/opencode](https://github.com/anomalyco/opencode) styles its UI.

One layout rule worth remembering: `El::h_full()` is a rigid 100% of the
parent, not "what's left". A child that shares a column with fixed siblings
needs `.grow(1.0)` and `.min_h(0.0)`, on it and on each growing child inside
it, or it pushes the siblings out of the window.

## Rune version pin

Every `rune`/`rune-kit` dependency in `Cargo.toml` must share the exact
same git URL and `rev` (Rune is pre-1.0 and not published to crates.io as
`rune`; see [anomalyco/rune](https://github.com/anomalyco/rune)'s own
README). When bumping the pin, update every such dependency in the same
change and re-run `cargo test` + a `--snap` render before committing.
