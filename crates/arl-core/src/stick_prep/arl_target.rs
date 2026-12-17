//! The target "ARL on the THEA1200" of "Prepare stick for THEA1200": the stick for ARL's own front
//! end there (`thea1200-frontend.md`). WHDLoad drawers made from the user's installs, with their
//! launch records; the catalog 2.0 in the user's language, with pictures, descriptions and the
//! reason of every game that cannot start; `ARL/` with the program, its scripts and UI data,
//! WHDLoad and the Kickstarts. It takes back what the front end recorded in `ARL/state/` (R07).

use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use arl_formats::{
    Container, ContainerEntry, ContainerError, Containers, FolderContainer, Limits, Slave,
};
use arl_model::{
    CategoryId, CategoryName, CoverKind, DiskImage, Game, KickstartVersion, Kind, Media, Source,
    Timestamp, TreeId, WhdloadPacking,
};
use arl_observable::ObservableVec;
use arl_store::StoreError;
use arl_store::catalog::{
    CatalogLaunch, CatalogTree, CategoryNode, MadeFrom, PicturePack, Returns, StickCatalog,
    TreeKind,
};
use arl_store::safe_file::SafeFile;
use arl_store::stick_state::{StateGame, StickState};

use super::{Candidate, Entry, KitSources, Origin, PrepObstacle, Shape, Stop, Work, Written};
use crate::whdload_kit::{KickstartFile, KickstartMissing, KitError, WhdloadKit};
use crate::{Context, Stage};

/// What ARL's UI gives a stick for its front end: the catalog's words in the user's language
/// (`stick-catalog.md` 3) and the painter of its pictures. Used on the main thread.
pub trait StickLook {
    /// A tree's name as the location line shows it: "Recently played".
    fn tree(&self, tree: TreeId) -> String;
    /// The label of a tree's tab: "Recent".
    fn tab(&self, tree: TreeId) -> String;
    /// The last tab, which lists every tree: "Browse by".
    fn browse_by(&self) -> String;
    /// The tree of the games that cannot start: "Can't start on THEA1200".
    fn cannot_start(&self) -> String;
    fn category(&self, name: &CategoryName) -> String;
    /// The count on a category tile: "214 games".
    fn games(&self, count: u32) -> String;
    /// The word of an "All" tile.
    fn all(&self) -> String;
    /// One sentence why a game cannot start on the THEA1200.
    fn reason(&self, obstacle: StartObstacle) -> String;
    /// The line under a description: "From Wikipedia, CC BY-SA 4.0".
    fn credit(&self, source: &str, licence: &str) -> String;
    /// Above the title of ARL's generated cover: the main genre, or the kind.
    fn cover_label(&self, game: &Game) -> Option<String>;
    /// Changes when the painter draws differently, so that the pictures on sticks are drawn anew.
    fn version(&self) -> u32;
    /// Draws the pictures and the UI files, on a worker; `data` is the install's data folder, with
    /// the fonts and icons.
    fn painter(&self, data: &Path) -> Box<dyn StickPainter>;
}

/// Draws a stick's pictures (RGB565, big-endian, `stick-catalog.md` 7) and its UI files.
pub trait StickPainter: Send {
    /// A game's tile and detail cover: of its cover image, else ARL's generated cover.
    fn game(&mut self, art: &GameArt) -> GamePictures;
    /// A category tile: a mosaic of up to four covers, the name and the count.
    fn category(&mut self, name: &str, count: &str, covers: &[GameArt]) -> Vec<u8>;
    /// The "All" tile of a category with children.
    fn all(&mut self, word: &str, count: &str) -> Vec<u8>;
    /// The files of `ARL/ui/` by name: fonts, icons, shapes, the fonts' licences.
    fn ui(&mut self) -> Vec<(String, Vec<u8>)>;
}

/// What a game's pictures are made of.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct GameArt {
    /// Its cover image, or a screenshot.
    pub image: Option<PathBuf>,
    /// The image is a screenshot, which goes into ARL's generated cover.
    pub screenshot: bool,
    /// Raised when the image changes.
    pub version: u32,
    pub title: String,
    /// The id of the main genre: "shooter".
    pub genre: Option<String>,
    pub label: Option<String>,
    pub year: Option<u16>,
    pub publisher: Option<String>,
}

/// A game's pictures for the stick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GamePictures {
    /// 144×180.
    pub tile: Vec<u8>,
    /// 224×280.
    pub cover: Vec<u8>,
    /// RGB565.
    pub ambient: u16,
}

