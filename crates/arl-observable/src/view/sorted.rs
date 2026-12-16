// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::cell::RefCell;
use std::cmp::Ordering;
use std::rc::Rc;

use crate::{List, ListChange, Notifier, Subscription};

/// The items of the source in the given order; stable.
pub struct Sorted<T> {
    source: Rc<dyn List<T>>,
    order: RefCell<Box<dyn Fn(&T, &T) -> Ordering>>,
    items: RefCell<Vec<T>>,
    changed: Notifier<ListChange<T>>,
    subscription: RefCell<Option<Subscription>>,
}

impl<T: Clone + PartialEq + 'static> Sorted<T> {
    pub fn new(source: Rc<dyn List<T>>, order: impl Fn(&T, &T) -> Ordering + 'static) -> Rc<Self> {
        todo!()
    }

    /// Replaces the order; emits Reset.
    pub fn set_order(&self, order: impl Fn(&T, &T) -> Ordering + 'static) {
        todo!()
    }
}

impl<T: Clone + PartialEq + 'static> List<T> for Sorted<T> {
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
