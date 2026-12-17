//! "Prepare stick for THEA1200": puts the library's games on a stick for the THEA1200
//! (`thea1200-frontend.md` 4 and 6, R05). Every game is on the stick once, in the formats the
//! THEA1200 Carousel (the device's own menu) loads (`platforms.md` 1: WHDLoad `.lha`, `.adf`,
//! `.hdf`/`.vhd`, `.iso`/`.cue`, `.m3u`), and ARL's front end starts its games from the same files.
//! Three targets: both (the default), ARL on the THEA1200 alone (only the games it can start), the
//! Carousel alone (no `ARL/`, no catalog).
//!
//! - For ARL (`arl_target.rs`): the stick catalog 2.1 (`docs/design/stick-catalog.md`) with the
//!   games it can start, a WHDLoad game from its `.lha` (unpacked to `RAM:` at Play) or from a
//!   drawer already on the stick, and `ARL/` with the front end.
//!
//! Layout: `Games/`, `Programs/`, `Demos/` by kind (firmware up to 1.0.2 reads only these), then a
//! folder per letter or genre, split into ranges such as `AA-AL` above 200 games, as RGL suggests
//! against its limit of files per folder. A game is `<Title>.lha`, `.adf`, `.iso`, `.hdf` or
//! `.vhd`; several disks are `<Title>.m3u` with the disks in `<Title>/` (relative paths, as in the
//! THEA1200 manual); a cue sheet goes with its tracks into `<Title>/`. Files on the stick stay
//! where they are.

mod arl_target;
mod generic;
mod prepared;
mod start_hook;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;
use std::fs;
use std::io::{Read, Write};
use std::mem;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::Arc;

use arl_formats::adz::AdzImage;
use arl_formats::dms::{DmsError, DmsImage};
use arl_formats::{
    ByteSource, Container, ContainerEntry, ContainerError, Containers, CueSheet, FileSource,
    FolderContainer, LhaAttributes, LhaWriter, Limits,
};
use arl_model::{
    Availability, CdFormat, ControlDevice, Disk, DiskImage, FileRef, Game, GameId, GameKey,
    GenreId, Kind, Machine, Media, Players, SectionLabel, SortOrder, Source, SourceId, SourceState,
    Timestamp, VideoStandard, WhdloadPacking,
};
use arl_observable::{List, Value};
use arl_store::StoreError;
use arl_store::catalog::{CatalogGame, CatalogLaunch, CatalogMedia, PicturePack, StickCatalog};
use arl_store::safe_file::SafeFile;

use crate::whd_install::{InstallClues, WhdInstall, WhdInstalls};
use crate::whdload_kit::WhdloadKit;
use arl_target::{ArlPart, DeviceState, Install, Played};
pub use arl_target::{GameArt, GamePictures, OldDrawer, StartObstacle, StickLook, StickPainter};
pub use generic::PrepFloppies;
use generic::{GenericDrawer, GenericSlave};
pub use prepared::{PreparedFor, StickContent};
pub use start_hook::StartHook;
use start_hook::SystemDisk;

use crate::{
    Context, Job, JobEnd, JobFailure, JobKind, JobSpec, JobSubject, Lane, Notice, NoticeKind,
    Priority, Stage, Task, TaskContext,
};

#[cfg(test)]
mod tests;

/// "Prepare stick for THEA1200": copies and converts games and writes the stick catalog.
pub struct StickPrep {
    ctx: Context,
    this: Weak<StickPrep>,
    target: Value<PrepTarget>,
    folders: Value<PrepFolders>,
    floppies: Value<PrepFloppies>,
    result: Value<Option<Rc<PrepResult>>>,
    job: Value<Option<Rc<Job>>>,
}

impl StickPrep {
    pub fn new(ctx: &Context) -> Rc<StickPrep> {
        Rc::new_cyclic(|this| StickPrep {
            ctx: ctx.clone(),
            this: this.clone(),
            target: Value::new(PrepTarget::default()),
            folders: Value::new(PrepFolders::default()),
            floppies: Value::new(PrepFloppies::default()),
            result: Value::new(None),
            job: Value::new(None),
        })
    }

    /// What the stick is prepared for; `plan` reads it.
    pub fn target(&self) -> &Value<PrepTarget> {
        &self.target
    }

    /// How the games are grouped on the stick; `plan` reads it.
    pub fn folders(&self) -> &Value<PrepFolders> {
        &self.folders
    }

    /// Which floppy games ARL's front end starts with its generic slave; `plan` reads it.
    pub fn floppies(&self) -> &Value<PrepFloppies> {
        &self.floppies
    }

    /// Works out on the target's disk lane what putting the library's games on `target` takes;
    /// `then` gets the plan. Games whose copies are all on sticks that are away are left out.
    /// `look` gives the words and pictures of a stick for ARL's front end.
    pub fn plan(
        &self,
        target: &Rc<Source>,
        look: Rc<dyn StickLook>,
        then: impl FnOnce(PrepPlan) + 'static,
    ) {
        let ctx = &self.ctx;
        let (target_id, name) = (target.id().clone(), target.name());
        let root = target
            .root()
            .map(|root| root.to_path_buf())
            .unwrap_or_default();
        let roots: HashMap<SourceId, PathBuf> = ctx
            .library
            .sources()
            .snapshot()
            .iter()
            .filter(|source| {
                !matches!(
                    source.state(),
                    SourceState::Offline | SourceState::Failed(_)
                )
            })
            .filter_map(|source| Some((source.id().clone(), source.root()?.to_path_buf())))
            .collect();
        let kind = self.target.get();
        let mut games = Vec::new();
        let mut entries = Vec::new();
        for game in ctx.library.games().snapshot() {
            let chosen = game.chosen();
            let variants = game.variants().snapshot();
            let candidates: Vec<Candidate> = chosen
                .iter()
                .chain(
                    variants
                        .iter()
                        .filter(|variant| Some(*variant) != chosen.as_ref()),
                )
                .filter(|variant| variant.availability() == Availability::Local)
                .filter_map(|variant| {
                    Some(Candidate {
                        root: roots.get(variant.source())?.clone(),
                        on_target: *variant.source() == target_id,
                        media: variant.media().clone(),
                        machine: variant.settings().machine(),
                    })
                })
                .collect();
            let online = matches!(
                game.availability(),
                Availability::Online { .. }
                    | Availability::Downloading { .. }
                    | Availability::Failed(_)
            );
            if candidates.is_empty() && !online {
                continue;
            }
            let mut entry = Entry::of(&game, candidates);
            if kind.arl() {
                entry.art = ArlPart::art(&*look, &game);
            }
            entries.push(entry);
            games.push(game);
        }

        let volume = ctx
            .environment
            .platform
            .volumes()
            .into_iter()
            .filter(|volume| root.starts_with(&volume.mount))
            .max_by_key(|volume| volume.mount.components().count());
        let free = volume
            .as_ref()
            .map(|volume| volume.free)
            .or(target.free_space())
            .unwrap_or(0);
        // THEA1200 reads FAT32 and exFAT; a file system the platform does not name counts as FAT32.
        let fat = volume.is_none_or(|volume| {
            let name = volume.file_system.to_ascii_lowercase();
            name == "vfat" || name == "msdos" || name.starts_with("fat")
        });
        let spec = JobSpec {
            kind: JobKind::StickPrep,
            subject: JobSubject::Source(target_id.clone()),
            lane: Lane::Disk(target_id.clone()),
            priority: Priority::Interactive,
            visible: false,
            can_pause: false,
            can_cancel: false,
        };
        let front_end = ArlPart::front_end(&ctx.environment.install.root);
        let kit = KitSources::of(ctx);
        let whdload = kit.whdboot.join("WHDLoad").is_file();
        let arl = kind.arl().then(|| ArlPlanning {
            kit,
            version: look.version(),
            installs: WhdInstalls::cache_folder(&ctx.environment.paths.cache),
            now: ctx.environment.clock.now(),
            generic: GenericSlave::new(&front_end, self.floppies.get()),
        });
        let mut task = Planning {
            root: root.clone(),
            entries,
            fat,
            folders: self.folders.get(),
            arl,
        };
        let (jobs, db, this) = (ctx.jobs.clone(), ctx.db.clone(), self.this.clone());
        let ids: Vec<GameId> = games.iter().map(|game| *game.id()).collect();
        let finish = move |end| {
            let planned = match end {
                JobEnd::Done(planned) => planned,
                JobEnd::Cancelled | JobEnd::Panicked(_) => Planned::default(),
            };
            let mut plan = PrepPlan {
                target: kind,
                copy: Vec::new(),
                convert: Vec::new(),
                impossible: Vec::new(),
                cannot_start: Vec::new(),
                old_drawers: planned.old_drawers,
                needed: planned.pictures,
                free,
                package: planned.package,
                kickstarts: planned.kickstarts,
                hook: planned.hook,
                whdload,
                front_end: ArlPart::has_program(&front_end),
                stick: target_id,
                name,
                root,
                works: Vec::new(),
                device: planned.device,
                look: Look(look),
            };
            let mut works = planned.works.into_iter();
            for game in games {
                match works.next().unwrap_or(Err(PrepObstacle::Unreadable)) {
                    Err(obstacle) => plan.impossible.push((game, obstacle)),
                    Ok(work) => {
                        if let Some(Err(obstacle)) = &work.start {
                            plan.cannot_start.push((game.clone(), *obstacle));
                            // ARL alone takes only the games it can start.
                            if kind == PrepTarget::Arl {
                                continue;
                            }
                        }
                        plan.needed += work.size();
                        match (work.writes(), work.converts()) {
                            (false, _) => {}
                            (true, true) => plan.convert.push(game.clone()),
                            (true, false) => plan.copy.push(game.clone()),
                        }
                        plan.works.push((game, work));
                    }
                }
            }
            then(plan);
        };
        if kind == PrepTarget::TheaMenu {
            self.job
                .set(Some(ctx.jobs.start(spec, task, |()| {}, finish)));
            return;
        }
        // The descriptions and their credits come from the database first, and the ids of the
        // links, which find a floppy game's WHDLoad install.
        db.read(
            move |db| {
                ids.iter()
                    .map(|&id| {
                        let details = db.details(id)?.unwrap_or_default();
                        let ids: Vec<String> = (details.links.iter())
                            .filter_map(|link| InstallClues::id_of(&link.address))
                            .collect();
                        let text = details.description.map(|text| {
                            let credit = (details.credits.iter())
                                .find(|credit| credit.provider == text.provider)
                                .map_or(text.provider.0.to_string(), |credit| credit.name.clone());
                            (text.value.text, credit, text.value.licence)
                        });
                        Ok((text, ids))
                    })
                    .collect::<Result<Vec<_>, StoreError>>()
            },
            move |described| {
                let described = described.unwrap_or_else(|error| {
                    log::warn!("the descriptions cannot be read: {error}");
                    Vec::new()
                });
                for (entry, (text, ids)) in task.entries.iter_mut().zip(described) {
                    if let Some((text, source, licence)) = text {
                        entry.game.description = text;
                        entry.credit = licence.map(|licence| (source, licence));
                    }
                    entry.ids.extend(ids);
                }
                let job = jobs.start(spec, task, |()| {}, finish);
                if let Some(this) = this.upgrade() {
                    this.job.set(Some(job));
                }
            },
        );
    }

