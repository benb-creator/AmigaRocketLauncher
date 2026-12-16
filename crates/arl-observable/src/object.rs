use std::cell::RefCell;
use std::fmt;

use crate::Notifier;

/// Trait of every observable object.
pub trait Observable {
    type Change: Clone + 'static;
    fn changed(&self) -> &Notifier<Self::Change>;
}

/// One changeable property of an observable object.
pub struct Prop<T>(RefCell<T>);

impl<T: Clone> Prop<T> {
    pub fn new(value: T) -> Self {
        Prop(RefCell::new(value))
    }

    /// A copy or cheap clone of the value; no borrow leaves the property.
    pub fn get(&self) -> T {
        self.0.borrow().clone()
    }

    /// Stores the value and returns true, unless it is equal to the current one.
    pub fn set(&self, value: T) -> bool
    where
        T: PartialEq,
    {
        if *self.0.borrow() == value {
            return false;
        }
        // The old value is dropped after the borrow has ended.
        drop(self.0.replace(value));
        true
    }
}

impl<T: fmt::Debug> fmt::Debug for Prop<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0.try_borrow() {
            Ok(value) => value.fmt(f),
            Err(_) => f.write_str("<being set>"),
        }
    }
}

/// Generates an observable object.
///
/// ```text
/// observable! {
///     /// A game as the user sees it: one tile.
///     pub struct Game: GameChange {
///         /// Fixed: getter `id() -> &GameId` only.
///         id: GameId,
///         /// Changeable: getter `title() -> Arc<str>`, setter `set_title()`, event `GameChange::Title`.
///         title / set_title: Arc<str> => Title,
///     }
///     private {
///         /// Further fields without accessors (optional block).
///         variants: Rc<ObservableVec<Rc<Variant>>>,
///     }
/// }
/// ```
///
/// Generated: the struct (fixed fields as they are, changeable ones as `Prop<T>`, the private fields,
/// and `changed: Notifier<GameChange>`), `enum GameChange` (Clone, Copy, Debug, PartialEq, Eq, Hash),
/// the getters and setters, `impl Observable`, `Debug`, and `PartialEq`, `Eq`, `Hash` by identity,
/// which equals "by id" because there is one object per id. A setter compares, stores, ends the
/// borrow and only then emits. The constructor is written by hand in the same module:
/// `Rc::new(Game { id, title: Prop::new(title), variants, changed: Notifier::new() })`.
/// Setter names are spelled out because `macro_rules` cannot build `set_title` from `title`.
#[macro_export]
macro_rules! observable {
    (
        $(#[$meta:meta])*
        $vis:vis struct $name:ident : $change:ident {
            $(
                $(#[$field_meta:meta])*
                $field:ident $(/ $setter:ident)? : $ty:ty $(=> $variant:ident)?
            ),* $(,)?
        }
        $(
            private {
                $(
                    $(#[$extra_meta:meta])*
                    $extra:ident : $extra_ty:ty
                ),* $(,)?
            }
        )?
    ) => {
        $(#[$meta])*
        $vis struct $name {
            $(
                $(#[$field_meta])*
                $field: $crate::__observable_field!($ty $(, $setter)? $(, $variant)?),
            )*
            $($(
                $(#[$extra_meta])*
                $extra: $extra_ty,
            )*)?
            changed: $crate::Notifier<$change>,
        }

        #[doc = concat!("The properties of a [`", stringify!($name), "`] that can change.")]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        $vis enum $change {
            $($( $variant, )?)*
        }

        impl $name {
            $(
                $crate::__observable_accessors! {
                    $change; $(#[$field_meta])*; $vis $field $(/ $setter)? : $ty $(=> $variant)?
                }
            )*
        }

        impl $crate::Observable for $name {
            type Change = $change;
            fn changed(&self) -> &$crate::Notifier<$change> {
                &self.changed
            }
        }

        impl ::std::cmp::PartialEq for $name {
            fn eq(&self, other: &Self) -> bool {
                ::std::ptr::eq(self, other)
            }
        }

        impl ::std::cmp::Eq for $name {}

        impl ::std::hash::Hash for $name {
            fn hash<H: ::std::hash::Hasher>(&self, state: &mut H) {
                ::std::ptr::hash(self, state)
            }
        }

        impl ::std::fmt::Debug for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                f.debug_struct(stringify!($name))
                    $( .field(stringify!($field), &self.$field) )*
                    .finish_non_exhaustive()
            }
        }
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __observable_field {
    ($ty:ty) => { $ty };
    ($ty:ty, $setter:ident, $variant:ident) => { $crate::Prop<$ty> };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __observable_accessors {
    ($change:ident; $(#[$meta:meta])*; $vis:vis $field:ident : $ty:ty) => {
        $(#[$meta])*
        $vis fn $field(&self) -> &$ty {
            &self.$field
        }
    };
    ($change:ident; $(#[$meta:meta])*; $vis:vis $field:ident / $setter:ident : $ty:ty => $variant:ident) => {
        $(#[$meta])*
        $vis fn $field(&self) -> $ty {
            self.$field.get()
        }

        #[doc = concat!("Sets `", stringify!($field), "`; notifies `", stringify!($variant), "` if it changed.")]
        $vis fn $setter(&self, value: $ty) {
            if self.$field.set(value) {
                self.changed.emit($change::$variant);
            }
        }
    };
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    use std::sync::Arc;

    use crate::notifier::tests::record;
    use crate::{Notifier, Observable, Prop, Subscription};

    observable! {
        /// An object for tests.
        pub(crate) struct Thing: ThingChange {
            id: u32,
            name / set_name: Arc<str> => Name,
            count / set_count: u32 => Count,
        }
    }

    impl Thing {
        pub(crate) fn new(id: u32) -> Rc<Thing> {
            Rc::new(Thing {
                id,
                name: Prop::new(Arc::from("")),
                count: Prop::new(0),
                changed: Notifier::new(),
            })
        }
    }

    #[test]
    fn a_setter_notifies_only_a_different_value() {
        let thing = Thing::new(1);
        let (log, _subscription) = record(thing.changed());
        thing.set_count(0);
        thing.set_count(3);
        thing.set_count(3);
        thing.set_name(Arc::from("Lemmings"));
        thing.set_name(Arc::from("Lemmings"));
        assert_eq!(*log.borrow(), [ThingChange::Count, ThingChange::Name]);
        assert_eq!(
            (*thing.id(), thing.count(), &*thing.name()),
            (1, 3, "Lemmings")
        );
    }

    #[test]
    fn a_listener_reads_the_new_value_and_may_set_the_sender_again() {
        let thing = Thing::new(1);
        let seen = Rc::new(RefCell::new(Vec::new()));
        let _subscription = thing.changed().subscribe_weak(&thing, {
            let seen = seen.clone();
            move |thing: &Thing, _| {
                seen.borrow_mut().push(thing.count());
                if thing.count() > 10 {
                    thing.set_count(10);
                }
            }
        });
        thing.set_count(12);
        assert_eq!(*seen.borrow(), [12, 10]);
    }

    #[test]
    fn objects_are_equal_only_to_themselves() {
        let (first, second) = (Thing::new(1), Thing::new(1));
        assert_eq!(first, first.clone());
        assert_ne!(first, second);
    }

    #[test]
    fn no_leak_in_a_subject_observer_pair() {
        struct Observer {
            subject: Rc<Thing>,
            heard: Cell<u32>,
            subscriptions: RefCell<Vec<Subscription>>,
        }
        let subject = Thing::new(1);
        let observer = Rc::new(Observer {
            subject: subject.clone(),
            heard: Cell::new(0),
            subscriptions: RefCell::new(Vec::new()),
        });
        // Both ways of reaching the observer from a listener, and one listener holding the subject.
        let by_owner = subject.changed().subscribe_weak(&observer, |observer, _| {
            observer.heard.set(observer.heard.get() + 1)
        });
        let by_weak = subject.changed().subscribe({
            let (observer, subject) = (Rc::downgrade(&observer), subject.clone());
            move |_| {
                let observer = observer.upgrade().unwrap();
                observer.heard.set(observer.heard.get() + subject.count());
            }
        });
        observer
            .subscriptions
            .borrow_mut()
            .extend([by_owner, by_weak]);
        observer.subject.set_count(2);
        assert_eq!(observer.heard.get(), 3);

        let (subject_left, observer_left) = (Rc::downgrade(&subject), Rc::downgrade(&observer));
        drop((subject, observer));
        assert!(subject_left.upgrade().is_none());
        assert!(observer_left.upgrade().is_none());
    }
}
