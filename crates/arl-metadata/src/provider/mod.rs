//! Metadata providers: one Adapter per site or data file.

use std::path::Path;
use std::sync::Arc;

use arl_model::{
    Credit, Format, Hashes, ImageRef, KnownId, MetadataRecord, ParsedName, ProviderId, Year,
};
use arl_net::{Cancelled, Http, HttpError, Proceed, Request, WorkContext};

pub mod amigavision;
pub mod catalog;
pub mod libretro;
pub mod local;
pub mod whdload_db;
pub mod whdload_de;
pub mod wikidata;
pub mod wikipedia;

/// A source of metadata about games.
pub trait Provider: Send + Sync {
    fn id(&self) -> ProviderId;
    fn credit(&self) -> Credit;
    /// Loads or refreshes bulk data. Default: none.
    fn refresh(&self, _ctx: &dyn WorkContext) -> Result<(), ProviderError> {
        Ok(())
    }
    fn record(
        &self,
        known: Option<&KnownGame>,
        clues: &Clues,
        ctx: &dyn WorkContext,
    ) -> Result<Option<MetadataRecord>, ProviderError>;
    /// Fetches a remote image of a record into a file. Default: plain download, or a copy of a local file.
    fn image(&self, reference: &ImageRef, into: &Path, ctx: &dyn WorkContext) -> Result<(), ProviderError> {
        match reference {
            ImageRef::Remote(address) => {
                let progress = |_: u64, _: Option<u64>| match ctx.checkpoint() {
                    Ok(()) => Proceed::Continue,
                    Err(Cancelled) => Proceed::Stop,
                };
                ctx.http().download(&Request::new(address.as_str()), into, &progress)?;
            }
            ImageRef::File(path) => {
                std::fs::copy(path, into)?;
            }
        }
        Ok(())
    }
}

/// What is known about a copy, for matching and for providers without a known id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clues {
    pub name: ParsedName,
    pub format: Format,
    /// Names of the WHDLoad slaves.
    pub slaves: Vec<String>,
    pub hashes: Vec<Hashes>,
    pub embedded_ids: Vec<KnownId>,
}

/// A game of the reference index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnownGame {
    pub id: KnownId,
    /// Its ids at all sites.
    pub ids: Vec<KnownId>,
    pub title: String,
    pub year: Option<Year>,
    pub publisher: Option<String>,
}

/// Why a provider could not give a record.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ProviderError {
    #[error(transparent)]
    Http(#[from] HttpError),
    /// The data was not what the provider expected.
    #[error("unexpected data: {0}")]
    Format(String),
    #[error("cancelled")]
    Cancelled,
    #[error("i/o: {0}")]
    Io(String),
}

impl From<std::io::Error> for ProviderError {
    fn from(error: std::io::Error) -> Self {
        ProviderError::Io(error.to_string())
    }
}

impl From<Cancelled> for ProviderError {
    fn from(_: Cancelled) -> Self {
        ProviderError::Cancelled
    }
}

/// The factory of providers.
pub struct Providers;

impl Providers {
    /// `install` is the data folder of the installation (`data/db/`).
    pub fn all(http: Arc<dyn Http>, install: &Path) -> Vec<Arc<dyn Provider>> {
        let _ = (http, install);
        todo!()
    }
}
