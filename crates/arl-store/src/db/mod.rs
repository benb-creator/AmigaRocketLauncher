//! The cache database: schema with version, rebuilt on mismatch; typed methods per table.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use rusqlite::types::{Assign, FromSql, FromSqlError, FromSqlResult, ToSql, ValueRef};
use rusqlite::{Connection, OptionalExtension, Params, Transaction};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::StoreError;

mod file;
mod game;
mod job;
pub mod metadata;
pub mod online;
mod rom;
#[cfg(test)]
mod sample;
mod source;

pub use file::{FileCheck, Fingerprints};
pub use job::JobRecord;
pub use source::SourceRow;

/// Facade over the SQLite cache; used only on the database lane.
///
/// Sources are stored as the JSON of `SourceId`; enums, lists and nested records as JSON too.
pub struct CacheDb {
    connection: Connection,
}

impl CacheDb {
    /// Raised with every change of `schema.sql`; a file of another version is rebuilt.
    const VERSION: u32 = 1;

    /// Opens the file, or creates it; a file of another schema version is deleted and created anew.
    /// A file that fails the integrity check is reported as `Damaged` and left alone: see `create`.
    pub fn open(path: &Path) -> Result<CacheDb, StoreError> {
        if !path.exists() {
            return CacheDb::create(path);
        }
        let db = CacheDb::configure(Connection::open(path)?)?;
        let problems = db
            .connection
            .prepare("PRAGMA quick_check")?
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        if problems != ["ok"] {
            return Err(StoreError::Damaged(problems.join("; ")));
        }
        // The file passed the check, so a failing query means the table is missing: not our schema.
        let version = db
            .connection
            .query_row(
                "SELECT value FROM meta WHERE key = 'schema_version'",
                [],
                |row| row.get::<_, String>(0),
            )
            .ok();
        if version == Some(CacheDb::VERSION.to_string()) {
            return Ok(db);
        }
        log::info!(
            "rebuilding the cache database {}: schema {version:?}, expected {}",
            path.display(),
            CacheDb::VERSION
        );
        drop(db);
        CacheDb::create(path)
    }

    /// Creates an empty database at `path`, deleting the file there; the answer to `Damaged`.
    pub fn create(path: &Path) -> Result<CacheDb, StoreError> {
        // The journal of an interrupted write belongs to the old file.
        let mut journal = path.as_os_str().to_owned();
        journal.push("-journal");
        for file in [path, Path::new(&journal)] {
            match fs::remove_file(file) {
                Err(error) if error.kind() != ErrorKind::NotFound => return Err(error.into()),
                _ => {}
            }
        }
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        CacheDb::configure(Connection::open(path)?)?.with_schema()
    }

    /// A database in memory, for tests.
    pub fn open_in_memory() -> Result<CacheDb, StoreError> {
        CacheDb::configure(Connection::open_in_memory()?)?.with_schema()
    }

    fn configure(connection: Connection) -> Result<CacheDb, StoreError> {
        // A rollback journal and full syncs: the file may be on a FAT stick that is pulled out.
        connection.execute_batch(
            "PRAGMA journal_mode = DELETE; PRAGMA synchronous = FULL; PRAGMA foreign_keys = ON;",
        )?;
        connection.set_prepared_statement_cache_capacity(64);
        Ok(CacheDb { connection })
    }

    fn with_schema(mut self) -> Result<CacheDb, StoreError> {
        self.batch(|transaction| {
            transaction.execute_batch(include_str!("schema.sql"))?;
            transaction.execute(
                "INSERT INTO meta (key, value) VALUES ('schema_version', ?1)",
                [CacheDb::VERSION.to_string()],
            )?;
            Ok(())
        })?;
        Ok(self)
    }

    /// Runs `write` in one transaction; nothing of it is stored when it fails.
    fn batch(
        &mut self,
        write: impl FnOnce(&Transaction) -> Result<(), StoreError>,
    ) -> Result<(), StoreError> {
        let transaction = self.connection.transaction()?;
        write(&transaction)?;
        Ok(transaction.commit()?)
    }

    /// The records a query finds; `condition` follows the record's `SELECT`.
    fn select<T: Stored>(
        &self,
        condition: &str,
        params: impl Params,
    ) -> Result<Vec<T>, StoreError> {
        let mut statement = self
            .connection
            .prepare_cached(&format!("{} {condition}", T::SELECT))?;
        let mut rows = statement.query(params)?;
        let mut records = Vec::new();
        while let Some(row) = rows.next()? {
            // A value that does not convert was not written by this schema.
            records.push(T::read(row).map_err(|error| StoreError::Damaged(error.to_string()))?);
        }
        Ok(records)
    }

    /// The highest id a table with `AUTOINCREMENT` ever had, also of deleted rows; 0 when none.
    fn last_id(&self, table: &str) -> Result<u32, StoreError> {
        Ok(self
            .connection
            .query_row(
                "SELECT seq FROM sqlite_sequence WHERE name = ?1",
                [table],
                |row| row.get(0),
            )
            .optional()?
            .unwrap_or(0))
    }
}

