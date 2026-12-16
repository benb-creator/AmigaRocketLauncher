use std::path::Path;
use std::sync::Arc;

use arl_model::{KickstartRom, RomIdentity, SourceId};
use rusqlite::params;

use super::{CacheDb, Json, Stored, json};
use crate::StoreError;

impl Stored for KickstartRom {
    const SELECT: &'static str = "SELECT path, source, kickstart, models, role, crc32, sha1, \
                                  encoded, from_thea1200 FROM rom";

    fn read(row: &rusqlite::Row) -> rusqlite::Result<KickstartRom> {
        Ok(KickstartRom {
            path: Arc::from(Path::new(row.get_ref(0)?.as_str()?)),
            source: json(row, 1)?,
            identity: RomIdentity {
                kickstart: json(row, 2)?,
                models: json(row, 3)?,
                role: json(row, 4)?,
                crc32: row.get(5)?,
                sha1: row.get(6)?,
            },
            encoded: row.get(7)?,
            from_thea1200: row.get(8)?,
        })
    }
}

impl CacheDb {
    /// The ROMs last found on a source, by path.
    pub fn roms(&self, source: &SourceId) -> Result<Vec<KickstartRom>, StoreError> {
        self.select("WHERE source = ?1 ORDER BY path", [Json(source)])
    }

    /// Replaces the ROMs found on a source. Paths are stored as given; a path that is not UTF-8
    /// is stored with replacement characters and not found again.
    pub fn set_roms(&mut self, source: &SourceId, roms: &[KickstartRom]) -> Result<(), StoreError> {
        self.batch(|transaction| {
            transaction.execute("DELETE FROM rom WHERE source = ?1", [Json(source)])?;
            let mut statement = transaction.prepare_cached(
                "INSERT OR REPLACE INTO rom (path, source, kickstart, models, role, crc32, sha1, \
                 encoded, from_thea1200) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            )?;
            for rom in roms {
                statement.execute(params![
                    rom.path.to_string_lossy(),
                    Json(&rom.source),
                    Json(rom.identity.kickstart),
                    Json(&rom.identity.models),
                    Json(rom.identity.role),
                    rom.identity.crc32,
                    rom.identity.sha1,
                    rom.encoded,
                    rom.from_thea1200,
                ])?;
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use std::slice;

    use arl_model::{AmigaModel, Kickstart, KickstartVersion, RomRole};

    use super::super::sample::{rom, stick};
    use super::*;

    #[test]
    fn round_trip() {
        let mut db = CacheDb::open_in_memory().unwrap();
        let cd32 = KickstartRom {
            identity: RomIdentity {
                kickstart: Kickstart {
                    version: KickstartVersion::V3_1,
                    revision: (40, 60),
                },
                models: vec![AmigaModel::Cd32],
                role: RomRole::Extended,
                crc32: 0x87746be2,
                sha1: [3; 20],
            },
            encoded: true,
            from_thea1200: true,
            ..rom(stick(1), "/media/GAMES/THEA1200/Kickstarts/cd32ext.rom")
        };
        let kick13 = rom(stick(1), "/media/GAMES/Kickstarts/kick13.rom");
        db.set_roms(&stick(1), &[kick13.clone(), cd32.clone()])
            .unwrap();
        db.set_roms(&stick(2), &[rom(stick(2), "/media/OTHER/kick13.rom")])
            .unwrap();
        assert_eq!(db.roms(&stick(1)).unwrap(), [kick13.clone(), cd32]);

        // A new search replaces what was found before.
        db.set_roms(&stick(1), slice::from_ref(&kick13)).unwrap();
        assert_eq!(db.roms(&stick(1)).unwrap(), [kick13]);
        db.set_roms(&stick(1), &[]).unwrap();
        assert!(db.roms(&stick(1)).unwrap().is_empty());
        assert_eq!(db.roms(&stick(2)).unwrap().len(), 1);
    }
}
