use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::mem;
use std::rc::{Rc, Weak};

use arl_observable::{List, Notifier, ObservableVec, Turn, TurnKey, Value};
use serde::{Deserialize, Serialize};

use crate::{
    AllClassifier, Category, CategoryId, CategoryName, CategoryPath, Classifier,
    ControlsClassifier, Entry, FavouritesClassifier, FolderClassifier, Game, GameChange, GameId,
    GenreClassifier, KindClassifier, LanguageClassifier, ModelClassifier, PlayersClassifier,
    PublisherClassifier, RecentlyAddedClassifier, RecentlyPlayedClassifier, SortOrder, Source,
    Verdict, YearClassifier,
};

/// One of the 13 trees of the Browse-by panel; the UI takes its name and icon from the id.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TreeId {
    #[default]
    All,
    RecentlyPlayed,
    Favourites,
    RecentlyAdded,
    Genres,
    Folders,
    Years,
    Publishers,
    Players,
    AmigaModel,
    Controls,
    Languages,
    AppsAndDemos,
}

impl TreeId {
    /// The trees with a tab, in the order of use (user, 2026-12-16): the Library's top bar and the
    /// stick catalog of the THEA1200 front end both show these; the last ones give way first in a
    /// narrow window.
    pub const TABS: [TreeId; 5] = [
        TreeId::RecentlyPlayed,
        TreeId::Favourites,
        TreeId::Genres,
        TreeId::Folders,
        TreeId::All,
    ];

    /// The trees in the order of the Browse-by panel.
    pub fn all() -> &'static [TreeId] {
        &[
            TreeId::All,
            TreeId::RecentlyPlayed,
            TreeId::Favourites,
            TreeId::RecentlyAdded,
            TreeId::Genres,
            TreeId::Folders,
            TreeId::Years,
            TreeId::Publishers,
            TreeId::Players,
            TreeId::AmigaModel,
            TreeId::Controls,
            TreeId::Languages,
            TreeId::AppsAndDemos,
        ]
    }

    /// The classifier that places games in this tree (Factory); the folders tree names the copies'
    /// places by `sources`.
    pub fn classifier(self, sources: &Rc<ObservableVec<Rc<Source>>>) -> Box<dyn Classifier> {
        match self {
            TreeId::All => Box::new(AllClassifier),
            TreeId::RecentlyPlayed => Box::new(RecentlyPlayedClassifier),
            TreeId::Favourites => Box::new(FavouritesClassifier),
            TreeId::RecentlyAdded => Box::new(RecentlyAddedClassifier),
            TreeId::Genres => Box::new(GenreClassifier),
            TreeId::Folders => Box::new(FolderClassifier::new(sources)),
            TreeId::Years => Box::new(YearClassifier),
            TreeId::Publishers => Box::new(PublisherClassifier),
            TreeId::Players => Box::new(PlayersClassifier),
            TreeId::AmigaModel => Box::new(ModelClassifier),
            TreeId::Controls => Box::new(ControlsClassifier),
            TreeId::Languages => Box::new(LanguageClassifier),
            TreeId::AppsAndDemos => Box::new(KindClassifier),
        }
    }

    /// The order a tree shows until the user picks another.
    pub fn default_sort(self) -> SortOrder {
        match self {
            TreeId::RecentlyPlayed => SortOrder::RecentlyPlayed,
            TreeId::RecentlyAdded => SortOrder::RecentlyAdded,
            _ => SortOrder::TitleAz,
        }
    }

    /// True for the trees without levels: their games are at the root.
    pub fn is_flat(self) -> bool {
        matches!(
            self,
            TreeId::All | TreeId::RecentlyPlayed | TreeId::Favourites | TreeId::RecentlyAdded
        )
    }

    /// The first part of the ids of this tree's categories.
    pub(crate) fn key(self) -> &'static str {
        match self {
            TreeId::All => "all",
            TreeId::RecentlyPlayed => "played",
            TreeId::Favourites => "favourites",
            TreeId::RecentlyAdded => "added",
            TreeId::Genres => "genre",
            TreeId::Folders => "folder",
            TreeId::Years => "year",
            TreeId::Publishers => "publisher",
            TreeId::Players => "players",
            TreeId::AmigaModel => "model",
            TreeId::Controls => "controls",
            TreeId::Languages => "language",
            TreeId::AppsAndDemos => "kind",
        }
    }

    /// The id of the category at `path` in this tree: "genre:shooter/shmup"; "genre:" is the root.
    pub(crate) fn category_id(self, path: &str) -> CategoryId {
        CategoryId(format!("{}:{path}", self.key()).into())
    }
}

