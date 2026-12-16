// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::rc::{Rc, Weak};
use std::sync::Arc;

use arl_observable::{List, ObservableVec, Value};

use crate::{
    AmigaModel, CategoryId, ControlDevice, Entry, Game, GenreId, Kind, Language, Players, TreeId,
    Year,
};

/// The name of a category: a key the UI turns into words, or a text from the data.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum CategoryName {
    /// The root of a tree.
    Tree(TreeId),
    Genre(GenreId),
    /// The first year of a decade.
    Decade(u16),
    Year(Year),
    Players(Players),
    Model(AmigaModel),
    Control(ControlDevice),
    Language(Language),
    Kind(Kind),
    /// A publisher, source or folder name.
    Text(Arc<str>),
}

/// A node of a category tree.
pub struct Category {
    id: CategoryId,
    name: CategoryName,
    parent: Option<Weak<Category>>,
    /// All children, also those without visible games.
    children: Rc<ObservableVec<Rc<Category>>>,
    /// The entries assigned to this node itself.
    entries: Rc<ObservableVec<Entry>>,
    count: Value<u32>,
    mosaic: Value<Rc<[Rc<Game>]>>,
    has_all: bool,
}

impl Category {
    pub fn new(
        id: CategoryId,
        name: CategoryName,
        parent: Option<&Rc<Category>>,
        has_all: bool,
    ) -> Rc<Category> {
        Rc::new(Category {
            id,
            name,
            parent: parent.map(Rc::downgrade),
            children: ObservableVec::new(),
            entries: ObservableVec::new(),
            count: Value::new(0),
            mosaic: Value::new(Rc::from([])),
            has_all,
        })
    }

    pub fn id(&self) -> &CategoryId {
        &self.id
    }

    pub fn name(&self) -> CategoryName {
        self.name.clone()
    }

    /// The nodes from the root down to this one.
    pub fn path(&self) -> Vec<Rc<Category>> {
        todo!()
    }

    /// The children with visible games.
    pub fn children(&self) -> Rc<dyn List<Rc<Category>>> {
        todo!()
    }

    /// Visible games below this node.
    pub fn count(&self) -> &Value<u32> {
        &self.count
    }

    /// Up to four games for the tile, best rated first.
    pub fn mosaic(&self) -> &Value<Rc<[Rc<Game>]>> {
        &self.mosaic
    }

    /// True if the node shows an "All" entry.
    pub fn has_all(&self) -> bool {
        self.has_all
    }
}

impl PartialEq for Category {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl std::fmt::Debug for Category {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Category").field(self.id()).finish()
    }
}
