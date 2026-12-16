// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::cell::RefCell;
use std::rc::Rc;

use crate::{Notifier, Observable, Subscription};

/// A change of an ordered collection or view.
#[derive(Clone, Debug, PartialEq)]
pub enum ListChange<T> {
    Inserted { at: usize, item: T },
    Removed { at: usize, item: T },
    Moved { from: usize, to: usize, item: T },
    /// The item reported a change of its own and kept its place.
    Changed { at: usize, item: T },
    /// The whole content was replaced.
    Reset,
}

/// Read interface of every ordered collection and view.
pub trait List<T: Clone + 'static> {
    fn len(&self) -> usize;
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
    fn get(&self, at: usize) -> Option<T>;
    fn snapshot(&self) -> Vec<T>;
    fn changed(&self) -> &Notifier<ListChange<T>>;
}

/// An ordered, observable collection.
pub struct ObservableVec<T> {
    items: RefCell<Vec<T>>,
    changed: Notifier<ListChange<T>>,
    /// Set by tracking(): subscribes to one item and calls back when it changes.
    tracker: Option<fn(&T, Rc<dyn Fn()>) -> Subscription>,
    tracked: RefCell<Vec<Subscription>>,
}

impl<T: Clone + PartialEq + 'static> ObservableVec<T> {
    pub fn new() -> Rc<Self> {
        Rc::new(ObservableVec {
            items: RefCell::new(Vec::new()),
            changed: Notifier::new(),
            tracker: None,
            tracked: RefCell::new(Vec::new()),
        })
    }

    /// A collection of observable objects that forwards their changes as ListChange::Changed.
    pub fn tracking() -> Rc<Self>
    where
        T: Tracked,
    {
        Rc::new(ObservableVec {
            items: RefCell::new(Vec::new()),
            changed: Notifier::new(),
            tracker: Some(T::track),
            tracked: RefCell::new(Vec::new()),
        })
    }

    pub fn insert(&self, at: usize, item: T) {
        todo!()
    }

    pub fn push(&self, item: T) {
        todo!()
    }

    pub fn remove(&self, item: &T) -> bool {
        todo!()
    }

    pub fn remove_at(&self, at: usize) -> T {
        todo!()
    }

    pub fn move_to(&self, from: usize, to: usize) {
        todo!()
    }

    /// Emits Reset.
    pub fn replace_all(&self, items: Vec<T>) {
        todo!()
    }

    /// Emits Changed.
    pub fn notify_changed(&self, item: &T) {
        todo!()
    }

    pub fn position(&self, item: &T) -> Option<usize> {
        todo!()
    }
}

impl<T: Clone + PartialEq + 'static> List<T> for ObservableVec<T> {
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

/// An item whose own changes a tracking collection forwards.
pub trait Tracked {
    fn track(&self, changed: Rc<dyn Fn()>) -> Subscription;
}

impl<O: Observable + 'static> Tracked for Rc<O> {
    fn track(&self, changed: Rc<dyn Fn()>) -> Subscription {
        todo!()
    }
}
