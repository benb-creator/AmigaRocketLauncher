use std::path::Path;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::KnownId;

/// Whether a game or variant can be played now.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Availability {
    Local,
    Online { size: u64 },
    Downloading { progress: f32, phase: DownloadPhase },
    Failed(DownloadFailure),
    SourceOffline,
}

/// The steps of a download.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DownloadPhase {
    Queued,
    Downloading,
    Checking,
    Unpacking,
    Adding,
}

/// Why a download failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DownloadFailure {
    NoNetwork,
    SourceNotAnswering,
    FileGone,
    TargetFull {
        needed: u64,
        free: u64,
    },
    /// A file of `size` bytes is too large for the target (4 GiB or more on FAT).
    FileTooLarge {
        size: u64,
    },
    TargetRemoved,
    FileDamaged,
    TargetReadOnly,
}

/// The cover image of a game and its state.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Cover {
    pub image: Option<Arc<Path>>,
    pub kind: CoverKind,
    /// Raised when the image file changes, so caches load it again.
    pub version: u32,
    pub fetch: CoverFetch,
}

/// What the cover image shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CoverKind {
    BoxFront,
    OtherImage,
    Screenshot,
    #[default]
    Nothing,
}

/// Whether a cover is still to be fetched.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CoverFetch {
    #[default]
    NotNeeded,
    NotFetched,
    Fetching,
    Ready,
}

/// Whether the metadata of a game has been fetched.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MetadataState {
    #[default]
    Never,
    Queued,
    Fetching,
    Done,
    Failed,
}

/// Whether a game is identified in the reference index.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum MatchState {
    Sure {
        known: KnownId,
        method: MatchMethod,
        score: f32,
    },
    Unsure,
    #[default]
    Unknown,
}

/// How a game was identified.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MatchMethod {
    EmbeddedId,
    Hash,
    WhdloadName,
    Title,
    Fuzzy,
    User,
}
