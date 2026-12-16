// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::rc::Rc;

use arl_observable::{List, Notifier, ObservableVec, Prop, Value, observable};
use serde::{Deserialize, Serialize};

use crate::{FacetValue, Facet, Library};

/// One filter row of the View panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FilterId {
    Genre,
    Year,
    Players,
    Model,
    Controls,
    Rating,
    Format,
    Language,
    Kind,
    Favourite,
    NeverPlayed,
    Manual,
}

/// All filters; ticked values within a filter are alternatives, filters combine.
pub struct Filters {
    list: Rc<ObservableVec<Rc<Filter>>>,
    active_count: Value<u32>,
}

impl Filters {
    pub fn new(library: &Rc<Library>) -> Rc<Filters> {
        todo!()
    }

    pub fn list(&self) -> Rc<dyn List<Rc<Filter>>> {
        self.list.clone()
    }

    /// The number of filters with a ticked value.
    pub fn active_count(&self) -> &Value<u32> {
        &self.active_count
    }

    pub fn reset(&self) {
        todo!()
    }
}

/// One filter: its facet and its values.
pub struct Filter {
    id: FilterId,
    facet: Box<dyn Facet>,
    values: Rc<ObservableVec<Rc<FilterValue>>>,
}

impl Filter {
    pub fn id(&self) -> FilterId {
        self.id
    }

    pub fn values(&self) -> Rc<dyn List<Rc<FilterValue>>> {
        self.values.clone()
    }
}

impl PartialEq for Filter {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

observable! {
    /// One value a filter offers.
    pub struct FilterValue: FilterValueChange {
        value: FacetValue,
        ticked / set_ticked: bool => Ticked,
        /// Games that would remain with this value ticked.
        count / set_count: u32 => Count,
    }
}

impl FilterValue {
    pub fn new(value: FacetValue) -> Rc<FilterValue> {
        Rc::new(FilterValue {
            value,
            ticked: Prop::new(false),
            count: Prop::new(0),
            changed: Notifier::new(),
        })
    }
}

impl std::fmt::Debug for Filter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Filter").field(&self.id).finish()
    }
}
