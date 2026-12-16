// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use arl_model::{Browser, Library};
use arl_observable::Value;
use arl_platform::{Capabilities, PlatformError, PowerAction};

use crate::{
    Context, Downloads, Environment, Jobs, Launcher, Metadata, Notices, Online, Roms, Session,
    Settings, Sources, StickPrep,
};

/// The one entrance to the logic. A UI calls `pump()` once per turn, reads observable objects and calls methods.
pub struct App {
    context: Context,
    capabilities: Capabilities,
    startup: Value<Startup>,
    network: Value<Network>,
    session: Rc<Session>,
    browser: Rc<Browser>,
    sources: Rc<Sources>,
    roms: Rc<Roms>,
    metadata: Rc<Metadata>,
    online: Rc<Online>,
    downloads: Rc<Downloads>,
    launcher: Rc<Launcher>,
    stick_prep: Rc<StickPrep>,
}

impl App {
    /// Reads settings and session, creates the services, opens the database in the background.
    pub fn new(environment: Environment) -> Rc<App> {
        todo!()
    }

    /// Applies worker results, then flushes the turn; true if anything happened.
    pub fn pump(&self, budget: Duration) -> bool {
        todo!()
    }

    /// Blocks until a worker result is waiting (UIs without an event loop).
    pub fn wait(&self, timeout: Option<Duration>) {
        todo!()
    }

    pub fn set_waker(&self, waker: Arc<dyn Fn() + Send + Sync>) {
        todo!()
    }

    /// Stops jobs, flushes files, closes the database.
    pub fn shutdown(&self) {
        todo!()
    }

    pub fn open_web_address(&self, address: &str) -> Result<(), PlatformError> {
        todo!()
    }

    /// Shut down or restart the device.
    pub fn power(&self, action: PowerAction) -> Result<(), PlatformError> {
        todo!()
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

    pub fn browser(&self) -> &Rc<Browser> {
        &self.browser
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