    /// Writes what the plan lists; for ARL also the catalog of the games it can start, and takes
    /// back what its front end recorded there.
    pub fn start(&self, plan: PrepPlan) -> Rc<Job> {
        let root = plan.root;
        let mut pairs = plan.works;
        pairs.sort_by(|a, b| a.1.entry.sort_title.cmp(&b.1.entry.sort_title));
        let (games, mut works): (Vec<Rc<Game>>, Vec<Work>) = pairs.into_iter().unzip();
        let cannot_start = plan.cannot_start.len() as u32;
        let arl = plan.target.arl().then(|| {
            let look = &*plan.look.0;
            for work in &mut works {
                if let Some((source, licence)) = &work.entry.credit {
                    work.entry.game.credit = look.credit(source, licence);
                }
            }
            ArlPart::new(look, &games, &works, plan.device, &self.ctx)
        });
        // ARL's note of the stick: not finished until the end.
        let note = match &plan.stick {
            SourceId::Stick(id) => Some(StickContent::note_file(
                &self.ctx.environment.paths.data,
                id,
            )),
            _ => None,
        };
        let task = Preparation {
            root: root.clone(),
            works,
            arl,
            note: note.map(|file| (file, Timestamp(self.ctx.environment.clock.now()))),
        };
        let spec = JobSpec {
            kind: JobKind::StickPrep,
            subject: JobSubject::Source(plan.stick.clone()),
            lane: Lane::Disk(plan.stick.clone()),
            priority: Priority::Normal,
            visible: true,
            can_pause: true,
            can_cancel: true,
        };
        let (this, target, name) = (self.this.clone(), plan.target, plan.name);
        let job = self.ctx.jobs.start(
            spec,
            task,
            |()| {},
            move |end| {
                let (JobEnd::Done(report), Some(this)) = (end, this.upgrade()) else {
                    return;
                };
                let ctx = &this.ctx;
                for played in &report.played {
                    let Some(game) = ctx.library.game(GameId(played.game)) else {
                        continue;
                    };
                    if let Some(favourite) = played.favourite {
                        game.set_favourite(favourite);
                    }
                    if played.starts > 0 {
                        game.set_play_count(game.play_count() + u32::from(played.starts));
                        game.set_last_played(played.last_played.max(game.last_played()));
                    }
                }
                let failed = report
                    .failed
                    .into_iter()
                    .map(|(index, obstacle)| (games[index].clone(), obstacle))
                    .collect();
                let result = Rc::new(PrepResult {
                    target,
                    copied: report.copied,
                    converted: report.converted,
                    failed,
                    games: games.len() as u32,
                    startable: report.startable,
                    cannot_start: cannot_start + report.dropped,
                    hook: report.hook,
                });
                this.result.set(Some(result.clone()));
                let kind = match report.failure {
                    None => NoticeKind::StickPrepared { name, result },
                    // A stick pulled while it was written is gone from its mount point.
                    Some(_) if !root.is_dir() => NoticeKind::RemovedWhilePreparing { name },
                    Some(_) => return,
                };
                ctx.notices.emit(Notice {
                    kind,
                    technical: None,
                    actions: Vec::new(),
                });
            },
        );
        self.job.set(Some(job.clone()));
        job
    }

    /// The result of the last preparation.
    pub fn result(&self) -> &Value<Option<Rc<PrepResult>>> {
        &self.result
    }

    /// The job of the last `plan` or `start`: its progress, stage and time left.
    pub fn job(&self) -> &Value<Option<Rc<Job>>> {
        &self.job
    }

    /// What `stick` is prepared for (`ux.md` 2.14): from the stick where ARL may read it (a stick in
    /// use, or the one of the last look or preparation), else from ARL's note. None: a stick ARL may
    /// not read and has no note of, "left untouched so far".
    pub fn content(&self, stick: &Source) -> Option<StickContent> {
        let SourceId::Stick(id) = stick.id() else {
            return None;
        };
        let data = &self.ctx.environment.paths.data;
        let subject = JobSubject::Source(stick.id().clone());
        let chosen = (self.job.get()).is_some_and(|job| *job.subject() == subject);
        let in_use =
            (self.ctx.library.sources().snapshot().iter()).any(|source| source.id() == stick.id());
        match stick.root() {
            Some(root) if chosen || in_use => Some(StickContent::read_noted(&root, data, id)),
            _ => StickContent::noted(data, id),
        }
    }
}

/// What a stick is prepared for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PrepTarget {
    /// ARL in Workbench mode and the Carousel in Carousel mode, from the same files.
    #[default]
    Both,
    /// ARL's own front end on the THEA1200 (`thea1200-frontend.md`), with only the games it can
    /// start there.
    Arl,
    /// The THEA1200 Carousel, the device's own menu and file browser.
    TheaMenu,
}

