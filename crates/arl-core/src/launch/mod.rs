// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

//! Launching: the check, the plan, extraction, the hand-over of the display, the outcome.

use std::rc::Rc;
use std::time::Duration;

use arl_emulator::{StartFailure, WhdloadState};
use arl_model::{Game, Kickstart, PadButton};
use arl_observable::Value;

use crate::Context;

/// Starts games and carries the hand-over protocol in `Launch` phases.
pub struct Launcher {
    ctx: Context,
    current: Value<Option<Rc<Launch>>>,
    whdload: Value<WhdloadState>,
}

impl Launcher {
    pub fn new(ctx: &Context) -> Rc<Launcher> {
        Rc::new(Launcher {
            ctx: ctx.clone(),
            current: Value::new(None),
            whdload: Value::new(WhdloadState::Unknown),
        })
    }

    pub fn check(&self, game: &Rc<Game>) -> LaunchCheck {
        todo!()
    }

    pub fn play(&self, game: &Rc<Game>) -> Rc<Launch> {
        todo!()
    }

    /// The launch in progress.
    pub fn current(&self) -> &Value<Option<Rc<Launch>>> {
        &self.current
    }

    pub fn whdload(&self) -> &Value<WhdloadState> {
        &self.whdload
    }

    pub fn fetch_whdload(&self) {
        todo!()
    }
}

/// One start of a game.
pub struct Launch {
    game: Rc<Game>,
    phase: Value<LaunchPhase>,
}

impl Launch {
    pub fn game(&self) -> &Rc<Game> {
        &self.game
    }

    pub fn phase(&self) -> &Value<LaunchPhase> {
        &self.phase
    }

    pub fn hints(&self) -> Hints {
        todo!()
    }

    /// Allowed while preparing.
    pub fn cancel(&self) {
        todo!()
    }

    /// The UI has given up the display; the emulator may start.
    pub fn display_released(&self) {
        todo!()
    }
}

impl PartialEq for Launch {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

/// Whether a game can be started now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LaunchCheck {
    Ok,
    RomMissing { needed: Vec<Kickstart>, found: Vec<Kickstart> },
    FilesUnreachable,
    NoSpace { needed: u64, free: u64 },
}

/// The phases of a launch; the UI follows them.
#[derive(Clone, Debug, PartialEq)]
pub enum LaunchPhase {
    /// Progress 0–1 where known; `cancel()` is allowed.
    Preparing(Step, Option<f32>),
    /// The UI releases the display and calls `display_released()`.
    ReadyForDisplay,
    Running,
    Ended(LaunchOutcome),
}

/// What preparing does now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Step {
    Unpacking,
    GettingWhdload,
    Starting,
}

/// How a launch ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LaunchOutcome {
    Normal { play_time: Duration },
    DidNotStart { reason: StartFailure, log: Rc<[String]> },
    Crashed { log: Rc<[String]> },
    Cancelled,
}

/// What the launch screen tells about quitting and swapping disks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hints {
    pub quit_chord: (PadButton, PadButton),
    pub quit_key: &'static str,
    /// The chord for the next disk, when the game has more disks than drives.
    pub disk_swap: Option<(PadButton, PadButton)>,
}
