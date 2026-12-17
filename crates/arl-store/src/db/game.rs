use std::collections::BTreeSet;
use std::iter;
use std::path::Path;
use std::sync::Arc;

use arl_model::{
    Cover, GameId, GameKey, GameRow, GenreId, RelPath, SourceId, Timestamp, VariantId, VariantRow,
    Year,
};
use rusqlite::params;

use super::{CacheDb, Json, Stored, json};
use crate::StoreError;

impl Stored for GameRow {
    const SELECT: &'static str = "SELECT id, key_json, title, sort_title, kind, year, genre, \
         genres, publisher, developer, players, models, controls, languages, formats, rating, \
         has_manual, cover_path, cover_kind, cover_version, cover_fetch, favourite, last_played, \
         play_count, added, metadata_state, match_state, chosen FROM game";

    fn read(row: &rusqlite::Row) -> rusqlite::Result<GameRow> {
        Ok(GameRow {
            id: GameId(row.get(0)?),
            key: json(row, 1)?,
            title: row.get(2)?,
            sort_title: row.get(3)?,
            kind: json(row, 4)?,
            year: row.get::<_, Option<u16>>(5)?.map(Year),
            genre: row.get::<_, Option<Arc<str>>>(6)?.map(GenreId),
            genres: json(row, 7)?,
            publisher: row.get(8)?,
            developer: row.get(9)?,
            players: json(row, 10)?,
            models: json(row, 11)?,
            controls: json(row, 12)?,
            languages: json(row, 13)?,
            formats: json(row, 14)?,
            rating: row.get(15)?,
            has_manual: row.get(16)?,
            cover: Cover {
                image: row
                    .get_ref(17)?
                    .as_str_or_null()?
                    .map(|path| Arc::from(Path::new(path))),
                kind: json(row, 18)?,
                version: row.get(19)?,
                fetch: json(row, 20)?,
            },
            favourite: row.get(21)?,
            last_played: row.get::<_, Option<i64>>(22)?.map(Timestamp),
            play_count: row.get(23)?,
            added: Timestamp(row.get(24)?),
            metadata_state: json(row, 25)?,
            match_state: json(row, 26)?,
            chosen: row.get::<_, Option<u32>>(27)?.map(VariantId),
        })
    }
}

/// A variant with the game it belongs to.
impl Stored for (GameId, VariantRow) {
    const SELECT: &'static str = "SELECT game, id, source, folder, media, name, languages, \
         licence, hashes_known, clues, settings FROM variant";

    fn read(row: &rusqlite::Row) -> rusqlite::Result<(GameId, VariantRow)> {
        let variant = VariantRow {
            id: VariantId(row.get(1)?),
            source: json(row, 2)?,
            folder: RelPath::new(row.get_ref(3)?.as_str()?),
            media: json(row, 4)?,
            name: json(row, 5)?,
            languages: json(row, 6)?,
            licence: row.get(7)?,
            hashes_known: row.get(8)?,
            embedded_ids: json(row, 9)?,
            settings: json(row, 10)?,
        };
        Ok((GameId(row.get(0)?), variant))
    }
}

impl CacheDb {
    /// The first id no game had yet; ids of games the caller adds count from here.
    pub fn next_game_id(&self) -> Result<GameId, StoreError> {
        Ok(GameId(self.last_id("game")? + 1))
    }

    /// The first id no variant had yet; ids of variants the caller adds count from here.
    pub fn next_variant_id(&self) -> Result<VariantId, StoreError> {
        Ok(VariantId(self.last_id("variant")? + 1))
    }

    /// The stored game with this key, wherever its variants are.
    pub fn game_by_key(&self, key: &GameKey) -> Result<Option<GameRow>, StoreError> {
        Ok(self
            .select("WHERE key = ?1 ORDER BY id LIMIT 1", [key.to_string()])?
            .pop())
    }

    /// The number of games that have variants on `source`.
    pub fn game_count(&self, source: &SourceId) -> Result<u32, StoreError> {
        Ok(self.connection.query_row(
            "SELECT COUNT(DISTINCT game) FROM variant WHERE source = ?1",
            [Json(source)],
            |row| row.get(0),
        )?)
    }

