use std::cell::{OnceCell, RefCell};
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use arl_model::{Browser, Library};
use arl_observable::{List, ListChange, Subscriptions, Value};
use arl_platform::{Capabilities, PlatformError, PowerAction};
use arl_store::StoreError;

use crate::{
    Context, DatabasePlace, Downloads, Environment, JobFailure, JobKind, JobState, JobSubject,
    Jobs, Launcher, Metadata, Notice, NoticeKind, Notices, Online, Prompt, PromptChoice,
    PromptKind, Roms, Session, Settings, Sources, StickPrep, WhdloadFailure, WhdloadState,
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
        let metadata = Metadata::new(&context);
        let app = Rc::new(App {
            capabilities: context.environment.platform.capabilities(),
            startup: Value::new(Startup::OpeningDatabase),
            network: Value::new(Network::Online),
            session: Session::open(
                &context.environment.paths,
                &context.turn,
                &context.jobs,
                &context.notices,
            ),
            browser: OnceCell::new(),
            sources: Sources::new(&context),
            roms: Roms::new(&context),
            launcher: Launcher::new(&context, &metadata),
            metadata,
            online: Online::new(&context),
            downloads: Downloads::new(&context),
            stick_prep: StickPrep::new(&context),
            subscriptions: RefCell::new(Subscriptions::default()),
            context,
        });
        app.downloads.set_services(&app.sources, &app.online);
        app.follow_jobs();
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

    /// The seconds the local time zone is ahead of UTC at `at` (seconds since 1970).
    pub fn utc_offset(&self, at: i64) -> i64 {
        self.context.environment.platform.utc_offset(at)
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

    /// The known games of the local sources, then those of the online sources.
    fn load_library(self: &Rc<Self>) {
        self.startup.set(Startup::LoadingLibrary);
        let this = Rc::downgrade(self);
        self.sources.load(move || {
            let Some(app) = this.upgrade() else {
                return;
            };
            let this = Rc::downgrade(&app);
            app.online.load(move || {
                if let Some(app) = this.upgrade() {
                    app.startup.set(Startup::Ready);
                    app.metadata.load(|| {});
                }
            });
        });
    }

    /// Follows the jobs that end: network jobs tell whether the network answers, and a prepared
    /// stick is scanned again.
    fn follow_jobs(self: &Rc<Self>) {
        let this = Rc::downgrade(self);
        // The subjects (hosts, as far as jobs tell) that did not answer since the last answer.
        let unreachable = RefCell::new(HashSet::new());
        let subscription = self
            .context
            .jobs
            .history()
            .changed()
            .subscribe(move |change| {
                let (ListChange::Inserted { item: job, .. }, Some(app)) = (change, this.upgrade())
                else {
                    return;
                };
                let network = matches!(
                    job.kind(),
                    JobKind::OnlineList | JobKind::WhdloadFetch | JobKind::Download
                );
                match (job.kind(), job.state(), job.subject()) {
                    (JobKind::StickPrep, _, JobSubject::Source(id)) => {
                        let sources = app.sources.list().snapshot();
                        if let Some(source) = sources.iter().find(|source| source.id() == id) {
                            app.sources.rescan(source);
                        }
                    }
                    (_, JobState::Failed(JobFailure::Offline), subject) if network => {
                        let mut hosts = unreachable.borrow_mut();
                        hosts.insert(subject.clone());
                        if hosts.len() >= 2 {
                            app.network.set(Network::Offline);
                        }
                    }
                    // A list that is not one is an answer too.
                    (JobKind::OnlineList, JobState::Failed(JobFailure::Failed(_)), _)
                    | (_, JobState::Done, _)
                        if network =>
                    {
                        unreachable.borrow_mut().clear();
                        app.network.set(Network::Online);
                        // WHDLoad that could not be fetched for lack of network is fetched now.
                        let launcher = &app.launcher;
                        if launcher.whdload().get() == WhdloadState::Failed(WhdloadFailure::Offline)
                        {
                            launcher.fetch_whdload();
                        }
                    }
                    _ => {}
                }
            });
        self.subscriptions.borrow_mut().add(subscription);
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
    use std::cell::{Cell, RefCell};
    use std::time::Instant;

    use arl_emulator::FakeEmulator;
    use arl_model::{
        BrowserState, EntryId, Language, OnlineKey, SourceId, SourceKind, SourceState, StickId,
        TitleKey,
    };
    use arl_platform::FakePlatform;

    use super::*;
    use crate::context::TestHome;
    use crate::{JobSpec, Lane, Motion, Priority, Task, TaskContext};

    /// A job that ends at once, failed for lack of network or done.
    struct Ending(bool);

    impl Task for Ending {
        type Update = ();
        type Done = bool;

        fn run(self: Box<Self>, _ctx: &TaskContext<()>) -> bool {
            self.0
        }

        fn failure(done: &bool) -> Option<JobFailure> {
            (!done).then_some(JobFailure::Offline)
        }
    }

    /// Runs a visible job of that kind and subject to its end.
    fn end_job(app: &App, kind: JobKind, subject: JobSubject, answered: bool) {
        let spec = JobSpec {
            kind,
            subject,
            lane: Lane::Cpu,
            priority: Priority::Normal,
            visible: true,
            can_pause: false,
            can_cancel: false,
        };
        let ended = Rc::new(Cell::new(false));
        app.jobs().start(spec, Ending(answered), |_| {}, {
            let ended = ended.clone();
            move |_| ended.set(true)
        });
        pump_until(app, || ended.get());
    }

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
            !settings.screen.sounds.value().get(),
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
    fn list_results_tell_whether_the_network_answers() {
        let home = TestHome::new("network");
        let emulator = Arc::new(FakeEmulator::new());
        emulator.set_whdload(WhdloadState::Missing);
        emulator.set_fetch(Err(WhdloadFailure::Offline));
        let app = App::new(Environment {
            emulator: emulator.clone(),
            ..Environment::for_tests(home.path())
        });
        pump_until(&app, || app.startup().get() == Startup::Ready);
        let list = |key: &str| JobSubject::Source(SourceId::Online(OnlineKey(key.into())));

        // One host that does not answer may be down; two mean no network.
        end_job(&app, JobKind::OnlineList, list("aminet"), false);
        end_job(&app, JobKind::OnlineList, list("aminet"), false);
        assert_eq!(app.network().get(), Network::Online);
        app.launcher().fetch_whdload();
        let whdload = || app.launcher().whdload().get();
        pump_until(&app, || {
            whdload() == WhdloadState::Failed(WhdloadFailure::Offline)
        });
        assert_eq!(app.network().get(), Network::Offline);

        // Any answer means the network is back; WHDLoad is fetched again.
        emulator.set_fetch(Ok(()));
        end_job(&app, JobKind::OnlineList, list("aminet"), true);
        assert_eq!(app.network().get(), Network::Online);
        pump_until(&app, || whdload() == WhdloadState::Ready);
        app.shutdown();
    }

    #[test]
    fn a_prepared_stick_is_scanned_again() {
        let home = TestHome::new("prepared");
        let platform = Arc::new(FakePlatform::new(home.path()));
        let mount = home.path().join("stick");
        std::fs::create_dir_all(&mount).unwrap();
        platform.set_volumes(vec![FakePlatform::stick(&mount, "THEA")]);
        let app = App::new(Environment {
            platform,
            ..Environment::for_tests(home.path())
        });
        app.settings().library.all_sticks.set(true);
        let stick = || {
            let sources = app.sources().list().snapshot();
            sources
                .into_iter()
                .find(|source| *source.kind() == SourceKind::Stick)
        };
        pump_until(&app, || {
            stick().is_some_and(|stick| stick.state() == SourceState::Ready)
        });
        let scans = || {
            let jobs = app.jobs().history().snapshot();
            jobs.iter()
                .filter(|job| *job.kind() == JobKind::Scan)
                .count()
        };
        let before = scans();
        let subject = JobSubject::Source(stick().unwrap().id().clone());
        end_job(&app, JobKind::StickPrep, subject, true);
        pump_until(&app, || scans() > before);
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
