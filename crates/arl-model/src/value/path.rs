// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::hash::{Hash, Hasher};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::{SourceId, Timestamp};

/// A '/'-separated path relative to the source root; compared case-folded (FAT, exFAT).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub struct RelPath {
    path: Arc<str>,
    folded: Arc<str>,
}

impl RelPath {
    pub fn new(path: &str) -> RelPath {
        RelPath { path: path.into(), folded: path.to_lowercase().into() }
    }

    pub fn as_str(&self) -> &str {
        &self.path
    }

    /// The path in the form used for comparison.
    pub fn folded(&self) -> &str {
        &self.folded
    }

    pub fn parent(&self) -> RelPath {
        todo!()
    }

    /// The last part of the path.
    pub fn name(&self) -> &str {
        todo!()
    }
}

impl PartialEq for RelPath {
    fn eq(&self, other: &Self) -> bool {
        self.folded == other.folded
    }
}

impl Eq for RelPath {}

impl Hash for RelPath {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.folded.hash(state)
    }
}

impl From<String> for RelPath {
    fn from(path: String) -> Self {
        RelPath::new(&path)
    }
}

impl From<RelPath> for String {
    fn from(path: RelPath) -> Self {
        path.path.to_string()
    }
}

/// A file on a source, possibly inside containers.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FileRef {
    pub source: SourceId,
    pub path: RelPath,
    /// Member names, outermost first, when the file is inside containers.
    pub inner: Vec<String>,
    pub size: u64,
    pub mtime: Timestamp,
}

/// Checksums of a file, as far as computed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Hashes {
    pub sha1: Option<[u8; 20]>,
    pub crc32: Option<u32>,
    pub md5: Option<[u8; 16]>,
}