/// Why a game cannot start from ARL on the THEA1200 (`thea1200-frontend.md` 3.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StartObstacle {
    /// Floppy disk images without a WHDLoad install: ARL does not fill installs from disks yet.
    FloppiesWithoutInstall,
    /// Copy-protected disk images (IPF, SCP, FDI) without a WHDLoad install.
    CopyProtected,
    CdWithoutInstall,
    HardFile,
    /// A WHDLoad install packed with LZX, which ARL cannot unpack.
    Lzx,
    /// The install has file names that FAT or exFAT cannot hold.
    FileNames,
    /// The Kickstart its slave needs is not among the user's ROMs.
    Kickstart(Option<KickstartVersion>),
    /// WHDLoad's files for the Kickstart its slave needs are not fetched yet.
    KickstartFiles(Option<KickstartVersion>),
    /// Its files cannot be read.
    Unreadable,
    /// It was started on the THEA1200 and did not start there.
    FailedOnDevice,
}

/// A WHDLoad install of the user as the stick gets it.
#[derive(Clone, Debug)]
pub(super) struct Install {
    /// The folder or archive of its files.
    source: Origin,
    /// The folder of the slave in `source`; "" for its root.
    folder: String,
    /// The files and folders below `folder`, by their names in `source`.
    entries: Vec<ContainerEntry>,
    slave: String,
    quit_key: String,
    memory: u32,
    kickstart: Option<KickstartFile>,
    /// The drawer's path when the install is a folder on the stick being prepared: it starts there.
    pub(super) in_place: Option<String>,
    /// Its files come out of an archive.
    unpacks: bool,
}

/// An install's drawer on the stick.
#[derive(Clone, Debug)]
pub(super) struct Drawer {
    pub(super) launch: CatalogLaunch,
    pub(super) kickstart: Option<KickstartFile>,
    install: Install,
    /// Files and folders of the install not yet in the drawer: what is there stays, also the
    /// saves a game wrote into its files.
    missing: Vec<ContainerEntry>,
}

/// What the stick's ARL part needs on the worker, made on the main thread.
pub(super) struct ArlPart {
    /// Games, trees and categories in the user's words; launch records and pictures come on the worker.
    catalog: StickCatalog,
    /// By game.
    arts: Vec<GameArt>,
    /// By category.
    tiles: Vec<TileOrder>,
    words: Words,
    version: u32,
    painter: Box<dyn StickPainter>,
    front_end: Vec<(String, PathBuf)>,
    kit: KitSources,
    device: DeviceState,
    /// The play data of the front end for the library, given once the state files are gone.
    played: Vec<Played>,
}

/// The sentences the worker may still need.
struct Words {
    cannot_start: String,
    unreadable: String,
}

/// A category tile to draw.
struct TileOrder {
    name: String,
    count: String,
    /// Up to four games for the mosaic.
    covers: Vec<usize>,
    /// The word of its "All" tile, for a category with children.
    all: Option<String>,
}

/// What the front end recorded for one game, for the library.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Played {
    pub(super) game: u32,
    pub(super) starts: u16,
    /// Placed by its start number before the time of the preparation: the device's clock is not
    /// known to be right.
    pub(super) last_played: Option<Timestamp>,
    pub(super) favourite: Option<bool>,
}

/// What the front end recorded on the THEA1200 (`stick-catalog.md` 8), matched to this
/// preparation's games, and the launch records that did not start there.
#[derive(Clone, Debug, Default)]
pub(super) struct DeviceState {
    state: StickState,
    /// Game id, drawer and slave of every launch record that failed on the THEA1200, also those of
    /// earlier preparations (`ARL/catalog/failed.txt`, for ARL on the PC).
    pub(super) failed: BTreeSet<(u32, String, String)>,
    /// The ambient colour of each game in the catalog on the stick, for pictures not drawn again.
    ambient: HashMap<u32, u16>,
}

impl Entry {
    /// For the front end: the first copy whose install can go on the stick, else why the chosen
    /// one cannot start; a game without a copy here does not go on the stick.
    pub(super) fn install(&self, kit: &WhdloadKit) -> Result<(usize, Shape), PrepObstacle> {
        let mut first = None;
        for (index, candidate) in self.candidates.iter().enumerate() {
            match candidate.install(kit) {
                Ok(install) => return Ok((index, Shape::Install(Ok(install)))),
                Err(obstacle) => {
                    first.get_or_insert(obstacle);
                }
            }
        }
        let obstacle = first.ok_or(PrepObstacle::OnlineOnly)?;
        Ok((0, Shape::Install(Err(obstacle))))
    }
}

