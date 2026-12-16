use std::cell::RefCell;
use std::mem;
use std::rc::{Rc, Weak};

use crate::{List, ListChange, Notifier, Subscription};

/// The test of a Filtered view.
type Keep<T> = Box<dyn Fn(&T) -> bool>;

/// The items of the source that pass `keep`, in the source's order.
pub struct Filtered<T> {
    source: Rc<dyn List<T>>,
    keep: RefCell<Keep<T>>,
    items: RefCell<Vec<T>>,
    /// Whether each item of the source passes, in the source's order.
    kept: RefCell<Vec<bool>>,
    changed: Notifier<ListChange<T>>,
    subscription: RefCell<Option<Subscription>>,
    this: Weak<Self>,
}

impl<T: Clone + PartialEq + 'static> Filtered<T> {
    pub fn new(source: Rc<dyn List<T>>, keep: impl Fn(&T) -> bool + 'static) -> Rc<Self> {
        let view = Rc::new_cyclic(|this| Filtered {
            source,
            keep: RefCell::new(Box::new(keep)),
            items: RefCell::new(Vec::new()),
            kept: RefCell::new(Vec::new()),
            changed: Notifier::new(),
            subscription: RefCell::new(None),
            this: this.clone(),
        });
        view.rebuild();
        view
    }

    /// Replaces the test; emits Reset.
    pub fn set_keep(&self, keep: impl Fn(&T) -> bool + 'static) {
        *self.keep.borrow_mut() = Box::new(keep);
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
        let source = self.source.snapshot();
        let kept: Vec<bool> = source.iter().map(&*self.keep.borrow()).collect();
        let items = source
            .into_iter()
            .zip(&kept)
            .filter_map(|(item, kept)| kept.then_some(item))
            .collect();
        let _old = (
            self.items.replace(items),
            self.kept.replace(kept),
            self.subscription.replace(Some(subscription)),
        );
        self.changed.emit_reset(ListChange::Reset);
    }

    fn apply(&self, change: &ListChange<T>) {
        let event = match change {
            ListChange::Inserted { at, item } => {
                let pass = (self.keep.borrow())(item);
                let mut kept = self.kept.borrow_mut();
                kept.insert(*at, pass);
                if !pass {
                    return;
                }
                let place = place(&kept, *at);
                self.items.borrow_mut().insert(place, item.clone());
                ListChange::Inserted {
                    at: place,
                    item: item.clone(),
                }
            }
            ListChange::Removed { at, item } => {
                let mut kept = self.kept.borrow_mut();
                if !kept.remove(*at) {
                    return;
                }
                let place = place(&kept, *at);
                self.items.borrow_mut().remove(place);
                ListChange::Removed {
                    at: place,
                    item: item.clone(),
                }
            }
            ListChange::Moved { from, to, item } => {
                let mut kept = self.kept.borrow_mut();
                let old = place(&kept, *from);
                let pass = kept.remove(*from);
                kept.insert(*to, pass);
                let new = place(&kept, *to);
                if !pass || old == new {
                    return;
                }
                let mut items = self.items.borrow_mut();
                let moved = items.remove(old);
                items.insert(new, moved);
                ListChange::Moved {
                    from: old,
                    to: new,
                    item: item.clone(),
                }
            }
            ListChange::Changed { at, item } => {
                let pass = (self.keep.borrow())(item);
                let mut kept = self.kept.borrow_mut();
                let was = mem::replace(&mut kept[*at], pass);
                let at = place(&kept, *at);
                let item = item.clone();
                match (was, pass) {
                    (true, true) => ListChange::Changed { at, item },
                    (false, true) => {
                        self.items.borrow_mut().insert(at, item.clone());
                        ListChange::Inserted { at, item }
                    }
                    (true, false) => {
                        self.items.borrow_mut().remove(at);
                        ListChange::Removed { at, item }
                    }
                    (false, false) => return,
                }
            }
            ListChange::Reset => return self.rebuild(),
        };
        self.changed.emit(event);
    }
}

/// The place in the view of the source's item at `at`: the number of kept items before it.
fn place(kept: &[bool], at: usize) -> usize {
    kept[..at].iter().filter(|kept| **kept).count()
}

impl<T: Clone + PartialEq + 'static> List<T> for Filtered<T> {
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
