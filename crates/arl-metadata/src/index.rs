// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::collections::HashMap;
use std::sync::Arc;

use arl_model::{KnownId, TitleKey};

use crate::KnownGame;

/// All known games from the bulk data, joined by shared external ids; immutable, shared as `Arc`.
pub struct ReferenceIndex {
    games: HashMap<KnownId, KnownGame>,
    by_hash: HashMap<[u8; 20], KnownId>,
    by_slave: HashMap<String, Vec<KnownId>>,
    by_title: HashMap<Arc<str>, Vec<KnownId>>,
}

impl ReferenceIndex {
    /// The game whose archive or disk image has this SHA-1.
    pub fn by_hash(&self, sha1: &[u8; 20]) -> Option<&KnownGame> {
        todo!()
    }

    /// The games installed by a WHDLoad slave of this name.
    pub fn by_slave(&self, name: &str) -> Vec<&KnownGame> {
        todo!()
    }

    /// The games with this title key, in any of its three strengths.
    pub fn by_title(&self, key: &TitleKey) -> Vec<&KnownGame> {
        todo!()
    }

    pub fn get(&self, id: &KnownId) -> Option<&KnownGame> {
        todo!()
    }

    /// Games whose title contains the text, for the manual chooser.
    pub fn search(&self, text: &str) -> Vec<&KnownGame> {
        todo!()
    }
}