impl Candidate {
    /// For the front end: this copy's WHDLoad install and the drawer it makes, or why the game
    /// cannot start from it.
    pub(super) fn install(&self, kit: &WhdloadKit) -> Result<Install, StartObstacle> {
        // Slaves are small; their header and strings are near the start.
        const SLAVE_LIMIT: usize = 1 << 20;
        use StartObstacle::*;
        let package = match &self.media {
            Media::Whdload(package) => package,
            Media::Floppies(set) => {
                let protected = (set.disks.iter().chain(&set.save_disks)).any(|disk| {
                    matches!(disk.image, DiskImage::Ipf | DiskImage::Scp | DiskImage::Fdi)
                });
                return Err(if protected {
                    CopyProtected
                } else {
                    FloppiesWithoutInstall
                });
            }
            Media::Cd(_) => return Err(CdWithoutInstall),
            Media::HardFile(_) => return Err(HardFile),
        };
        let file = &package.file;
        let path = self.root.join(file.path.as_str());
        // An archive of one install, a folder, or a folder in an archive (`Media::needs_extraction`).
        let (source, base) = match (package.packed, file.inner.split_last()) {
            (WhdloadPacking::Lzx, _) => return Err(Lzx),
            (WhdloadPacking::Folder, Some((last, outer))) => {
                let inner = outer.to_vec();
                (Origin { file: path, inner }, format!("{last}/"))
            }
            _ => {
                let inner = file.inner.clone();
                (Origin { file: path, inner }, String::new())
            }
        };
        let mut container = source.container().map_err(|_| Unreadable)?;
        let entries = container.entries().map_err(|_| Unreadable)?;
        let slave = (package.slaves.iter())
            .find_map(|slave| {
                entries.iter().find(|entry| {
                    !entry.is_folder
                        && entry.name.starts_with(&base)
                        && entry.name.rsplit('/').next() == Some(slave.name.as_str())
                })
            })
            .ok_or(Unreadable)?
            .clone();
        let (folder, name) = slave.name.rsplit_once('/').unwrap_or(("", &slave.name));
        let header = (container.read(&slave, SLAVE_LIMIT).ok())
            .and_then(|bytes| Slave::parse(&bytes))
            .ok_or(Unreadable)?;
        let prefix = match folder {
            "" => String::new(),
            folder => format!("{folder}/"),
        };
        let entries: Vec<ContainerEntry> = (entries.into_iter())
            .filter(|entry| entry.name.len() > prefix.len() && entry.name.starts_with(&prefix))
            .collect();
        // FAT and exFAT refuse these characters and names that end in a dot or a space, and do
        // not tell upper from lower case.
        let fits = |part: &str| {
            !part.ends_with(['.', ' '])
                && !part.contains(|c: char| c.is_control() || "\"*:<>?\\|".contains(c))
        };
        let mut names = HashSet::new();
        for entry in &entries {
            let name = &entry.name[prefix.len()..];
            if !name.split('/').all(fits) || !names.insert(name.to_lowercase()) {
                return Err(FileNames);
            }
        }
        let version =
            |image: arl_formats::KickstartImage| image.revision().and_then(KickstartVersion::of);
        let kickstart = kit.kickstart(&header).map_err(|missing| match missing {
            KickstartMissing::NotFound(image) | KickstartMissing::Shadowed(image) => {
                Kickstart(version(image))
            }
            KickstartMissing::NoRelocation(image) => KickstartFiles(version(image)),
        })?;
        let in_place = (self.on_target && source.is_folder()).then(|| match folder {
            "" => file.path.as_str().to_string(),
            folder => format!("{}/{folder}", file.path.as_str()),
        });
        Ok(Install {
            folder: folder.to_string(),
            entries,
            slave: name.to_string(),
            // WHDLoad's own quit key when the slave names none.
            quit_key: header.quit_key_name().unwrap_or_else(|| "F10".to_string()),
            memory: header.memory(),
            kickstart,
            in_place,
            unpacks: !source.is_folder(),
            source,
        })
    }
}

impl Origin {
    /// True for a folder on disk, not an archive.
    fn is_folder(&self) -> bool {
        self.inner.is_empty() && self.file.is_dir()
    }

    /// This origin as a container: a folder on disk, or an archive and the archives inside it.
    fn container(&self) -> Result<Box<dyn Container>, ContainerError> {
        let limits = Limits::default();
        match self.is_folder() {
            true => Ok(Box::new(FolderContainer::new(&self.file, &limits))),
            false => Containers::open_path(&self.file, &self.inner, &limits),
        }
    }
}

impl Install {
    /// The drawer at `path` on the stick at `root`; what is there already stays.
    pub(super) fn drawer(self, path: String, root: &Path) -> Drawer {
        // Every start writes no icons and waits for no splash screen (`thea1200-frontend.md` 6).
        const OPTIONS: &str = "Preload NoWriteInfo SplashDelay=0";
        let missing = match &self.in_place {
            Some(_) => Vec::new(),
            None => (self.entries.iter())
                .filter(|entry| !root.join(&path).join(self.relative(entry)).exists())
                .cloned()
                .collect(),
        };
        let launch = CatalogLaunch {
            made_from: MadeFrom::Install,
            disks: 0,
            returns: Drawer::returns(),
            drawer: path,
            slave: self.slave.clone(),
            options: OPTIONS.to_string(),
            quit_key: self.quit_key.clone(),
            disk_key: String::new(),
            kickstart: (self.kickstart.as_ref()).map_or(String::new(), |file| file.name.clone()),
            kickstart_size: self.kickstart.as_ref().map_or(0, |file| file.size),
            memory: self.memory,
            ..CatalogLaunch::default()
        };
        Drawer {
            launch,
            kickstart: self.kickstart.clone(),
            install: self,
            missing,
        }
    }

