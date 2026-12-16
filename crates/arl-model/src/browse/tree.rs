// Stub declarations: remove this line when the bodies are written.
#![allow(dead_code)]

use std::rc::Rc;

use arl_observable::Value;
use serde::{Deserialize, Serialize};

use crate::{Category, Classifier};

/// One of the 13 trees of the Browse-by panel; the UI takes its name and icon from the id.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TreeId {
    #[default]
    All,
    RecentlyPlayed,
    Favourites,
    RecentlyAdded,
    Genres,
    Folders,
    Years,
    Publishers,
    Players,
    AmigaModel,
    Controls,
    Languages,
    AppsAndDemos,
}

/// One tree over all games of the library, kept up to date step by step.
pub struct CategoryTree {
    id: TreeId,
    /// Visible games in the tree.
    count: Value<u32>,
    root: Rc<Category>,
    classifier: Box<dyn Classifier>,
}

impl CategoryTree {
    pub fn id(&self) -> TreeId {
        self.id
    }

    pub fn count(&self) -> &Value<u32> {
        &self.count
    }

    pub fn root(&self) -> &Rc<Category> {
        &self.root
    }
}

impl PartialEq for CategoryTree {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl std::fmt::Debug for CategoryTree {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("CategoryTree").field(&self.id).finish()
    }
}
