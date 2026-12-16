//! Online entries and the states of the online lists.

use arl_model::{CatalogEntry, OnlineKey, VariantId};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use serde::de::DeserializeOwned;

use super::{CacheDb, Json, Stored, json};
use crate::StoreError;

/// An entry of an online list and the variant it is in the library.
#[derive(Clone, Debug, PartialEq)]
pub struct OnlineEntry {
    pub variant: VariantId,
    pub entry: CatalogEntry,
}

impl Stored for OnlineEntry {
    const SELECT: &'static str =
        "SELECT online_entry.variant, online_entry.record FROM online_entry";

    fn read(row: &rusqlite::Row) -> rusqlite::Result<OnlineEntry> {
        Ok(OnlineEntry {
            variant: VariantId(row.get(0)?),
            entry: json(row, 1)?,
        })
    }
}

impl CacheDb {
    /// The entries of an online source whose variants are stored; an entry whose variant is
    /// missing (a write cut short) counts as not stored.
    pub fn online_entries(&self, source: &OnlineKey) -> Result<Vec<OnlineEntry>, StoreError> {
        self.select(
            "JOIN variant ON variant.id = online_entry.variant \
             WHERE online_entry.source = ?1 ORDER BY online_entry.entry",
            [&*source.0],
        )
    }

    /// The entry an online variant was made from.
    pub fn online_entry(&self, variant: VariantId) -> Result<Option<CatalogEntry>, StoreError> {
        let mut found: Vec<OnlineEntry> = self.select("WHERE variant = ?1", [variant.0])?;
        Ok(found.pop().map(|stored| stored.entry))
    }

    /// Adds the entries or replaces those with the same source and id.
    pub fn set_online_entries(&mut self, entries: &[OnlineEntry]) -> Result<(), StoreError> {
        self.batch(|transaction| {
            let mut statement = transaction.prepare_cached(
                "INSERT INTO online_entry (source, entry, variant, record) VALUES (?1, ?2, ?3, ?4) \
                 ON CONFLICT (source, entry) DO UPDATE SET variant = excluded.variant, \
                 record = excluded.record",
            )?;
            for stored in entries {
                let entry = &stored.entry;
                statement.execute(params![
                    &*entry.source.0,
                    entry.entry,
                    stored.variant.0,
                    Json(entry)
                ])?;
            }
            Ok(())
        })
    }

    /// Removes entries of a source with their variants; the games stay.
    pub fn remove_online_entries(
        &mut self,
        source: &OnlineKey,
        entries: &[String],
    ) -> Result<(), StoreError> {
        self.batch(|transaction| {
            let mut variant = transaction.prepare_cached(
                "DELETE FROM variant WHERE id IN \
                 (SELECT variant FROM online_entry WHERE source = ?1 AND entry = ?2)",
            )?;
            let mut entry = transaction
                .prepare_cached("DELETE FROM online_entry WHERE source = ?1 AND entry = ?2")?;
            for id in entries {
                variant.execute(params![&*source.0, id])?;
                entry.execute(params![&*source.0, id])?;
            }
            Ok(())
        })
    }

    /// Where the last fetch of a source's list ended: the `ListState` of `arl-online`, which this
    /// crate cannot name.
    pub fn online_list<T: DeserializeOwned>(
        &self,
        source: &OnlineKey,
    ) -> Result<Option<T>, StoreError> {
        self.connection
            .query_row(
                "SELECT state FROM online_list WHERE source = ?1",
                [&*source.0],
                |row| json(row, 0),
            )
            .optional()
            .map_err(|error| match error {
                // Not written by this schema.
                rusqlite::Error::FromSqlConversionFailure(..) => {
                    StoreError::Damaged(error.to_string())
                }
                error => error.into(),
            })
    }

