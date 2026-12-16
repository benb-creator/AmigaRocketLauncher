use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::Hash;
use std::mem;

use crate::Notifier;

/// A change of an ObservableMap.
#[derive(Clone, Debug, PartialEq)]
pub enum MapChange<K, V> {
    Added {
        key: K,
        value: V,
    },
    Removed {
        key: K,
        value: V,
    },
    Replaced {
        key: K,
        old: V,
        new: V,
    },
    /// The whole content was replaced; read it again. Sent with `Notifier::emit_reset`.
    Reset,
}

/// A keyed, observable collection; keys keep the order in which they were added.
pub struct ObservableMap<K, V> {
    entries: RefCell<Vec<(K, V)>>,
    /// The place of each key in `entries`.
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
        let at = *self.index.borrow().get(key)?;
        Some(self.entries.borrow()[at].1.clone())
    }

    /// Adds or replaces the value of the key; a replaced key keeps its place.
    pub fn set(&self, key: K, value: V) {
        let at = self.index.borrow().get(&key).copied();
        match at {
            Some(at) => {
                let old = mem::replace(&mut self.entries.borrow_mut()[at].1, value.clone());
                self.changed.emit(MapChange::Replaced {
                    key,
                    old,
                    new: value,
                });
            }
            None => {
                let mut entries = self.entries.borrow_mut();
                self.index.borrow_mut().insert(key.clone(), entries.len());
                entries.push((key.clone(), value.clone()));
                drop(entries);
                self.changed.emit(MapChange::Added { key, value });
            }
        }
    }

    pub fn remove(&self, key: &K) -> Option<V> {
        let mut index = self.index.borrow_mut();
        let at = index.remove(key)?;
        for later in index.values_mut() {
            if *later > at {
                *later -= 1;
            }
        }
        drop(index);
        let (key, value) = self.entries.borrow_mut().remove(at);
        self.changed.emit(MapChange::Removed {
            key,
            value: value.clone(),
        });
        Some(value)
    }

    /// Replaces all entries; emits Reset. Of a key given twice, the later value is kept.
    pub fn replace_all(&self, entries: Vec<(K, V)>) {
        let mut index = HashMap::with_capacity(entries.len());
        let mut list: Vec<(K, V)> = Vec::with_capacity(entries.len());
        for (key, value) in entries {
            match index.get(&key) {
                None => {
                    index.insert(key.clone(), list.len());
                    list.push((key, value));
                }
                Some(&at) => list[at].1 = value,
            }
        }
        let _old = (self.entries.replace(list), self.index.replace(index));
        self.changed.emit_reset(MapChange::Reset);
    }

    pub fn len(&self) -> usize {
        self.entries.borrow().len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.borrow().is_empty()
    }

    /// In the order in which they were added.
    pub fn keys(&self) -> Vec<K> {
        self.entries
            .borrow()
            .iter()
            .map(|(key, _)| key.clone())
            .collect()
    }

    /// In the order of their keys.
    pub fn values(&self) -> Vec<V> {
        self.entries
            .borrow()
            .iter()
            .map(|(_, value)| value.clone())
            .collect()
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notifier::tests::record;

    #[test]
    fn changes_are_applied_and_reported() {
        let map = ObservableMap::new();
        let (log, _subscription) = record(map.changed());
        map.set("a", 1);
        map.set("b", 2);
        map.set("a", 3);
        assert_eq!(map.remove(&"x"), None);
        assert_eq!(map.remove(&"a"), Some(3));
        assert_eq!(
            *log.borrow(),
            [
                MapChange::Added { key: "a", value: 1 },
                MapChange::Added { key: "b", value: 2 },
                MapChange::Replaced {
                    key: "a",
                    old: 1,
                    new: 3
                },
                MapChange::Removed { key: "a", value: 3 },
            ]
        );
        assert_eq!(
            (map.get(&"a"), map.get(&"b"), map.len()),
            (None, Some(2), 1)
        );
    }

    #[test]
    fn keys_keep_the_order_of_adding_also_after_removals() {
        let map = ObservableMap::new();
        for key in ["d", "a", "c", "b"] {
            map.set(key, key.len());
        }
        map.set("a", 5);
        map.remove(&"d");
        map.set("d", 6);
        assert_eq!(map.keys(), ["a", "c", "b", "d"]);
        assert_eq!(map.values(), [5, 1, 1, 6]);
        assert_eq!(map.get(&"b"), Some(1));
        map.remove(&"c");
        assert_eq!((map.get(&"b"), map.get(&"d")), (Some(1), Some(6)));
    }

    #[test]
    fn replace_all_resets_and_keeps_the_later_value_of_a_key() {
        let map = ObservableMap::new();
        map.set("x", 0);
        let (log, _subscription) = record(map.changed());
        map.replace_all(vec![("b", 1), ("a", 2), ("b", 3)]);
        assert_eq!(*log.borrow(), [MapChange::Reset]);
        assert_eq!(map.keys(), ["b", "a"]);
        assert_eq!((map.get(&"b"), map.get(&"x")), (Some(3), None));
        map.replace_all(Vec::new());
        assert!(map.is_empty());
    }
}
