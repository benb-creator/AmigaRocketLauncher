// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::cell::RefCell;
use std::rc::Rc;

use arl_observable::{List, Turn, Value};
use serde::{Deserialize, Serialize};

use crate::{
    Category, CategoryId, CategoryTree, FacetValue, FilterId, Filters, Library, LibraryView,
    Search, SortOrder, TreeId, Visibility,
};

/// Where the user is and what the grid shows.
pub struct Browser {
    library: Rc<Library>,
    trees: Rc<dyn List<Rc<CategoryTree>>>,
    visibility: Rc<Visibility>,
    filters: Rc<Filters>,
    search: Rc<Search>,
    view: Value<Rc<LibraryView>>,
    tree: RefCell<TreeId>,
    path: RefCell<Vec<Rc<Category>>>,
    sort: Value<SortOrder>,
}

impl Browser {
    pub fn new(library: &Rc<Library>, turn: &Rc<Turn>) -> Rc<Browser> {
        todo!()
    }

    /// The trees with visible games.
    pub fn trees(&self) -> Rc<dyn List<Rc<CategoryTree>>> {
        self.trees.clone()
    }

    pub fn visibility(&self) -> &Rc<Visibility> {
        &self.visibility
    }

    pub fn filters(&self) -> &Rc<Filters> {
        &self.filters
    }

    pub fn search(&self) -> &Rc<Search> {
        &self.search
    }

    /// Replaced when tree or node changes.
    pub fn view(&self) -> &Value<Rc<LibraryView>> {
        &self.view
    }

    pub fn path(&self) -> Vec<Rc<Category>> {
        todo!()
    }

    pub fn open(&self, tree: TreeId) {
        todo!()
    }

    pub fn enter(&self, category: &Rc<Category>) {
        todo!()
    }

    /// Goes up one level; false at the top of a tree.
    pub fn back(&self) -> bool {
        todo!()
    }

    /// The order of the current tree.
    pub fn sort(&self) -> &Value<SortOrder> {
        &self.sort
    }

    pub fn set_sort(&self, order: SortOrder) {
        todo!()
    }

    /// The state to store in the session.
    pub fn state(&self) -> BrowserState {
        todo!()
    }

    pub fn restore(&self, state: &BrowserState) {
        todo!()
    }
}

/// What the session stores of the browser; the default is the top of "All games".
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserState {
    pub tree: TreeId,
    /// The node path below the tree's root.
    pub path: Vec<CategoryId>,
    pub show_online: bool,
    pub filters: Vec<(FilterId, Vec<FacetValue>)>,
    pub sorts: Vec<(TreeId, SortOrder)>,
}
