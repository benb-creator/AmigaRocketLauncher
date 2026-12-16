use std::cell::RefCell;
use std::mem;
use std::rc::Rc;

/// Work postponed to the end of the current turn of the main loop; one entry per key.
pub struct Turn {
    work: RefCell<Vec<(TurnKey, Work)>>,
}

type Work = Box<dyn FnOnce()>;

impl Turn {
    pub fn new() -> Rc<Turn> {
        Rc::new(Turn {
            work: RefCell::new(Vec::new()),
        })
    }

    /// Runs `work` once at the next flush(); a second defer with the same key replaces the first.
    /// The replaced work keeps its place in the order.
    pub fn defer(&self, key: TurnKey, work: impl FnOnce() + 'static) {
        let mut list = self.work.borrow_mut();
        match list.iter_mut().find(|(other, _)| *other == key) {
            None => list.push((key, Box::new(work))),
            Some(entry) => {
                let replaced = mem::replace(&mut entry.1, Box::new(work));
                // What its captures do when dropped may defer again.
                drop(list);
                drop(replaced);
            }
        }
    }

    /// Runs the deferred work in the order it was first deferred; work deferred meanwhile runs too.
    pub fn flush(&self) {
        loop {
            let list = mem::take(&mut *self.work.borrow_mut());
            if list.is_empty() {
                return;
            }
            for (_, work) in list {
                work();
            }
        }
    }
}

/// Names one piece of deferred work: the address of its owner and a small number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TurnKey {
    owner: usize,
    part: u32,
}

impl TurnKey {
    pub fn new<O: ?Sized>(owner: &O, part: u32) -> TurnKey {
        TurnKey {
            owner: owner as *const O as *const () as usize,
            part,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    #[test]
    fn deferred_work_runs_once_at_flush_and_a_key_keeps_its_first_place() {
        let turn = Turn::new();
        let owner = 0u8;
        let log = Rc::new(RefCell::new(Vec::new()));
        for (part, text) in [(0, "a"), (1, "b"), (0, "c")] {
            let log = log.clone();
            turn.defer(TurnKey::new(&owner, part), move || {
                log.borrow_mut().push(text)
            });
        }
        assert!(log.borrow().is_empty());
        turn.flush();
        turn.flush();
        assert_eq!(*log.borrow(), ["c", "b"]);
    }

    #[test]
    fn work_deferred_while_flushing_runs_in_the_same_flush() {
        let turn = Turn::new();
        let log = Rc::new(RefCell::new(Vec::new()));
        turn.defer(TurnKey::new(&*turn, 0), {
            let (inner, log) = (Rc::downgrade(&turn), log.clone());
            move || {
                log.borrow_mut().push("first");
                let turn = inner.upgrade().unwrap();
                // The same key again: it ran already, so it runs once more.
                turn.defer(TurnKey::new(&*turn, 0), move || {
                    log.borrow_mut().push("again")
                });
            }
        });
        turn.flush();
        assert_eq!(*log.borrow(), ["first", "again"]);
    }

    #[test]
    fn keys_of_different_owners_differ() {
        let (first, second) = (1u32, 1u32);
        assert_ne!(TurnKey::new(&first, 0), TurnKey::new(&second, 0));
        assert_eq!(TurnKey::new(&first, 0), TurnKey::new(&first, 0));
        assert_ne!(TurnKey::new(&first, 0), TurnKey::new(&first, 1));
    }
}
