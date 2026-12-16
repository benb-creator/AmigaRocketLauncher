use std::cell::RefCell;
use std::rc::{Rc, Weak};

use crate::{List, ListChange, Notifier, Subscription};

/// Several lists one after another. A Reset of one of them resets the whole view.
pub struct Concat<T> {
    lists: Vec<Rc<dyn List<T>>>,
    /// A copy, so the view stays in step with its events when a list is ahead of its own.
    items: RefCell<Vec<T>>,
    /// The length of each list as far as its events have arrived.
    lens: RefCell<Vec<usize>>,
    changed: Notifier<ListChange<T>>,
    _subscriptions: Vec<Subscription>,
}

impl<T: Clone + PartialEq + 'static> Concat<T> {
    pub fn new(lists: Vec<Rc<dyn List<T>>>) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| {
            let parts: Vec<Vec<T>> = lists.iter().map(|list| list.snapshot()).collect();
            Concat {
                lens: RefCell::new(parts.iter().map(Vec::len).collect()),
                items: RefCell::new(parts.concat()),
                _subscriptions: lists
                    .iter()
                    .enumerate()
                    .map(|(part, list)| {
                        let this = this.clone();
                        list.changed().subscribe(move |change| {
                            if let Some(view) = this.upgrade() {
                                view.apply(part, change);
                            }
                        })
                    })
                    .collect(),
                lists,
                changed: Notifier::new(),
            }
        })
    }

    /// Applies a change of the list `part`.
    fn apply(&self, part: usize, change: &ListChange<T>) {
        let mut lens = self.lens.borrow_mut();
        let offset: usize = lens[..part].iter().sum();
        let mut items = self.items.borrow_mut();
        let event = match change.clone() {
            ListChange::Inserted { at, item } => {
                lens[part] += 1;
                items.insert(offset + at, item.clone());
                ListChange::Inserted {
                    at: offset + at,
                    item,
                }
            }
            ListChange::Removed { at, item } => {
                lens[part] -= 1;
                items.remove(offset + at);
                ListChange::Removed {
                    at: offset + at,
                    item,
                }
            }
            ListChange::Moved { from, to, item } => {
                let moved = items.remove(offset + from);
                items.insert(offset + to, moved);
                ListChange::Moved {
                    from: offset + from,
                    to: offset + to,
                    item,
                }
            }
            ListChange::Changed { at, item } => ListChange::Changed {
                at: offset + at,
                item,
            },
            ListChange::Reset => {
                let list = self.lists[part].snapshot();
                let len = list.len();
                let _old: Vec<T> = items.splice(offset..offset + lens[part], list).collect();
                lens[part] = len;
                drop((items, lens));
                return self.changed.emit_reset(ListChange::Reset);
            }
        };
        drop((items, lens));
        self.changed.emit(event);
    }
}

impl<T: Clone + PartialEq + 'static> List<T> for Concat<T> {
    fn len(&self) -> usize {
        self.items.borrow().len()
    }

    fn get(&self, at: usize) -> Option<T> {
        self.items.borrow().get(at).cloned()
    }

    fn snapshot(&self) -> Vec<T> {
        self.items.borrow().clone()
    }

    fn changed(&self) -> &Notifier<ListChange<T>> {
        &self.changed
    }
}
