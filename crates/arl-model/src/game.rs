// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::rc::Rc;
use std::sync::Arc;

use arl_observable::{Notifier, ObservableVec, Prop, observable};

use crate::{
    AmigaModel, Availability, ControlDevice, Cover, Format, GameId, GameKey, GameRow, GenreId,
    Kind, Language, MatchState, MetadataState, Players, Timestamp, TitleKey, Variant, Year,
};

observable! {
    /// A game or application as the user sees it: one tile.
    pub struct Game: GameChange {
        /// The id in the database.
        id: GameId,
        /// What makes copies the same game.
        key / set_key: GameKey => Key,
        title / set_title: Arc<str> => Title,
        /// The title for sorting: articles moved, numbers padded.
        sort_title / set_sort_title: Arc<str> => SortTitle,
        kind / set_kind: Kind => Kind,
        year / set_year: Option<Year> => Year,
        /// The primary genre; the game is listed under it in the genre tree.
        genre / set_genre: Option<GenreId> => Genre,
        /// Secondary genres; used by the genre filter.
        genres / set_genres: Arc<[GenreId]> => Genres,
        publisher / set_publisher: Option<Arc<str>> => Publisher,
        developer / set_developer: Option<Arc<str>> => Developer,
        players / set_players: Option<Players> => Players,
        models / set_models: Arc<[AmigaModel]> => Models,
        controls / set_controls: Arc<[ControlDevice]> => Controls,
        languages / set_languages: Arc<[Language]> => Languages,
        /// The formats of all variants.
        formats / set_formats: Arc<[Format]> => Formats,
        /// Combined rating, 0–5.
        rating / set_rating: Option<f32> => Rating,
        has_manual / set_has_manual: bool => HasManual,
        cover / set_cover: Cover => Cover,
        /// Follows the variants: local if any copy is local, else the download, else online.
        availability / set_availability: Availability => Availability,
        favourite / set_favourite: bool => Favourite,
        last_played / set_last_played: Option<Timestamp> => LastPlayed,
        play_count / set_play_count: u32 => PlayCount,
        added / set_added: Timestamp => Added,
        metadata_state / set_metadata_state: MetadataState => MetadataState,
        match_state / set_match_state: MatchState => MatchState,
        /// The variant that Play starts.
        chosen / set_chosen: Option<Rc<Variant>> => Chosen,
    }
    private {
        variants: Rc<ObservableVec<Rc<Variant>>>,
    }
}

impl Game {
    /// The game of a stored row, without variants; availability starts as `Local`.
    pub(crate) fn new(row: GameRow) -> Rc<Game> {
        Rc::new(Game {
            id: row.id,
            key: Prop::new(row.key),
            title: Prop::new(row.title),
            sort_title: Prop::new(row.sort_title),
            kind: Prop::new(row.kind),
            year: Prop::new(row.year),
            genre: Prop::new(row.genre),
            genres: Prop::new(row.genres),
            publisher: Prop::new(row.publisher),
            developer: Prop::new(row.developer),
            players: Prop::new(row.players),
            models: Prop::new(row.models),
            controls: Prop::new(row.controls),
            languages: Prop::new(row.languages),
            formats: Prop::new(row.formats),
            rating: Prop::new(row.rating),
            has_manual: Prop::new(row.has_manual),
            cover: Prop::new(row.cover),
            availability: Prop::new(Availability::Local),
            favourite: Prop::new(row.favourite),
            last_played: Prop::new(row.last_played),
            play_count: Prop::new(row.play_count),
            added: Prop::new(row.added),
            metadata_state: Prop::new(row.metadata_state),
            match_state: Prop::new(row.match_state),
            chosen: Prop::new(None),
            variants: ObservableVec::new(),
            changed: Notifier::new(),
        })
    }

    /// The copies of this game.
    pub fn variants(&self) -> &Rc<ObservableVec<Rc<Variant>>> {
        &self.variants
    }

    /// Remembers the user's choice of version.
    pub fn choose(&self, variant: &Rc<Variant>) {
        todo!()
    }

    pub fn title_key(&self) -> TitleKey {
        todo!()
    }
}
