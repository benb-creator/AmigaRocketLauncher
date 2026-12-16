//! Metadata providers: one Adapter per site or data file.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use arl_model::{
    Credit, Format, Hashes, ImageRef, KnownId, Language, MetadataRecord, ParsedName, ProviderId,
    Year,
};
use arl_net::{Cancelled, HttpError, Proceed, Request, WorkContext};

use crate::Reference;
use amigavision::AmigaVision;
use catalog::OnlineCatalog;
use libretro::LibretroThumbnails;
use whdload_db::WhdloadDb;
use whdload_de::WhdloadDe;
use wikidata::Wikidata;
use wikipedia::Wikipedia;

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
    fn image(
        &self,
        reference: &ImageRef,
        into: &Path,
        ctx: &dyn WorkContext,
    ) -> Result<(), ProviderError> {
        match reference {
            ImageRef::Remote(address) => {
                let progress = |_: u64, _: Option<u64>| match ctx.checkpoint() {
                    Ok(()) => Proceed::Continue,
                    Err(Cancelled) => Proceed::Stop,
                };
                ctx.http()
                    .download(&Request::new(address.as_str()), into, &progress)?;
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

/// The providers shared by all games; `LocalFiles` is made per copy.
pub struct Providers {
    pub amigavision: Arc<AmigaVision>,
    pub whdload_db: Arc<WhdloadDb>,
    pub wikidata: Arc<Wikidata>,
    pub wikipedia: Arc<Wikipedia>,
    pub catalog: Arc<OnlineCatalog>,
    pub libretro: Arc<LibretroThumbnails>,
    pub whdload_de: Arc<WhdloadDe>,
}

impl Providers {
    /// `data` is the installation's data folder, with the shipped snapshots in `db/`; `cache`
    /// keeps what a refresh fetched; `whdboot` are Amiberry's WHDBooter folders, the user's first.
    pub fn all(data: &Path, cache: &Path, whdboot: &[PathBuf], language: Language) -> Providers {
        let (snapshots, saved) = (data.join("db"), cache.join("db"));
        let wikidata = Arc::new(Wikidata::open(
            &snapshots.join(Wikidata::FILE),
            saved.join(Wikidata::FILE),
        ));
        Providers {
            amigavision: Arc::new(AmigaVision::open(
                &snapshots.join(AmigaVision::FILE),
                saved.join(AmigaVision::FILE),
            )),
            whdload_db: Arc::new(WhdloadDb::open(whdboot)),
            wikipedia: Arc::new(Wikipedia::open(
                wikidata.clone(),
                language,
                &snapshots.join(Wikipedia::FILE),
                saved.join(Wikipedia::FILE),
            )),
            wikidata,
            catalog: Arc::new(OnlineCatalog::new()),
            libretro: Arc::new(LibretroThumbnails::open(
                saved.join(LibretroThumbnails::FILE),
            )),
            whdload_de: Arc::new(WhdloadDe),
        }
    }

    /// The providers that answer from data in memory, in the order of the titles' merge.
    pub fn offline(&self) -> [Arc<dyn Provider>; 4] {
        [
            self.amigavision.clone(),
            self.wikidata.clone(),
            self.catalog.clone(),
            self.whdload_db.clone(),
        ]
    }

    /// The providers that ask a site for each game.
    pub fn online(&self) -> [Arc<dyn Provider>; 3] {
        [
            self.whdload_de.clone(),
            self.wikipedia.clone(),
            self.libretro.clone(),
        ]
    }

    /// The providers with bulk data that a refresh fetches anew; Wikipedia after the Wikidata
    /// whose articles it asks for.
    pub fn bulk(&self) -> [Arc<dyn Provider>; 4] {
        [
            self.amigavision.clone(),
            self.wikidata.clone(),
            self.wikipedia.clone(),
            self.libretro.clone(),
        ]
    }

    /// The bulk data for the reference index.
    pub fn references(&self) -> Vec<Reference> {
        let mut references = self.amigavision.references();
        references.extend(self.whdload_db.references());
        references.extend(self.wikidata.references());
        references
    }

    /// The credit of a shared provider.
    pub fn credit(&self, id: &ProviderId) -> Option<Credit> {
        self.offline()
            .into_iter()
            .chain(self.online())
            .find(|provider| provider.id() == *id)
            .map(|provider| provider.credit())
    }
}