    /// An entry's name in the drawer.
    fn relative<'a>(&self, entry: &'a ContainerEntry) -> &'a str {
        match self.folder.as_str() {
            "" => &entry.name,
            folder => &entry.name[folder.len() + 1..],
        }
    }
}

impl Drawer {
    /// Whether a game started from its drawer comes back to ARL with the quit key. R08 plugs in
    /// the check on the PC here (research step 5: started in Amiberry, then the quit key gives
    /// return code 0 = returns); until then every launch record is not tested.
    fn returns() -> Returns {
        Returns::NotTested
    }

    /// The bytes still to write.
    pub(super) fn size(&self) -> u64 {
        self.missing.iter().map(|entry| entry.size).sum()
    }

    /// True when its files are unpacked from an archive, not copied from a folder.
    pub(super) fn unpacks(&self) -> bool {
        !self.missing.is_empty() && self.install.unpacks
    }

    /// True when files of the install are still to be written.
    pub(super) fn writes(&self) -> bool {
        !self.missing.is_empty()
    }

    /// Writes the files the drawer lacks; the container is opened once.
    pub(super) fn write(&self, root: &Path, written: &mut Written) -> Result<(), Stop> {
        if self.missing.is_empty() {
            return Ok(());
        }
        let unreadable = |_| Stop::Game(PrepObstacle::Unreadable);
        let mut container = self.install.source.container().map_err(unreadable)?;
        let drawer = root.join(&self.launch.drawer);
        for entry in &self.missing {
            let target = drawer.join(self.install.relative(entry));
            if entry.is_folder {
                fs::create_dir_all(&target).map_err(StoreError::from)?;
                continue;
            }
            let source = container.open(entry).map_err(unreadable)?;
            let mut file = SafeFile::create(&target)?;
            written.copy(source, &mut file)?;
            file.commit()?;
        }
        Ok(())
    }
}

