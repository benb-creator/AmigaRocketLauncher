use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::{Rc, Weak};
use std::sync::Arc;

use arl_observable::{List, ObservableVec, Turn, TurnKey};

use crate::{
    Game, GameId, GameKey, GameRow, GenreId, Source, SourceId, Variant, VariantId, VariantRow,
};

/// A variant and the game it belongs to.
type Placed = (Rc<Game>, Rc<Variant>);

/// All games and sources that are known now.
///
/// One game per key; copies with the same key are the variants of one game. A game that lost its
/// last variant leaves `games` at the end of the turn, unless a copy comes back in the same turn
/// (a rescanned file): then that copy finds the same game again.
pub struct Library {
    turn: Rc<Turn>,
    games: Rc<ObservableVec<Rc<Game>>>,
    sources: Rc<ObservableVec<Rc<Source>>>,
    by_id: RefCell<HashMap<GameId, Rc<Game>>>,
    by_key: RefCell<HashMap<GameKey, Rc<Game>>>,
    by_variant: RefCell<HashMap<VariantId, Placed>>,
    /// Shared publisher, developer and genre names.
    strings: RefCell<HashSet<Arc<str>>>,
    /// Games that lost their last variant in this turn.
    emptied: RefCell<Vec<Rc<Game>>>,
    this: Weak<Library>,
}

impl Library {
    pub fn new(turn: &Rc<Turn>) -> Rc<Library> {
        Rc::new_cyclic(|this| Library {
            turn: turn.clone(),
            games: ObservableVec::tracking(),
            sources: ObservableVec::tracking(),
            by_id: RefCell::new(HashMap::new()),
            by_key: RefCell::new(HashMap::new()),
            by_variant: RefCell::new(HashMap::new()),
            strings: RefCell::new(HashSet::new()),
            emptied: RefCell::new(Vec::new()),
            this: this.clone(),
        })
    }

    /// The games that have at least one variant; tracking.
    pub fn games(&self) -> &Rc<ObservableVec<Rc<Game>>> {
        &self.games
    }

    /// The sources that are connected or enabled; tracking. Filled by the `Sources` service.
    pub fn sources(&self) -> &Rc<ObservableVec<Rc<Source>>> {
        &self.sources
    }

    pub fn game(&self, id: GameId) -> Option<Rc<Game>> {
        self.by_id.borrow().get(&id).cloned()
    }

    pub fn variant(&self, id: VariantId) -> Option<(Rc<Game>, Rc<Variant>)> {
        self.by_variant.borrow().get(&id).cloned()
    }

    /// The game a copy with that key joins.
    pub fn game_by_key(&self, key: &GameKey) -> Option<Rc<Game>> {
        self.by_key.borrow().get(key).cloned()
    }

    /// Adds a copy to the game with the key of `game`, the row the database keeps the copy under;
    /// creates the game from that row if no game has the key. A copy with the id of one that is
    /// here already replaces it.
    pub fn add(&self, row: VariantRow, game: GameRow) -> (Rc<Game>, Rc<Variant>) {
        self.remove_variant(row.id);
        let variant = Variant::new(row);
        let found = self.by_key.borrow().get(&game.key).cloned();
        let new = found.is_none();
        let game = found.unwrap_or_else(|| self.create(game));
        self.by_variant
            .borrow_mut()
            .insert(*variant.id(), (game.clone(), variant.clone()));
        game.variants().push(variant.clone());
        // Listed once it has its variant, so the list never shows it without one.
        if new {
            self.list(&game);
        }
        (game, variant)
    }

    pub fn remove_variant(&self, id: VariantId) {
        let Some((game, variant)) = self.by_variant.borrow_mut().remove(&id) else {
            return;
        };
        game.variants().remove(&variant);
        if game.variants().is_empty() {
            self.leave(&game);
        }
    }

    /// Removes the source and its copies; games left without copies leave at the end of the turn.
    pub fn remove_source(&self, source: &SourceId) {
        let mut ids: Vec<VariantId> = self
            .by_variant
            .borrow()
            .iter()
            .filter(|(_, (_, variant))| variant.source() == source)
            .map(|(id, _)| *id)
            .collect();
        ids.sort();
        for id in ids {
            self.remove_variant(id);
        }
        let place = self
            .sources
            .snapshot()
            .iter()
            .position(|other| other.id() == source);
        if let Some(at) = place {
            self.sources.remove_at(at);
        }
    }

