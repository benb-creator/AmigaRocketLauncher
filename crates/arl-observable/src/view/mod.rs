//! Views: lists computed from other lists, updated step by step from their changes.

use std::cmp::Ordering;
use std::hash::Hash;
use std::rc::Rc;

use crate::List;

pub mod concat;
pub mod filtered;
pub mod grouped;
pub mod mapped;
pub mod sorted;
#[cfg(test)]
mod tests;

pub use concat::Concat;
pub use filtered::Filtered;
pub use grouped::Grouped;
pub use mapped::Mapped;
pub use sorted::Sorted;

/// Builds views on a list: `games.filtered(..).sorted(..)`.
pub trait ListExt<T: Clone + PartialEq + 'static> {
    fn filtered(&self, keep: impl Fn(&T) -> bool + 'static) -> Rc<Filtered<T>>;
    fn sorted(&self, order: impl Fn(&T, &T) -> Ordering + 'static) -> Rc<Sorted<T>>;
    fn mapped<U: Clone + 'static>(&self, map: impl Fn(&T) -> U + 'static) -> Rc<Mapped<T, U>>;
    fn concat(&self, other: Rc<dyn List<T>>) -> Rc<Concat<T>>;
    fn grouped<K: Clone + Eq + Hash + 'static>(
        &self,
        keys: impl Fn(&T) -> Vec<K> + 'static,
    ) -> Rc<Grouped<K, T>>;
}

impl<T: Clone + PartialEq + 'static, L: List<T> + 'static> ListExt<T> for Rc<L> {
    fn filtered(&self, keep: impl Fn(&T) -> bool + 'static) -> Rc<Filtered<T>> {
        Filtered::new(self.clone(), keep)
    }

    fn sorted(&self, order: impl Fn(&T, &T) -> Ordering + 'static) -> Rc<Sorted<T>> {
        Sorted::new(self.clone(), order)
    }

    fn mapped<U: Clone + 'static>(&self, map: impl Fn(&T) -> U + 'static) -> Rc<Mapped<T, U>> {
        Mapped::new(self.clone(), map)
    }

    fn concat(&self, other: Rc<dyn List<T>>) -> Rc<Concat<T>> {
        Concat::new(vec![self.clone(), other])
    }

    fn grouped<K: Clone + Eq + Hash + 'static>(
        &self,
        keys: impl Fn(&T) -> Vec<K> + 'static,
    ) -> Rc<Grouped<K, T>> {
        Grouped::new(self.clone(), keys)
    }
}

impl<T: Clone + PartialEq + 'static> ListExt<T> for Rc<dyn List<T>> {
    fn filtered(&self, keep: impl Fn(&T) -> bool + 'static) -> Rc<Filtered<T>> {
        Filtered::new(self.clone(), keep)
    }

    fn sorted(&self, order: impl Fn(&T, &T) -> Ordering + 'static) -> Rc<Sorted<T>> {
        Sorted::new(self.clone(), order)
    }

    fn mapped<U: Clone + 'static>(&self, map: impl Fn(&T) -> U + 'static) -> Rc<Mapped<T, U>> {
        Mapped::new(self.clone(), map)
    }

    fn concat(&self, other: Rc<dyn List<T>>) -> Rc<Concat<T>> {
        Concat::new(vec![self.clone(), other])
    }

    fn grouped<K: Clone + Eq + Hash + 'static>(
        &self,
        keys: impl Fn(&T) -> Vec<K> + 'static,
    ) -> Rc<Grouped<K, T>> {
        Grouped::new(self.clone(), keys)
    }
}
