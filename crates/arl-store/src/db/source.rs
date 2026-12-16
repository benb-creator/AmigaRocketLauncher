use std::sync::Arc;

use arl_model::{SourceId, Timestamp};
use rusqlite::params;

use super::{CacheDb, Json, Stored, json};
use crate::StoreError;

/// What is remembered of a source between runs: this device, a stick, an online source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceRow {
    pub id: SourceId,
    /// The stick's label, the online source's name.
    pub name: Arc<str>,
    /// The file-system serial of a stick.
    pub serial: Option<String>,
    pub last_seen: Timestamp,
    /// Ticked in the source filter.
    pub ticked: bool,
    pub download_target: bool,
    pub last_scan: Option<Timestamp>,
}

impl Stored for SourceRow {
    const SELECT: &'static str = "SELECT id, name, serial, last_seen, ticked, download_target, \
                                  last_scan FROM source";

    fn read(row: &rusqlite::Row) -> rusqlite::Result<SourceRow> {
        Ok(SourceRow {
            id: json(row, 0)?,
            name: row.get(1)?,
            serial: row.get(2)?,
            last_seen: Timestamp(row.get(3)?),
            ticked: row.get(4)?,
            download_target: row.get(5)?,
            last_scan: row.get::<_, Option<i64>>(6)?.map(Timestamp),
        })
    }
}

impl CacheDb {
    pub fn sources(&self) -> Result<Vec<SourceRow>, StoreError> {
        self.select("ORDER BY id", [])
    }

    pub fn source(&self, id: &SourceId) -> Result<Option<SourceRow>, StoreError> {
        Ok(self.select("WHERE id = ?1", [Json(id)])?.pop())
    }

    /// Adds the source or replaces its row.
    pub fn set_source(&mut self, row: &SourceRow) -> Result<(), StoreError> {
        self.connection.execute(
            "INSERT INTO source (id, name, serial, last_seen, ticked, download_target, last_scan) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) \
             ON CONFLICT (id) DO UPDATE SET name = excluded.name, serial = excluded.serial, \
             last_seen = excluded.last_seen, ticked = excluded.ticked, \
             download_target = excluded.download_target, last_scan = excluded.last_scan",
            params![
                Json(&row.id),
                row.name,
                row.serial,
                row.last_seen.0,
                row.ticked,
                row.download_target,
                row.last_scan.map(|time| time.0),
            ],
        )?;
        Ok(())
    }

    /// Forgets a source: its files, variants and ROMs, and the games that have no variant left.
    pub fn remove_source(&mut self, id: &SourceId) -> Result<(), StoreError> {
        self.batch(|transaction| {
            let id = Json(id);
            // Deleting a game deletes its variants.
            transaction.execute(
                "DELETE FROM game WHERE id IN (SELECT game FROM variant WHERE source = ?1) \
                 AND id NOT IN (SELECT game FROM variant WHERE source <> ?1)",
                [&id],
            )?;
            for sql in [
                "DELETE FROM variant WHERE source = ?1",
                "DELETE FROM file WHERE source = ?1",
                "DELETE FROM rom WHERE source = ?1",
                "DELETE FROM source WHERE id = ?1",
            ] {
                transaction.execute(sql, [&id])?;
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use arl_model::{Fingerprint, GameId, OnlineKey, RelPath};

    use super::super::sample::{game, rom, source, stick, variant};
    use super::*;

    #[test]
    fn round_trip() {
        let mut db = CacheDb::open_in_memory().unwrap();
        let online = SourceRow {
            id: SourceId::Online(OnlineKey("aminet".into())),
            name: "Aminet".into(),
            serial: None,
            last_seen: Timestamp(1_700_000_100),
            ticked: false,
            download_target: false,
            last_scan: None,
        };
        let device = SourceRow {
            id: SourceId::Device,
            ..source(stick(9))
        };
        for row in [source(stick(1)), online.clone(), device.clone()] {
            db.set_source(&row).unwrap();
        }
        assert_eq!(db.sources().unwrap().len(), 3);
        assert_eq!(db.source(&online.id).unwrap(), Some(online));
        assert_eq!(db.source(&SourceId::Device).unwrap(), Some(device));
        assert_eq!(db.source(&stick(2)).unwrap(), None);

        let changed = SourceRow {
            name: "GAMES 2".into(),
            serial: None,
            ticked: false,
            download_target: true,
            last_scan: Some(Timestamp(1_700_000_500)),
            ..source(stick(1))
        };
        db.set_source(&changed).unwrap();
        assert_eq!(db.source(&stick(1)).unwrap(), Some(changed));
        assert_eq!(db.sources().unwrap().len(), 3);
    }

    #[test]
    fn removal_keeps_games_with_variants_elsewhere() {
        let mut db = CacheDb::open_in_memory().unwrap();
        for id in [stick(1), stick(2)] {
            db.set_source(&source(id)).unwrap();
        }
        db.set_games(&[game(1, "Agony"), game(2, "Turrican")])
            .unwrap();
        db.set_variants(&[
            (GameId(1), variant(1, stick(1), "Games/Agony.lha")),
            (GameId(2), variant(2, stick(1), "Games/Turrican.lha")),
            (GameId(2), variant(3, stick(2), "WHDLoad/Turrican.lha")),
        ])
        .unwrap();
        let file = Fingerprint {
            path: RelPath::new("Games/Agony.lha"),
            size: 524_288,
            mtime: Timestamp(1_700_000_000),
        };
        db.set_fingerprints(&stick(1), &[file]).unwrap();
        db.set_roms(
            &stick(1),
            &[rom(stick(1), "/media/GAMES/Kickstarts/kick13.rom")],
        )
        .unwrap();

        db.remove_source(&stick(1)).unwrap();
        assert_eq!(db.source(&stick(1)).unwrap(), None);
        assert_eq!(db.source(&stick(2)).unwrap(), Some(source(stick(2))));
        assert!(db.games_on(&stick(1), None, 10).unwrap().is_empty());
        assert!(db.fingerprints(&stick(1)).unwrap().paths().next().is_none());
        assert!(db.roms(&stick(1)).unwrap().is_empty());
        let left = db.games_on(&stick(2), None, 10).unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].0.id, GameId(2));
        assert!(db.game_by_key(&game(1, "Agony").key).unwrap().is_none());
    }
}
