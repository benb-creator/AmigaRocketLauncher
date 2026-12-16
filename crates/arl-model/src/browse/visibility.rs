// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::rc::Rc;

use arl_observable::{Notifier, ObservableVec, Subscriptions, Value};

use crate::{Filters, Game, Source};

/// Which games count at all: the online switch, the sources' ticks and the filters.
pub struct Visibility {
    show_online: Value<bool>,
    sources: Rc<ObservableVec<Rc<Source>>>,
    filters: Rc<Filters>,
    changed: Notifier<()>,
    subscriptions: Subscriptions,
}

impl Visibility {
    pub fn new(sources: &Rc<ObservableVec<Rc<Source>>>, filters: &Rc<Filters>) -> Rc<Visibility> {
        todo!()
    }

    /// The switch "Local + Online".
    pub fn show_online(&self) -> &Value<bool> {
        &self.show_online
    }

    pub fn allows(&self, game: &Game) -> bool {
        todo!()
    }

    pub fn changed(&self) -> &Notifier<()> {
        &self.changed
    }
}
