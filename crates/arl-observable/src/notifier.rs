use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

/// A list of listeners for events of type `E`; delivery is queued and never nested.
///
/// Events are numbered. A listener hears only the events emitted after it subscribed, because what
/// it read of the sender before then already includes the earlier ones, even those still queued.
pub struct Notifier<E> {
    /// In the order of subscribing. Only grows while delivering, so delivery can walk it by index.
    listeners: RefCell<Vec<Listener<E>>>,
    /// The subscriptions of attached listeners, which live as long as the notifier.
    attached: RefCell<Vec<Subscription>>,
    queue: RefCell<VecDeque<Queued<E>>>,
    /// The number of the next event.
    next: Cell<u64>,
    delivering: Cell<bool>,
}

struct Listener<E> {
    /// The number of the first event it hears.
    since: u64,
    call: Weak<dyn Fn(&E)>,
}

struct Queued<E> {
    number: u64,
    reset: bool,
    event: E,
}

impl<E: 'static> Notifier<E> {
    pub fn new() -> Self {
        Notifier {
            listeners: RefCell::new(Vec::new()),
            attached: RefCell::new(Vec::new()),
            queue: RefCell::new(VecDeque::new()),
            next: Cell::new(0),
            delivering: Cell::new(false),
        }
    }

    /// The listener lives as long as the returned Subscription.
    pub fn subscribe(&self, listener: impl Fn(&E) + 'static) -> Subscription {
        let listener = Rc::new(listener);
        let mut listeners = self.listeners.borrow_mut();
        // Dropping ended listeners only when the list would grow keeps subscribing amortised O(1).
        if listeners.len() == listeners.capacity() && !self.delivering.get() {
            listeners.retain(|listener| listener.call.strong_count() > 0);
        }
        listeners.push(Listener {
            since: self.next.get(),
            call: Rc::downgrade(&listener) as Weak<dyn Fn(&E)>,
        });
        Subscription {
            _listener: listener,
        }
    }

    /// As subscribe(), for a listener that needs its owner; ends also when the owner is gone.
    pub fn subscribe_weak<O: 'static>(
        &self,
        owner: &Rc<O>,
        listener: impl Fn(&O, &E) + 'static,
    ) -> Subscription {
        let owner = Rc::downgrade(owner);
        self.subscribe(move |event| {
            if let Some(owner) = owner.upgrade() {
                listener(&owner, event);
            }
        })
    }

    /// The listener lives as long as this notifier.
    pub fn attach(&self, listener: impl Fn(&E) + 'static) {
        let subscription = self.subscribe(listener);
        self.attached.borrow_mut().push(subscription);
    }

    /// Queues the event; delivers now unless this notifier is already delivering.
    pub fn emit(&self, event: E) {
        self.enqueue(event, false);
    }

    /// As emit(), for an event after which listeners read the sender's whole state again. A listener
    /// skips the events that were queued before it hears this one: what it reads includes them.
    pub fn emit_reset(&self, event: E) {
        self.enqueue(event, true);
    }

    pub fn has_listeners(&self) -> bool {
        self.listeners
            .borrow()
            .iter()
            .any(|listener| listener.call.strong_count() > 0)
    }

    fn enqueue(&self, event: E, reset: bool) {
        let number = self.next.get();
        self.next.set(number + 1);
        self.queue.borrow_mut().push_back(Queued {
            number,
            reset,
            event,
        });
        if self.delivering.replace(true) {
            return;
        }
        let _delivery = Delivery(&self.delivering);
        loop {
            // Not `while let`: its temporaries, here the queue's borrow, would live through the body.
            let Some(queued) = self.queue.borrow_mut().pop_front() else {
                break;
            };
            let count = self.listeners.borrow().len();
            for at in 0..count {
                let call = {
                    let listener = &mut self.listeners.borrow_mut()[at];
                    if listener.since > queued.number {
                        continue;
                    }
                    if queued.reset {
                        listener.since = self.next.get();
                    }
                    listener.call.upgrade()
                };
                if let Some(call) = call {
                    call(&queued.event);
                }
            }
        }
    }
}

