use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use arl_observable::{
    List, ListChange, ListExt, Observable, ObservableVec, Subscription, Subscriptions, Turn,
    TurnKey, Value,
};
use serde::{Deserialize, Serialize};

use crate::{
    Category, CategoryId, CategoryTree, FacetValue, FilterId, Filters, Game, GameChange, GameId,
    Library, LibraryView, Search, SortOrder, TreeId, Verdict, Visibility,
};

/// A game of the library with the subscriptions to its changes and to its copies, and the verdict
/// of `Visibility` that its places in the trees follow.
struct Watched {
    game: Rc<Game>,
    verdict: Cell<Verdict>,
    _subscriptions: [Subscription; 2],
}

/// Where the user is and what the grid shows.
///
/// Owns the 13 trees. They are built once over the library and follow it step by step: added and
/// removed games, changes of a game and of its copies. A change of `Visibility` recounts them in
/// one pass at the end of the turn.
pub struct Browser {
    library: Rc<Library>,
    turn: Rc<Turn>,
    /// All trees in the order of `TreeId::all`.
    every: Vec<Rc<CategoryTree>>,
    /// The same trees as a list, the source of `trees`.
    every_list: Rc<ObservableVec<Rc<CategoryTree>>>,
    /// The trees with visible games.
    trees: Rc<dyn List<Rc<CategoryTree>>>,
    visibility: Rc<Visibility>,
    filters: OnceCell<Rc<Filters>>,
    /// The filters' `active_count` once they are made.
    active_filters: Value<u32>,
    search: OnceCell<Rc<Search>>,
    view: Value<Rc<LibraryView>>,
    tree: Cell<TreeId>,
    /// The nodes below the root of the current tree.
    path: RefCell<Vec<Rc<Category>>>,
    /// True while the view is the "All" entry of the current node.
    all: Cell<bool>,
    sort: Value<SortOrder>,
    /// The orders the user chose, per tree.
    sorts: RefCell<Vec<(TreeId, SortOrder)>>,
    /// A restored place whose categories are not all there yet; dropped when the user moves.
    wanted: RefCell<Option<BrowserState>>,
    watched: RefCell<HashMap<GameId, Watched>>,
    subscriptions: RefCell<Subscriptions>,
    this: Weak<Browser>,
}

impl Browser {
    pub fn new(library: &Rc<Library>, turn: &Rc<Turn>) -> Rc<Browser> {
        let visibility = Visibility::new(library.sources());
        let every: Vec<Rc<CategoryTree>> = TreeId::all()
            .iter()
            .map(|&id| CategoryTree::new(id, library.sources(), turn))
            .collect();
        let every_list = ObservableVec::new();
        every_list.replace_all(every.clone());
        let trees = every_list.filtered(|tree| tree.count().get() > 0);
        let browser = Rc::new_cyclic(|this: &Weak<Browser>| {
            let mut watched = HashMap::new();
            for game in library.games().snapshot() {
                let verdict = visibility.verdict(&game);
                for tree in &every {
                    tree.add(&game, verdict);
                }
                watched.insert(*game.id(), Self::watch(this, &game, verdict));
            }
            let start = &every[0];
            let order = start.id().default_sort();
            let view = LibraryView::new(start, start.root(), false, order, &visibility, turn);
            Browser {
                library: library.clone(),
                turn: turn.clone(),
                view: Value::new(view),
                every,
                every_list,
                trees,
                visibility,
                filters: OnceCell::new(),
                active_filters: Value::new(0),
                search: OnceCell::new(),
                tree: Cell::new(TreeId::All),
                path: RefCell::new(Vec::new()),
                all: Cell::new(false),
                sort: Value::new(order),
                sorts: RefCell::new(Vec::new()),
                wanted: RefCell::new(None),
                watched: RefCell::new(watched),
                subscriptions: RefCell::new(Subscriptions::default()),
                this: this.clone(),
            }
        });

        let mut subscriptions = browser.subscriptions.borrow_mut();
        subscriptions.add(
            library
                .games()
                .changed()
                .subscribe_weak(&browser, |browser, change| match change {
                    ListChange::Inserted { item, .. } => browser.add(item),
                    ListChange::Removed { item, .. } => browser.remove(item),
                    ListChange::Reset => browser.reload(),
                    // Changes of a game arrive by its own subscription, which names the property.
                    ListChange::Changed { .. } | ListChange::Moved { .. } => {}
                }),
        );
        subscriptions.add(
            browser
                .visibility
                .changed()
                .subscribe_weak(&browser, |browser, _| {
                    let this = browser.this.clone();
                    browser.turn.defer(TurnKey::new(browser, 0), move || {
                        if let Some(browser) = this.upgrade() {
                            browser.recount();
                        }
                    });
                }),
        );
        for tree in &browser.every {
            let (list, item) = (Rc::downgrade(&browser.every_list), tree.clone());
            subscriptions.add(tree.count().changed().subscribe(move |_| {
                if let Some(list) = list.upgrade() {
                    list.notify_changed(&item);
                }
            }));
        }
        drop(subscriptions);
        browser
    }

    /// The trees with visible games.
    pub fn trees(&self) -> Rc<dyn List<Rc<CategoryTree>>> {
        self.trees.clone()
    }

    /// One tree, also without visible games.
    pub fn tree(&self, id: TreeId) -> &Rc<CategoryTree> {
        // `TreeId::all` lists the trees in the order of their declaration.
        &self.every[id as usize]
    }

    pub fn visibility(&self) -> &Rc<Visibility> {
        &self.visibility
    }

    /// Made at the first call; they count every game, so the grid does without them until the
    /// View panel opens.
    pub fn filters(&self) -> &Rc<Filters> {
        self.filters.get_or_init(|| {
            let filters = Filters::new(&self.library, &self.visibility, &self.turn);
            let this = self.this.clone();
            let count = filters.active_count().observe(move |count| {
                if let Some(browser) = this.upgrade() {
                    browser.active_filters.set(*count);
                }
            });
            self.subscriptions.borrow_mut().add(count);
            filters
        })
    }

    /// The filters, if something made them.
    pub fn made_filters(&self) -> Option<&Rc<Filters>> {
        self.filters.get()
    }

    /// The number of filters with a ticked value, without making the filters: 0 until then.
    pub fn active_filters(&self) -> &Value<u32> {
        &self.active_filters
    }

