// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::rc::Rc;
use std::sync::{Arc, Mutex};

use arl_store::{CacheDb, StoreError};

use crate::Jobs;

/// Posts closures to the database lane; `then` runs on the main thread.
#[derive(Clone)]
pub struct Db {
    jobs: Rc<Jobs>,
    /// Opened on the database lane; only that lane locks it.
    database: Arc<Mutex<Option<CacheDb>>>,
}

impl Db {
    pub fn new(jobs: &Rc<Jobs>) -> Db {
        Db { jobs: jobs.clone(), database: Arc::new(Mutex::new(None)) }
    }

    pub fn read<R: Send + 'static>(
        &self,
        query: impl FnOnce(&CacheDb) -> Result<R, StoreError> + Send + 'static,
        then: impl FnOnce(Result<R, StoreError>) + 'static,
    ) {
        todo!()
    }

    pub fn write(&self, change: impl FnOnce(&mut CacheDb) -> Result<(), StoreError> + Send + 'static) {
        todo!()
    }
}
