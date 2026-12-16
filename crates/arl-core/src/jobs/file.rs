use std::path::{Path, PathBuf};
use std::rc::Rc;

use arl_model::SourceId;
use arl_observable::{Turn, TurnKey};
use arl_store::StoreError;

use super::task::Call;
use crate::{JobEnd, JobSpec, Jobs, Lane};

/// A file of this device (settings, session), written on the device's disk lane at the end of a
/// turn in which it changed.
pub(crate) struct DeviceFile {
    path: PathBuf,
    turn: Rc<Turn>,
    jobs: Rc<Jobs>,
}

impl DeviceFile {
    pub(crate) fn new(path: PathBuf, turn: &Rc<Turn>, jobs: &Rc<Jobs>) -> DeviceFile {
        DeviceFile {
            path,
            turn: turn.clone(),
            jobs: jobs.clone(),
        }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Runs `write` at the end of the turn; of several saves in one turn the last one runs.
    pub(crate) fn save(
        &self,
        write: impl FnOnce(&Path) -> Result<(), StoreError> + Send + 'static,
    ) {
        let (path, jobs) = (self.path.clone(), self.jobs.clone());
        self.turn.defer(TurnKey::new(self, 0), move || {
            let target = path.clone();
            jobs.start(
                JobSpec::internal(Lane::Disk(SourceId::Device)),
                Call(move || write(&path)),
                |()| {},
                move |end| match end {
                    JobEnd::Done(Ok(())) | JobEnd::Cancelled => {}
                    JobEnd::Done(Err(error)) => {
                        log::warn!("cannot write {}: {error}", target.display())
                    }
                    JobEnd::Panicked(message) => {
                        log::warn!("cannot write {}: {message}", target.display())
                    }
                },
            );
        });
    }
}
