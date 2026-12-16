// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::rc::Rc;

use arl_model::{Candidate, Details, Game, KnownId, LibraryView};
use arl_observable::List;

use crate::{Context, Job};

/// Identifies games and fetches, merges and stores their metadata.
pub struct Metadata {
    ctx: Context,
}

impl Metadata {
    pub fn new(ctx: &Context) -> Rc<Metadata> {
        Rc::new(Metadata { ctx: ctx.clone() })
    }

    /// Returns at once and fills the object when the database answers and whenever a fetch brings more.
    pub fn details(&self, game: &Rc<Game>) -> Rc<Details> {
        todo!()
    }

    /// Puts the covers of these games first; drops waiting requests of games that left.
    pub fn want_covers(&self, games: &[Rc<Game>]) {
        todo!()
    }

    pub fn estimate(&self, scope: &Scope) -> RefetchEstimate {
        todo!()
    }

    pub fn refetch(&self, scope: Scope) -> Rc<Job> {
        todo!()
    }

    /// Games whose match is unsure.
    pub fn unsure(&self) -> Rc<dyn List<Rc<Game>>> {
        todo!()
    }

    /// Games of the reference index whose title contains the text.
    pub fn candidates_for(&self, game: &Rc<Game>, text: &str, then: impl FnOnce(Vec<Candidate>) + 'static) {
        todo!()
    }

    /// The user's match; never overwritten.
    pub fn choose(&self, game: &Rc<Game>, known: &KnownId) {
        todo!()
    }

    pub fn none_of_these(&self, game: &Rc<Game>) {
        todo!()
    }
}

/// Which games a refetch covers.
#[derive(Clone, Debug)]
pub enum Scope {
    Game(Rc<Game>),
    View(Rc<LibraryView>),
    All,
}

/// What a refetch would cost.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RefetchEstimate {
    pub games: u32,
    pub seconds: u32,
}
