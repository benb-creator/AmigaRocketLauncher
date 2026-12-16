use std::cell::{Cell, OnceCell, RefCell};
use std::cmp::Ordering;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use arl_observable::{Filtered, List, ListExt, ObservableVec, Value};

use crate::{
    AmigaModel, CategoryId, ControlDevice, Entry, Game, GenreId, Kind, Language, Players, SourceId,
    TreeId, Year,
};

/// The name of a category: a key the UI turns into words, or a text from the data.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum CategoryName {
    /// The root of a tree.
    Tree(TreeId),
    Genre(GenreId),
    /// The first year of a decade.
    Decade(u16),
    Year(Year),
    Players(Players),
    Model(AmigaModel),
    Control(ControlDevice),
    Language(Language),
    Kind(Kind),
    /// A source at the top of the Folders tree; its name and state are the `Source`'s.
    Source(SourceId),
    /// A publisher or folder name.
    Text(Arc<str>),
}

/// A node of a category tree.
///
/// The tree counts and ranks the visible games below a node as they change and publishes `count`
/// and `mosaic` once per turn.
pub struct Category {
    id: CategoryId,
    name: CategoryName,
    parent: Option<Weak<Category>>,
    /// All children, also those without visible games, in the order of the tree.
    children: Rc<ObservableVec<Rc<Category>>>,
    /// The children with visible games; made when first asked for.
    visible: OnceCell<Rc<Filtered<Rc<Category>>>>,
    /// The entries assigned to this node itself, visible or not.
    entries: Rc<ObservableVec<Entry>>,
    count: Value<u32>,
    mosaic: Value<Rc<[Rc<Game>]>>,
    has_all: bool,
    /// The visible games below as counted now.
    counted: Cell<u32>,
    /// The best visible games below as far as known now, best first.
    best: RefCell<Vec<Rc<Game>>>,
    /// True when `best` lost a game and must be found again among all games below.
    rescan: Cell<bool>,
    /// True while a change waits to be published.
    dirty: Cell<bool>,
    this: Weak<Category>,
}

impl Category {
    /// The number of games in a mosaic.
    const MOSAIC: usize = 4;

    pub fn new(
        id: CategoryId,
        name: CategoryName,
        parent: Option<&Rc<Category>>,
        has_all: bool,
    ) -> Rc<Category> {
        Rc::new_cyclic(|this| Category {
            id,
            name,
            parent: parent.map(Rc::downgrade),
            children: ObservableVec::new(),
            visible: OnceCell::new(),
            entries: ObservableVec::new(),
            count: Value::new(0),
            mosaic: Value::new(Rc::from([])),
            has_all,
            counted: Cell::new(0),
            best: RefCell::new(Vec::new()),
            rescan: Cell::new(false),
            dirty: Cell::new(false),
            this: this.clone(),
        })
    }

    pub fn id(&self) -> &CategoryId {
        &self.id
    }

    pub fn name(&self) -> CategoryName {
        self.name.clone()
    }

    /// The nodes from the root down to this one.
    pub fn path(&self) -> Vec<Rc<Category>> {
        let mut path: Vec<Rc<Category>> = self.this.upgrade().into_iter().collect();
        while let Some(parent) = path.last().and_then(|node| node.parent()) {
            path.push(parent);
        }
        path.reverse();
        path
    }

    /// The children with visible games.
    pub fn children(&self) -> Rc<dyn List<Rc<Category>>> {
        self.visible
            .get_or_init(|| self.children.filtered(|child| child.count.get() > 0))
            .clone()
    }

    /// Visible games below this node.
    pub fn count(&self) -> &Value<u32> {
        &self.count
    }

    /// Up to four games for the tile: games with a cover image first, then the best rated.
    pub fn mosaic(&self) -> &Value<Rc<[Rc<Game>]>> {
        &self.mosaic
    }

    /// True if the node shows an "All" entry: it can have children and has some with visible games.
    pub fn has_all(&self) -> bool {
        self.has_all && !self.children().is_empty()
    }

    pub(crate) fn parent(&self) -> Option<Rc<Category>> {
        self.parent.as_ref().and_then(Weak::upgrade)
    }

