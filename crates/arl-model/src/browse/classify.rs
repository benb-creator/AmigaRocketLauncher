use std::rc::Rc;

use crate::{CategoryId, CategoryName, Entry, Game, GameChange};

/// Says under which paths of one tree a game is listed (Strategy, one per tree).
pub trait Classifier {
    /// The paths under which the game is listed in this tree; each with the entry to show there.
    fn place(&self, game: &Rc<Game>) -> Vec<(CategoryPath, Entry)>;
    /// True if this change of a game can move it.
    fn affected_by(&self, change: &GameChange) -> bool;
}

/// A path from the top of a tree: id and name of each level; empty for the root.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CategoryPath(pub Vec<(CategoryId, CategoryName)>);