    /// Made at the first call; it finds publishers and years.
    pub fn search(&self) -> &Rc<Search> {
        self.search.get_or_init(|| {
            let trees = [TreeId::Publishers, TreeId::Years].map(|id| self.tree(id).clone());
            Search::new(&self.library, &self.visibility, &trees, &self.turn)
        })
    }

    /// Replaced when tree or node changes.
    pub fn view(&self) -> &Value<Rc<LibraryView>> {
        &self.view
    }

    /// The nodes from the root of the current tree down to the current node.
    pub fn path(&self) -> Vec<Rc<Category>> {
        let mut path = vec![self.tree(self.tree.get()).root().clone()];
        path.extend(self.path.borrow().iter().cloned());
        path
    }

    /// Shows the top of a tree.
    pub fn open(&self, tree: TreeId) {
        self.wanted.take();
        self.show(tree, Vec::new(), false);
    }

    /// Shows a category of any tree.
    pub fn enter(&self, category: &Rc<Category>) {
        self.enter_at(category, false);
    }

    /// Shows the games of the category and of all categories below it (its "All" entry).
    pub fn enter_all(&self, category: &Rc<Category>) {
        self.enter_at(category, true);
    }

    /// Goes up one level; false at the top of a tree.
    pub fn back(&self) -> bool {
        let mut path = self.path.borrow().clone();
        let all = self.all.get();
        if !all && path.pop().is_none() {
            return false;
        }
        self.wanted.take();
        self.show(self.tree.get(), path, false);
        true
    }

    /// Goes up to the node at `depth` of `path()` (0: the tree's top); false if the view is there
    /// already or above it.
    pub fn back_to(&self, depth: usize) -> bool {
        let mut path = self.path.borrow().clone();
        let below = path.len() > depth || (path.len() == depth && self.all.get());
        if !below {
            return false;
        }
        path.truncate(depth);
        self.wanted.take();
        self.show(self.tree.get(), path, false);
        true
    }

    /// The order of the current tree.
    pub fn sort(&self) -> &Value<SortOrder> {
        &self.sort
    }

    pub fn set_sort(&self, order: SortOrder) {
        let tree = self.tree.get();
        {
            let mut sorts = self.sorts.borrow_mut();
            sorts.retain(|(other, _)| *other != tree);
            sorts.push((tree, order));
        }
        self.sort.set(order);
        self.view.get().set_order(order);
    }

    /// The state to store in the session; while a restored place is not found yet, that place.
    pub fn state(&self) -> BrowserState {
        let (tree, path) = self.wanted.borrow().clone().map_or_else(
            || {
                let path = self.path.borrow();
                (
                    self.tree.get(),
                    path.iter().map(|node| node.id().clone()).collect(),
                )
            },
            |wanted| (wanted.tree, wanted.path),
        );
        let filters = self
            .filters
            .get()
            .map_or_else(Vec::new, |filters| filters.ticked());
        BrowserState {
            tree,
            path,
            show_online: self.visibility.show_online().get(),
            filters,
            sorts: self.sorts.borrow().clone(),
        }
    }

    /// Goes back to a stored state. Categories that are not there yet (the library is still
    /// loading) are entered when they appear, unless the user moved meanwhile.
    pub fn restore(&self, state: &BrowserState) {
        self.visibility.show_online().set(state.show_online);
        self.sorts.replace(state.sorts.clone());
        if !state.filters.is_empty() || self.filters.get().is_some() {
            let filters = self.filters();
            for &id in FilterId::all() {
                let ticked = state.filters.iter().find(|(other, _)| *other == id);
                filters.set_ticked(id, ticked.map_or(&[], |(_, values)| values));
            }
        }
        self.wanted.replace(Some(state.clone()));
        self.show(state.tree, Vec::new(), false);
        self.find_wanted();
    }

    fn enter_at(&self, category: &Rc<Category>, all: bool) {
        let Some(tree) = self.every.iter().find(|tree| tree.contains(category)) else {
            return;
        };
        self.wanted.take();
        let mut path = category.path();
        path.remove(0);
        self.show(tree.id(), path, all);
    }

    /// Makes the view of a node; `path` is below the root of the tree.
    fn show(&self, tree: TreeId, path: Vec<Rc<Category>>, all: bool) {
        let order = self
            .sorts
            .borrow()
            .iter()
            .find(|(other, _)| *other == tree)
            .map_or(tree.default_sort(), |(_, order)| *order);
        let category_tree = self.tree(tree);
        let node = path.last().unwrap_or(category_tree.root()).clone();
        self.tree.set(tree);
        self.path.replace(path);
        self.all.set(all);
        self.sort.set(order);
        let view = LibraryView::new(
            category_tree,
            &node,
            all,
            order,
            &self.visibility,
            &self.turn,
        );
        self.view.set(view);
    }

    /// Enters as much of the wanted path as is there, if that is deeper than now.
    fn find_wanted(&self) {
        let Some(wanted) = self.wanted.borrow().clone() else {
            return;
        };
        let tree = self.tree(wanted.tree);
        let mut path: Vec<Rc<Category>> = Vec::new();
        for id in &wanted.path {
            let parent = path.last().unwrap_or(tree.root()).clone();
            match tree.node(id) {
                Some(node)
                    if node
                        .parent()
                        .is_some_and(|other| Rc::ptr_eq(&other, &parent)) =>
                {
                    path.push(node)
                }
                _ => break,
            }
        }
        let complete = path.len() == wanted.path.len();
        if path.len() > self.path.borrow().len() {
            self.show(wanted.tree, path, false);
        }
        if complete {
            self.wanted.take();
        }
    }

    fn watch(this: &Weak<Browser>, game: &Rc<Game>, verdict: Verdict) -> Watched {
        let (browser, item) = (this.clone(), Rc::downgrade(game));
        let changed = game.changed().subscribe(move |change| {
            if let (Some(browser), Some(game)) = (browser.upgrade(), item.upgrade()) {
                browser.update(&game, Some(change));
            }
        });
        let (browser, item) = (this.clone(), Rc::downgrade(game));
        let copies = game.variants().changed().subscribe(move |_| {
            if let (Some(browser), Some(game)) = (browser.upgrade(), item.upgrade()) {
                browser.update(&game, None);
            }
        });
        Watched {
            game: game.clone(),
            verdict: Cell::new(verdict),
            _subscriptions: [changed, copies],
        }
    }