    /// Moves the variant to the game with the key of `game`, the row the database now keeps the
    /// copy under; the row gives the game if no game has the key.
    ///
    /// A copy that shares its game with others splits off. The only copy of a game takes its game
    /// along: the game takes the key if no game has it, else the two games become one and the one
    /// with the older id stays, with the key, the metadata of the key's game and the play data of
    /// both. The database applies the same rule.
    pub fn set_key(&self, variant: &Rc<Variant>, game: GameRow) {
        let Some((from, _)) = self.variant(*variant.id()) else {
            return;
        };
        if from.key() == game.key {
            return;
        }
        let alone = from.variants().len() == 1;
        let found = self.by_key.borrow().get(&game.key).cloned();
        let new = found.is_none();
        let to = match found {
            Some(to) => to,
            None if alone && game.id == *from.id() => {
                self.set_game_key(&from, game.key);
                return;
            }
            None => self.create(game),
        };
        if !alone || to.id() < from.id() {
            self.move_variant(variant, &from, &to);
            if alone {
                to.add_play_data(&from);
            }
            if new {
                self.list(&to);
            }
            return;
        }
        self.set_game_key(&from, to.key());
        from.take_metadata(&to);
        from.add_play_data(&to);
        for other in to.variants().snapshot() {
            self.move_variant(&other, &to, &from);
        }
    }

    /// The shared copy of a text.
    pub fn shared(&self, text: &str) -> Arc<str> {
        let mut strings = self.strings.borrow_mut();
        if let Some(shared) = strings.get(text) {
            return shared.clone();
        }
        let shared: Arc<str> = text.into();
        strings.insert(shared.clone());
        shared
    }

    /// A game of a stored row, with shared names; not listed yet.
    fn create(&self, mut row: GameRow) -> Rc<Game> {
        row.publisher = row.publisher.map(|name| self.shared(&name));
        row.developer = row.developer.map(|name| self.shared(&name));
        row.genre = row.genre.map(|genre| GenreId(self.shared(&genre.0)));
        row.genres = row
            .genres
            .iter()
            .map(|genre| GenreId(self.shared(&genre.0)))
            .collect();
        Game::new(row)
    }

    fn list(&self, game: &Rc<Game>) {
        let replaced = self.by_id.borrow_mut().insert(*game.id(), game.clone());
        debug_assert!(
            replaced.is_none(),
            "a new game needs a new id: {:?}",
            game.id()
        );
        self.by_key.borrow_mut().insert(game.key(), game.clone());
        self.games.push(game.clone());
    }

    fn set_game_key(&self, game: &Rc<Game>, key: GameKey) {
        {
            let mut by_key = self.by_key.borrow_mut();
            let old = game.key();
            if by_key.get(&old) == Some(game) {
                by_key.remove(&old);
            }
            by_key.insert(key.clone(), game.clone());
        }
        game.set_key(key);
    }

    fn move_variant(&self, variant: &Rc<Variant>, from: &Rc<Game>, to: &Rc<Game>) {
        self.by_variant
            .borrow_mut()
            .insert(*variant.id(), (to.clone(), variant.clone()));
        from.variants().remove(variant);
        to.variants().push(variant.clone());
        if from.variants().is_empty() {
            self.leave(from);
        }
    }

    /// The game leaves at the end of the turn, unless it has a variant again by then.
    fn leave(&self, game: &Rc<Game>) {
        self.emptied.borrow_mut().push(game.clone());
        let this = self.this.clone();
        self.turn.defer(TurnKey::new(self, 0), move || {
            if let Some(library) = this.upgrade() {
                library.sweep();
            }
        });
    }

