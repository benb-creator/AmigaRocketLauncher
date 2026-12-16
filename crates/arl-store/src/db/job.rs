use arl_model::Timestamp;
use rusqlite::params;

use super::{CacheDb, Stored};
use crate::StoreError;

/// An ended background job for the Activity panel. Kind, subject and state are `arl-core` types,
/// which this crate cannot name; the job service stores its own text forms of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobRecord {
    pub kind: String,
    pub subject: String,
    pub state: String,
    pub ended: Timestamp,
}

impl Stored for JobRecord {
    const SELECT: &'static str = "SELECT kind, subject, state, ended FROM job_history";

    fn read(row: &rusqlite::Row) -> rusqlite::Result<JobRecord> {
        Ok(JobRecord {
            kind: row.get(0)?,
            subject: row.get(1)?,
            state: row.get(2)?,
            ended: Timestamp(row.get(3)?),
        })
    }
}

impl CacheDb {
    /// The stored jobs, the last ended first.
    pub fn jobs(&self) -> Result<Vec<JobRecord>, StoreError> {
        self.select("ORDER BY id DESC", [])
    }

    /// Adds an ended job; only the last 20 are kept, as many as the history shows.
    pub fn add_job(&mut self, job: &JobRecord) -> Result<(), StoreError> {
        self.batch(|transaction| {
            transaction.execute(
                "INSERT INTO job_history (kind, subject, state, ended) VALUES (?1, ?2, ?3, ?4)",
                params![job.kind, job.subject, job.state, job.ended.0],
            )?;
            transaction.execute(
                "DELETE FROM job_history WHERE id <= \
                 (SELECT id FROM job_history ORDER BY id DESC LIMIT 1 OFFSET 20)",
                [],
            )?;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(number: i64) -> JobRecord {
        JobRecord {
            kind: "scan".into(),
            subject: format!("source:stick:{number}"),
            state: if number % 2 == 0 {
                "done"
            } else {
                "failed:storage full"
            }
            .into(),
            ended: Timestamp(1_700_000_000 + number),
        }
    }

    #[test]
    fn last_twenty_are_kept_newest_first() {
        let mut db = CacheDb::open_in_memory().unwrap();
        db.add_job(&job(1)).unwrap();
        db.add_job(&job(2)).unwrap();
        assert_eq!(db.jobs().unwrap(), [job(2), job(1)]);
        for number in 3..=25 {
            db.add_job(&job(number)).unwrap();
        }
        let jobs = db.jobs().unwrap();
        assert_eq!(jobs.len(), 20);
        assert_eq!(jobs.first(), Some(&job(25)));
        assert_eq!(jobs.last(), Some(&job(6)));
    }
}
