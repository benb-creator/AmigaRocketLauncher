use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::collections::HashSet;
use std::rc::{Rc, Weak};
use std::time::{SystemTime, UNIX_EPOCH};

use arl_observable::{
    Concat, Filtered, List, ListExt, ObservableVec, Sorted, Subscriptions, Turn, TurnKey, Value,
};

#[cfg(test)]
use crate::SectionLabel;
use crate::{
    Category, CategoryTree, Entry, EntryId, Game, GameChange, Placement, Section, SortOrder,
    Timestamp, Visibility,
};

/// What the grid shows for the current node: "All", the child categories, then the games.
///
/// The games are the node's entries that `Visibility` shows, sorted. The view of an "All" entry
/// shows the games of the node and of all nodes below it, and no categories.
pub struct LibraryView {
    category: Rc<Category>,
    tree: Rc<CategoryTree>,
    /// True for the view of the "All" entry.
    all: bool,
    /// The entries of the node, or of all nodes below for "All"; visible or not.
    pool: Rc<ObservableVec<Entry>>,
    /// The pool in order; sorted before filtering, so a change of the switch, the ticks or the
    /// filter does not sort again.
    sorted: Rc<Sorted<Entry>>,
    games: Rc<Filtered<Entry>>,
    /// The "All" entry while the node shows it.
    head: Rc<ObservableVec<Entry>>,
    entries: Rc<dyn List<Entry>>,
    visibility: Rc<Visibility>,
    order: Cell<SortOrder>,
    turn: Rc<Turn>,
    sections: Value<Rc<[Section]>>,
    game_count: Value<u32>,
    online_only_count: Value<u32>,
    subscriptions: RefCell<Subscriptions>,
    this: Weak<LibraryView>,
}

impl LibraryView {
    pub(crate) fn new(
        tree: &Rc<CategoryTree>,
        category: &Rc<Category>,
        all: bool,
        order: SortOrder,
        visibility: &Rc<Visibility>,
        turn: &Rc<Turn>,
    ) -> Rc<LibraryView> {
        let pool = if all {
            let mut entries = Vec::new();
            let mut nodes = vec![category.clone()];
            while let Some(node) = nodes.pop() {
                entries.extend(node.entries().snapshot());
                nodes.extend(node.all_children().snapshot());
            }
            let pool = ObservableVec::new();
            pool.replace_all(entries);
            pool
        } else {
            category.entries().clone()
        };
        let sorted = pool.sorted(move |a, b| Self::compare(order, a, b));
        let games = sorted.filtered({
            let visibility = visibility.clone();
            move |entry| visibility.shows(entry)
        });
        let head = ObservableVec::new();
        if !all && category.has_all() {
            head.push(Entry::All(category.clone()));
        }
        let children: Rc<dyn List<Entry>> = if all {
            ObservableVec::new()
        } else {
            category
                .children()
                .mapped(|child| Entry::Category(child.clone()))
        };
        let entries = Concat::new(vec![head.clone(), children, games.clone()]);
        let view = Rc::new_cyclic(|this| LibraryView {
            category: category.clone(),
            tree: tree.clone(),
            all,
            pool,
            sorted,
            games,
            head,
            entries,
            visibility: visibility.clone(),
            order: Cell::new(order),
            turn: turn.clone(),
            sections: Value::new(Rc::from([])),
            game_count: Value::new(0),
            online_only_count: Value::new(0),
            subscriptions: RefCell::new(Subscriptions::default()),
            this: this.clone(),
        });
        view.count();

        let mut subscriptions = view.subscriptions.borrow_mut();
        if all {
            subscriptions.add(tree.placements().subscribe_weak(
                &view,
                |view, change| match change {
                    Placement::Added(node, entry) if node.is_within(&view.category) => {
                        view.pool.push(entry.clone())
                    }
                    Placement::Removed(node, entry) if node.is_within(&view.category) => {
                        view.pool.remove(entry);
                    }
                    _ => {}
                },
            ));
        } else {
            subscriptions.add(
                category
                    .children()
                    .changed()
                    .subscribe_weak(&view, |view, _| view.update_head()),
            );
        }
        for list in [&view.entries, &(view.pool.clone() as Rc<dyn List<Entry>>)] {
            subscriptions.add(
                list.changed()
                    .subscribe_weak(&view, |view, _| view.defer(0, LibraryView::count)),
            );
        }
        subscriptions.add(
            visibility
                .changed()
                .subscribe_weak(&view, |view, _| view.defer(1, LibraryView::refilter)),
        );
        drop(subscriptions);
        view
    }

    pub fn category(&self) -> Rc<Category> {
        self.category.clone()
    }

    /// True for the view of an "All" entry.
    pub fn is_all(&self) -> bool {
        self.all
    }

    pub fn entries(&self) -> Rc<dyn List<Entry>> {
        self.entries.clone()
    }

    pub fn position(&self, id: EntryId) -> Option<usize> {
        (0..self.entries.len())
            .find(|&at| self.entries.get(at).is_some_and(|entry| entry.id() == id))
    }

    /// The index for jumping; recomputed once per turn.
    pub fn sections(&self) -> &Value<Rc<[Section]>> {
        &self.sections
    }

    /// Games shown; a game with two copies in a folder view counts once.
    pub fn game_count(&self) -> &Value<u32> {
        &self.game_count
    }

    /// Games here that exist only online (also counted while the switch is on Local).
    pub fn online_only_count(&self) -> &Value<u32> {
        &self.online_only_count
    }

    pub(crate) fn set_order(&self, order: SortOrder) {
        if self.order.replace(order) != order {
            self.sorted
                .set_order(move |a, b| Self::compare(order, a, b));
        }
    }