impl ArlPart {
    /// The catalog of `works` in the user's words (`stick-catalog.md` 6): trees and tabs as the
    /// Library has them, categories by the Library's classifiers, the stick's own folders; the
    /// reasons of the games that cannot start; favourites and recent ranks with what the front end
    /// recorded. `games` and `works` are in the order of their sort titles.
    pub(super) fn new(
        look: &dyn StickLook,
        games: &[Rc<Game>],
        works: &[Work],
        device: DeviceState,
        ctx: &Context,
    ) -> ArlPart {
        // Trees the front end leaves out (`thea1200-frontend.md` 1.4).
        const LEFT_OUT: [TreeId; 3] = [TreeId::RecentlyAdded, TreeId::Controls, TreeId::Languages];
        let created = Timestamp(ctx.environment.clock.now());
        let played = device.played(created);
        let mut catalog = StickCatalog::new(created);
        let mut last_played: Vec<Option<Timestamp>> = Vec::with_capacity(games.len());
        for (game, work) in games.iter().zip(works) {
            let mut record = work.entry.game.clone();
            record.reason = match &work.drawer {
                Some(Err(obstacle)) => look.reason(*obstacle),
                _ => String::new(),
            };
            let mine = played.iter().find(|played| played.game == record.id);
            record.favourite = mine
                .and_then(|played| played.favourite)
                .unwrap_or(record.favourite);
            last_played.push(
                mine.and_then(|played| played.last_played)
                    .or(game.last_played()),
            );
            catalog.games.push(record);
        }
        let mut ranked: Vec<usize> = (0..games.len())
            .filter(|&i| last_played[i].is_some())
            .collect();
        ranked.sort_by_key(|&i| std::cmp::Reverse(last_played[i]));
        for (rank, index) in ranked.into_iter().enumerate() {
            catalog.games[index].recent = (rank + 1).min(usize::from(u16::MAX)) as u16;
        }

        let tree = |tree: TreeId, tab: bool, kind| CatalogTree {
            name: look.tree(tree),
            tab: if tab { look.tab(tree) } else { String::new() },
            kind,
        };
        let mut genres = None;
        for id in TreeId::TABS {
            match id {
                TreeId::RecentlyPlayed => {
                    catalog.trees.push(tree(id, true, TreeKind::RecentlyPlayed))
                }
                TreeId::Favourites => catalog.trees.push(tree(id, true, TreeKind::Favourites)),
                TreeId::All => {
                    let all = (0..games.len() as u32)
                        .filter(|&i| games[i as usize].kind() == Kind::Game)
                        .collect();
                    catalog.trees.push(tree(id, true, TreeKind::Games(all)));
                }
                TreeId::Folders => {
                    let root = Self::folders(works);
                    catalog.add_tree(&look.tree(id), &look.tab(id), root);
                }
                id => {
                    let root = Self::classified(id, games, ctx.library.sources(), look);
                    let index = catalog.add_tree(&look.tree(id), &look.tab(id), root);
                    genres = genres.or((id == TreeId::Genres).then_some(index));
                }
            }
        }
        catalog.trees.push(CatalogTree {
            name: look.browse_by(),
            tab: look.browse_by(),
            kind: TreeKind::BrowseBy,
        });
        let more = (TreeId::all().iter())
            .filter(|id| !TreeId::TABS.contains(id) && !LEFT_OUT.contains(id));
        for &id in more {
            let root = Self::classified(id, games, ctx.library.sources(), look);
            if !root.children.is_empty() {
                let index = catalog.add_tree(&look.tree(id), "", root);
                genres = genres.or((id == TreeId::Genres).then_some(index));
            }
        }
        for (index, category) in catalog.categories.iter().enumerate() {
            if Some(category.tree) == genres {
                for &game in &category.games {
                    catalog.games[game as usize].genre = Some(index as u16);
                }
            }
        }

        // The mosaic of a category: its best rated games.
        let all = look.all();
        let tiles = (catalog.category_games().into_iter().enumerate())
            .map(|(index, mut below)| {
                let category = &catalog.categories[index];
                let count = look.games(below.len() as u32);
                let rating = |game: &u32| games[*game as usize].rating().unwrap_or(-1.0);
                below.sort_by(|a, b| rating(b).total_cmp(&rating(a)).then(a.cmp(b)));
                let has_children =
                    (catalog.categories.iter()).any(|other| other.parent == Some(index as u16));
                TileOrder {
                    name: category.name.clone(),
                    count,
                    covers: below
                        .into_iter()
                        .take(4)
                        .map(|game| game as usize)
                        .collect(),
                    all: has_children.then(|| all.clone()),
                }
            })
            .collect();
        let arts = games.iter().map(|game| Self::art(look, game)).collect();
        ArlPart {
            catalog,
            arts,
            tiles,
            words: Words {
                cannot_start: look.cannot_start(),
                unreadable: look.reason(StartObstacle::Unreadable),
            },
            version: look.version(),
            painter: look.painter(&ctx.environment.install.data),
            front_end: Self::front_end(&ctx.environment.install.root),
            kit: KitSources::of(ctx),
            device,
            played,
        }
    }

    /// What a game's pictures are made of.
    pub(super) fn art(look: &dyn StickLook, game: &Game) -> GameArt {
        let cover = game.cover();
        let image = cover.image.filter(|_| cover.kind != CoverKind::Nothing);
        GameArt {
            screenshot: cover.kind == CoverKind::Screenshot,
            image: image.map(|image| image.to_path_buf()),
            version: cover.version,
            title: game.title().to_string(),
            genre: (game.genre()).and_then(|genre| genre.0.split('/').next().map(str::to_string)),
            label: look.cover_label(game),
            year: game.year().map(|year| year.0),
            publisher: game.publisher().map(|publisher| publisher.to_string()),
        }
    }

    /// The tree `id` of the Library for these games, in its order and the user's words.
    fn classified(
        id: TreeId,
        games: &[Rc<Game>],
        sources: &Rc<ObservableVec<Rc<Source>>>,
        look: &dyn StickLook,
    ) -> CategoryNode {
        let classifier = id.classifier(sources);
        let mut root = Node::default();
        for (index, game) in games.iter().enumerate() {
            for (path, _) in classifier.place(game) {
                root.add(&path.0, index as u32);
            }
        }
        root.into_category(String::new(), &|a, b| classifier.order(a, b), &|name| {
            look.category(name)
        })
    }

    /// The stick's own folders: `Games`, `Programs`, `Demos`, and the folders of letters or genres.
    fn folders(works: &[Work]) -> CategoryNode {
        const KINDS: [&str; 3] = ["Games", "Programs", "Demos"];
        let mut root = Node::default();
        for (index, work) in works.iter().enumerate() {
            let path: Vec<(CategoryId, CategoryName)> = (work.folder.split('/'))
                .filter(|part| !part.is_empty())
                .map(|part| (CategoryId(part.into()), CategoryName::Text(part.into())))
                .collect();
            root.add(&path, index as u32);
        }
        let order = |a: &CategoryName, b: &CategoryName| {
            let (CategoryName::Text(a), CategoryName::Text(b)) = (a, b) else {
                return Ordering::Equal;
            };
            let rank = |name: &str| {
                KINDS
                    .iter()
                    .position(|kind| *kind == name)
                    .unwrap_or(KINDS.len())
            };
            rank(a)
                .cmp(&rank(b))
                .then_with(|| a.to_lowercase().cmp(&b.to_lowercase()))
        };
        let name = |name: &CategoryName| match name {
            CategoryName::Text(text) => text.to_string(),
            _ => String::new(),
        };
        root.into_category(String::new(), &order, &name)
    }

