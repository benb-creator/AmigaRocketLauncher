use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use arl_model::{AmigaModel, ControlLine, GameId, Machine, VariantId};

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
    /// The names SDL gives the connected pads, which get controller files.
    pub pads: Vec<String>,
    /// The game's controls from its metadata; its pad mapping is among them.
    pub controls: Vec<ControlLine>,
    pub screen: GameScreen,
}

/// How the game shows on the host; on a desktop it follows the launcher's own window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameScreen {
    /// A desktop window the user can move, resize and make full screen.
    Window,
    /// Full screen on a desktop.
    FullScreen,
    /// Full screen on a kiosk, where the emulator has the display to itself (KMSDRM).
    Kiosk,
}

/// The real paths of the media after extraction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LaunchMedia {
    Whdload(PathBuf),
    Floppies {
        drives: Vec<PathBuf>,
        swapper: Vec<PathBuf>,
    },
    Cd {
        image: PathBuf,
        system: AmigaModel,
    },
    HardFile(PathBuf),
}

/// Where the emulator keeps what a game writes (on the game's stick, or on the device).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveFolders {
    pub whdload: PathBuf,
    pub states: PathBuf,
    pub screenshots: PathBuf,
    pub configs: PathBuf,
    /// What a game writes to its disks (save images of write-protected floppies) and the
    /// CD32 and CDTV memory.
    pub disks: PathBuf,
}

/// A program with its arguments and environment, and what must exist before it starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandLine {
    pub program: PathBuf,
    pub arguments: Vec<OsString>,
    pub environment: Vec<(String, OsString)>,
    /// Folders created before the start.
    pub folders: Vec<PathBuf>,
    /// Files written before the start, after the folders.
    pub files: Vec<(PathBuf, String)>,
}

impl CommandLine {
    /// Creates the folders and writes the files.
    pub fn prepare(&self) -> io::Result<()> {
        let with_path = |path: &PathBuf, error: io::Error| {
            io::Error::new(error.kind(), format!("{}: {error}", path.display()))
        };
        for folder in &self.folders {
            fs::create_dir_all(folder).map_err(|error| with_path(folder, error))?;
        }
        for (file, text) in &self.files {
            if let Some(parent) = file.parent() {
                fs::create_dir_all(parent).map_err(|error| with_path(file, error))?;
            }
            fs::write(file, text).map_err(|error| with_path(file, error))?;
        }
        Ok(())
    }

    /// The process to start, without input; the caller chooses what happens to its output.
    pub fn process(&self) -> Command {
        let mut command = Command::new(&self.program);
        command
            .args(&self.arguments)
            .envs(self.environment.iter().map(|(name, value)| (name, value)))
            .stdin(Stdio::null());
        command
    }
}
