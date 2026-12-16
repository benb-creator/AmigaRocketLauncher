// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

//! The cache database: schema with version, rebuilt on mismatch or damage; typed methods per table.

use std::path::Path;

use crate::StoreError;

pub mod metadata;
pub mod online;

/// Facade over the SQLite cache; used only on the database lane.
pub struct CacheDb {
    connection: rusqlite::Connection,
}

impl CacheDb {
    /// Opens the file; deletes and recreates it if its schema version differs or it is damaged.
    pub fn open(path: &Path) -> Result<CacheDb, StoreError> {
        todo!()
    }

    /// A database in memory, for tests.
    pub fn open_in_memory() -> Result<CacheDb, StoreError> {
        todo!()
    }
}