    /// The game changed (`None`: its copies): its entries here find their place and visibility
    /// again. No order and no filter follows the cover or the metadata state, which the metadata
    /// service changes for thousands of games; each refresh searches the view's lists.
    pub(crate) fn refresh(&self, game: &Game, change: Option<&GameChange>) {
        if matches!(
            change,
            Some(GameChange::Cover | GameChange::MetadataState | GameChange::MatchState)
        ) {
            return;
        }
        for (node, entry) in self.tree.places(game) {
            let here = if self.all {
                node.is_within(&self.category)
            } else {
                Rc::ptr_eq(&node, &self.category)
            };
            if here {
                self.pool.notify_changed(&entry);
            }
        }
    }

    fn compare(order: SortOrder, a: &Entry, b: &Entry) -> Ordering {
        let games = match (a.game(), b.game()) {
            (Some(a), Some(b)) => order.compare(a, b),
            _ => Ordering::Equal,
        };
        games.then_with(|| match (a, b) {
            (Entry::Copy(_, a), Entry::Copy(_, b)) => a.id().cmp(b.id()),
            _ => Ordering::Equal,
        })
    }

    fn defer(&self, part: u32, work: fn(&LibraryView)) {
        let this = self.this.clone();
        self.turn.defer(TurnKey::new(self, part), move || {
            if let Some(view) = this.upgrade() {
                work(&view);
            }
        });
    }

    fn update_head(&self) {
        match (self.category.has_all(), self.head.is_empty()) {
            (true, true) => self.head.push(Entry::All(self.category.clone())),
            (false, false) => {
                self.head.remove_at(0);
            }
            _ => {}
        }
    }

    /// Tests all entries again after a change of the switch, the ticks or the filter.
    fn refilter(&self) {
        let visibility = self.visibility.clone();
        self.games.set_keep(move |entry| visibility.shows(entry));
    }

    /// Sections and counts.
    fn count(&self) {
        let (order, now) = (self.order.get(), now());
        let mut sections: Vec<Section> = Vec::new();
        let mut games = 0;
        let mut copies = HashSet::new();
        for (at, entry) in self.entries.snapshot().iter().enumerate() {
            let Some(game) = entry.game() else {
                continue;
            };
            if !matches!(entry, Entry::Copy(..)) || copies.insert(*game.id()) {
                games += 1;
            }
            if let Some(label) = order.section_of(game, now)
                && sections.last().is_none_or(|section| section.label != label)
            {
                sections.push(Section { label, first: at });
            }
        }
        let online: HashSet<_> = self
            .pool
            .snapshot()
            .iter()
            .filter_map(|entry| {
                let game = entry.game()?;
                let online = self.visibility.verdict(game).online_only(entry);
                online.then(|| *game.id())
            })
            .collect();
        self.sections.set(sections.into());
        self.game_count.set(games);
        self.online_only_count.set(online.len() as u32);
    }
}

#[cfg(test)]
impl LibraryView {
    /// Asserts the content of a node: "All", the visible children, the visible games in order;
    /// and sections and counts.
    pub(crate) fn assert_content(&self) {
        let mut expected = Vec::new();
        if !self.all {
            if self.category.has_all() {
                expected.push(Entry::All(self.category.clone()));
            }
            let children = self.category.children().snapshot();
            expected.extend(children.into_iter().map(Entry::Category));
        }
        let order = self.order.get();
        let mut games: Vec<Entry> = self
            .pool
            .snapshot()
            .into_iter()
            .filter(|entry| self.visibility.shows(entry))
            .collect();
        games.sort_by(|a, b| Self::compare(order, a, b));
        let first = expected.len();
        expected.extend(games);
        let entries = self.entries.snapshot();
        assert_eq!(entries, expected, "content of {self:?}");

        let ids: HashSet<EntryId> = entries.iter().map(Entry::id).collect();
        assert_eq!(ids.len(), entries.len(), "ids are unique");

        // Each section is one run of its label, games without a label only at the end.
        let now = now();
        let labels: Vec<_> = entries[first..]
            .iter()
            .map(|entry| order.section_of(entry.game().unwrap(), now))
            .collect();
        let sections = self.sections.get();
        let mut expected = Vec::new();
        for (at, label) in labels.iter().enumerate() {
            if let Some(label) = *label
                && (at == 0 || labels[at - 1] != Some(label))
            {
                expected.push(Section {
                    label,
                    first: first + at,
                });
            }
        }
        assert_eq!(*sections, *expected, "sections of {self:?}");
        let distinct: HashSet<SectionLabel> =
            sections.iter().map(|section| section.label).collect();
        assert_eq!(distinct.len(), sections.len(), "a label once");
        if let Some(end) = labels.iter().position(Option::is_none) {
            assert!(
                labels[end..].iter().all(Option::is_none),
                "no label only at the end"
            );
        }
        if order == SortOrder::MostPlayed {
            assert!(sections.is_empty());
        }

        let games: HashSet<_> = entries[first..]
            .iter()
            .map(|entry| *entry.game().unwrap().id())
            .collect();
        assert_eq!(self.game_count.get() as usize, games.len());
        let online: HashSet<_> = self
            .pool
            .snapshot()
            .iter()
            .filter(|entry| {
                entry
                    .game()
                    .is_some_and(|game| self.visibility.verdict(game).online_only(entry))
            })
            .map(|entry| *entry.game().unwrap().id())
            .collect();
        assert_eq!(self.online_only_count.get() as usize, online.len());
    }
}

/// The time for the date sections.
fn now() -> Timestamp {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    Timestamp(since.map_or(0, |since| since.as_secs() as i64))
}

impl PartialEq for LibraryView {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl std::fmt::Debug for LibraryView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("LibraryView")
            .field(self.category.id())
            .finish()
    }
}
