# loi-gui

A beginner- and advanced-friendly GUI for [loi-workspace](https://github.com/LinageOniPhone/loi-workspace):
building, flashing and booting LineageOS or Evolution X on iPhone X
(Apple A11, boards `d22`/`d221`). Built on
[`anomalyco/rune`](https://github.com/anomalyco/rune), a native Rust
GPU-rendered UI framework.

## Status

Early scaffolding. The app currently renders just a title and a
placeholder Beginner/Advanced mode toggle with no real functionality.
Once [loi-cli](https://github.com/LinageOniPhone/loi-cli) exposes its
build/install/launch logic as a library (in progress), this crate will
depend on it directly and grow:

- ROM (LineageOS / Evolution X) and root (none / KernelSU / Magisk) selection
- Build-from-source or download-a-prebuilt-release
- A live, animated view of DFU/device state during flashing and boot
- A guided beginner wizard and a full advanced flag panel over the same backend

See `loi-workspace`'s plan notes for the full phase breakdown.

## Building

This crate expects to sit alongside `loi-cli` as a sibling submodule under
the same `loi-workspace` checkout once that dependency lands (it has no
dependency on `loi-cli` yet — see Status above).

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

## Rune version pin

Every `rune`/`rune-kit` dependency in `Cargo.toml` must share the exact
same git URL and `rev` (Rune is pre-1.0 and not published to crates.io as
`rune`; see [anomalyco/rune](https://github.com/anomalyco/rune)'s own
README). When bumping the pin, update every such dependency in the same
change and re-run `cargo test` + a `--snap` render before committing.
