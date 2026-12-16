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
    /// Stable while the database lives: made of the game id, the variant id or the category's path
    /// text, with the kind of entry in the top bits.
    pub fn id(&self) -> EntryId {
        let (kind, value) = match self {
            Entry::Game(game) => (1, u64::from(game.id().0)),
            Entry::Copy(_, variant) => (2, u64::from(variant.id().0)),
            Entry::Category(category) => (3, fnv(&category.id().0)),
            Entry::All(category) => (4, fnv(&category.id().0)),
        };
        EntryId(kind << 60 | value & ((1 << 60) - 1))
    }

    pub fn game(&self) -> Option<&Rc<Game>> {
        match self {
            Entry::Game(game) | Entry::Copy(game, _) => Some(game),
            Entry::All(_) | Entry::Category(_) => None,
        }
    }
}

/// FNV-1a, 64 bits: a hash that is the same in every run.
fn fnv(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::tests::{game_row, key, stick, variant_row};
    use crate::value::sample::floppies;
    use crate::{CategoryId, CategoryName, TreeId};

    #[test]
    fn ids_differ_by_kind_and_stay_by_content() {
        let game = Game::new(game_row(7, key("Agony"), "Agony"));
        let variant = Variant::new(variant_row(7, stick(1), floppies(1)));
        let category = |text: &str| {
            Category::new(
                CategoryId(text.into()),
                CategoryName::Tree(TreeId::Genres),
                None,
                true,
            )
        };
        let shooter = category("genre:shooter");
        let entries = [
            Entry::Game(game.clone()),
            Entry::Copy(game.clone(), variant),
            Entry::Category(shooter.clone()),
            Entry::All(shooter),
        ];
        let ids: Vec<EntryId> = entries.iter().map(Entry::id).collect();
        for (at, id) in ids.iter().enumerate() {
            assert!(!ids[at + 1..].contains(id), "{ids:?}");
        }
        // Another object of the same category has the same id.
        assert_eq!(Entry::Category(category("genre:shooter")).id(), ids[2]);
        assert_ne!(Entry::Category(category("genre:platform")).id(), ids[2]);
        assert_eq!(entries[1].game(), Some(&game));
        assert_eq!(entries[3].game(), None);
    }
}
