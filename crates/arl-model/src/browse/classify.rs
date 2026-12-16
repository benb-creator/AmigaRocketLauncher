use std::cmp::Ordering;
use std::rc::Rc;
use std::sync::Arc;

use arl_observable::{List, ObservableVec};

use crate::{
    AmigaModel, CategoryId, CategoryName, ControlDevice, Entry, Game, GameChange, GenreId, Kind,
    Players, Source, SourceId, TreeId, fold_cmp,
};

/// Says under which paths of one tree a game is listed (Strategy, one per tree).
pub trait Classifier {
    /// The paths under which the game is listed in this tree; each with the entry to show there.
    fn place(&self, game: &Rc<Game>) -> Vec<(CategoryPath, Entry)>;
    /// True if this change of a game can move it.
    fn affected_by(&self, change: &GameChange) -> bool;
    /// True if the places follow the copies of a game, so a change of its copies can move it.
    fn follows_copies(&self) -> bool {
        false
    }
    /// The order of two children of one node; flat trees have none.
    fn order(&self, _a: &CategoryName, _b: &CategoryName) -> Ordering {
        Ordering::Equal
    }
}

/// A path from the top of a tree: id and name of each level; empty for the root.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CategoryPath(pub Vec<(CategoryId, CategoryName)>);

impl CategoryPath {
    /// The game itself at the root of a flat tree.
    fn root(game: &Rc<Game>) -> Vec<(CategoryPath, Entry)> {
        vec![(CategoryPath(Vec::new()), Entry::Game(game.clone()))]
    }

    /// One level below the root of `tree`.
    fn single(tree: TreeId, key: &str, name: CategoryName) -> CategoryPath {
        CategoryPath(vec![(tree.category_id(key), name)])
    }
}

/// "All games": every game, without applications, demos and disk magazines.
pub struct AllClassifier;

impl Classifier for AllClassifier {
    fn place(&self, game: &Rc<Game>) -> Vec<(CategoryPath, Entry)> {
        if game.kind() != Kind::Game {
            return Vec::new();
        }
        CategoryPath::root(game)
    }

    fn affected_by(&self, change: &GameChange) -> bool {
        *change == GameChange::Kind
    }
}

/// Games started at least once, of every kind.
pub struct RecentlyPlayedClassifier;

impl Classifier for RecentlyPlayedClassifier {
    fn place(&self, game: &Rc<Game>) -> Vec<(CategoryPath, Entry)> {
        if game.last_played().is_none() {
            return Vec::new();
        }
        CategoryPath::root(game)
    }

    fn affected_by(&self, change: &GameChange) -> bool {
        *change == GameChange::LastPlayed
    }
}

/// Games marked with the star, of every kind.
pub struct FavouritesClassifier;

impl Classifier for FavouritesClassifier {
    fn place(&self, game: &Rc<Game>) -> Vec<(CategoryPath, Entry)> {
        if !game.favourite() {
            return Vec::new();
        }
        CategoryPath::root(game)
    }

    fn affected_by(&self, change: &GameChange) -> bool {
        *change == GameChange::Favourite
    }
}

/// Every game of every kind; its default order puts the newest first.
pub struct RecentlyAddedClassifier;

impl Classifier for RecentlyAddedClassifier {
    fn place(&self, game: &Rc<Game>) -> Vec<(CategoryPath, Entry)> {
        CategoryPath::root(game)
    }

    fn affected_by(&self, _change: &GameChange) -> bool {
        false
    }
}

/// The genre tree of `metadata.md` 3.3: a game under its primary genre only; a game without one
/// under "Genre not known", apart from "Other", which holds the games no genre fits.
pub struct GenreClassifier;

impl GenreClassifier {
    /// The node of games without a genre, after all genres.
    pub const UNKNOWN: &'static str = "unknown";
}

impl Classifier for GenreClassifier {
    fn place(&self, game: &Rc<Game>) -> Vec<(CategoryPath, Entry)> {
        if game.kind() != Kind::Game {
            return Vec::new();
        }
        let genre = game
            .genre()
            .unwrap_or_else(|| GenreId(GenreClassifier::UNKNOWN.into()));
        let ends = genre
            .0
            .match_indices('/')
            .map(|(at, _)| at)
            .chain([genre.0.len()]);
        let path = ends
            .map(|end| {
                let id = if end == genre.0.len() {
                    genre.clone()
                } else {
                    GenreId(genre.0[..end].into())
                };
                (TreeId::Genres.category_id(&id.0), CategoryName::Genre(id))
            })
            .collect();
        vec![(CategoryPath(path), Entry::Game(game.clone()))]
    }

