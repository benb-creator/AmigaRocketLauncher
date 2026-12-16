// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use arl_emulator::Emulator;
use arl_model::{Library, RomSet};
use arl_net::{Clock, Http};
use arl_observable::Turn;
use arl_platform::{AppPaths, Platform};
use serde::{Deserialize, Serialize};

use crate::{Db, Install, Jobs, Notices, Settings};

/// The world outside the logic: real, or test doubles.
#[derive(Clone)]
pub struct Environment {
    pub platform: Arc<dyn Platform>,
    pub paths: AppPaths,
    pub install: Install,
    pub http: Arc<dyn Http>,
    pub emulator: Arc<dyn Emulator>,
    pub clock: Arc<dyn Clock>,
    pub database: DatabasePlace,
    pub device: DeviceProfile,
}

impl Environment {
    pub fn native(arguments: &Arguments) -> Environment {
        todo!()
    }

    /// `FakePlatform`, `ReplayHttp`, `FakeEmulator`, an in-memory database, all folders under `home`.
    pub fn for_tests(home: &Path) -> Environment {
        todo!()
    }
}

/// What the start of the program gives the logic.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Arguments {
    /// `--home <dir>` or `ARL_HOME`: portable mode in this folder.
    pub home: Option<PathBuf>,
    /// `ARL_INSTALL`: the install tree, for development.
    pub install: Option<PathBuf>,
    /// `device.json` next to the executable.
    pub device: DeviceProfile,
}

/// Where the cache database is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DatabasePlace {
    /// `<data>/library.sqlite`.
    File(PathBuf),
    /// `/.arl/library.sqlite` on the first writable stick: the device has no writable storage.
    FirstWritableStick,
    /// In memory, for tests.
    Memory,
}

/// `device.json` (route A): display, emulator and paths for a device; every key is optional.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DeviceProfile {
    pub format: u32,
    pub display: Option<DisplayBackend>,
    pub sdl_library: Option<PathBuf>,
    pub emulator: Option<EmulatorKind>,
    pub emulator_command: Option<PathBuf>,
    pub device_class: Option<DeviceClass>,
    pub kiosk: bool,
}

/// The display backend a device profile asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DisplayBackend {
    Sdl3,
    Sdl2,
}

/// The emulator a device profile asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EmulatorKind {
    Amiberry,
    AmiberryLite,
    /// The device's own emulator.
    Device,
}

/// How much memory and screen a device has; sets texture budgets, thumbnail size and worker counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DeviceClass {
    Small,
    Standard,
    Large,
}

/// What every service gets. Built once in `App::new`.
#[derive(Clone)]
pub struct Context {
    pub jobs: Rc<Jobs>,
    pub turn: Rc<Turn>,
    pub notices: Rc<Notices>,
    pub settings: Rc<Settings>,
    pub library: Rc<Library>,
    pub roms: Rc<RomSet>,
    pub db: Db,
    pub environment: Environment,
}
