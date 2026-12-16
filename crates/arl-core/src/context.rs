use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use arl_emulator::{Amiberry, Emulator, FakeEmulator};
use arl_model::{GameId, Library, RomSet, VariantId};
use arl_net::{Cached, Clock, FakeClock, Http, RateLimited, ReplayHttp, SystemClock, UreqHttp};
use arl_observable::Turn;
use arl_platform::{AppPaths, FakePlatform, Platform, Platforms};
use arl_store::pegasus::PegasusFiles;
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
        let platform = Platforms::native();
        let program = std::env::current_exe().unwrap_or_default();
        let portable = AppPaths::portable_home(arguments.home.as_deref(), &program);
        let paths = platform.paths(portable.as_deref());
        let install = Install::locate(arguments.install.as_deref());
        let clock: Arc<dyn Clock> = Arc::new(SystemClock::new());
        let ureq = UreqHttp::new(clock.clone());
        let rate_limited = RateLimited::new(ureq, clock.clone(), |host, wait| {
            log::debug!("{host} is asked again in {} ms", wait.as_millis())
        });
        let http = Arc::new(Cached::new(rate_limited, paths.cache.join("http")));
        // Without a bundled one, Amiberry is looked for on the search path.
        let emulator_program = arguments
            .device
            .emulator_command
            .clone()
            .or_else(|| install.emulator())
            .unwrap_or_else(|| PathBuf::from("amiberry"));
        let emulator = Arc::new(Amiberry::new(emulator_program, paths.data.join("amiberry")));
        let database = match fs::create_dir_all(&paths.data) {
            Ok(()) => DatabasePlace::File(paths.data.join("library.sqlite")),
            Err(error) => {
                log::warn!(
                    "{} is not writable ({error}); the database goes on a stick",
                    paths.data.display()
                );
                DatabasePlace::FirstWritableStick
            }
        };
        Environment {
            platform,
            paths,
            install,
            http,
            emulator,
            clock,
            database,
            device: arguments.device.clone(),
        }
    }

    /// `FakePlatform`, `ReplayHttp` with the answers in `<home>/http`, `FakeEmulator`, a `FakeClock`, an
    /// in-memory database, all folders under `home`; the install is the repository with `assets/` as data.
    pub fn for_tests(home: &Path) -> Environment {
        let platform = Arc::new(FakePlatform::new(home));
        let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        Environment {
            paths: platform.paths(Some(home)),
            platform,
            install: Install {
                data: repository.join("assets"),
                root: repository,
            },
            http: Arc::new(ReplayHttp::new(home.join("http"))),
            emulator: Arc::new(FakeEmulator::new()),
            // 2026-01-01.
            clock: Arc::new(FakeClock::new(1_767_225_600)),
            database: DatabasePlace::Memory,
            device: DeviceProfile::default(),
        }
    }

    /// The user's gamepad mappings, read after the install's (`Install::gamepad_mappings`) so that its lines win;
    /// Remap writes them.
    pub fn user_mappings(&self) -> PathBuf {
        self.paths.config.join("gamecontrollerdb.txt")
    }

    /// From the device profile, else by memory: small below 1.5 GB. Large depends on the screen; the UI decides it.
    pub fn device_class(&self) -> DeviceClass {
        const SMALL_BELOW_MB: u32 = 1536;
        self.device
            .device_class
            .unwrap_or_else(|| match self.platform.memory_mb() {
                memory if memory > 0 && memory < SMALL_BELOW_MB => DeviceClass::Small,
                _ => DeviceClass::Standard,
            })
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
    pub(crate) ids: Rc<Ids>,
    /// Every write of a Pegasus file goes through it, from any lane.
    pub(crate) pegasus: Arc<PegasusFiles>,
}

impl Context {
    /// The shared parts with the stored settings; the database is not open yet.
    pub fn new(environment: Environment) -> Context {
        let turn = Turn::new();
        let jobs = Jobs::new(&environment);
        let notices = Notices::new();
        Context {
            settings: Settings::open(
                &environment.paths,
                environment.platform.capabilities().kiosk,
                &turn,
                &jobs,
                &notices,
            ),
            library: Library::new(&turn),
            notices,
            roms: RomSet::new(),
            db: Db::new(&jobs),
            ids: Rc::new(Ids {
                game: Cell::new(1),
                variant: Cell::new(1),
            }),
            pegasus: Arc::default(),
            jobs,
            turn,
            environment,
        }
    }
}

/// The ids of new games and variants. The sync of local sources and the online service both make
/// rows on the main thread; one counter keeps their ids apart.
pub(crate) struct Ids {
    game: Cell<u32>,
    variant: Cell<u32>,
}

impl Ids {
    /// Counts on from the database's next ids, never back: a database opened later (on a stick)
    /// must not reuse the ids of games made before.
    pub(crate) fn count_from(&self, (game, variant): (GameId, VariantId)) {
        self.game.set(self.game.get().max(game.0));
        self.variant.set(self.variant.get().max(variant.0));
    }

    pub(crate) fn game(&self) -> GameId {
        GameId(self.game.replace(self.game.get() + 1))
    }

    pub(crate) fn variant(&self) -> VariantId {
        VariantId(self.variant.replace(self.variant.get() + 1))
    }
}

/// A folder for one test under the system's temporary folder; removed with the value.
#[cfg(test)]
pub(crate) struct TestHome(PathBuf);

#[cfg(test)]
impl TestHome {
    pub(crate) fn new(name: &str) -> TestHome {
        let path = std::env::temp_dir().join(format!("arl-core-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("the test folder can be created");
        TestHome(path)
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

#[cfg(test)]
impl Drop for TestHome {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_environment_keeps_everything_under_home() {
        let home = Path::new("/nowhere/arl");
        let environment = Environment::for_tests(home);
        let paths = &environment.paths;
        for folder in [&paths.config, &paths.data, &paths.cache, &paths.log] {
            assert!(folder.starts_with(home));
        }
        assert_eq!(environment.database, DatabasePlace::Memory);
        assert!(environment.install.data.join("fonts").is_dir());
    }

    #[test]
    fn device_class_comes_from_the_profile_or_the_memory() {
        let platform = Arc::new(FakePlatform::new(Path::new("/nowhere")));
        let mut environment = Environment {
            platform: platform.clone(),
            ..Environment::for_tests(Path::new("/nowhere"))
        };
        assert_eq!(environment.device_class(), DeviceClass::Standard);
        platform.set_memory_mb(1024);
        assert_eq!(environment.device_class(), DeviceClass::Small);
        platform.set_memory_mb(0);
        assert_eq!(environment.device_class(), DeviceClass::Standard);
        environment.device.device_class = Some(DeviceClass::Large);
        assert_eq!(environment.device_class(), DeviceClass::Large);
    }

    #[test]
    fn context_starts_with_the_stored_settings() {
        let home = TestHome::new("context");
        let environment = Environment::for_tests(home.path());
        fs::create_dir_all(&environment.paths.config).unwrap();
        fs::write(
            environment.paths.config.join("settings.json"),
            r#"{"format": 1, "settings": {"screen.sounds": "off"}}"#,
        )
        .unwrap();
        let context = Context::new(environment);
        assert!(!context.settings.screen.sounds.value().get());
        assert!(context.settings.screen.hints.value().get());
    }
}