    fn affected_by(&self, change: &GameChange) -> bool {
        matches!(change, GameChange::Genre | GameChange::Kind)
    }

    /// The order of the tree; genres it does not know follow, by id.
    fn order(&self, a: &CategoryName, b: &CategoryName) -> Ordering {
        /// The genre ids of `metadata.md` 3.3 and 3.4 in the order of the tree, depth first.
        const ORDER: [&str; 69] = [
            "platform",
            "platform/jump-and-run",
            "platform/action",
            "platform/puzzle",
            "platform/single-screen",
            "platform/cinematic",
            "shooter",
            "shooter/shmup",
            "shooter/shmup/horizontal",
            "shooter/shmup/vertical",
            "shooter/shmup/other",
            "shooter/run-and-gun",
            "shooter/top-down",
            "shooter/first-person",
            "shooter/gallery",
            "fighting",
            "fighting/beat-em-up",
            "fighting/one-on-one",
            "arcade",
            "arcade/bat-and-ball",
            "arcade/maze",
            "arcade/single-screen",
            "arcade/pinball",
            "arcade/action",
            "action-adventure",
            "adventure",
            "adventure/point-and-click",
            "adventure/text",
            "adventure/other",
            "rpg",
            "rpg/dungeon",
            "rpg/party",
            "rpg/action",
            "strategy",
            "strategy/real-time",
            "strategy/turn-based",
            "strategy/wargames",
            "strategy/economy",
            "strategy/tactics",
            "simulation",
            "simulation/flight",
            "simulation/vehicles",
            "simulation/life",
            "racing",
            "racing/behind-view",
            "racing/top-down",
            "racing/motorbikes",
            "racing/vehicular-combat",
            "sports",
            "sports/football",
            "sports/football/action",
            "sports/football/management",
            "sports/team",
            "sports/golf-cue-target",
            "sports/racket",
            "sports/combat",
            "sports/multi-event",
            "sports/other",
            "puzzle",
            "puzzle/falling-blocks",
            "puzzle/action",
            "puzzle/logic",
            "puzzle/word-quiz",
            "board",
            "board/board",
            "board/cards-casino",
            "educational",
            "other",
            GenreClassifier::UNKNOWN,
        ];
        let (CategoryName::Genre(a), CategoryName::Genre(b)) = (a, b) else {
            return Ordering::Equal;
        };
        let rank = |genre: &GenreId| ORDER.iter().position(|id| **id == *genre.0);
        let (ra, rb) = (rank(a), rank(b));
        (ra.is_none(), ra)
            .cmp(&(rb.is_none(), rb))
            .then_with(|| a.cmp(b))
    }
}

/// Every copy where it lies: source › folder › sub-folder ….
pub struct FolderClassifier {
    sources: Rc<ObservableVec<Rc<Source>>>,
}

impl FolderClassifier {
    pub fn new(sources: &Rc<ObservableVec<Rc<Source>>>) -> FolderClassifier {
        FolderClassifier {
            sources: sources.clone(),
        }
    }

    /// The source's part of a category id.
    fn key(source: &SourceId) -> String {
        match source {
            SourceId::Device => "device".into(),
            SourceId::Stick(id) => format!("stick-{id}"),
            SourceId::Online(key) => format!("online-{}", key.0),
        }
    }

    /// This device, then the sticks, then the online sources; each by name.
    fn source_order(&self, a: &SourceId, b: &SourceId) -> Ordering {
        let rank = |source: &SourceId| match source {
            SourceId::Device => 0,
            SourceId::Stick(_) => 1,
            SourceId::Online(_) => 2,
        };
        let sources = self.sources.snapshot();
        let name = |id: &SourceId| {
            sources
                .iter()
                .find(|source| source.id() == id)
                .map_or_else(|| Arc::from(""), |source| source.name())
        };
        rank(a)
            .cmp(&rank(b))
            .then_with(|| fold_cmp(&name(a), &name(b)))
            .then_with(|| Self::key(a).cmp(&Self::key(b)))
    }
}

