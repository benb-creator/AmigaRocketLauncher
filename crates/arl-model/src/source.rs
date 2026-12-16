// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use arl_observable::{Notifier, Prop, observable};

use crate::{SourceId, Timestamp};

/// What kind of place a source is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SourceKind {
    Device,
    Stick,
    Online,
}

/// What a source is doing.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum SourceState {
    Connected,
    Scanning { done: u32, total: Option<u32> },
    Ready,
    Offline,
    Failed(SourceFailure),
}

/// Why a source failed; the technical text travels along.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum SourceFailure {
    /// A local source could not be read.
    Unreadable(Arc<str>),
    /// The list of an online source could not be fetched or read.
    ListFailed(Arc<str>),
}

observable! {
    /// A place games come from: this device, one USB stick, one online source.
    pub struct Source: SourceChange {
        id: SourceId,
        kind: SourceKind,
        /// The label of a stick, the name of an online source.
        name / set_name: Arc<str> => Name,
        state / set_state: SourceState => State,
        writable / set_writable: bool => Writable,
        free_space / set_free_space: Option<u64> => FreeSpace,
        game_count / set_game_count: u32 => GameCount,
        /// Ticked in the source filter.
        ticked / set_ticked: bool => Ticked,
        /// Downloads go here.
        download_target / set_download_target: bool => DownloadTarget,
        /// The licence note of an online source.
        licence: Option<Arc<str>>,
        /// Online: when the list was fetched.
        list_age / set_list_age: Option<Timestamp> => ListAge,
        /// Online: on or off in the settings.
        enabled / set_enabled: bool => Enabled,
    }
    private {
        root: Option<Arc<Path>>,
    }
}

impl Source {
    /// A connected source, ticked, with nothing counted yet.
    pub fn new(
        id: SourceId,
        kind: SourceKind,
        name: Arc<str>,
        root: Option<Arc<Path>>,
        licence: Option<Arc<str>>,
    ) -> Rc<Source> {
        Rc::new(Source {
            id,
            kind,
            name: Prop::new(name),
            state: Prop::new(SourceState::Connected),
            writable: Prop::new(false),
            free_space: Prop::new(None),
            game_count: Prop::new(0),
            ticked: Prop::new(true),
            download_target: Prop::new(false),
            licence,
            list_age: Prop::new(None),
            enabled: Prop::new(true),
            root,
            changed: Notifier::new(),
        })
    }

    pub fn can_eject(&self) -> bool {
        todo!()
    }

    pub fn can_hold_downloads(&self) -> bool {
        todo!()
    }

    /// The folder of a local source.
    pub fn root(&self) -> Option<Arc<Path>> {
        self.root.clone()
    }
}
