// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::Hash;

use crate::Notifier;

/// A change of an ObservableMap.
#[derive(Clone, Debug, PartialEq)]
pub enum MapChange<K, V> {
    Added { key: K, value: V },
    Removed { key: K, value: V },
    Replaced { key: K, old: V, new: V },
    Reset,
}

/// A keyed, observable collection; keys keep the order in which they were added.
pub struct ObservableMap<K, V> {
    entries: RefCell<Vec<(K, V)>>,
    index: RefCell<HashMap<K, usize>>,
    changed: Notifier<MapChange<K, V>>,
}

impl<K: Clone + Eq + Hash + 'static, V: Clone + 'static> ObservableMap<K, V> {
    pub fn new() -> Self {
        ObservableMap {
            entries: RefCell::new(Vec::new()),
            index: RefCell::new(HashMap::new()),
            changed: Notifier::new(),
        }
    }

    pub fn get(&self, key: &K) -> Option<V> {
        todo!()
    }

    /// Adds or replaces the value of the key.
    pub fn set(&self, key: K, value: V) {
        todo!()
    }

    pub fn remove(&self, key: &K) -> Option<V> {
        todo!()
    }

    pub fn len(&self) -> usize {
        todo!()
    }

    pub fn is_empty(&self) -> bool {
        todo!()
    }

    pub fn keys(&self) -> Vec<K> {
        todo!()
    }

    pub fn values(&self) -> Vec<V> {
        todo!()
    }

    pub fn changed(&self) -> &Notifier<MapChange<K, V>> {
        &self.changed
    }
}

impl<K: Clone + Eq + Hash + 'static, V: Clone + 'static> Default for ObservableMap<K, V> {
    fn default() -> Self {
        Self::new()
    }
}
