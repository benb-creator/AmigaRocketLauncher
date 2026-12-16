// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::cell::RefCell;

use crate::{Notifier, Subscription};

/// One observable value.
pub struct Value<T> {
    value: RefCell<T>,
    changed: Notifier<T>,
}

impl<T: Clone + PartialEq + 'static> Value<T> {
    pub fn new(value: T) -> Self {
        Value { value: RefCell::new(value), changed: Notifier::new() }
    }

    pub fn get(&self) -> T {
        todo!()
    }

    /// Stores and notifies, unless the value is equal.
    pub fn set(&self, value: T) {
        todo!()
    }

    /// The event is the new value.
    pub fn changed(&self) -> &Notifier<T> {
        &self.changed
    }

    /// Calls the listener now and after every change.
    pub fn observe(&self, listener: impl Fn(&T) + 'static) -> Subscription {
        todo!()
    }
}
