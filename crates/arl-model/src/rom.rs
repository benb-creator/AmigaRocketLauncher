// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use arl_observable::ObservableVec;

use crate::{Kickstart, Machine, RomIdentity, SourceId};

/// One identified ROM file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KickstartRom {
    pub identity: RomIdentity,
    pub source: SourceId,
    pub path: Arc<Path>,
    /// Needs `rom.key` beside it.
    pub encoded: bool,
    /// Found in `THEA1200/Kickstarts/`.
    pub from_thea1200: bool,
}

/// The ROMs known now, and the choice among them.
pub struct RomSet {
    list: Rc<ObservableVec<Rc<KickstartRom>>>,
}

impl RomSet {
    pub fn new() -> Rc<RomSet> {
        Rc::new(RomSet { list: ObservableVec::new() })
    }

    pub fn list(&self) -> &Rc<ObservableVec<Rc<KickstartRom>>> {
        &self.list
    }

    pub fn best_for(&self, machine: &Machine) -> Option<Rc<KickstartRom>> {
        todo!()
    }

    /// The Kickstart versions the machine can use, and the versions that are there.
    pub fn needed_and_found(&self, machine: &Machine) -> (Vec<Kickstart>, Vec<Kickstart>) {
        todo!()
    }
}
