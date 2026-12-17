//! The stick catalog 2.1 for ARL on the THEA1200 (`docs/design/stick-catalog.md`): fixed-size
//! big-endian records, strings by offset, lists stored sorted and as ranges, pictures as raw RGB565,
//! so that a 68020 program reads it without parsing, decoding or sorting.

mod pack;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use arl_model::{AmigaModel, Chipset, Kind, Timestamp, Year};

pub use pack::PicturePack;

use crate::StoreError;
use crate::safe_file::SafeFile;
use crate::stick_state::Session;

/// The catalog of one stick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StickCatalog {
    pub created: Timestamp,
    /// In the order of their sort titles.
    pub games: Vec<CatalogGame>,
    /// The trees with a tab in the order of the tabs, then those listed only under Browse by.
    pub trees: Vec<CatalogTree>,
    /// By tree; in a tree parents before children, and the children of one parent one after the
    /// other in the order to show them. `add_tree` keeps this order.
    pub categories: Vec<CatalogCategory>,
    pub tiles: Pictures,
    pub covers: Pictures,
}

/// One game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogGame {
    /// ARL's game id.
    pub id: u32,
    pub title: String,
    /// Empty when unknown.
    pub publisher: String,
    /// One sentence why the game cannot start on the THEA1200; empty when it can.
    pub reason: String,
    /// The preferred one first; none when the game cannot start.
    pub launches: Vec<CatalogLaunch>,
    /// Paragraphs separated by `\n`; empty for none.
    pub description: String,
    /// The line under the description: "From Wikipedia, CC BY-SA 4.0".
    pub credit: String,
    pub tile: Option<u32>,
    pub cover: Option<u32>,
    pub year: Option<Year>,
    /// Its deepest genre category: an index into the categories.
    pub genre: Option<u16>,
    /// RGB565: tints the glow of the focused tile.
    pub ambient: u16,
    pub ntsc: bool,
    pub favourite: bool,
    pub cd32_pad: bool,
    pub mouse: bool,
    /// 1 for the game played last in ARL's database, 2 for the one before; 0 never played.
    pub recent: u16,
    pub kind: Kind,
    /// What the user's copy is; none for a code this reader does not know.
    pub media: Option<CatalogMedia>,
    /// Floppy disks; 1 for a CD.
    pub disks: u8,
    pub chipset: Option<Chipset>,
    pub model: Option<AmigaModel>,
    /// 0 when unknown; 2 for two at once or in turns, 3 for three or more.
    pub players: u8,
    /// The index letter: `A` to `Z`, or `#`.
    pub section: u8,
}

/// A start through WHDLoad: from a drawer on the stick (method 1), from an LhA archive on the
/// stick that the front end unpacks to `RAM:` (method 2, when `archive` is set), or ARL's generic
/// slave from its drawer with the game's disk images where they are (method 3, when `data` is set).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CatalogLaunch {
    pub made_from: MadeFrom,
    /// Disk images in the drawer; 0 for an install as the user has it.
    pub disks: u8,
    /// Whether the quit key brings the user back to ARL.
    pub returns: Returns,
    /// The WHDLoad drawer, from the stick root; in an archive, from the archive's root ("" for it).
    pub drawer: String,
    /// The slave's file name in the drawer.
    pub slave: String,
    /// All options after the slave name.
    pub options: String,
    /// The quit key's name as shown: "F10".
    pub quit_key: String,
    /// The key that puts in the next disk, as shown; empty when there is none.
    pub disk_key: String,
    /// The file the slave needs in `DEVS:Kickstarts/`; empty for none.
    pub kickstart: String,
    /// The size of that file; 0 when not known.
    pub kickstart_size: u32,
    /// Memory the slave asks for, base and expansion, in bytes; 0 when not known.
    pub memory: u32,
    /// The `.lha` holding the drawer, from the stick root; empty for a drawer on the stick.
    pub archive: String,
    /// The bytes of the archive's files; 0 for a drawer on the stick.
    pub unpacked: u32,
    /// The folder for the saves of a game started from its archive, from the stick root.
    pub saves: String,
    /// For the generic slave: the folder of the game's disk images, from the stick root, which is
    /// WHDLoad's data folder.
    pub data: String,
}

impl CatalogLaunch {
    /// Where its files are on the stick: the archive, else the disk images' folder, else the
    /// drawer.
    pub fn place(&self) -> &str {
        match (self.archive.as_str(), self.data.as_str()) {
            ("", "") => &self.drawer,
            ("", data) => data,
            (archive, _) => archive,
        }
    }
}

/// What a WHDLoad drawer was made from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MadeFrom {
    /// A WHDLoad install as the user has it.
    #[default]
    Install,
    /// A WHDLoad install filled with data from the user's disk images.
    FilledInstall,
    /// ARL's generic slave with the disk images as `Disk.1`, `Disk.2`, …
    GenericSlave,
}

/// Whether a game started this way returns to ARL with the quit key (`decisions.md`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Returns {
    #[default]
    NotTested,
    Returns,
    /// It takes over the keyboard: the way back is HOME → Start Workbench, a restart.
    DoesNotReturn,
}

