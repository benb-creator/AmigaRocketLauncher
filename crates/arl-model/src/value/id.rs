use std::sync::Arc;

use serde::{Deserialize, Serialize};

/// A game's id, given by the database; stable while the database lives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct GameId(pub u32);

/// A variant's id, given by the database; stable while the database lives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct VariantId(pub u32);

/// A stick's UUID from its marker file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct StickId(pub [u8; 16]);

/// The key of an online source: "amigaland", "archive.org", "aminet".
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct OnlineKey(pub Arc<str>);

/// A place games come from.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SourceId {
    Device,
    Stick(StickId),
    Online(OnlineKey),
}

/// A category's stable path text: "genre:shooter/shmup/horizontal".
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CategoryId(pub Arc<str>);

/// An entry of the grid; stable while the entry exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct EntryId(pub u64);

/// A game of the reference index: "hol:1535", "wd:Q2269628", "av:4711".
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct KnownId(pub Arc<str>);

/// A metadata provider: "amigavision", "wikidata", "user".
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ProviderId(pub Arc<str>);
