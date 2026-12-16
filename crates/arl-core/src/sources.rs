// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::rc::Rc;

use arl_model::Source;
use arl_observable::ObservableVec;

use crate::{Context, JobKind};

/// This device, the sticks and the online sources; turns volumes into sources and scans them.
pub struct Sources {
    ctx: Context,
}

impl Sources {
    pub fn new(ctx: &Context) -> Rc<Sources> {
        Rc::new(Sources { ctx: ctx.clone() })
    }

    /// The same list as `Library::sources()`.
    pub fn list(&self) -> &Rc<ObservableVec<Rc<Source>>> {
        self.ctx.library.sources()
    }

    /// Refused with the reason while a job writes to the source.
    pub fn eject(&self, source: &Rc<Source>) -> Result<(), EjectRefusal> {
        todo!()
    }

    pub fn rescan(&self, source: &Rc<Source>) {
        todo!()
    }

    pub fn set_download_target(&self, source: &Rc<Source>) {
        todo!()
    }

    pub fn download_target(&self) -> Option<Rc<Source>> {
        todo!()
    }
}

/// Why a source cannot be ejected now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EjectRefusal {
    Busy(JobKind),
    NotEjectable,
    /// The technical text.
    Failed(String),
}
