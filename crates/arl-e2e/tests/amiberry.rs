//! The user's Kickstart ROMs found and identified, and a public-domain game started through the
//! launcher in Amiberry, run, quit through Amiberry's IPC socket and recorded as played.
//!
//! Places, each overridden by an environment variable: the ROMs (`ARL_ROMS`, read in place, never
//! copied), Amiberry 8.5 (`ARL_AMIBERRY`), a game ZIP with one ADF (`ARL_PD_GAME`). Amiberry runs
//! with SDL's offscreen video and dummy audio unless `SDL_VIDEODRIVER` is set.

use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use arl_core::{App, DatabasePlace, Environment, LaunchCheck, LaunchOutcome, LaunchPhase, Startup};
use arl_emulator::{
    Amiberry, Emulator, LaunchMedia, LaunchPlan, RunOutcome, SaveFolders, StartFailure,
};
use arl_model::{
    AmigaModel, Game, GameId, KickstartVersion, MachineProfile, SourceKind, SourceState, VariantId,
};
use arl_observable::List;
use arl_platform::FakePlatform;

/// A folder that exists, from the variable or else the default.
fn place(variable: &str, default: &str) -> Option<PathBuf> {
    let path = std::env::var_os(variable).map_or_else(|| PathBuf::from(default), PathBuf::from);
    path.exists().then_some(path)
}

fn roms() -> Option<PathBuf> {
    place("ARL_ROMS", "/workspace/arl-roms").filter(|folder| folder.join("rom.key").is_file())
}

fn amiberry() -> Option<PathBuf> {
    place("ARL_AMIBERRY", "/workspace/arl-cache/amiberry/amiberry.sh")
}

/// Aardvarks, public domain, from Amigaland's PD section.
fn pd_game() -> Option<PathBuf> {
    place(
        "ARL_PD_GAME",
        "/workspace/arl-cache/research-online/dl-amigaland/aardvarks.zip",
    )
}

/// Amiberry listens on one IPC socket (`/tmp/amiberry.sock`): one runs at a time.
static AMIBERRY: Mutex<()> = Mutex::new(());

fn skip(what: &str) {
    eprintln!("skipped: {what} not found");
}

