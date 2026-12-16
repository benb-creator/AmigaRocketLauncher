use std::cell::{OnceCell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use arl_model::{Browser, Library};
use arl_observable::{Subscriptions, Value};
use arl_platform::{Capabilities, PlatformError, PowerAction};
use arl_store::StoreError;

use crate::{
    Context, DatabasePlace, Downloads, Environment, Jobs, Launcher, Metadata, Notice, NoticeKind,
    Notices, Online, Prompt, PromptChoice, PromptKind, Roms, Session, Settings, Sources, StickPrep,
};

/// The one entrance to the logic. A UI calls `pump()` once per turn, reads observable objects and calls methods.
pub struct App {
    context: Context,
    capabilities: Capabilities,
    startup: Value<Startup>,
    network: Value<Network>,
    session: Rc<Session>,
    /// Built when first asked for, so the command line never builds the category trees.
    browser: OnceCell<Rc<Browser>>,
    sources: Rc<Sources>,
    roms: Rc<Roms>,
    metadata: Rc<Metadata>,
    online: Rc<Online>,
    downloads: Rc<Downloads>,
    launcher: Rc<Launcher>,
    stick_prep: Rc<StickPrep>,
    subscriptions: RefCell<Subscriptions>,
}

impl App {
    /// Reads settings and session, creates the services, opens the database in the background.
    pub fn new(environment: Environment) -> Rc<App> {
        let context = Context::new(environment);
        let app = Rc::new(App {
            capabilities: context.environment.platform.capabilities(),
            startup: Value::new(Startup::OpeningDatabase),
            network: Value::new(Network::Online),
            session: Session::open(&context.environment.paths, &context.turn, &context.jobs),
            browser: OnceCell::new(),
            sources: Sources::new(&context),
            roms: Roms::new(&context),
            metadata: Metadata::new(&context),
            online: Online::new(&context),
            downloads: Downloads::new(&context),
            launcher: Launcher::new(&context),
            stick_prep: StickPrep::new(&context),
            subscriptions: RefCell::new(Subscriptions::default()),
            context,
        });
        match app.context.environment.database.clone() {
            DatabasePlace::File(file) => app.open_database(Some(file)),
            DatabasePlace::Memory => app.open_database(None),
            // Opened on the stick when the sources find one; until then nothing is stored.
            DatabasePlace::FirstWritableStick => app.load_library(),
        }
        app
    }

    /// Applies worker results, then flushes the turn; true if anything happened.
    pub fn pump(&self, budget: Duration) -> bool {
        let worked = self.context.jobs.pump(budget);
        self.context.turn.flush();
        worked
    }

    /// Blocks until a worker result is waiting (UIs without an event loop).
    pub fn wait(&self, timeout: Option<Duration>) {
        self.context.jobs.wait(timeout);
    }

    pub fn set_waker(&self, waker: Arc<dyn Fn() + Send + Sync>) {
        self.context.jobs.set_waker(waker);
    }

    /// Stops jobs, flushes files, closes the database.
    pub fn shutdown(&self) {
        if let Some(browser) = self.browser.get() {
            self.session.set_browser(browser.state());
        }
        self.context.turn.flush();
        self.context.db.close();
        self.context.jobs.shutdown();
    }

    pub fn open_web_address(&self, address: &str) -> Result<(), PlatformError> {
        self.context.environment.platform.open_web_address(address)
    }

    /// Shut down or restart the device; the UI calls `shutdown()` before.
    pub fn power(&self, action: PowerAction) -> Result<(), PlatformError> {
        self.context.environment.platform.power(action)
    }

    /// The file, or a database in memory.
    fn open_database(self: &Rc<Self>, file: Option<PathBuf>) {
        let this = Rc::downgrade(self);
        let place = file.clone();
        self.context.db.open(file, move |opened| {
            if let Some(app) = this.upgrade() {
                app.database_opened(opened, place);
            }
        });
    }

    /// A damaged file asks to rebuild; a file that cannot be opened gives way to a database in memory.
    fn database_opened(self: &Rc<Self>, opened: Result<(), StoreError>, file: Option<PathBuf>) {
        match (opened, file) {
            (Ok(()), _) => self.load_library(),
            (Err(StoreError::Damaged(technical)), Some(file)) => {
                log::warn!("the database is damaged: {technical}");
                self.startup.set(Startup::DatabaseDamaged);
                let this = Rc::downgrade(self);
                let prompt = Prompt::new(PromptKind::RebuildDatabase, move |choice| {
                    let Some(app) = this.upgrade() else {
                        return;
                    };
                    app.startup.set(Startup::OpeningDatabase);
                    match choice {
                        PromptChoice::Rebuild => {
                            let (this, place) = (Rc::downgrade(&app), Some(file.clone()));
                            app.context.db.rebuild(file, move |opened| {
                                if let Some(app) = this.upgrade() {
                                    app.database_opened(opened, place);
                                }
                            });
                        }
                        PromptChoice::Target(_) | PromptChoice::Cancel => app.open_database(None),
                    }
                });
                self.context.notices.add_prompt(prompt);
            }
            (Err(error), Some(file)) => {
                self.context.notices.emit(Notice {
                    kind: NoticeKind::Other {
                        what: "database".into(),
                    },
                    technical: Some(format!("{}: {error}", file.display()).into()),
                    actions: Vec::new(),
                });
                self.open_database(None);
            }
            (Err(error), None) => {
                log::error!("cannot open a database in memory: {error}");
                self.load_library();
            }
        }
    }

    fn load_library(self: &Rc<Self>) {
        self.startup.set(Startup::LoadingLibrary);
        let this = Rc::downgrade(self);
        self.sources.load(move || {
            if let Some(app) = this.upgrade() {
                app.startup.set(Startup::Ready);
            }
        });
    }

    pub fn startup(&self) -> &Value<Startup> {
        &self.startup
    }

    pub fn capabilities(&self) -> &Capabilities {
        &self.capabilities
    }

    pub fn network(&self) -> &Value<Network> {
        &self.network
    }

    pub fn settings(&self) -> &Rc<Settings> {
        &self.context.settings
    }

    pub fn session(&self) -> &Rc<Session> {
        &self.session
    }

    pub fn library(&self) -> &Rc<Library> {
        &self.context.library
    }

    /// Restored from the session; its state goes back to the session whenever the view or the order changes.
    pub fn browser(&self) -> &Rc<Browser> {
        self.browser.get_or_init(|| {
            let browser = Browser::new(&self.context.library, &self.context.turn);
            browser.restore(&self.session.browser());
            let store = {
                let (browser, session) = (Rc::downgrade(&browser), self.session.clone());
                move || {
                    if let Some(browser) = browser.upgrade() {
                        session.set_browser(browser.state());
                    }
                }
            };
            let mut subscriptions = self.subscriptions.borrow_mut();
            subscriptions.add(browser.view().changed().subscribe({
                let store = store.clone();
                move |_| store()
            }));
            subscriptions.add(browser.sort().changed().subscribe(move |_| store()));
            browser
        })
    }

    pub fn sources(&self) -> &Rc<Sources> {
        &self.sources
    }

    pub fn roms(&self) -> &Rc<Roms> {
        &self.roms
    }

    pub fn metadata(&self) -> &Rc<Metadata> {
        &self.metadata
    }

    pub fn online(&self) -> &Rc<Online> {
        &self.online
    }

    pub fn downloads(&self) -> &Rc<Downloads> {
        &self.downloads
    }

    pub fn launcher(&self) -> &Rc<Launcher> {
        &self.launcher
    }

    pub fn jobs(&self) -> &Rc<Jobs> {
        &self.context.jobs
    }

    pub fn stick_prep(&self) -> &Rc<StickPrep> {
        &self.stick_prep
    }

    pub fn notices(&self) -> &Rc<Notices> {
        &self.context.notices
    }
}

/// The phases of starting the program.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Startup {
    OpeningDatabase,
    /// Sources and games of connected sticks arrive in batches.
    LoadingLibrary,
    Ready,
    /// A prompt to rebuild is open.
    DatabaseDamaged,
}

