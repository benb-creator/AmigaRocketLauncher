// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::cell::RefCell;
use std::hash::Hash;
use std::rc::Rc;

use crate::{List, ObservableMap, ObservableVec, Subscription};

/// The items of the source in groups by key; an item can be in several groups.
pub struct Grouped<K, T> {
    source: Rc<dyn List<T>>,
    keys: Box<dyn Fn(&T) -> Vec<K>>,
    groups: ObservableMap<K, Rc<ObservableVec<T>>>,
    subscription: RefCell<Option<Subscription>>,
}

impl<K: Clone + Eq + Hash + 'static, T: Clone + PartialEq + 'static> Grouped<K, T> {
    pub fn new(source: Rc<dyn List<T>>, keys: impl Fn(&T) -> Vec<K> + 'static) -> Rc<Self> {
        todo!()
    }

    pub fn groups(&self) -> &ObservableMap<K, Rc<ObservableVec<T>>> {
        &self.groups
    }
}