/// One tree over all games of the library, kept up to date step by step.
///
/// Nodes are made when a game first needs them and stay for the life of the tree; without visible
/// games they are hidden. So a category the browser shows keeps working when its games leave and
/// come back (a stick pulled and put in again).
pub struct CategoryTree {
    id: TreeId,
    /// Visible games in the tree.
    count: Value<u32>,
    root: Rc<Category>,
    classifier: Box<dyn Classifier>,
    nodes: RefCell<HashMap<CategoryId, Rc<Category>>>,
    /// Where each game of the library is listed; empty for a game this tree does not list.
    placed: RefCell<HashMap<GameId, Rc<[Place]>>>,
    /// Nodes whose count or mosaic changed in this turn.
    dirty: RefCell<Vec<Rc<Category>>>,
    placements: Notifier<Placement>,
    turn: Rc<Turn>,
    this: Weak<CategoryTree>,
}

/// One entry of a game at one node.
struct Place {
    node: Rc<Category>,
    entry: Entry,
    shown: Cell<bool>,
}

/// An entry added to or removed from a node.
#[derive(Debug)]
pub(crate) enum Placement {
    Added(Rc<Category>, Entry),
    Removed(Rc<Category>, Entry),
}

impl CategoryTree {
    /// An empty tree with the classifier of `id` (Factory).
    pub(crate) fn new(
        id: TreeId,
        sources: &Rc<ObservableVec<Rc<Source>>>,
        turn: &Rc<Turn>,
    ) -> Rc<CategoryTree> {
        let classifier = id.classifier(sources);
        let root = Category::new(
            id.category_id(""),
            CategoryName::Tree(id),
            None,
            !id.is_flat(),
        );
        let nodes = HashMap::from([(root.id().clone(), root.clone())]);
        Rc::new_cyclic(|this| CategoryTree {
            id,
            count: Value::new(0),
            root,
            classifier,
            nodes: RefCell::new(nodes),
            placed: RefCell::new(HashMap::new()),
            dirty: RefCell::new(Vec::new()),
            placements: Notifier::new(),
            turn: turn.clone(),
            this: this.clone(),
        })
    }

    pub fn id(&self) -> TreeId {
        self.id
    }

    pub fn count(&self) -> &Value<u32> {
        &self.count
    }

    pub fn root(&self) -> &Rc<Category> {
        &self.root
    }

    /// The node with this id, if a game has needed it.
    pub fn node(&self, id: &CategoryId) -> Option<Rc<Category>> {
        self.nodes.borrow().get(id).cloned()
    }

    /// True if the category is a node of this tree.
    pub fn contains(&self, category: &Category) -> bool {
        category.is_within(&self.root)
    }

    /// The nodes the game is listed at, each with its entry there.
    pub(crate) fn places(&self, game: &Game) -> Vec<(Rc<Category>, Entry)> {
        let places = self.placed.borrow().get(game.id()).cloned();
        places.map_or_else(Vec::new, |places| {
            places
                .iter()
                .map(|place| (place.node.clone(), place.entry.clone()))
                .collect()
        })
    }

    /// Entries added to and removed from nodes.
    pub(crate) fn placements(&self) -> &Notifier<Placement> {
        &self.placements
    }

    /// Lists a game of the library.
    pub(crate) fn add(&self, game: &Rc<Game>, verdict: Verdict) {
        let places = self.resolve(game);
        for place in &places {
            self.attach(place);
        }
        self.settle(game, Vec::new(), places.into(), verdict, false);
    }

    /// Takes away a game that left the library.
    pub(crate) fn remove(&self, game: &Rc<Game>) {
        let Some(places) = self.placed.borrow_mut().remove(game.id()) else {
            return;
        };
        for node in Self::covered(&places) {
            node.uncover(game);
            self.mark(&node);
        }
        for place in places.iter() {
            self.detach(place);
        }
    }

    /// Follows a change of the game (`None`: its copies changed): lists it again where the change
    /// can move it, ranks it again for the mosaics, tests its visibility again.
    pub(crate) fn update(&self, game: &Rc<Game>, change: Option<&GameChange>, verdict: Verdict) {
        let replace = change.map_or(self.classifier.follows_copies(), |change| {
            self.classifier.affected_by(change)
        });
        let rerank = matches!(change, Some(GameChange::Rating | GameChange::Cover));
        if !replace && !rerank {
            self.refresh(game, verdict);
            return;
        }
        let Some(places) = self.placed.borrow().get(game.id()).cloned() else {
            return;
        };
        let old = Self::covered(&places);
        if !replace {
            self.settle(game, old, places, verdict, rerank);
            return;
        }
        let wanted = self.resolve(game);
        let mut kept: Vec<Place> = Vec::new();
        for place in places.iter() {
            if wanted.iter().any(|other| other.is(place)) {
                kept.push(Place {
                    node: place.node.clone(),
                    entry: place.entry.clone(),
                    shown: place.shown.clone(),
                });
            } else {
                self.detach(place);
            }
        }
        for place in wanted {
            if !kept.iter().any(|other| other.is(&place)) {
                self.attach(&place);
                kept.push(place);
            }
        }
        self.settle(game, old, kept.into(), verdict, rerank);
    }

