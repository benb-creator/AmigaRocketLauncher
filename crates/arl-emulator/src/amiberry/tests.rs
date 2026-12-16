//! Process supervision, outcomes, IPC, probe and WHDLoad fetch with stand-in shell scripts.

use std::cell::RefCell;
use std::ffi::OsString;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::sync::{Arc, RwLock, RwLockReadGuard};
use std::thread;

use arl_model::MachineProfile;

use super::*;
use crate::{LaunchMedia, SaveFolders};

/// A temporary folder, removed at the end of the test.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let path = std::env::temp_dir().join(format!("arl-emulator-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Folder(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Amiberry with its home in `folder` and an early limit short enough for quick tests.
fn amiberry(folder: &Folder, program: PathBuf) -> Amiberry {
    let mut amiberry = Amiberry::new(program, folder.0.join("home"));
    amiberry.early = Duration::from_millis(500);
    amiberry
}

/// A process started while another thread writes a script keeps the script open for writing until
/// it runs its own program, and the script cannot be run meanwhile ("text file busy"). So scripts are
/// written alone, and tests hold `starting()` while they start processes.
static SCRIPTS: RwLock<()> = RwLock::new(());

fn starting() -> RwLockReadGuard<'static, ()> {
    SCRIPTS.read().unwrap_or_else(PoisonError::into_inner)
}

