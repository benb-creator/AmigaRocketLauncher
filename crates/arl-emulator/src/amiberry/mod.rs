// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

//! Amiberry 8.5 or newer.

use std::path::PathBuf;

use crate::{CommandLine, Emulator, EmulatorError, EmulatorInfo, LaunchPlan, RunOutcome, WhdloadFailure, WhdloadState};

pub mod command;
pub mod controller;
pub mod host_config;

/// Amiberry, started as a child process with a host configuration ARL owns.
pub struct Amiberry {
    program: PathBuf,
    /// `<data>/amiberry`: ARL's Amiberry home, configuration and data folders.
    home: PathBuf,
}

impl Amiberry {
    pub fn new(program: PathBuf, home: PathBuf) -> Amiberry {
        Amiberry { program, home }
    }
}

impl Emulator for Amiberry {
    fn probe(&self) -> Result<EmulatorInfo, EmulatorError> {
        todo!()
    }

    fn whdload_state(&self) -> WhdloadState {
        todo!()
    }

    fn fetch_whdload(&self, progress: &dyn Fn(Option<f32>)) -> Result<(), WhdloadFailure> {
        todo!()
    }

    fn command(&self, plan: &LaunchPlan) -> CommandLine {
        todo!()
    }

    fn run(&self, command: &CommandLine) -> RunOutcome {
        todo!()
    }

    fn stop(&self) {
        todo!()
    }
}
