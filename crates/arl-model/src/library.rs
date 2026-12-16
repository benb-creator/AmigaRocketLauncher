// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use arl_observable::{ObservableVec, Turn};

use crate::{Game, GameId, GameKey, GameRow, Source, SourceId, Variant, VariantId, VariantRow};

/// All games and sources that are known now.
pub struct Library {
    turn: Rc<Turn>,
    games: Rc<ObservableVec<Rc<Game>>>,
    sources: Rc<ObservableVec<Rc<Source>>>,
    by_id: RefCell<HashMap<GameId, Rc<Game>>>,
    by_key: RefCell<HashMap<GameKey, Rc<Game>>>,
    by_variant: RefCell<HashMap<VariantId, (Rc<Game>, Rc<Variant>)>>,
    /// Shared publisher, developer and genre names.
    strings: RefCell<HashSet<Arc<str>>>,
}

impl Library {
    pub fn new(turn: &Rc<Turn>) -> Rc<Library> {
        Rc::new(Library {
            turn: turn.clone(),
            games: ObservableVec::tracking(),
            sources: ObservableVec::tracking(),
            by_id: RefCell::new(HashMap::new()),
            by_key: RefCell::new(HashMap::new()),
            by_variant: RefCell::new(HashMap::new()),
            strings: RefCell::new(HashSet::new()),
        })
    }

    /// The games that have at least one variant; tracking.
    pub fn games(&self) -> &Rc<ObservableVec<Rc<Game>>> {
        &self.games
    }

    /// The sources that are connected or enabled; tracking. Filled by the `Sources` service.
    pub fn sources(&self) -> &Rc<ObservableVec<Rc<Source>>> {
        &self.sources
    }

    pub fn game(&self, id: GameId) -> Option<Rc<Game>> {
        todo!()
    }

    pub fn variant(&self, id: VariantId) -> Option<(Rc<Game>, Rc<Variant>)> {
        todo!()
    }

    /// Adds a copy; creates the game if no game has that key.
    pub fn add(&self, row: VariantRow, key: GameKey, game: Option<GameRow>) -> (Rc<Game>, Rc<Variant>) {
        todo!()
    }

    pub fn remove_variant(&self, id: VariantId) {
        todo!()
    }

    pub fn remove_source(&self, source: &SourceId) {
        todo!()
    }

    /// Moves the variant to the game with that key; merges or splits games.
    pub fn set_key(&self, variant: &Rc<Variant>, key: GameKey) {
        todo!()
    }

    /// The shared copy of a text.
    pub fn shared(&self, text: &str) -> Arc<str> {
        todo!()
    }
}
