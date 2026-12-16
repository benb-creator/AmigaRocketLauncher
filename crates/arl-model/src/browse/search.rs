// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::rc::Rc;
use std::sync::Arc;

use arl_observable::{List, Value};

use crate::{Category, Game, Library, TreeId};

/// Search over titles, publishers and developers; ignores filters and source ticks.
pub struct Search {
    library: Rc<Library>,
    query: Value<Arc<str>>,
    online_count: Value<u32>,
}

impl Search {
    pub fn new(library: &Rc<Library>) -> Rc<Search> {
        todo!()
    }

    pub fn query(&self) -> &Value<Arc<str>> {
        &self.query
    }

    pub fn local(&self) -> Rc<dyn List<Rc<Game>>> {
        todo!()
    }

    pub fn online(&self) -> Rc<dyn List<Rc<Game>>> {
        todo!()
    }

    pub fn categories(&self) -> Rc<dyn List<CategoryMatch>> {
        todo!()
    }

    /// Online games that match, also while the switch is on Local.
    pub fn online_count(&self) -> &Value<u32> {
        &self.online_count
    }
}

/// A category whose name matches the query.
#[derive(Clone, Debug, PartialEq)]
pub struct CategoryMatch {
    pub tree: TreeId,
    pub category: Rc<Category>,
    pub count: u32,
}
