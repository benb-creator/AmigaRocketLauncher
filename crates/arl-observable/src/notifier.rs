// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

/// A list of listeners for events of type `E`; delivery is queued and never nested.
pub struct Notifier<E> {
    listeners: RefCell<Vec<Weak<dyn Fn(&E)>>>,
    attached: RefCell<Vec<Rc<dyn Fn(&E)>>>,
    queue: RefCell<VecDeque<E>>,
    delivering: Cell<bool>,
}

impl<E: 'static> Notifier<E> {
    pub fn new() -> Self {
        Notifier {
            listeners: RefCell::new(Vec::new()),
            attached: RefCell::new(Vec::new()),
            queue: RefCell::new(VecDeque::new()),
            delivering: Cell::new(false),
        }
    }

    /// The listener lives as long as the returned Subscription.
    pub fn subscribe(&self, listener: impl Fn(&E) + 'static) -> Subscription {
        todo!()
    }

    /// As subscribe(), for a listener that needs its owner; ends also when the owner is gone.
    pub fn subscribe_weak<O: 'static>(
        &self,
        owner: &Rc<O>,
        listener: impl Fn(&O, &E) + 'static,
    ) -> Subscription {
        todo!()
    }

    /// The listener lives as long as this notifier.
    pub fn attach(&self, listener: impl Fn(&E) + 'static) {
        todo!()
    }

    /// Queues the event; delivers now unless this notifier is already delivering.
    pub fn emit(&self, event: E) {
        todo!()
    }

    pub fn has_listeners(&self) -> bool {
        todo!()
    }
}

impl<E: 'static> Default for Notifier<E> {
    fn default() -> Self {
        Self::new()
    }
}

/// Owns one listener; dropping it unsubscribes.
#[must_use = "dropping a Subscription ends it"]
pub struct Subscription {
    listener: Rc<dyn Any>,
}

/// A bag of subscriptions that end together (all of one widget, one service).
#[derive(Default)]
pub struct Subscriptions {
    list: Vec<Subscription>,
}

impl Subscriptions {
    pub fn add(&mut self, subscription: Subscription) {
        todo!()
    }

    pub fn clear(&mut self) {
        todo!()
    }
}
