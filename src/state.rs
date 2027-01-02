//! Shared app state. Beginner and Advanced modes (see `app.rs`) are two
//! different `view`s over this same `AppState` -- neither owns its own copy
//! of the user's choices.

use std::path::{Path, PathBuf};

use loi_cli::lineage::Rom;
use loi_cli::progress::DeviceMode;

use crate::coach::{Coach, Link};
use crate::space::{FlashStage, Room};

/// The two iPhone X variants this project supports. Only `D221` is
/// confirmed-working end to end per the workspace README/AGENTS.md; `D22`
/// is listed and plumbed through the same CLI flags but has seen far less
/// on-device testing -- the UI should say so, not hide the difference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Board {
    #[default]
    D221,
    D22,
}

impl Board {
    /// The `--board` value `loi build`/`loi install`/`loi launch` expect.
    pub fn id(self) -> &'static str {
        match self {
            Board::D221 => "d221",
            Board::D22 => "d22",
        }
    }

    /// The number printed in Settings > General > About, which is how
    /// someone who has never heard of `d221` can tell which phone they own.
    pub fn model(self) -> &'static str {
        match self {
            Board::D221 => "A1901",
            Board::D22 => "A1865 or A1902",
        }
    }

    pub fn identifier(self) -> &'static str {
        match self {
            Board::D221 => "iPhone10,6",
            Board::D22 => "iPhone10,3",
        }
    }

    /// The board's DTB filename (`loi_core::AppleBoard::dtb_name`), needed
    /// by `download_tab` without pulling in a `loi-core` dependency just for
    /// this one string.
    pub fn dtb_name(self) -> &'static str {
        match self {
            Board::D221 => "t8015-d221.dtb",
            Board::D22 => "t8015-d22.dtb",
        }
    }
}

/// Optional root solution to merge into the kernel build. Mirrors `loi
/// build --root`; `None` changes nothing (the default).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RootChoice {
    #[default]
    None,
    Kernelsu,
    Magisk,
}

impl RootChoice {
    /// The `--root` value `loi build` expects (`Magisk` needs no kernel
    /// change -- it patches the boot image afterwards, so it maps to the
    /// same `"none"` kernel build as no root at all).
    pub fn build_flag(self) -> &'static str {
        match self {
            RootChoice::None | RootChoice::Magisk => "none",
            RootChoice::Kernelsu => "kernelsu",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            RootChoice::None => "No root",
            RootChoice::Kernelsu => "KernelSU",
            RootChoice::Magisk => "Magisk",
        }
    }
}

pub fn rom_label(rom: Rom) -> &'static str {
    match rom {
        Rom::Lineage => "LineageOS",
        Rom::Evolutionx => "Evolution X",
    }
}

/// The `--rom` value `loi build` expects.
pub fn rom_flag(rom: Rom) -> &'static str {
    match rom {
        Rom::Lineage => "lineage",
        Rom::Evolutionx => "evolutionx",
    }
}

/// Which of the files `loi install` needs are on disk for one board, as
/// `dfu::poll_forever` last checked (the view itself never touches the disk).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Images {
    /// In the order of [`Images::names`].
    pub have: [bool; 6],
    /// Which system they are, if this app built or downloaded them.
    pub rom: Option<Rom>,
}

/// The selected system against what is on disk. Every build and download
/// lands in the same `out/<board>/`, and `loi install` writes whatever is
/// there, so picking a system and having its images are separate facts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stock {
    /// The first disk check hasn't landed.
    Checking,
    Missing(Images),
    /// Complete, but for the other system.
    Other(Rom),
    /// Complete, but made outside this app, so we can't say which system.
    Unmarked,
    Ready,
}

/// Beside the images: which system they are. See [`Images::mark`].
const ROM_MARK: &str = "images/.loi-gui-rom";

impl Images {
    pub fn ready(self) -> bool {
        self.have.iter().all(|&h| h)
    }

    pub fn present(self) -> usize {
        self.have.iter().filter(|&&h| h).count()
    }

    pub fn total(self) -> usize {
        self.have.len()
    }

    /// The files, relative to `out/<board>/`.
    pub fn names(board: Board) -> [String; 6] {
        [
            "images/system.img".into(),
            "images/vendor.img".into(),
            "boot/linux".into(),
            "boot/initrd".into(),
            format!("boot/{}", board.dtb_name()),
            format!("boot/{}", loi_cli::build::KERNEL_RELEASE),
        ]
    }

