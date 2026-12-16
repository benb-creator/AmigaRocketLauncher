use std::collections::HashMap;

use arl_model::{Fingerprint, Hashes, RelPath, SourceId, Timestamp};
use rusqlite::params;

use super::{CacheDb, Json, Stored};
use crate::StoreError;

/// The files of a source as the last scan saw them; looked up by path without case.
#[derive(Clone, Debug, Default)]
pub struct Fingerprints {
    files: HashMap<RelPath, (Fingerprint, Hashes)>,
}

/// What a file found by a scan is, compared with the stored one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileCheck {
    /// Same size, same time within FAT's 2 seconds.
    Unchanged,
    /// Same size, time moved by a time-zone offset: FAT keeps local time, so a stick written on a
    /// PC in another zone shows such shifts. A cheap hash compared with these decides.
    Shifted(Hashes),
    Changed,
    New,
}

impl Fingerprints {
    pub fn check(&self, file: &Fingerprint) -> FileCheck {
        let Some((stored, hashes)) = self.files.get(&file.path) else {
            return FileCheck::New;
        };
        let shift = file.mtime.0.abs_diff(stored.mtime.0);
        // FAT keeps times in steps of 2 seconds. Zone offsets are whole hours, some with a half
        // or three quarters: a zone shift is within 2 seconds of a multiple of 15 minutes, at
        // most 14 hours.
        if file.size != stored.size {
            FileCheck::Changed
        } else if shift <= 2 {
            FileCheck::Unchanged
        } else if shift <= 14 * 3600 + 2 && (shift + 2) % 900 <= 4 {
            FileCheck::Shifted(*hashes)
        } else {
            FileCheck::Changed
        }
    }

    /// The stored paths; those a scan did not find are gone.
    pub fn paths(&self) -> impl Iterator<Item = &RelPath> {
        self.files.keys()
    }
}

impl Stored for (Fingerprint, Hashes) {
    const SELECT: &'static str = "SELECT path, size, mtime, sha1, crc32, md5 FROM file";

    fn read(row: &rusqlite::Row) -> rusqlite::Result<(Fingerprint, Hashes)> {
        let file = Fingerprint {
            path: RelPath::new(row.get_ref(0)?.as_str()?),
            size: row.get::<_, i64>(1)? as u64,
            mtime: Timestamp(row.get(2)?),
        };
        let hashes = Hashes {
            sha1: row.get(3)?,
            crc32: row.get(4)?,
            md5: row.get(5)?,
        };
        Ok((file, hashes))
    }
}

impl CacheDb {
    pub fn fingerprints(&self, source: &SourceId) -> Result<Fingerprints, StoreError> {
        let rows: Vec<(Fingerprint, Hashes)> = self.select("WHERE source = ?1", [Json(source)])?;
        Ok(Fingerprints {
            files: rows
                .into_iter()
                .map(|(file, hashes)| (file.path.clone(), (file, hashes)))
                .collect(),
        })
    }

    /// Adds the files or replaces their fingerprints; the hashes of a file whose size or time
    /// differs are dropped, as they describe the old content.
    pub fn set_fingerprints(
        &mut self,
        source: &SourceId,
        files: &[Fingerprint],
    ) -> Result<(), StoreError> {
        let source = Json(source);
        self.batch(|transaction| {
            let mut statement = transaction.prepare_cached(
                "INSERT INTO file (source, path_folded, path, size, mtime) \
                 VALUES (?1, ?2, ?3, ?4, ?5) \
                 ON CONFLICT (source, path_folded) DO UPDATE SET path = excluded.path, \
                 size = excluded.size, mtime = excluded.mtime, \
                 sha1 = iif(size = excluded.size AND mtime = excluded.mtime, sha1, NULL), \
                 crc32 = iif(size = excluded.size AND mtime = excluded.mtime, crc32, NULL), \
                 md5 = iif(size = excluded.size AND mtime = excluded.mtime, md5, NULL)",
            )?;
            for file in files {
                statement.execute(params![
                    source,
                    file.path.folded(),
                    file.path.as_str(),
                    file.size as i64,
                    file.mtime.0,
                ])?;
            }
            Ok(())
        })
    }

    /// Stores computed hashes of files; a hash not given keeps the stored one.
    pub fn set_hashes(
        &mut self,
        source: &SourceId,
        files: &[(RelPath, Hashes)],
    ) -> Result<(), StoreError> {
        let source = Json(source);
        self.batch(|transaction| {
            let mut statement = transaction.prepare_cached(
                "UPDATE file SET sha1 = coalesce(?3, sha1), crc32 = coalesce(?4, crc32), \
                 md5 = coalesce(?5, md5) WHERE source = ?1 AND path_folded = ?2",
            )?;
            for (path, hashes) in files {
                statement.execute(params![
                    source,
                    path.folded(),
                    hashes.sha1,
                    hashes.crc32,
                    hashes.md5,
                ])?;
            }
            Ok(())
        })
    }