/// A stand-in for the Amiberry program.
fn stand_in(folder: &Folder, name: &str, script: &str) -> PathBuf {
    let _writing = SCRIPTS.write().unwrap_or_else(PoisonError::into_inner);
    let path = folder.0.join(name);
    fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

/// A command line that runs a shell script; `arguments` become `$0`, `$1` …
fn shell(script: &str, arguments: &[&str]) -> CommandLine {
    CommandLine {
        program: PathBuf::from("/bin/sh"),
        arguments: ["-c", script]
            .iter()
            .chain(arguments)
            .map(OsString::from)
            .collect(),
        environment: Vec::new(),
        folders: Vec::new(),
        files: Vec::new(),
    }
}

#[test]
fn run_that_lasts_ends_normally() {
    let folder = Folder::new("normal");
    let _starting = starting();
    let outcome = amiberry(&folder, PathBuf::new()).run(&shell("echo started; sleep 0.7", &[]));
    match outcome {
        RunOutcome::Normal { play_time } => assert!(play_time >= Duration::from_millis(700)),
        other => panic!("{other:?}"),
    }
}

#[test]
fn early_end_did_not_start() {
    let folder = Folder::new("early");
    let _starting = starting();
    let outcome = amiberry(&folder, PathBuf::new()).run(&shell("echo started", &[]));
    assert_eq!(
        outcome,
        RunOutcome::DidNotStart {
            reason: StartFailure::EndedEarly { code: Some(0) },
            log: vec!["started".to_string()],
        }
    );
}

#[test]
fn known_lines_name_the_failure_however_long_it_ran() {
    let folder = Folder::new("known");
    let _starting = starting();
    let amiberry = amiberry(&folder, PathBuf::new());
    let cases = [
        (
            "echo 'WHDBooter - WHDLoad is not installed.'; echo 'WHDLoad by Bert Jahn comes from whdload.de.'",
            StartFailure::WhdloadMissing,
        ),
        (
            "echo 'WHDBooter - WARNING: No slave file found (not in XML database and no .slave in archive)'",
            StartFailure::MediaUnreadable,
        ),
        (
            "echo 'WHDBooter - Auto-detect: failed to open archive /stick/Game.lha'",
            StartFailure::MediaUnreadable,
        ),
        (
            "echo 'ROM loader.. (<none>)'; echo \"Failed to open '/stick/Kickstarts/kick.rom'\"; echo 'ROM loader end'",
            StartFailure::RomRejected,
        ),
    ];
    for (script, reason) in cases {
        match amiberry.run(&shell(&format!("{script}; sleep 0.6"), &[])) {
            RunOutcome::DidNotStart { reason: found, log } => {
                assert_eq!(found, reason);
                assert!(!log.is_empty());
            }
            other => panic!("{script}: {other:?}"),
        }
    }
}

#[test]
fn failed_open_outside_the_rom_loader_is_no_failure() {
    let folder = Folder::new("open");
    let _starting = starting();
    let script = "echo 'ROM loader.. (<none>)'; echo 'ROM loader end'; \
                  echo \"Failed to open '/data/whdboot/game-data/whdload_db.xml'\"; sleep 0.7";
    let outcome = amiberry(&folder, PathBuf::new()).run(&shell(script, &[]));
    assert!(matches!(outcome, RunOutcome::Normal { .. }), "{outcome:?}");
}

#[test]
fn signal_or_error_code_after_the_start_is_a_crash() {
    let folder = Folder::new("crash");
    let _starting = starting();
    let amiberry = amiberry(&folder, PathBuf::new());
    for script in [
        "echo running; sleep 0.6; kill -SEGV $$",
        "echo running; sleep 0.6; exit 3",
    ] {
        match amiberry.run(&shell(script, &[])) {
            RunOutcome::Crashed { log } => assert_eq!(log, ["running"]),
            other => panic!("{script}: {other:?}"),
        }
    }
}

#[test]
fn log_keeps_the_last_200_lines_of_both_streams() {
    let folder = Folder::new("tail");
    let _starting = starting();
    let amiberry = amiberry(&folder, PathBuf::new());
    let script = "i=0; while [ $i -lt 500 ]; do echo \"line $i\"; i=$((i+1)); done";
    let RunOutcome::DidNotStart { log, .. } = amiberry.run(&shell(script, &[])) else {
        panic!("ended early");
    };
    assert_eq!(log.len(), 200);
    assert_eq!(
        (log[0].as_str(), log[199].as_str()),
        ("line 300", "line 499")
    );

    let RunOutcome::DidNotStart { log, .. } =
        amiberry.run(&shell("echo to-err >&2; echo to-out", &[]))
    else {
        panic!("ended early");
    };
    assert!(log.contains(&"to-err".to_string()) && log.contains(&"to-out".to_string()));
}

#[test]
fn missing_program_or_unwritable_file_is_not_launched() {
    let folder = Folder::new("missing");
    let _starting = starting();
    let amiberry = amiberry(&folder, PathBuf::new());
    let mut missing = shell("", &[]);
    missing.program = folder.0.join("no-such-program");
    assert!(matches!(
        amiberry.run(&missing),
        RunOutcome::DidNotStart {
            reason: StartFailure::NotLaunched(_),
            ..
        }
    ));

    fs::write(folder.0.join("file"), "").unwrap();
    let mut unwritable = shell("echo started", &[]);
    unwritable.files = vec![(folder.0.join("file/amiberry.conf"), String::new())];
    match amiberry.run(&unwritable) {
        RunOutcome::DidNotStart {
            reason: StartFailure::NotLaunched(reason),
            log,
        } => assert!(
            reason.contains("file/amiberry.conf") && log.is_empty(),
            "{reason}"
        ),
        other => panic!("{other:?}"),
    }
}

#[test]
fn folders_and_files_exist_before_the_start() {
    let folder = Folder::new("prepare");
    let _starting = starting();
    let conf = folder.0.join("home/amiberry.conf");
    let saves = folder.0.join("saves/whdload");
    let mut command = shell(
        "cat \"$0\"; test -d \"$1\" && echo folder-ready",
        &[conf.to_str().unwrap(), saves.to_str().unwrap()],
    );
    command.folders = vec![saves.clone()];
    command.files = vec![(conf, "update_check=0\n".to_string())];
    let RunOutcome::DidNotStart { log, .. } = amiberry(&folder, PathBuf::new()).run(&command)
    else {
        panic!("ended early");
    };
    assert_eq!(log, ["update_check=0", "folder-ready"]);
}

#[test]
fn game_command_reaches_the_program_with_environment_and_configuration() {
    let folder = Folder::new("game");
    let program = stand_in(
        &folder,
        "amiberry",
        "seen=\"$AMIBERRY_HOME_DIR/seen\"\n\
         printf '%s\\n' \"$@\" > \"$seen\"\n\
         echo \"saves=$WHDBOOT_SAVE_DATA\" >> \"$seen\"\n\
         grep '^rom_path=' \"${2#amiberry_config=}\" >> \"$seen\"",
    );
    let _starting = starting();
    let amiberry = amiberry(&folder, program);
    let stick = folder.0.join("stick");
    let mut plan = crate::sample::plan(
        MachineProfile::A1200.machine(),
        LaunchMedia::Whdload(PathBuf::from("/stick/Games/Turrican.lha")),
    );
    plan.saves = SaveFolders {
        whdload: stick.join("whdload"),
        states: stick.join("states"),
        screenshots: stick.join("screenshots"),
        configs: stick.join("conf"),
        disks: stick.join("disks"),
    };
    let command = amiberry.command(&plan);
    amiberry.run(&command);
    let seen = fs::read_to_string(folder.0.join("home/seen")).unwrap();
    let expected: Vec<String> = command
        .arguments
        .iter()
        .map(|argument| argument.to_str().unwrap().to_string())
        .chain([
            format!("saves={}", stick.join("whdload").display()),
            "rom_path=/stick/Kickstarts".to_string(),
        ])
        .collect();
    assert_eq!(seen.lines().collect::<Vec<_>>(), expected);
    assert!(stick.join("whdload/Savegames").is_dir() && stick.join("disks").is_dir());
}

#[test]
fn stop_quits_through_the_ipc_socket() {
    let folder = Folder::new("ipc");
    let _starting = starting();
    let socket = folder.0.join("ipc");
    let quit = folder.0.join("quit");
    let listener = UnixListener::bind(&socket).unwrap();
    let server = {
        let quit = quit.clone();
        thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut command = String::new();
            BufReader::new(&stream).read_line(&mut command).unwrap();
            (&stream).write_all(b"OK\n").unwrap();
            fs::write(&quit, "").unwrap();
            command
        })
    };
    let amiberry = Arc::new(amiberry(&folder, PathBuf::new()));
    let script = "echo \"IPC: Listening on $0\"; while [ ! -e \"$1\" ]; do sleep 0.02; done";
    let command = shell(script, &[socket.to_str().unwrap(), quit.to_str().unwrap()]);
    let runner = {
        let amiberry = Arc::clone(&amiberry);
        thread::spawn(move || amiberry.run(&command))
    };
    while amiberry.log().socket.is_none() {
        thread::sleep(Duration::from_millis(5));
    }
    amiberry.stop();
    assert_eq!(server.join().unwrap(), "QUIT\n");
    assert!(matches!(runner.join().unwrap(), RunOutcome::Normal { .. }));
}