    /// All children, also those without visible games.
    pub(crate) fn all_children(&self) -> &Rc<ObservableVec<Rc<Category>>> {
        &self.children
    }

    /// The entries assigned to this node itself, visible or not.
    pub(crate) fn entries(&self) -> &Rc<ObservableVec<Entry>> {
        &self.entries
    }

    /// Creates a child and inserts it after the children that come before it in `order`.
    pub(crate) fn add_child(
        self: &Rc<Self>,
        id: CategoryId,
        name: CategoryName,
        order: &dyn Fn(&CategoryName, &CategoryName) -> Ordering,
    ) -> Rc<Category> {
        let (mut low, mut high) = (0, self.children.len());
        while low < high {
            let middle = (low + high) / 2;
            match self.children.get(middle) {
                Some(child) if order(&child.name, &name) != Ordering::Greater => low = middle + 1,
                _ => high = middle,
            }
        }
        let child = Category::new(id, name, Some(self), true);
        self.children.insert(low, child.clone());
        child
    }

    /// True if this node is `other` or below it.
    pub(crate) fn is_within(&self, other: &Category) -> bool {
        let mut node = self.this.upgrade();
        while let Some(current) = node {
            if std::ptr::eq(&*current, other) {
                return true;
            }
            node = current.parent();
        }
        false
    }

    /// A game became visible below this node.
    pub(crate) fn cover(&self, game: &Rc<Game>) {
        self.counted.set(self.counted.get() + 1);
        self.offer(game);
    }

    /// A game below this node is not visible any more.
    pub(crate) fn uncover(&self, game: &Rc<Game>) {
        self.counted.set(self.counted.get() - 1);
        if self.best.borrow().contains(game) {
            self.rescan.set(true);
        }
    }

    /// The rating or cover of a visible game below changed.
    pub(crate) fn rerank(&self, game: &Rc<Game>) {
        if self.best.borrow().contains(game) {
            self.rescan.set(true);
        } else {
            self.offer(game);
        }
    }

    pub(crate) fn needs_rescan(&self) -> bool {
        self.rescan.get()
    }

    /// Ranks the visible games below again from all of them.
    pub(crate) fn rescan(&self, mut games: Vec<Rc<Game>>) {
        games.sort_by(|a, b| Self::before(a, b));
        games.dedup();
        games.truncate(Self::MOSAIC);
        self.best.replace(games);
        self.rescan.set(false);
    }

    /// Notes a change to publish; true if the node was not waiting already.
    pub(crate) fn mark(&self) -> bool {
        !self.dirty.replace(true)
    }

    /// Publishes count and mosaic; true if the node gained its first or lost its last visible game.
    pub(crate) fn publish(&self) -> bool {
        self.dirty.set(false);
        let (old, new) = (self.count.get(), self.counted.get());
        self.count.set(new);
        let best: Rc<[Rc<Game>]> = self.best.borrow().iter().cloned().collect();
        self.mosaic.set(best);
        (old == 0) != (new == 0)
    }

    /// Takes the game into `best` if it ranks there.
    fn offer(&self, game: &Rc<Game>) {
        let mut best = self.best.borrow_mut();
        if self.rescan.get() || best.contains(game) {
            return;
        }
        let at = best.partition_point(|other| Self::before(other, game) == Ordering::Less);
        if at < Self::MOSAIC {
            best.insert(at, game.clone());
            best.truncate(Self::MOSAIC);
        }
    }

    /// The order of the mosaic: a cover image first, then the best rating, then the older id.
    pub(crate) fn before(a: &Game, b: &Game) -> Ordering {
        let rating = |game: &Game| game.rating().unwrap_or(-1.0);
        let image = |game: &Game| game.cover().image.is_some();
        image(b)
            .cmp(&image(a))
            .then_with(|| rating(b).total_cmp(&rating(a)))
            .then_with(|| a.id().cmp(b.id()))
    }
}

impl PartialEq for Category {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl std::fmt::Debug for Category {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Category").field(self.id()).finish()
    }
}