    /// One batch of the games that have variants on `source`, each with those variants: the first
    /// `limit` games by id after `after`. The next batch starts after the last game of this one.
    pub fn games_on(
        &self,
        source: &SourceId,
        after: Option<GameId>,
        limit: usize,
    ) -> Result<Vec<(GameRow, Vec<VariantRow>)>, StoreError> {
        let source = Json(source);
        let after = after.map_or(0, |id| id.0);
        let games: Vec<GameRow> = self.select(
            "WHERE id IN (SELECT DISTINCT game FROM variant WHERE source = ?1 AND game > ?2 \
             ORDER BY game LIMIT ?3) ORDER BY id",
            params![source, after, limit as i64],
        )?;
        let Some(last) = games.last() else {
            return Ok(Vec::new());
        };
        let variants: Vec<(GameId, VariantRow)> = self.select(
            "WHERE source = ?1 AND game > ?2 AND game <= ?3 ORDER BY game, id",
            params![source, after, last.id.0],
        )?;
        // Both lists are in the order of the games.
        let mut variants = variants.into_iter().peekable();
        Ok(games
            .into_iter()
            .map(|game| {
                let own = iter::from_fn(|| variants.next_if(|(id, _)| *id == game.id))
                    .map(|(_, variant)| variant)
                    .collect();
                (game, own)
            })
            .collect())
    }

    /// Adds the games or replaces their rows, with the ids they carry.
    pub fn set_games(&mut self, rows: &[GameRow]) -> Result<(), StoreError> {
        self.batch(|transaction| {
            let mut statement = transaction.prepare_cached(
                "INSERT INTO game (id, key, key_json, title, sort_title, kind, year, genre, \
                 genres, publisher, developer, players, models, controls, languages, formats, \
                 rating, has_manual, cover_path, cover_kind, cover_version, cover_fetch, \
                 favourite, last_played, play_count, added, metadata_state, match_state, chosen) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, \
                 ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29) \
                 ON CONFLICT (id) DO UPDATE SET key = excluded.key, key_json = excluded.key_json, \
                 title = excluded.title, sort_title = excluded.sort_title, kind = excluded.kind, \
                 year = excluded.year, genre = excluded.genre, genres = excluded.genres, \
                 publisher = excluded.publisher, developer = excluded.developer, \
                 players = excluded.players, models = excluded.models, \
                 controls = excluded.controls, languages = excluded.languages, \
                 formats = excluded.formats, rating = excluded.rating, \
                 has_manual = excluded.has_manual, cover_path = excluded.cover_path, \
                 cover_kind = excluded.cover_kind, cover_version = excluded.cover_version, \
                 cover_fetch = excluded.cover_fetch, favourite = excluded.favourite, \
                 last_played = excluded.last_played, play_count = excluded.play_count, \
                 added = excluded.added, metadata_state = excluded.metadata_state, \
                 match_state = excluded.match_state, chosen = excluded.chosen",
            )?;
            for row in rows {
                statement.execute(params![
                    row.id.0,
                    row.key.to_string(),
                    Json(&row.key),
                    row.title,
                    row.sort_title,
                    Json(row.kind),
                    row.year.map(|year| year.0),
                    row.genre.as_ref().map(|genre| &genre.0),
                    Json(&row.genres),
                    row.publisher,
                    row.developer,
                    Json(row.players),
                    Json(&row.models),
                    Json(&row.controls),
                    Json(&row.languages),
                    Json(&row.formats),
                    row.rating,
                    row.has_manual,
                    // A path that is not UTF-8 is stored with replacement characters: the cover
                    // is not found and is looked for again.
                    row.cover.image.as_ref().map(|path| path.to_string_lossy()),
                    Json(row.cover.kind),
                    row.cover.version,
                    Json(row.cover.fetch),
                    row.favourite,
                    row.last_played.map(|time| time.0),
                    row.play_count,
                    row.added.0,
                    Json(row.metadata_state),
                    Json(&row.match_state),
                    row.chosen.map(|id| id.0),
                ])?;
            }
            Ok(())
        })
    }