/// What the user's copy of a game is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CatalogMedia {
    Floppies,
    Cd,
    WhdloadInstall,
    HardFile,
}

/// A tab, or a tree listed under Browse by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogTree {
    /// As the location line shows it: "Recently played".
    pub name: String,
    /// As its tab shows it: "Recent"; empty for a tree listed only under Browse by.
    pub tab: String,
    pub kind: TreeKind,
}

/// What a tree holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TreeKind {
    /// The categories with its index.
    Categories,
    /// Game indexes, ascending.
    Games(Vec<u32>),
    /// Made by the front end from the recent ranks and its state file.
    RecentlyPlayed,
    /// Made by the front end from the flags and its state file.
    Favourites,
    /// The last tab, "Browse by": it opens the list of all trees.
    BrowseBy,
}

/// A node of a tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogCategory {
    pub parent: Option<u16>,
    pub tree: u16,
    pub name: String,
    /// Its own games, ascending; the games below it are in its children.
    pub games: Vec<u32>,
    pub tile: Option<u32>,
    /// The slot of its "All" tile; none for a category without children.
    pub all_tile: Option<u32>,
}

/// A category with its children, before `StickCatalog::add_tree` puts them in order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CategoryNode {
    pub name: String,
    pub games: Vec<u32>,
    pub children: Vec<CategoryNode>,
}

/// A picture of `tiles.dat` by what it shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tile {
    Game(u32),
    Category(u16),
    /// The "All" tile of a category.
    All(u16),
}

/// The pictures of a pack: their size, and the number of slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pictures {
    pub width: u16,
    pub height: u16,
    pub slots: u32,
}

// The codes on the stick are the positions in these tables.
const KINDS: [Kind; 4] = [
    Kind::Game,
    Kind::Application,
    Kind::Demo,
    Kind::DiskMagazine,
];
const MEDIA: [CatalogMedia; 4] = [
    CatalogMedia::Floppies,
    CatalogMedia::Cd,
    CatalogMedia::WhdloadInstall,
    CatalogMedia::HardFile,
];
const CHIPSETS: [Chipset; 3] = [Chipset::Ocs, Chipset::Ecs, Chipset::Aga];
const MODELS: [AmigaModel; 7] = [
    AmigaModel::A500,
    AmigaModel::A500Plus,
    AmigaModel::A600,
    AmigaModel::A1200,
    AmigaModel::A4000,
    AmigaModel::Cd32,
    AmigaModel::Cdtv,
];
const MADE_FROM: [MadeFrom; 3] = [
    MadeFrom::Install,
    MadeFrom::FilledInstall,
    MadeFrom::GenericSlave,
];
const RETURNS: [Returns; 3] = [Returns::NotTested, Returns::Returns, Returns::DoesNotReturn];
/// "None" for a 2-byte and a 4-byte index.
const NONE16: u16 = 0xFFFF;
const NONE32: u32 = 0xFFFF_FFFF;
/// The code written for a value ARL does not know: no code of 2.0.
const UNKNOWN: u8 = 0xFF;

impl StickCatalog {
    /// The folder of the catalog, relative to the stick root.
    pub const FOLDER: &'static str = "ARL/catalog";
    /// The pictures of `tiles.dat` and `covers.dat` (`thea1200-frontend.md` 1.2).
    pub const TILE: (u16, u16) = (144, 180);
    pub const COVER: (u16, u16) = (224, 280);
    pub const TILES: &'static str = "tiles.dat";
    pub const COVERS: &'static str = "covers.dat";
    /// The most games a catalog holds: no file reaches 2 GiB, which AmigaOS 3.1 cannot seek.
    pub const MAX_GAMES: usize = 16_000;
    const HEADER: &'static str = "catalog.hdr";
    const HEADER_SIZE: usize = 64;
    const MAGIC: &'static [u8; 4] = b"ARLC";
    const MAJOR: u16 = 2;
    const MINOR: u16 = 1;
    const GAME_SIZE: usize = 64;
    const LAUNCH_SIZE: usize = 48;
    /// The launch record of 2.0, without archive, unpacked size and saves.
    const LAUNCH_SIZE_2_0: usize = 36;
    const TREE_SIZE: usize = 24;
    const CATEGORY_SIZE: usize = 36;
    /// The launch methods: WHDLoad from a drawer, WHDLoad from an archive, the generic slave with
    /// disk images in their folder.
    const WHDLOAD: u8 = 1;
    const WHDLOAD_ARCHIVE: u8 = 2;
    const WHDLOAD_DISKS: u8 = 3;
    /// Seconds from 1970 to the Amiga's epoch, 1978-01-01.
    const AMIGA_EPOCH: i64 = 252_460_800;

    /// An empty catalog with picture packs of the sizes of `thea1200-frontend.md`.
    pub fn new(created: Timestamp) -> StickCatalog {
        let pictures = |(width, height)| Pictures {
            width,
            height,
            slots: 0,
        };
        StickCatalog {
            created,
            games: Vec::new(),
            trees: Vec::new(),
            categories: Vec::new(),
            tiles: pictures(Self::TILE),
            covers: pictures(Self::COVER),
        }
    }

