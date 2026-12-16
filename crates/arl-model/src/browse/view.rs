// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::rc::Rc;

use arl_observable::{List, Value};

use crate::{Category, Entry, EntryId, Section};

/// What the grid shows for the current node: "All", the child categories, then the games.
pub struct LibraryView {
    category: Rc<Category>,
    entries: Rc<dyn List<Entry>>,
    sections: Value<Rc<[Section]>>,
    game_count: Value<u32>,
    online_only_count: Value<u32>,
}

impl LibraryView {
    pub fn category(&self) -> Rc<Category> {
        self.category.clone()
    }

    pub fn entries(&self) -> Rc<dyn List<Entry>> {
        self.entries.clone()
    }

    pub fn position(&self, id: EntryId) -> Option<usize> {
        todo!()
    }

    /// The index for jumping; recomputed once per turn.
    pub fn sections(&self) -> &Value<Rc<[Section]>> {
        &self.sections
    }

    pub fn game_count(&self) -> &Value<u32> {
        &self.game_count
    }

    /// Games here that exist only online (also counted while the switch is on Local).
    pub fn online_only_count(&self) -> &Value<u32> {
        &self.online_only_count
    }
}

impl PartialEq for LibraryView {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl std::fmt::Debug for LibraryView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("LibraryView").field(self.category.id()).finish()
    }
}
