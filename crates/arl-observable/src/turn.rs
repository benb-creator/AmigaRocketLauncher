// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::cell::RefCell;
use std::rc::Rc;

/// Work postponed to the end of the current turn of the main loop; one entry per key.
pub struct Turn {
    work: RefCell<Vec<(TurnKey, Box<dyn FnOnce()>)>>,
}

impl Turn {
    pub fn new() -> Rc<Turn> {
        Rc::new(Turn { work: RefCell::new(Vec::new()) })
    }

    /// Runs `work` once at the next flush(); a second defer with the same key replaces the first.
    pub fn defer(&self, key: TurnKey, work: impl FnOnce() + 'static) {
        todo!()
    }

    pub fn flush(&self) {
        todo!()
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
        TurnKey { owner: owner as *const O as *const () as usize, part }
    }
}