    /// Tests the visibility of the game's entries again and counts the difference.
    pub(crate) fn refresh(&self, game: &Rc<Game>, verdict: Verdict) {
        let Some(places) = self.placed.borrow().get(game.id()).cloned() else {
            return;
        };
        if places
            .iter()
            .all(|place| place.shown.get() == verdict.shows(&place.entry))
        {
            return;
        }
        // Most trees list a game once: its nodes are the path up from there.
        if let [place] = &*places {
            let shown = verdict.shows(&place.entry);
            place.shown.set(shown);
            let mut node = Some(place.node.clone());
            while let Some(current) = node {
                if shown {
                    current.cover(game);
                } else {
                    current.uncover(game);
                }
                self.mark(&current);
                node = current.parent();
            }
            return;
        }
        let old = Self::covered(&places);
        for place in places.iter() {
            place.shown.set(verdict.shows(&place.entry));
        }
        self.count_difference(game, &old, &Self::covered(&places), false);
    }

    /// Publishes the counts and mosaics that changed in this turn.
    fn flush(&self) {
        let dirty = mem::take(&mut *self.dirty.borrow_mut());
        for node in dirty {
            if node.needs_rescan() {
                node.rescan(self.shown_below(&node));
            }
            if node.publish()
                && let Some(parent) = node.parent()
            {
                parent.all_children().notify_changed(&node);
            }
        }
        self.count.set(self.root.count().get());
    }

    /// The games with a visible entry at or below the node, possibly more than once.
    fn shown_below(&self, node: &Rc<Category>) -> Vec<Rc<Game>> {
        let placed = self.placed.borrow();
        let mut games = Vec::new();
        let mut nodes = vec![node.clone()];
        while let Some(node) = nodes.pop() {
            nodes.extend(node.all_children().snapshot());
            for entry in node.entries().snapshot() {
                let Some(game) = entry.game() else {
                    continue;
                };
                let shown = placed.get(game.id()).is_some_and(|places| {
                    places.iter().any(|place| {
                        place.shown.get() && Rc::ptr_eq(&place.node, &node) && place.entry == entry
                    })
                });
                if shown {
                    games.push(game.clone());
                }
            }
        }
        games
    }

    /// Sets the visibility of the places, counts the difference to the nodes covered before, and
    /// keeps the places.
    fn settle(
        &self,
        game: &Rc<Game>,
        old: Vec<Rc<Category>>,
        places: Rc<[Place]>,
        verdict: Verdict,
        rerank: bool,
    ) {
        for place in places.iter() {
            place.shown.set(verdict.shows(&place.entry));
        }
        let new = Self::covered(&places);
        self.placed.borrow_mut().insert(*game.id(), places);
        self.count_difference(game, &old, &new, rerank);
    }

    fn count_difference(
        &self,
        game: &Rc<Game>,
        old: &[Rc<Category>],
        new: &[Rc<Category>],
        rerank: bool,
    ) {
        let has = |nodes: &[Rc<Category>], node: &Rc<Category>| {
            nodes.iter().any(|other| Rc::ptr_eq(other, node))
        };
        for node in old {
            if !has(new, node) {
                node.uncover(game);
            } else if rerank {
                node.rerank(game);
            } else {
                continue;
            }
            self.mark(node);
        }
        for node in new.iter().filter(|node| !has(old, node)) {
            node.cover(game);
            self.mark(node);
        }
    }

    /// The nodes with a visible entry of the game at or below them, each once.
    fn covered(places: &[Place]) -> Vec<Rc<Category>> {
        let mut nodes: Vec<Rc<Category>> = Vec::new();
        for place in places.iter().filter(|place| place.shown.get()) {
            let mut node = Some(place.node.clone());
            while let Some(current) = node {
                // Its parents are in the list already.
                if nodes.iter().any(|other| Rc::ptr_eq(other, &current)) {
                    break;
                }
                node = current.parent();
                nodes.push(current);
            }
        }
        nodes
    }

    /// The places the classifier gives the game, with their nodes made where needed.
    fn resolve(&self, game: &Rc<Game>) -> Vec<Place> {
        let mut places: Vec<Place> = Vec::new();
        for (path, entry) in self.classifier.place(game) {
            let place = Place {
                node: self.node_at(&path),
                entry,
                shown: Cell::new(false),
            };
            if !places.iter().any(|other| other.is(&place)) {
                places.push(place);
            }
        }
        places
    }