impl PrepTarget {
    /// True when ARL's front end and its catalog go on the stick.
    pub fn arl(self) -> bool {
        self != PrepTarget::TheaMenu
    }
}

/// How games are grouped below `Games/`, `Programs/` and `Demos/`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PrepFolders {
    /// `A` to `Z` and `0-9`, by sort title.
    #[default]
    Letters,
    /// The top genre, such as `Shooter`; `Other` for games without one.
    Genres,
}

/// What a preparation would do.
#[derive(Clone, Debug)]
pub struct PrepPlan {
    pub target: PrepTarget,
    /// Games whose files are copied as they are.
    pub copy: Vec<Rc<Game>>,
    /// Games unpacked from archives or converted from DMS or ADZ.
    pub convert: Vec<Rc<Game>>,
    /// Games that do not go on the stick.
    pub impossible: Vec<(Rc<Game>, PrepObstacle)>,
    /// For ARL: games left out of its catalog as they cannot start on the THEA1200, and why. For
    /// both targets they go on the stick for the Carousel; for ARL alone they stay off it.
    pub cannot_start: Vec<(Rc<Game>, StartObstacle)>,
    /// For ARL: WHDLoad drawers on the stick that its catalog no longer uses. They stay.
    pub old_drawers: Vec<OldDrawer>,
    /// Bytes still to be written; files from an earlier preparation stay.
    pub needed: u64,
    pub free: u64,
    /// The THEA1200 WHDLoad Package is on the stick (`THEA1200/version.txt`); the menu's WHDLoad
    /// games need it.
    pub package: bool,
    /// For ARL: the THEA1200's own Kickstarts are on the stick (`THEA1200/Kickstarts/`, which the
    /// device fills when RGL's package is there). Without them games that need one are left out.
    pub kickstarts: bool,
    /// For ARL: ARL has fetched WHDLoad, which the stick gets.
    pub whdload: bool,
    /// For ARL: this ARL has the front end's program for the stick (`amiga/thea1200/ARL/arl`).
    pub front_end: bool,
    /// For ARL: what the preparation will find of the start hook in the stick's Workbench, read
    /// without writing; `Written` means that it will write the hook.
    pub hook: Option<StartHook>,
    stick: SourceId,
    /// The stick's label, also for a stick that is not a game source.
    name: Arc<str>,
    root: PathBuf,
    /// Every game the stick will have, also those that are there already.
    works: Vec<(Rc<Game>, Work)>,
    device: DeviceState,
    look: Look,
}

impl PrepPlan {
    /// The games the stick gets, also those that are there already.
    pub fn games(&self) -> usize {
        self.works.len()
    }

    /// For ARL: the games of its catalog, those it can start.
    pub fn startable(&self) -> usize {
        (self.works.iter())
            .filter(|(_, work)| matches!(work.start, Some(Ok(_))))
            .count()
    }
}

/// The UI's look of a stick, kept by the plan for `start`.
#[derive(Clone)]
struct Look(Rc<dyn StickLook>);

impl fmt::Debug for Look {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Look")
    }
}

/// Why a game cannot be put on the stick for THEA1200.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PrepObstacle {
    /// No copy is here; download it first.
    OnlineOnly,
    /// An image format that cannot be converted (IPF, SCP, FDI, CHD, a raw CD image).
    UnsupportedImage,
    /// A WHDLoad install as LZX archive, or as a drawer inside an archive: THEA1200 loads only
    /// `.lha`.
    UnsupportedWhdload,
    EncryptedDms,
    /// A file of 4 GiB or more on a FAT32 stick.
    TooLarge,
    /// A file is missing, damaged or cannot be read.
    Unreadable,
    /// The catalog for ARL holds 16,000 games (`stick-catalog.md` 3); this one is past them by title.
    TooMany,
}

/// What a preparation did.
#[derive(Clone, Debug, PartialEq)]
pub struct PrepResult {
    pub target: PrepTarget,
    pub copied: u32,
    pub converted: u32,
    pub failed: Vec<(Rc<Game>, PrepObstacle)>,
    /// The games on the stick.
    pub games: u32,
    /// For ARL: the games of its catalog.
    pub startable: u32,
    /// For ARL: the games left out of its catalog as they cannot start on the THEA1200.
    pub cannot_start: u32,
    /// For ARL: the start hook in the stick's Workbench; without it, the user types the install
    /// step on the THEA1200 once.
    pub hook: Option<StartHook>,
}

/// What the worker needs of a game: its catalog record and the local copies, the chosen first.
#[derive(Clone, Debug)]
struct Entry {
    /// Media, disks and the machine are filled in when the copy is chosen.
    game: CatalogGame,
    sort_title: Arc<str>,
    genre: Option<GenreId>,
    candidates: Vec<Candidate>,
    /// For ARL: what its pictures are made of.
    art: GameArt,
    /// For ARL: the source and licence of its description, for the credit line.
    credit: Option<(String, String)>,
    /// Its ids at other sites (`hol:1535`, `whdload:Turrican2`), to find its WHDLoad install.
    ids: Vec<String>,
}

/// A local copy of a game.
#[derive(Clone, Debug)]
struct Candidate {
    /// The root of its source.
    root: PathBuf,
    on_target: bool,
    media: Media,
    machine: Machine,
}

/// The files a copy becomes, before they have names on the stick.
enum Shape {
    /// One file with this extension.
    Single(&'static str, Content, u64),
    /// Floppy disks, the game disks first, and the number of game disks.
    Disks(Vec<(Content, u64)>, usize),
    /// A cue sheet and its tracks by the names the sheet gives.
    Cue((Content, u64), Vec<(String, Content, u64)>),
    /// A file on the target that THEA1200 loads as it is, at this path.
    InPlace(String),
    /// For ARL: a WHDLoad drawer on the target, which it starts where it is; the Carousel cannot.
    Drawer(String),
}

/// A copy chosen for the stick: its index, what it becomes and, for ARL, the ways it starts there,
/// the preferred first.
type Chosen = (usize, Shape, Option<Result<Vec<Install>, StartObstacle>>);

/// A game on the stick and the files still to be written for it.
#[derive(Clone, Debug)]
struct Work {
    entry: Entry,
    /// The folder of the game for the catalog's folder tree.
    folder: String,
    pieces: Vec<Piece>,
    /// For ARL: its launch records, the preferred first, or why it cannot start there.
    start: Option<Result<Vec<CatalogLaunch>, StartObstacle>>,
}

/// One file to write on the stick.
#[derive(Clone, Debug)]
struct Piece {
    /// Relative to the stick root.
    target: String,
    size: u64,
    content: Content,
}

#[derive(Clone, Debug)]
enum Content {
    /// A file or a member of containers, byte for byte.
    Copy(Origin),
    /// A DMS or ADZ archive unpacked to an ADF.
    Adf(Origin, DiskImage),
    /// A WHDLoad drawer on the PC packed into an LhA archive.
    Drawer(Drawer),
    /// A WHDLoad install from whdload.de filled with the game's disk images, as an LhA archive.
    Filled(Filled),
    /// A floppy game's drawer for ARL's generic slave, under this name, as an LhA archive.
    Floppies(String, GenericDrawer),
    Text(String),
}

/// A WHDLoad install filled with the game's disk images (`whd_install.rs`), made again when it is
/// written, as it is too large to keep for every game of a plan.
#[derive(Clone, Debug)]
struct Filled {
    /// ARL's folder of whdload.de's bulk archives.
    folder: PathBuf,
    install: WhdInstall,
    /// The game disks, in order.
    disks: Vec<(Origin, DiskImage)>,
}

/// A WHDLoad drawer on the PC as the `.lha` the Carousel and ARL's front end load: the drawer
/// under its name, and its icon beside it when there is one.
#[derive(Clone, Debug)]
struct Drawer(PathBuf);

/// A member of a drawer's archive: its path there, the file on the PC (none for a folder), its
/// size and time.
type DrawerMember = (String, Option<PathBuf>, u64, Timestamp);

/// A file on a source: loose, or a member inside containers.
#[derive(Clone, Debug)]
struct Origin {
    file: PathBuf,
    /// Member names, outermost first.
    inner: Vec<String>,
}

/// An open container and the entry of one of its members.
type Member = (Box<dyn Container>, ContainerEntry);

/// The plan's work on a worker: one result per entry.
struct Planning {
    root: PathBuf,
    entries: Vec<Entry>,
    fat: bool,
    folders: PrepFolders,
    arl: Option<ArlPlanning>,
}

/// What planning for ARL needs besides.
struct ArlPlanning {
    kit: KitSources,
    /// Of the painter, for the keys of the pictures.
    version: u32,
    /// ARL's folder of whdload.de's bulk archives, and the time now, to fetch them once a week.
    installs: PathBuf,
    now: i64,
    generic: GenericSlave,
}

/// What tells on the worker how a game starts from ARL on the THEA1200.
struct StartCheck<'a> {
    kit: WhdloadKit,
    /// whdload.de's installs, to fill with disk images; none when there are none.
    installs: Option<WhdInstalls>,
    /// Game id, place and slave of the launch records that failed on the THEA1200.
    failed: &'a BTreeSet<(u32, String, String)>,
    generic: &'a GenericSlave,
}

