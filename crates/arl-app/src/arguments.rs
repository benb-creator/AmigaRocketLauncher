use std::ffi::OsString;
use std::path::PathBuf;

use arl_core::PrepFloppies;

/// What the command line asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandLine {
    pub command: Command,
    /// `--home <dir>`, else `ARL_HOME`: portable mode in this folder.
    pub home: Option<PathBuf>,
    /// `--verbose`: details in the log, and the log on standard error too.
    pub verbose: bool,
    /// `--fullscreen`: the launcher starts full screen, whatever the setting says.
    pub fullscreen: bool,
}

/// What the program does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// The launcher with its UI.
    Launcher,
    Scan,
    List,
    /// A game by id or title.
    Play(String),
    /// Prepares a stick for the THEA1200: the one at this mount point, else one the user picks;
    /// the floppy games ARL starts there.
    PrepareStick(Option<PathBuf>, PrepFloppies),
    Help,
    Version,
}

/// A command line that cannot be followed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum UsageError {
    #[error("unknown option {0}")]
    UnknownOption(String),
    #[error("{0} needs a value")]
    MissingValue(&'static str),
    #[error("unknown command {0}")]
    UnknownCommand(String),
    #[error("play needs a game: its id or title")]
    MissingGame,
    #[error("unexpected argument {0}")]
    Unexpected(String),
    #[error("{0} goes with prepare-stick")]
    WithoutPrepare(&'static str),
    #[error("--floppies takes dos or all, not {0}")]
    UnknownFloppies(String),
}

impl CommandLine {
    pub const HELP: &str = "\
Amiga Rocket Launcher: browse Amiga games on USB sticks and start them in Amiberry.

Usage: arl [options] [command]

Commands:
  (none)        start the launcher
  scan          scan the sticks and your game folders, then list the sources
  list          list the games: id, title, year
  play <game>   start a game by id or title, without the launcher's screen
  prepare-stick [--stick <mount point>] [--floppies dos|all]
                prepare a USB stick for the THEA1200: the one at <mount point>,
                else one you pick from the sticks plugged in; the floppy games
                ARL starts: dos, disks with an AmigaDOS file system (the
                default), or all, also those with their own loader

Options:
  --home <dir>  keep settings, data, cache and log in <dir> (also ARL_HOME)
  --verbose     log details, also to standard error
  --fullscreen  start full screen (a desktop starts in a window)
  -h, --help    show this text
  -V, --version show the version

ARL_INSTALL names the install folder (in development, the repository).
";

    /// Reads the arguments after the program name; `home` is `ARL_HOME`.
    pub fn parse(
        arguments: impl IntoIterator<Item = OsString>,
        home: Option<OsString>,
    ) -> Result<CommandLine, UsageError> {
        let mut home = home.filter(|home| !home.is_empty()).map(PathBuf::from);
        let (mut verbose, mut fullscreen) = (false, false);
        let (mut help, mut version) = (false, false);
        let mut stick = None;
        let mut floppies = None;
        let mut words = Vec::new();
        let mut arguments = arguments.into_iter();
        while let Some(argument) = arguments.next() {
            match argument.to_string_lossy().as_ref() {
                "--verbose" => verbose = true,
                "--fullscreen" => fullscreen = true,
                "--home" => {
                    let folder = arguments.next().ok_or(UsageError::MissingValue("--home"))?;
                    home = Some(PathBuf::from(folder));
                }
                "--stick" => {
                    let mount = arguments
                        .next()
                        .ok_or(UsageError::MissingValue("--stick"))?;
                    stick = Some(PathBuf::from(mount));
                }
                "--floppies" => {
                    let which = arguments
                        .next()
                        .ok_or(UsageError::MissingValue("--floppies"))?;
                    floppies = Some(match which.to_string_lossy().as_ref() {
                        "dos" => PrepFloppies::DosDisks,
                        "all" => PrepFloppies::All,
                        other => return Err(UsageError::UnknownFloppies(other.to_string())),
                    });
                }
                "-h" | "--help" => help = true,
                "-V" | "--version" => version = true,
                option if option.starts_with('-') && option.len() > 1 => {
                    return Err(UsageError::UnknownOption(option.to_string()));
                }
                word => words.push(word.to_string()),
            }
        }
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        let command = match words.as_slice() {
            _ if help => Command::Help,
            _ if version => Command::Version,
            [] => Command::Launcher,
            ["scan"] => Command::Scan,
            ["list"] => Command::List,
            ["play", game] => Command::Play(game.to_string()),
            ["play"] => return Err(UsageError::MissingGame),
            ["prepare-stick"] => {
                Command::PrepareStick(stick.take(), floppies.take().unwrap_or_default())
            }
            ["scan" | "list" | "play" | "prepare-stick", .., extra] => {
                return Err(UsageError::Unexpected(extra.to_string()));
            }
            [other, ..] => return Err(UsageError::UnknownCommand(other.to_string())),
        };
        if !matches!(command, Command::Help | Command::Version) {
            if stick.is_some() {
                return Err(UsageError::WithoutPrepare("--stick"));
            }
            if floppies.is_some() {
                return Err(UsageError::WithoutPrepare("--floppies"));
            }
        }
        Ok(CommandLine {
            command,
            home,
            verbose,
            fullscreen,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(arguments: &[&str]) -> Result<CommandLine, UsageError> {
        CommandLine::parse(arguments.iter().map(OsString::from), None)
    }

    #[test]
    fn commands_and_options() {
        let line = parse(&[]).unwrap();
        assert_eq!(line.command, Command::Launcher);
        assert_eq!(
            (line.home, line.verbose, line.fullscreen),
            (None, false, false)
        );
        assert!(parse(&["--fullscreen"]).unwrap().fullscreen);

        let line = parse(&["--verbose", "list", "--home", "/media/stick/ARL"]).unwrap();
        assert_eq!(line.command, Command::List);
        assert_eq!(line.home, Some(PathBuf::from("/media/stick/ARL")));
        assert!(line.verbose);

        assert_eq!(parse(&["scan"]).unwrap().command, Command::Scan);
        assert_eq!(
            parse(&["play", "Turrican II", "--home", "/tmp/a b"]).unwrap(),
            CommandLine {
                command: Command::Play("Turrican II".into()),
                home: Some(PathBuf::from("/tmp/a b")),
                verbose: false,
                fullscreen: false,
            }
        );
    }

    #[test]
    fn prepare_stick_with_or_without_its_mount_point() {
        assert_eq!(
            parse(&["prepare-stick"]).unwrap().command,
            Command::PrepareStick(None, PrepFloppies::DosDisks)
        );
        assert_eq!(
            parse(&["prepare-stick", "--stick", "/media/ben/GAMES-1"])
                .unwrap()
                .command,
            Command::PrepareStick(
                Some(PathBuf::from("/media/ben/GAMES-1")),
                PrepFloppies::DosDisks
            )
        );
        assert_eq!(
            parse(&["prepare-stick", "--stick"]),
            Err(UsageError::MissingValue("--stick"))
        );
        assert_eq!(
            parse(&["list", "--stick", "/media/x"]),
            Err(UsageError::WithoutPrepare("--stick"))
        );
        assert_eq!(
            parse(&["prepare-stick", "GAMES-1"]),
            Err(UsageError::Unexpected("GAMES-1".into()))
        );
        assert!(CommandLine::HELP.contains("prepare-stick [--stick <mount point>]"));
    }

    #[test]
    fn prepare_stick_with_the_floppy_games_arl_starts() {
        assert_eq!(
            parse(&["prepare-stick", "--floppies", "all"])
                .unwrap()
                .command,
            Command::PrepareStick(None, PrepFloppies::All)
        );
        assert_eq!(
            parse(&["--floppies", "dos", "prepare-stick"])
                .unwrap()
                .command,
            Command::PrepareStick(None, PrepFloppies::DosDisks)
        );
        assert_eq!(
            parse(&["prepare-stick", "--floppies", "some"]),
            Err(UsageError::UnknownFloppies("some".into()))
        );
        assert_eq!(
            parse(&["prepare-stick", "--floppies"]),
            Err(UsageError::MissingValue("--floppies"))
        );
        assert_eq!(
            parse(&["scan", "--floppies", "all"]),
            Err(UsageError::WithoutPrepare("--floppies"))
        );
        assert!(CommandLine::HELP.contains("[--floppies dos|all]"));
    }

    #[test]
    fn help_and_version_win() {
        assert_eq!(parse(&["list", "--help"]).unwrap().command, Command::Help);
        assert_eq!(parse(&["-h"]).unwrap().command, Command::Help);
        assert_eq!(parse(&["-V", "play"]).unwrap().command, Command::Version);
        assert!(CommandLine::HELP.contains("play <game>"));
    }

    #[test]
    fn the_option_comes_before_the_environment() {
        let home = |arguments: &[&str], variable: &str| {
            let arguments = arguments.iter().map(OsString::from);
            CommandLine::parse(arguments, Some(variable.into()))
                .unwrap()
                .home
        };
        assert_eq!(home(&[], "/srv/arl"), Some(PathBuf::from("/srv/arl")));
        assert_eq!(home(&[], ""), None);
        assert_eq!(
            home(&["--home", "/x"], "/srv/arl"),
            Some(PathBuf::from("/x"))
        );
    }

    #[test]
    fn mistakes_are_named() {
        assert_eq!(
            parse(&["--fast"]),
            Err(UsageError::UnknownOption("--fast".into()))
        );
        assert_eq!(
            parse(&["list", "--home"]),
            Err(UsageError::MissingValue("--home"))
        );
        assert_eq!(
            parse(&["start"]),
            Err(UsageError::UnknownCommand("start".into()))
        );
        assert_eq!(parse(&["play"]), Err(UsageError::MissingGame));
        assert_eq!(
            parse(&["list", "all"]),
            Err(UsageError::Unexpected("all".into()))
        );
        assert_eq!(
            parse(&["play", "Lemmings", "Oh No"]),
            Err(UsageError::Unexpected("Oh No".into()))
        );
    }
}