    /// Adds a tree of categories: the children of `root` are its top categories. Its index.
    pub fn add_tree(&mut self, name: &str, tab: &str, root: CategoryNode) -> u16 {
        let tree = self.trees.len() as u16;
        self.trees.push(CatalogTree {
            name: name.to_string(),
            tab: tab.to_string(),
            kind: TreeKind::Categories,
        });
        // Breadth first, all children of a parent at once: they end up next to one another.
        let mut queue = VecDeque::from([(None, root.children)]);
        while let Some((parent, children)) = queue.pop_front() {
            for mut child in children {
                let index = self.categories.len() as u16;
                child.games.sort_unstable();
                child.games.dedup();
                self.categories.push(CatalogCategory {
                    parent,
                    tree,
                    name: child.name,
                    games: child.games,
                    tile: None,
                    all_tile: None,
                });
                queue.push_back((Some(index), child.children));
            }
        }
        tree
    }

    /// Keeps the games for which `keep` holds, by index, and renumbers the game lists of the trees
    /// and categories. The new index of each game, by the old one.
    pub fn retain_games(&mut self, keep: &[bool]) -> Vec<Option<u32>> {
        let mut next = 0;
        let index: Vec<Option<u32>> = (keep.iter())
            .map(|&kept| {
                kept.then(|| {
                    next += 1;
                    next - 1
                })
            })
            .collect();
        let mut kept = keep.iter();
        self.games.retain(|_| *kept.next().unwrap_or(&false));
        let renumber = |games: &mut Vec<u32>| {
            *games = (games.iter())
                .filter_map(|&game| *index.get(game as usize)?)
                .collect()
        };
        for tree in &mut self.trees {
            if let TreeKind::Games(games) = &mut tree.kind {
                renumber(games);
            }
        }
        for category in &mut self.categories {
            renumber(&mut category.games);
        }
        index
    }

    /// The games in each category and below it, ascending, by category index.
    pub fn category_games(&self) -> Vec<Vec<u32>> {
        let mut all: Vec<Vec<u32>> = (self.categories.iter())
            .map(|category| category.games.clone())
            .collect();
        // Children come after their parents: backwards, a category is complete before its parent
        // takes its games.
        for index in (0..all.len()).rev() {
            all[index].sort_unstable();
            all[index].dedup();
            if let Some(parent) = self.categories[index].parent {
                let games = all[index].clone();
                all[usize::from(parent)].extend(games);
            }
        }
        all
    }

    /// The tiles the front end reads first after a start, in the order its grid reads them: the
    /// rows around the focus where the user was (`session`, written with the catalog `old`), then
    /// the first rows of Recently played, Favourites and All (`thea1200-frontend.md` 5.5). Each
    /// tile once.
    pub fn first_tiles(&self, session: Option<(&StickCatalog, &Session)>) -> Vec<Tile> {
        // The grid: 7 columns, 3 rows shown; it reads the rows shown, the next, the two above and
        // the one after that (`grid_want`).
        const COLUMNS: usize = 7;
        let rows = |tiles: Vec<Tile>, focus: usize| {
            let top = (focus / COLUMNS).saturating_sub(1);
            let order = [Some(top), Some(top + 1), Some(top + 2), Some(top + 3)]
                .into_iter()
                .chain([top.checked_sub(1), top.checked_sub(2), Some(top + 4)]);
            (order.flatten())
                .flat_map(|row| tiles.iter().skip(row * COLUMNS).take(COLUMNS))
                .copied()
                .collect::<Vec<Tile>>()
        };
        let mut first = Vec::new();
        if let Some((tiles, focus)) = session.and_then(|(old, session)| self.place(old, session)) {
            let at = tiles.iter().position(|tile| Some(*tile) == focus);
            first.extend(rows(tiles, at.unwrap_or(0)));
        }
        for kind in [
            TreeKind::RecentlyPlayed,
            TreeKind::Favourites,
            TreeKind::Games(Vec::new()),
        ] {
            let tree = (self.trees.iter()).position(|tree| {
                std::mem::discriminant(&tree.kind) == std::mem::discriminant(&kind)
            });
            if let Some(tree) = tree {
                first.extend(rows(self.view(tree as u16, None, false), 0));
            }
        }
        let mut seen = HashSet::new();
        first.retain(|tile| seen.insert(*tile));
        first
    }

    /// The tiles of a view as the front end shows them: a tree's top, or a category (its "All"
    /// tile, its children, its own games), or all games in and below it.
    fn view(&self, tree: u16, category: Option<u16>, all: bool) -> Vec<Tile> {
        let games = |games: &[u32]| games.iter().map(|&game| Tile::Game(game)).collect();
        let children = |parent: Option<u16>| {
            (0..self.categories.len() as u16).filter(move |&index| {
                let other = &self.categories[usize::from(index)];
                other.tree == tree && other.parent == parent
            })
        };
        match category {
            Some(category) if all => games(&self.category_games()[usize::from(category)]),
            Some(category) => {
                let mut tiles: Vec<Tile> = children(Some(category)).map(Tile::Category).collect();
                if !tiles.is_empty() {
                    tiles.insert(0, Tile::All(category));
                }
                tiles.extend(games(&self.categories[usize::from(category)].games));
                tiles
            }
            None => match &self.trees[usize::from(tree)].kind {
                TreeKind::Categories => children(None).map(Tile::Category).collect(),
                TreeKind::Games(list) => games(list),
                TreeKind::RecentlyPlayed => {
                    let mut ranked: Vec<u32> = (0..self.games.len() as u32)
                        .filter(|&game| self.games[game as usize].recent > 0)
                        .collect();
                    ranked.sort_by_key(|&game| self.games[game as usize].recent);
                    games(&ranked)
                }
                TreeKind::Favourites => (0..self.games.len() as u32)
                    .filter(|&game| self.games[game as usize].favourite)
                    .map(Tile::Game)
                    .collect(),
                TreeKind::BrowseBy => Vec::new(),
            },
        }
    }

