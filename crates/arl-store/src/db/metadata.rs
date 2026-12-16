//! Metadata records per game key and provider, the details of games, the pictures and texts found
//! with copies, the user's match choices, and the clues, hashes and settings of variants.

use arl_model::{
    ControlLine, CoverKind, Credit, Document, DocumentKind, FileRef, GameId, GameKey, Image,
    KnownId, Link, Media, MetadataRecord, Rating, Review, SettingKey, SettingOrigin, SettingValue,
    Sourced, Text, VariantId, Video, Year,
};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};

use super::{CacheDb, Json, json};
use crate::StoreError;

/// The full form of a game beyond its properties, as the details page shows it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StoredDetails {
    pub description: Option<Sourced<Text>>,
    pub control_text: Option<String>,
    pub controls: Vec<ControlLine>,
    pub images: Vec<Image>,
    pub videos: Vec<Video>,
    pub documents: Vec<Document>,
    pub reviews: Vec<Review>,
    pub ratings: Vec<Rating>,
    pub links: Vec<Link>,
    pub credits: Vec<Credit>,
    /// The games of the reference index the game may be, while its match is unsure.
    pub candidates: Vec<StoredCandidate>,
}

/// A game of the reference index offered as a match.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredCandidate {
    pub known: KnownId,
    pub title: String,
    pub year: Option<Year>,
    pub publisher: Option<String>,
}

/// The pictures and texts a scan found with a copy (`ScannedGame`), the cover candidate first.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FoundMedia {
    pub images: Vec<(CoverKind, FileRef)>,
    pub texts: Vec<(DocumentKind, FileRef)>,
}

/// The user's answer to the match of a game; never overwritten by matching.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MatchChoice {
    Game(KnownId),
    NoneOfThese,
}

/// The stored media of a variant, with the hashes known so far, and the ids found in its files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clues {
    pub media: Media,
    pub embedded_ids: Vec<KnownId>,
}

/// The layers of a variant's emulator settings.
pub type SettingLayers = Vec<(SettingOrigin, Vec<(SettingKey, SettingValue)>)>;

impl CacheDb {
    /// The records of the providers about the games of this key.
    pub fn records(&self, key: &GameKey) -> Result<Vec<MetadataRecord>, StoreError> {
        let mut statement = self.connection.prepare_cached(
            "SELECT record FROM metadata_record WHERE game_key = ?1 ORDER BY provider",
        )?;
        let records = statement
            .query_map([key.to_string()], |row| json(row, 0))?
            .collect::<Result<Vec<MetadataRecord>, _>>();
        records.map_err(|error| StoreError::Damaged(error.to_string()))
    }

    /// Replaces the records of the key: providers not given lose theirs.
    pub fn set_records(
        &mut self,
        key: &GameKey,
        records: &[MetadataRecord],
    ) -> Result<(), StoreError> {
        let key = key.to_string();
        self.batch(|transaction| {
            transaction.execute("DELETE FROM metadata_record WHERE game_key = ?1", [&key])?;
            let mut statement = transaction.prepare_cached(
                "INSERT OR REPLACE INTO metadata_record (game_key, provider, fetched, record) \
                 VALUES (?1, ?2, ?3, ?4)",
            )?;
            for record in records {
                statement.execute(params![
                    key,
                    &*record.provider.0,
                    record.fetched.0,
                    Json(record)
                ])?;
            }
            Ok(())
        })
    }

    /// Adds or replaces the record of one provider; the others stay.
    pub fn set_record(&mut self, key: &GameKey, record: &MetadataRecord) -> Result<(), StoreError> {
        self.connection.execute(
            "INSERT OR REPLACE INTO metadata_record (game_key, provider, fetched, record) \
             VALUES (?1, ?2, ?3, ?4)",
            params![
                key.to_string(),
                &*record.provider.0,
                record.fetched.0,
                Json(record)
            ],
        )?;
        Ok(())
    }

    pub fn details(&self, game: GameId) -> Result<Option<StoredDetails>, StoreError> {
        self.connection
            .query_row(
                "SELECT details FROM details WHERE game = ?1",
                [game.0],
                |row| json(row, 0),
            )
            .optional()
            .map_err(|error| match error {
                rusqlite::Error::FromSqlConversionFailure(..) => {
                    StoreError::Damaged(error.to_string())
                }
                error => error.into(),
            })
    }

    /// Stores the details of a stored game.
    pub fn set_details(&mut self, game: GameId, details: &StoredDetails) -> Result<(), StoreError> {
        self.connection.execute(
            "INSERT INTO details (game, details) VALUES (?1, ?2) \
             ON CONFLICT (game) DO UPDATE SET details = excluded.details",
            params![game.0, Json(details)],
        )?;
        Ok(())
    }

    /// The pictures and texts found with a variant; none when the scan found none.
    pub fn found_media(&self, variant: VariantId) -> Result<FoundMedia, StoreError> {
        let found = self
            .connection
            .query_row(
                "SELECT media FROM found_media WHERE variant = ?1",
                [variant.0],
                |row| json(row, 0),
            )
            .optional()?;
        Ok(found.unwrap_or_default())
    }

