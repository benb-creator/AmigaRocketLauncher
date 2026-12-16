use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::Hash;
use std::mem;
use std::rc::{Rc, Weak};

use crate::{List, ListChange, ObservableMap, ObservableVec, Subscription};

/// The keys of a Grouped view.
type Keys<T, K> = Box<dyn Fn(&T) -> Vec<K>>;

/// The items of the source in groups by key; an item can be in several groups.
///
/// A group exists while it has items, which keep the source's order. Groups are in the order they
/// were made. A Reset of the source keeps the group lists of the keys that remain.
pub struct Grouped<K, T> {
    source: Rc<dyn List<T>>,
    keys: Keys<T, K>,
    groups: ObservableMap<K, Rc<ObservableVec<T>>>,
    state: RefCell<State<K>>,
    _subscription: Subscription,
}

/// What a Grouped view knows of its source.
struct State<K> {
    /// The keys of each item of the source, in the source's order.
    keys: Vec<Vec<K>>,
    /// The places in the source of the items of each group, ascending.
    places: HashMap<K, Vec<usize>>,
}

impl<K: Clone + Eq + Hash + 'static, T: Clone + PartialEq + 'static> Grouped<K, T> {
    pub fn new(source: Rc<dyn List<T>>, keys: impl Fn(&T) -> Vec<K> + 'static) -> Rc<Self> {
        let view = Rc::new_cyclic(|this: &Weak<Self>| {
            let this = this.clone();
            Grouped {
                _subscription: source.changed().subscribe(move |change| {
                    if let Some(view) = this.upgrade() {
                        view.apply(change);
                    }
                }),
                source,
                keys: Box::new(keys),
                groups: ObservableMap::new(),
                state: RefCell::new(State {
                    keys: Vec::new(),
                    places: HashMap::new(),
                }),
            }
        });
        view.rebuild();
        view
    }

    pub fn groups(&self) -> &ObservableMap<K, Rc<ObservableVec<T>>> {
        &self.groups
    }

