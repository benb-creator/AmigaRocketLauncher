//! `arl`: the launcher with its UI, and the subcommands `scan`, `list`, `play` without UI.

mod arguments;
mod cli;
mod device;
mod logger;
mod script;

use std::env;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::Arc;

use arl_core::{App, Arguments, DisplayBackend, Environment};
#[cfg(feature = "sdl3")]
use arl_display_sdl3::{Sdl3Display, Sdl3Options};
use arl_media::Ilbm;
use arl_ui::{Display, DisplayError, Ending, Ui};

use crate::arguments::{Command, CommandLine};
use crate::cli::Cli;
use crate::device::DeviceFile;
use crate::logger::Logger;
use crate::script::{Script, Scripted};

fn main() -> ExitCode {
    const USAGE: u8 = 2;
    let line = match CommandLine::parse(env::args_os().skip(1), env::var_os("ARL_HOME")) {
        Ok(line) => line,
        Err(error) => {
            eprintln!("arl: {error} (arl --help lists commands and options)");
            return ExitCode::from(USAGE);
        }
    };
    match line.command {
        Command::Help => print!("{}", CommandLine::HELP),
        Command::Version => println!("arl {}", env!("CARGO_PKG_VERSION")),
        ref command => return Program::start(&line).run(command, line.fullscreen),
    }
    ExitCode::SUCCESS
}

/// One run of the launcher or of a subcommand: the logger, the environment and the `App`.
struct Program {
    app: Rc<App>,
    environment: Environment,
    logger: &'static Logger,
}

impl Program {
    /// Installs logger and panic hook, reads `device.json`, finds the install and the folders, starts the `App`.
    fn start(line: &CommandLine) -> Program {
        let logger = Logger::new(line.verbose).install();
        logger.catch_panics();
        let program = env::current_exe().unwrap_or_default();
        let arguments = Arguments {
            home: line.home.clone(),
            install: env::var_os("ARL_INSTALL")
                .filter(|root| !root.is_empty())
                .map(PathBuf::from),
            device: DeviceFile::next_to(&program).read(),
        };
        let environment = Environment::native(&arguments);
        logger.set_folder(&environment.paths.log);
        log::info!(
            "arl {}: install {}, data {}",
            env!("CARGO_PKG_VERSION"),
            environment.install.root.display(),
            environment.paths.data.display()
        );
        let app = App::new(environment.clone());
        // `arl-core` does not depend on `arl-media`, which makes the catalog's covers.
        app.stick_prep()
            .set_cover_encoder(Arc::new(|bytes: &[u8], width: u32, height: u32| {
                Some(Ilbm::cover(bytes, width, height).ok()?.encode())
            }));
        Program {
            app,
            environment,
            logger,
        }
    }

    /// `fullscreen`: the launcher starts full screen.
    fn run(self, command: &Command, fullscreen: bool) -> ExitCode {
        let (code, ending) = match command {
            Command::Scan => (Cli::new(self.app.clone()).scan(), Ending::Quit),
            Command::List => (Cli::new(self.app.clone()).list(), Ending::Quit),
            Command::Play(game) => (Cli::new(self.app.clone()).play(game), Ending::Quit),
            _ => match self.launcher(fullscreen) {
                Some(ending) => (ExitCode::SUCCESS, ending),
                None => (ExitCode::FAILURE, Ending::Quit),
            },
        };
        self.app.shutdown();
        // The device goes down once everything is written.
        let code = match ending {
            Ending::Power(action) => match self.app.power(action) {
                Ok(()) => code,
                Err(error) => {
                    log::error!("cannot {action:?} the device: {error}");
                    ExitCode::FAILURE
                }
            },
            Ending::Quit => code,
        };
        log::logger().flush();
        code
    }

    /// The launcher with its UI: how the user ended it, or none after a failure (logged).
    fn launcher(&self, fullscreen: bool) -> Option<Ending> {
        let display = self
            .open_display(fullscreen)
            .inspect_err(|error| log::error!("no display: {error}"))
            .ok()?;
        let mut ui = Ui::new(self.app.clone(), display, &self.environment)
            .inspect_err(|error| log::error!("the fonts cannot be loaded: {error}"))
            .ok()?;
        let logger = self.logger;
        ui.set_log(move || logger.lines());
        ui.run()
            .inspect_err(|error| {
                log::error!("the display did not come back after the game: {error}")
            })
            .ok()
    }

    /// The display backend that the device profile names, SDL3 if it names none; played by the
    /// script of `ARL_SCRIPT` (a run without a person, for development).
    fn open_display(&self, fullscreen: bool) -> Result<Box<dyn Display>, DisplayError> {
        let script = env::var_os("ARL_SCRIPT")
            .map(|file| Script::read(Path::new(&file)))
            .transpose()
            .map_err(|error| DisplayError::Unavailable(format!("ARL_SCRIPT: {error}")))?;
        let device = &self.environment.device;
        let display: Box<dyn Display> = match device.display.unwrap_or(DisplayBackend::Sdl3) {
            #[cfg(feature = "sdl3")]
            DisplayBackend::Sdl3 => {
                let options = Sdl3Options {
                    title: "Amiga Rocket Launcher".into(),
                    fullscreen: fullscreen
                        || device.kiosk
                        || self.app.settings().screen.fullscreen.value().get(),
                    // The bundled files, then the user's file, whose entries win.
                    mappings: [
                        self.environment.install.gamepad_mappings(),
                        vec![self.environment.user_mappings()],
                    ]
                    .concat(),
                    window: script.as_ref().and_then(Script::window),
                };
                Box::new(Sdl3Display::open(options)?)
            }
            backend => {
                return Err(DisplayError::Unavailable(format!(
                    "this build has no {backend:?} display"
                )));
            }
        };
        Ok(match script {
            Some(script) => Box::new(Scripted::new(display, script)),
            None => display,
        })
    }
}