    /// Removes games with their variants.
    pub fn remove_games(&mut self, ids: &[GameId]) -> Result<(), StoreError> {
        self.batch(|transaction| {
            let mut statement = transaction.prepare_cached("DELETE FROM game WHERE id = ?1")?;
            for id in ids {
                statement.execute([id.0])?;
            }
            Ok(())
        })
    }

    /// Removes those of the games that have no variant left, also none on a source that is away.
    pub fn remove_empty_games(&mut self, ids: &[GameId]) -> Result<(), StoreError> {
        self.batch(|transaction| {
            let mut statement = transaction.prepare_cached(
                "DELETE FROM game WHERE id = ?1 AND NOT EXISTS (SELECT 1 FROM variant WHERE game = ?1)",
            )?;
            for id in ids {
                statement.execute([id.0])?;
            }
            Ok(())
        })
    }

    /// Adds the variants or replaces their rows, with the ids they carry; each game must be stored.
    pub fn set_variants(&mut self, rows: &[(GameId, VariantRow)]) -> Result<(), StoreError> {
        self.batch(|transaction| {
            let mut variant = transaction.prepare_cached(
                "INSERT INTO variant (id, game, source, folder, media, name, languages, licence, \
                 hashes_known, clues, settings) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11) \
                 ON CONFLICT (id) DO UPDATE SET game = excluded.game, source = excluded.source, \
                 folder = excluded.folder, media = excluded.media, name = excluded.name, \
                 languages = excluded.languages, licence = excluded.licence, \
                 hashes_known = excluded.hashes_known, clues = excluded.clues, \
                 settings = excluded.settings",
            )?;
            let mut old_files =
                transaction.prepare_cached("DELETE FROM variant_file WHERE variant = ?1")?;
            let mut file = transaction.prepare_cached(
                "INSERT OR IGNORE INTO variant_file (source, path_folded, variant) \
                 VALUES (?1, ?2, ?3)",
            )?;
            for (game, row) in rows {
                variant.execute(params![
                    row.id.0,
                    game.0,
                    Json(&row.source),
                    row.folder.as_str(),
                    Json(&row.media),
                    Json(&row.name),
                    Json(&row.languages),
                    row.licence,
                    row.hashes_known,
                    Json(&row.embedded_ids),
                    Json(&row.settings),
                ])?;
                old_files.execute([row.id.0])?;
                for media_file in row.media.files() {
                    file.execute(params![
                        Json(&media_file.source),
                        media_file.path.folded(),
                        row.id.0
                    ])?;
                }
            }
            Ok(())
        })
    }

    pub fn remove_variants(&mut self, ids: &[VariantId]) -> Result<(), StoreError> {
        self.batch(|transaction| {
            let mut statement = transaction.prepare_cached("DELETE FROM variant WHERE id = ?1")?;
            for id in ids {
                statement.execute([id.0])?;
            }
            Ok(())
        })
    }

    /// The variants that consist of any of these files: those to look at when files change or
    /// vanish.
    pub fn variants_using(
        &self,
        source: &SourceId,
        paths: &[RelPath],
    ) -> Result<Vec<VariantId>, StoreError> {
        let source = Json(source);
        let mut statement = self.connection.prepare_cached(
            "SELECT variant FROM variant_file WHERE source = ?1 AND path_folded = ?2",
        )?;
        let mut ids = BTreeSet::new();
        for path in paths {
            for id in statement.query_map(params![source, path.folded()], |row| row.get(0))? {
                ids.insert(VariantId(id?));
            }
        }
        Ok(ids.into_iter().collect())
    }
}

#[cfg(test)]
mod tests {
    use std::slice;
    use std::time::Instant;

    use arl_model::{Kind, TitleKey};

    use super::super::sample::{game, source, stick, variant};
    use super::*;

