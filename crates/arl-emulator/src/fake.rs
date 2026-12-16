// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::sync::Mutex;

use crate::{CommandLine, Emulator, EmulatorError, EmulatorInfo, LaunchPlan, RunOutcome, WhdloadFailure, WhdloadState};

/// An emulator for tests: records the command lines and returns scripted outcomes.
pub struct FakeEmulator {
    runs: Mutex<Vec<CommandLine>>,
    outcomes: Mutex<Vec<RunOutcome>>,
}

impl FakeEmulator {
    pub fn new() -> FakeEmulator {
        FakeEmulator { runs: Mutex::new(Vec::new()), outcomes: Mutex::new(Vec::new()) }
    }
}

impl Default for FakeEmulator {
    fn default() -> Self {
        Self::new()
    }
}

impl Emulator for FakeEmulator {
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