    /// Ties a mark to one system.img, so a later `loi build` from a terminal
    /// makes the mark stale instead of wrong.
    fn stamp(dir: &Path) -> Option<String> {
        let meta = std::fs::metadata(dir.join("images/system.img")).ok()?;
        let at = meta
            .modified()
            .ok()?
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?;
        Some(format!("{}-{}", meta.len(), at.as_nanos()))
    }

    /// Records which system the images in `out/<board>/` are; `None` when
    /// that isn't known.
    pub fn mark(out: &Path, board: &str, rom: Option<Rom>) -> std::io::Result<()> {
        let dir = out.join(board);
        match (rom, Self::stamp(&dir)) {
            (Some(rom), Some(stamp)) => {
                std::fs::write(dir.join(ROM_MARK), format!("{} {stamp}", rom_flag(rom)))
            }
            _ => match std::fs::remove_file(dir.join(ROM_MARK)) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            },
        }
    }

    fn marked(dir: &Path) -> Option<Rom> {
        let mark = std::fs::read_to_string(dir.join(ROM_MARK)).ok()?;
        let (flag, stamp) = mark.split_once(' ')?;
        if Self::stamp(dir)? != stamp {
            return None;
        }
        [Rom::Lineage, Rom::Evolutionx]
            .into_iter()
            .find(|&r| rom_flag(r) == flag)
    }

    /// Checks exactly what `loi_cli::install::Inputs::locate` requires.
    pub fn check(out: &Path, board: Board) -> Self {
        let dir = out.join(board.id());
        Self {
            have: Self::names(board).map(|f| dir.join(f).is_file()),
            rom: Self::marked(&dir),
        }
    }
}

/// Where the images to flash come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BuildSource {
    #[default]
    Build,
    Download,
}

/// Presentation mode. Both render the same `AppState`; see `app.rs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Beginner,
    Advanced,
}

/// One step of the Beginner wizard, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WizardStep {
    #[default]
    Board,
    Rom,
    Root,
    Source,
    Flash,
    Boot,
}

impl WizardStep {
    pub const ALL: [WizardStep; 6] = [
        WizardStep::Board,
        WizardStep::Rom,
        WizardStep::Root,
        WizardStep::Source,
        WizardStep::Flash,
        WizardStep::Boot,
    ];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }

    pub fn next(self) -> Option<WizardStep> {
        Self::ALL.get(self.index() + 1).copied()
    }

    pub fn prev(self) -> Option<WizardStep> {
        self.index().checked_sub(1).map(|i| Self::ALL[i])
    }

    /// The question this step asks.
    pub fn title(self) -> &'static str {
        match self {
            WizardStep::Board => "Which iPhone X do you have?",
            WizardStep::Rom => "Choose your Android",
            WizardStep::Root => "Do you want root access?",
            WizardStep::Source => "Get the system images",
            WizardStep::Flash => "Put it on the phone",
            WizardStep::Boot => "Start Android",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            WizardStep::Board => "On the phone: Settings, General, About, then tap Model Number.",
            WizardStep::Rom => {
                "Both are full Android systems. You can come back and change this later."
            }
            WizardStep::Root => "Most people don't need it. Leave it off if you're not sure.",
            WizardStep::Source => "Build them on this computer, or download a finished release.",
            WizardStep::Flash => {
                "Follow the phone below. It moves on by itself as your iPhone does."
            }
            WizardStep::Boot => "The phone needs DFU mode once more, then Android takes over.",
        }
    }

    /// One or two words, for navigation.
    pub fn rail_label(self) -> &'static str {
        match self {
            WizardStep::Board => "Phone",
            WizardStep::Rom => "System",
            WizardStep::Root => "Root",
            WizardStep::Source => "Images",
            WizardStep::Flash => "Flash",
            WizardStep::Boot => "Boot",
        }
    }
}

/// One `loi-cli` call (`install::run` / `launch::run`, each spawned on its
/// own thread from a button's `on_press`) running for the Flash or Boot
/// screen, and what it's reported back so far via `Progress` -> `AppHandle::
/// update`. `confirm_open` is Flash-only (Boot has nothing destructive to
/// confirm before running).
#[derive(Debug, Clone, Default)]
pub struct TaskState {
    pub confirm_open: bool,
    pub running: bool,
    pub done: bool,
    pub error: Option<String>,
    pub log: Vec<String>,
    /// (label, offset, total) of the partition currently being written, from `Event::Write`.
    pub write: Option<(String, u64, u64)>,
}