    /// The front end's files for `ARL/`: the package's `amiga/thea1200/ARL/` (R10), else a build
    /// in the repository (`make dist`: `amiga/dist/ARL/`; else `amiga/build/arl` with
    /// `amiga/scripts/`). Without the program `arl` the stick gets the scripts alone.
    pub(super) fn front_end(install_root: &Path) -> Vec<(String, PathBuf)> {
        let amiga = install_root.join("amiga");
        let files = |folder: &Path| -> Vec<(String, PathBuf)> {
            (fs::read_dir(folder).into_iter().flatten().flatten())
                .filter(|entry| entry.path().is_file())
                .map(|entry| {
                    (
                        entry.file_name().to_string_lossy().into_owned(),
                        entry.path(),
                    )
                })
                .collect()
        };
        for folder in [amiga.join("thea1200/ARL"), amiga.join("dist/ARL")] {
            let found = files(&folder);
            if Self::has_program(&found) {
                return found;
            }
        }
        let mut found = files(&amiga.join("scripts"));
        let program = amiga.join("build/arl");
        if program.is_file() {
            found.push(("arl".to_string(), program));
        }
        found
    }

    /// True when the front end's program is among its files.
    pub(super) fn has_program(files: &[(String, PathBuf)]) -> bool {
        files.iter().any(|(name, _)| name == "arl")
    }