    #[test]
    fn round_trip() {
        let mut db = CacheDb::open_in_memory().unwrap();
        db.set_source(&source(stick(1))).unwrap();
        let agony = game(1, "Agony");
        let plain = GameRow {
            year: None,
            genre: None,
            publisher: None,
            players: None,
            rating: None,
            cover: Cover::default(),
            last_played: None,
            chosen: None,
            ..game(2, "Turrican II - The Final Fight")
        };
        db.set_games(&[agony.clone(), plain.clone()]).unwrap();
        let variants = [
            (GameId(1), variant(10, stick(1), "Games/Agony.lha")),
            (GameId(1), variant(11, stick(1), "Games/Agony (AGA).lha")),
            (GameId(2), variant(12, stick(1), "Games/Turrican2.lha")),
        ];
        db.set_variants(&variants).unwrap();
        assert_eq!(
            db.games_on(&stick(1), None, 10).unwrap(),
            [
                (
                    agony.clone(),
                    vec![variants[0].1.clone(), variants[1].1.clone()]
                ),
                (plain.clone(), vec![variants[2].1.clone()]),
            ]
        );
        assert_eq!(db.game_by_key(&agony.key).unwrap(), Some(agony.clone()));
        assert_eq!(db.game_by_key(&plain.key).unwrap(), Some(plain.clone()));

        // A replaced row and a variant moved to another game.
        let favourite = GameRow {
            favourite: true,
            play_count: 3,
            last_played: Some(Timestamp(1_700_100_000)),
            ..agony
        };
        db.set_games(slice::from_ref(&favourite)).unwrap();
        db.set_variants(&[(GameId(2), variants[1].1.clone())])
            .unwrap();
        assert_eq!(
            db.games_on(&stick(1), None, 10).unwrap(),
            [
                (favourite, vec![variants[0].1.clone()]),
                (plain, vec![variants[1].1.clone(), variants[2].1.clone()]),
            ]
        );
    }

    #[test]
    fn key_is_looked_up_by_its_text() {
        let mut db = CacheDb::open_in_memory().unwrap();
        let key = |title: &str| GameKey::Title {
            key: TitleKey::of(title),
            year: Some(Year(1991)),
            kind: Kind::Game,
        };
        let stored = GameRow {
            key: key("Turrican II - Final Fight"),
            ..game(1, "Turrican II")
        };
        db.set_games(slice::from_ref(&stored)).unwrap();
        // Equal keys whose lookup forms differ give equal text, so they find the game.
        let other = key("Turrican II Final Fight");
        assert_eq!(other, stored.key);
        assert_eq!(db.game_by_key(&other).unwrap(), Some(stored));
        let different = GameKey::Title {
            key: TitleKey::of("Turrican II - Final Fight"),
            year: Some(Year(1992)),
            kind: Kind::Game,
        };
        assert_eq!(db.game_by_key(&different).unwrap(), None);
    }

    #[test]
    fn ids_are_never_given_twice() {
        let mut db = CacheDb::open_in_memory().unwrap();
        db.set_source(&source(stick(1))).unwrap();
        assert_eq!(db.next_game_id().unwrap(), GameId(1));
        assert_eq!(db.next_variant_id().unwrap(), VariantId(1));
        db.set_games(&[game(1, "Agony"), game(7, "Lemmings")])
            .unwrap();
        db.set_variants(&[(GameId(7), variant(4, stick(1), "Games/Lemmings.lha"))])
            .unwrap();
        db.remove_empty_games(&[GameId(1), GameId(7)]).unwrap();
        assert_eq!(
            db.game_by_key(&game(1, "Agony").key).unwrap(),
            None,
            "a game without variants goes"
        );
        assert!(!db.games_on(&stick(1), None, 10).unwrap().is_empty());
        db.remove_games(&[GameId(7)]).unwrap();
        assert_eq!(db.next_game_id().unwrap(), GameId(8));
        assert_eq!(db.next_variant_id().unwrap(), VariantId(5));
        // Removing a game removed its variant.
        assert!(db.games_on(&stick(1), None, 10).unwrap().is_empty());
    }

