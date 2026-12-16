use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};

use arl_store::{CacheDb, StoreError};

use super::task::Call;
use crate::{JobEnd, JobSpec, Jobs, Lane};

/// Posts closures to the database lane; `then` runs on the main thread.
#[derive(Clone)]
pub struct Db {
    jobs: Rc<Jobs>,
    /// Opened on the database lane; only that lane locks it.
    database: Arc<Mutex<Option<CacheDb>>>,
}

impl Db {
    pub fn new(jobs: &Rc<Jobs>) -> Db {
        Db {
            jobs: jobs.clone(),
            database: Arc::new(Mutex::new(None)),
        }
    }

    /// Opens the database file, or a database in memory, in place of the open one.
    pub fn open(&self, file: Option<PathBuf>, then: impl FnOnce(Result<(), StoreError>) + 'static) {
        let database = self.database.clone();
        self.start(
            move || {
                let opened = match &file {
                    Some(file) => CacheDb::open(file)?,
                    None => CacheDb::open_in_memory()?,
                };
                *database.lock().unwrap_or_else(PoisonError::into_inner) = Some(opened);
                Ok(())
            },
            then,
        );
    }

    /// Deletes the database file and opens a new, empty one.
    pub fn rebuild(&self, file: PathBuf, then: impl FnOnce(Result<(), StoreError>) + 'static) {
        let database = self.database.clone();
        self.start(
            move || {
                let mut database = database.lock().unwrap_or_else(PoisonError::into_inner);
                *database = None;
                *database = Some(CacheDb::create(&file)?);
                Ok(())
            },
            then,
        );
    }

    pub fn read<R: Send + 'static>(
        &self,
        query: impl FnOnce(&CacheDb) -> Result<R, StoreError> + Send + 'static,
        then: impl FnOnce(Result<R, StoreError>) + 'static,
    ) {
        let database = self.database.clone();
        self.start(
            move || match database
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_ref()
            {
                Some(database) => query(database),
                None => Err(StoreError::Io("no database is open".into())),
            },
            then,
        );
    }

    /// A failed change is logged.
    pub fn write(
        &self,
        change: impl FnOnce(&mut CacheDb) -> Result<(), StoreError> + Send + 'static,
    ) {
        let database = self.database.clone();
        self.start(
            move || match database
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_mut()
            {
                Some(database) => change(database),
                None => Err(StoreError::Io("no database is open".into())),
            },
            |result| {
                if let Err(error) = result {
                    log::warn!("database change failed: {error}");
                }
            },
        );
    }

    /// Closes the database after the calls queued before.
    pub fn close(&self) {
        let database = self.database.clone();
        self.start(
            move || {
                database
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .take();
                Ok(())
            },
            |_| {},
        );
    }

    fn start<R: Send + 'static>(
        &self,
        work: impl FnOnce() -> Result<R, StoreError> + Send + 'static,
        then: impl FnOnce(Result<R, StoreError>) + 'static,
    ) {
        self.jobs.start(
            JobSpec::internal(Lane::Db),
            Call(work),
            |()| {},
            move |end| {
                then(match end {
                    JobEnd::Done(result) => result,
                    JobEnd::Panicked(message) => {
                        Err(StoreError::Io(format!("panicked: {message}")))
                    }
                    JobEnd::Cancelled => Err(StoreError::Io("cancelled".into())),
                })
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::path::Path;
    use std::time::{Duration, Instant};

    use arl_model::{SourceId, Timestamp};
    use arl_store::db::SourceRow;

    use super::*;
    use crate::Environment;

    /// Calls `read` with `query` and pumps until the answer is there.
    fn ask<R: Send + 'static>(
        db: &Db,
        query: impl FnOnce(&CacheDb) -> Result<R, StoreError> + Send + 'static,
    ) -> Result<R, StoreError> {
        let answer = Rc::new(RefCell::new(None));
        db.read(query, {
            let answer = answer.clone();
            move |result| *answer.borrow_mut() = Some(result)
        });
        let deadline = Instant::now() + Duration::from_secs(5);
        while answer.borrow().is_none() {
            assert!(Instant::now() < deadline, "timed out");
            db.jobs.wait(Some(Duration::from_millis(10)));
            db.jobs.pump(Duration::from_secs(1));
        }
        answer.take().unwrap()
    }

    #[test]
    fn calls_run_in_order_on_the_open_database() {
        let jobs = Jobs::new(&Environment::for_tests(Path::new("/nowhere/arl")));
        let db = Db::new(&jobs);
        assert!(matches!(
            ask(&db, |db| db.sources()),
            Err(StoreError::Io(_))
        ));
        db.open(None, |opened| assert_eq!(opened, Ok(())));
        db.write(|db| {
            db.set_source(&SourceRow {
                id: SourceId::Device,
                name: "This device".into(),
                serial: None,
                last_seen: Timestamp(1),
                ticked: true,
                download_target: false,
                last_scan: None,
            })
        });
        assert_eq!(ask(&db, |db| db.sources()).map(|rows| rows.len()), Ok(1));
        db.close();
        assert!(matches!(
            ask(&db, |db| db.sources()),
            Err(StoreError::Io(_))
        ));
    }
}