    /// Writes what the stick gets besides the drawers: pictures, `ARL/` and the catalog, then
    /// takes back the front end's state. `broken`: the games whose drawers could not be written.
    /// Gives the play data for the library.
    pub(super) fn write(
        mut self,
        root: &Path,
        works: &[Work],
        broken: &HashSet<usize>,
        written: &mut Written,
    ) -> Result<(Vec<Played>, u32), Stop> {
        let folder = root.join(StickCatalog::FOLDER);
        let mut stuck = Vec::new();
        for (index, work) in works.iter().enumerate() {
            let game = &mut self.catalog.games[index];
            match &work.drawer {
                Some(Ok(drawer)) if !broken.contains(&index) => {
                    game.launches = vec![drawer.launch.clone()]
                }
                Some(Ok(_)) => game.reason = self.words.unreadable.clone(),
                _ => {}
            }
            if game.launches.is_empty() {
                stuck.push(index as u32);
            }
        }
        let cannot = stuck.len() as u32;
        if !stuck.is_empty() {
            self.catalog.trees.push(CatalogTree {
                name: self.words.cannot_start.clone(),
                tab: String::new(),
                kind: TreeKind::Games(stuck),
            });
        }

        // Pictures: a slot is drawn only when its picture is new.
        let version = u64::from(self.version);
        let keys: Vec<(u64, u64)> = (self.arts.iter())
            .map(|art| (art.key(version, b"tile"), art.key(version, b"cover")))
            .collect();
        let tile_keys: Vec<(u64, Option<u64>)> = (self.tiles.iter())
            .map(|tile| {
                let covers = tile.covers.iter().map(|&game| keys[game].0);
                let key = |kind: &[u8], word: &str| {
                    Key::new(version)
                        .add(kind)
                        .add(tile.name.as_bytes())
                        .add(word.as_bytes())
                        .add(tile.count.as_bytes())
                };
                let category = covers.fold(key(b"category", ""), |key, cover| {
                    key.add(&cover.to_be_bytes())
                });
                (
                    category.finish(),
                    tile.all.as_ref().map(|all| key(b"all", all).finish()),
                )
            })
            .collect();
        let wanted_tiles: HashSet<u64> = (keys.iter().map(|keys| keys.0))
            .chain(
                tile_keys
                    .iter()
                    .flat_map(|(tile, all)| [Some(*tile), *all])
                    .flatten(),
            )
            .collect();
        let wanted_covers: HashSet<u64> = keys.iter().map(|keys| keys.1).collect();
        let stored = (
            PicturePack::keys(&folder, StickCatalog::TILES, StickCatalog::TILE),
            PicturePack::keys(&folder, StickCatalog::COVERS, StickCatalog::COVER),
        );
        let missing = (keys.iter())
            .filter(|(tile, cover)| !stored.0.contains(tile) || !stored.1.contains(cover))
            .count() as u32;
        let mut tiles = PicturePack::open(
            &folder,
            StickCatalog::TILES,
            StickCatalog::TILE,
            &wanted_tiles,
        )?;
        let mut covers = PicturePack::open(
            &folder,
            StickCatalog::COVERS,
            StickCatalog::COVER,
            &wanted_covers,
        )?;
        let picture = |(width, height): (u16, u16)| u64::from(width) * u64::from(height) * 2;
        let (ctx, mut drawing) = (written.ctx, 0);
        for (index, (tile_key, cover_key)) in keys.iter().enumerate() {
            written.check()?;
            let (art, painter) = (&self.arts[index], &mut self.painter);
            let mut drawn: Option<GamePictures> = None;
            let mut draw = || {
                (drawn.get_or_insert_with(|| {
                    drawing += 1;
                    ctx.set_stage(Stage::Drawing {
                        done: drawing,
                        total: missing,
                    });
                    painter.game(art)
                }))
                .clone()
            };
            let game = &mut self.catalog.games[index];
            game.tile = tiles.place(*tile_key, || Some(draw().tile))?;
            game.cover = covers.place(*cover_key, || Some(draw().cover))?;
            game.ambient = match &drawn {
                Some(pictures) => pictures.ambient,
                None => self
                    .device
                    .ambient
                    .get(&game.id)
                    .copied()
                    .unwrap_or_default(),
            };
            let bytes = picture(StickCatalog::TILE) + picture(StickCatalog::COVER);
            match drawn {
                Some(_) => written.add(bytes),
                None => written.skip(bytes),
            }
        }
        for (index, (tile, (tile_key, all_key))) in self.tiles.iter().zip(tile_keys).enumerate() {
            written.check()?;
            let painter = &mut self.painter;
            let covers: Vec<GameArt> = tile
                .covers
                .iter()
                .map(|&game| self.arts[game].clone())
                .collect();
            let category = &mut self.catalog.categories[index];
            category.tile = tiles.place(tile_key, || {
                Some(painter.category(&tile.name, &tile.count, &covers))
            })?;
            category.all_tile = match (all_key, &tile.all) {
                (Some(key), Some(word)) => {
                    tiles.place(key, || Some(painter.all(word, &tile.count)))?
                }
                _ => None,
            };
        }
        self.catalog.tiles = tiles.finish()?;
        self.catalog.covers = covers.finish()?;

        // `ARL/`: the program and its scripts, the UI data, WHDLoad and the Kickstarts.
        written.ctx.set_stage(Stage::CopyingArl);
        let save = |path: PathBuf, bytes: &[u8]| -> Result<(), Stop> {
            if fs::read(&path).ok().as_deref() != Some(bytes) {
                SafeFile::save(&path, bytes)?;
            }
            Ok(())
        };
        let arl = root.join("ARL");
        // The front end saves its state there and makes no folders (`thea1200-frontend.md` A, B05).
        fs::create_dir_all(root.join(StickState::FOLDER)).map_err(StoreError::from)?;
        for (name, source) in &self.front_end {
            let bytes = fs::read(source).map_err(StoreError::from)?;
            save(arl.join(name), &bytes)?;
        }
        for (name, bytes) in self.painter.ui() {
            save(arl.join("ui").join(name), &bytes)?;
        }
        let kickstarts: Vec<KickstartFile> = (works.iter().enumerate())
            .filter(|(index, _)| !broken.contains(index))
            .filter_map(|(_, work)| work.drawer.as_ref()?.as_ref().ok()?.kickstart.clone())
            .collect();
        match self.kit.kit(root).write(&kickstarts) {
            Ok(()) => {}
            // The front end tells the user at Play; the summary told before.
            Err(KitError::WhdloadMissing) => {
                log::info!("WHDLoad is not fetched: the stick has none")
            }
            Err(KitError::Store(error)) => return Err(error.into()),
        }

        written.ctx.set_stage(Stage::WritingLists);
        self.catalog.write(&folder)?;
        self.device.take(root)?;
        Ok((self.played, cannot))
    }
}

/// A category being made: its children by name, its own games.
#[derive(Default)]
struct Node {
    children: Vec<(CategoryName, Node)>,
    games: Vec<u32>,
}

impl Node {
    /// Lists `game` at the end of `path`, adding the categories that are missing.
    fn add(&mut self, path: &[(CategoryId, CategoryName)], game: u32) {
        let node = path.iter().fold(self, |node, (_, name)| {
            let at = match node.children.iter().position(|(known, _)| known == name) {
                Some(at) => at,
                None => {
                    node.children.push((name.clone(), Node::default()));
                    node.children.len() - 1
                }
            };
            &mut node.children[at].1
        });
        node.games.push(game);
    }

    /// The category of the catalog, its children in `order` and named by `word`.
    fn into_category(
        mut self,
        name: String,
        order: &dyn Fn(&CategoryName, &CategoryName) -> Ordering,
        word: &dyn Fn(&CategoryName) -> String,
    ) -> CategoryNode {
        self.children.sort_by(|a, b| order(&a.0, &b.0));
        CategoryNode {
            name,
            games: self.games,
            children: (self.children.into_iter())
                .map(|(name, node)| node.into_category(word(&name), order, word))
                .collect(),
        }
    }
}