    /// Removes the games that are still without variants.
    fn sweep(&self) {
        #[expect(clippy::mutable_key_type, reason = "games are hashed by identity")]
        let gone: HashSet<Rc<Game>> = self
            .emptied
            .take()
            .into_iter()
            .filter(|game| game.variants().is_empty())
            .collect();
        {
            let (mut by_id, mut by_key) = (self.by_id.borrow_mut(), self.by_key.borrow_mut());
            for game in &gone {
                if by_id.get(game.id()) == Some(game) {
                    by_id.remove(game.id());
                }
                let key = game.key();
                if by_key.get(&key) == Some(game) {
                    by_key.remove(&key);
                }
            }
        }
        // From the end, so the places still to visit stay valid.
        for at in (0..self.games.len()).rev() {
            if self.games.get(at).is_some_and(|game| gone.contains(&game)) {
                self.games.remove_at(at);
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::RefCell;
    use std::fmt::Debug;
    use std::slice;

    use arl_observable::{ListChange, Observable, Subscription};

    use super::*;
    use crate::value::sample::{cd, floppies, whdload};
    use crate::{
        AmigaModel, Availability, Cover, DownloadFailure, DownloadPhase, Format, GameChange, Kind,
        KnownId, MatchState, Media, MetadataState, OnlineKey, ParsedName, SourceKind, StickId,
        Timestamp, TitleKey,
    };

    pub(crate) fn stick(n: u8) -> SourceId {
        SourceId::Stick(StickId([n; 16]))
    }

    pub(crate) fn online() -> SourceId {
        SourceId::Online(OnlineKey("aminet".into()))
    }

    /// The key of an unmatched game.
    pub(crate) fn key(title: &str) -> GameKey {
        GameKey::Title {
            key: TitleKey::of(title),
            year: None,
            kind: Kind::Game,
        }
    }

    pub(crate) fn game_row(id: u32, key: GameKey, title: &str) -> GameRow {
        GameRow {
            id: GameId(id),
            key,
            title: title.into(),
            sort_title: title.to_lowercase().into(),
            kind: Kind::Game,
            year: None,
            genre: None,
            genres: Arc::from([]),
            publisher: None,
            developer: None,
            players: None,
            models: Arc::from([]),
            controls: Arc::from([]),
            languages: Arc::from([]),
            formats: Arc::from([]),
            rating: None,
            has_manual: false,
            cover: Cover::default(),
            favourite: false,
            last_played: None,
            play_count: 0,
            added: Timestamp(1_700_000_000),
            metadata_state: MetadataState::Never,
            match_state: MatchState::Unknown,
            chosen: None,
        }
    }

    pub(crate) fn variant_row(id: u32, source: SourceId, media: Media) -> VariantRow {
        VariantRow {
            id: VariantId(id),
            source,
            folder: media.files()[0].path.parent(),
            media,
            name: ParsedName::default(),
            languages: Arc::from([]),
            licence: None,
            hashes_known: false,
            embedded_ids: Vec::new(),
            settings: Vec::new(),
        }
    }

    /// Insertions and removals of a list by id; other changes are not recorded.
    #[derive(Debug, PartialEq)]
    enum Event {
        Inserted(usize, u32),
        Removed(usize, u32),
    }

    fn events<T: Clone + PartialEq + Debug + 'static>(
        list: &Rc<ObservableVec<T>>,
        id: fn(&T) -> u32,
    ) -> (Rc<RefCell<Vec<Event>>>, Subscription) {
        let log = Rc::new(RefCell::new(Vec::new()));
        let subscription = list.changed().subscribe({
            let log = log.clone();
            move |change| {
                let event = match change {
                    ListChange::Inserted { at, item } => Event::Inserted(*at, id(item)),
                    ListChange::Removed { at, item } => Event::Removed(*at, id(item)),
                    ListChange::Changed { .. } => return,
                    ListChange::Moved { .. } | ListChange::Reset => panic!("{change:?}"),
                };
                log.borrow_mut().push(event);
            }
        });
        (log, subscription)
    }

    fn game_events(library: &Library) -> (Rc<RefCell<Vec<Event>>>, Subscription) {
        events(library.games(), |game| game.id().0)
    }

    fn variant_events(game: &Game) -> (Rc<RefCell<Vec<Event>>>, Subscription) {
        events(game.variants(), |variant| variant.id().0)
    }

    fn ids(library: &Library) -> Vec<u32> {
        library
            .games()
            .snapshot()
            .iter()
            .map(|game| game.id().0)
            .collect()
    }

    #[test]
    fn two_copies_become_one_game() {
        let turn = Turn::new();
        let library = Library::new(&turn);
        let (log, _subscription) = game_events(&library);
        let (game, packed) = library.add(
            variant_row(1, stick(1), floppies(2)),
            game_row(1, key("Agony"), "Agony"),
        );
        // The second copy's row may be another one: the key decides.
        let (same, installed) = library.add(
            variant_row(2, stick(2), whdload("Games/Agony.lha")),
            game_row(2, key("Agony"), "Agony"),
        );
        turn.flush();

        assert!(Rc::ptr_eq(&game, &same));
        assert_eq!(*log.borrow(), [Event::Inserted(0, 1)]);
        assert_eq!(ids(&library), [1]);
        assert_eq!(game.variants().snapshot(), [packed, installed.clone()]);
        assert_eq!(*game.formats(), [Format::Whdload, Format::Floppy]);
        assert_eq!(game.chosen(), Some(installed));
        assert!(library.game(GameId(2)).is_none());
        let (owner, _) = library.variant(VariantId(2)).unwrap();
        assert!(Rc::ptr_eq(&owner, &game));
    }

    #[test]
    fn a_new_game_is_listed_with_its_variant() {
        let library = Library::new(&Turn::new());
        let seen = Rc::new(RefCell::new(Vec::new()));
        let _subscription = library.games().changed().subscribe({
            let seen = seen.clone();
            move |change| {
                if let ListChange::Inserted { item, .. } = change {
                    seen.borrow_mut()
                        .push((item.variants().len(), item.formats()));
                }
            }
        });
        library.add(
            variant_row(1, stick(1), cd("CD32/Fire Force.cue", AmigaModel::Cd32)),
            game_row(1, key("Fire Force"), "Fire Force"),
        );
        assert_eq!(*seen.borrow(), [(1, Arc::from([Format::Cd]))]);
    }

    #[test]
    fn the_chosen_copy() {
        let library = Library::new(&Turn::new());
        let row = || game_row(1, key("Agony"), "Agony");
        let (game, remote) = library.add(variant_row(1, online(), whdload("Agony.lha")), row());
        assert_eq!(game.chosen(), Some(remote.clone()));
        let (_, disc) = library.add(
            variant_row(2, stick(1), cd("CD32/Agony.cue", AmigaModel::Cd32)),
            row(),
        );
        assert_eq!(game.chosen(), Some(disc), "local before online");
        let (_, disks) = library.add(variant_row(3, stick(1), floppies(2)), row());
        assert_eq!(game.chosen(), Some(disks.clone()), "floppy before CD");

        let chosen = Rc::new(RefCell::new(0));
        let _subscription = game.changed().subscribe({
            let chosen = chosen.clone();
            move |change| *chosen.borrow_mut() += i32::from(*change == GameChange::Chosen)
        });
        game.choose(&remote);
        assert_eq!(game.chosen(), Some(remote.clone()));
        assert_eq!(game.row().chosen, Some(VariantId(1)));
        // Choosing the copy that is chosen by default still stores the choice.
        game.choose(&disks);
        assert_eq!(game.row().chosen, Some(VariantId(3)));
        assert_eq!(*chosen.borrow(), 2);

        // The choice is kept while the copy is away.
        game.choose(&remote);
        library.remove_variant(VariantId(1));
        assert_eq!(game.chosen(), Some(disks));
        assert_eq!(game.row().chosen, Some(VariantId(1)));
        let (_, back) = library.add(variant_row(1, online(), whdload("Agony.lha")), row());
        assert_eq!(game.chosen(), Some(back));

        let (other, foreign) = library.add(
            variant_row(9, stick(1), floppies(1)),
            game_row(9, key("Xenon"), "Xenon"),
        );
        game.choose(&foreign);
        assert_eq!(game.row().chosen, Some(VariantId(1)));
        assert_eq!(other.chosen(), Some(foreign));
    }

    #[test]
    fn availability_follows_the_variants() {
        let library = Library::new(&Turn::new());
        let row = || game_row(1, key("Agony"), "Agony");
        let (game, remote) = library.add(variant_row(1, online(), whdload("Agony.lha")), row());
        assert_eq!(game.availability(), Availability::Online { size: 524_288 });

        let downloading = Availability::Downloading {
            progress: 0.5,
            phase: DownloadPhase::Downloading,
        };
        remote.set_availability(downloading);
        assert_eq!(game.availability(), downloading);
        library.add(variant_row(2, stick(1), floppies(2)), row());
        assert_eq!(game.availability(), Availability::Local);
        library.remove_variant(VariantId(2));
        assert_eq!(game.availability(), downloading);
        remote.set_availability(Availability::Failed(DownloadFailure::NoNetwork));
        assert_eq!(
            game.availability(),
            Availability::Failed(DownloadFailure::NoNetwork)
        );
        remote.set_availability(Availability::SourceOffline);
        assert_eq!(game.availability(), Availability::SourceOffline);
    }

    #[test]
    fn a_key_change_splits_a_game() {
        let turn = Turn::new();
        let library = Library::new(&turn);
        let (game, first) = library.add(
            variant_row(1, stick(1), floppies(2)),
            game_row(1, key("Turrican"), "Turrican"),
        );
        let (_, second) = library.add(
            variant_row(2, stick(2), whdload("Games/Turrican2.lha")),
            game_row(1, key("Turrican"), "Turrican"),
        );
        let (log, _games) = game_events(&library);
        let (moved, _variants) = variant_events(&game);

        let known = GameKey::Known(KnownId("hol:1535".into()));
        library.set_key(&second, game_row(7, known.clone(), "Turrican II"));
        turn.flush();

        assert_eq!(*log.borrow(), [Event::Inserted(1, 7)]);
        assert_eq!(*moved.borrow(), [Event::Removed(1, 2)]);
        let split = library.game(GameId(7)).unwrap();
        assert_eq!(split.variants().snapshot(), [second]);
        assert_eq!(split.key(), known);
        assert_eq!(game.chosen(), Some(first.clone()));
        assert_eq!(game.variants().snapshot(), [first]);
        assert_eq!(*game.formats(), [Format::Floppy]);
        assert!(Rc::ptr_eq(
            &library.variant(VariantId(2)).unwrap().0,
            &split
        ));

        // Both keys are indexed.
        assert!(Rc::ptr_eq(&library.game_by_key(&known).unwrap(), &split));
        assert!(Rc::ptr_eq(
            &library.game_by_key(&key("Turrican")).unwrap(),
            &game
        ));
        let (joined, _) = library.add(
            variant_row(3, stick(3), floppies(1)),
            game_row(99, known, "Turrican II"),
        );
        assert!(Rc::ptr_eq(&joined, &split));
        let (old, _) = library.add(
            variant_row(4, stick(3), floppies(1)),
            game_row(99, key("Turrican"), "Turrican"),
        );
        assert!(Rc::ptr_eq(&old, &game));
    }

    #[test]
    fn a_key_change_merges_into_the_older_game() {
        let turn = Turn::new();
        let library = Library::new(&turn);
        let (game, first) = library.add(
            variant_row(1, stick(1), floppies(2)),
            game_row(1, key("Agony"), "Agony"),
        );
        game.set_play_count(2);
        let (newer, second) = library.add(
            variant_row(2, stick(1), whdload("Games/Agony_v1.lha")),
            game_row(2, key("Agony Preview"), "Agony Preview"),
        );
        newer.set_play_count(3);
        newer.set_favourite(true);
        newer.choose(&second);
        let (log, _subscription) = game_events(&library);

        library.set_key(&second, game_row(1, key("Agony"), "Agony"));
        assert_eq!(game.variants().snapshot(), [first, second.clone()]);
        assert!(
            log.borrow().is_empty(),
            "the empty game leaves at the end of the turn"
        );
        turn.flush();

        assert_eq!(*log.borrow(), [Event::Removed(1, 2)]);
        assert_eq!(ids(&library), [1]);
        assert!(library.game(GameId(2)).is_none());
        assert_eq!(
            (game.play_count(), game.favourite(), game.chosen()),
            (5, true, Some(second))
        );
    }

    #[test]
    fn a_key_change_merges_and_the_older_id_stays() {
        let turn = Turn::new();
        let library = Library::new(&turn);
        let (game, first) = library.add(
            variant_row(1, stick(1), floppies(2)),
            game_row(1, key("Turrican 2"), "Turrican 2"),
        );
        let known = GameKey::Known(KnownId("hol:1535".into()));
        let mut row = game_row(2, known.clone(), "Turrican II: The Final Fight");
        row.metadata_state = MetadataState::Done;
        row.play_count = 4;
        let (newer, second) = library.add(variant_row(2, stick(2), floppies(3)), row.clone());
        let (log, _subscription) = game_events(&library);

        library.set_key(&first, row);
        turn.flush();

        assert_eq!(*log.borrow(), [Event::Removed(1, 2)]);
        assert_eq!(game.key(), known);
        assert_eq!(&*game.title(), "Turrican II: The Final Fight");
        assert_eq!(game.metadata_state(), MetadataState::Done);
        assert_eq!(game.play_count(), 4);
        assert_eq!(game.variants().snapshot(), [first, second]);
        assert!(newer.variants().is_empty());
        assert!(library.game(GameId(2)).is_none());
        assert!(Rc::ptr_eq(&library.variant(VariantId(2)).unwrap().0, &game));
        let (joined, _) = library.add(
            variant_row(3, stick(3), floppies(1)),
            game_row(9, known, "Turrican II"),
        );
        assert!(Rc::ptr_eq(&joined, &game));
    }

    #[test]
    fn the_only_copy_takes_its_game_along() {
        let turn = Turn::new();
        let library = Library::new(&turn);
        let (game, variant) = library.add(
            variant_row(1, stick(1), floppies(2)),
            game_row(3, key("Xenon 2"), "Xenon 2"),
        );
        let (log, _subscription) = game_events(&library);

        // The row is the game itself: it takes the key.
        let known = GameKey::Known(KnownId("hol:2".into()));
        library.set_key(&variant, game_row(3, known.clone(), "Xenon 2"));
        turn.flush();
        assert!(log.borrow().is_empty());
        assert_eq!(game.key(), known);
        let (same, _) = library.add(
            variant_row(2, stick(2), floppies(2)),
            game_row(3, known, "Xenon 2"),
        );
        assert!(Rc::ptr_eq(&same, &game));
        let (other, _) = library.add(
            variant_row(3, stick(2), floppies(2)),
            game_row(4, key("Xenon 2"), "Xenon 2"),
        );
        assert!(!Rc::ptr_eq(&other, &game));

        // A stored game of the key that is older: it comes back and the copy joins it.
        let mut stored = game_row(1, key("Xenon 2 Megablast"), "Xenon 2: Megablast");
        stored.favourite = true;
        let (_, alone) = library.variant(VariantId(3)).unwrap();
        library.set_key(&alone, stored);
        turn.flush();
        assert_eq!(
            *log.borrow(),
            [
                Event::Inserted(1, 4),
                Event::Inserted(2, 1),
                Event::Removed(1, 4)
            ]
        );
        let back = library.game(GameId(1)).unwrap();
        assert_eq!(back.variants().snapshot(), [alone]);
        assert!(back.favourite());
    }

    #[test]
    fn removing_a_source_removes_games_without_variants() {
        let turn = Turn::new();
        let library = Library::new(&turn);
        for n in [1, 2] {
            let source = Source::new(stick(n), SourceKind::Stick, "GAMES".into(), None, None);
            library.sources().push(source);
        }
        let row = |id, title| game_row(id, key(title), title);
        let (both, _) = library.add(variant_row(1, stick(1), floppies(2)), row(1, "Agony"));
        let (_, kept) = library.add(variant_row(2, stick(2), floppies(2)), row(1, "Agony"));
        library.add(variant_row(3, stick(1), floppies(2)), row(2, "Xenon"));
        library.add(variant_row(4, stick(2), floppies(2)), row(3, "Lotus"));
        library.add(variant_row(5, stick(1), floppies(2)), row(4, "Pinball"));
        let (log, _subscription) = game_events(&library);

        library.remove_source(&stick(1));
        assert_eq!(ids(&library), [1, 2, 3, 4], "until the end of the turn");
        turn.flush();

        assert_eq!(*log.borrow(), [Event::Removed(3, 4), Event::Removed(1, 2)]);
        assert_eq!(ids(&library), [1, 3]);
        assert_eq!(both.variants().snapshot(), [kept]);
        assert!(library.variant(VariantId(1)).is_none());
        assert!(library.variant(VariantId(3)).is_none());
        assert!(library.game(GameId(2)).is_none());
        assert!(library.game_by_key(&key("Xenon")).is_none());
        let sources: Vec<SourceId> = library
            .sources()
            .snapshot()
            .iter()
            .map(|source| source.id().clone())
            .collect();
        assert_eq!(sources, [stick(2)]);

        // The key of a game that left is free for a new game.
        let (again, _) = library.add(variant_row(6, stick(2), floppies(1)), row(5, "Xenon"));
        assert_eq!(*again.id(), GameId(5));
    }

    #[test]
    fn a_copy_that_comes_back_in_the_same_turn_keeps_its_game() {
        let turn = Turn::new();
        let library = Library::new(&turn);
        let row = || game_row(1, key("Agony"), "Agony");
        let (game, old) = library.add(variant_row(1, stick(1), floppies(2)), row());
        let (log, _subscription) = game_events(&library);

        library.remove_variant(VariantId(1));
        let (same, rescanned) = library.add(variant_row(1, stick(1), floppies(3)), row());
        turn.flush();
        assert!(Rc::ptr_eq(&same, &game));
        assert!(log.borrow().is_empty());
        assert_eq!(game.variants().snapshot(), slice::from_ref(&rescanned));

        // A copy with the id of one that is here replaces it.
        let (_, replaced) = library.add(variant_row(1, stick(1), floppies(1)), row());
        turn.flush();
        assert_eq!(game.variants().snapshot(), slice::from_ref(&replaced));
        assert!(Rc::ptr_eq(
            &library.variant(VariantId(1)).unwrap().1,
            &replaced
        ));
        assert!(old != rescanned && rescanned != replaced);
        assert!(log.borrow().is_empty());
    }

    #[test]
    fn names_are_shared() {
        let library = Library::new(&Turn::new());
        let mut row = game_row(1, key("Agony"), "Agony");
        row.publisher = Some("Psygnosis".into());
        row.genre = Some(GenreId("shooter".into()));
        row.genres = Arc::from([GenreId("shooter/shmup".into())]);
        let (first, _) = library.add(variant_row(1, stick(1), floppies(1)), row.clone());
        row.id = GameId(2);
        row.key = key("Shadow of the Beast");
        row.developer = Some("Psygnosis".into());
        let (second, _) = library.add(variant_row(2, stick(1), floppies(1)), row);

        let shared = library.shared("Psygnosis");
        assert!(Arc::ptr_eq(&first.publisher().unwrap(), &shared));
        assert!(Arc::ptr_eq(&second.publisher().unwrap(), &shared));
        assert!(Arc::ptr_eq(&second.developer().unwrap(), &shared));
        assert!(Arc::ptr_eq(
            &first.genre().unwrap().0,
            &second.genre().unwrap().0
        ));
        assert!(Arc::ptr_eq(&first.genres()[0].0, &second.genres()[0].0));
    }

    #[test]
    fn a_game_gives_its_row_and_title_key() {
        let library = Library::new(&Turn::new());
        let mut row = game_row(1, key("The Settlers"), "The Settlers");
        row.formats = Arc::from([Format::Floppy]);
        row.favourite = true;
        row.chosen = Some(VariantId(1));
        let (game, _) = library.add(variant_row(1, stick(1), floppies(1)), row.clone());
        assert_eq!(game.row(), row);
        assert_eq!(game.title_key(), TitleKey::of("Settlers, The"));
    }
}