    /// The tiles of the view where `session`, written with the catalog `old`, was, and its
    /// focused tile, in this catalog: trees and categories by their names, games by id.
    fn place(&self, old: &StickCatalog, session: &Session) -> Option<(Vec<Tile>, Option<Tile>)> {
        let name = &old.trees.get(usize::from(session.tree))?.name;
        let tree = (self.trees.iter())
            .position(|tree| &tree.name == name && tree.kind != TreeKind::BrowseBy)?
            as u16;
        // The names from the tree's top down to a category of `old`, followed in this catalog.
        let find = |category: u16| {
            let mut names = Vec::new();
            let mut at = Some(category);
            while let Some(index) = at {
                let category = old.categories.get(usize::from(index))?;
                if category.tree != session.tree {
                    return None;
                }
                names.push(&category.name);
                at = category.parent;
            }
            for name in names.into_iter().rev() {
                at = Some((self.categories.iter()).position(|other| {
                    other.tree == tree && other.parent == at && &other.name == name
                })? as u16);
            }
            at
        };
        let category = session.category.and_then(find);
        let focus = match (session.focused_category, session.focused_game) {
            (Some(focused), _) => find(focused).map(|index| match category == Some(index) {
                true => Tile::All(index),
                false => Tile::Category(index),
            }),
            (None, Some(id)) => (self.games.iter())
                .position(|game| game.id == id)
                .map(|game| Tile::Game(game as u32)),
            (None, None) => None,
        };
        let tiles = self.view(tree, category, session.all && category.is_some());
        Some((tiles, focus))
    }

