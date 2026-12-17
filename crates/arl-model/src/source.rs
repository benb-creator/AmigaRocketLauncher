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

/// Whether a game folder or stick in use was scanned (`ux.md` 2.14).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ScanState {
    Never,
    /// Its scan waits for another one on the same drive.
    Waiting,
    Scanning {
        done: u32,
        total: Option<u32>,
    },
    Scanned {
        at: Timestamp,
        games: u32,
    },
    /// The last scan failed or was stopped; the games found so far.
    NotFinished {
        games: u32,
    },
    /// A stick in use that is not plugged in, as the library remembers it: when it was last
    /// scanned and its games.
    NotPluggedIn {
        at: Option<Timestamp>,
        games: u32,
    },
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
        /// Local: when its last scan ended well.
        last_scan / set_last_scan: Option<Timestamp> => LastScan,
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
            last_scan: Prop::new(None),
            root,
            changed: Notifier::new(),
        })
    }

    /// Only a stick can be ejected.
    pub fn can_eject(&self) -> bool {
        self.kind == SourceKind::Stick
    }

    /// A local source that can be written now.
    pub fn can_hold_downloads(&self) -> bool {
        self.kind != SourceKind::Online
            && self.writable()
            && !matches!(self.state(), SourceState::Offline | SourceState::Failed(_))
    }

    /// The folder of a local source.
    pub fn root(&self) -> Option<Arc<Path>> {
        self.root.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{OnlineKey, StickId};

    fn source(kind: SourceKind) -> Rc<Source> {
        let id = match kind {
            SourceKind::Device => SourceId::Device,
            SourceKind::Stick => SourceId::Stick(StickId([1; 16])),
            SourceKind::Online => SourceId::Online(OnlineKey("aminet".into())),
        };
        Source::new(id, kind, "GAMES-1".into(), None, None)
    }

    #[test]
    fn ejecting_and_downloads() {
        let stick = source(SourceKind::Stick);
        assert!(stick.can_eject());
        assert!(!stick.can_hold_downloads(), "read-only");
        stick.set_writable(true);
        assert!(stick.can_hold_downloads());
        stick.set_state(SourceState::Failed(SourceFailure::Unreadable(
            "I/O error".into(),
        )));
        assert!(!stick.can_hold_downloads());

        let device = source(SourceKind::Device);
        device.set_writable(true);
        assert!(!device.can_eject());
        assert!(device.can_hold_downloads());

        let online = source(SourceKind::Online);
        online.set_writable(true);
        assert!(!online.can_eject());
        assert!(!online.can_hold_downloads());
    }
}
