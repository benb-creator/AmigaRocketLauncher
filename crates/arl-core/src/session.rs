// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::cell::RefCell;
use std::rc::Rc;

use arl_model::{BrowserState, EntryId, TitleKey};

/// The UI session (Memento): browser state, focused entry, and an opaque part the UI owns.
pub struct Session {
    browser: RefCell<BrowserState>,
    /// The title key finds the entry again when ids changed.
    focused: RefCell<Option<(EntryId, TitleKey)>>,
    ui_state: RefCell<serde_json::Value>,
}

impl Session {
    pub fn new() -> Rc<Session> {
        Rc::new(Session {
            browser: RefCell::new(BrowserState::default()),
            focused: RefCell::new(None),
            ui_state: RefCell::new(serde_json::Value::Null),
        })
    }

    pub fn browser(&self) -> BrowserState {
        self.browser.borrow().clone()
    }

    pub fn set_browser(&self, state: BrowserState) {
        todo!()
    }

    pub fn focused(&self) -> Option<(EntryId, TitleKey)> {
        self.focused.borrow().clone()
    }

    pub fn set_focused(&self, focused: Option<(EntryId, TitleKey)>) {
        todo!()
    }

    /// The UI's own part; the logic stores it without reading it.
    pub fn ui_state(&self) -> serde_json::Value {
        self.ui_state.borrow().clone()
    }

    pub fn set_ui_state(&self, state: serde_json::Value) {
        todo!()
    }
}