    /// Writes the catalog files into `folder`, the header last. The picture packs are written
    /// before, through `PicturePack`; `tiles` and `covers` give their slot counts.
    pub fn write(&self, folder: &Path) -> Result<(), StoreError> {
        assert!(
            self.games.len() <= Self::MAX_GAMES
                && self.categories.len() < usize::from(NONE16)
                && self.trees.len() < usize::from(NONE16),
            "the plan keeps a catalog within its limits"
        );
        Self::remove_header(folder)?;
        let code = |position: Option<usize>| position.map_or(UNKNOWN, |position| position as u8);
        let mut strings = Strings::default();
        let mut texts = Vec::new();
        let mut games = Vec::with_capacity(self.games.len() * Self::GAME_SIZE);
        let mut launches = Vec::new();
        for game in &self.games {
            let description = latin1(&game.description, true);
            let description = &description[..description.len().min(usize::from(u16::MAX))];
            let (text, length) = match description.len() {
                0 => (0, 0),
                length => {
                    let offset = texts.len() as u32;
                    texts.extend(description);
                    // Not counted in the length: a C program can use it as a string.
                    texts.push(0);
                    (offset, length as u16)
                }
            };
            let count = game.launches.len().min(usize::from(u8::MAX));
            let first = match count {
                0 => 0,
                _ => (launches.len() / Self::LAUNCH_SIZE) as u32,
            };
            for launch in &game.launches[..count] {
                let method = match (launch.archive.is_empty(), launch.data.is_empty()) {
                    (true, true) => Self::WHDLOAD,
                    (true, false) => Self::WHDLOAD_DISKS,
                    (false, _) => Self::WHDLOAD_ARCHIVE,
                };
                launches.extend([
                    method,
                    code(MADE_FROM.iter().position(|made| *made == launch.made_from)),
                    launch.disks,
                    code(
                        RETURNS
                            .iter()
                            .position(|returns| *returns == launch.returns),
                    ),
                ]);
                for text in [
                    &launch.drawer,
                    &launch.slave,
                    &launch.options,
                    &launch.quit_key,
                    &launch.disk_key,
                    &launch.kickstart,
                ] {
                    launches.extend(strings.add(text).to_be_bytes());
                }
                launches.extend(launch.kickstart_size.to_be_bytes());
                launches.extend(launch.memory.to_be_bytes());
                // The archive's field holds the disk images' folder of method 3.
                let place = match method {
                    Self::WHDLOAD_DISKS => &launch.data,
                    _ => &launch.archive,
                };
                launches.extend(strings.add(place).to_be_bytes());
                launches.extend(launch.unpacked.to_be_bytes());
                launches.extend(strings.add(&launch.saves).to_be_bytes());
            }
            let flags = u16::from(game.ntsc)
                | u16::from(game.favourite) << 1
                | u16::from(game.cd32_pad) << 2
                | u16::from(game.mouse) << 3;
            games.extend(game.id.to_be_bytes());
            for text in [&game.title, &game.publisher, &game.reason] {
                games.extend(strings.add(text).to_be_bytes());
            }
            games.extend(first.to_be_bytes());
            games.extend(text.to_be_bytes());
            games.extend(strings.add(&game.credit).to_be_bytes());
            games.extend(game.tile.unwrap_or(NONE32).to_be_bytes());
            games.extend(game.cover.unwrap_or(NONE32).to_be_bytes());
            for word in [
                length,
                game.year.map_or(0, |year| year.0),
                game.genre.unwrap_or(NONE16),
                game.ambient,
                flags,
                game.recent,
            ] {
                games.extend(word.to_be_bytes());
            }
            games.extend([
                count as u8,
                code(KINDS.iter().position(|kind| *kind == game.kind)),
                code(MEDIA.iter().position(|media| Some(*media) == game.media)),
                game.disks,
                code(
                    CHIPSETS
                        .iter()
                        .position(|chipset| Some(*chipset) == game.chipset),
                ),
                code(MODELS.iter().position(|model| Some(*model) == game.model)),
                game.players,
                game.section,
            ]);
            games.extend([0; 8]);
        }

        // Ranges: an empty one is first 0, count 0.
        let mut entries = Vec::new();
        let mut list = |games: &[u32]| match games.len() {
            0 => (0, 0),
            count => {
                let first = (entries.len() / 4) as u32;
                entries.extend(games.iter().flat_map(|game| game.to_be_bytes()));
                (first, count as u32)
            }
        };
        let mut tops = vec![(0u16, 0u16); self.trees.len()];
        let mut children = vec![(0u16, 0u16); self.categories.len()];
        for (index, category) in self.categories.iter().enumerate() {
            let range = match category.parent {
                None => &mut tops[usize::from(category.tree)],
                Some(parent) => &mut children[usize::from(parent)],
            };
            if range.1 == 0 {
                range.0 = index as u16;
            }
            debug_assert_eq!(
                usize::from(range.0 + range.1),
                index,
                "siblings are together"
            );
            range.1 += 1;
        }
        let mut trees = Vec::with_capacity(self.trees.len() * Self::TREE_SIZE);
        for (tree, (first, count)) in self.trees.iter().zip(tops) {
            let (kind, (first, count), listed) = match &tree.kind {
                TreeKind::Categories => (0, (first, count), (0, 0)),
                TreeKind::Games(games) => {
                    let mut games = games.clone();
                    games.sort_unstable();
                    games.dedup();
                    (1, (0, 0), list(&games))
                }
                TreeKind::RecentlyPlayed => (2, (0, 0), (0, 0)),
                TreeKind::Favourites => (3, (0, 0), (0, 0)),
                TreeKind::BrowseBy => (4, (0, 0), (0, 0)),
            };
            trees.extend(strings.add(&tree.name).to_be_bytes());
            trees.extend(strings.add(&tree.tab).to_be_bytes());
            trees.extend([kind, 0]);
            trees.extend(first.to_be_bytes());
            trees.extend(count.to_be_bytes());
            trees.extend([0; 2]);
            trees.extend(listed.0.to_be_bytes());
            trees.extend(listed.1.to_be_bytes());
        }
        let all = self.category_games();
        let mut categories = Vec::with_capacity(self.categories.len() * Self::CATEGORY_SIZE);
        for ((category, (first, count)), below) in self.categories.iter().zip(children).zip(all) {
            let mut own = category.games.clone();
            own.sort_unstable();
            own.dedup();
            let own = list(&own);
            // Without children the two lists are one.
            let all = match count {
                0 => own,
                _ => list(&below),
            };
            categories.extend(category.parent.unwrap_or(NONE16).to_be_bytes());
            categories.extend(category.tree.to_be_bytes());
            categories.extend(strings.add(&category.name).to_be_bytes());
            categories.extend(first.to_be_bytes());
            categories.extend(count.to_be_bytes());
            for long in [own.0, own.1, all.0, all.1] {
                categories.extend(long.to_be_bytes());
            }
            categories.extend(category.tile.unwrap_or(NONE32).to_be_bytes());
            categories.extend(category.all_tile.unwrap_or(NONE32).to_be_bytes());
        }

        for (name, bytes) in [
            ("games.dat", &games),
            ("launch.dat", &launches),
            ("trees.dat", &trees),
            ("cats.dat", &categories),
            ("catgames.dat", &entries),
            ("strings.dat", &strings.bytes),
            ("texts.dat", &texts),
        ] {
            SafeFile::save(&folder.join(name), bytes)?;
        }
        let created = (self.created.0 - Self::AMIGA_EPOCH).clamp(0, u32::MAX.into()) as u32;
        let mut header = Vec::with_capacity(Self::HEADER_SIZE);
        header.extend(Self::MAGIC);
        header.extend(Self::MAJOR.to_be_bytes());
        header.extend(Self::MINOR.to_be_bytes());
        for long in [
            created,
            self.games.len() as u32,
            (launches.len() / Self::LAUNCH_SIZE) as u32,
            self.trees.len() as u32,
            self.categories.len() as u32,
            (entries.len() / 4) as u32,
            strings.bytes.len() as u32,
            texts.len() as u32,
            self.tiles.slots,
            self.covers.slots,
        ] {
            header.extend(long.to_be_bytes());
        }
        for word in [
            Self::GAME_SIZE as u16,
            Self::LAUNCH_SIZE as u16,
            Self::TREE_SIZE as u16,
            Self::CATEGORY_SIZE as u16,
            self.tiles.width,
            self.tiles.height,
            self.covers.width,
            self.covers.height,
        ] {
            header.extend(word.to_be_bytes());
        }
        SafeFile::save(&folder.join(Self::HEADER), &header)
    }

