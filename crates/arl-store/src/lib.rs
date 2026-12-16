//! Persistence: the SQLite cache, files on sticks, settings and session files.

pub mod catalog;
pub mod db;
pub mod error;
pub mod files;
pub mod pegasus;
pub mod safe_file;
pub mod stick;
pub mod stick_state;

pub use db::CacheDb;
pub use error::StoreError;
