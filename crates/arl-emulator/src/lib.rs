//! The emulator as a separate program: launch plans, command lines, outcomes, WHDLoad state.

pub mod amiberry;
pub mod emulator;
pub mod fake;
pub mod plan;

pub use amiberry::Amiberry;
pub use emulator::{
    Emulator, EmulatorError, EmulatorInfo, RunOutcome, StartFailure, WhdloadFailure, WhdloadState,
};
pub use fake::FakeEmulator;
pub use plan::{CommandLine, LaunchMedia, LaunchPlan, SaveFolders};