    /// Takes the header away: without it there is no catalog, so a pulled stick never pairs a
    /// header with the files of another catalog.
    fn remove_header(folder: &Path) -> Result<(), StoreError> {
        match fs::remove_file(folder.join(Self::HEADER)) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(error.into()),
            _ => Ok(()),
        }
    }

    /// When the catalog in `folder` was written and its number of games, from its header alone;
    /// none without a catalog of this major version (also while one is being written).
    pub fn made(folder: &Path) -> Option<(Timestamp, u32)> {
        let header = fs::read(folder.join(Self::HEADER)).ok()?;
        let valid = header.len() >= Self::HEADER_SIZE
            && header.starts_with(Self::MAGIC)
            && word(&header, 4) == Self::MAJOR;
        valid.then(|| {
            let created = Timestamp(Self::AMIGA_EPOCH + i64::from(long(&header, 8)));
            (created, long(&header, 12))
        })
    }

    /// The reference reader: reads any catalog of major version 2, also 2.0 with its shorter launch
    /// records. Fields and files of a later
    /// minor version are passed over; games and trees of an unknown kind and launch records of an
    /// unknown method are left out, and so are the references to them. A bad reference counts as
    /// none; a bad header, a short file, a list outside `catgames.dat` or a game index past
    /// `games.dat` is a damaged catalog.
    pub fn read(folder: &Path) -> Result<StickCatalog, StoreError> {
        let damaged = |what: &str| StoreError::Damaged(format!("stick catalog: {what}"));
        let header = fs::read(folder.join(Self::HEADER))?;
        if header.len() < Self::HEADER_SIZE || !header.starts_with(Self::MAGIC) {
            return Err(damaged("no header"));
        }
        let major = word(&header, 4);
        if major != Self::MAJOR {
            return Err(damaged(&format!("version {major}.{}", word(&header, 6))));
        }
        let count = |at: usize| long(&header, at) as usize;
        let size = |at: usize| usize::from(word(&header, at));
        let (game_size, launch_size, tree_size, category_size) =
            (size(48), size(50), size(52), size(54));
        if game_size < Self::GAME_SIZE
            || launch_size < Self::LAUNCH_SIZE_2_0
            || tree_size < Self::TREE_SIZE
            || category_size < Self::CATEGORY_SIZE
        {
            return Err(damaged("records too small"));
        }
        // A file shorter than the header says is damage; a longer one may be of a later version.
        let file = |name: &str, count: usize, size: usize| -> Result<Vec<u8>, StoreError> {
            let bytes = fs::read(folder.join(name))?;
            match count.checked_mul(size) {
                Some(needed) if bytes.len() >= needed => Ok(bytes),
                _ => Err(damaged(&format!("{name} too short"))),
            }
        };
        let games = file("games.dat", count(12), game_size)?;
        let launches = file("launch.dat", count(16), launch_size)?;
        let trees = file("trees.dat", count(20), tree_size)?;
        let categories = file("cats.dat", count(24), category_size)?;
        let entries = file("catgames.dat", count(28), 4)?;
        let strings = file("strings.dat", count(32), 1)?;
        let texts = file("texts.dat", count(36), 1)?;
        let strings = &strings[..count(32)];
        let texts = &texts[..count(36)];
        if strings.last() != Some(&0) {
            return Err(damaged("strings.dat not ended"));
        }
        // As the C reader: a game index past games.dat is damage, not a reference to drop.
        let entries = &entries[..count(28) * 4];
        if (entries.as_chunks::<4>().0.iter())
            .any(|game| u32::from_be_bytes(*game) as usize >= count(12))
        {
            return Err(damaged(
                "catgames.dat lists a game that games.dat does not have",
            ));
        }
        let pictures = |name: &str, at: usize| -> Result<Pictures, StoreError> {
            let pictures = Pictures {
                width: word(&header, 56 + 4 * at),
                height: word(&header, 58 + 4 * at),
                slots: long(&header, 40 + 4 * at),
            };
            let bytes = u64::from(pictures.slots)
                * u64::from(pictures.width)
                * u64::from(pictures.height)
                * 2;
            match bytes {
                0 => Ok(pictures),
                _ if fs::metadata(folder.join(name))?.len() >= bytes => Ok(pictures),
                _ => Err(damaged(&format!("{name} too short"))),
            }
        };
        let tiles = pictures(Self::TILES, 0)?;
        let covers = pictures(Self::COVERS, 1)?;
        let text = |offset: u32| -> String {
            let tail = strings.get(offset as usize..).unwrap_or_default();
            let end = tail.iter().position(|&byte| byte == 0).unwrap_or(0);
            // ISO-8859-1 is the first 256 code points.
            tail[..end].iter().map(|&byte| char::from(byte)).collect()
        };
        let slot =
            |slot: u32, pictures: &Pictures| Some(slot).filter(|&slot| slot < pictures.slots);
        let entry_count = count(28) as u64;
        let range = |record: &[u8], at: usize| -> Result<&[u8], StoreError> {
            let (first, length) = (u64::from(long(record, at)), u64::from(long(record, at + 4)));
            match length {
                0 => Ok(&[]),
                _ if first + length <= entry_count => {
                    Ok(&entries[first as usize * 4..(first + length) as usize * 4])
                }
                _ => Err(damaged("list outside catgames.dat")),
            }
        };

        // Which stored games, trees and categories are kept, and their new indexes.
        let kept_games: Vec<Option<u32>> = (games.chunks_exact(game_size).take(count(12)))
            .scan(0, |kept, record| {
                Some(KINDS.get(usize::from(record[49])).map(|_| {
                    *kept += 1;
                    *kept - 1
                }))
            })
            .collect();
        let game_list = |listed: &[u8]| -> Vec<u32> {
            (listed.as_chunks::<4>().0.iter())
                .filter_map(|game| *kept_games.get(u32::from_be_bytes(*game) as usize)?)
                .collect()
        };
        let mut catalog = StickCatalog {
            created: Timestamp(Self::AMIGA_EPOCH + i64::from(long(&header, 8))),
            games: Vec::new(),
            trees: Vec::new(),
            categories: Vec::new(),
            tiles,
            covers,
        };
        let mut kept_trees = Vec::with_capacity(count(20));
        for record in trees.chunks_exact(tree_size).take(count(20)) {
            let kind = match record[8] {
                0 => TreeKind::Categories,
                1 => TreeKind::Games(game_list(range(record, 16)?)),
                2 => TreeKind::RecentlyPlayed,
                3 => TreeKind::Favourites,
                4 => TreeKind::BrowseBy,
                _ => {
                    kept_trees.push(None);
                    continue;
                }
            };
            kept_trees.push(Some(catalog.trees.len() as u16));
            catalog.trees.push(CatalogTree {
                name: text(long(record, 0)),
                tab: text(long(record, 4)),
                kind,
            });
        }
        let mut kept_categories: Vec<Option<u16>> = Vec::with_capacity(count(24));
        for record in categories.chunks_exact(category_size).take(count(24)) {
            // Parents come first: a parent that is not kept yet is a bad one.
            let parent = match word(record, 0) {
                NONE16 => Some(None),
                parent => kept_categories
                    .get(usize::from(parent))
                    .copied()
                    .flatten()
                    .map(Some),
            };
            let tree = kept_trees
                .get(usize::from(word(record, 2)))
                .copied()
                .flatten();
            let own = range(record, 12)?;
            range(record, 20)?;
            let (Some(parent), Some(tree)) = (parent, tree) else {
                kept_categories.push(None);
                continue;
            };
            kept_categories.push(Some(catalog.categories.len() as u16));
            catalog.categories.push(CatalogCategory {
                parent,
                tree,
                name: text(long(record, 4)),
                games: game_list(own),
                tile: slot(long(record, 28), &tiles),
                all_tile: slot(long(record, 32), &tiles),
            });
        }
        let launch_count = count(16) as u64;
        for (record, kept) in games.chunks_exact(game_size).zip(&kept_games) {
            if kept.is_none() {
                continue;
            }
            let (first, length) = (u64::from(long(record, 16)), u64::from(record[48]));
            let records = if first + length <= launch_count {
                &launches[first as usize * launch_size..][..length as usize * launch_size]
            } else {
                &[]
            };
            let (description, length) = (long(record, 20) as usize, usize::from(word(record, 36)));
            let flags = word(record, 44);
            catalog.games.push(CatalogGame {
                id: long(record, 0),
                title: text(long(record, 4)),
                publisher: text(long(record, 8)),
                reason: text(long(record, 12)),
                launches: (records.chunks_exact(launch_size))
                    .filter(|launch| {
                        [Self::WHDLOAD, Self::WHDLOAD_ARCHIVE, Self::WHDLOAD_DISKS]
                            .contains(&launch[0])
                    })
                    .map(|launch| CatalogLaunch {
                        // A later way to make a drawer starts the same.
                        made_from: MADE_FROM
                            .get(usize::from(launch[1]))
                            .copied()
                            .unwrap_or_default(),
                        disks: launch[2],
                        // A later answer is no answer this reader knows.
                        returns: RETURNS
                            .get(usize::from(launch[3]))
                            .copied()
                            .unwrap_or_default(),
                        drawer: text(long(launch, 4)),
                        slave: text(long(launch, 8)),
                        options: text(long(launch, 12)),
                        quit_key: text(long(launch, 16)),
                        disk_key: text(long(launch, 20)),
                        kickstart: text(long(launch, 24)),
                        kickstart_size: long(launch, 28),
                        memory: long(launch, 32),
                        ..match (launch_size >= Self::LAUNCH_SIZE, launch[0]) {
                            (true, Self::WHDLOAD_ARCHIVE) => CatalogLaunch {
                                archive: text(long(launch, 36)),
                                unpacked: long(launch, 40),
                                saves: text(long(launch, 44)),
                                ..CatalogLaunch::default()
                            },
                            (true, Self::WHDLOAD_DISKS) => CatalogLaunch {
                                data: text(long(launch, 36)),
                                ..CatalogLaunch::default()
                            },
                            _ => CatalogLaunch::default(),
                        }
                    })
                    .collect(),
                description: (texts.get(description..description + length))
                    .map(|bytes| bytes.iter().map(|&byte| char::from(byte)).collect())
                    .unwrap_or_default(),
                credit: text(long(record, 24)),
                tile: slot(long(record, 28), &tiles),
                cover: slot(long(record, 32), &covers),
                year: Some(Year(word(record, 38))).filter(|year| year.0 != 0),
                genre: (kept_categories.get(usize::from(word(record, 40)))).and_then(|kept| *kept),
                ambient: word(record, 42),
                ntsc: flags & 1 != 0,
                favourite: flags & 2 != 0,
                cd32_pad: flags & 4 != 0,
                mouse: flags & 8 != 0,
                recent: word(record, 46),
                kind: KINDS[usize::from(record[49])],
                media: MEDIA.get(usize::from(record[50])).copied(),
                disks: record[51],
                chipset: CHIPSETS.get(usize::from(record[52])).copied(),
                model: MODELS.get(usize::from(record[53])).copied(),
                players: record[54],
                section: record[55],
            });
        }
        Ok(catalog)
    }
}