    /// The keys of the item, each once.
    fn keys_of(&self, item: &T) -> Vec<K> {
        let mut keys = Vec::new();
        for key in (self.keys)(item) {
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
        keys
    }

    /// Reads the source again; resets the groups that remain and the map, empties the others.
    fn rebuild(&self) {
        let items = self.source.snapshot();
        let mut keys = Vec::with_capacity(items.len());
        let mut places: HashMap<K, Vec<usize>> = HashMap::new();
        let mut made = Vec::new();
        for (at, item) in items.iter().enumerate() {
            let item_keys = self.keys_of(item);
            for key in &item_keys {
                places
                    .entry(key.clone())
                    .or_insert_with(|| {
                        made.push(key.clone());
                        Vec::new()
                    })
                    .push(at);
            }
            keys.push(item_keys);
        }
        let groups: Vec<_> = made
            .into_iter()
            .map(|key| {
                let group = self.groups.get(&key).unwrap_or_else(ObservableVec::new);
                let members: Vec<T> = places[&key].iter().map(|at| items[*at].clone()).collect();
                (key, group, members)
            })
            .collect();
        let gone: Vec<_> = self
            .groups
            .keys()
            .into_iter()
            .filter(|key| !places.contains_key(key))
            .filter_map(|key| self.groups.get(&key))
            .collect();
        let _old = self.state.replace(State { keys, places });
        let mut entries = Vec::with_capacity(groups.len());
        for (key, group, members) in groups {
            group.replace_all(members);
            entries.push((key, group));
        }
        for group in gone {
            group.replace_all(Vec::new());
        }
        self.groups.replace_all(entries);
    }

    fn apply(&self, change: &ListChange<T>) {
        match change {
            ListChange::Inserted { at, item } => {
                let keys = self.keys_of(item);
                let mut state = self.state.borrow_mut();
                for places in state.places.values_mut() {
                    let later = places.partition_point(|place| place < at);
                    for place in &mut places[later..] {
                        *place += 1;
                    }
                }
                let added: Vec<_> = keys
                    .iter()
                    .map(|key| (key.clone(), state.add(key, *at)))
                    .collect();
                state.keys.insert(*at, keys);
                drop(state);
                for (key, place) in added {
                    self.add(key, place, item);
                }
            }
            ListChange::Removed { at, .. } => {
                let mut state = self.state.borrow_mut();
                let keys = state.keys.remove(*at);
                let removed: Vec<_> = keys
                    .into_iter()
                    .map(|key| {
                        let taken = state.remove(&key, *at);
                        (key, taken)
                    })
                    .collect();
                for places in state.places.values_mut() {
                    let later = places.partition_point(|place| place < at);
                    for place in &mut places[later..] {
                        *place -= 1;
                    }
                }
                drop(state);
                for (key, (place, emptied)) in removed {
                    self.remove(&key, place, emptied);
                }
            }
            ListChange::Moved { from, to, .. } => {
                let (from, to) = (*from, *to);
                let mut state = self.state.borrow_mut();
                let keys = state.keys.remove(from);
                state.keys.insert(to, keys);
                let mut moves = Vec::new();
                for (key, places) in &mut state.places {
                    let old = places.binary_search(&from).ok();
                    if let Some(old) = old {
                        places.remove(old);
                    }
                    for place in places.iter_mut() {
                        if from < to && from < *place && *place <= to {
                            *place -= 1;
                        } else if to < from && to <= *place && *place < from {
                            *place += 1;
                        }
                    }
                    if let Some(old) = old {
                        let new = places.partition_point(|place| *place < to);
                        places.insert(new, to);
                        if new != old {
                            moves.push((key.clone(), old, new));
                        }
                    }
                }
                drop(state);
                for (key, old, new) in moves {
                    self.groups.get(&key).unwrap().move_to(old, new);
                }
            }
            ListChange::Changed { at, item } => {
                let keys = self.keys_of(item);
                let mut state = self.state.borrow_mut();
                let old = mem::replace(&mut state.keys[*at], keys.clone());
                let removed: Vec<_> = old
                    .iter()
                    .filter(|key| !keys.contains(key))
                    .map(|key| (key.clone(), state.remove(key, *at)))
                    .collect();
                let added: Vec<_> = keys
                    .iter()
                    .filter(|key| !old.contains(key))
                    .map(|key| (key.clone(), state.add(key, *at)))
                    .collect();
                drop(state);
                for (key, (place, emptied)) in removed {
                    self.remove(&key, place, emptied);
                }
                for (key, place) in added {
                    self.add(key, place, item);
                }
                for key in keys.iter().filter(|key| old.contains(key)) {
                    self.groups.get(key).unwrap().notify_changed(item);
                }
            }
            ListChange::Reset => self.rebuild(),
        }
    }

    /// Puts the item at `place` of the group `key`; makes the group if there is none.
    fn add(&self, key: K, place: usize, item: &T) {
        match self.groups.get(&key) {
            Some(group) => group.insert(place, item.clone()),
            None => {
                let group = ObservableVec::new();
                group.push(item.clone());
                self.groups.set(key, group);
            }
        }
    }

    /// Takes the item at `place` out of the group `key`, and the group out of the map if emptied.
    fn remove(&self, key: &K, place: usize, emptied: bool) {
        self.groups.get(key).unwrap().remove_at(place);
        if emptied {
            self.groups.remove(key);
        }
    }
}

impl<K: Clone + Eq + Hash> State<K> {
    /// Adds the source's place `at` to the group `key`; returns the item's place in the group.
    fn add(&mut self, key: &K, at: usize) -> usize {
        let places = self.places.entry(key.clone()).or_default();
        let place = places.partition_point(|place| *place < at);
        places.insert(place, at);
        place
    }

    /// Removes the source's place `at` from the group `key`; returns the item's place in the group
    /// and whether the group is empty now.
    fn remove(&mut self, key: &K, at: usize) -> (usize, bool) {
        let places = self.places.get_mut(key).unwrap();
        let place = places.binary_search(&at).unwrap();
        places.remove(place);
        let emptied = places.is_empty();
        if emptied {
            self.places.remove(key);
        }
        (place, emptied)
    }
}
