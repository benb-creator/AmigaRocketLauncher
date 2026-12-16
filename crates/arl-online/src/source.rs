// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::sync::Arc;
use std::time::Duration;

use arl_model::{CatalogEntry, MetadataRecord, OnlineKey, RemoteFile, Timestamp};
use arl_net::{Http, HttpError, WorkContext};
use serde::{Deserialize, Serialize};

/// A site that lists free or licensed games (Adapter, one per site).
pub trait OnlineSource: Send + Sync {
    fn key(&self) -> OnlineKey;
    fn name(&self) -> &str;
    /// The licence note shown with the source.
    fn licence(&self) -> &str;
    /// How old a list may get before it is fetched again.
    fn refresh_after(&self) -> Duration;
    /// The whole list, or what changed since `previous`.
    fn list(&self, previous: Option<&ListState>, ctx: &dyn WorkContext) -> Result<Catalog, SourceError>;
    /// More about one entry, fetched when the user opens it. Default: nothing more.
    fn details(
        &self,
        _entry: &CatalogEntry,
        _ctx: &dyn WorkContext,
    ) -> Result<Option<MetadataRecord>, SourceError> {
        Ok(None)
    }
    /// The files to download for an entry. Default: the files in the entry.
    fn files(&self, entry: &CatalogEntry, _ctx: &dyn WorkContext) -> Result<Vec<RemoteFile>, SourceError> {
        Ok(entry.files.clone())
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
}

/// The factory of online sources.
pub struct OnlineSources;

impl OnlineSources {
    pub fn all(http: Arc<dyn Http>) -> Vec<Arc<dyn OnlineSource>> {
        todo!()
    }
}