#[derive(Debug, Clone)]
pub struct AppState {
    pub mode: Mode,
    pub board: Board,
    pub rom: Rom,
    pub root: RootChoice,
    pub source: BuildSource,
    pub wizard_step: WizardStep,
    /// Which section the Advanced dashboard's rail currently shows -- a
    /// separate cursor from `wizard_step` so jumping around non-linearly in
    /// Advanced mode (per NN/g: a wizard's forced order isn't right once
    /// arbitrary step order has "substantial benefit") never disturbs
    /// Beginner's own linear position.
    pub advanced_step: WizardStep,
    /// The loi-workspace root; auto-detected like `loi`'s own `--workspace`
    /// flag (nearest `loi-workspace.toml` above the current directory).
    pub workspace: Option<PathBuf>,
    /// The phone's live USB mode, as `dfu::poll_forever` last saw it. `None`
    /// with a `workspace` means nothing is plugged in; see `coach::Link`.
    pub device: Option<DeviceMode>,
    /// The connected phone's iOS major version, read over USB while it's in
    /// Normal mode (`dfu::poll_forever`, via `ideviceinfo`). `None` until a
    /// trusted, booted phone has been seen; used to pick the Resize APFS
    /// route automatically instead of asking (`space::how_to_make_room`).
    pub ios_major: Option<u32>,
    /// The DFU walkthrough, ticked by `app::poll` while it is needed.
    pub coach: Coach,
    /// Per board (`d221`, `d22`); `None` until the first disk check lands.
    pub images: Option<[Images; 2]>,
    pub flash: TaskState,
    /// How far the running flash is.
    pub flash_stage: FlashStage,
    /// What is known about the space on the phone for Android.
    pub room: Room,
    /// An in-app run of `orchard resize` (see `space::start_resize`), so
    /// "Make room" can do the shrink itself instead of only showing the
    /// command to run in a separate terminal.
    pub resize: TaskState,
    /// An in-app run of `loi_cli::install::check` (see `space::start_check`):
    /// goes through DFU on its own, just to read the real free space, before
    /// committing to shrink iOS or to write partitions.
    pub check: TaskState,
    /// The system the last flash was started with, and whether the images
    /// were known to be that system.
    pub flashed: Option<(Rom, bool)>,
    pub boot: TaskState,
    /// `download_tab`'s "Download prebuilt" flow: the release list fetch
    /// (`Ok(vec)` once loaded, `Err(message)` if the GitHub API call failed)
    /// and, separately, an in-progress asset download reusing `TaskState`
    /// the same way `flash`/`boot` do.
    pub releases: Option<Result<Vec<loi_cli::release::Release>, String>>,
    /// A release list request is in flight.
    pub releases_loading: bool,
    pub download: TaskState,
    /// "Build from source" progress; see `build_tab.rs`.
    pub build: crate::build_tab::BuildState,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            mode: Mode::default(),
            board: Board::default(),
            rom: Rom::default(),
            root: RootChoice::default(),
            source: BuildSource::default(),
            wizard_step: WizardStep::default(),
            advanced_step: WizardStep::default(),
            workspace: detect_workspace(),
            device: None,
            ios_major: None,
            coach: Coach::default(),
            images: None,
            flash: TaskState::default(),
            flash_stage: FlashStage::default(),
            room: Room::default(),
            resize: TaskState::default(),
            check: TaskState::default(),
            flashed: None,
            boot: TaskState::default(),
            releases: None,
            releases_loading: false,
            download: TaskState::default(),
            build: crate::build_tab::BuildState::default(),
        }
    }
}

impl AppState {
    pub fn link(&self) -> Link {
        Link::new(self.workspace.is_some(), self.device)
    }

    /// Whether something on this computer is driving the phone right now.
    pub fn busy(&self) -> bool {
        self.flash.running || self.boot.running || self.resize.running || self.check.running
    }

    /// The selected system against the images on disk.
    pub fn stock(&self) -> Stock {
        match self.board_images() {
            None => Stock::Checking,
            Some(i) if !i.ready() => Stock::Missing(i),
            Some(i) => match i.rom {
                None => Stock::Unmarked,
                Some(rom) if rom == self.rom => Stock::Ready,
                Some(rom) => Stock::Other(rom),
            },
        }
    }