impl Classifier for FolderClassifier {
    fn place(&self, game: &Rc<Game>) -> Vec<(CategoryPath, Entry)> {
        let variants = game.variants().snapshot();
        variants
            .into_iter()
            .map(|variant| {
                let source = variant.source();
                let mut id = format!("{}:{}", TreeId::Folders.key(), Self::key(source));
                let mut path = vec![(
                    CategoryId(id.as_str().into()),
                    CategoryName::Source(source.clone()),
                )];
                let folder = variant.folder();
                let parts = folder.as_str().split('/').zip(folder.folded().split('/'));
                for (name, folded) in parts.filter(|(name, _)| !name.is_empty()) {
                    id.push('/');
                    id.push_str(folded);
                    path.push((
                        CategoryId(id.as_str().into()),
                        CategoryName::Text(name.into()),
                    ));
                }
                (CategoryPath(path), Entry::Copy(game.clone(), variant))
            })
            .collect()
    }

    fn affected_by(&self, _change: &GameChange) -> bool {
        false
    }

    fn follows_copies(&self) -> bool {
        true
    }

    fn order(&self, a: &CategoryName, b: &CategoryName) -> Ordering {
        match (a, b) {
            (CategoryName::Source(a), CategoryName::Source(b)) => self.source_order(a, b),
            (CategoryName::Text(a), CategoryName::Text(b)) => fold_cmp(a, b).then_with(|| a.cmp(b)),
            _ => Ordering::Equal,
        }
    }
}

/// Decade › year.
pub struct YearClassifier;

impl Classifier for YearClassifier {
    fn place(&self, game: &Rc<Game>) -> Vec<(CategoryPath, Entry)> {
        let Some(year) = game.year().filter(|_| game.kind() == Kind::Game) else {
            return Vec::new();
        };
        let decade = year.0 - year.0 % 10;
        let path = vec![
            (
                TreeId::Years.category_id(&decade.to_string()),
                CategoryName::Decade(decade),
            ),
            (
                TreeId::Years.category_id(&format!("{decade}/{}", year.0)),
                CategoryName::Year(year),
            ),
        ];
        vec![(CategoryPath(path), Entry::Game(game.clone()))]
    }

    fn affected_by(&self, change: &GameChange) -> bool {
        matches!(change, GameChange::Year | GameChange::Kind)
    }

    fn order(&self, a: &CategoryName, b: &CategoryName) -> Ordering {
        match (a, b) {
            (CategoryName::Decade(a), CategoryName::Decade(b)) => a.cmp(b),
            (CategoryName::Year(a), CategoryName::Year(b)) => a.cmp(b),
            _ => Ordering::Equal,
        }
    }
}

/// One node per publisher, A–Z; names that differ only in case are one publisher.
pub struct PublisherClassifier;

impl Classifier for PublisherClassifier {
    fn place(&self, game: &Rc<Game>) -> Vec<(CategoryPath, Entry)> {
        let publisher = game.publisher();
        let Some(name) = publisher.filter(|name| !name.trim().is_empty()) else {
            return Vec::new();
        };
        if game.kind() != Kind::Game {
            return Vec::new();
        }
        let id = TreeId::Publishers.category_id(&name.trim().to_lowercase());
        let path = CategoryPath(vec![(id, CategoryName::Text(name))]);
        vec![(path, Entry::Game(game.clone()))]
    }

    fn affected_by(&self, change: &GameChange) -> bool {
        matches!(change, GameChange::Publisher | GameChange::Kind)
    }

    fn order(&self, a: &CategoryName, b: &CategoryName) -> Ordering {
        let (CategoryName::Text(a), CategoryName::Text(b)) = (a, b) else {
            return Ordering::Equal;
        };
        fold_cmp(a, b).then_with(|| a.cmp(b))
    }
}

/// 1 player, 2 together, 2 in turns, 3 and more.
pub struct PlayersClassifier;

impl PlayersClassifier {
    fn rank(players: Players) -> usize {
        match players {
            Players::One => 0,
            Players::TwoTogether => 1,
            Players::TwoInTurns => 2,
            Players::ThreeOrMore => 3,
        }
    }
}

impl Classifier for PlayersClassifier {
    fn place(&self, game: &Rc<Game>) -> Vec<(CategoryPath, Entry)> {
        let Some(players) = game.players().filter(|_| game.kind() == Kind::Game) else {
            return Vec::new();
        };
        let key = ["one", "two-together", "two-in-turns", "three-or-more"][Self::rank(players)];
        let path = CategoryPath::single(TreeId::Players, key, CategoryName::Players(players));
        vec![(path, Entry::Game(game.clone()))]
    }

