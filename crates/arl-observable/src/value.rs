use std::cell::RefCell;
use std::rc::Rc;

use crate::{Notifier, Subscription};

/// One observable value.
pub struct Value<T> {
    value: RefCell<T>,
    changed: Notifier<T>,
}

impl<T: Clone + PartialEq + 'static> Value<T> {
    pub fn new(value: T) -> Self {
        Value {
            value: RefCell::new(value),
            changed: Notifier::new(),
        }
    }

    pub fn get(&self) -> T {
        self.value.borrow().clone()
    }

    /// Stores and notifies, unless the value is equal.
    pub fn set(&self, value: T) {
        if *self.value.borrow() == value {
            return;
        }
        let old = self.value.replace(value.clone());
        self.changed.emit(value);
        // Dropped after emitting, so a change made by its drop is queued after this one.
        drop(old);
    }

    /// The event is the new value.
    pub fn changed(&self) -> &Notifier<T> {
        &self.changed
    }

    /// Calls the listener now and after every change.
    pub fn observe(&self, listener: impl Fn(&T) + 'static) -> Subscription {
        // Subscribed first, so a change the listener makes on its first call reaches it too.
        let listener = Rc::new(listener);
        let subscription = self.changed.subscribe({
            let listener = listener.clone();
            move |value| listener(value)
        });
        listener(&self.get());
        subscription
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::notifier::tests::record;

    #[test]
    fn set_notifies_only_a_different_value() {
        let value = Value::new(1);
        let (log, _subscription) = record(value.changed());
        value.set(1);
        value.set(2);
        value.set(2);
        value.set(1);
        assert_eq!(*log.borrow(), [2, 1]);
        assert_eq!(value.get(), 1);
    }

    #[test]
    fn observe_calls_now_and_after_every_change() {
        let value = Value::new("a");
        let log = Rc::new(RefCell::new(Vec::new()));
        let subscription = value.observe({
            let log = log.clone();
            move |text: &&str| log.borrow_mut().push(*text)
        });
        value.set("b");
        drop(subscription);
        value.set("c");
        assert_eq!(*log.borrow(), ["a", "b"]);
    }

    #[test]
    fn later_listeners_hear_a_correction_made_by_an_earlier_one_in_order() {
        let value = Rc::new(Value::new(0));
        let _clamp = value.observe({
            let value = Rc::downgrade(&value);
            move |number: &u32| {
                if *number > 10 {
                    value.upgrade().unwrap().set(10);
                }
            }
        });
        let (log, _subscription) = record(value.changed());
        value.set(15);
        assert_eq!(*log.borrow(), [15, 10]);
        assert_eq!(value.get(), 10);
    }

    #[test]
    fn observe_hears_a_change_the_listener_makes_on_its_first_call() {
        let value = Rc::new(Value::new(20));
        let log = Rc::new(RefCell::new(Vec::new()));
        let _clamp = value.observe({
            let (value, log) = (Rc::downgrade(&value), log.clone());
            move |number: &u32| {
                log.borrow_mut().push(*number);
                if *number > 10 {
                    value.upgrade().unwrap().set(10);
                }
            }
        });
        assert_eq!(*log.borrow(), [20, 10]);
    }
}
