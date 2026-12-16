use std::cell::RefCell;
use std::rc::Rc;

use arl_model::{BrowserState, EntryId, TitleKey};
use arl_observable::Turn;
use arl_platform::AppPaths;
use arl_store::files::SessionFile;

use crate::jobs::file::DeviceFile;
use crate::{Jobs, Notices};

/// The UI session (Memento): browser state, focused entry, and an opaque part the UI owns.
pub struct Session {
    state: RefCell<SessionFile>,
    /// `session.json`, when the session is stored.
    file: Option<DeviceFile>,
}

impl Session {
    pub fn new() -> Rc<Session> {
        Rc::new(Session {
            state: RefCell::new(SessionFile::default()),
            file: None,
        })
    }

    /// The session of `<config>/session.json`; each change is saved at the end of its turn. A part
    /// that cannot be read starts empty.
    pub fn open(
        paths: &AppPaths,
        turn: &Rc<Turn>,
        jobs: &Rc<Jobs>,
        notices: &Rc<Notices>,
    ) -> Rc<Session> {
        let file = DeviceFile::new(paths.config.join(SessionFile::NAME), turn, jobs, notices);
        let state = SessionFile::read(file.path()).unwrap_or_else(|error| {
            log::warn!(
                "{}: {error}; starting an empty session",
                file.path().display()
            );
            SessionFile::default()
        });
        Rc::new(Session {
            state: RefCell::new(state),
            file: Some(file),
        })
    }

    pub fn browser(&self) -> BrowserState {
        self.state.borrow().browser.clone()
    }

    pub fn set_browser(&self, state: BrowserState) {
        if self.state.borrow().browser != state {
            self.state.borrow_mut().browser = state;
            self.save();
        }
    }

    /// The title key finds the entry again when ids changed.
    pub fn focused(&self) -> Option<(EntryId, TitleKey)> {
        self.state.borrow().focused.clone()
    }

    pub fn set_focused(&self, focused: Option<(EntryId, TitleKey)>) {
        if self.state.borrow().focused != focused {
            self.state.borrow_mut().focused = focused;
            self.save();
        }
    }

    /// The UI's own part; the logic stores it without reading it.
    pub fn ui_state(&self) -> serde_json::Value {
        self.state.borrow().ui.clone()
    }

    pub fn set_ui_state(&self, state: serde_json::Value) {
        if self.state.borrow().ui != state {
            self.state.borrow_mut().ui = state;
            self.save();
        }
    }

    fn save(&self) {
        if let Some(file) = &self.file {
            let content = self.state.borrow().clone();
            file.save(move |path| content.write(path));
        }
    }
}