    /// The selected board's images, once checked.
    pub fn board_images(&self) -> Option<Images> {
        self.images.map(|i| i[self.board as usize])
    }
}

/// The workspace to use: the one around the current directory, or, started
/// from a launcher with some other directory, the one this binary was built in.
fn detect_workspace() -> Option<PathBuf> {
    let from = |path: std::io::Result<PathBuf>| find_workspace_root(&path.ok()?);
    from(std::env::current_dir()).or_else(|| from(std::env::current_exe()))
}

/// Same discovery rule as `loi`'s `--workspace` flag: the nearest ancestor
/// directory containing `loi-workspace.toml` (`loi_cli::build::MANIFEST`).
/// `loi-cli::build::find_root` does the same thing but is private to that
/// crate, so this is the same four lines, not a different algorithm.
pub fn find_workspace_root(start: &Path) -> Option<PathBuf> {
    start
        .ancestors()
        .find(|dir| dir.join(loi_cli::build::MANIFEST).is_file())
        .map(Path::to_path_buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wizard_steps_walk_forward_and_back_without_panicking_at_the_ends() {
        let first = WizardStep::Board;
        assert_eq!(first.prev(), None);
        let mut step = first;
        let mut seen = vec![step];
        while let Some(next) = step.next() {
            step = next;
            seen.push(step);
        }
        assert_eq!(seen, WizardStep::ALL.to_vec());
        assert_eq!(step.next(), None);
        assert_eq!(step.prev(), Some(WizardStep::Flash));
    }

    #[test]
    fn root_choice_maps_magisk_and_none_to_the_same_kernel_build_flag() {
        assert_eq!(RootChoice::None.build_flag(), "none");
        assert_eq!(RootChoice::Magisk.build_flag(), "none");
        assert_eq!(RootChoice::Kernelsu.build_flag(), "kernelsu");
    }

    #[test]
    fn images_are_ready_only_when_every_file_is_there() {
        let out = std::env::temp_dir().join(format!("loi-gui-img-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&out);
        for dir in ["images", "boot"] {
            std::fs::create_dir_all(out.join("d221").join(dir)).unwrap();
        }
        assert_eq!(Images::check(&out, Board::D221).present(), 0);
        for file in [
            "images/system.img",
            "images/vendor.img",
            "boot/linux",
            "boot/initrd",
            "boot/t8015-d221.dtb",
            "boot/kernel.release",
        ] {
            assert!(!Images::check(&out, Board::D221).ready());
            std::fs::write(out.join("d221").join(file), "").unwrap();
        }
        assert!(Images::check(&out, Board::D221).ready());
        assert!(!Images::check(&out, Board::D22).ready());

        // Whose images they are is known once marked, until they change.
        let rom = || Images::check(&out, Board::D221).rom;
        assert_eq!(rom(), None);
        Images::mark(&out, "d221", Some(Rom::Evolutionx)).unwrap();
        assert_eq!(rom(), Some(Rom::Evolutionx));
        std::fs::write(out.join("d221/images/system.img"), "rebuilt").unwrap();
        assert_eq!(rom(), None);
        Images::mark(&out, "d221", None).unwrap();
        assert_eq!(rom(), None);
        let _ = std::fs::remove_dir_all(&out);
    }

    #[test]
    fn finds_the_nearest_ancestor_workspace_manifest() {
        let base = std::env::temp_dir().join(format!("loi-gui-ws-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let nested = base.join("a").join("b");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(base.join(loi_cli::build::MANIFEST), "").unwrap();

        assert_eq!(find_workspace_root(&nested), Some(base.clone()));
        // A path lexically under `base` still finds `base`'s manifest as the
        // nearest ancestor, regardless of whether that exact path exists --
        // same semantics as loi-cli's own `find_root`. Use a sibling outside
        // `base` entirely to exercise the "no manifest anywhere above" case.
        let unrelated =
            std::env::temp_dir().join(format!("loi-gui-ws-test-unrelated-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&unrelated);
        std::fs::create_dir_all(&unrelated).unwrap();
        assert_eq!(find_workspace_root(&unrelated), None);
        let _ = std::fs::remove_dir_all(&unrelated);

        let _ = std::fs::remove_dir_all(&base);
    }
}