    /// Stores what a scan found with stored variants; a variant without pictures and texts loses
    /// its row.
    pub fn set_found_media(&mut self, media: &[(VariantId, FoundMedia)]) -> Result<(), StoreError> {
        self.batch(|transaction| {
            let mut set = transaction.prepare_cached(
                "INSERT INTO found_media (variant, media) VALUES (?1, ?2) \
                 ON CONFLICT (variant) DO UPDATE SET media = excluded.media",
            )?;
            let mut remove =
                transaction.prepare_cached("DELETE FROM found_media WHERE variant = ?1")?;
            for (variant, found) in media {
                if found.images.is_empty() && found.texts.is_empty() {
                    remove.execute([variant.0])?;
                } else {
                    set.execute(params![variant.0, Json(found)])?;
                }
            }
            Ok(())
        })
    }

    /// The stored media and embedded ids of a variant.
    pub fn clues(&self, variant: VariantId) -> Result<Option<Clues>, StoreError> {
        self.connection
            .query_row(
                "SELECT media, clues FROM variant WHERE id = ?1",
                [variant.0],
                |row| {
                    Ok(Clues {
                        media: json(row, 0)?,
                        embedded_ids: json(row, 1)?,
                    })
                },
            )
            .optional()
            .map_err(|error| match error {
                rusqlite::Error::FromSqlConversionFailure(..) => {
                    StoreError::Damaged(error.to_string())
                }
                error => error.into(),
            })
    }

    /// Stores the media of variants whose files were hashed; their hashes are known from now on.
    pub fn set_variant_hashes(
        &mut self,
        variants: &[(VariantId, Media)],
    ) -> Result<(), StoreError> {
        self.batch(|transaction| {
            let mut statement = transaction
                .prepare_cached("UPDATE variant SET media = ?2, hashes_known = 1 WHERE id = ?1")?;
            for (id, media) in variants {
                statement.execute(params![id.0, Json(media)])?;
            }
            Ok(())
        })
    }

    pub fn set_variant_settings(
        &mut self,
        variants: &[(VariantId, SettingLayers)],
    ) -> Result<(), StoreError> {
        self.batch(|transaction| {
            let mut statement =
                transaction.prepare_cached("UPDATE variant SET settings = ?2 WHERE id = ?1")?;
            for (id, layers) in variants {
                statement.execute(params![id.0, Json(layers)])?;
            }
            Ok(())
        })
    }

    /// Moves variants to other stored games, as `Library::set_key` moves them.
    pub fn move_variants(&mut self, moves: &[(VariantId, GameId)]) -> Result<(), StoreError> {
        self.batch(|transaction| {
            let mut statement =
                transaction.prepare_cached("UPDATE variant SET game = ?2 WHERE id = ?1")?;
            for (variant, game) in moves {
                statement.execute(params![variant.0, game.0])?;
            }
            Ok(())
        })
    }

    pub fn match_choice(&self, game: GameId) -> Result<Option<MatchChoice>, StoreError> {
        Ok(self
            .connection
            .query_row(
                "SELECT choice FROM match_choice WHERE game = ?1",
                [game.0],
                |row| json(row, 0),
            )
            .optional()?)
    }

