use std::path::{Path, PathBuf};
use std::rc::Rc;

use arl_observable::{Turn, TurnKey};
use arl_store::StoreError;

use super::task::Call;
use crate::{JobEnd, JobSpec, Jobs, Lane, Notice, NoticeKind, Notices};

/// A file of this device (settings, session), written on its own lane at the end of a turn in
/// which it changed; a failure is told.
pub(crate) struct DeviceFile {
    path: PathBuf,
    turn: Rc<Turn>,
    jobs: Rc<Jobs>,
    notices: Rc<Notices>,
}

impl DeviceFile {
    pub(crate) fn new(
        path: PathBuf,
        turn: &Rc<Turn>,
        jobs: &Rc<Jobs>,
        notices: &Rc<Notices>,
    ) -> DeviceFile {
        DeviceFile {
            path,
            turn: turn.clone(),
            jobs: jobs.clone(),
            notices: notices.clone(),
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
        let (path, jobs, notices) = (self.path.clone(), self.jobs.clone(), self.notices.clone());
        self.turn.defer(TurnKey::new(self, 0), move || {
            let target = path.clone();
            jobs.start(
                JobSpec::internal(Lane::Files),
                Call(move || write(&path)),
                |()| {},
                move |end| {
                    let error = match end {
                        JobEnd::Done(Ok(())) | JobEnd::Cancelled => return,
                        JobEnd::Done(Err(error)) => error.to_string(),
                        JobEnd::Panicked(message) => message,
                    };
                    log::error!("cannot write {}: {error}", target.display());
                    notices.emit(Notice {
                        kind: NoticeKind::NotSaved {
                            path: target.as_path().into(),
                        },
                        technical: Some(error.into()),
                        actions: Vec::new(),
                    });
                },
            );
        });
    }
}
