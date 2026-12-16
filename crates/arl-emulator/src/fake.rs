use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use crate::{
    CommandLine, Emulator, EmulatorError, EmulatorInfo, LaunchPlan, RunOutcome, WhdloadFailure,
    WhdloadState,
};

/// An emulator for tests: records plans, command lines and stops, and ends runs as scripted.
///
/// By default WHDLoad is ready, a fetch succeeds and a run ends normally at once.
pub struct FakeEmulator {
    state: Mutex<Fake>,
    /// Wakes a held run when `stop` or `set_hold(false)` is called.
    wake: Condvar,
}

struct Fake {
    whdload: WhdloadState,
    fetch: Result<(), WhdloadFailure>,
    plans: Vec<LaunchPlan>,
    runs: Vec<CommandLine>,
    outcomes: VecDeque<RunOutcome>,
    hold: bool,
    stops: usize,
}

impl FakeEmulator {
    pub fn new() -> FakeEmulator {
        FakeEmulator {
            state: Mutex::new(Fake {
                whdload: WhdloadState::Ready,
                fetch: Ok(()),
                plans: Vec::new(),
                runs: Vec::new(),
                outcomes: VecDeque::new(),
                hold: false,
                stops: 0,
            }),
            wake: Condvar::new(),
        }
    }

    fn state(&self) -> MutexGuard<'_, Fake> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn set_whdload(&self, state: WhdloadState) {
        self.state().whdload = state;
    }

    /// What the next fetches return; a successful fetch makes WHDLoad ready.
    pub fn set_fetch(&self, result: Result<(), WhdloadFailure>) {
        self.state().fetch = result;
    }

    /// Adds the outcome of a coming run; runs take them in order, then end normally.
    pub fn add_outcome(&self, outcome: RunOutcome) {
        self.state().outcomes.push_back(outcome);
    }

    /// While holding, a run lasts until `stop` (or until holding ends), like a game being played.
    pub fn set_hold(&self, hold: bool) {
        self.state().hold = hold;
        self.wake.notify_all();
    }

    /// The plans given to `command`, in order.
    pub fn plans(&self) -> Vec<LaunchPlan> {
        self.state().plans.clone()
    }

    /// The command lines given to `run`, in order.
    pub fn runs(&self) -> Vec<CommandLine> {
        self.state().runs.clone()
    }

    pub fn stops(&self) -> usize {
        self.state().stops
    }
}

impl Default for FakeEmulator {
    fn default() -> Self {
        Self::new()
    }
}

impl Emulator for FakeEmulator {
    fn probe(&self) -> Result<EmulatorInfo, EmulatorError> {
        Ok(EmulatorInfo {
            name: "Fake".to_string(),
            version: Some((8, 5, 0)),
            program: PathBuf::from("fake-emulator"),
        })
    }

    fn whdload_state(&self) -> WhdloadState {
        self.state().whdload.clone()
    }

    fn fetch_whdload(&self, progress: &dyn Fn(Option<f32>)) -> Result<(), WhdloadFailure> {
        progress(Some(0.0));
        let result = self.state().fetch.clone();
        if result.is_ok() {
            self.state().whdload = WhdloadState::Ready;
            progress(Some(1.0));
        }
        result
    }

    fn command(&self, plan: &LaunchPlan) -> CommandLine {
        self.state().plans.push(plan.clone());
        CommandLine {
            program: PathBuf::from("fake-emulator"),
            arguments: Vec::new(),
            environment: Vec::new(),
            folders: Vec::new(),
            files: Vec::new(),
        }
    }

    fn run(&self, command: &CommandLine) -> RunOutcome {
        let started = Instant::now();
        let mut state = self.state();
        state.runs.push(command.clone());
        let stops = state.stops;
        while state.hold && state.stops == stops {
            state = self
                .wake
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
        state.outcomes.pop_front().unwrap_or(RunOutcome::Normal {
            play_time: started.elapsed(),
        })
    }

    fn stop(&self) {
        self.state().stops += 1;
        self.wake.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::thread;
    use std::time::Duration;

    use arl_model::MachineProfile;

    use super::*;
    use crate::{LaunchMedia, StartFailure};

    fn plan() -> LaunchPlan {
        crate::sample::plan(
            MachineProfile::A1200.machine(),
            LaunchMedia::HardFile(PathBuf::from("/stick/game.hdf")),
        )
    }

    #[test]
    fn scripted_outcomes_come_in_order_then_normal_ends() {
        let fake = FakeEmulator::new();
        let crashed = RunOutcome::Crashed {
            log: vec!["boom".to_string()],
        };
        fake.add_outcome(crashed.clone());
        fake.add_outcome(RunOutcome::DidNotStart {
            reason: StartFailure::RomRejected,
            log: Vec::new(),
        });
        let command = fake.command(&plan());
        assert_eq!(fake.run(&command), crashed);
        assert!(matches!(
            fake.run(&command),
            RunOutcome::DidNotStart {
                reason: StartFailure::RomRejected,
                ..
            }
        ));
        assert!(matches!(fake.run(&command), RunOutcome::Normal { .. }));
        assert_eq!((fake.plans().len(), fake.runs().len()), (1, 3));
    }

    #[test]
    fn fetch_makes_whdload_ready_unless_it_fails() {
        let fake = FakeEmulator::new();
        fake.set_whdload(WhdloadState::Missing);
        fake.set_fetch(Err(WhdloadFailure::Offline));
        assert_eq!(fake.fetch_whdload(&|_| {}), Err(WhdloadFailure::Offline));
        assert_eq!(fake.whdload_state(), WhdloadState::Missing);
        fake.set_fetch(Ok(()));
        assert_eq!(fake.fetch_whdload(&|_| {}), Ok(()));
        assert_eq!(fake.whdload_state(), WhdloadState::Ready);
    }

    #[test]
    fn held_run_lasts_until_stop() {
        let fake = Arc::new(FakeEmulator::new());
        fake.set_hold(true);
        let runner = {
            let fake = Arc::clone(&fake);
            thread::spawn(move || {
                let command = fake.command(&plan());
                fake.run(&command)
            })
        };
        while fake.runs().is_empty() {
            thread::sleep(Duration::from_millis(5));
        }
        assert!(!runner.is_finished());
        fake.stop();
        assert!(matches!(runner.join().unwrap(), RunOutcome::Normal { .. }));
        assert_eq!(fake.stops(), 1);
    }
}