    fn affected_by(&self, change: &GameChange) -> bool {
        matches!(change, GameChange::Players | GameChange::Kind)
    }

    fn order(&self, a: &CategoryName, b: &CategoryName) -> Ordering {
        let (CategoryName::Players(a), CategoryName::Players(b)) = (a, b) else {
            return Ordering::Equal;
        };
        Self::rank(*a).cmp(&Self::rank(*b))
    }
}

/// A500 (OCS/ECS), A1200 (AGA), CD32, CDTV: the models of a game mapped to these four.
pub struct ModelClassifier;

impl ModelClassifier {
    /// The node of a model and its place among the four.
    fn node(model: AmigaModel) -> (AmigaModel, usize, &'static str) {
        match model {
            AmigaModel::A500 | AmigaModel::A500Plus | AmigaModel::A600 => {
                (AmigaModel::A500, 0, "a500")
            }
            AmigaModel::A1200 | AmigaModel::A4000 => (AmigaModel::A1200, 1, "a1200"),
            AmigaModel::Cd32 => (AmigaModel::Cd32, 2, "cd32"),
            AmigaModel::Cdtv => (AmigaModel::Cdtv, 3, "cdtv"),
        }
    }
}

impl Classifier for ModelClassifier {
    fn place(&self, game: &Rc<Game>) -> Vec<(CategoryPath, Entry)> {
        if game.kind() != Kind::Game {
            return Vec::new();
        }
        let mut nodes: Vec<_> = game
            .models()
            .iter()
            .map(|&model| Self::node(model))
            .collect();
        nodes.sort_by_key(|&(_, rank, _)| rank);
        nodes.dedup();
        nodes
            .into_iter()
            .map(|(model, _, key)| {
                let path =
                    CategoryPath::single(TreeId::AmigaModel, key, CategoryName::Model(model));
                (path, Entry::Game(game.clone()))
            })
            .collect()
    }

    fn affected_by(&self, change: &GameChange) -> bool {
        matches!(change, GameChange::Models | GameChange::Kind)
    }

    fn order(&self, a: &CategoryName, b: &CategoryName) -> Ordering {
        let (CategoryName::Model(a), CategoryName::Model(b)) = (a, b) else {
            return Ordering::Equal;
        };
        Self::node(*a).1.cmp(&Self::node(*b).1)
    }
}

/// Joystick (also the CD32 pad), mouse, keyboard, light gun.
pub struct ControlsClassifier;

impl ControlsClassifier {
    fn node(control: ControlDevice) -> (ControlDevice, usize, &'static str) {
        match control {
            ControlDevice::Joystick | ControlDevice::Cd32Pad => {
                (ControlDevice::Joystick, 0, "joystick")
            }
            ControlDevice::Mouse => (ControlDevice::Mouse, 1, "mouse"),
            ControlDevice::Keyboard => (ControlDevice::Keyboard, 2, "keyboard"),
            ControlDevice::LightGun => (ControlDevice::LightGun, 3, "light-gun"),
        }
    }
}

impl Classifier for ControlsClassifier {
    fn place(&self, game: &Rc<Game>) -> Vec<(CategoryPath, Entry)> {
        if game.kind() != Kind::Game {
            return Vec::new();
        }
        let controls = game.controls();
        let mut nodes: Vec<_> = controls
            .iter()
            .map(|&control| Self::node(control))
            .collect();
        nodes.sort_by_key(|&(_, rank, _)| rank);
        nodes.dedup();
        nodes
            .into_iter()
            .map(|(control, _, key)| {
                let name = CategoryName::Control(control);
                let path = CategoryPath::single(TreeId::Controls, key, name);
                (path, Entry::Game(game.clone()))
            })
            .collect()
    }

    fn affected_by(&self, change: &GameChange) -> bool {
        matches!(change, GameChange::Controls | GameChange::Kind)
    }

    fn order(&self, a: &CategoryName, b: &CategoryName) -> Ordering {
        let (CategoryName::Control(a), CategoryName::Control(b)) = (a, b) else {
            return Ordering::Equal;
        };
        Self::node(*a).1.cmp(&Self::node(*b).1)
    }
}

/// One node per language, by code.
pub struct LanguageClassifier;

