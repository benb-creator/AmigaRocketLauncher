// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::sync::Arc;

use arl_model::{KnownId, MatchState};

use crate::{Clues, ReferenceIndex};

/// Identifies a game in the reference index: embedded id, hash, slave name, exact title, fuzzy.
pub struct Matcher {
    index: Arc<ReferenceIndex>,
}

impl Matcher {
    pub fn new(index: Arc<ReferenceIndex>) -> Matcher {
        Matcher { index }
    }

    /// The match state and, when unsure, the candidates.
    pub fn matches(&self, clues: &Clues) -> (MatchState, Vec<KnownId>) {
        todo!()
    }
}