/// Where WHDLoad for a stick comes from (`WhdloadKit`); the Kickstarts are the stick's own.
struct KitSources {
    /// ARL's fetch of WHDLoad's files.
    whdboot: PathBuf,
}

impl KitSources {
    fn of(ctx: &Context) -> KitSources {
        KitSources {
            whdboot: ctx.environment.paths.data.join("amiberry").join("whdboot"),
        }
    }

    fn kit(&self, stick: &Path) -> WhdloadKit {
        WhdloadKit::new(&self.whdboot, stick)
    }
}

#[derive(Default)]
struct Planned {
    works: Vec<Result<Work, PrepObstacle>>,
    package: bool,
    kickstarts: bool,
    /// The bytes of the pictures not yet in the packs.
    pictures: u64,
    device: DeviceState,
    old_drawers: Vec<OldDrawer>,
    hook: Option<StartHook>,
}

/// Writing the stick.
struct Preparation {
    root: PathBuf,
    works: Vec<Work>,
    arl: Option<ArlPart>,
    /// ARL's note of the stick (`StickContent::noted`), and when the preparation began.
    note: Option<(PathBuf, Timestamp)>,
}

/// What writing did, by index into the works.
#[derive(Default)]
struct Report {
    copied: u32,
    converted: u32,
    failed: Vec<(usize, PrepObstacle)>,
    failure: Option<JobFailure>,
    /// For ARL: the games of its catalog.
    startable: u32,
    /// For ARL: the games that left its catalog because their files could not be written.
    dropped: u32,
    /// What the front end recorded, now taken from the stick.
    played: Vec<Played>,
    hook: Option<StartHook>,
}

/// Why writing a game stopped.
enum Stop {
    /// This game cannot be written; the others go on.
    Game(PrepObstacle),
    /// The stick cannot be written: the preparation ends.
    Write(JobFailure),
    Cancelled,
}

/// Work done so far, for the job's progress: bytes that reached the stick, and the steps' shares
/// besides their bytes (`Written::GAME` …).
struct Written<'a> {
    ctx: &'a TaskContext<()>,
    done: u64,
    total: u64,
}

/// Names on the stick, unique per folder without regard to case, as FAT compares them.
#[derive(Default)]
struct Names(HashSet<String>);

impl Entry {
    fn of(game: &Game, candidates: Vec<Candidate>) -> Entry {
        let controls = game.controls();
        Entry {
            game: CatalogGame {
                id: game.id().0,
                title: game.title().to_string(),
                publisher: game.publisher().as_deref().unwrap_or_default().to_string(),
                reason: String::new(),
                launches: Vec::new(),
                description: String::new(),
                credit: String::new(),
                tile: None,
                cover: None,
                year: game.year(),
                genre: None,
                ambient: 0,
                ntsc: false,
                favourite: game.favourite(),
                cd32_pad: controls.contains(&ControlDevice::Cd32Pad),
                mouse: controls.contains(&ControlDevice::Mouse),
                recent: 0,
                kind: game.kind(),
                media: None,
                disks: 0,
                chipset: None,
                model: None,
                players: match game.players() {
                    None => 0,
                    Some(Players::One) => 1,
                    Some(Players::TwoTogether | Players::TwoInTurns) => 2,
                    Some(Players::ThreeOrMore) => 3,
                },
                section: match SortOrder::TitleAz.section_of(game, Timestamp(0)) {
                    Some(SectionLabel::Letter(letter)) => letter as u8,
                    _ => b'#',
                },
            },
            sort_title: game.sort_title(),
            genre: game.genre(),
            candidates,
            art: GameArt::default(),
            credit: None,
            ids: match game.key() {
                GameKey::Known(known) => vec![known.0.to_string()],
                GameKey::Title { .. } => Vec::new(),
            },
        }
    }

    /// The copy that goes on the stick, what it becomes and, for ARL (with `check`), how it starts
    /// there; else why the chosen copy cannot go on the stick. Preferred, in this order: a copy ARL
    /// can start, one the Carousel loads, one on the stick already, the chosen one.
    fn shape(&self, fat: bool, check: Option<&StartCheck>) -> Result<Chosen, PrepObstacle> {
        let mut best: Option<((bool, bool, bool), Chosen)> = None;
        let mut first = None;
        for (index, candidate) in self.candidates.iter().enumerate() {
            let mut shape = match candidate.shape(fat, check.is_some()) {
                Ok(shape) => shape,
                Err(obstacle) => {
                    first.get_or_insert(obstacle);
                    continue;
                }
            };
            let start = check.map(|check| match candidate.install(&shape, &check.kit) {
                // Floppies go as a whdload.de install filled with them, when there is one, and
                // under ARL's generic slave; the more telling reason when neither starts.
                Err(StartObstacle::FloppiesWithoutInstall) => {
                    let Media::Floppies(set) = &candidate.media else {
                        return Err(StartObstacle::FloppiesWithoutInstall);
                    };
                    let generic = check.generic.install(candidate, set, &check.kit);
                    match (candidate.fill(self, check), generic) {
                        (Ok((filled, install)), generic) => {
                            shape = filled;
                            Ok([Ok(install), generic].into_iter().flatten().collect())
                        }
                        (Err(_), Ok(generic)) => Ok(vec![generic]),
                        (Err(StartObstacle::FloppiesWithoutInstall), Err(obstacle))
                        | (Err(obstacle), Err(_)) => Err(obstacle),
                    }
                }
                start => start.map(|install| vec![install]),
            });
            let rank = (
                matches!(start, Some(Ok(_))),
                !matches!(shape, Shape::Drawer(_)),
                candidate.on_target,
            );
            if best.as_ref().is_none_or(|(best, _)| rank > *best) {
                best = Some((rank, (index, shape, start)));
            }
        }
        best.map(|(_, chosen)| chosen)
            .ok_or(first.unwrap_or(PrepObstacle::OnlineOnly))
    }