    fn add(&self, game: &Rc<Game>) {
        let verdict = self.visibility.verdict(game);
        let watched = Self::watch(&self.this, game, verdict);
        self.watched.borrow_mut().insert(*game.id(), watched);
        for tree in &self.every {
            tree.add(game, verdict);
        }
        if let Some(filters) = self.filters.get() {
            filters.update(game, None);
        }
        if self.wanted.borrow().is_some() {
            let this = self.this.clone();
            self.turn.defer(TurnKey::new(self, 1), move || {
                if let Some(browser) = this.upgrade() {
                    browser.find_wanted();
                }
            });
        }
    }

    fn remove(&self, game: &Rc<Game>) {
        self.watched.borrow_mut().remove(game.id());
        for tree in &self.every {
            tree.remove(game);
        }
        if let Some(filters) = self.filters.get() {
            filters.remove(game);
        }
    }

    /// The library's list was replaced: follows the difference.
    fn reload(&self) {
        let games = self.library.games().snapshot();
        let gone: Vec<Rc<Game>> = self
            .watched
            .borrow()
            .values()
            .map(|watched| watched.game.clone())
            .filter(|game| !games.contains(game))
            .collect();
        for game in gone {
            self.remove(&game);
        }
        for game in games {
            if !self.watched.borrow().contains_key(game.id()) {
                self.add(&game);
            }
        }
    }

    /// A game changed (`None`: its copies changed).
    fn update(&self, game: &Rc<Game>, change: Option<&GameChange>) {
        let verdict = self.visibility.verdict(game);
        if let Some(watched) = self.watched.borrow().get(game.id()) {
            watched.verdict.set(verdict);
        }
        for tree in &self.every {
            tree.update(game, change, verdict);
        }
        if let Some(filters) = self.filters.get() {
            filters.update(game, change);
        }
        self.view.get().refresh(game, change);
    }

    /// Tests every game's visibility again after a change of switch, ticks or filter; only the
    /// games with another verdict are counted again.
    fn recount(&self) {
        let games: Vec<(Rc<Game>, Verdict)> = self
            .watched
            .borrow()
            .values()
            .map(|watched| (watched.game.clone(), watched.verdict.get()))
            .collect();
        for (game, old) in games {
            let verdict = self.visibility.verdict(&game);
            if verdict == old {
                continue;
            }
            if let Some(watched) = self.watched.borrow().get(game.id()) {
                watched.verdict.set(verdict);
            }
            for tree in &self.every {
                tree.refresh(&game, verdict);
            }
        }
    }
}

/// What the session stores of the browser; the default is the top of "All games".
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserState {
    pub tree: TreeId,
    /// The node path below the tree's root; the view of an "All" entry is stored as its node.
    pub path: Vec<CategoryId>,
    pub show_online: bool,
    pub filters: Vec<(FilterId, Vec<FacetValue>)>,
    pub sorts: Vec<(TreeId, SortOrder)>,
}

#[cfg(test)]
pub(crate) mod tests {
    use std::path::Path;
    use std::sync::Arc;
    use std::time::{Instant, SystemTime, UNIX_EPOCH};

    use super::*;
    use crate::library::tests::{game_row, key, online, stick, variant_row};
    use crate::value::sample::whdload;
    use crate::{
        AmigaModel, CategoryName, ControlDevice, Cover, Entry, EntryId, GameRow, GenreId, Kind,
        Language, OnlineKey, Players, SectionLabel, Source, SourceId, SourceKind, Timestamp, Year,
    };

    /// xorshift64*: the same games in every run.
    pub(crate) struct Random(pub(crate) u64);

    impl Random {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 >> 12;
            self.0 ^= self.0 << 25;
            self.0 ^= self.0 >> 27;
            self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
        }

        pub(crate) fn below(&mut self, n: usize) -> usize {
            (self.next() % n.max(1) as u64) as usize
        }

        pub(crate) fn chance(&mut self, percent: u64) -> bool {
            self.next() % 100 < percent
        }

