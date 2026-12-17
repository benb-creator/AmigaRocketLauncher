//! The user's Kickstart ROMs found and identified, and a public-domain game started through the
//! launcher in Amiberry, run, quit through Amiberry's IPC socket and recorded as played; WHDLoad
//! games started with the user's encoded Kickstarts.
//!
//! Places, each overridden by an environment variable: the ROMs (`ARL_ROMS`, read in place, never
//! copied), Amiberry 8.5 (`ARL_AMIBERRY`), a game ZIP with one ADF (`ARL_PD_GAME`), WHDLoad's files
//! from an earlier `amiberry --download-whdboot` (`ARL_WHDBOOT`; else the launcher fetches them), a
//! freeware WHDLoad game with its data (`ARL_WHDLOAD_GAME`).
//! Amiberry runs with SDL's offscreen video and dummy audio unless `SDL_VIDEODRIVER` is set.

use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use arl_core::{
    App, DatabasePlace, Environment, Launch, LaunchCheck, LaunchOutcome, LaunchPhase, Startup,
};
use arl_emulator::{
    Amiberry, Emulator, GameScreen, LaunchMedia, LaunchPlan, RunOutcome, SaveFolders,
    StartFailure,
};
use arl_model::{
    AmigaModel, Game, GameId, KickstartVersion, MachineProfile, SourceKind, SourceState, VariantId,
};
use arl_observable::List;
use arl_platform::FakePlatform;
use arl_testkit::{LhaBuilder, SlaveBuilder};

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

/// Trap Runner (Retroguru, 2019): StingRay's WHDLoad install from whdload.de with the disk image the
/// authors give away (`disk.1`), packed as one `.lha`; `SOURCE.txt` beside it says where from.
fn whdload_game() -> Option<PathBuf> {
    place(
        "ARL_WHDLOAD_GAME",
        "/workspace/arl-cache/fixtures/whdload-free/TrapRunner.lha",
    )
}

/// WHDLoad, `host-quit`, the Kickstart relocation files and the game database, without links.
fn whdboot() -> Option<PathBuf> {
    place("ARL_WHDBOOT", "/workspace/arl-cache/amiberry/whdboot")
        .filter(|folder| folder.join("WHDLoad").is_file())
}

