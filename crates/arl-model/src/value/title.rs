// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::{Kind, KnownId, Year};

/// A normalised title (`metadata.md` 2.4) in three strengths.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TitleKey {
    /// Folded, articles and punctuation removed, numbers unified.
    pub full: Arc<str>,
    /// As `full`, without the subtitle.
    pub main: Arc<str>,
    /// As `full`, without spaces.
    pub compact: Arc<str>,
}

impl TitleKey {
    pub fn of(title: &str) -> TitleKey {
        todo!()
    }
}

/// What makes two copies the same game: one `Game` per key.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GameKey {
    /// Matched to the reference index.
    Known(KnownId),
    /// Not matched: the normalised title with year and kind.
    Title { key: TitleKey, year: Option<Year>, kind: Kind },
}