impl GameArt {
    /// The key of one of its pictures in a pack: a hash of what it shows.
    pub(super) fn key(&self, version: u64, picture: &[u8]) -> u64 {
        let text = |text: &Option<String>| text.as_deref().unwrap_or_default().as_bytes().to_vec();
        let image = self.image.as_ref().map_or(Vec::new(), |image| {
            image.to_string_lossy().as_bytes().to_vec()
        });
        Key::new(version)
            .add(picture)
            .add(&image)
            .add(&[u8::from(self.screenshot)])
            .add(&self.version.to_be_bytes())
            .add(self.title.as_bytes())
            .add(&text(&self.genre))
            .add(&text(&self.label))
            .add(&self.year.unwrap_or_default().to_be_bytes())
            .add(&text(&self.publisher))
            .finish()
    }
}

/// FNV-1a over parts, each followed by a 0: stable between builds, unlike `std`'s hasher.
struct Key(u64);

impl Key {
    fn new(version: u64) -> Key {
        Key(0xCBF2_9CE4_8422_2325).add(&version.to_be_bytes())
    }

    fn add(mut self, bytes: &[u8]) -> Key {
        for &byte in bytes.iter().chain([&0]) {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x0100_0000_01B3);
        }
        self
    }

    /// Never 0, which marks a free slot.
    fn finish(self) -> u64 {
        self.0.max(1)
    }
}

impl DeviceState {
    const FAILED: &'static str = "failed.txt";

    /// The state on the stick at `root`, matched to the catalog it was written with: a game whose
    /// title there differs from `titles` (by id) is another game, as after a new database.
    pub(super) fn read(root: &Path, titles: &HashMap<u32, &str>) -> DeviceState {
        let folder = root.join(StickCatalog::FOLDER);
        let mut state = StickState::read(&root.join(StickState::FOLDER));
        let old = StickCatalog::read(&folder).ok();
        let old_games: HashMap<u32, _> = (old.iter().flat_map(|old| &old.games))
            .map(|game| (game.id, game))
            .collect();
        state.games.retain(|game| {
            let stored = titles
                .get(&game.id)
                .map(|title| StickCatalog::stored(title));
            old_games
                .get(&game.id)
                .is_some_and(|old| Some(&old.title) == stored.as_ref())
        });
        let mut failed: BTreeSet<(u32, String, String)> =
            (fs::read_to_string(folder.join(Self::FAILED))
                .unwrap_or_default()
                .lines())
            .filter_map(|line| {
                let mut parts = line.split('\t');
                let id = parts.next()?.parse().ok()?;
                Some((id, parts.next()?.to_string(), parts.next()?.to_string()))
            })
            .collect();
        // Launch records count from 0 in the catalog the state was written with.
        let same = old
            .as_ref()
            .is_some_and(|old| state.catalog == Some(old.created));
        for game in state
            .games
            .iter()
            .filter(|game| same && !matches!(game.result, 0 | 5))
        {
            let launch = (game.launch)
                .and_then(|launch| old_games.get(&game.id)?.launches.get(usize::from(launch)));
            if let Some(launch) = launch {
                failed.insert((game.id, launch.drawer.clone(), launch.slave.clone()));
            }
        }
        DeviceState {
            failed,
            ambient: (old_games.values())
                .map(|game| (game.id, game.ambient))
                .collect(),
            state,
        }
    }

    /// The library's play data of the state's games: starts are counted, not dated, so the last
    /// start gets `now` and each one before it a second less.
    fn played(&self, now: Timestamp) -> Vec<Played> {
        let last = self
            .state
            .games
            .iter()
            .filter_map(|game| game.last_start)
            .max()
            .unwrap_or(0);
        (self.state.games.iter())
            .map(|game: &StateGame| Played {
                game: game.id,
                starts: game.starts,
                last_played: (game.last_start)
                    .map(|start| Timestamp(now.0 - i64::from(last - start.min(last)))),
                favourite: game.favourite,
            })
            .collect()
    }

    /// Keeps the failed launch records and removes the state files: their content is in the
    /// library and the new catalog now, and must not be counted twice.
    fn take(&self, root: &Path) -> Result<(), StoreError> {
        let text: String = (self.failed.iter())
            .map(|(id, drawer, slave)| format!("{id}\t{drawer}\t{slave}\n"))
            .collect();
        let path = root.join(StickCatalog::FOLDER).join(Self::FAILED);
        if fs::read_to_string(&path).unwrap_or_default() != text {
            SafeFile::save(&path, text.as_bytes())?;
        }
        StickState::remove(&root.join(StickState::FOLDER))
    }
}