impl StickCatalog {
    /// `text` as the catalog stores it: in ISO-8859-1, as `read` gives it back.
    pub fn stored(text: &str) -> String {
        latin1(text, true).into_iter().map(char::from).collect()
    }
}

impl CategoryNode {
    /// Lists `game` in the last category of `path` below this one, adding the categories that
    /// are missing; with an empty path in this one.
    pub fn add(&mut self, path: impl IntoIterator<Item = impl AsRef<str>>, game: u32) {
        let node = path.into_iter().fold(self, |node, name| {
            let name = name.as_ref();
            match node.children.iter().position(|child| child.name == name) {
                Some(found) => &mut node.children[found],
                None => {
                    node.children.push(CategoryNode {
                        name: name.to_string(),
                        ..CategoryNode::default()
                    });
                    node.children.last_mut().expect("just added")
                }
            }
        });
        node.games.push(game);
    }
}

/// `strings.dat` being built: each text once; offset 0 is the empty string.
struct Strings {
    bytes: Vec<u8>,
    offsets: HashMap<Vec<u8>, u32>,
}

impl Default for Strings {
    fn default() -> Strings {
        Strings {
            bytes: vec![0],
            offsets: HashMap::new(),
        }
    }
}

impl Strings {
    /// The offset of `text` in ISO-8859-1.
    fn add(&mut self, text: &str) -> u32 {
        let latin1 = latin1(text, false);
        if latin1.is_empty() {
            return 0;
        }
        let bytes = &mut self.bytes;
        *self.offsets.entry(latin1).or_insert_with_key(|latin1| {
            let offset = bytes.len() as u32;
            bytes.extend(latin1);
            bytes.push(0);
            offset
        })
    }
}