    /// Stores the user's choice for a stored game; none removes it.
    pub fn set_match_choice(
        &mut self,
        game: GameId,
        choice: Option<&MatchChoice>,
    ) -> Result<(), StoreError> {
        match choice {
            Some(choice) => self.connection.execute(
                "INSERT INTO match_choice (game, choice) VALUES (?1, ?2) \
                 ON CONFLICT (game) DO UPDATE SET choice = excluded.choice",
                params![game.0, Json(choice)],
            )?,
            None => self
                .connection
                .execute("DELETE FROM match_choice WHERE game = ?1", [game.0])?,
        };
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use arl_model::{Chipset, ImageKind, Kind, ProviderId, RelPath, Timestamp, TitleKey, Year};

    use super::super::sample::{game, source, stick, variant};
    use super::*;

    fn record(provider: &str, title: &str) -> MetadataRecord {
        let mut record = MetadataRecord::new(ProviderId(provider.into()), Timestamp(1_765_000_000));
        record.title = Some(title.into());
        record
    }

    fn stored() -> CacheDb {
        let mut db = CacheDb::open_in_memory().unwrap();
        db.set_source(&source(stick(1))).unwrap();
        db.set_games(&[game(1, "Agony"), game(2, "Zool")]).unwrap();
        db.set_variants(&[
            (GameId(1), variant(1, stick(1), "G/Agony.lha")),
            (GameId(2), variant(2, stick(1), "G/Zool.lha")),
        ])
        .unwrap();
        db
    }

    #[test]
    fn records_are_kept_per_key_and_provider() {
        let mut db = stored();
        let key = GameKey::Known(KnownId("hol:15".into()));
        let other = GameKey::Title {
            key: TitleKey::of("Zool"),
            year: Some(Year(1992)),
            kind: Kind::Game,
        };
        db.set_records(
            &key,
            &[record("amigavision", "Agony"), record("wikidata", "Agony")],
        )
        .unwrap();
        db.set_records(&other, &[record("local", "Zool")]).unwrap();
        db.set_record(&key, &record("user", "Agony!")).unwrap();
        let providers = |db: &CacheDb| -> Vec<String> {
            let records = db.records(&key).unwrap();
            records
                .iter()
                .map(|record| record.provider.0.to_string())
                .collect()
        };
        assert_eq!(providers(&db), ["amigavision", "user", "wikidata"]);
        // A new set replaces all records of the key, and only of that key.
        db.set_records(&key, &[record("catalog", "Agony")]).unwrap();
        assert_eq!(providers(&db), ["catalog"]);
        assert_eq!(db.records(&other).unwrap(), [record("local", "Zool")]);
    }

    #[test]
    fn details_and_choices_round_trip_and_go_with_their_game() {
        let mut db = stored();
        let details = StoredDetails {
            description: Some(Sourced {
                value: Text {
                    language: None,
                    text: "Owls.".into(),
                    licence: None,
                    address: None,
                },
                provider: ProviderId("catalog".into()),
                fetched: Timestamp(1_765_000_000),
            }),
            images: vec![Image {
                path: Arc::from(Path::new("/media/GAMES/G/media/Agony/screenshot.png")),
                width: 320,
                height: 256,
                kind: ImageKind::InGame,
            }],
            candidates: vec![StoredCandidate {
                known: KnownId("hol:15".into()),
                title: "Agony".into(),
                year: Some(Year(1992)),
                publisher: None,
            }],
            ..StoredDetails::default()
        };
        assert_eq!(db.details(GameId(1)).unwrap(), None);
        db.set_details(GameId(1), &details).unwrap();
        assert_eq!(db.details(GameId(1)).unwrap(), Some(details));

        let choice = MatchChoice::Game(KnownId("hol:15".into()));
        db.set_match_choice(GameId(1), Some(&choice)).unwrap();
        db.set_match_choice(GameId(2), Some(&MatchChoice::NoneOfThese))
            .unwrap();
        assert_eq!(db.match_choice(GameId(1)).unwrap(), Some(choice));
        db.set_match_choice(GameId(2), None).unwrap();
        assert_eq!(db.match_choice(GameId(2)).unwrap(), None);

        db.remove_games(&[GameId(1)]).unwrap();
        assert_eq!(db.details(GameId(1)).unwrap(), None);
        assert_eq!(db.match_choice(GameId(1)).unwrap(), None);
    }

    #[test]
    fn found_media_hashes_and_settings_of_variants() {
        let mut db = stored();
        let cover = FileRef {
            source: stick(1),
            path: RelPath::new("G/media/Agony/cover.png"),
            inner: Vec::new(),
            size: 40_000,
            mtime: Timestamp(1_700_000_000),
        };
        let found = FoundMedia {
            images: vec![(CoverKind::BoxFront, cover)],
            texts: Vec::new(),
        };
        db.set_found_media(&[(VariantId(1), found.clone())])
            .unwrap();
        assert_eq!(db.found_media(VariantId(1)).unwrap(), found);
        assert_eq!(db.found_media(VariantId(2)).unwrap(), FoundMedia::default());

        let mut media = variant(1, stick(1), "G/Agony.lha").media;
        if let Media::Whdload(package) = &mut media {
            package.hashes.sha1 = Some([7; 20]);
        }
        db.set_variant_hashes(&[(VariantId(1), media.clone())])
            .unwrap();
        let clues = db.clues(VariantId(1)).unwrap().unwrap();
        assert_eq!(clues.media, media);
        assert_eq!(clues.embedded_ids, variant(1, stick(1), "").embedded_ids);
        let (_, variants) = db.games_on(&stick(1), None, 10).unwrap().remove(0);
        assert!(variants[0].hashes_known);

        let layers: SettingLayers = vec![(
            SettingOrigin::GameDatabase(ProviderId("amigavision".into())),
            vec![(SettingKey::Chipset, SettingValue::Chipset(Chipset::Aga))],
        )];
        db.set_variant_settings(&[(VariantId(2), layers.clone())])
            .unwrap();
        db.move_variants(&[(VariantId(2), GameId(1))]).unwrap();
        let (_, variants) = db.games_on(&stick(1), None, 10).unwrap().remove(0);
        assert_eq!(variants.len(), 2);
        assert_eq!(variants[1].settings, layers);

        db.remove_variants(&[VariantId(1)]).unwrap();
        assert_eq!(db.found_media(VariantId(1)).unwrap(), FoundMedia::default());
        assert_eq!(db.clues(VariantId(1)).unwrap(), None);
    }
}
