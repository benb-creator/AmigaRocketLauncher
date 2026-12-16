use std::cell::RefCell;
use std::rc::{Rc, Weak};

use crate::{Notifier, Observable, Subscription};

/// A change of an ordered collection or view.
#[derive(Clone, Debug, PartialEq)]
pub enum ListChange<T> {
    Inserted {
        at: usize,
        item: T,
    },
    Removed {
        at: usize,
        item: T,
    },
    /// `to` is the place of the item after the move.
    Moved {
        from: usize,
        to: usize,
        item: T,
    },
    /// The item reported a change of its own and kept its place.
    Changed {
        at: usize,
        item: T,
    },
    /// The whole content was replaced; read it again. Sent with `Notifier::emit_reset`.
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
///
/// Removed items and their subscriptions are dropped after the change is emitted, so nothing their
/// drop does can overtake the event.
pub struct ObservableVec<T> {
    /// Each item with its subscription when tracking.
    items: RefCell<Vec<(T, Option<Subscription>)>>,
    changed: Notifier<ListChange<T>>,
    /// Set by tracking().
    tracker: Option<Tracker<T>>,
    this: Weak<Self>,
}

/// Subscribes to one item and calls back when it changes.
type Tracker<T> = fn(&T, Rc<dyn Fn()>) -> Subscription;

impl<T: Clone + PartialEq + 'static> ObservableVec<T> {
    pub fn new() -> Rc<Self> {
        Self::with_tracker(None)
    }

    /// A collection of observable objects that forwards their changes as ListChange::Changed.
    pub fn tracking() -> Rc<Self>
    where
        T: Tracked,
    {
        Self::with_tracker(Some(T::track))
    }

    fn with_tracker(tracker: Option<Tracker<T>>) -> Rc<Self> {
        Rc::new_cyclic(|this| ObservableVec {
            items: RefCell::new(Vec::new()),
            changed: Notifier::new(),
            tracker,
            this: this.clone(),
        })
    }

    pub fn insert(&self, at: usize, item: T) {
        let subscription = self.track(&item);
        self.items
            .borrow_mut()
            .insert(at, (item.clone(), subscription));
        self.changed.emit(ListChange::Inserted { at, item });
    }

    pub fn push(&self, item: T) {
        let at = self.items.borrow().len();
        self.insert(at, item);
    }

    /// Removes the first item equal to `item`; false if there is none.
    pub fn remove(&self, item: &T) -> bool {
        let Some(at) = self.position(item) else {
            return false;
        };
        self.remove_at(at);
        true
    }

    pub fn remove_at(&self, at: usize) -> T {
        let (item, _subscription) = self.items.borrow_mut().remove(at);
        self.changed.emit(ListChange::Removed {
            at,
            item: item.clone(),
        });
        item
    }

    /// Moves the item at `from` so that it is at `to` afterwards.
    pub fn move_to(&self, from: usize, to: usize) {
        let mut items = self.items.borrow_mut();
        // Rotating a slice checks both bounds before anything moves.
        if from <= to {
            items[from..=to].rotate_left(1);
        } else {
            items[to..=from].rotate_right(1);
        }
        if from == to {
            return;
        }
        let item = items[to].0.clone();
        drop(items);
        self.changed.emit(ListChange::Moved { from, to, item });
    }

    /// Emits Reset, unless the items are the same as before.
    pub fn replace_all(&self, items: Vec<T>) {
        if self.items.borrow().iter().map(|(item, _)| item).eq(&items) {
            return;
        }
        let items = items
            .into_iter()
            .map(|item| {
                let subscription = self.track(&item);
                (item, subscription)
            })
            .collect();
        let _old = self.items.replace(items);
        self.changed.emit_reset(ListChange::Reset);
    }

    /// Emits Changed for the first item equal to `item`, if there is one.
    pub fn notify_changed(&self, item: &T) {
        if let Some(at) = self.position(item) {
            self.changed.emit(ListChange::Changed {
                at,
                item: item.clone(),
            });
        }
    }

    pub fn position(&self, item: &T) -> Option<usize> {
        self.items
            .borrow()
            .iter()
            .position(|(other, _)| other == item)
    }