        pub(crate) fn pick<T: Clone>(&mut self, items: &[T]) -> T {
            items[self.below(items.len())].clone()
        }
    }

    pub(crate) fn now() -> Timestamp {
        let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        Timestamp(since.as_secs() as i64)
    }

    const DAY: i64 = 24 * 60 * 60;

    fn amigaland() -> SourceId {
        SourceId::Online(OnlineKey("amigaland".into()))
    }

    /// A library with this device, three sticks and two online sources.
    pub(crate) fn library() -> (Rc<Turn>, Rc<Library>) {
        let turn = Turn::new();
        let library = Library::new(&turn);
        let sources = [
            (SourceId::Device, SourceKind::Device, "Amiga games"),
            (stick(1), SourceKind::Stick, "GAMES-1"),
            (stick(2), SourceKind::Stick, "games-2"),
            (stick(3), SourceKind::Stick, "Demos"),
            (online(), SourceKind::Online, "Aminet"),
            (amigaland(), SourceKind::Online, "Amigaland"),
        ];
        for (id, kind, name) in sources {
            library
                .sources()
                .push(Source::new(id, kind, name.into(), None, None));
        }
        (turn, library)
    }

    /// Adds a game with copies at the given places; `edit` sets its properties.
    pub(crate) fn add(
        library: &Library,
        id: u32,
        title: &str,
        copies: &[(u32, SourceId, &str)],
        edit: impl FnOnce(&mut GameRow),
    ) -> Rc<Game> {
        let mut row = game_row(id, key(title), title);
        edit(&mut row);
        let mut game = None;
        for (variant, source, path) in copies {
            let added = library.add(
                variant_row(*variant, source.clone(), whdload(path)),
                row.clone(),
            );
            game = Some(added.0);
        }
        game.unwrap()
    }

    fn ids(list: &Rc<dyn List<Entry>>) -> Vec<EntryId> {
        list.snapshot().iter().map(Entry::id).collect()
    }

    fn assert_recounted(browser: &Browser, library: &Library) {
        let games = library.games().snapshot();
        for tree in &browser.every {
            tree.assert_recounted(&games, browser.visibility());
        }
        let shown: Vec<TreeId> = browser
            .trees()
            .snapshot()
            .iter()
            .map(|tree| tree.id())
            .collect();
        let expected: Vec<TreeId> = browser
            .every
            .iter()
            .filter(|tree| tree.count().get() > 0)
            .map(|tree| tree.id())
            .collect();
        assert_eq!(shown, expected);
    }

    const GENRES: [&str; 12] = [
        "shooter/shmup/horizontal",
        "shooter/shmup",
        "shooter",
        "shooter/run-and-gun",
        "platform/action",
        "sports/football/management",
        "puzzle/logic",
        "adventure/point-and-click",
        "action-adventure",
        "racing/behind-view",
        "made-up/genre",
        "other",
    ];
    const FOLDERS: [&str; 6] = [
        "Games",
        "Games/Action",
        "games/action/Shmups",
        "WHD/A",
        "",
        "Demos",
    ];
    const WORDS: [&str; 16] = [
        "Agony", "Zool", "Turrican", "Lotus", "'Allo", "Ègypte", "4D", "Xenon", "Pinball",
        "Dreams", "Sensible", "Soccer", "Elite", "Ultima", "Beast", "Lemmings",
    ];

    pub(crate) struct Generator {
        random: Random,
        next_game: u32,
        next_variant: u32,
        now: Timestamp,
        sources: Vec<SourceId>,
    }

    impl Generator {
        pub(crate) fn new() -> Generator {
            Generator {
                random: Random(0x9e37_79b9_7f4a_7c15),
                next_game: 0,
                next_variant: 0,
                now: now(),
                sources: vec![
                    SourceId::Device,
                    stick(1),
                    stick(2),
                    stick(3),
                    online(),
                    amigaland(),
                ],
            }
        }

        fn copy(&mut self, title: &str) -> (u32, SourceId, String) {
            self.next_variant += 1;
            let folder = self.random.pick(&FOLDERS);
            let path = format!("{folder}/{title} {}.lha", self.next_variant);
            (self.next_variant, self.random.pick(&self.sources), path)
        }

        fn some<T>(&mut self, percent: u64, value: impl FnOnce(&mut Random) -> T) -> Option<T> {
            self.random.chance(percent).then(|| value(&mut self.random))
        }

        fn genre(&mut self) -> Option<GenreId> {
            self.some(85, |random| GenreId(random.pick(&GENRES).into()))
        }

        fn publisher(&mut self) -> Option<Arc<str>> {
            self.some(80, |random| {
                let name = format!("Publisher {}", random.below(300));
                if random.chance(10) {
                    name.to_uppercase()
                } else {
                    name
                }
                .into()
            })
        }

        fn list<T: Clone>(&mut self, items: &[T]) -> Arc<[T]> {
            let count = self.random.below(3);
            (0..count).map(|_| self.random.pick(items)).collect()
        }

        fn kind(&mut self) -> Kind {
            match self.random.below(20) {
                0 => Kind::Application,
                1 => Kind::Demo,
                2 => Kind::DiskMagazine,
                _ => Kind::Game,
            }
        }

        fn title(&mut self) -> String {
            let words = 1 + self.random.below(3);
            let mut title: Vec<String> = (0..words)
                .map(|_| self.random.pick(&WORDS).to_string())
                .collect();
            if self.random.chance(30) {
                title.push((1 + self.random.below(5)).to_string());
            }
            title.join(" ")
        }

        fn when(&mut self) -> Timestamp {
            Timestamp(
                self.now.0
                    - self.random.below(60) as i64 * DAY
                    - self.random.below(DAY as usize) as i64,
            )
        }

        fn cover(&mut self) -> Cover {
            Cover {
                image: self.some(50, |_| Arc::from(Path::new("cover.png"))),
                ..Cover::default()
            }
        }

        pub(crate) fn add(&mut self, library: &Library) -> Rc<Game> {
            self.next_game += 1;
            let title = self.title();
            let copies: Vec<_> = (0..1 + self.random.below(2))
                .map(|_| self.copy(&title))
                .collect();
            let copies: Vec<(u32, SourceId, &str)> = copies
                .iter()
                .map(|(id, source, path)| (*id, source.clone(), path.as_str()))
                .collect();
            let mut row = game_row(
                self.next_game,
                key(&format!("{title} {}", self.next_game)),
                &title,
            );
            row.kind = self.kind();
            row.year = self.some(80, |random| Year(1985 + random.below(15) as u16));
            row.genre = self.genre();
            row.publisher = self.publisher();
            row.players = self.some(60, |random| {
                random.pick(&[
                    Players::One,
                    Players::TwoTogether,
                    Players::TwoInTurns,
                    Players::ThreeOrMore,
                ])
            });
            row.models = self.list(&[
                AmigaModel::A500,
                AmigaModel::A600,
                AmigaModel::A1200,
                AmigaModel::Cd32,
                AmigaModel::Cdtv,
            ]);
            row.controls = self.list(&[
                ControlDevice::Joystick,
                ControlDevice::Mouse,
                ControlDevice::Keyboard,
                ControlDevice::Cd32Pad,
            ]);
            row.languages = self.list(&[Language(*b"en"), Language(*b"de"), Language(*b"fr")]);
            row.rating = self.some(70, |random| random.below(11) as f32 / 2.0);
            row.favourite = self.random.chance(10);
            row.last_played = self.some(30, |_| ()).map(|()| self.when());
            row.play_count = self.random.below(20) as u32;
            row.added = self.when();
            row.cover = self.cover();
            let mut game = None;
            for (variant, source, path) in copies {
                game = Some(
                    library
                        .add(variant_row(variant, source, whdload(path)), row.clone())
                        .0,
                );
            }
            game.unwrap()
        }

        /// One random change of the library, a game, a tick, the switch or the filter.
        pub(crate) fn change(&mut self, library: &Library, browser: &Browser, turn: &Turn) {
            let games = library.games();
            let game = games.get(self.random.below(games.len())).unwrap();
            let copies = game.variants().snapshot();
            // Changes of switch, ticks and filter are rarer: each recounts many games.
            let change = if self.random.chance(5) {
                37 + self.random.below(3)
            } else {
                self.random.below(37)
            };
            match change {
                0..=3 => {
                    self.add(library);
                }
                4..=6 => {
                    let (id, source, path) = self.copy(&game.title());
                    library.add(variant_row(id, source, whdload(&path)), game.row());
                }
                7..=9 if !copies.is_empty() => {
                    library.remove_variant(*self.random.pick(&copies).id());
                }
                10 | 11 => game.set_genre(self.genre()),
                12 | 13 => {
                    game.set_year(self.some(80, |random| Year(1985 + random.below(15) as u16)))
                }
                14 | 15 => game.set_publisher(self.publisher()),
                16 | 17 => game.set_kind(self.kind()),
                18..=20 => {
                    game.set_favourite(!game.favourite());
                    let when = self.when();
                    game.set_last_played(self.some(50, |_| when));
                }
                21..=23 => {
                    game.set_rating(self.some(70, |random| random.below(11) as f32 / 2.0));
                    game.set_cover(self.cover());
                }
                24..=26 => {
                    game.set_models(self.list(&[
                        AmigaModel::A500,
                        AmigaModel::A1200,
                        AmigaModel::Cdtv,
                    ]));
                    game.set_controls(
                        self.list(&[ControlDevice::Joystick, ControlDevice::LightGun]),
                    );
                    game.set_languages(self.list(&[Language(*b"en"), Language(*b"it")]));
                    game.set_players(None);
                }
                27..=29 => {
                    let title: Arc<str> = self.title().into();
                    game.set_sort_title(title.to_lowercase().into());
                    game.set_title(title);
                    game.set_play_count(self.random.below(20) as u32);
                    game.set_added(self.when());
                }
                37 => {
                    let sources = library.sources().snapshot();
                    let source = self.random.pick(&sources);
                    source.set_ticked(!source.ticked());
                }
                38 => {
                    let show = browser.visibility().show_online();
                    show.set(!show.get());
                }
                39 => match self.random.below(4) {
                    0 => browser.visibility().set_filter(|_| true),
                    1 => browser
                        .visibility()
                        .set_filter(|game| game.rating().is_some_and(|rating| rating >= 3.0)),
                    2 => browser
                        .visibility()
                        .set_filter(|game| game.year().is_none_or(|year| year.0 < 1992)),
                    _ => browser.visibility().set_filter(|game| !game.favourite()),
                },
                30..=32 if !copies.is_empty() => {
                    let other = games.get(self.random.below(games.len())).unwrap();
                    library.set_key(&self.random.pick(&copies), other.row());
                }
                33..=36 => turn.flush(),
                _ => {}
            }
        }
    }

    /// Goes down a random path of visible categories, sometimes into an "All" entry.
    fn wander(random: &mut Random, browser: &Browser) {
        let trees = browser.trees().snapshot();
        if trees.is_empty() {
            return;
        }
        browser.open(random.pick(&trees).id());
        loop {
            let view = browser.view().get();
            let children = view.category().children().snapshot();
            if children.is_empty() || random.chance(25) {
                break;
            }
            browser.enter(&random.pick(&children));
        }
        if browser.view().get().category().has_all() && random.chance(30) {
            browser.enter_all(&browser.view().get().category());
        }
    }

    #[test]
    fn counts_equal_a_recount_after_random_changes() {
        let (turn, library) = library();
        let mut generator = Generator::new();
        for _ in 0..10_000 {
            generator.add(&library);
        }
        turn.flush();
        let started = Instant::now();
        let browser = Browser::new(&library, &turn);
        turn.flush();
        let built = started.elapsed();
        assert_recounted(&browser, &library);
        assert_eq!(browser.trees().len(), 13);

        let mut random = Random(7);
        for round in 0..3 {
            wander(&mut random, &browser);
            if round == 1 {
                library.remove_source(&stick(3));
            }
            for _ in 0..200 {
                generator.change(&library, &browser, &turn);
            }
            turn.flush();
            assert_recounted(&browser, &library);
            browser.view().get().assert_content();
        }

        // The open view follows changes in every order, with its sections.
        for &order in SortOrder::all() {
            wander(&mut random, &browser);
            browser.set_sort(order);
            for _ in 0..25 {
                generator.change(&library, &browser, &turn);
            }
            turn.flush();
            browser.view().get().assert_content();
        }
        println!("trees of 10,000 games built in {built:?}");
    }

    #[test]
    fn sections_for_each_sort() {
        let (turn, library) = library();
        let mut generator = Generator::new();
        for _ in 0..2_000 {
            generator.add(&library);
        }
        let browser = Browser::new(&library, &turn);
        for tree in [TreeId::All, TreeId::RecentlyAdded, TreeId::Folders] {
            browser.open(tree);
            if tree == TreeId::Folders {
                browser.enter_all(browser.tree(tree).root());
            }
            for &order in SortOrder::all() {
                browser.set_sort(order);
                turn.flush();
                let view = browser.view().get();
                view.assert_content();
                let labels = view.sections().get();
                match order {
                    SortOrder::MostPlayed => assert!(labels.is_empty()),
                    _ => assert!(labels.len() > 2, "{order:?}: {labels:?}"),
                }
            }
        }

        // A–Z: "#" first, accents under their letter, signs skipped.
        let (turn, library) = self::library();
        for (id, title) in [
            (1, "4D Sports"),
            (2, "'Allo 'Allo"),
            (3, "agony"),
            (4, "Ègypte"),
            (5, "Zool"),
        ] {
            add(
                &library,
                id,
                title,
                &[(id, stick(1), "Games/x.lha")],
                |_| {},
            );
        }
        let browser = Browser::new(&library, &turn);
        turn.flush();
        let view = browser.view().get();
        let labels: Vec<(SectionLabel, usize)> = view
            .sections()
            .get()
            .iter()
            .map(|section| (section.label, section.first))
            .collect();
        use SectionLabel::{Digits, Letter};
        assert_eq!(
            labels,
            [
                (Digits, 0),
                (Letter('A'), 1),
                (Letter('E'), 3),
                (Letter('Z'), 4)
            ]
        );
        browser.set_sort(SortOrder::TitleZa);
        turn.flush();
        let labels: Vec<SectionLabel> = view
            .sections()
            .get()
            .iter()
            .map(|section| section.label)
            .collect();
        assert_eq!(labels, [Letter('Z'), Letter('E'), Letter('A'), Digits]);
    }

    #[test]
    fn node_content_order() {
        let (turn, library) = library();
        let genre = |genre: &str| {
            let genre = GenreId(genre.into());
            move |row: &mut GameRow| row.genre = Some(genre)
        };
        add(
            &library,
            1,
            "Xenon",
            &[(1, stick(1), "a.lha")],
            genre("shooter/shmup/vertical"),
        );
        add(
            &library,
            2,
            "Agony",
            &[(2, stick(1), "b.lha")],
            genre("shooter/shmup/horizontal"),
        );
        add(
            &library,
            3,
            "Turrican",
            &[(3, stick(1), "c.lha")],
            genre("shooter/run-and-gun"),
        );
        add(
            &library,
            4,
            "Zool",
            &[(4, stick(1), "d.lha")],
            genre("platform"),
        );
        add(
            &library,
            5,
            "Lemmings",
            &[(5, stick(1), "e.lha")],
            genre("puzzle/action"),
        );
        add(&library, 6, "Barbarian", &[(6, stick(1), "f.lha")], |_| {});
        add(
            &library,
            7,
            "Battle Squadron",
            &[(7, stick(1), "g.lha")],
            genre("shooter"),
        );
        add(
            &library,
            8,
            "Apidya",
            &[(8, stick(1), "h.lha")],
            genre("shooter"),
        );
        add(
            &library,
            9,
            "Hidden",
            &[(9, online(), "i.lha")],
            genre("shooter/top-down"),
        );
        let browser = Browser::new(&library, &turn);
        turn.flush();

        let genres = browser.tree(TreeId::Genres);
        let node = |id: &str| genres.node(&TreeId::Genres.category_id(id)).unwrap();
        let game = |id: u32| library.game(GameId(id)).unwrap();
        browser.open(TreeId::Genres);
        let root = genres.root().clone();
        assert_eq!(
            browser.view().get().entries().snapshot(),
            [
                Entry::All(root),
                Entry::Category(node("platform")),
                Entry::Category(node("shooter")),
                Entry::Category(node("puzzle")),
                Entry::Category(node("unknown")),
            ]
        );
        browser.enter(&node("shooter"));
        let shooter = node("shooter");
        assert_eq!(
            browser.view().get().entries().snapshot(),
            [
                Entry::All(shooter.clone()),
                Entry::Category(node("shooter/shmup")),
                Entry::Category(node("shooter/run-and-gun")),
                Entry::Game(game(8)),
                Entry::Game(game(7)),
            ],
            "the online game's genre is hidden while the switch is on Local"
        );
        assert_eq!(shooter.count().get(), 5);
        browser.view().get().assert_content();

        browser.enter_all(&shooter);
        let view = browser.view().get();
        assert!(view.is_all());
        let titles: Vec<Arc<str>> = view
            .entries()
            .snapshot()
            .iter()
            .map(|entry| entry.game().unwrap().title())
            .collect();
        assert_eq!(
            *titles,
            ["Agony", "Apidya", "Battle Squadron", "Turrican", "Xenon"].map(Arc::from)
        );

        browser.visibility().show_online().set(true);
        turn.flush();
        assert_eq!(view.entries().len(), 6);
        assert_eq!(view.game_count().get(), 6);
        assert_eq!(view.online_only_count().get(), 1);
        view.assert_content();
        assert!(browser.back());
        let view = browser.view().get();
        assert_eq!(
            view.entries().get(3),
            Some(Entry::Category(node("shooter/top-down")))
        );
        view.assert_content();
    }

    #[test]
    fn ids_stay_over_insertions() {
        let (turn, library) = library();
        let mut generator = Generator::new();
        for _ in 0..1_000 {
            generator.add(&library);
        }
        let browser = Browser::new(&library, &turn);
        turn.flush();
        let shooter = TreeId::Genres.category_id("shooter");
        browser.enter(&browser.tree(TreeId::Genres).node(&shooter).unwrap());
        let view = browser.view().get();
        let before: HashMap<EntryId, Entry> = view
            .entries()
            .snapshot()
            .into_iter()
            .map(|entry| (entry.id(), entry))
            .collect();
        assert_eq!(before.len(), view.entries().len(), "ids are unique");

        for _ in 0..1_000 {
            generator.add(&library);
        }
        turn.flush();
        assert!(Rc::ptr_eq(&view, &browser.view().get()));
        let after = view.entries().snapshot();
        assert!(after.len() > before.len());
        for entry in &after {
            if let Some(old) = before.get(&entry.id()) {
                assert_eq!(old, entry, "an id names the same entry");
            }
        }
        let kept = after
            .iter()
            .filter(|entry| before.contains_key(&entry.id()))
            .count();
        assert_eq!(kept, before.len(), "every entry keeps its id");
        view.assert_content();

        // Ids are made of what lasts: a new browser over the same library gives the same ones.
        let again = Browser::new(&library, &turn);
        again.enter(&again.tree(TreeId::Genres).node(&shooter).unwrap());
        turn.flush();
        assert_eq!(ids(&again.view().get().entries()), ids(&view.entries()));
    }

    #[test]
    fn folders_show_every_copy() {
        let (turn, library) = library();
        let copies = [
            (1, stick(1), "Games/Action/Agony.lha"),
            (2, stick(1), "games/action/Agony (AGA).lha"),
            (3, stick(2), "Agony.lha"),
            (4, online(), "game/shoot/Agony.lha"),
        ];
        let agony = add(&library, 1, "Agony", &copies, |row| {
            row.genre = Some(GenreId("shooter/shmup/horizontal".into()))
        });
        add(
            &library,
            2,
            "Zool",
            &[(5, stick(2), "Games/Zool.lha")],
            |_| {},
        );
        let browser = Browser::new(&library, &turn);
        turn.flush();
        assert_recounted(&browser, &library);

        let folders = browser.tree(TreeId::Folders);
        let node = |path: &str| {
            let id = TreeId::Folders.category_id(path);
            folders.node(&id).unwrap_or_else(|| panic!("{path}"))
        };
        let first = format!(
            "stick-{}",
            match stick(1) {
                SourceId::Stick(id) => id,
                _ => unreachable!(),
            }
        );
        let action = node(&format!("{first}/games/action"));
        assert_eq!(
            action.name(),
            CategoryName::Text("Action".into()),
            "the first spelling names it"
        );
        let copy = |id: u32| {
            let (game, variant) = library.variant(crate::VariantId(id)).unwrap();
            Entry::Copy(game, variant)
        };
        assert_eq!(action.entries().snapshot(), [copy(1), copy(2)]);
        assert_eq!(action.count().get(), 1, "two copies of one game");
        assert_eq!(folders.root().count().get(), 2);

        // Sources in order: this device (none here), sticks by name, online sources.
        browser.visibility().show_online().set(true);
        turn.flush();
        let sources: Vec<CategoryName> = folders
            .root()
            .children()
            .snapshot()
            .iter()
            .map(|node| node.name())
            .collect();
        assert_eq!(
            sources,
            [
                CategoryName::Source(stick(1)),
                CategoryName::Source(stick(2)),
                CategoryName::Source(online())
            ]
        );
        browser.enter(&action);
        assert_eq!(
            browser.view().get().entries().snapshot(),
            [copy(1), copy(2)]
        );
        assert_eq!(browser.view().get().game_count().get(), 1);
        assert_eq!(browser.path().len(), 4);

        // Elsewhere the game is one entry.
        let genres = browser.tree(TreeId::Genres);
        let leaf = genres
            .node(&TreeId::Genres.category_id("shooter/shmup/horizontal"))
            .unwrap();
        assert_eq!(leaf.entries().snapshot(), [Entry::Game(agony.clone())]);

        // Ticks hide games, but the Folders tree lists every connected source.
        let source = |id: SourceId| {
            library
                .sources()
                .snapshot()
                .into_iter()
                .find(|source| *source.id() == id)
                .unwrap()
        };
        source(stick(1)).set_ticked(false);
        source(stick(2)).set_ticked(false);
        browser.visibility().show_online().set(false);
        turn.flush();
        assert_eq!(browser.tree(TreeId::All).count().get(), 0);
        assert_eq!(folders.count().get(), 2);
        assert_eq!(node(&first).count().get(), 1);
        assert_eq!(
            node("online-aminet").count().get(),
            0,
            "online copies only with the switch on"
        );
        browser.visibility().show_online().set(true);
        turn.flush();
        assert_eq!(
            browser.tree(TreeId::All).count().get(),
            1,
            "the online copy is ticked"
        );
        assert_recounted(&browser, &library);

        // A copy that moves to another folder follows.
        library.remove_variant(crate::VariantId(2));
        turn.flush();
        assert_eq!(action.entries().snapshot(), [copy(1)]);
        library.remove_source(&stick(1));
        turn.flush();
        assert_eq!(action.count().get(), 0);
        assert!(browser.view().get().entries().is_empty());
        assert_recounted(&browser, &library);
    }

    #[test]
    fn visibility_changes_recount_without_rebuilding() {
        let (turn, library) = library();
        let mut generator = Generator::new();
        for _ in 0..500 {
            generator.add(&library);
        }
        let browser = Browser::new(&library, &turn);
        turn.flush();
        let nodes = |tree: &CategoryTree| {
            let mut all = vec![tree.root().clone()];
            let mut at = 0;
            while at < all.len() {
                let children = all[at].all_children().snapshot();
                all.extend(children);
                at += 1;
            }
            all
        };
        let before: Vec<Vec<Rc<Category>>> = browser.every.iter().map(|tree| nodes(tree)).collect();
        let entries: Vec<Rc<ObservableVec<Entry>>> = before
            .iter()
            .flatten()
            .map(|node| node.entries().clone())
            .collect();
        let count = browser.tree(TreeId::All).count().get();

        browser.visibility().show_online().set(true);
        turn.flush();
        let online = browser.tree(TreeId::All).count().get();
        assert!(online > count);
        assert_recounted(&browser, &library);
        browser.visibility().set_filter(|game| game.favourite());
        turn.flush();
        assert!(browser.tree(TreeId::All).count().get() < online / 5);
        assert_recounted(&browser, &library);
        browser.visibility().set_filter(|_| true);
        browser.visibility().show_online().set(false);
        turn.flush();
        assert_eq!(browser.tree(TreeId::All).count().get(), count);

        let after: Vec<Vec<Rc<Category>>> = browser.every.iter().map(|tree| nodes(tree)).collect();
        assert_eq!(before, after, "the same nodes");
        let same = after
            .iter()
            .flatten()
            .zip(&entries)
            .all(|(node, entries)| Rc::ptr_eq(node.entries(), entries));
        assert!(same, "the same entry lists");
    }

    #[test]
    fn kinds_go_to_apps_and_demos() {
        let (turn, library) = library();
        add(&library, 1, "Agony", &[(1, stick(1), "a.lha")], |_| {});
        let demo = add(
            &library,
            2,
            "State of the Art",
            &[(2, stick(1), "b.lha")],
            |row| {
                row.kind = Kind::Demo;
                row.year = Some(Year(1992));
                row.favourite = true;
            },
        );
        let browser = Browser::new(&library, &turn);
        turn.flush();
        let count = |tree: TreeId| browser.tree(tree).count().get();
        assert_eq!(
            [
                TreeId::All,
                TreeId::Years,
                TreeId::AppsAndDemos,
                TreeId::Favourites,
                TreeId::RecentlyAdded
            ]
            .map(count),
            [1, 0, 1, 1, 2]
        );
        demo.set_kind(Kind::Game);
        turn.flush();
        assert_eq!(
            [TreeId::All, TreeId::Years, TreeId::AppsAndDemos].map(count),
            [2, 1, 0]
        );
        let trees: Vec<TreeId> = browser
            .trees()
            .snapshot()
            .iter()
            .map(|tree| tree.id())
            .collect();
        assert!(!trees.contains(&TreeId::AppsAndDemos) && trees.contains(&TreeId::Years));
    }

    #[test]
    fn navigation_and_sort_per_tree() {
        let (turn, library) = library();
        add(&library, 1, "Agony", &[(1, stick(1), "a.lha")], |row| {
            row.genre = Some(GenreId("shooter/shmup/horizontal".into()));
        });
        let browser = Browser::new(&library, &turn);
        turn.flush();
        assert!(!browser.back(), "at the top");
        browser.open(TreeId::Genres);
        let first = browser.view().get();
        let shooter = browser.view().get().category().children().get(0).unwrap();
        browser.enter(&shooter);
        browser.enter_all(&shooter);
        assert!(!Rc::ptr_eq(&first, &browser.view().get()));
        let names: Vec<CategoryName> = browser.path().iter().map(|node| node.name()).collect();
        assert_eq!(
            names,
            [
                CategoryName::Tree(TreeId::Genres),
                CategoryName::Genre(GenreId("shooter".into()))
            ]
        );
        assert!(browser.back());
        assert!(!browser.view().get().is_all());
        assert!(browser.back());
        assert_eq!(browser.path().len(), 1);
        assert!(!browser.back());

        // A level of the path at once: from "All Shoot 'em up" to Shooter, then to the top.
        let shmup = shooter.children().get(0).unwrap();
        browser.enter_all(&shmup);
        assert_eq!(browser.path().len(), 3);
        assert!(browser.back_to(2), "from the \"All\" view to its node");
        assert!(!browser.view().get().is_all());
        assert_eq!(browser.path().len(), 3);
        assert!(browser.back_to(1));
        assert_eq!(browser.path().len(), 2);
        assert!(!browser.view().get().is_all());
        assert!(!browser.back_to(1), "there already");
        assert!(browser.back_to(0));
        assert_eq!(browser.path().len(), 1);

        browser.set_sort(SortOrder::YearNewest);
        browser.open(TreeId::RecentlyAdded);
        assert_eq!(browser.sort().get(), SortOrder::RecentlyAdded);
        browser.open(TreeId::Genres);
        assert_eq!(browser.sort().get(), SortOrder::YearNewest);

        // A category of another tree switches the tree.
        let years = browser.tree(TreeId::Years).root().clone();
        browser.enter(&years);
        assert_eq!(browser.state().tree, TreeId::Years);
    }

    #[test]
    fn restore_waits_for_the_categories() {
        let (turn, library) = library();
        let browser = Browser::new(&library, &turn);
        let path = |ids: &[&str]| -> Vec<CategoryId> {
            ids.iter()
                .map(|id| TreeId::Genres.category_id(id))
                .collect()
        };
        let state = BrowserState {
            tree: TreeId::Genres,
            path: path(&["shooter", "shooter/shmup"]),
            show_online: true,
            sorts: vec![(TreeId::Genres, SortOrder::BestRated)],
            ..BrowserState::default()
        };
        browser.restore(&state);
        assert_eq!(
            browser.state(),
            state,
            "the wanted place while it is not there"
        );
        assert_eq!(browser.sort().get(), SortOrder::BestRated);
        assert!(browser.visibility().show_online().get());

        let genre =
            |genre: &'static str| move |row: &mut GameRow| row.genre = Some(GenreId(genre.into()));
        add(
            &library,
            1,
            "Turrican",
            &[(1, stick(1), "a.lha")],
            genre("shooter/run-and-gun"),
        );
        turn.flush();
        assert_eq!(browser.path().len(), 2, "as far as it is there");
        assert_eq!(browser.state(), state);
        add(
            &library,
            2,
            "Agony",
            &[(2, stick(1), "b.lha")],
            genre("shooter/shmup/horizontal"),
        );
        turn.flush();
        let view = browser.view().get();
        assert_eq!(
            view.category().id(),
            &TreeId::Genres.category_id("shooter/shmup")
        );
        assert_eq!(browser.state(), state);
        assert!(browser.wanted.borrow().is_none());
        browser.enter_all(&view.category());
        assert_eq!(
            browser.state(),
            state,
            "an \"All\" view is stored as its node"
        );

        // Moving drops a wanted place.
        let other = Browser::new(&library, &turn);
        let mut deeper = state.clone();
        deeper
            .path
            .push(TreeId::Genres.category_id("shooter/shmup/vertical"));
        other.restore(&deeper);
        other.open(TreeId::Years);
        add(
            &library,
            3,
            "Xenon",
            &[(3, stick(1), "c.lha")],
            genre("shooter/shmup/vertical"),
        );
        turn.flush();
        assert_eq!(other.state().tree, TreeId::Years);
        assert!(other.state().path.is_empty());

        let json = serde_json::to_string(&state).unwrap();
        assert_eq!(serde_json::from_str::<BrowserState>(&json).unwrap(), state);
    }

    #[test]
    fn the_view_hears_only_changes_that_move_or_hide_entries() {
        let (turn, library) = library();
        let mut generator = Generator::new();
        for _ in 0..50 {
            generator.add(&library);
        }
        let browser = Browser::new(&library, &turn);
        browser.visibility().show_online().set(true);
        turn.flush();
        let heard = Rc::new(Cell::new(0));
        let _heard = browser.view().get().entries().changed().subscribe({
            let heard = heard.clone();
            move |_| heard.set(heard.get() + 1)
        });
        // The metadata service changes these for every game it queues and fetches.
        let games = library.games().snapshot();
        for game in &games {
            game.set_metadata_state(crate::MetadataState::Queued);
            let cover = game.cover();
            game.set_cover(Cover {
                version: cover.version + 1,
                ..cover
            });
        }
        turn.flush();
        assert_eq!(heard.get(), 0);
        browser.view().get().assert_content();
        // A new title moves the game.
        games[0].set_sort_title("zzz".into());
        turn.flush();
        assert!(heard.get() > 0);
        browser.view().get().assert_content();
    }

    #[test]
    fn the_filter_count_is_there_before_the_filters() {
        let (turn, library) = library();
        let mut generator = Generator::new();
        for _ in 0..20 {
            generator.add(&library);
        }
        let browser = Browser::new(&library, &turn);
        browser.restore(&BrowserState::default());
        assert_eq!(browser.active_filters().get(), 0);
        assert!(
            browser.made_filters().is_none(),
            "the filters count every game: only the View panel makes them"
        );

        let genre = FacetValue::Genre(GenreId("shooter".into()));
        browser
            .filters()
            .set_ticked(FilterId::Genre, std::slice::from_ref(&genre));
        assert_eq!(browser.active_filters().get(), 1);
        browser.filters().reset();
        assert_eq!(browser.active_filters().get(), 0);

        // A stored filter makes them at once.
        let other = Browser::new(&library, &turn);
        other.restore(&BrowserState {
            filters: vec![(FilterId::Genre, vec![genre])],
            ..BrowserState::default()
        });
        assert!(other.made_filters().is_some());
        assert_eq!(other.active_filters().get(), 1);
    }
}