#[test]
fn stop_without_socket_ends_the_program() {
    let folder = Folder::new("kill");
    let _starting = starting();
    let amiberry = Arc::new(amiberry(&folder, PathBuf::new()));
    let runner = {
        let amiberry = Arc::clone(&amiberry);
        thread::spawn(move || amiberry.run(&shell("while :; do sleep 0.02; done", &[])))
    };
    while amiberry.child().is_none() {
        thread::sleep(Duration::from_millis(5));
    }
    amiberry.stop();
    assert!(matches!(runner.join().unwrap(), RunOutcome::Normal { .. }));
}

#[test]
fn probe_accepts_8_5_and_newer() {
    let folder = Folder::new("probe");
    let probe = |name: &str, script: &str| {
        let amiberry = amiberry(&folder, stand_in(&folder, name, script));
        let _starting = starting();
        amiberry.probe()
    };
    let info = probe(
        "current",
        "echo 'Amiberry 8.5.0 (2026.10.27)'; echo 'Copyright (C) 2026'",
    )
    .unwrap();
    assert_eq!(
        (info.name.as_str(), info.version),
        ("Amiberry", Some((8, 5, 0)))
    );
    assert_eq!(
        probe("newer", "echo 'Amiberry 9.0.1 (2027.03.01)'")
            .unwrap()
            .version,
        Some((9, 0, 1))
    );
    assert!(matches!(
        probe("older", "echo 'Amiberry 7.2.1 (2025.10.01)'"),
        Err(EmulatorError::TooOld { .. })
    ));
    assert!(matches!(
        probe(
            "help",
            "echo '$VER: Amiberry v5.7.4 (2024-01-02)'; echo 'Usage:'"
        ),
        Err(EmulatorError::TooOld { .. })
    ));
    let _starting = starting();
    assert_eq!(
        amiberry(&folder, folder.0.join("no-such-program")).probe(),
        Err(EmulatorError::NotFound)
    );
}