    /// Names the files of `shape` in `folder` and completes the record.
    fn work(
        mut self,
        (candidate, shape, start): Chosen,
        folder: String,
        names: &mut Names,
        root: &Path,
        failed: &std::collections::BTreeSet<(u32, String, String)>,
    ) -> Work {
        let Candidate { media, machine, .. } = &self.candidates[candidate];
        let game = &mut self.game;
        (game.model, game.chipset) = (Some(machine.model), Some(machine.chipset));
        game.ntsc = machine.video == VideoStandard::Ntsc;
        let (media, disks) = match media {
            Media::Whdload(_) => (CatalogMedia::WhdloadInstall, 0),
            Media::Floppies(set) => (CatalogMedia::Floppies, set.disks.len() as u8),
            Media::Cd(_) => (CatalogMedia::Cd, 1),
            Media::HardFile(_) => (CatalogMedia::HardFile, 0),
        };
        (game.media, game.disks) = (Some(media), disks);
        let mut pieces = Vec::new();
        // The file or drawer ARL starts the game from.
        let mut place = String::new();
        let archive = !matches!(shape, Shape::Drawer(_));
        // The folder and the name of the game's files.
        let (folder, stem) = match shape {
            Shape::InPlace(path) | Shape::Drawer(path) => {
                let (parent, file) = path.rsplit_once('/').unwrap_or(("", path.as_str()));
                let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
                let found = (parent.to_string(), stem.to_string());
                place = path;
                found
            }
            Shape::Single(extension, content, size) => {
                let name = names.add(&folder, &fat_name(&game.title));
                place = format!("{folder}/{name}.{extension}");
                pieces.push(Piece {
                    target: place.clone(),
                    size,
                    content,
                });
                (folder, name)
            }
            Shape::Disks(disks, count) => {
                let name = names.add(&folder, &fat_name(&game.title));
                let mut playlist = String::new();
                for (index, (content, size)) in disks.into_iter().enumerate() {
                    let disk = match index.checked_sub(count) {
                        None => format!("{name} (Disk {} of {count}).adf", index + 1),
                        Some(save) => format!("{name} (Save Disk {}).adf", save + 1),
                    };
                    playlist.push_str(&format!("{name}/{disk}\n"));
                    pieces.push(Piece {
                        target: format!("{folder}/{name}/{disk}"),
                        size,
                        content,
                    });
                }
                pieces.push(Piece {
                    target: format!("{folder}/{name}.m3u"),
                    size: playlist.len() as u64,
                    content: Content::Text(playlist),
                });
                (folder, name)
            }
            Shape::Cue((cue, size), tracks) => {
                let name = names.add(&folder, &fat_name(&game.title));
                pieces.push(Piece {
                    target: format!("{folder}/{name}/{name}.cue"),
                    size,
                    content: cue,
                });
                for (track, content, size) in tracks {
                    pieces.push(Piece {
                        target: format!("{folder}/{name}/{track}"),
                        size,
                        content,
                    });
                }
                (folder, name)
            }
        };
        let id = game.id;
        // The front end refuses names with characters its Shell line would act on.
        let name = stem.replace([';', '`'], "");
        let start = start.map(|installs| {
            let mut records = Vec::new();
            for mut install in installs? {
                let own = install.own_archive(&folder, &name);
                let place = (own.as_ref()).map_or(place.clone(), |piece| piece.target.clone());
                let record = install.launch(place, archive);
                if !failed.contains(&(id, record.place().to_string(), record.slave.clone())) {
                    pieces.extend(own);
                    records.push(record);
                }
            }
            match records.is_empty() {
                true => Err(StartObstacle::FailedOnDevice),
                false => Ok(records),
            }
        });
        // What an earlier preparation wrote stays.
        pieces.retain(|piece| {
            fs::metadata(root.join(&piece.target)).map_or(true, |found| found.len() != piece.size)
        });
        Work {
            entry: self,
            folder,
            pieces,
            start,
        }
    }
}

impl Candidate {
    /// What this copy becomes on the stick, or why it cannot go there; with `drawers` a WHDLoad
    /// drawer on the stick stays for ARL.
    fn shape(&self, fat: bool, drawers: bool) -> Result<Shape, PrepObstacle> {
        const FAT_LIMIT: u64 = (4 << 30) - 1;
        let extension = |file: &FileRef| {
            let name = file.inner.last().map_or(file.path.name(), |member| {
                member.rsplit('/').next().unwrap_or(member)
            });
            name.rsplit_once('.')
                .map_or(String::new(), |(_, extension)| {
                    extension.to_ascii_lowercase()
                })
        };
        let files = self.media.files();
        if self.on_target
            && let [file] = files.as_slice()
            && file.inner.is_empty()
        {
            if ["lha", "adf", "hdf", "vhd", "iso"].contains(&extension(file).as_str()) {
                return Ok(Shape::InPlace(file.path.as_str().to_string()));
            }
            if drawers
                && let Media::Whdload(package) = &self.media
                && package.packed == WhdloadPacking::Folder
            {
                return Ok(Shape::Drawer(file.path.as_str().to_string()));
            }
        }
        let shape = match &self.media {
            Media::Whdload(package) => match package.packed {
                WhdloadPacking::Lha => {
                    let (origin, size) = self.origin(&package.file)?;
                    Shape::Single("lha", Content::Copy(origin), size)
                }
                WhdloadPacking::Folder if package.file.inner.is_empty() => {
                    let drawer = Drawer(self.root.join(package.file.path.as_str()));
                    let members = drawer.members().map_err(|_| PrepObstacle::Unreadable)?;
                    Shape::Single("lha", Content::Drawer(drawer), Drawer::size(&members))
                }
                WhdloadPacking::Lzx | WhdloadPacking::Folder => {
                    return Err(PrepObstacle::UnsupportedWhdload);
                }
            },
            Media::Floppies(set) => {
                let mut disks = (set.disks.iter().chain(&set.save_disks))
                    .map(|disk| self.disk(disk))
                    .collect::<Result<Vec<_>, _>>()?;
                if disks.len() == 1 {
                    let (content, size) = disks.remove(0);
                    Shape::Single("adf", content, size)
                } else {
                    Shape::Disks(disks, set.disks.len())
                }
            }
            Media::Cd(cd) => match cd.image {
                CdFormat::Iso if extension(&cd.file) == "iso" => {
                    let (origin, size) = self.origin(&cd.file)?;
                    Shape::Single("iso", Content::Copy(origin), size)
                }
                CdFormat::Cue => self.cue(&cd.file)?,
                CdFormat::Iso | CdFormat::Chd => return Err(PrepObstacle::UnsupportedImage),
            },
            Media::HardFile(hard_file) => {
                let (origin, size) = self.origin(&hard_file.file)?;
                let vhd = extension(&hard_file.file) == "vhd";
                Shape::Single(if vhd { "vhd" } else { "hdf" }, Content::Copy(origin), size)
            }
        };
        let largest = match &shape {
            Shape::Single(_, _, size) => *size,
            Shape::Disks(disks, _) => disks.iter().map(|(_, size)| *size).max().unwrap_or(0),
            Shape::Cue((_, size), tracks) => {
                tracks.iter().map(|track| track.2).fold(*size, u64::max)
            }
            Shape::InPlace(_) | Shape::Drawer(_) => 0,
        };
        if fat && largest > FAT_LIMIT {
            return Err(PrepObstacle::TooLarge);
        }
        Ok(shape)
    }

    /// A disk image of the copy as it goes on the stick, a DMS or ADZ archive unpacked, and its
    /// size there.
    fn disk(&self, disk: &Disk) -> Result<(Content, u64), PrepObstacle> {
        match disk.image {
            DiskImage::Adf | DiskImage::ExtendedAdf => {
                let (origin, size) = self.origin(&disk.file)?;
                Ok((Content::Copy(origin), size))
            }
            DiskImage::Dms | DiskImage::Adz => {
                let (origin, _) = self.origin(&disk.file)?;
                let size = origin.adf(disk.image)?.len() as u64;
                Ok((Content::Adf(origin, disk.image), size))
            }
            DiskImage::Ipf | DiskImage::Scp | DiskImage::Fdi => Err(PrepObstacle::UnsupportedImage),
        }
    }

    /// Where a file of the copy is and its size: of a loose file as it is now, of a member as
    /// the scan recorded it.
    fn origin(&self, file: &FileRef) -> Result<(Origin, u64), PrepObstacle> {
        let path = self.root.join(file.path.as_str());
        let found = fs::metadata(&path).map_err(|_| PrepObstacle::Unreadable)?;
        let size = if file.inner.is_empty() {
            found.len()
        } else {
            file.size
        };
        Ok((
            Origin {
                file: path,
                inner: file.inner.clone(),
            },
            size,
        ))
    }

