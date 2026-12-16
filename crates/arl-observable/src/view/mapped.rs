use std::cell::RefCell;
use std::rc::{Rc, Weak};

use crate::{List, ListChange, Notifier, Subscription};

/// One `U` per item of the source, created once and kept while the item is there. A Reset of the
/// source maps all items again.
pub struct Mapped<T, U> {
    source: Rc<dyn List<T>>,
    map: Box<dyn Fn(&T) -> U>,
    items: RefCell<Vec<U>>,
    changed: Notifier<ListChange<U>>,
    _subscription: Subscription,
}

impl<T: Clone + PartialEq + 'static, U: Clone + 'static> Mapped<T, U> {
    pub fn new(source: Rc<dyn List<T>>, map: impl Fn(&T) -> U + 'static) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| {
            let this = this.clone();
            Mapped {
                items: RefCell::new(source.snapshot().iter().map(&map).collect()),
                _subscription: source.changed().subscribe(move |change| {
                    if let Some(view) = this.upgrade() {
                        view.apply(change);
                    }
                }),
                source,
                map: Box::new(map),
                changed: Notifier::new(),
            }
        })
    }

    /// Removed items go out with their event and are dropped after it.
    fn apply(&self, change: &ListChange<T>) {
        let event = match change {
            ListChange::Inserted { at, item } => {
                let item = (self.map)(item);
                self.items.borrow_mut().insert(*at, item.clone());
                ListChange::Inserted { at: *at, item }
            }
            ListChange::Removed { at, .. } => ListChange::Removed {
                at: *at,
                item: self.items.borrow_mut().remove(*at),
            },
            ListChange::Moved { from, to, .. } => {
                let mut items = self.items.borrow_mut();
                let item = items.remove(*from);
                items.insert(*to, item.clone());
                ListChange::Moved {
                    from: *from,
                    to: *to,
                    item,
                }
            }
            ListChange::Changed { at, .. } => ListChange::Changed {
                at: *at,
                item: self.items.borrow()[*at].clone(),
            },
            ListChange::Reset => {
                let items = self.source.snapshot().iter().map(&self.map).collect();
                let _old = self.items.replace(items);
                return self.changed.emit_reset(ListChange::Reset);
            }
        };
        self.changed.emit(event);
    }
}

impl<T: Clone + PartialEq + 'static, U: Clone + 'static> List<U> for Mapped<T, U> {
    fn len(&self) -> usize {
        self.items.borrow().len()
    }

    fn get(&self, at: usize) -> Option<U> {
        self.items.borrow().get(at).cloned()
    }

    fn snapshot(&self) -> Vec<U> {
        self.items.borrow().clone()
    }

    fn changed(&self) -> &Notifier<ListChange<U>> {
        &self.changed
    }
}