    /// Subscribes to the item's own changes when this collection is tracking.
    fn track(&self, item: &T) -> Option<Subscription> {
        let track = self.tracker?;
        let this = self.this.clone();
        let tracked = item.clone();
        Some(track(
            item,
            Rc::new(move || {
                if let Some(this) = this.upgrade() {
                    this.notify_changed(&tracked);
                }
            }),
        ))
    }
}

impl<T: Clone + PartialEq + 'static> List<T> for ObservableVec<T> {
    fn len(&self) -> usize {
        self.items.borrow().len()
    }

    fn get(&self, at: usize) -> Option<T> {
        self.items.borrow().get(at).map(|(item, _)| item.clone())
    }

    fn snapshot(&self) -> Vec<T> {
        self.items
            .borrow()
            .iter()
            .map(|(item, _)| item.clone())
            .collect()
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
        self.changed().subscribe(move |_| changed())
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::notifier::tests::record;
    use crate::object::tests::Thing;

    /// A copy of the list kept from its events alone; it reads the list only on Reset.
    fn mirror<T: Clone + PartialEq + 'static>(
        list: &Rc<ObservableVec<T>>,
    ) -> (Rc<RefCell<Vec<T>>>, Subscription) {
        let copy = Rc::new(RefCell::new(list.snapshot()));
        let subscription = list.changed().subscribe({
            let (copy, list) = (copy.clone(), Rc::downgrade(list));
            move |change| {
                let mut copy = copy.borrow_mut();
                match change.clone() {
                    ListChange::Inserted { at, item } => copy.insert(at, item),
                    ListChange::Removed { at, item } => assert!(copy.remove(at) == item),
                    ListChange::Moved { from, to, item } => {
                        let moved = copy.remove(from);
                        assert!(moved == item);
                        copy.insert(to, moved);
                    }
                    ListChange::Changed { at, item } => assert!(copy[at] == item),
                    ListChange::Reset => *copy = list.upgrade().unwrap().snapshot(),
                }
            }
        });
        (copy, subscription)
    }

    #[test]
    fn changes_are_applied_and_reported() {
        let list = ObservableVec::new();
        let (log, _subscription) = record(list.changed());
        list.push('a');
        list.push('c');
        list.insert(1, 'b');
        list.move_to(0, 2);
        list.move_to(2, 2);
        assert!(list.remove(&'c'));
        assert!(!list.remove(&'x'));
        assert_eq!(list.remove_at(0), 'b');
        assert_eq!(
            *log.borrow(),
            [
                ListChange::Inserted { at: 0, item: 'a' },
                ListChange::Inserted { at: 1, item: 'c' },
                ListChange::Inserted { at: 1, item: 'b' },
                ListChange::Moved {
                    from: 0,
                    to: 2,
                    item: 'a'
                },
                ListChange::Removed { at: 1, item: 'c' },
                ListChange::Removed { at: 0, item: 'b' },
            ]
        );
        assert_eq!(list.snapshot(), ['a']);
        assert_eq!((list.len(), list.get(0), list.get(1)), (1, Some('a'), None));
    }

    #[test]
    fn move_to_puts_the_item_at_the_given_place() {
        let list = ObservableVec::new();
        list.replace_all(vec![0, 1, 2, 3, 4]);
        list.move_to(1, 3);
        assert_eq!(list.snapshot(), [0, 2, 3, 1, 4]);
        list.move_to(4, 0);
        assert_eq!(list.snapshot(), [4, 0, 2, 3, 1]);
    }

    #[test]
    fn a_move_out_of_bounds_panics_and_changes_nothing() {
        let list = ObservableVec::new();
        list.replace_all(vec![0, 1, 2]);
        let moved = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| list.move_to(1, 3)));
        assert!(moved.is_err());
        assert_eq!(list.snapshot(), [0, 1, 2]);
    }

    #[test]
    fn replace_all_resets_only_when_the_content_differs() {
        let list = ObservableVec::new();
        let (log, _subscription) = record(list.changed());
        list.replace_all(vec![1, 2]);
        list.replace_all(vec![1, 2]);
        list.replace_all(vec![]);
        assert_eq!(*log.borrow(), [ListChange::Reset, ListChange::Reset]);
        assert!(list.is_empty());
    }

    #[test]
    fn a_mirror_fed_by_events_stays_equal_under_reentrant_changes() {
        let list = ObservableVec::new();
        // Changes the list it hears from, before the mirror hears the same change.
        let _changer = list.changed().subscribe({
            let list = Rc::downgrade(&list);
            move |change: &ListChange<u32>| {
                let list = list.upgrade().unwrap();
                match change {
                    ListChange::Inserted { item, .. } if item % 2 == 0 => {
                        list.insert(0, item + 1);
                        list.move_to(0, list.len() - 1);
                    }
                    ListChange::Removed { item, .. } if *item > 100 => _ = list.remove_at(0),
                    ListChange::Reset if list.position(&100).is_none() => list.push(100),
                    _ => {}
                }
            }
        });
        let (copy, _subscription) = mirror(&list);
        let mirrors = RefCell::new(Vec::new());
        let steps: [&dyn Fn(); 7] = [
            &|| list.push(1),
            &|| list.push(2),
            &|| list.insert(1, 4),
            &|| list.replace_all(vec![6, 7, 8]),
            &|| list.push(201),
            &|| _ = list.remove(&201),
            &|| list.move_to(0, 2),
        ];
        for step in steps {
            step();
            assert_eq!(*copy.borrow(), list.snapshot());
            // Mirrors made between the steps have to follow the later ones.
            mirrors.borrow_mut().push(mirror(&list));
        }
        for (copy, _) in mirrors.borrow().iter() {
            assert_eq!(*copy.borrow(), list.snapshot());
        }
    }

    #[test]
    fn a_mirror_made_during_a_delivery_with_queued_events_stays_equal() {
        let list = ObservableVec::new();
        let _changer = list.changed().subscribe({
            let list = Rc::downgrade(&list);
            move |change: &ListChange<u32>| {
                if let ListChange::Inserted { item: 1, .. } = change {
                    list.upgrade().unwrap().push(2);
                }
            }
        });
        let made = Rc::new(RefCell::new(None));
        let _maker = list.changed().subscribe({
            let (list, made) = (Rc::downgrade(&list), made.clone());
            move |change: &ListChange<u32>| {
                if let ListChange::Inserted { item: 1, .. } = change {
                    *made.borrow_mut() = Some(mirror(&list.upgrade().unwrap()));
                }
            }
        });
        list.push(1);
        list.push(3);
        let made = made.borrow();
        assert_eq!(*made.as_ref().unwrap().0.borrow(), [1, 2, 3]);
    }

    #[test]
    fn tracking_forwards_changes_of_the_items() {
        let (first, second) = (Thing::new(1), Thing::new(2));
        let list = ObservableVec::tracking();
        list.replace_all(vec![first.clone(), second.clone()]);
        let (log, _subscription) = record(list.changed());
        second.set_count(1);
        list.move_to(1, 0);
        second.set_count(2);
        list.remove(&first);
        first.set_count(1);
        list.insert(1, first.clone());
        first.set_count(2);
        assert_eq!(
            *log.borrow(),
            [
                ListChange::Changed {
                    at: 1,
                    item: second.clone()
                },
                ListChange::Moved {
                    from: 1,
                    to: 0,
                    item: second.clone()
                },
                ListChange::Changed {
                    at: 0,
                    item: second.clone()
                },
                ListChange::Removed {
                    at: 1,
                    item: first.clone()
                },
                ListChange::Inserted {
                    at: 1,
                    item: first.clone()
                },
                ListChange::Changed {
                    at: 1,
                    item: first.clone()
                },
            ]
        );
    }

    #[test]
    fn a_plain_list_does_not_track_its_items() {
        let thing = Thing::new(1);
        let list = ObservableVec::new();
        list.push(thing.clone());
        let (log, _subscription) = record(list.changed());
        thing.set_count(1);
        assert!(log.borrow().is_empty());
        assert!(!thing.changed().has_listeners());
    }

    #[test]
    fn a_tracking_list_releases_its_items() {
        let thing = Thing::new(1);
        let list = ObservableVec::tracking();
        list.push(thing.clone());
        list.replace_all(vec![thing.clone()]);
        let (thing_left, list_left) = (Rc::downgrade(&thing), Rc::downgrade(&list));
        list.remove(&thing);
        assert!(!thing.changed().has_listeners());
        list.push(thing.clone());
        drop((thing, list));
        assert!(thing_left.upgrade().is_none());
        assert!(list_left.upgrade().is_none());
    }
}