/// `text` in the printable codes of ISO-8859-1, with `\n` between paragraphs if `paragraphs`:
/// letters outside it lose their accents, typographic quotes and dashes become `'` `"` `-`,
/// other spaces a space, other characters `?`.
fn latin1(text: &str, paragraphs: bool) -> Vec<u8> {
    // The base letters of Latin Extended-A, U+0100 to U+017F.
    const EXTENDED_A: &[u8; 128] = b"AaAaAaCcCcCcCcDdDdEeEeEeEeEeGgGgGgGgHhHhIiIiIiIiIiJjJjKkkLlLlLlLlLlNnNnNnnNnOoOoOoOoRrRrRrSsSsSsSsTtTtTtUuUuUuUuUuUuWwYyYZzZzZzs";
    let mut latin1 = Vec::with_capacity(text.len());
    for c in text.chars() {
        match c {
            ' '..='~' | '\u{A0}'..='\u{FF}' => latin1.push(c as u8),
            '\n' if paragraphs => latin1.push(b'\n'),
            'Œ' => latin1.extend(b"OE"),
            'œ' => latin1.extend(b"oe"),
            '\u{100}'..='\u{17F}' => latin1.push(EXTENDED_A[c as usize - 0x100]),
            '‘' | '’' | '‚' | '′' => latin1.push(b'\''),
            '“' | '”' | '„' | '″' => latin1.push(b'"'),
            '‐' | '‑' | '–' | '—' | '−' => latin1.push(b'-'),
            '…' => latin1.extend(b"..."),
            '™' => latin1.extend(b"TM"),
            c if c.is_whitespace() => latin1.push(b' '),
            _ => latin1.push(b'?'),
        }
    }
    latin1
}

fn word(bytes: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([bytes[at], bytes[at + 1]])
}

fn long(bytes: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}