    /// A cue sheet with the track files it names, from its folder or its container.
    fn cue(&self, file: &FileRef) -> Result<Shape, PrepObstacle> {
        const LIMIT: u64 = 1 << 16;
        let unreadable = |_| PrepObstacle::Unreadable;
        let (origin, size) = self.origin(file)?;
        let sheet = CueSheet::parse(&origin.read(LIMIT).map_err(unreadable)?);
        let mut member = origin.member().map_err(unreadable)?;
        let mut tracks = Vec::new();
        for track in sheet.files {
            let name = track.name.replace('\\', "/");
            // The names become paths on the stick.
            if name
                .split('/')
                .any(|part| matches!(part, "" | "." | "..") || part.contains(':'))
            {
                return Err(PrepObstacle::Unreadable);
            }
            let (track, size) = match &mut member {
                None => {
                    let path = origin.file.with_file_name(&name);
                    let size = fs::metadata(&path)
                        .map_err(|_| PrepObstacle::Unreadable)?
                        .len();
                    (
                        Origin {
                            file: path,
                            inner: Vec::new(),
                        },
                        size,
                    )
                }
                Some((container, cue)) => {
                    let wanted = match cue.name.rsplit_once('/') {
                        Some((folder, _)) => format!("{folder}/{name}"),
                        None => name.clone(),
                    };
                    let entry = container.entry(&wanted).map_err(unreadable)?;
                    let mut inner = origin.inner.clone();
                    inner.pop();
                    inner.push(entry.name);
                    (
                        Origin {
                            file: origin.file.clone(),
                            inner,
                        },
                        entry.size,
                    )
                }
            };
            tracks.push((name, Content::Copy(track), size));
        }
        Ok(Shape::Cue((Content::Copy(origin), size), tracks))
    }
}

impl Origin {
    /// The innermost container and the member's entry; none for a loose file.
    fn member(&self) -> Result<Option<Member>, ContainerError> {
        let Some((last, outer)) = self.inner.split_last() else {
            return Ok(None);
        };
        // Deflated members are inflated into memory, up to this size.
        let limits = Limits {
            entry_size: 1 << 30,
            ..Limits::default()
        };
        let mut container = Containers::open_path(&self.file, outer, &limits)?;
        let entry = container.entry(last)?;
        Ok(Some((container, entry)))
    }

    fn open(&self) -> Result<Box<dyn ByteSource>, ContainerError> {
        match self.member()? {
            Some((mut container, entry)) => container.open(&entry),
            None => Ok(Box::new(FileSource::open(&self.file)?)),
        }
    }

    /// The whole file; refused above `limit` bytes.
    fn read(&self, limit: u64) -> Result<Vec<u8>, ContainerError> {
        let mut source = self.open()?;
        if source.len() > limit {
            return Err(ContainerError::TooLarge);
        }
        let mut bytes = Vec::new();
        source.read_to_end(&mut bytes)?;
        Ok(bytes)
    }

    /// The ADF in a DMS or ADZ archive.
    fn adf(&self, image: DiskImage) -> Result<Vec<u8>, PrepObstacle> {
        // An HD disk unpacks to 1.76 MB; its archive is smaller.
        const LIMIT: u64 = 4 << 20;
        let bytes = self.read(LIMIT).map_err(|_| PrepObstacle::Unreadable)?;
        match image {
            DiskImage::Dms => DmsImage::decode(&bytes)
                .map(DmsImage::into_adf)
                .map_err(|error| match error {
                    DmsError::Encrypted => PrepObstacle::EncryptedDms,
                    DmsError::NotDisk | DmsError::Damaged(_) => PrepObstacle::Unreadable,
                }),
            _ => AdzImage::decode(&bytes)
                .map(AdzImage::into_adf)
                .map_err(|_| PrepObstacle::Unreadable),
        }
    }
}

impl Task for Planning {
    type Update = ();
    type Done = Planned;

    fn run(self: Box<Self>, ctx: &TaskContext<()>) -> Planned {
        // RGL names no number for its limit of files per folder.
        const FOLDER_LIMIT: usize = 200;
        let Planning {
            root,
            entries,
            fat,
            folders,
            arl,
        } = *self;
        // A source without a folder: every game is unreadable there.
        if root.as_os_str().is_empty() {
            return Planned::default();
        }
        ctx.set_stage(Stage::ReadingStick);
        let hook = arl.as_ref().map(|_| SystemDisk::on(&root).look());
        log::info!("start hook in the stick's Workbench, foreseen: {hook:?}");
        let device = match &arl {
            None => DeviceState::default(),
            Some(_) => {
                let titles = (entries.iter())
                    .map(|entry| (entry.game.id, entry.game.title.as_str()))
                    .collect();
                DeviceState::read(&root, &titles)
            }
        };
        // whdload.de's installs only when a floppy game may need one.
        let floppies = (entries.iter())
            .flat_map(|entry| &entry.candidates)
            .any(|candidate| matches!(candidate.media, Media::Floppies(_)));
        let check = arl.as_ref().map(|arl| StartCheck {
            kit: arl.kit.kit(&root),
            installs: floppies
                .then(|| WhdInstalls::fetch(&arl.installs, ctx, arl.now))
                .filter(|installs| !installs.is_empty()),
            failed: &device.failed,
            generic: &arl.generic,
        });
        let total = entries.len() as u32;
        let mut shapes: Vec<Result<Chosen, PrepObstacle>> = (1..)
            .zip(&entries)
            .map(|(done, entry)| {
                ctx.set_stage(Stage::Checking { done, total });
                ctx.progress(u64::from(done - 1), Some(u64::from(total)));
                entry.shape(fat, check.as_ref())
            })
            .collect();
        let kickstarts = (check.as_ref()).is_some_and(|check| check.kit.has_kickstarts());
        // The catalog holds at most this many games; those past them by title stay off the stick.
        let kept: Vec<usize> = (0..entries.len())
            .filter(|&i| matches!(shapes[i], Ok((_, _, Some(Ok(_))))))
            .collect();
        if kept.len() > StickCatalog::MAX_GAMES {
            let mut kept = kept;
            kept.sort_by(|&a, &b| entries[a].sort_title.cmp(&entries[b].sort_title));
            for &index in &kept[StickCatalog::MAX_GAMES..] {
                shapes[index] = Err(PrepObstacle::TooMany);
            }
        }

        // Files that stay where they are keep their names.
        let mut names = Names::default();
        let mut drawers = HashSet::new();
        for shape in &shapes {
            let path = match shape {
                Ok((_, Shape::InPlace(path), _)) => path,
                Ok((_, Shape::Drawer(path), _)) => {
                    drawers.insert(path.clone());
                    path
                }
                _ => continue,
            };
            let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
            names.add(folder, name.rsplit_once('.').map_or(name, |(stem, _)| stem));
        }
        let old_drawers = match &arl {
            Some(_) => OldDrawer::find(&root, &drawers),
            None => Vec::new(),
        };

        // The games of each group folder below the kind's folder, in sort order.
        let mut groups: BTreeMap<(&str, String), Vec<usize>> = BTreeMap::new();
        for (index, (entry, shape)) in entries.iter().zip(&shapes).enumerate() {
            if matches!(
                shape,
                Ok((_, Shape::InPlace(_) | Shape::Drawer(_), _)) | Err(_)
            ) {
                continue;
            }
            let game = &entry.game;
            let kind = match game.kind {
                Kind::Game => "Games",
                Kind::Application => "Programs",
                Kind::Demo | Kind::DiskMagazine => "Demos",
            };
            let group = match (folders, &entry.genre) {
                (PrepFolders::Genres, Some(genre)) => {
                    fat_name(&genre_name(genre.0.split('/').next().unwrap_or_default()))
                }
                (PrepFolders::Genres, None) => "Other".to_string(),
                (PrepFolders::Letters, _) => match entry.sort_title.chars().next() {
                    Some(letter) if letter.is_ascii_alphabetic() => {
                        letter.to_ascii_uppercase().to_string()
                    }
                    _ => "0-9".to_string(),
                },
            };
            groups.entry((kind, group)).or_default().push(index);
        }
        let mut folder_of = vec![String::new(); entries.len()];
        for ((kind, group), mut members) in groups {
            members.sort_by(|&a, &b| entries[a].sort_title.cmp(&entries[b].sort_title));
            let folder = format!("{kind}/{group}");
            if members.len() <= FOLDER_LIMIT {
                for index in members {
                    folder_of[index] = folder.clone();
                }
                continue;
            }
            let prefix = |index: usize| {
                let start: String = entries[index].sort_title.chars().take(2).collect();
                fat_name(&start).to_uppercase()
            };
            for chunk in members.chunks(FOLDER_LIMIT) {
                let range = format!("{}-{}", prefix(chunk[0]), prefix(chunk[chunk.len() - 1]));
                let range = format!("{folder}/{}", names.add(&folder, &range));
                for &index in chunk {
                    folder_of[index] = range.clone();
                }
            }
        }

        // For ARL the pictures that are not on the stick yet take room too.
        let pictures = match &arl {
            None => 0,
            Some(arl) => {
                let folder = root.join(StickCatalog::FOLDER);
                let bytes = |(width, height): (u16, u16)| u64::from(width) * u64::from(height) * 2;
                let packs = [
                    (StickCatalog::TILES, StickCatalog::TILE, "tile"),
                    (StickCatalog::COVERS, StickCatalog::COVER, "cover"),
                ];
                packs
                    .into_iter()
                    .map(|(name, size, picture)| {
                        let stored = PicturePack::keys(&folder, name, size);
                        let version = u64::from(arl.version);
                        let missing = (entries.iter().zip(&shapes))
                            .filter(|(_, shape)| matches!(shape, Ok((_, _, Some(Ok(_))))))
                            .map(|(entry, _)| entry)
                            .filter(|entry| {
                                !stored.contains(&entry.art.key(version, picture.as_bytes()))
                            })
                            .count();
                        missing as u64 * bytes(size)
                    })
                    .sum()
            }
        };
        let works = entries
            .into_iter()
            .zip(shapes)
            .zip(folder_of)
            .map(|((entry, shape), folder)| {
                Ok(entry.work(shape?, folder, &mut names, &root, &device.failed))
            })
            .collect();
        Planned {
            works,
            package: root.join("THEA1200/version.txt").is_file(),
            kickstarts,
            pictures,
            device,
            old_drawers,
            hook,
        }
    }
}

