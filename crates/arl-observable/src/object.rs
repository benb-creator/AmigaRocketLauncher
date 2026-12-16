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
        let mut current = self.0.borrow_mut();
        if *current == value {
            return false;
        }
        *current = value;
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
