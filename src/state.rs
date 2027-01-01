//! Shared app state. Beginner and Advanced modes (see `app.rs`) are two
//! different `view`s over this same `AppState` -- neither owns its own copy
//! of the user's choices.

use std::path::{Path, PathBuf};

use loi_cli::lineage::Rom;
use loi_cli::progress::DeviceMode;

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
    /// Not called yet -- wired up by the Build/Install/Boot phases.
    #[allow(dead_code)]
    pub fn id(self) -> &'static str {
        match self {
            Board::D221 => "d221",
            Board::D22 => "d22",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Board::D221 => "iPhone X (iPhone10,6 / d221)",
            Board::D22 => "iPhone X (iPhone10,3 / d22)",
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
    /// same `"none"` kernel build as no root at all). Not called yet --
    /// wired up by the Build phase.
    #[allow(dead_code)]
    pub fn build_flag(self) -> &'static str {
        match self {
            RootChoice::None | RootChoice::Magisk => "none",
            RootChoice::Kernelsu => "kernelsu",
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

    pub fn title(self) -> &'static str {
        match self {
            WizardStep::Board => "Pick your phone",
            WizardStep::Rom => "Pick a ROM",
            WizardStep::Root => "Root (optional)",
            WizardStep::Source => "Build or download",
            WizardStep::Flash => "Flash",
            WizardStep::Boot => "Boot",
        }
    }

    /// Short (1-2 word) label for the Advanced dashboard's rail -- per
    /// NN/g's "Tabs, Used Right" ("the fewer tabs, the better" / short
    /// labels), distinct from `title()`'s longer Beginner-wizard phrasing.
    pub fn rail_label(self) -> &'static str {
        match self {
            WizardStep::Board => "Board",
            WizardStep::Rom => "ROM",
            WizardStep::Root => "Root",
            WizardStep::Source => "Source",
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
    /// The phone's live USB mode, as `dfu.rs`'s background poll loop (started
    /// from `main.rs`) last saw it. `None` means either no poll has landed
    /// yet, or no `workspace` was found to poll from -- `dfu::panel`
    /// distinguishes those two for the user instead of showing a
    /// misleadingly specific phone state.
    pub device: Option<DeviceMode>,
    /// Whether the DFU-entry walkthrough dialog (`dfu_walkthrough.rs`) is open. Opened
    /// automatically every time the Flash step is reached while the phone isn't already in DFU
    /// mode (per the user's "walkthrough each time" ask), and reopenable any time from the
    /// device status card.
    pub dfu_walkthrough_open: bool,
    pub flash: TaskState,
    pub boot: TaskState,
    /// `download_tab`'s "Download prebuilt" flow: the release list fetch
    /// (`Ok(vec)` once loaded, `Err(message)` if the GitHub API call failed)
    /// and, separately, an in-progress asset download reusing `TaskState`
    /// the same way `flash`/`boot` do.
    pub releases: Option<Result<Vec<loi_cli::release::Release>, String>>,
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
            workspace: find_workspace_root(&std::env::current_dir().unwrap_or_default()),
            device: None,
            dfu_walkthrough_open: false,
            flash: TaskState::default(),
            boot: TaskState::default(),
            releases: None,
            download: TaskState::default(),
            build: crate::build_tab::BuildState::default(),
        }
    }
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
        let unrelated = std::env::temp_dir().join(format!(
            "loi-gui-ws-test-unrelated-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&unrelated);
        std::fs::create_dir_all(&unrelated).unwrap();
        assert_eq!(find_workspace_root(&unrelated), None);
        let _ = std::fs::remove_dir_all(&unrelated);

        let _ = std::fs::remove_dir_all(&base);
    }
}
