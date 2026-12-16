use std::path::PathBuf;
use std::time::Duration;

use crate::{CommandLine, LaunchPlan};

/// The installed emulator (Bridge between the launcher and the program).
pub trait Emulator: Send + Sync {
    fn probe(&self) -> Result<EmulatorInfo, EmulatorError>;
    fn whdload_state(&self) -> WhdloadState;
    fn fetch_whdload(&self, progress: &dyn Fn(Option<f32>)) -> Result<(), WhdloadFailure>;
    fn command(&self, plan: &LaunchPlan) -> CommandLine;
    /// Starts the program and waits for its end.
    fn run(&self, command: &CommandLine) -> RunOutcome;
    /// Asks a running emulator to quit.
    fn stop(&self);
}

/// What `probe` found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmulatorInfo {
    pub name: String,
    /// Major, minor, patch.
    pub version: Option<(u32, u32, u32)>,
    pub program: PathBuf,
}

/// Why the emulator cannot be used.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum EmulatorError {
    #[error("emulator not found")]
    NotFound,
    #[error("emulator too old: {found}")]
    TooOld { found: String },
    #[error("emulator does not start: {0}")]
    StartFailed(String),
}

/// How a run ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunOutcome {
    Normal {
        play_time: Duration,
    },
    /// Ended within 5 s, or the log has a known error line.
    DidNotStart {
        reason: StartFailure,
        log: Vec<String>,
    },
    Crashed {
        log: Vec<String>,
    },
}

/// Why a game did not start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartFailure {
    /// The program could not be started; the technical text travels along.
    NotLaunched(String),
    RomRejected,
    MediaUnreadable,
    WhdloadMissing,
    /// Ended early without a known error line.
    EndedEarly {
        code: Option<i32>,
    },
}

/// Whether WHDLoad is available to the emulator.
#[derive(Clone, Debug, PartialEq)]
pub enum WhdloadState {
    Unknown,
    Missing,
    /// Progress 0–1 where known.
    Fetching(Option<f32>),
    Ready,
    Failed(WhdloadFailure),
}

/// Why fetching WHDLoad failed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum WhdloadFailure {
    #[error("no network")]
    Offline,
    #[error("download failed: {0}")]
    DownloadFailed(String),
    #[error("cannot write: {0}")]
    NotWritable(String),
}