    pub fn remove_files(&mut self, source: &SourceId, paths: &[RelPath]) -> Result<(), StoreError> {
        let source = Json(source);
        self.batch(|transaction| {
            let mut statement = transaction
                .prepare_cached("DELETE FROM file WHERE source = ?1 AND path_folded = ?2")?;
            for path in paths {
                statement.execute(params![source, path.folded()])?;
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use std::slice;

    use super::super::sample::{source, stick};
    use super::*;

    fn file(path: &str, size: u64, mtime: i64) -> Fingerprint {
        Fingerprint {
            path: RelPath::new(path),
            size,
            mtime: Timestamp(mtime),
        }
    }

    const TIME: i64 = 1_700_000_000;

    #[test]
    fn lookup_with_fat_tolerances() {
        let mut db = CacheDb::open_in_memory().unwrap();
        db.set_source(&source(stick(1))).unwrap();
        db.set_fingerprints(&stick(1), &[file("Games/Agony/Agony.lha", 524_288, TIME)])
            .unwrap();
        let hashes = Hashes {
            sha1: Some([1; 20]),
            crc32: Some(0xdead_beef),
            md5: None,
        };
        db.set_hashes(
            &stick(1),
            &[(RelPath::new("Games/Agony/Agony.lha"), hashes)],
        )
        .unwrap();
        let files = db.fingerprints(&stick(1)).unwrap();
        let agony =
            |size: u64, mtime: i64| files.check(&file("Games/Agony/Agony.lha", size, mtime));

        assert_eq!(agony(524_288, TIME), FileCheck::Unchanged);
        // Paths are compared without case, as FAT and exFAT do.
        let shouted = file("GAMES/agony/AGONY.LHA", 524_288, TIME);
        assert_eq!(files.check(&shouted), FileCheck::Unchanged);
        // FAT keeps times in steps of 2 seconds.
        for mtime in [TIME - 2, TIME - 1, TIME + 1, TIME + 2] {
            assert_eq!(agony(524_288, mtime), FileCheck::Unchanged);
        }
        // Time-zone shifts: whole hours, also with the 2 seconds, and 30 and 45 minutes.
        for shift in [3600, -3600, 7201, -18_002, 14 * 3600, 1800, 5 * 3600 + 2700] {
            assert_eq!(
                agony(524_288, TIME + shift),
                FileCheck::Shifted(hashes),
                "{shift}"
            );
        }
        for shift in [3, -3, 600, 3605, 14 * 3600 + 900, 2 * 24 * 3600] {
            assert_eq!(agony(524_288, TIME + shift), FileCheck::Changed, "{shift}");
        }
        assert_eq!(agony(524_289, TIME), FileCheck::Changed);
        assert_eq!(agony(524_289, TIME + 3600), FileCheck::Changed);
        let other = file("Games/Agony/Agony2.lha", 524_288, TIME);
        assert_eq!(files.check(&other), FileCheck::New);
        // Another source's files are not this source's.
        let elsewhere = db.fingerprints(&stick(2)).unwrap();
        assert_eq!(
            elsewhere.check(&file("Games/Agony/Agony.lha", 524_288, TIME)),
            FileCheck::New
        );
    }

    #[test]
    fn hashes_follow_the_content() {
        let mut db = CacheDb::open_in_memory().unwrap();
        db.set_source(&source(stick(1))).unwrap();
        let path = RelPath::new("Disks/Lemmings.adf");
        db.set_fingerprints(&stick(1), &[file("Disks/Lemmings.adf", 901_120, TIME)])
            .unwrap();
        let crc = Hashes {
            crc32: Some(7),
            ..Hashes::default()
        };
        let sha1 = Hashes {
            sha1: Some([2; 20]),
            ..Hashes::default()
        };
        db.set_hashes(&stick(1), &[(path.clone(), crc)]).unwrap();
        db.set_hashes(&stick(1), &[(path.clone(), sha1)]).unwrap();
        let both = Hashes {
            sha1: Some([2; 20]),
            crc32: Some(7),
            md5: None,
        };
        let shifted = file("Disks/Lemmings.adf", 901_120, TIME + 3600);
        let files = db.fingerprints(&stick(1)).unwrap();
        assert_eq!(files.check(&shifted), FileCheck::Shifted(both));

        // A rescan that finds the same fingerprint keeps the hashes; another one drops them.
        db.set_fingerprints(&stick(1), &[file("disks/LEMMINGS.adf", 901_120, TIME)])
            .unwrap();
        let files = db.fingerprints(&stick(1)).unwrap();
        assert_eq!(files.check(&shifted), FileCheck::Shifted(both));
        assert_eq!(
            files.paths().map(RelPath::as_str).collect::<Vec<_>>(),
            ["disks/LEMMINGS.adf"]
        );
        db.set_fingerprints(&stick(1), slice::from_ref(&shifted))
            .unwrap();
        let files = db.fingerprints(&stick(1)).unwrap();
        assert_eq!(files.check(&shifted), FileCheck::Unchanged);
        assert_eq!(
            files.check(&file("Disks/Lemmings.adf", 901_120, TIME)),
            FileCheck::Shifted(Hashes::default())
        );
    }

    #[test]
    fn removed_files_are_new_again() {
        let mut db = CacheDb::open_in_memory().unwrap();
        db.set_source(&source(stick(1))).unwrap();
        let files: Vec<_> = (0..100)
            .map(|i| file(&format!("Games/Game {i}.lha"), 1000 + i, TIME + i as i64))
            .collect();
        db.set_fingerprints(&stick(1), &files).unwrap();
        db.remove_files(&stick(1), &[RelPath::new("GAMES/game 7.lha")])
            .unwrap();
        let stored = db.fingerprints(&stick(1)).unwrap();
        assert_eq!(stored.paths().count(), 99);
        assert_eq!(stored.check(&files[7]), FileCheck::New);
        assert_eq!(stored.check(&files[8]), FileCheck::Unchanged);
    }
}