impl Classifier for LanguageClassifier {
    fn place(&self, game: &Rc<Game>) -> Vec<(CategoryPath, Entry)> {
        if game.kind() != Kind::Game {
            return Vec::new();
        }
        let mut languages = game.languages().to_vec();
        languages.sort();
        languages.dedup();
        languages
            .into_iter()
            .map(|language| {
                let key = language.to_string();
                let name = CategoryName::Language(language);
                let path = CategoryPath::single(TreeId::Languages, &key, name);
                (path, Entry::Game(game.clone()))
            })
            .collect()
    }

    fn affected_by(&self, change: &GameChange) -> bool {
        matches!(change, GameChange::Languages | GameChange::Kind)
    }

    fn order(&self, a: &CategoryName, b: &CategoryName) -> Ordering {
        let (CategoryName::Language(a), CategoryName::Language(b)) = (a, b) else {
            return Ordering::Equal;
        };
        a.cmp(b)
    }
}

/// Applications, demos, disk magazines: the kinds that are kept out of the game trees.
pub struct KindClassifier;

impl KindClassifier {
    fn rank(kind: Kind) -> (usize, &'static str) {
        match kind {
            Kind::Game => (0, "game"),
            Kind::Application => (1, "application"),
            Kind::Demo => (2, "demo"),
            Kind::DiskMagazine => (3, "disk-magazine"),
        }
    }
}

impl Classifier for KindClassifier {
    fn place(&self, game: &Rc<Game>) -> Vec<(CategoryPath, Entry)> {
        let kind = game.kind();
        if kind == Kind::Game {
            return Vec::new();
        }
        let path = CategoryPath::single(
            TreeId::AppsAndDemos,
            Self::rank(kind).1,
            CategoryName::Kind(kind),
        );
        vec![(path, Entry::Game(game.clone()))]
    }

    fn affected_by(&self, change: &GameChange) -> bool {
        *change == GameChange::Kind
    }

    fn order(&self, a: &CategoryName, b: &CategoryName) -> Ordering {
        let (CategoryName::Kind(a), CategoryName::Kind(b)) = (a, b) else {
            return Ordering::Equal;
        };
        Self::rank(*a).cmp(&Self::rank(*b))
    }
}

#[cfg(test)]
mod tests {
    use arl_observable::Turn;

    use super::*;
    use crate::library::tests::{game_row, key, online, stick, variant_row};
    use crate::value::sample::whdload;
    use crate::{GameRow, Language, Library, SourceKind, Year};

    fn game(edit: impl FnOnce(&mut GameRow)) -> Rc<Game> {
        let mut row = game_row(1, key("Agony"), "Agony");
        edit(&mut row);
        Game::new(row)
    }

    /// The ids of the paths, each as "id > id > …".
    fn paths(classifier: &dyn Classifier, game: &Rc<Game>) -> Vec<String> {
        classifier
            .place(game)
            .iter()
            .map(|(path, _)| {
                path.0
                    .iter()
                    .map(|(id, _)| &*id.0)
                    .collect::<Vec<_>>()
                    .join(" > ")
            })
            .collect()
    }

    #[test]
    fn a_game_is_under_its_primary_genre() {
        let shmup = game(|row| row.genre = Some(GenreId("shooter/shmup/horizontal".into())));
        assert_eq!(
            paths(&GenreClassifier, &shmup),
            ["genre:shooter > genre:shooter/shmup > genre:shooter/shmup/horizontal"]
        );
        let (path, _) = &GenreClassifier.place(&shmup)[0];
        assert_eq!(
            path.0[1].1,
            CategoryName::Genre(GenreId("shooter/shmup".into()))
        );
        assert_eq!(
            paths(&GenreClassifier, &game(|_| {})),
            ["genre:unknown"],
            "no genre is not Other"
        );
        assert!(paths(&GenreClassifier, &game(|row| row.kind = Kind::Demo)).is_empty());
        assert!(GenreClassifier.affected_by(&GameChange::Genre));
        assert!(
            !GenreClassifier.affected_by(&GameChange::Genres),
            "secondary genres are for filters"
        );

        let name = |id: &str| CategoryName::Genre(GenreId(id.into()));
        let order = |a: &str, b: &str| GenreClassifier.order(&name(a), &name(b));
        assert_eq!(order("platform", "shooter"), Ordering::Less);
        assert_eq!(order("other", "educational"), Ordering::Greater);
        assert_eq!(order("unknown", "other"), Ordering::Greater);
        assert_eq!(
            order("made-up", "unknown"),
            Ordering::Greater,
            "genres the tree does not know last"
        );
        assert_eq!(
            order("sports/football/action", "sports/football/management"),
            Ordering::Less
        );
    }