impl<E: 'static> Default for Notifier<E> {
    fn default() -> Self {
        Self::new()
    }
}

/// Ends a delivery also when a listener panics, so the notifier keeps working if the panic is caught.
struct Delivery<'a>(&'a Cell<bool>);

impl Drop for Delivery<'_> {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

/// Owns one listener; dropping it unsubscribes.
#[must_use = "dropping a Subscription ends it"]
pub struct Subscription {
    _listener: Rc<dyn Any>,
}

/// A bag of subscriptions that end together (all of one widget, one service).
#[derive(Default)]
pub struct Subscriptions {
    list: Vec<Subscription>,
}

impl Subscriptions {
    pub fn add(&mut self, subscription: Subscription) {
        self.list.push(subscription);
    }

    pub fn clear(&mut self) {
        self.list.clear();
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    use super::*;

    pub(crate) type Log<E> = Rc<RefCell<Vec<E>>>;

    /// Records the events of a notifier.
    pub(crate) fn record<E: Clone + 'static>(notifier: &Notifier<E>) -> (Log<E>, Subscription) {
        let log = Rc::new(RefCell::new(Vec::new()));
        let subscription = notifier.subscribe({
            let log = log.clone();
            move |event: &E| log.borrow_mut().push(event.clone())
        });
        (log, subscription)
    }

    #[test]
    fn all_listeners_hear_events_in_the_order_of_emitting_under_reentrant_emits() {
        let notifier = Rc::new(Notifier::new());
        let log = Rc::new(RefCell::new(Vec::new()));
        let _first = notifier.subscribe({
            let (notifier, log) = (Rc::downgrade(&notifier), log.clone());
            move |event: &u32| {
                log.borrow_mut().push(("first", *event));
                if *event == 1 {
                    let notifier = notifier.upgrade().unwrap();
                    notifier.emit(2);
                    notifier.emit(3);
                }
            }
        });
        let _second = notifier.subscribe({
            let log = log.clone();
            move |event: &u32| log.borrow_mut().push(("second", *event))
        });
        notifier.emit(1);
        assert_eq!(
            *log.borrow(),
            [
                ("first", 1),
                ("second", 1),
                ("first", 2),
                ("second", 2),
                ("first", 3),
                ("second", 3)
            ]
        );
    }

    #[test]
    fn a_listener_removed_during_delivery_is_not_called_any_more() {
        let notifier = Notifier::new();
        let removed: Rc<RefCell<Option<Subscription>>> = Rc::new(RefCell::new(None));
        let _remover = notifier.subscribe({
            let removed = removed.clone();
            move |_: &u32| drop(removed.borrow_mut().take())
        });
        let (log, subscription) = record(&notifier);
        *removed.borrow_mut() = Some(subscription);
        notifier.emit(1);
        notifier.emit(2);
        assert!(log.borrow().is_empty());
    }

    #[test]
    fn a_listener_can_end_its_own_subscription_while_it_runs() {
        let notifier = Notifier::new();
        let own: Rc<RefCell<Option<Subscription>>> = Rc::new(RefCell::new(None));
        let calls = Rc::new(Cell::new(0));
        *own.borrow_mut() = Some(notifier.subscribe({
            let (own, calls) = (own.clone(), calls.clone());
            move |_: &u32| {
                drop(own.borrow_mut().take());
                calls.set(calls.get() + 1);
            }
        }));
        notifier.emit(1);
        notifier.emit(2);
        assert_eq!(calls.get(), 1);
        assert!(!notifier.has_listeners());
    }

    #[test]
    fn a_dropped_listener_is_not_called() {
        let notifier = Notifier::new();
        let (log, subscription) = record(&notifier);
        notifier.emit(1);
        drop(subscription);
        notifier.emit(2);
        assert_eq!(*log.borrow(), [1]);
        assert!(!notifier.has_listeners());
    }