/// A folder for one test; removed with the value.
struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Home {
        let path = std::env::temp_dir().join(format!("arl-e2e-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Home(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    /// Amiberry without a window or sound, unless the caller chose an SDL video driver.
    fn headless(&self, amiberry: &Path) -> PathBuf {
        let script = self.0.join("amiberry.sh");
        fs::write(
            &script,
            format!(
                "#!/bin/sh\n\
                 : \"${{SDL_VIDEODRIVER:=offscreen}}\" \"${{SDL_AUDIODRIVER:=dummy}}\"\n\
                 export SDL_VIDEODRIVER SDL_AUDIODRIVER\n\
                 exec '{}' \"$@\"\n",
                amiberry.display()
            ),
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        }
        script
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Pumps until `done` holds; fails after `patience`.
fn pump_until(app: &App, patience: Duration, done: impl Fn() -> bool) {
    let deadline = Instant::now() + patience;
    while !done() {
        assert!(Instant::now() < deadline, "timed out");
        app.wait(Some(Duration::from_millis(20)));
        app.pump(Duration::from_millis(50));
    }
}

#[test]
#[ignore = "needs the user's ROMs"]
fn the_users_kickstarts_are_found_and_identified() {
    let Some(folder) = roms() else {
        return skip("ROMs");
    };
    let home = Home::new("roms");
    let platform = Arc::new(FakePlatform::new(home.path()));
    platform.set_rom_folders(vec![folder.clone()]);
    let app = App::new(Environment {
        platform,
        ..Environment::for_tests(home.path())
    });
    let set = app.roms().set().clone();
    pump_until(&app, Duration::from_secs(30), || {
        app.startup().get() == Startup::Ready
            && !app.roms().scanning().get()
            && !set.list().is_empty()
    });

    let found = set.list().snapshot();
    use AmigaModel::{A500, A600, A1200, A4000, Cd32};
    use KickstartVersion::{V1_3, V3_0, V3_1};
    let expected = [
        ("amiga-os-130.rom", V1_3, A500),
        ("amiga-os-300-a1200.rom", V3_0, A1200),
        ("amiga-os-300-a4000.rom", V3_0, A4000),
        ("amiga-os-310-a600.rom", V3_1, A600),
        ("amiga-os-310-a1200.rom", V3_1, A1200),
        ("amiga-os-310-a4000.rom", V3_1, A4000),
        ("amiga-os-310-cd32.rom", V3_1, Cd32),
    ];
    for (name, version, model) in expected {
        if !folder.join(name).is_file() {
            continue;
        }
        let rom = found
            .iter()
            .find(|rom| rom.path.file_name().is_some_and(|file| file == name))
            .unwrap_or_else(|| panic!("{name} was not found"));
        assert_eq!(rom.identity.kickstart.version, version, "{name}");
        assert!(rom.identity.models.contains(&model), "{name}");
        assert!(rom.encoded, "{name} is decoded with rom.key");
        assert!(rom.path.starts_with(&folder), "{name} is used in place");
    }
    // Each machine the launcher starts most often finds its Kickstart.
    for profile in [
        MachineProfile::A500,
        MachineProfile::A1200,
    ] {
        assert!(set.best_for(&profile.machine()).is_some(), "{profile:?}");
    }
    app.shutdown();
}

/// One run of the program over the home: the user's ROMs on this device, the stick, Amiberry, a
/// database file.
fn start(home: &Home, roms: &Path, stick: &Path, program: &Path) -> (Rc<App>, Arc<Amiberry>) {
    let platform = Arc::new(FakePlatform::new(home.path()));
    platform.set_rom_folders(vec![roms.to_path_buf()]);
    platform.set_volumes(vec![FakePlatform::stick(stick, "GAMES")]);
    let environment = Environment::for_tests(home.path());
    let data = environment.paths.data.clone();
    let emulator = Arc::new(Amiberry::new(program.to_path_buf(), data.join("amiberry")));
    let app = App::new(Environment {
        platform,
        emulator: emulator.clone(),
        database: DatabasePlace::File(data.join("library.sqlite")),
        ..environment
    });
    (app, emulator)
}

/// The only game, once the stick is scanned and the ROMs are found.
fn the_game(app: &App) -> Rc<Game> {
    pump_until(app, Duration::from_secs(60), || {
        let sources = app.sources().list().snapshot();
        let stick = sources
            .iter()
            .find(|source| *source.kind() == SourceKind::Stick);
        app.startup().get() == Startup::Ready
            && stick.is_some_and(|stick| stick.state() == SourceState::Ready)
            && !app.roms().scanning().get()
            && app.library().games().len() == 1
    });
    app.library().games().get(0).unwrap()
}

#[test]
#[ignore = "needs Amiberry, the user's ROMs and a public-domain game"]
fn a_game_starts_in_amiberry_runs_and_quits_through_ipc() {
    const RUN: Duration = Duration::from_secs(10);
    let (Some(roms), Some(amiberry), Some(game)) = (roms(), amiberry(), pd_game()) else {
        return skip("Amiberry, the ROMs or the game");
    };
    let _alone = AMIBERRY.lock().unwrap_or_else(PoisonError::into_inner);
    let home = Home::new("launch");
    let stick = home.path().join("stick");
    fs::create_dir_all(stick.join("Games")).unwrap();
    fs::copy(&game, stick.join("Games").join(game.file_name().unwrap())).unwrap();
    let program = home.headless(&amiberry);

    let (app, emulator) = start(&home, &roms, &stick, &program);
    let game = the_game(&app);
    assert_eq!(app.launcher().check(&game), LaunchCheck::Ok);
    let launch = app.launcher().play(&game);
    pump_until(&app, Duration::from_secs(30), || {
        launch.phase().get() == LaunchPhase::ReadyForDisplay
    });
    launch.display_released();
    assert_eq!(launch.phase().get(), LaunchPhase::Running);
    // Amiberry runs: its job does not end by itself.
    let quit = Instant::now() + RUN;
    pump_until(&app, RUN * 2, || Instant::now() > quit);
    assert_eq!(launch.phase().get(), LaunchPhase::Running);
    emulator.stop();
    pump_until(&app, Duration::from_secs(20), || {
        matches!(launch.phase().get(), LaunchPhase::Ended(_))
    });
    let LaunchPhase::Ended(outcome) = launch.phase().get() else {
        unreachable!()
    };
    assert!(
        matches!(outcome, LaunchOutcome::Normal { play_time } if play_time >= RUN),
        "{outcome:?}"
    );
    assert_eq!(game.play_count(), 1);
    assert!(game.last_played().is_some());

    // The start's ROM folder links to the Kickstart and to rom.key, where they are.
    let links = home.path().join("data/amiberry/ROMs");
    let target = |name: &str| fs::read_link(links.join(name)).ok();
    assert_eq!(target("rom.key"), Some(roms.join("rom.key")));
    assert_eq!(
        target("amiga-os-130.rom"),
        Some(roms.join("amiga-os-130.rom"))
    );
    drop((launch, game));
    app.shutdown();
    drop(app);

    // The next run knows that the game was played.
    let (app, _) = start(&home, &roms, &stick, &program);
    let game = the_game(&app);
    assert_eq!(game.play_count(), 1);
    app.shutdown();
}

#[test]
#[ignore = "needs Amiberry, the user's ROMs and a public-domain game"]
fn amiberry_reads_a_linked_kickstart_with_a_linked_key() {
    let (Some(roms), Some(amiberry), Some(game)) = (roms(), amiberry(), pd_game()) else {
        return skip("Amiberry, the ROMs or the game");
    };
    let _alone = AMIBERRY.lock().unwrap_or_else(PoisonError::into_inner);
    let home = Home::new("links");
    // As the launcher fills Amiberry's ROM folder, under another name.
    let links = home.path().join("roms");
    fs::create_dir_all(&links).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        symlink(roms.join("amiga-os-130.rom"), links.join("kick34005.A500")).unwrap();
        symlink(roms.join("rom.key"), links.join("rom.key")).unwrap();
    }
    let saves = home.path().join("saves");
    let plan = LaunchPlan {
        game: GameId(1),
        variant: VariantId(1),
        machine: MachineProfile::A500.machine(),
        roms: vec![links.join("kick34005.A500")],
        rom_folder: links.clone(),
        media: LaunchMedia::Floppies {
            drives: vec![game.join("aardvarks.adf")],
            swapper: Vec::new(),
        },
        overrides: Vec::new(),
        saves: SaveFolders {
            whdload: saves.join("whdload"),
            states: saves.join("states"),
            screenshots: saves.join("screenshots"),
            configs: saves.join("conf"),
            disks: saves.join("disks"),
        },
        needs_whdload: false,
        amiga_drawer: None,
    };
    let emulator = Arc::new(Amiberry::new(
        home.headless(&amiberry),
        home.path().join("amiberry"),
    ));
    let command = emulator.command(&plan);
    let run = thread::spawn({
        let emulator = emulator.clone();
        move || emulator.run(&command)
    });
    thread::sleep(Duration::from_secs(8));
    emulator.stop();
    match run.join().unwrap() {
        RunOutcome::Normal { .. } => {}
        RunOutcome::DidNotStart {
            reason: StartFailure::RomRejected,
            log,
        } => panic!("the linked Kickstart was not read: {log:#?}"),
        outcome => panic!("{outcome:?}"),
    }
}