#[test]
fn fetch_reports_steps_and_makes_whdload_ready() {
    let folder = Folder::new("fetch");
    let program = stand_in(
        &folder,
        "amiberry",
        "case \"$*\" in *--download-whdboot*) ;; *) exit 7 ;; esac\n\
         whdboot=$(sed -n 's/^whdboot_path=//p' \"${2#amiberry_config=}\")\n\
         echo \"Downloading WHDBoot runtime assets into $whdboot\"\n\
         echo \"Downloading $whdboot/WHDLoad_usr.lha.download ...\"\n\
         echo \"Downloading $whdboot/host-quit ...\"\n\
         : > \"$whdboot/WHDLoad\"",
    );
    let _starting = starting();
    let amiberry = amiberry(&folder, program);
    assert_eq!(amiberry.whdload_state(), WhdloadState::Missing);
    let reported = RefCell::new(Vec::new());
    let result = amiberry.fetch_whdload(&|progress| reported.borrow_mut().push(progress.unwrap()));
    assert_eq!(result, Ok(()));
    assert_eq!(amiberry.whdload_state(), WhdloadState::Ready);
    assert_eq!(*reported.borrow(), [0.0, 1.0 / 9.0, 2.0 / 9.0, 1.0]);
}

#[test]
fn fetch_failures_are_told_apart() {
    let folder = Folder::new("fetch-fail");
    let fetch = |name: &str, script: &str| {
        let amiberry = amiberry(&folder, stand_in(&folder, name, script));
        let _starting = starting();
        amiberry.fetch_whdload(&|_| {})
    };
    assert_eq!(
        fetch(
            "offline",
            "echo \"Download failed: Couldn't connect to server (URL: https://whdload.de/whdload/WHDLoad_usr.lha)\"; exit 1"
        ),
        Err(WhdloadFailure::Offline)
    );
    match fetch(
        "refused",
        "echo 'Download failed: HTTP response code said error (URL: https://whdload.de/x)'; exit 1",
    ) {
        Err(WhdloadFailure::DownloadFailed(reason)) => {
            assert!(reason.contains("HTTP response"), "{reason}")
        }
        other => panic!("{other:?}"),
    }
    match fetch("silent", "exit 1") {
        Err(WhdloadFailure::DownloadFailed(reason)) => assert!(reason.contains('1'), "{reason}"),
        other => panic!("{other:?}"),
    }

    fs::write(folder.0.join("file"), "").unwrap();
    let unwritable = Amiberry::new(PathBuf::from("/bin/true"), folder.0.join("file/home"));
    assert!(matches!(
        unwritable.fetch_whdload(&|_| {}),
        Err(WhdloadFailure::NotWritable(_))
    ));
}