/// A record read from the columns of its `SELECT`, in that order.
trait Stored: Sized {
    const SELECT: &'static str;

    fn read(row: &rusqlite::Row) -> rusqlite::Result<Self>;
}

/// A value stored as JSON text.
struct Json<T>(T);

impl<T: Serialize> ToSql for Json<T> {
    fn to_sql(&self, assign: Assign) -> rusqlite::Result<()> {
        let text = serde_json::to_string(&self.0)
            .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
        assign.assign_transient_text(text)
    }
}

impl<T: DeserializeOwned> FromSql for Json<T> {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        serde_json::from_str(value.as_str()?)
            .map(Json)
            .map_err(FromSqlError::other)
    }
}

/// The JSON column `index` of a row.
fn json<T: DeserializeOwned>(row: &rusqlite::Row, index: usize) -> rusqlite::Result<T> {
    row.get::<_, Json<T>>(index).map(|json| json.0)
}

#[cfg(test)]
mod tests {
    use arl_model::GameId;
    use rusqlite::Connection;

    use super::sample::{Folder, game, source, stick, variant};
    use super::*;

    #[test]
    fn reopened_file_keeps_its_rows() {
        let folder = Folder::new("reopen");
        let path = folder.path().join("data/library.sqlite");
        let mut db = CacheDb::open(&path).unwrap();
        db.set_source(&source(stick(1))).unwrap();
        drop(db);
        let db = CacheDb::open(&path).unwrap();
        assert_eq!(db.sources().unwrap(), [source(stick(1))]);
    }

    #[test]
    fn other_schema_version_is_rebuilt() {
        let folder = Folder::new("version");
        let path = folder.path().join("library.sqlite");
        let mut db = CacheDb::open(&path).unwrap();
        db.set_source(&source(stick(1))).unwrap();
        drop(db);
        let raw = Connection::open(&path).unwrap();
        raw.execute(
            "UPDATE meta SET value = '0' WHERE key = 'schema_version'",
            [],
        )
        .unwrap();
        drop(raw);
        let db = CacheDb::open(&path).unwrap();
        assert!(db.sources().unwrap().is_empty());
        drop(db);
        // A file of some other schema is not ours either.
        fs::remove_file(&path).unwrap();
        let raw = Connection::open(&path).unwrap();
        raw.execute("CREATE TABLE other (x INTEGER)", []).unwrap();
        drop(raw);
        let mut db = CacheDb::open(&path).unwrap();
        db.set_source(&source(stick(2))).unwrap();
        assert_eq!(db.sources().unwrap(), [source(stick(2))]);
    }

    #[test]
    fn file_that_is_no_database_is_damaged() {
        let folder = Folder::new("garbage");
        let path = folder.path().join("library.sqlite");
        fs::write(&path, b"not a database at all, just some text ".repeat(100)).unwrap();
        assert!(matches!(CacheDb::open(&path), Err(StoreError::Damaged(_))));
        // The file is left for the user's decision; `create` replaces it.
        assert!(path.exists());
        let mut db = CacheDb::create(&path).unwrap();
        db.set_source(&source(stick(1))).unwrap();
        drop(db);
        assert_eq!(CacheDb::open(&path).unwrap().sources().unwrap().len(), 1);
    }

    #[test]
    fn file_with_a_damaged_page_is_damaged() {
        let folder = Folder::new("page");
        let path = folder.path().join("library.sqlite");
        let mut db = CacheDb::open(&path).unwrap();
        db.set_source(&source(stick(1))).unwrap();
        let games: Vec<_> = (1..=300)
            .map(|id| game(id, &format!("Game {id}")))
            .collect();
        db.set_games(&games).unwrap();
        let variants: Vec<_> = games
            .iter()
            .map(|game| {
                (
                    game.id,
                    variant(game.id.0, stick(1), &format!("G/{}.lha", game.id.0)),
                )
            })
            .collect();
        db.set_variants(&variants).unwrap();
        drop(db);
        let mut bytes = fs::read(&path).unwrap();
        // The page size is at offset 16 of the header; a page in the middle holds games or
        // variants.
        let page = usize::from(u16::from_be_bytes([bytes[16], bytes[17]]));
        let pages = bytes.len() / page;
        assert!(pages > 20);
        let start = pages / 2 * page;
        bytes[start..start + 64].fill(0xa5);
        fs::write(&path, &bytes).unwrap();
        assert!(matches!(CacheDb::open(&path), Err(StoreError::Damaged(_))));
    }

    #[test]
    fn a_failed_batch_stores_nothing() {
        let mut db = CacheDb::open_in_memory().unwrap();
        db.set_source(&source(stick(1))).unwrap();
        db.set_games(&[game(1, "Agony")]).unwrap();
        // The second variant names a game that is not stored.
        let result = db.set_variants(&[
            (GameId(1), variant(1, stick(1), "G/Agony.lha")),
            (GameId(2), variant(2, stick(1), "G/Other.lha")),
        ]);
        assert!(result.is_err());
        assert!(db.games_on(&stick(1), None, 10).unwrap().is_empty());
    }
}
