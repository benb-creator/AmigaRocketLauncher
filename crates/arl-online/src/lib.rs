//! Online sources: one client per site, each with its own parsing; they share only `Http`.

pub mod amigaland;
pub mod aminet;
pub mod archive_org;
pub mod dream17;
pub mod itch;
pub mod source;

pub use source::{Catalog, ListState, OnlineSource, OnlineSources, SourceError};
