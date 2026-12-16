// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::cell::RefCell;
use std::rc::Rc;

use crate::{List, ListChange, Notifier, Subscription};

/// The items of the source that pass `keep`, in the source's order.
pub struct Filtered<T> {
    source: Rc<dyn List<T>>,
    keep: RefCell<Box<dyn Fn(&T) -> bool>>,
    items: RefCell<Vec<T>>,
    changed: Notifier<ListChange<T>>,
    subscription: RefCell<Option<Subscription>>,
}

impl<T: Clone + PartialEq + 'static> Filtered<T> {
    pub fn new(source: Rc<dyn List<T>>, keep: impl Fn(&T) -> bool + 'static) -> Rc<Self> {
        todo!()
    }

    /// Replaces the test; emits Reset.
    pub fn set_keep(&self, keep: impl Fn(&T) -> bool + 'static) {
        todo!()
    }
}

impl<T: Clone + PartialEq + 'static> List<T> for Filtered<T> {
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
