use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::rc::{Rc, Weak};

use crate::{List, ListChange, Notifier, Subscription};

/// The order of a Sorted view.
type Order<T> = Box<dyn Fn(&T, &T) -> Ordering>;

/// The items of the source in the given order; stable: equal items keep the source's order.
///
/// A changed item is put in its place by binary search, which needs the other items in order. When
/// several items change their order before their events arrive (changes made by listeners), the
/// view can find neighbours out of order; it then sorts itself again and emits Reset.
pub struct Sorted<T> {
    source: Rc<dyn List<T>>,
    order: RefCell<Order<T>>,
    /// Each item with its place in the source, which decides between equal items.
    items: RefCell<Vec<(T, usize)>>,
    changed: Notifier<ListChange<T>>,
    subscription: RefCell<Option<Subscription>>,
    /// Counts the rebuilds, so a change that emits two events notices one made in between.
    rebuilds: Cell<u64>,
    this: Weak<Self>,
}

impl<T: Clone + PartialEq + 'static> Sorted<T> {
    pub fn new(source: Rc<dyn List<T>>, order: impl Fn(&T, &T) -> Ordering + 'static) -> Rc<Self> {
        let view = Rc::new_cyclic(|this| Sorted {
            source,
            order: RefCell::new(Box::new(order)),
            items: RefCell::new(Vec::new()),
            changed: Notifier::new(),
            subscription: RefCell::new(None),
            rebuilds: Cell::new(0),
            this: this.clone(),
        });
        view.rebuild();
        view
    }

    /// Replaces the order; emits Reset.
    pub fn set_order(&self, order: impl Fn(&T, &T) -> Ordering + 'static) {
        *self.order.borrow_mut() = Box::new(order);
        self.rebuild();
    }

    /// Reads the source again and hears it from now on, so its events still queued for the old
    /// subscription are not applied twice; emits Reset.
    fn rebuild(&self) {
        let this = self.this.clone();
        let subscription = self.source.changed().subscribe(move |change| {
            if let Some(view) = this.upgrade() {
                view.apply(change);
            }
        });
        let mut items: Vec<(T, usize)> = self.source.snapshot().into_iter().zip(0..).collect();
        {
            let order = self.order.borrow();
            // A stable sort keeps equal items in the source's order.
            items.sort_by(|a, b| order(&a.0, &b.0));
        }
        let _old = (
            self.items.replace(items),
            self.subscription.replace(Some(subscription)),
        );
        self.rebuilds.set(self.rebuilds.get() + 1);
        self.changed.emit_reset(ListChange::Reset);
    }

    fn apply(&self, change: &ListChange<T>) {
        if let ListChange::Reset = change {
            return self.rebuild();
        }
        let order = self.order.borrow();
        let compare = |a: &(T, usize), b: &(T, usize)| order(&a.0, &b.0).then(a.1.cmp(&b.1));
        // Whether the items before and at `place` are in order, if both exist.
        let fits = |items: &[(T, usize)], place: usize| {
            place == 0 || place >= items.len() || compare(&items[place - 1], &items[place]).is_lt()
        };
        // Puts the item at `place` where it belongs; None if it found neighbours out of order.
        let reorder = |items: &mut Vec<(T, usize)>, place: usize| {
            if fits(items, place) && fits(items, place + 1) {
                return Some(place);
            }
            let entry = items.remove(place);
            let joined = fits(items, place);
            let new = items.partition_point(|other| compare(other, &entry).is_lt());
            items.insert(new, entry);
            (joined && fits(items, new) && fits(items, new + 1)).then_some(new)
        };
        let mut items = self.items.borrow_mut();
        // None when the items turned out to be out of order.
        let events = match change.clone() {
            ListChange::Inserted { at, item } => {
                for entry in items.iter_mut().filter(|entry| entry.1 >= at) {
                    entry.1 += 1;
                }
                let entry = (item.clone(), at);
                let at = items.partition_point(|other| compare(other, &entry).is_lt());
                items.insert(at, entry);
                (fits(&items, at) && fits(&items, at + 1))
                    .then_some((ListChange::Inserted { at, item }, None))
            }
            ListChange::Removed { at, item } => {
                let place = items.iter().position(|entry| entry.1 == at).unwrap();
                items.remove(place);
                for entry in items.iter_mut().filter(|entry| entry.1 > at) {
                    entry.1 -= 1;
                }
                fits(&items, place).then_some((ListChange::Removed { at: place, item }, None))
            }
            ListChange::Moved { from, to, item } => {
                let mut place = 0;
                for (index, entry) in items.iter_mut().enumerate() {
                    if entry.1 == from {
                        (place, entry.1) = (index, to);
                    } else if from < to && from < entry.1 && entry.1 <= to {
                        entry.1 -= 1;
                    } else if to < from && to <= entry.1 && entry.1 < from {
                        entry.1 += 1;
                    }
                }
                match reorder(&mut items, place) {
                    Some(new) if new == place => return,
                    new => new.map(|to| {
                        (
                            ListChange::Moved {
                                from: place,
                                to,
                                item,
                            },
                            None,
                        )
                    }),
                }
            }
            ListChange::Changed { at, item } => {
                let place = items.iter().position(|entry| entry.1 == at).unwrap();
                reorder(&mut items, place).map(|at| {
                    let changed = ListChange::Changed {
                        at,
                        item: item.clone(),
                    };
                    if at == place {
                        return (changed, None);
                    }
                    let moved = ListChange::Moved {
                        from: place,
                        to: at,
                        item,
                    };
                    (moved, Some(changed))
                })
            }
            ListChange::Reset => unreachable!("handled above"),
        };
        let Some((first, second)) = events else {
            items.sort_by(compare);
            drop((items, order));
            return self.changed.emit_reset(ListChange::Reset);
        };
        drop((items, order));
        let rebuilds = self.rebuilds.get();
        self.changed.emit(first);
        if let Some(second) = second
            && self.rebuilds.get() == rebuilds
        {
            self.changed.emit(second);
        }
    }
}

impl<T: Clone + PartialEq + 'static> List<T> for Sorted<T> {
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
