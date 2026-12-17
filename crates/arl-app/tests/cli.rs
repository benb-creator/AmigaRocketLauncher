//! The binary on the command line, with a home folder of its own.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

/// A home folder for one test; removed with the value.
struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Home {
        let path = std::env::temp_dir().join(format!("arl-cli-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        Home(path)
    }

    fn arl(&self, arguments: &[&str]) -> Output {
        self.command(arguments).output().expect("arl runs")
    }

    fn command(&self, arguments: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_arl"));
        command
            .arg("--home")
            .arg(&self.0)
            .args(arguments)
            .env_remove("ARL_HOME")
            .env_remove("ARL_INSTALL");
        command
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn help_names_the_commands() {
    let output = Home::new("help").arl(&["--help"]);
    assert!(output.status.success());
    let help = text(&output.stdout);
    for command in ["scan", "list", "play <game>", "--home"] {
        assert!(help.contains(command), "{command} missing");
    }
}

#[test]
fn list_on_an_empty_home_prints_nothing() {
    let home = Home::new("list");
    let output = home.arl(&["list"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(output.stdout.is_empty());
    assert!(home.0.join("data/library.sqlite").is_file());
    let log = fs::read_to_string(home.0.join("log/arl.log")).unwrap();
    assert!(log.contains("install"));
}

#[test]
fn scan_on_an_empty_home_finds_no_game_on_this_device() {
    let output = Home::new("scan").arl(&["scan"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    let stdout = text(&output.stdout);
    let lines: Vec<(&str, &str)> = stdout
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .collect();
    assert_eq!(lines.len(), 1, "{stdout}");
    let (name, games) = lines[0];
    assert!(!name.is_empty());
    assert_eq!(games, "0");
}

#[test]
fn play_of_an_unknown_game_fails() {
    let output = Home::new("play").arl(&["play", "Shadow of the Beast"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(text(&output.stderr).contains("Shadow of the Beast"));
}

#[test]
fn a_wrong_command_line_is_a_usage_error() {
    let output = Home::new("usage").arl(&["launch"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(text(&output.stderr).contains("launch"));
}

#[test]
fn prepare_stick_without_a_stick_or_with_a_wrong_folder_says_so() {
    // The folders in ARL_VOLUMES are the plugged-in sticks: none here.
    let home = Home::new("prepare");
    let volumes = home.0.join("volumes");
    fs::create_dir_all(&volumes).unwrap();
    let output = (home.command(&["prepare-stick"]))
        .env("ARL_VOLUMES", &volumes)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(3), "{}", text(&output.stderr));
    assert!(text(&output.stderr).contains("--stick <mount point>"));

    let output = (home.command(&["prepare-stick", "--stick", "/nowhere/GAMES-1"]))
        .env("ARL_VOLUMES", &volumes)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(3));
    assert!(text(&output.stderr).contains("/nowhere/GAMES-1"));

    // A stick, but no game folder: nothing to prepare, and no question with --stick.
    let stick = volumes.join("GAMES-1");
    fs::create_dir_all(&stick).unwrap();
    let output = (home.command(&["prepare-stick", "--stick", stick.to_str().unwrap()]))
        .env("ARL_VOLUMES", &volumes)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(5), "{}", text(&output.stderr));
    assert!(text(&output.stderr).contains("No game folder"));
    // Without a terminal to ask, the list is shown and the tool asks for --stick.
    let output = (home.command(&["prepare-stick"]))
        .env("ARL_VOLUMES", &volumes)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2), "{}", text(&output.stderr));
    assert!(text(&output.stdout).contains("GAMES-1"));
    assert!(
        fs::read_dir(&stick).unwrap().next().is_none(),
        "nothing written"
    );
}
