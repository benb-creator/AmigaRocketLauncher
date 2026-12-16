//! Identification and metadata: the reference index, the matcher, providers, genres, merging.

pub mod genre;
pub mod index;
pub mod matcher;
pub mod merge;
pub mod provider;

pub use genre::{GenreMapper, GenreTree, Mapping, Naming};
pub use index::Reference;
pub use index::ReferenceIndex;
pub use matcher::Matcher;
pub use merge::{MergePolicy, MergedMetadata, Merger, MetadataField};
pub use provider::{Clues, KnownGame, Provider, ProviderError, Providers};
pub use provider::{amigavision::AmigaVision, whdload_db::WhdloadDb};
pub use provider::{
    catalog::OnlineCatalog,
    local::{LocalCopy, LocalFiles, PegasusBlock},
};
pub use provider::{
    libretro::LibretroThumbnails, whdload_de::WhdloadDe, wikidata::Wikidata, wikipedia::Wikipedia,
};
