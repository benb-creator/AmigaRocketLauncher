//! Binding the UI to observables: observer callbacks only record, in a `Watch` (a flag) or a
//! `ListWatch` (a queue of list changes), and ask the main loop for a frame; the widget applies
//! what was recorded in `update()`. So no observer touches the scene, many changes in one turn
//! cost one update, and a dropped widget stops listening.

use std::cell::{Cell, RefCell};
use std::mem;
use std::rc::Rc;
use std::time::{Duration, Instant};

use arl_observable::{List, ListChange, Notifier, Subscription};

/// Requests for another pass of the main loop, now or at a time; clones share them.
#[derive(Clone, Debug, Default)]
pub struct Frames(Rc<(Cell<bool>, Cell<Option<Instant>>)>);

impl Frames {
    pub fn new() -> Frames {
        Frames::default()
    }

    /// The loop does not wait for input before its next pass.
    pub fn request(&self) {
        self.0.0.set(true);
    }

    /// The loop makes a pass at `at` at the latest (a clock that ticks each second).
    pub fn request_at(&self, at: Instant) {
        let due = &self.0.1;
        if due.get().is_none_or(|due| at < due) {
            due.set(Some(at));
        }
    }

    /// True if a frame was requested since the last call; the loop calls it before it waits.
    pub fn take(&self) -> bool {
        self.0.0.replace(false)
    }

    /// How long the loop may wait for the earliest timed request; a request that is due is used up.
    pub fn wait(&self, now: Instant) -> Option<Duration> {
        let due = &self.0.1;
        let at = due.get()?;
        if at <= now {
            due.set(None);
            return Some(Duration::ZERO);
        }
        Some(at - now)
    }
}

/// "Read this again": a flag that observers of values and object properties set.
/// Clones share the flag.
#[derive(Clone, Debug)]
pub struct Watch {
    changed: Rc<Cell<bool>>,
    frames: Frames,
}

impl Watch {
    pub fn new(frames: &Frames) -> Watch {
        Watch {
            changed: Rc::default(),
            frames: frames.clone(),
        }
    }

    /// Records a change; only the first one until `take()` asks for a frame.
    pub fn mark(&self) {
        if !self.changed.replace(true) {
            self.frames.request();
        }
    }

    /// True if something changed since the last call.
    pub fn take(&self) -> bool {
        self.changed.replace(false)
    }

    /// Marks on every event of `notifier`, as long as the subscription lives.
    pub fn on<E: 'static>(&self, notifier: &Notifier<E>) -> Subscription {
        let watch = self.clone();
        notifier.subscribe(move |_| watch.mark())
    }

    /// Marks on the events of `notifier` that `keep` accepts, e.g. the properties a widget shows.
    pub fn on_some<E: 'static>(
        &self,
        notifier: &Notifier<E>,
        keep: impl Fn(&E) -> bool + 'static,
    ) -> Subscription {
        let watch = self.clone();
        notifier.subscribe(move |event| {
            if keep(event) {
                watch.mark();
            }
        })
    }
}

/// The changes of one list since the widget last applied them, in order. Listens as long as it lives.
pub struct ListWatch<T> {
    changes: Rc<RefCell<Vec<ListChange<T>>>>,
    _subscription: Subscription,
}

impl<T: Clone + 'static> ListWatch<T> {
    pub fn new(list: &dyn List<T>, frames: &Frames) -> ListWatch<T> {
        // Beyond this many changes in one go, reading the list again is cheaper.
        const MOST: usize = 256;
        let changes: Rc<RefCell<Vec<ListChange<T>>>> = Rc::default();
        let subscription = list.changed().subscribe({
            let changes = changes.clone();
            let frames = frames.clone();
            move |change: &ListChange<T>| {
                let mut changes = changes.borrow_mut();
                // After a reset the widget reads the whole list, which then holds the later changes too.
                if matches!(changes.last(), Some(ListChange::Reset)) {
                    return;
                }
                if matches!(change, ListChange::Reset) || changes.len() == MOST {
                    changes.clear();
                    changes.push(ListChange::Reset);
                } else {
                    changes.push(change.clone());
                }
                if changes.len() == 1 {
                    frames.request();
                }
            }
        });
        ListWatch {
            changes,
            _subscription: subscription,
        }
    }

    /// The recorded changes in order, oldest first; afterwards none are recorded.
    pub fn take(&self) -> Vec<ListChange<T>> {
        mem::take(&mut *self.changes.borrow_mut())
    }
}

#[cfg(test)]
mod tests {
    use arl_observable::{ObservableVec, Value};

    use super::*;

    #[test]
    fn watch_coalesces_changes_into_one_update_and_one_frame() {
        let frames = Frames::new();
        let watch = Watch::new(&frames);
        let value = Value::new(0);
        let _subscription = watch.on(value.changed());
        assert!(!watch.take() && !frames.take());
        for n in 1..=100 {
            value.set(n);
        }
        assert!(frames.take(), "a frame is requested");
        assert!(!frames.take(), "only once");
        assert!(watch.take());
        assert!(!watch.take());
        value.set(7);
        assert!(watch.take() && frames.take(), "marks again after take()");
    }

    #[test]
    fn timed_requests_keep_the_earliest_and_are_used_up_when_due() {
        let frames = Frames::new();
        let now = Instant::now();
        assert_eq!(frames.wait(now), None);
        frames.request_at(now + Duration::from_secs(2));
        frames.request_at(now + Duration::from_secs(1));
        assert_eq!(frames.wait(now), Some(Duration::from_secs(1)));
        let later = now + Duration::from_secs(1);
        assert_eq!(frames.wait(later), Some(Duration::ZERO));
        assert_eq!(frames.wait(later), None, "used up");
        assert!(!frames.take(), "no frame for now");
    }

    #[test]
    fn watch_with_filter_and_end_of_subscription() {
        let frames = Frames::new();
        let watch = Watch::new(&frames);
        let value = Value::new(0);
        let subscription = watch.on_some(value.changed(), |n| n % 2 == 0);
        value.set(1);
        assert!(!watch.take());
        value.set(2);
        assert!(watch.take());
        drop(subscription);
        value.set(4);
        assert!(!watch.take(), "a dropped subscription stops listening");
    }

    #[test]
    fn list_watch_records_in_order_and_resets() {
        let frames = Frames::new();
        let list = ObservableVec::new();
        let watch = ListWatch::new(&*list, &frames);
        list.push(1);
        list.push(2);
        list.remove_at(0);
        assert!(frames.take());
        assert_eq!(
            watch.take(),
            vec![
                ListChange::Inserted { at: 0, item: 1 },
                ListChange::Inserted { at: 1, item: 2 },
                ListChange::Removed { at: 0, item: 1 },
            ]
        );
        assert!(watch.take().is_empty());
        // A reset replaces what came before and swallows what follows, until taken.
        list.push(3);
        list.replace_all(vec![5, 6]);
        list.push(7);
        assert_eq!(watch.take(), vec![ListChange::Reset]);
        list.push(8);
        assert_eq!(watch.take().len(), 1);
        // Many changes at once become a reset.
        for n in 0..1000 {
            list.push(n);
        }
        assert_eq!(watch.take(), vec![ListChange::Reset]);
        drop(watch);
        assert!(!list.changed().has_listeners());
    }
}
