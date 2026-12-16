use std::ffi::OsString;
use std::path::PathBuf;

use arl_model::{AmigaModel, GameId, Machine, VariantId};

/// Everything needed to start one game; built by the launcher on the main thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaunchPlan {
    pub game: GameId,
    pub variant: VariantId,
    pub machine: Machine,
    /// The ROM files, Kickstart first.
    pub roms: Vec<PathBuf>,
    pub rom_folder: PathBuf,
    pub media: LaunchMedia,
    /// `-s key=value` overrides from the settings.
    pub overrides: Vec<(String, String)>,
    pub saves: SaveFolders,
    pub needs_whdload: bool,
    /// The Workbench drawer with "Back to launcher", mounted as `ARL:` outside WHDLoad starts.
    pub amiga_drawer: Option<PathBuf>,
}

/// The real paths of the media after extraction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LaunchMedia {
    Whdload(PathBuf),
    Floppies { drives: Vec<PathBuf>, swapper: Vec<PathBuf> },
    Cd { image: PathBuf, system: AmigaModel },
    HardFile(PathBuf),
}

/// Where the emulator keeps what a game writes (on the game's stick, or on the device).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveFolders {
    pub whdload: PathBuf,
    pub states: PathBuf,
    pub screenshots: PathBuf,
    pub configs: PathBuf,
}

/// A program with its arguments and environment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandLine {
    pub program: PathBuf,
    pub arguments: Vec<OsString>,
    pub environment: Vec<(String, OsString)>,
}