/// Whether the network answers: any answer means online; failures to two hosts mean offline.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Network {
    Online,
    Offline,
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::time::Instant;

    use arl_model::{BrowserState, EntryId, Language, SourceId, StickId, TitleKey};
    use arl_observable::List;
    use arl_platform::FakePlatform;

    use super::*;
    use crate::Motion;
    use crate::context::TestHome;

    /// Pumps until `done` holds; fails after five seconds.
    fn pump_until(app: &App, done: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !done() {
            assert!(Instant::now() < deadline, "timed out");
            app.wait(Some(Duration::from_millis(10)));
            app.pump(Duration::from_secs(1));
        }
    }

    #[test]
    fn startup_opens_the_database_and_becomes_ready() {
        let home = TestHome::new("startup");
        let app = App::new(Environment::for_tests(home.path()));
        let phases = Rc::new(RefCell::new(Vec::new()));
        let _subscription = app.startup().observe({
            let phases = phases.clone();
            move |phase: &Startup| phases.borrow_mut().push(*phase)
        });
        pump_until(&app, || app.startup().get() == Startup::Ready);
        assert_eq!(
            *phases.borrow(),
            [
                Startup::OpeningDatabase,
                Startup::LoadingLibrary,
                Startup::Ready
            ]
        );
        app.shutdown();
    }

    #[test]
    fn a_damaged_database_asks_to_rebuild_it() {
        let home = TestHome::new("damaged");
        let environment = Environment::for_tests(home.path());
        let file = environment.paths.data.join("library.sqlite");
        std::fs::create_dir_all(&environment.paths.data).unwrap();
        std::fs::write(&file, "no database, only text. ".repeat(400)).unwrap();
        let app = App::new(Environment {
            database: DatabasePlace::File(file.clone()),
            ..environment
        });
        pump_until(&app, || app.startup().get() == Startup::DatabaseDamaged);
        let prompt = app.notices().prompts().get(0).unwrap();
        assert_eq!(*prompt.kind(), PromptKind::RebuildDatabase);
        prompt.answer(PromptChoice::Rebuild);
        pump_until(&app, || app.startup().get() == Startup::Ready);
        assert!(app.notices().prompts().is_empty());
        // A new, empty database: only this device's row is in it.
        let rows = Rc::new(RefCell::new(None));
        app.context
            .db
            .read(|db| db.sources().map(|rows| rows.len()), {
                let rows = rows.clone();
                move |result| *rows.borrow_mut() = Some(result)
            });
        pump_until(&app, || rows.borrow().is_some());
        assert_eq!(rows.take(), Some(Ok(1)));
        app.shutdown();
    }

    #[test]
    fn settings_and_session_survive_a_restart() {
        let home = TestHome::new("restart");
        let stick = SourceId::Stick(StickId([7; 16]));
        let focused = Some((EntryId(42), TitleKey::of("Turrican II")));
        let browser = BrowserState {
            show_online: true,
            ..BrowserState::default()
        };
        let ui = serde_json::json!({"panel": "view", "row": 3});
        let folders: Arc<[PathBuf]> =
            Arc::from([home.path().join("games"), home.path().join("more games")]);

        let app = App::new(Environment::for_tests(home.path()));
        let settings = app.settings();
        settings.screen.motion.set(Motion::Reduced);
        settings.system.language.set(Language(*b"de"));
        settings.library.download_target.set(Some(stick.clone()));
        settings.library.device_folders.set(folders.clone());
        app.session().set_focused(focused.clone());
        app.session().set_browser(browser.clone());
        app.session().set_ui_state(ui.clone());
        app.pump(Duration::from_millis(4));
        app.shutdown();
        drop(app);

        let app = App::new(Environment::for_tests(home.path()));
        let settings = app.settings();
        assert_eq!(settings.screen.motion.value().get(), Motion::Reduced);
        assert_eq!(settings.system.language.value().get(), Language(*b"de"));
        assert_eq!(settings.library.download_target.value().get(), Some(stick));
        assert_eq!(settings.library.device_folders.value().get(), folders);
        assert!(
            settings.screen.sounds.value().get(),
            "an unchanged setting keeps its default"
        );
        assert_eq!(app.session().focused(), focused);
        assert_eq!(app.session().browser(), browser);
        assert_eq!(app.session().ui_state(), ui);
        app.shutdown();
    }

    #[test]
    fn a_damaged_session_file_starts_an_empty_session() {
        let home = TestHome::new("session");
        let environment = Environment::for_tests(home.path());
        std::fs::create_dir_all(&environment.paths.config).unwrap();
        std::fs::write(
            environment.paths.config.join("session.json"),
            r#"{"format": 1, "browser": 17, "focused": null, "ui": [1, 2]}"#,
        )
        .unwrap();
        let app = App::new(environment);
        assert_eq!(app.session().browser(), BrowserState::default());
        assert_eq!(app.session().focused(), None);
        assert_eq!(app.session().ui_state(), serde_json::json!([1, 2]));
        app.shutdown();
    }

    #[test]
    fn web_addresses_and_power_go_to_the_platform() {
        let home = TestHome::new("platform");
        let platform = Arc::new(FakePlatform::new(home.path()));
        let app = App::new(Environment {
            platform: platform.clone(),
            ..Environment::for_tests(home.path())
        });
        assert!(app.capabilities().open_web_address);
        app.open_web_address("https://www.amigaforever.com/")
            .unwrap();
        app.power(PowerAction::Restart).unwrap();
        assert_eq!(platform.web_addresses(), ["https://www.amigaforever.com/"]);
        assert_eq!(platform.power_actions(), [PowerAction::Restart]);
        app.shutdown();
    }

    #[test]
    fn shutdown_writes_what_the_last_turn_changed() {
        let home = TestHome::new("shutdown");
        let app = App::new(Environment::for_tests(home.path()));
        app.settings().screen.hints.set(false);
        app.shutdown();
        assert!(home.path().join("config/settings.json").is_file());
    }
}
