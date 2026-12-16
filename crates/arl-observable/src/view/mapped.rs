// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::cell::RefCell;
use std::rc::Rc;

use crate::{List, ListChange, Notifier, Subscription};

/// One `U` per item of the source, created once and kept.
pub struct Mapped<T, U> {
    source: Rc<dyn List<T>>,
    map: Box<dyn Fn(&T) -> U>,
    items: RefCell<Vec<U>>,
    changed: Notifier<ListChange<U>>,
    subscription: RefCell<Option<Subscription>>,
}

impl<T: Clone + PartialEq + 'static, U: Clone + 'static> Mapped<T, U> {
    pub fn new(source: Rc<dyn List<T>>, map: impl Fn(&T) -> U + 'static) -> Rc<Self> {
        todo!()
    }
}

impl<T: Clone + PartialEq + 'static, U: Clone + 'static> List<U> for Mapped<T, U> {
    fn len(&self) -> usize {
        todo!()
    }

    fn get(&self, at: usize) -> Option<U> {
        todo!()
    }

    fn snapshot(&self) -> Vec<U> {
        todo!()
    }

    fn changed(&self) -> &Notifier<ListChange<U>> {
        &self.changed
    }
}