impl Work {
    /// True when a file still to be written is unpacked or converted.
    fn converts(&self) -> bool {
        self.pieces.iter().any(|piece| match &piece.content {
            Content::Copy(origin) => !origin.inner.is_empty(),
            Content::Adf(..) | Content::Drawer(_) | Content::Filled(_) | Content::Floppies(..) => {
                true
            }
            Content::Text(_) => false,
        })
    }

    /// True when files of it are still to be written.
    fn writes(&self) -> bool {
        !self.pieces.is_empty()
    }

    /// The bytes still to be written.
    fn size(&self) -> u64 {
        self.pieces.iter().map(|piece| piece.size).sum()
    }
}

impl Task for Preparation {
    type Update = ();
    type Done = Report;

    fn run(self: Box<Self>, ctx: &TaskContext<()>) -> Report {
        let Preparation {
            root,
            works,
            arl,
            note,
        } = *self;
        if root.as_os_str().is_empty() {
            return Report::default();
        }
        let begun = StickContent {
            prepared: PreparedFor::NotFinished,
            at: note.as_ref().map(|(_, at)| *at),
            games: 0,
            started: false,
        };
        if let Some((file, _)) = &note
            && let Err(error) = begun.note(file)
        {
            log::warn!("the note of the stick cannot be written: {error}");
        }
        // The percentage weighs the steps by their expected time (`ux.md` 2.15): each game's files,
        // then for ARL each game of the catalog with its pictures and its records, ARL's files and
        // the System disk, which is read, kept once and written.
        let share = |work: &Work| match (work.writes(), work.converts()) {
            (false, _) => 0,
            (true, false) => work.size() + Written::GAME,
            (true, true) => work.size() + Written::GAME + Written::CONVERT,
        };
        let system = SystemDisk::on(&root);
        let workbench = fs::metadata(&system.path).map_or(0, |disk| disk.len() * 3);
        let arl_share = match &arl {
            Some(_) => {
                let games = (works.iter())
                    .filter(|work| matches!(work.start, Some(Ok(_))))
                    .count();
                games as u64 * Written::CATALOG_GAME + Written::ARL + workbench
            }
            None => 0,
        };
        let mut written = Written {
            ctx,
            done: 0,
            total: works.iter().map(share).sum::<u64>() + arl_share + Written::FINISH,
        };
        let mut report = Report::default();
        let mut broken = HashSet::new();
        // Games to copy and to convert: how many, and how many begun.
        let mut copies = (0, 0);
        let mut conversions = (0, 0);
        for work in works.iter().filter(|work| work.writes()) {
            match work.converts() {
                true => conversions.1 += 1,
                false => copies.1 += 1,
            }
        }
        let ended = works
            .iter()
            .enumerate()
            .try_for_each(|(index, work)| {
                match (work.writes(), work.converts()) {
                    (false, _) => {}
                    (true, true) => {
                        conversions.0 += 1;
                        let (done, total) = conversions;
                        ctx.set_stage(Stage::Converting { done, total });
                    }
                    (true, false) => {
                        copies.0 += 1;
                        let (done, total) = copies;
                        ctx.set_stage(Stage::Copying { done, total });
                    }
                }
                // Where the bar stands after this game, whether its files could be written or not.
                let end = written.done + share(work);
                let files =
                    (work.pieces.iter()).try_for_each(|piece| piece.write(&root, &mut written));
                match files {
                    Ok(()) => {
                        match (work.writes(), work.converts()) {
                            (false, _) => {}
                            (true, true) => report.converted += 1,
                            (true, false) => report.copied += 1,
                        }
                        written.add(end.saturating_sub(written.done));
                        Ok(())
                    }
                    Err(Stop::Game(obstacle)) => {
                        report.failed.push((index, obstacle));
                        broken.insert(index);
                        written.skip(end.saturating_sub(written.done));
                        Ok(())
                    }
                    Err(stop) => Err(stop),
                }
            })
            .and_then(|()| match arl {
                Some(arl) => {
                    (report.played, report.startable, report.dropped) =
                        arl.write(&root, &works, &broken, &mut written)?;
                    ctx.set_stage(Stage::AddingToWorkbench);
                    let hook = system.add_hook();
                    log::info!("start hook in the stick's Workbench: {hook:?}");
                    report.hook = Some(hook);
                    written.add(workbench);
                    Ok(())
                }
                None => Ok(()),
            });
        match ended {
            Ok(()) => {
                // Each file was stored as it was written; the folders made on the way are
                // stored now.
                ctx.set_stage(Stage::Finishing);
                #[cfg(unix)]
                if let Err(error) = fs::File::open(&root).and_then(|folder| folder.sync_all()) {
                    log::debug!("flushing {} failed: {error}", root.display());
                }
                if let Some((file, _)) = &note
                    && let Err(error) = StickContent::read(&root).note(file)
                {
                    log::warn!("the note of the stick cannot be written: {error}");
                }
                written.add(Written::FINISH);
            }
            Err(Stop::Write(failure)) => report.failure = Some(failure),
            Err(Stop::Game(_) | Stop::Cancelled) => {}
        }
        report
    }

    fn failure(report: &Report) -> Option<JobFailure> {
        report.failure.clone()
    }
}