    #[test]
    fn years_publishers_and_lists() {
        let game = game(|row| {
            row.year = Some(Year(1991));
            row.publisher = Some("Psygnosis".into());
            row.models = Arc::from([
                AmigaModel::A600,
                AmigaModel::A500Plus,
                AmigaModel::A4000,
                AmigaModel::Cd32,
            ]);
            row.controls = Arc::from([
                ControlDevice::Cd32Pad,
                ControlDevice::Joystick,
                ControlDevice::Mouse,
            ]);
            row.languages = Arc::from([Language(*b"de"), Language(*b"en"), Language(*b"de")]);
            row.players = Some(Players::TwoInTurns);
        });
        assert_eq!(
            paths(&YearClassifier, &game),
            ["year:1990 > year:1990/1991"]
        );
        assert_eq!(paths(&PublisherClassifier, &game), ["publisher:psygnosis"]);
        assert_eq!(
            paths(&ModelClassifier, &game),
            ["model:a500", "model:a1200", "model:cd32"]
        );
        assert_eq!(
            paths(&ControlsClassifier, &game),
            ["controls:joystick", "controls:mouse"]
        );
        assert_eq!(
            paths(&LanguageClassifier, &game),
            ["language:de", "language:en"]
        );
        assert_eq!(paths(&PlayersClassifier, &game), ["players:two-in-turns"]);
        assert!(paths(&KindClassifier, &game).is_empty());

        let order = |a: AmigaModel, b: AmigaModel| {
            ModelClassifier.order(&CategoryName::Model(a), &CategoryName::Model(b))
        };
        assert_eq!(
            order(AmigaModel::Cdtv, AmigaModel::A1200),
            Ordering::Greater
        );
        let text = |name: &str| CategoryName::Text(name.into());
        assert_eq!(
            PublisherClassifier.order(&text("ocean"), &text("Psygnosis")),
            Ordering::Less
        );
    }

    #[test]
    fn flat_trees_and_kinds() {
        let demo = game(|row| {
            row.kind = Kind::Demo;
            row.favourite = true;
            row.last_played = Some(crate::Timestamp(5));
        });
        assert!(AllClassifier.place(&demo).is_empty());
        for classifier in [
            &RecentlyPlayedClassifier as &dyn Classifier,
            &FavouritesClassifier,
            &RecentlyAddedClassifier,
        ] {
            assert_eq!(paths(classifier, &demo), [""], "at the root");
        }
        assert_eq!(paths(&KindClassifier, &demo), ["kind:demo"]);
        assert!(RecentlyPlayedClassifier.place(&game(|_| {})).is_empty());
    }

    #[test]
    fn every_copy_where_it_lies() {
        let library = Library::new(&Turn::new());
        for (id, kind, name) in [
            (online(), SourceKind::Online, "Aminet"),
            (stick(2), SourceKind::Stick, "beta"),
            (stick(1), SourceKind::Stick, "Alpha"),
            (SourceId::Device, SourceKind::Device, "Computer"),
        ] {
            library
                .sources()
                .push(Source::new(id, kind, name.into(), None, None));
        }
        let row = || game_row(1, key("Agony"), "Agony");
        let (game, _) = library.add(
            variant_row(1, stick(1), whdload("Games/Action/Agony.lha")),
            row(),
        );
        library.add(variant_row(2, online(), whdload("Agony.lha")), row());
        let folders = FolderClassifier::new(library.sources());
        let first = format!("folder:stick-{}", crate::StickId([1; 16]));
        assert_eq!(
            paths(&folders, &game),
            [
                format!("{first} > {first}/games > {first}/games/action"),
                "folder:online-aminet".into()
            ]
        );
        let places = folders.place(&game);
        assert_eq!(places[0].0.0[2].1, CategoryName::Text("Action".into()));
        assert!(matches!(&places[1].1, Entry::Copy(_, variant) if *variant.source() == online()));
        assert!(folders.follows_copies());

        let mut names: Vec<CategoryName> = [online(), stick(2), SourceId::Device, stick(1)]
            .into_iter()
            .map(CategoryName::Source)
            .collect();
        names.sort_by(|a, b| folders.order(a, b));
        let ids: Vec<SourceId> = names
            .into_iter()
            .map(|name| match name {
                CategoryName::Source(id) => id,
                _ => unreachable!(),
            })
            .collect();
        assert_eq!(ids, [SourceId::Device, stick(1), stick(2), online()]);
    }
}
