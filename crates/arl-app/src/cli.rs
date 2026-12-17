use std::io::{self, IsTerminal, Write};
use std::path::Path;
use std::process::ExitCode;
use std::rc::Rc;
use std::time::Duration;

use arl_core::{
    App, Environment, LaunchCheck, LaunchOutcome, LaunchPhase, PrepFloppies, PromptChoice,
    PromptKind, Startup,
};
use arl_model::{Game, SourceKind, SourceState, TitleKey};
use arl_observable::{List, ListChange, Subscriptions};

use crate::prepare::{Console, PrepareStick};

/// The command line as a client of `App` without UI: notices go to standard error, prompts are answered.
pub struct Cli {
    app: Rc<App>,
    _subscriptions: Subscriptions,
}

impl Cli {
    pub fn new(app: Rc<App>) -> Cli {
        let mut cli = Cli::quiet(app);
        let events = cli.app.notices().events();
        let printed = events.subscribe(|notice| eprintln!("{:?}", notice.kind));
        cli._subscriptions.add(printed);
        cli
    }

    /// Without the notices on standard error: the tool says itself what happens.
    pub fn quiet(app: Rc<App>) -> Cli {
        let notices = app.notices();
        let mut subscriptions = Subscriptions::default();
        // Nobody is asked: the database is a cache and is built again; other questions are declined.
        subscriptions.add(notices.prompts().changed().subscribe(|change| {
            if let ListChange::Inserted { item: prompt, .. } = change {
                prompt.answer(match prompt.kind() {
                    PromptKind::RebuildDatabase => PromptChoice::Rebuild,
                    PromptKind::ChooseDownloadTarget(_) => PromptChoice::Cancel,
                });
            }
        }));
        Cli {
            app,
            _subscriptions: subscriptions,
        }
    }

    /// Scans the sticks and the device's folders again; then one line per source: name, games.
    pub fn scan(&self) -> ExitCode {
        self.wait_for_library();
        let sources = self.app.sources();
        let local: Vec<_> = sources
            .list()
            .snapshot()
            .into_iter()
            .filter(|source| *source.kind() != SourceKind::Online)
            .collect();
        for source in &local {
            sources.rescan(source);
        }
        // A source is ready once the games found are in the library, after its scan job ended.
        self.wait_until(|| {
            self.app.jobs().running().is_empty()
                && sources
                    .list()
                    .snapshot()
                    .iter()
                    .all(|source| !matches!(source.state(), SourceState::Scanning { .. }))
        });
        let mut out = io::stdout().lock();
        for source in &local {
            // The user's game folders are named after the only one.
            let name = match (source.kind(), &*source.name()) {
                (SourceKind::Device, "") => "Your folders".into(),
                _ => source.name(),
            };
            // A closed pipe ends the listing, nothing else.
            if writeln!(out, "{name}\t{}", source.game_count()).is_err() {
                break;
            }
        }
        ExitCode::SUCCESS
    }

    /// One line per game, ordered by title: id, title, year.
    pub fn list(&self) -> ExitCode {
        self.wait_for_library();
        let mut games = self.app.library().games().snapshot();
        games.sort_by_key(|game| game.sort_title());
        let mut out = io::stdout().lock();
        for game in games {
            let year = game.year().map(|year| year.0.to_string());
            let line = writeln!(
                out,
                "{}\t{}\t{}",
                game.id().0,
                game.title(),
                year.unwrap_or_default()
            );
            if line.is_err() {
                break;
            }
        }
        ExitCode::SUCCESS
    }

    /// Starts a game by id or title and waits until it has ended; fails unless it ended normally.
    pub fn play(&self, name: &str) -> ExitCode {
        self.wait_for_library();
        let key = TitleKey::of(name);
        let games: Vec<Rc<Game>> = self
            .app
            .library()
            .games()
            .snapshot()
            .into_iter()
            .filter(|game| game.id().0.to_string() == name || TitleKey::of(&game.title()) == key)
            .collect();
        let game = match games.as_slice() {
            [game] => game,
            [] => {
                eprintln!("arl: no game is called {name:?}");
                return ExitCode::FAILURE;
            }
            several => {
                eprintln!(
                    "arl: {} games are called {name:?}; choose one by id:",
                    several.len()
                );
                for game in several {
                    eprintln!("{}\t{}", game.id().0, game.title());
                }
                return ExitCode::FAILURE;
            }
        };
        // The Kickstart is looked for in the background.
        self.wait_until(|| !self.app.roms().scanning().get());
        let launcher = self.app.launcher();
        let check = launcher.check(game);
        if check != LaunchCheck::Ok {
            eprintln!("arl: {} cannot start: {check:?}", game.title());
            return ExitCode::FAILURE;
        }
        let launch = launcher.play(game);
        // There is no display to give up: the emulator may take the screen as soon as it is ready. Without SDL
        // here the pads are unknown and keep Amiberry's own controls.
        let _released = launch.phase().observe({
            let launch = Rc::downgrade(&launch);
            move |phase| {
                if let (LaunchPhase::ReadyForDisplay, Some(launch)) = (phase, launch.upgrade()) {
                    launch.display_released(Vec::new());
                }
            }
        });
        self.wait_until(|| matches!(launch.phase().get(), LaunchPhase::Ended(_)));
        match launch.phase().get() {
            LaunchPhase::Ended(LaunchOutcome::Normal { play_time }) => {
                eprintln!("{} ended after {} s", game.title(), play_time.as_secs());
                ExitCode::SUCCESS
            }
            outcome => {
                eprintln!("arl: {}: {outcome:?}", game.title());
                ExitCode::FAILURE
            }
        }
    }

    /// Prepares a stick for the THEA1200 (`ux.md` 2.17): the one at `stick`, else one the user
    /// picks; `floppies`: the floppy games ARL starts there.
    pub fn prepare_stick(
        &self,
        stick: Option<&Path>,
        floppies: PrepFloppies,
        environment: &Environment,
    ) -> ExitCode {
        let (stdin, stdout) = (io::stdin(), io::stdout());
        let mut console = Console {
            asking: stdin.is_terminal(),
            terminal: stdout.is_terminal(),
            input: &mut stdin.lock(),
            out: &mut stdout.lock(),
            err: &mut io::stderr(),
        };
        let tool = PrepareStick::new(self.app.clone(), environment);
        ExitCode::from(tool.run(stick, floppies, &mut console).code())
    }

    /// Until the database is open and the games of the connected sticks are known.
    fn wait_for_library(&self) {
        self.wait_until(|| self.app.startup().get() == Startup::Ready);
    }

    /// Applies worker results until `done` holds.
    fn wait_until(&self, done: impl Fn() -> bool) {
        const BUDGET: Duration = Duration::from_millis(50);
        loop {
            self.app.pump(BUDGET);
            if done() {
                return;
            }
            self.app.wait(None);
        }
    }
}
