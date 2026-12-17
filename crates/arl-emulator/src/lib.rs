//! The emulator as a separate program: launch plans, command lines, outcomes, WHDLoad state.

pub mod amiberry;
pub mod emulator;
pub mod fake;
pub mod plan;
#[cfg(test)]
mod sample;

pub use amiberry::{Amiberry, AmiberryCommand, ControllerFiles, HostConfig};
pub use emulator::{
    Emulator, EmulatorError, EmulatorInfo, RunOutcome, StartFailure, WhdloadFailure, WhdloadState,
};
pub use fake::FakeEmulator;
pub use plan::{CommandLine, GameScreen, LaunchMedia, LaunchPlan, SaveFolders};
