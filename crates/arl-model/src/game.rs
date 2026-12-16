use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use arl_observable::{List, Notifier, ObservableVec, Prop, observable};

use crate::{
    AmigaModel, Availability, ControlDevice, Cover, Format, GameId, GameKey, GameRow, GenreId,
    Kind, Language, MatchState, MetadataState, Players, Timestamp, TitleKey, Variant, VariantId,
    Year,
};

observable! {
    /// A game or application as the user sees it: one tile.
    pub struct Game: GameChange {
        /// The id in the database.
        id: GameId,
        /// What makes copies the same game; changed only by `Library::set_key`, which indexes it.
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
        /// The formats of all variants, WHDLoad first; follows the variants.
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
        /// The variant that Play starts: the user's choice while that copy is here, else the
        /// default choice. Follows the variants; also notified when the user's choice changes.
        chosen / set_chosen: Option<Rc<Variant>> => Chosen,
    }
    private {
        variants: Rc<ObservableVec<Rc<Variant>>>,
        /// The variant the user chose; kept while that copy is away.
        choice: Cell<Option<VariantId>>,
    }
}

impl Game {
    /// The game of a stored row, without variants; availability starts as `Local`.
    pub(crate) fn new(row: GameRow) -> Rc<Game> {
        let game = Rc::new(Game {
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
            variants: ObservableVec::tracking(),
            choice: Cell::new(row.chosen),
            changed: Notifier::new(),
        });
        // The list lives inside the game, so the listener holds the game weakly.
        let weak = Rc::downgrade(&game);
        game.variants.changed().attach(move |_| {
            if let Some(game) = weak.upgrade() {
                game.follow_variants();
            }
        });
        game
    }

    /// The copies of this game.
    pub fn variants(&self) -> &Rc<ObservableVec<Rc<Variant>>> {
        &self.variants
    }

    /// Remembers the user's choice of version; ignored for a variant of another game.
    pub fn choose(&self, variant: &Rc<Variant>) {
        if self.choice.get() == Some(*variant.id()) || self.variants.position(variant).is_none() {
            return;
        }
        self.choice.set(Some(*variant.id()));
        self.chosen.set(Some(variant.clone()));
        // Also when the default choice was this variant already: the stored choice changed.
        self.changed.emit(GameChange::Chosen);
    }

    pub fn title_key(&self) -> TitleKey {
        TitleKey::of(&self.title())
    }

    /// The stored properties.
    pub fn row(&self) -> GameRow {
        GameRow {
            id: self.id,
            key: self.key(),
            title: self.title(),
            sort_title: self.sort_title(),
            kind: self.kind(),
            year: self.year(),
            genre: self.genre(),
            genres: self.genres(),
            publisher: self.publisher(),
            developer: self.developer(),
            players: self.players(),
            models: self.models(),
            controls: self.controls(),
            languages: self.languages(),
            formats: self.formats(),
            rating: self.rating(),
            has_manual: self.has_manual(),
            cover: self.cover(),
            favourite: self.favourite(),
            last_played: self.last_played(),
            play_count: self.play_count(),
            added: self.added(),
            metadata_state: self.metadata_state(),
            match_state: self.match_state(),
            chosen: self.choice.get(),
        }
    }

    /// Takes the key and everything known about the game of that key, when two games become one
    /// and this one keeps its id.
    pub(crate) fn take_metadata(&self, other: &Game) {
        self.set_key(other.key());
        self.set_title(other.title());
        self.set_sort_title(other.sort_title());
        self.set_kind(other.kind());
        self.set_year(other.year());
        self.set_genre(other.genre());
        self.set_genres(other.genres());
        self.set_publisher(other.publisher());
        self.set_developer(other.developer());
        self.set_players(other.players());
        self.set_models(other.models());
        self.set_controls(other.controls());
        self.set_languages(other.languages());
        self.set_rating(other.rating());
        self.set_has_manual(other.has_manual());
        self.set_cover(other.cover());
        self.set_metadata_state(other.metadata_state());
        self.set_match_state(other.match_state());
    }

    /// Adds the user's data of a game that becomes part of this one.
    pub(crate) fn add_play_data(&self, other: &Game) {
        self.set_favourite(self.favourite() || other.favourite());
        self.set_last_played(self.last_played().max(other.last_played()));
        self.set_play_count(self.play_count() + other.play_count());
        self.set_added(self.added().min(other.added()));
        if self.choice.get().is_none() {
            self.choice.set(other.choice.get());
            self.follow_variants();
        }
    }

    /// Derives formats, availability and the chosen variant from the variants.
    fn follow_variants(&self) {
        let variants = self.variants.snapshot();
        let best = variants
            .iter()
            .map(|variant| variant.availability())
            .min_by_key(|availability| match availability {
                Availability::Local => 0,
                Availability::Downloading { .. } => 1,
                Availability::Failed(_) => 2,
                Availability::Online { .. } => 3,
                Availability::SourceOffline => 4,
            });
        // Without variants the game keeps its state until it leaves at the end of the turn.
        let Some(availability) = best else {
            return;
        };
        self.set_availability(availability);

        let order = |format: Format| match format {
            Format::Whdload => 0,
            Format::Floppy => 1,
            Format::Cd => 2,
            Format::HardFile => 3,
        };
        let mut formats: Vec<Format> = variants.iter().map(|variant| variant.format()).collect();
        formats.sort_by_key(|&format| order(format));
        formats.dedup();
        self.set_formats(formats.into());

        // Local before online, then WHDLoad before floppy before CD image; the oldest copy first.
        let choice = self.choice.get();
        let chosen = variants
            .iter()
            .find(|variant| choice == Some(*variant.id()))
            .or_else(|| {
                variants.iter().min_by_key(|variant| {
                    (
                        variant.availability() != Availability::Local,
                        order(variant.format()),
                        *variant.id(),
                    )
                })
            });
        self.set_chosen(chosen.cloned());
    }
}
