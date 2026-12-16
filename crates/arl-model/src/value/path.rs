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
    /// The path without leading and trailing '/'; "" is the root.
    pub fn new(path: &str) -> RelPath {
        let path = path.trim_matches('/');
        RelPath {
            path: path.into(),
            folded: path.to_lowercase().into(),
        }
    }

    pub fn as_str(&self) -> &str {
        &self.path
    }

    /// The path in the form used for comparison.
    pub fn folded(&self) -> &str {
        &self.folded
    }

    /// The folder the path is in; the root for a top-level name and for the root itself.
    pub fn parent(&self) -> RelPath {
        RelPath::new(self.path.rsplit_once('/').map_or("", |(parent, _)| parent))
    }

    /// The last part of the path.
    pub fn name(&self) -> &str {
        self.path
            .rsplit_once('/')
            .map_or(&self.path, |(_, name)| name)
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

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn compared_case_folded() {
        let path = RelPath::new("Games/Turrican II/Turrican2.lha");
        assert_eq!(path, RelPath::new("games/turrican ii/TURRICAN2.LHA"));
        assert_ne!(path, RelPath::new("Games/Turrican III/Turrican3.lha"));
        assert_eq!(RelPath::new("Spiele/Über"), RelPath::new("SPIELE/ÜBER"));
        let set: HashSet<RelPath> = [
            path.clone(),
            RelPath::new("GAMES/TURRICAN II/turrican2.lha"),
        ]
        .into();
        assert_eq!(set.len(), 1);
        assert_eq!(path.as_str(), "Games/Turrican II/Turrican2.lha");
        assert_eq!(path.folded(), "games/turrican ii/turrican2.lha");
    }

    #[test]
    fn parent_and_name() {
        let path = RelPath::new("/Games/Turrican II/Turrican2.lha/");
        assert_eq!(path.as_str(), "Games/Turrican II/Turrican2.lha");
        assert_eq!(path.name(), "Turrican2.lha");
        assert_eq!(path.parent(), RelPath::new("Games/Turrican II"));
        assert_eq!(path.parent().parent(), RelPath::new("Games"));
        assert_eq!(path.parent().parent().parent(), RelPath::new(""));
        assert_eq!(RelPath::new("Turrican2.lha").parent().as_str(), "");
        assert_eq!(RelPath::new("").parent().as_str(), "");
        assert_eq!(RelPath::new("").name(), "");
    }
}