    #[test]
    fn a_listener_added_during_delivery_hears_only_events_emitted_after_it() {
        let notifier = Rc::new(Notifier::new());
        let added = Rc::new(RefCell::new(Vec::new()));
        let _adder = notifier.subscribe({
            let (notifier, added) = (Rc::downgrade(&notifier), added.clone());
            move |event: &u32| {
                if *event == 1 {
                    let notifier = notifier.upgrade().unwrap();
                    // Queued before the new listener exists: whatever it reads already includes it.
                    notifier.emit(2);
                    added.borrow_mut().push(record(&notifier));
                    notifier.emit(3);
                }
            }
        });
        notifier.emit(1);
        notifier.emit(4);
        assert_eq!(*added.borrow()[0].0.borrow(), [3, 4]);
    }

    #[test]
    fn a_reset_makes_listeners_skip_the_events_it_already_includes() {
        #[derive(Clone)]
        enum Change {
            Added(u32),
            Reset,
        }
        let state = Rc::new(RefCell::new(vec![1]));
        let notifier = Rc::new(Notifier::new());
        // Changes the state on a reset, before the mirror hears the reset.
        let _changer = notifier.subscribe({
            let (state, notifier) = (state.clone(), Rc::downgrade(&notifier));
            move |change: &Change| {
                if let Change::Reset = change {
                    state.borrow_mut().push(7);
                    notifier.upgrade().unwrap().emit(Change::Added(7));
                }
            }
        });
        let mirror = Rc::new(RefCell::new(Vec::new()));
        let _mirror = notifier.subscribe({
            let (state, mirror) = (state.clone(), mirror.clone());
            move |change: &Change| match change {
                Change::Added(value) => mirror.borrow_mut().push(*value),
                Change::Reset => *mirror.borrow_mut() = state.borrow().clone(),
            }
        });
        *state.borrow_mut() = vec![5];
        notifier.emit_reset(Change::Reset);
        state.borrow_mut().push(8);
        notifier.emit(Change::Added(8));
        assert_eq!(*mirror.borrow(), [5, 7, 8]);
        assert_eq!(*mirror.borrow(), *state.borrow());
    }

    #[test]
    fn subscribe_weak_ends_when_the_owner_is_gone() {
        let notifier = Notifier::new();
        let owner = Rc::new(Cell::new(0));
        let _subscription =
            notifier.subscribe_weak(&owner, |owner, event: &u32| owner.set(owner.get() + event));
        notifier.emit(2);
        assert_eq!(owner.get(), 2);
        let weak = Rc::downgrade(&owner);
        drop(owner);
        notifier.emit(3);
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn an_attached_listener_lives_as_long_as_the_notifier() {
        let notifier = Notifier::new();
        let heard = Rc::new(Cell::new(0));
        notifier.attach({
            let heard = heard.clone();
            move |event: &u32| heard.set(heard.get() + event)
        });
        assert!(notifier.has_listeners());
        notifier.emit(1);
        notifier.emit(2);
        assert_eq!(heard.get(), 3);
        drop(notifier);
        assert_eq!(Rc::strong_count(&heard), 1);
    }

    #[test]
    fn subscriptions_end_together() {
        let notifier = Notifier::new();
        let (log, first) = record(&notifier);
        let (_, second) = record(&notifier);
        let mut subscriptions = Subscriptions::default();
        subscriptions.add(first);
        subscriptions.add(second);
        notifier.emit(1);
        subscriptions.clear();
        notifier.emit(2);
        assert_eq!(*log.borrow(), [1]);
        assert!(!notifier.has_listeners());
    }

    #[test]
    fn ended_listeners_are_dropped_from_the_list() {
        let notifier: Notifier<u32> = Notifier::new();
        for _ in 0..1000 {
            drop(notifier.subscribe(|_| {}));
        }
        let _kept = notifier.subscribe(|_| {});
        assert!(notifier.listeners.borrow().len() <= 8);
        assert!(notifier.has_listeners());
    }

    #[test]
    fn keeps_delivering_after_a_listener_panicked() {
        let notifier = Notifier::new();
        let _failing = notifier.subscribe(|event: &u32| assert!(*event != 1, "listener failed"));
        let (log, _subscription) = record(&notifier);
        assert!(catch_unwind(AssertUnwindSafe(|| notifier.emit(1))).is_err());
        notifier.emit(2);
        assert_eq!(*log.borrow(), [2]);
    }
}