    pub fn set_online_list<T: Serialize>(
        &mut self,
        source: &OnlineKey,
        state: &T,
    ) -> Result<(), StoreError> {
        self.connection.execute(
            "INSERT INTO online_list (source, state) VALUES (?1, ?2) \
             ON CONFLICT (source) DO UPDATE SET state = excluded.state",
            params![&*source.0, Json(state)],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use arl_model::{GameId, Kind, MetadataRecord, ProviderId, RemoteFile, SourceId, Timestamp};
    use serde::Deserialize;

    use super::super::sample::{game, variant};
    use super::*;

    fn aminet() -> OnlineKey {
        OnlineKey("aminet".into())
    }

    fn entry(id: &str, title: &str) -> CatalogEntry {
        let mut record = MetadataRecord::new(ProviderId("aminet".into()), Timestamp(1_700_000_000));
        record.title = Some(title.into());
        CatalogEntry {
            source: aminet(),
            entry: id.into(),
            kind: Kind::Game,
            record,
            files: vec![RemoteFile {
                address: format!("https://aminet.net/{id}"),
                name: id.rsplit('/').next().unwrap().into(),
                size: Some(493_568),
                md5: None,
                format: None,
            }],
            machine: None,
            licence: "Freely distributable".into(),
            updated: Some(Timestamp(1_699_000_000)),
        }
    }

    /// A database with one game and the variants 1 and 2 of Aminet.
    fn database() -> CacheDb {
        let mut db = CacheDb::open_in_memory().unwrap();
        db.set_games(&[game(1, "Fatal Mission 2")]).unwrap();
        let online = SourceId::Online(aminet());
        db.set_variants(&[
            (
                GameId(1),
                variant(1, online.clone(), "game/shoot/FatalM2.lha"),
            ),
            (GameId(1), variant(2, online, "game/think/Tetris.lha")),
        ])
        .unwrap();
        db
    }

    #[test]
    fn entries_round_trip() {
        let mut db = database();
        let fatal = OnlineEntry {
            variant: VariantId(1),
            entry: entry("game/shoot/FatalM2.lha", "Fatal Mission 2"),
        };
        let tetris = OnlineEntry {
            variant: VariantId(2),
            entry: entry("game/think/Tetris.lha", "Tetris"),
        };
        // Its variant was never stored.
        let lost = OnlineEntry {
            variant: VariantId(3),
            entry: entry("game/race/Lost.lha", "Lost"),
        };
        db.set_online_entries(&[tetris.clone(), fatal.clone(), lost])
            .unwrap();
        assert_eq!(
            db.online_entries(&aminet()).unwrap(),
            [fatal.clone(), tetris.clone()]
        );
        assert!(
            db.online_entries(&OnlineKey("amigaland".into()))
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            db.online_entry(VariantId(2)).unwrap().as_ref(),
            Some(&tetris.entry)
        );
        assert_eq!(db.online_entry(VariantId(9)).unwrap(), None);

        let mut renamed = tetris.clone();
        renamed.entry.record.title = Some("Tetris Deluxe".into());
        db.set_online_entries(&[renamed.clone()]).unwrap();
        assert_eq!(db.online_entries(&aminet()).unwrap(), [fatal, renamed]);
    }

    #[test]
    fn removed_entries_take_their_variants_along() {
        let mut db = database();
        let entries = [
            OnlineEntry {
                variant: VariantId(1),
                entry: entry("game/shoot/FatalM2.lha", "Fatal Mission 2"),
            },
            OnlineEntry {
                variant: VariantId(2),
                entry: entry("game/think/Tetris.lha", "Tetris"),
            },
        ];
        db.set_online_entries(&entries).unwrap();
        db.remove_online_entries(&aminet(), &["game/think/Tetris.lha".into()])
            .unwrap();
        assert_eq!(db.online_entries(&aminet()).unwrap(), entries[..1]);
        let online = SourceId::Online(aminet());
        let (stored, variants) = db.games_on(&online, None, 10).unwrap().remove(0);
        assert_eq!(stored.id, GameId(1));
        assert_eq!(variants.len(), 1);
        assert_eq!(variants[0].id, VariantId(1));
        db.remove_online_entries(&aminet(), &["game/shoot/FatalM2.lha".into()])
            .unwrap();
        assert!(db.games_on(&online, None, 10).unwrap().is_empty());
        assert!(
            db.game_by_key(&stored.key).unwrap().is_some(),
            "the game stays"
        );
    }

    #[test]
    fn list_states_round_trip() {
        #[derive(Debug, PartialEq, Serialize, Deserialize)]
        struct State {
            fetched: i64,
            marker: Option<String>,
        }
        let mut db = CacheDb::open_in_memory().unwrap();
        assert_eq!(db.online_list::<State>(&aminet()).unwrap(), None);
        let first = State {
            fetched: 1_700_000_000,
            marker: Some("\"5f3a\"".into()),
        };
        db.set_online_list(&aminet(), &first).unwrap();
        assert_eq!(db.online_list(&aminet()).unwrap(), Some(first));
        let second = State {
            fetched: 1_700_600_000,
            marker: None,
        };
        db.set_online_list(&aminet(), &second).unwrap();
        assert_eq!(db.online_list(&aminet()).unwrap(), Some(second));
        assert!(matches!(
            db.online_list::<Vec<u8>>(&aminet()),
            Err(StoreError::Damaged(_))
        ));
    }
}