/// Copies the files and folders below `from` into `to`.
fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap().flatten() {
        let kind = entry.file_type().unwrap();
        let target = to.join(entry.file_name());
        if kind.is_dir() {
            copy_tree(&entry.path(), &target);
        } else if kind.is_file() {
            fs::copy(entry.path(), target).unwrap();
        }
    }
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
        self.script(&format!("exec '{}' \"$@\"", amiberry.display()))
    }

    /// As `headless`, with Amiberry's whole output also in the file `log`.
    fn logged(&self, amiberry: &Path, log: &Path) -> PathBuf {
        self.script(&format!(
            "'{}' \"$@\" 2>&1 | tee '{}'",
            amiberry.display(),
            log.display()
        ))
    }

    fn script(&self, run: &str) -> PathBuf {
        let script = self.0.join("amiberry.sh");
        fs::write(
            &script,
            format!(
                "#!/bin/sh\n\
                 : \"${{SDL_VIDEODRIVER:=offscreen}}\" \"${{SDL_AUDIODRIVER:=dummy}}\"\n\
                 export SDL_VIDEODRIVER SDL_AUDIODRIVER\n\
                 {run}\n"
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
    for profile in [MachineProfile::A500, MachineProfile::A1200] {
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
    // The stick has no marker of ARL: scanned as on a kiosk.
    app.settings().library.all_sticks.set(true);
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
    launch.display_released(Vec::new());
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

/// A WHDLoad start through the launcher, until the display is released: `package` on a stick,
/// WHDLoad from `whdboot()` if kept, Amiberry's whole output in `log`.
struct WhdloadStart {
    app: Rc<App>,
    emulator: Arc<Amiberry>,
    launch: Rc<Launch>,
    log: PathBuf,
}

impl WhdloadStart {
    fn new(home: &Home, roms: &Path, amiberry: &Path, name: &str, package: &[u8]) -> WhdloadStart {
        let stick = home.path().join("stick");
        fs::create_dir_all(stick.join("Games")).unwrap();
        fs::write(stick.join("Games").join(name), package).unwrap();
        if let Some(whdboot) = whdboot() {
            copy_tree(&whdboot, &home.path().join("data/amiberry/whdboot"));
        }
        let log = home.path().join("amiberry.log");
        let program = home.logged(amiberry, &log);
        let (app, emulator) = start(home, roms, &stick, &program);
        let game = the_game(&app);
        assert_eq!(app.launcher().check(&game), LaunchCheck::Ok);
        let launch = app.launcher().play(&game);
        pump_until(&app, Duration::from_secs(120), || {
            launch.phase().get() == LaunchPhase::ReadyForDisplay
        });
        launch.display_released(Vec::new());
        WhdloadStart {
            app,
            emulator,
            launch,
            log,
        }
    }

    fn output(&self) -> String {
        fs::read_to_string(&self.log).unwrap_or_default()
    }

    fn running(&self) -> bool {
        self.launch.phase().get() == LaunchPhase::Running
    }

    /// Pumps until `done` holds, the launch ends or `patience` is over.
    fn wait(&self, patience: Duration, done: impl Fn() -> bool) {
        let deadline = Instant::now() + patience;
        pump_until(&self.app, patience * 2, || {
            done() || !self.running() || Instant::now() > deadline
        });
    }

    /// Quits Amiberry through IPC; the outcome.
    fn stop(self) -> LaunchOutcome {
        self.emulator.stop();
        pump_until(&self.app, Duration::from_secs(20), || {
            matches!(self.launch.phase().get(), LaunchPhase::Ended(_))
        });
        let LaunchPhase::Ended(outcome) = self.launch.phase().get() else {
            unreachable!()
        };
        drop(self.launch);
        self.app.shutdown();
        outcome
    }

    /// Asks Amiberry, through the IPC socket its log names, for a screenshot in `file`; the
    /// number of colours in it.
    #[cfg(unix)]
    fn colours(&self, file: &Path) -> usize {
        use std::collections::HashSet;
        use std::io::{Read, Write};
        use std::os::unix::net::UnixStream;

        use arl_media::{Area, Filter, Image};

        let output = self.output();
        let Some(socket) = output
            .lines()
            .find_map(|line| line.strip_prefix("IPC: Listening on "))
        else {
            return 0;
        };
        let taken = UnixStream::connect(socket.trim()).and_then(|mut stream| {
            stream.set_read_timeout(Some(Duration::from_secs(5)))?;
            writeln!(stream, "SCREENSHOT\t{}", file.display())?;
            let mut answer = [0; 2];
            stream.read_exact(&mut answer)?;
            Ok(&answer == b"OK")
        });
        if !matches!(taken, Ok(true)) {
            return 0;
        }
        let bytes = fs::read(file).unwrap();
        let image = Image::read(&bytes).unwrap();
        let (width, height) = (image.width(), image.height());
        let bitmap = image
            .decode(Area::whole(width, height), width, height, Filter::Sharp)
            .unwrap();
        let colours: HashSet<&[u8]> = bitmap.pixels.chunks(4).collect();
        colours.len()
    }
}

/// A slave that WHDLoad gives Kickstart 1.3 (34.5 with its CRC-16, as slaves give it) and that then
/// writes 0x1234 to `SERPER`, which Amiberry logs as "SERIAL: period=4660", and loops. WHDLoad loads
/// `Devs:Kickstarts/kick<ws_kickname>` first and retries for ever when it cannot.
fn kickstart_slave() -> Vec<u8> {
    let mut slave = SlaveBuilder::new()
        .name("Nu")
        .kickstart("34005.A500", 262_144, 0xF9E3)
        .build();
    // The structure starts at 0x20. `ws_ExpMem` (0x40): room for the Kickstart.
    slave[0x40..0x44].copy_from_slice(&0x8_0000u32.to_be_bytes());
    // The loader behind the strings, before HUNK_END: `move.w #$1234,$dff032`, `bra.s *`, padding.
    let end = slave.len() - 4;
    let loader = u16::try_from(end - 0x20).unwrap();
    slave[0x38..0x3A].copy_from_slice(&loader.to_be_bytes());
    let code = [
        0x33, 0xFC, 0x12, 0x34, 0x00, 0xDF, 0xF0, 0x32, 0x60, 0xFE, 0, 0,
    ];
    slave.splice(end..end, code);
    // The hunk's size in longs, in HUNK_HEADER and HUNK_CODE.
    for at in [20, 28] {
        let longs = u32::from_be_bytes(slave[at..at + 4].try_into().unwrap()) + 3;
        slave[at..at + 4].copy_from_slice(&longs.to_be_bytes());
    }
    slave
}

#[test]
#[ignore = "needs Amiberry and the user's ROMs; WHDLoad or the network"]
fn a_whdload_game_starts_with_the_users_kickstarts() {
    const CALLED: &str = "SERIAL: period=4660/";
    let (Some(roms), Some(amiberry)) = (roms(), amiberry()) else {
        return skip("Amiberry or the ROMs");
    };
    if !["amiga-os-130.rom", "amiga-os-310-a1200.rom"]
        .iter()
        .all(|name| roms.join(name).is_file())
    {
        return skip("Kickstart 1.3 and 3.1 (A1200)");
    }
    let _alone = AMIBERRY.lock().unwrap_or_else(PoisonError::into_inner);
    let home = Home::new("whdload");
    let package = LhaBuilder::new()
        .add_file("Nu/Nu.slave", &kickstart_slave())
        .build();
    let start = WhdloadStart::new(&home, &roms, &amiberry, "Nu.lha", &package);
    start.wait(Duration::from_secs(60), || start.output().contains(CALLED));
    let running = start.running();
    let output = start.output();
    let outcome = start.stop();
    assert!(
        output.contains(CALLED),
        "WHDLoad did not call the slave:\n{output}"
    );
    assert!(running);
    assert!(
        matches!(outcome, LaunchOutcome::Normal { .. }),
        "{outcome:?}"
    );

    // The machine runs the Kickstart of the plan, not WHDBooter's first choice (3.0) or AROS.
    assert!(
        output.contains("Known ROM 'KS ROM v3.1 (A1200)' loaded"),
        "{output}"
    );
    // WHDBooter linked the Kickstarts from Amiberry's scan of the ROM folder, which decoded them with
    // the key; WHDLoad decoded 1.3 with the key linked beside it.
    let kickstarts = home
        .path()
        .join("data/amiberry/whdboot/save-data/Kickstarts");
    let target = |name: &str| fs::read_link(kickstarts.join(name)).ok();
    assert_eq!(
        target("kick34005.A500"),
        Some(roms.join("amiga-os-130.rom"))
    );
    assert_eq!(
        target("kick40068.A1200"),
        Some(roms.join("amiga-os-310-a1200.rom"))
    );
    assert!(fs::read(kickstarts.join("rom.key")).is_ok());
}

#[cfg(unix)]
#[test]
#[ignore = "needs Amiberry, the user's ROMs and a freeware WHDLoad game; WHDLoad or the network"]
fn a_freeware_whdload_game_shows_its_title() {
    let (Some(roms), Some(amiberry), Some(game)) = (roms(), amiberry(), whdload_game()) else {
        return skip("Amiberry, the ROMs or the WHDLoad game");
    };
    let _alone = AMIBERRY.lock().unwrap_or_else(PoisonError::into_inner);
    let home = Home::new("whdload-game");
    let name = game.file_name().unwrap().to_string_lossy().into_owned();
    let start = WhdloadStart::new(&home, &roms, &amiberry, &name, &fs::read(&game).unwrap());
    // The CLI that runs WHDLoad, and any message of WHDLoad, has four colours; the title has many.
    let shot = home.path().join("screen.png");
    start.wait(Duration::from_secs(60), || {
        thread::sleep(Duration::from_secs(2));
        start.colours(&shot) > 16
    });
    let colours = start.colours(&shot);
    let output = start.output();
    let outcome = start.stop();
    assert!(colours > 16, "{colours} colours on the screen:\n{output}");
    assert!(
        matches!(outcome, LaunchOutcome::Normal { .. }),
        "{outcome:?}"
    );
    assert!(
        output.contains("Known ROM 'KS ROM v3.1 (A1200)' loaded"),
        "{output}"
    );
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
        pads: Vec::new(),
        controls: Vec::new(),
        screen: GameScreen::Window,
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
