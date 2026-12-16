// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::sync::Arc;

use arl_model::GenreId;

use crate::ProviderError;

/// The genre tree of `metadata.md` 3.3, read from `data/db/genres.json`.
pub struct GenreTree {
    genres: Vec<GenreId>,
}

impl GenreTree {
    pub fn from_json(text: &str) -> Result<GenreTree, ProviderError> {
        todo!()
    }

    /// All genres, parents before children.
    pub fn all(&self) -> &[GenreId] {
        &self.genres
    }

    pub fn parent(&self, genre: &GenreId) -> Option<GenreId> {
        todo!()
    }

    /// The key of the genre's name in the UI's text table.
    pub fn name_key(&self, genre: &GenreId) -> &str {
        todo!()
    }
}

/// Maps the genre labels of providers to genres (keyword rules of `metadata.md` 3.4).
pub struct GenreMapper {
    tree: Arc<GenreTree>,
}

impl GenreMapper {
    pub fn new(tree: Arc<GenreTree>) -> GenreMapper {
        GenreMapper { tree }
    }

    /// The primary genre and the secondary ones.
    pub fn map(&self, labels: &[String]) -> (Option<GenreId>, Vec<GenreId>) {
        todo!()
    }
}