    #[test]
    fn variants_are_found_by_their_files() {
        let mut db = CacheDb::open_in_memory().unwrap();
        db.set_source(&source(stick(1))).unwrap();
        db.set_games(&[game(1, "Agony"), game(2, "Lemmings")])
            .unwrap();
        let agony = variant(1, stick(1), "Games/Agony.lha");
        db.set_variants(&[
            (GameId(1), agony.clone()),
            (GameId(2), variant(2, stick(1), "Games/Lemmings.lha")),
        ])
        .unwrap();
        let find = |db: &CacheDb, path: &str| {
            db.variants_using(&stick(1), &[RelPath::new(path), RelPath::new("Other.adf")])
                .unwrap()
        };
        assert_eq!(find(&db, "games/AGONY.lha"), [VariantId(1)]);
        assert_eq!(
            db.variants_using(&stick(2), &[RelPath::new("Games/Agony.lha")])
                .unwrap(),
            []
        );

        // A changed variant is found by its new files only; a removed one not at all.
        let moved = VariantRow {
            folder: RelPath::new("WHDLoad"),
            ..variant(1, stick(1), "WHDLoad/Agony.lha")
        };
        db.set_variants(&[(GameId(1), moved)]).unwrap();
        assert_eq!(find(&db, "Games/Agony.lha"), []);
        assert_eq!(find(&db, "WHDLoad/Agony.lha"), [VariantId(1)]);
        db.remove_variants(&[VariantId(1)]).unwrap();
        assert_eq!(find(&db, "WHDLoad/Agony.lha"), []);
        assert_eq!(find(&db, "Games/Lemmings.lha"), [VariantId(2)]);
        // The game stays without variants; the caller decides about it.
        assert!(db.game_by_key(&game(1, "Agony").key).unwrap().is_some());
    }

    #[test]
    fn ten_thousand_games_load_in_batches() {
        let mut db = CacheDb::open_in_memory().unwrap();
        for id in [stick(1), stick(2)] {
            db.set_source(&source(id)).unwrap();
        }
        let games: Vec<GameRow> = (1..=10_500)
            .map(|id| game(id, &format!("Game {id}")))
            .collect();
        // Every game on stick 1 but the last 500; every fourth also on stick 2; every tenth twice
        // on stick 1.
        let mut variants = Vec::new();
        for row in &games {
            let id = row.id.0;
            let name = |copy: &str| format!("Games/{id}/Game{copy}.lha");
            if id <= 10_000 {
                variants.push((
                    row.id,
                    variant(variants.len() as u32 + 1, stick(1), &name("")),
                ));
            }
            if id % 4 == 0 || id > 10_000 {
                variants.push((
                    row.id,
                    variant(variants.len() as u32 + 1, stick(2), &name("")),
                ));
            }
            if id % 10 == 0 && id <= 10_000 {
                variants.push((
                    row.id,
                    variant(variants.len() as u32 + 1, stick(1), &name(" v2")),
                ));
            }
        }
        let started = Instant::now();
        db.set_games(&games).unwrap();
        db.set_variants(&variants).unwrap();
        let written = started.elapsed();

        let started = Instant::now();
        let mut after = None;
        let mut batches = Vec::new();
        loop {
            let batch = db.games_on(&stick(1), after, 1000).unwrap();
            let Some((last, _)) = batch.last() else {
                break;
            };
            after = Some(last.id);
            batches.push(batch);
        }
        let read = started.elapsed();
        eprintln!("10,000 games: written in {written:?}, read in {read:?}");

        assert_eq!(batches.len(), 10);
        assert!(batches.iter().all(|batch| batch.len() == 1000));
        let loaded: Vec<_> = batches.into_iter().flatten().collect();
        assert!(loaded.windows(2).all(|pair| pair[0].0.id < pair[1].0.id));
        assert_eq!(loaded.first().unwrap().0, games[0]);
        assert_eq!(loaded.last().unwrap().0, games[9_999]);
        for (game, own) in &loaded {
            let expected = if game.id.0 % 10 == 0 { 2 } else { 1 };
            assert_eq!(own.len(), expected, "variants of {:?}", game.id);
            assert!(own.iter().all(|variant| variant.source == stick(1)));
        }
        assert_eq!(db.games_on(&stick(2), None, 100_000).unwrap().len(), 3_000);
    }
}
