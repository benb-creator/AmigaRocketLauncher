//! The interface of the online sources and their factory.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use arl_model::{CatalogEntry, MetadataRecord, OnlineKey, RemoteFile, Timestamp};
use arl_net::{Cancelled, Clock, HttpError, Proceed, Request, WorkContext};
use serde::{Deserialize, Serialize};

use crate::amigaland::Amigaland;
use crate::aminet::Aminet;
use crate::archive_org::ArchiveOrg;

/// A site that lists free or licensed games (Adapter, one per site).
pub trait OnlineSource: Send + Sync {
    fn key(&self) -> OnlineKey;
    fn name(&self) -> &str;
    /// The licence note shown with the source.
    fn licence(&self) -> &str;
    /// How old a list may get before it is fetched again.
    fn refresh_after(&self) -> Duration;
    /// The whole list, or what changed since `previous`.
    fn list(
        &self,
        previous: Option<&ListState>,
        ctx: &dyn WorkContext,
    ) -> Result<Catalog, SourceError>;
    /// More about one entry, fetched when the user opens it. Default: nothing more.
    fn details(
        &self,
        _entry: &CatalogEntry,
        _ctx: &dyn WorkContext,
    ) -> Result<Option<MetadataRecord>, SourceError> {
        Ok(None)
    }
    /// The files to download for an entry. Default: the files in the entry.
    fn files(
        &self,
        entry: &CatalogEntry,
        _ctx: &dyn WorkContext,
    ) -> Result<Vec<RemoteFile>, SourceError> {
        Ok(entry.files.clone())
    }
    /// Writes one of the files into `into`; `progress` gets bytes done and total and can stop.
    /// Default: from the file's address.
    fn download(
        &self,
        file: &RemoteFile,
        into: &Path,
        progress: &dyn Fn(u64, Option<u64>) -> Proceed,
        ctx: &dyn WorkContext,
    ) -> Result<u64, HttpError> {
        let request = Request::new(file.address.as_str());
        ctx.http().download(&request, into, progress)
    }
}

/// A list fetched from a source.
#[derive(Clone, Debug, PartialEq)]
pub struct Catalog {
    pub entries: Vec<CatalogEntry>,
    /// True if `entries` is the whole list, false if only the changes since the previous state.
    pub complete: bool,
    pub state: ListState,
}

/// Where a list fetch ended, so the next one can ask for changes only.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListState {
    pub fetched: Timestamp,
    /// A source-specific position: the newest entry's date, an index file's `ETag`.
    pub marker: Option<String>,
}

/// Why a source could not be read.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SourceError {
    #[error(transparent)]
    Http(#[from] HttpError),
    /// The answer was not what the client expected.
    #[error("unexpected answer: {0}")]
    Format(String),
    /// The entry or file is no longer there.
    #[error("gone")]
    Gone,
    /// The package is made for another system than the classic Amiga.
    #[error("not for the classic Amiga")]
    NotForThisMachine,
    /// The job was cancelled.
    #[error("cancelled")]
    Cancelled,
}

impl SourceError {
    /// True if the source did not answer: no connection, no answer in time, or a host that is busy
    /// or asked no more.
    pub fn is_unreachable(&self) -> bool {
        matches!(
            self,
            SourceError::Http(
                HttpError::Offline
                    | HttpError::Timeout
                    | HttpError::Busy { .. }
                    | HttpError::HostSuspended
            )
        )
    }
}

impl From<Cancelled> for SourceError {
    fn from(_: Cancelled) -> SourceError {
        SourceError::Cancelled
    }
}

/// The factory of online sources.
pub struct OnlineSources;

impl OnlineSources {
    /// One client per site; the clock decides when Aminet's index is a day old.
    pub fn all(clock: Arc<dyn Clock>) -> Vec<Arc<dyn OnlineSource>> {
        vec![
            Arc::new(Amigaland::new()),
            Arc::new(ArchiveOrg::new()),
            Arc::new(Aminet::new(clock)),
        ]
    }
}

#[cfg(test)]
mod tests {
    use arl_net::FakeClock;

    use super::*;

    #[test]
    fn all_sources_have_their_own_keys() {
        let sources = OnlineSources::all(Arc::new(FakeClock::new(1_767_225_600)));
        let keys: Vec<OnlineKey> = sources.iter().map(|source| source.key()).collect();
        let expected = ["amigaland", "archive.org", "aminet"].map(|key| OnlineKey(key.into()));
        assert_eq!(keys, expected);
        assert!(sources.iter().all(|source| !source.licence().is_empty()));
    }

    #[test]
    fn only_a_missing_answer_makes_a_source_unreachable() {
        for error in [
            HttpError::Offline,
            HttpError::Timeout,
            HttpError::HostSuspended,
        ] {
            assert!(SourceError::Http(error).is_unreachable());
        }
        for error in [
            SourceError::Http(HttpError::Status(404)),
            SourceError::Http(HttpError::Incomplete),
            SourceError::Format("<html>".into()),
            SourceError::Gone,
            SourceError::Cancelled,
        ] {
            assert!(!error.is_unreachable(), "{error:?}");
        }
    }
}