    fn node_at(&self, path: &CategoryPath) -> Rc<Category> {
        let mut node = self.root.clone();
        for (id, name) in &path.0 {
            let found = self.nodes.borrow().get(id).cloned();
            node = match found {
                Some(child) => child,
                None => {
                    let order = |a: &CategoryName, b: &CategoryName| self.classifier.order(a, b);
                    let child = node.add_child(id.clone(), name.clone(), &order);
                    self.nodes.borrow_mut().insert(id.clone(), child.clone());
                    child
                }
            };
        }
        node
    }

    fn attach(&self, place: &Place) {
        place.node.entries().push(place.entry.clone());
        self.placements
            .emit(Placement::Added(place.node.clone(), place.entry.clone()));
    }

    fn detach(&self, place: &Place) {
        place.node.entries().remove(&place.entry);
        self.placements
            .emit(Placement::Removed(place.node.clone(), place.entry.clone()));
    }

    /// Notes the node for publishing at the end of the turn.
    fn mark(&self, node: &Rc<Category>) {
        if !node.mark() {
            return;
        }
        let first = {
            let mut dirty = self.dirty.borrow_mut();
            dirty.push(node.clone());
            dirty.len() == 1
        };
        if first {
            let this = self.this.clone();
            self.turn.defer(TurnKey::new(self, 0), move || {
                if let Some(tree) = this.upgrade() {
                    tree.flush();
                }
            });
        }
    }
}

#[cfg(test)]
impl CategoryTree {
    /// Asserts that every node holds what a count from scratch over `games` gives: entries, count,
    /// mosaic, visible children in the tree's order.
    pub(crate) fn assert_recounted(&self, games: &[Rc<Game>], visibility: &crate::Visibility) {
        use std::collections::HashSet;

        use crate::EntryId;

        let mut below: HashMap<CategoryId, HashSet<GameId>> = HashMap::new();
        let mut at: HashMap<CategoryId, Vec<EntryId>> = HashMap::new();
        for game in games {
            for (path, entry) in self.classifier.place(game) {
                let ids: Vec<CategoryId> = [self.root.id().clone()]
                    .into_iter()
                    .chain(path.0.into_iter().map(|(id, _)| id))
                    .collect();
                at.entry(ids.last().unwrap().clone())
                    .or_default()
                    .push(entry.id());
                if visibility.shows(&entry) {
                    for id in ids {
                        below.entry(id).or_default().insert(*game.id());
                    }
                }
            }
        }
        let by_id: HashMap<GameId, Rc<Game>> = games
            .iter()
            .map(|game| (*game.id(), game.clone()))
            .collect();
        let mut nodes = vec![self.root.clone()];
        while let Some(node) = nodes.pop() {
            let shown = below.remove(node.id()).unwrap_or_default();
            assert_eq!(
                node.count().get() as usize,
                shown.len(),
                "count of {node:?}"
            );

            let mut entries: Vec<EntryId> =
                node.entries().snapshot().iter().map(Entry::id).collect();
            let mut wanted = at.remove(node.id()).unwrap_or_default();
            entries.sort_by_key(|id| id.0);
            wanted.sort_by_key(|id| id.0);
            wanted.dedup();
            assert_eq!(entries, wanted, "entries of {node:?}");

            let mut best: Vec<Rc<Game>> = shown.iter().map(|id| by_id[id].clone()).collect();
            best.sort_by(|a, b| Category::before(a, b));
            best.truncate(4);
            assert_eq!(*node.mosaic().get(), *best, "mosaic of {node:?}");

            let children = node.all_children().snapshot();
            for pair in children.windows(2) {
                let order = self.classifier.order(&pair[0].name(), &pair[1].name());
                assert_ne!(order, std::cmp::Ordering::Greater, "order of {pair:?}");
            }
            let visible: Vec<Rc<Category>> = children
                .iter()
                .filter(|child| child.count().get() > 0)
                .cloned()
                .collect();
            assert_eq!(node.children().snapshot(), visible, "children of {node:?}");
            assert_eq!(node.has_all(), !self.id.is_flat() && !visible.is_empty());
            nodes.extend(children);
        }
        assert!(at.is_empty(), "entries without a node: {at:?}");
        assert!(below.is_empty(), "counts without a node: {below:?}");
        assert_eq!(self.count.get(), self.root.count().get());
    }
}

impl Place {
    /// The same entry at the same node.
    fn is(&self, other: &Place) -> bool {
        Rc::ptr_eq(&self.node, &other.node) && self.entry == other.entry
    }
}

impl PartialEq for CategoryTree {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl std::fmt::Debug for CategoryTree {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("CategoryTree").field(&self.id).finish()
    }
}
