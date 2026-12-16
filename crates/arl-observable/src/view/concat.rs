// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::cell::RefCell;
use std::rc::Rc;

use crate::{List, ListChange, Notifier, Subscription};

/// Several lists one after another.
pub struct Concat<T> {
    lists: Vec<Rc<dyn List<T>>>,
    changed: Notifier<ListChange<T>>,
    subscriptions: RefCell<Vec<Subscription>>,
}

impl<T: Clone + PartialEq + 'static> Concat<T> {
    pub fn new(lists: Vec<Rc<dyn List<T>>>) -> Rc<Self> {
        todo!()
    }
}

impl<T: Clone + PartialEq + 'static> List<T> for Concat<T> {
    fn len(&self) -> usize {
        todo!()
    }

    fn get(&self, at: usize) -> Option<T> {
        todo!()
    }

    fn snapshot(&self) -> Vec<T> {
        todo!()
    }

    fn changed(&self) -> &Notifier<ListChange<T>> {
        &self.changed
    }
}