impl Piece {
    fn write(&self, root: &Path, written: &mut Written) -> Result<(), Stop> {
        let unreadable = |_| Stop::Game(PrepObstacle::Unreadable);
        let mut file = SafeFile::create(&root.join(&self.target))?;
        match &self.content {
            Content::Copy(origin) => written.copy(origin.open().map_err(unreadable)?, &mut file)?,
            Content::Adf(origin, image) => {
                written.check()?;
                file.write_all(&origin.adf(*image).map_err(Stop::Game)?)
                    .map_err(StoreError::from)?;
                written.add(self.size);
            }
            Content::Filled(filled) => {
                written.check()?;
                let built = filled
                    .build()
                    .map_err(|_| Stop::Game(PrepObstacle::Unreadable))?;
                built.write(&mut file).map_err(StoreError::from)?;
                written.add(self.size);
            }
            Content::Drawer(drawer) => {
                let data = drawer.write(&mut file, written)?;
                // The headers of the archive.
                written.add(self.size.saturating_sub(data));
            }
            Content::Floppies(name, drawer) => {
                let data = drawer.write(name, &mut file, written)?;
                written.add(self.size.saturating_sub(data));
            }
            Content::Text(text) => {
                file.write_all(text.as_bytes()).map_err(StoreError::from)?;
                written.add(self.size);
            }
        }
        Ok(file.commit()?)
    }
}

impl Drawer {
    /// The drawer's name.
    fn name(&self) -> String {
        (self.0.file_name()).map_or(String::new(), |name| name.to_string_lossy().into_owned())
    }

    /// The members of its archive: the drawer, its folders and files below it, each folder before what it
    /// holds, then its icon.
    fn members(&self) -> Result<Vec<DrawerMember>, ContainerError> {
        let name = self.name();
        let entries = FolderContainer::new(&self.0, &Limits::default()).entries()?;
        let mut members = vec![(name.clone(), None, 0, Timestamp(0))];
        for entry in entries {
            let file = (!entry.is_folder).then(|| self.0.join(&entry.name));
            let mtime = entry.mtime.unwrap_or(Timestamp(0));
            members.push((format!("{name}/{}", entry.name), file, entry.size, mtime));
        }
        let icon = self.0.with_file_name(format!("{name}.info"));
        if let Ok(found) = fs::metadata(&icon)
            && found.is_file()
        {
            members.push((
                format!("{name}.info"),
                Some(icon),
                found.len(),
                Timestamp(0),
            ));
        }
        Ok(members)
    }

    /// The bytes of its archive.
    fn size(members: &[DrawerMember]) -> u64 {
        LhaWriter::size(
            (members.iter())
                .map(|(path, file, size, _)| (path.as_str(), file.as_ref().map(|_| *size))),
        )
    }

    /// Writes the archive into `file`; gives the bytes of its files, which `written` counted.
    fn write(&self, file: &mut SafeFile, written: &mut Written) -> Result<u64, Stop> {
        let unreadable = |_| Stop::Game(PrepObstacle::Unreadable);
        let members = self.members().map_err(unreadable)?;
        let mut writer = LhaWriter::new(file);
        let mut data = 0;
        for (path, file, size, mtime) in members {
            written.check()?;
            let attributes = LhaAttributes { protect: 0, mtime };
            match file {
                None => writer.add_folder(&path, attributes),
                Some(file) => {
                    let bytes = fs::read(file).map_err(|_| Stop::Game(PrepObstacle::Unreadable))?;
                    writer.add_file(&path, &bytes, attributes)
                }
            }
            .map_err(StoreError::from)?;
            written.add(size);
            data += size;
        }
        writer.finish().map_err(StoreError::from)?;
        Ok(data)
    }
}

impl From<StoreError> for Stop {
    fn from(error: StoreError) -> Stop {
        Stop::Write(match error {
            StoreError::Full => JobFailure::StorageFull,
            StoreError::ReadOnly => JobFailure::ReadOnly,
            StoreError::Damaged(text) | StoreError::Io(text) => JobFailure::Failed(text.into()),
        })
    }
}

impl Written<'_> {
    // The time a step takes besides writing its bytes, as the bytes a stick writes meanwhile at
    // about 10 MB/s. Estimates (a file created and flushed on FAT, a cover drawn), not measured.
    /// A game's files created, flushed and renamed.
    const GAME: u64 = 512 << 10;
    /// A game unpacked from an archive or converted, besides `GAME`.
    const CONVERT: u64 = 512 << 10;
    /// A game's tile and cover drawn for ARL: its image decoded, scaled, made RGB565.
    const DRAW: u64 = 512 << 10;
    /// A game of ARL's catalog: its tile and cover (drawn or not) and its records.
    const CATALOG_GAME: u64 = Self::PICTURES + Self::DRAW + Self::RECORD;
    /// The bytes of a game's tile and cover in the packs, in RGB565.
    const PICTURES: u64 = {
        let ((tile_x, tile_y), (cover_x, cover_y)) = (StickCatalog::TILE, StickCatalog::COVER);
        (tile_x as u64 * tile_y as u64 + cover_x as u64 * cover_y as u64) * 2
    };
    /// A game's records in the game lists.
    const RECORD: u64 = 4 << 10;
    /// ARL's program, its UI files, WHDLoad: read to compare, written when changed.
    const ARL: u64 = 2 << 20;
    /// The note and the folders stored at the end.
    const FINISH: u64 = 256 << 10;

    fn add(&mut self, bytes: u64) {
        self.done += bytes;
        self.ctx
            .progress(self.done, Some(self.total.max(self.done)));
    }

    /// Takes work that is already done on the stick out of the total.
    fn skip(&mut self, bytes: u64) {
        self.total = self.total.saturating_sub(bytes).max(self.done);
        self.ctx.progress(self.done, Some(self.total));
    }

    /// Stops when the job is cancelled.
    fn check(&self) -> Result<(), Stop> {
        self.ctx.checkpoint().map_err(|_| Stop::Cancelled)
    }

    /// Copies a file or member into `file`, counting its bytes once the stick has them: the system
    /// holds back what it was handed, so a large file is stored in portions as it goes, and the
    /// commit after it stores the rest (`ux.md` section 6).
    fn copy(&mut self, mut source: Box<dyn ByteSource>, file: &mut SafeFile) -> Result<(), Stop> {
        const CHUNK: usize = 1 << 20;
        const PORTION: u64 = 32 << 20;
        let mut buffer = vec![0; CHUNK];
        let mut held = 0;
        loop {
            self.check()?;
            let read = source
                .read(&mut buffer)
                .map_err(|_| Stop::Game(PrepObstacle::Unreadable))?;
            if read == 0 {
                self.add(held);
                return Ok(());
            }
            file.write_all(&buffer[..read]).map_err(StoreError::from)?;
            held += read as u64;
            if held >= PORTION {
                file.sync()?;
                self.add(mem::take(&mut held));
            }
        }
    }
}

impl Names {
    /// `stem` in `folder`, or with " (2)", " (3)" … when another file or folder there has it.
    fn add(&mut self, folder: &str, stem: &str) -> String {
        (1..)
            .map(|n| match n {
                1 => stem.to_string(),
                n => format!("{stem} ({n})"),
            })
            .find(|name| self.0.insert(format!("{folder}/{name}").to_lowercase()))
            .expect("some number is free")
    }
}

/// `text` as a file name that FAT32 and exFAT take: without `" * / : < > ? \ |` and control
/// characters, without dots and spaces at the ends, at most 100 characters.
fn fat_name(text: &str) -> String {
    const MAX: usize = 100;
    let mut name = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            ':' => name.push_str(" - "),
            '/' | '\\' | '|' => name.push('-'),
            '"' => name.push('\''),
            '*' | '?' | '<' | '>' => {}
            c if c.is_whitespace() => name.push(' '),
            c if c.is_control() => {}
            c => name.push(c),
        }
    }
    let name: String = name
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(MAX)
        .collect();
    match name.trim_matches(['.', ' ']) {
        "" => "Untitled".to_string(),
        name => name.to_string(),
    }
}

/// A part of a genre id as a name: "run-and-gun" → "Run and gun".
fn genre_name(part: &str) -> String {
    let mut name = part.replace('-', " ");
    if let Some(first) = name.get(..1) {
        name.replace_range(..1, &first.to_ascii_uppercase());
    }
    name
}
