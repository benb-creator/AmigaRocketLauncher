// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::rc::Rc;

use crate::{Category, EntryId, Game, Variant};

/// One item of the grid.
#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    /// Opens a view over everything below the category.
    All(Rc<Category>),
    Category(Rc<Category>),
    Game(Rc<Game>),
    /// One copy of a game (Folders tree).
    Copy(Rc<Game>, Rc<Variant>),
}

impl Entry {
    pub fn id(&self) -> EntryId {
        todo!()
    }

    pub fn game(&self) -> Option<&Rc<Game>> {
        todo!()
    }
}
