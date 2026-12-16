//! "Prepare stick for THEA1200": puts the library's games on a stick in the formats THEA1200's own
//! menu loads (`platforms.md` 1: WHDLoad `.lha`, `.adf`, `.hdf`/`.vhd`, `.iso`/`.cue`, `.m3u`) and
//! writes the stick catalog of route B (`docs/design/stick-catalog.md`).
//!
//! Layout: `Games/`, `Programs/`, `Demos/` by kind (firmware up to 1.0.2 reads only these), then a
//! folder per letter or genre, split into ranges such as `AA-AL` above 200 games, as RGL suggests
//! against its limit of files per folder. A game is `<Title>.lha`, `.adf`, `.iso`, `.hdf` or `.vhd`;
//! several disks are `<Title>.m3u` with the disks in `<Title>/` (relative paths, as in the THEA1200
//! manual); a cue sheet goes with its tracks into `<Title>/`.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::Arc;

use arl_formats::adz::AdzImage;
use arl_formats::dms::{DmsError, DmsImage};
use arl_formats::{
    ByteSource, Container, ContainerEntry, ContainerError, Containers, CueSheet, FileSource,
    FileType, Limits,
};
use arl_model::{
    AmigaModel, Availability, CdFormat, Chipset, ControlDevice, DiskImage, FileRef, Game, GenreId,
    Kind, Machine, Media, Players, Source, SourceId, SourceState, Timestamp, VideoStandard,
    WhdloadPacking,
};
use arl_observable::{List, Value};
use arl_store::StoreError;
use arl_store::catalog::{CatalogFormat, CatalogGame, CatalogTree, StickCatalog};
use arl_store::safe_file::SafeFile;

use crate::{
    Context, Job, JobEnd, JobFailure, JobKind, JobSpec, JobSubject, Lane, Priority, Task,
    TaskContext,
};

#[cfg(test)]
mod tests;

/// Makes an ILBM cover of `width`×`height` from the bytes of an image file: `arl_media::Ilbm`,
/// set by the program, since `arl-core` does not depend on `arl-media`.
pub type CoverEncoder = Arc<dyn Fn(&[u8], u32, u32) -> Option<Vec<u8>> + Send + Sync>;

/// "Prepare stick for THEA1200": copies and converts games and writes the stick catalog.
pub struct StickPrep {
    ctx: Context,
    this: Weak<StickPrep>,
    folders: Value<PrepFolders>,
    covers: RefCell<Option<CoverEncoder>>,
    result: Value<Option<Rc<PrepResult>>>,
}

impl StickPrep {
    pub fn new(ctx: &Context) -> Rc<StickPrep> {
        Rc::new_cyclic(|this| StickPrep {
            ctx: ctx.clone(),
            this: this.clone(),
            folders: Value::new(PrepFolders::default()),
            covers: RefCell::new(None),
            result: Value::new(None),
        })
    }

    /// How the games are grouped on the stick; `plan` reads it.
    pub fn folders(&self) -> &Value<PrepFolders> {
        &self.folders
    }

    /// Sets how catalog covers are made; without it the catalog has none.
    pub fn set_cover_encoder(&self, encoder: CoverEncoder) {
        *self.covers.borrow_mut() = Some(encoder);
    }

    /// Works out on the target's disk lane what putting the library's games on `target` takes;
    /// `then` gets the plan. Games whose copies are all on sticks that are away are left out.
    pub fn plan(&self, target: &Rc<Source>, then: impl FnOnce(PrepPlan) + 'static) {
        let ctx = &self.ctx;
        let target_id = target.id().clone();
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
            entries.push(Entry::of(&game, candidates));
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
        let task = Planning {
            root: root.clone(),
            entries,
            fat,
            folders: self.folders.get(),
        };
        ctx.jobs.start(
            spec,
            task,
            |()| {},
            move |end| {
                let planned = match end {
                    JobEnd::Done(planned) => planned,
                    JobEnd::Cancelled | JobEnd::Panicked(_) => Planned::default(),
                };
                let mut plan = PrepPlan {
                    copy: Vec::new(),
                    convert: Vec::new(),
                    impossible: Vec::new(),
                    needed: 0,
                    free,
                    package: planned.package,
                    target: target_id,
                    root,
                    works: Vec::new(),
                };
                let mut works = planned.works.into_iter();
                for game in games {
                    match works.next().unwrap_or(Err(PrepObstacle::Unreadable)) {
                        Err(obstacle) => plan.impossible.push((game, obstacle)),
                        Ok(work) => {
                            if !work.pieces.is_empty() {
                                plan.needed +=
                                    work.pieces.iter().map(|piece| piece.size).sum::<u64>();
                                if work.converts() {
                                    plan.convert.push(game.clone());
                                } else {
                                    plan.copy.push(game.clone());
                                }
                            }
                            plan.works.push((game, work));
                        }
                    }
                }
                then(plan);
            },
        );
    }

    /// Writes what the plan lists, then the catalog of all games the plan puts on the stick.
    pub fn start(&self, plan: PrepPlan) -> Rc<Job> {
        let (games, works): (Vec<Rc<Game>>, Vec<Work>) = plan.works.into_iter().unzip();
        let task = Preparation {
            root: plan.root,
            works,
            covers: self.covers.borrow().clone(),
            created: Timestamp(self.ctx.environment.clock.now()),
        };
        let spec = JobSpec {
            kind: JobKind::StickPrep,
            subject: JobSubject::Source(plan.target.clone()),
            lane: Lane::Disk(plan.target),
            priority: Priority::Normal,
            visible: true,
            can_pause: true,
            can_cancel: true,
        };
        let this = self.this.clone();
        self.ctx.jobs.start(
            spec,
            task,
            |()| {},
            move |end| {
                let (JobEnd::Done(report), Some(this)) = (end, this.upgrade()) else {
                    return;
                };
                let failed = report
                    .failed
                    .into_iter()
                    .map(|(index, obstacle)| (games[index].clone(), obstacle))
                    .collect();
                this.result.set(Some(Rc::new(PrepResult {
                    copied: report.copied,
                    converted: report.converted,
                    failed,
                })));
            },
        )
    }

    /// The result of the last preparation.
    pub fn result(&self) -> &Value<Option<Rc<PrepResult>>> {
        &self.result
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
    /// Games whose files are copied as they are.
    pub copy: Vec<Rc<Game>>,
    /// Games unpacked from archives or converted from DMS or ADZ.
    pub convert: Vec<Rc<Game>>,
    pub impossible: Vec<(Rc<Game>, PrepObstacle)>,
    /// Bytes still to be written; files from an earlier preparation stay.
    pub needed: u64,
    pub free: u64,
    /// The THEA1200 WHDLoad Package is on the stick (`THEA1200/version.txt`); WHDLoad games need it.
    pub package: bool,
    target: SourceId,
    root: PathBuf,
    /// Every game the stick will have, also those that are there already.
    works: Vec<(Rc<Game>, Work)>,
}

/// Why a game cannot be put on the stick for THEA1200.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PrepObstacle {
    /// No copy is here; download it first.
    OnlineOnly,
    /// An image format that cannot be converted (IPF, SCP, FDI, CHD, a raw CD image).
    UnsupportedImage,
    /// A WHDLoad install as LZX archive or drawer: THEA1200 loads only `.lha`.
    UnsupportedWhdload,
    EncryptedDms,
    /// A file of 4 GiB or more on a FAT32 stick.
    TooLarge,
    /// A file is missing, damaged or cannot be read.
    Unreadable,
}

/// What a preparation did.
#[derive(Clone, Debug, PartialEq)]
pub struct PrepResult {
    pub copied: u32,
    pub converted: u32,
    pub failed: Vec<(Rc<Game>, PrepObstacle)>,
}

/// What the worker needs of a game: its catalog record and the local copies, the chosen first.
#[derive(Clone, Debug)]
struct Entry {
    /// Path, format, disks and the machine are filled in when the copy is chosen.
    game: CatalogGame,
    genre: Option<GenreId>,
    publisher: Option<Arc<str>>,
    cover: Option<Arc<Path>>,
    candidates: Vec<Candidate>,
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
}

/// A game on the stick and the files still to be written for it.
#[derive(Clone, Debug)]
struct Work {
    entry: Entry,
    /// The folder of the game for the catalog's folder tree.
    folder: String,
    pieces: Vec<Piece>,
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
    Text(String),
}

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
}

#[derive(Default)]
struct Planned {
    works: Vec<Result<Work, PrepObstacle>>,
    package: bool,
}

/// Writing the stick.
struct Preparation {
    root: PathBuf,
    works: Vec<Work>,
    covers: Option<CoverEncoder>,
    created: Timestamp,
}

/// What writing did, by index into the works.
#[derive(Default)]
struct Report {
    copied: u32,
    converted: u32,
    failed: Vec<(usize, PrepObstacle)>,
    failure: Option<JobFailure>,
}

/// Why writing a game stopped.
enum Stop {
    /// This game cannot be written; the others go on.
    Game(PrepObstacle),
    /// The stick cannot be written: the preparation ends.
    Write(JobFailure),
    Cancelled,
}

/// Bytes written so far, for the job's progress.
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
                sort_title: game.sort_title().to_string(),
                path: String::new(),
                arguments: String::new(),
                cover: String::new(),
                year: game.year(),
                kind: game.kind(),
                format: CatalogFormat::Floppy,
                chipset: Chipset::Ocs,
                model: AmigaModel::A500,
                players: match game.players() {
                    None => 0,
                    Some(Players::One) => 1,
                    Some(Players::TwoTogether | Players::TwoInTurns) => 2,
                    Some(Players::ThreeOrMore) => 3,
                },
                disks: 0,
                genre: None,
                ntsc: false,
                favourite: game.favourite(),
                cd32_pad: controls.contains(&ControlDevice::Cd32Pad),
                mouse: controls.contains(&ControlDevice::Mouse),
            },
            genre: game.genre(),
            publisher: game.publisher(),
            cover: game.cover().image,
            candidates,
        }
    }

    /// The first copy that can go on the stick and what it becomes; else why the chosen cannot.
    fn shape(&self, fat: bool) -> Result<(usize, Shape), PrepObstacle> {
        let mut first = None;
        for (index, candidate) in self.candidates.iter().enumerate() {
            match candidate.shape(fat) {
                Ok(shape) => return Ok((index, shape)),
                Err(obstacle) => {
                    first.get_or_insert(obstacle);
                }
            }
        }
        Err(first.unwrap_or(PrepObstacle::OnlineOnly))
    }

    /// Names the files of `shape` in `folder` and completes the record.
    fn work(
        mut self,
        candidate: usize,
        shape: Shape,
        folder: String,
        names: &mut Names,
        root: &Path,
    ) -> Work {
        let Candidate { media, machine, .. } = &self.candidates[candidate];
        let game = &mut self.game;
        (game.model, game.chipset) = (machine.model, machine.chipset);
        game.ntsc = machine.video == VideoStandard::Ntsc;
        (game.format, game.disks) = match media {
            Media::Whdload(_) => (CatalogFormat::WhdloadArchive, 0),
            Media::Floppies(set) if set.disks.len() + set.save_disks.len() > 1 => {
                (CatalogFormat::FloppyPlaylist, set.disks.len() as u8)
            }
            Media::Floppies(set) => (CatalogFormat::Floppy, set.disks.len() as u8),
            Media::Cd(_) => (CatalogFormat::Cd, 1),
            Media::HardFile(_) => (CatalogFormat::HardFile, 0),
        };
        let mut pieces = Vec::new();
        let (path, folder) = match shape {
            Shape::InPlace(path) => {
                let folder = path
                    .rsplit_once('/')
                    .map_or("", |(folder, _)| folder)
                    .to_string();
                (path, folder)
            }
            Shape::Single(extension, content, size) => {
                let name = names.add(&folder, &fat_name(&game.title));
                let path = format!("{folder}/{name}.{extension}");
                pieces.push(Piece {
                    target: path.clone(),
                    size,
                    content,
                });
                (path, folder)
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
                let path = format!("{folder}/{name}.m3u");
                pieces.push(Piece {
                    target: path.clone(),
                    size: playlist.len() as u64,
                    content: Content::Text(playlist),
                });
                (path, folder)
            }
            Shape::Cue((cue, size), tracks) => {
                let name = names.add(&folder, &fat_name(&game.title));
                let path = format!("{folder}/{name}/{name}.cue");
                pieces.push(Piece {
                    target: path.clone(),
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
                (path, folder)
            }
        };
        game.path = path;
        // What an earlier preparation wrote stays.
        pieces.retain(|piece| {
            fs::metadata(root.join(&piece.target)).map_or(true, |found| found.len() != piece.size)
        });
        Work {
            entry: self,
            folder,
            pieces,
        }
    }
}

impl Candidate {
    /// What this copy becomes on the stick, or why it cannot go there.
    fn shape(&self, fat: bool) -> Result<Shape, PrepObstacle> {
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
            && ["lha", "adf", "hdf", "vhd", "iso"].contains(&extension(file).as_str())
        {
            return Ok(Shape::InPlace(file.path.as_str().to_string()));
        }
        let shape = match &self.media {
            Media::Whdload(package) => match package.packed {
                WhdloadPacking::Lha => {
                    let (origin, size) = self.origin(&package.file)?;
                    Shape::Single("lha", Content::Copy(origin), size)
                }
                WhdloadPacking::Lzx | WhdloadPacking::Folder => {
                    return Err(PrepObstacle::UnsupportedWhdload);
                }
            },
            Media::Floppies(set) => {
                let mut disks = set
                    .disks
                    .iter()
                    .chain(&set.save_disks)
                    .map(|disk| match disk.image {
                        DiskImage::Adf | DiskImage::ExtendedAdf => {
                            let (origin, size) = self.origin(&disk.file)?;
                            Ok((Content::Copy(origin), size))
                        }
                        DiskImage::Dms | DiskImage::Adz => {
                            let (origin, _) = self.origin(&disk.file)?;
                            let size = origin.adf(disk.image)?.len() as u64;
                            Ok((Content::Adf(origin, disk.image), size))
                        }
                        DiskImage::Ipf | DiskImage::Scp | DiskImage::Fdi => {
                            Err(PrepObstacle::UnsupportedImage)
                        }
                    })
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
            Shape::InPlace(_) => 0,
        };
        if fat && largest > FAT_LIMIT {
            return Err(PrepObstacle::TooLarge);
        }
        Ok(shape)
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
                    let entry = Origin::entry(container.as_mut(), &wanted).map_err(unreadable)?;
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
        let mut source = FileSource::open(&self.file)?;
        let mut head = Vec::with_capacity(FileType::CD_HEAD);
        (&mut source)
            .take(FileType::CD_HEAD as u64)
            .read_to_end(&mut head)?;
        source.seek(SeekFrom::Start(0))?;
        let file_type = FileType::detect(&head, &self.file.to_string_lossy(), source.len());
        let mut container = Containers::open(file_type, Box::new(source), &limits)?;
        for member in outer {
            let entry = Origin::entry(container.as_mut(), member)?;
            let head = container.read(&entry, FileType::CD_HEAD)?;
            container =
                container.open_container(&entry, FileType::detect(&head, member, entry.size))?;
        }
        let entry = Origin::entry(container.as_mut(), last)?;
        Ok(Some((container, entry)))
    }

    /// The member of that name; a cue sheet may name its tracks in another case.
    fn entry(container: &mut dyn Container, name: &str) -> Result<ContainerEntry, ContainerError> {
        let entries = container.entries()?;
        entries
            .iter()
            .find(|entry| entry.name == name)
            .or_else(|| {
                entries
                    .iter()
                    .find(|entry| entry.name.eq_ignore_ascii_case(name))
            })
            .cloned()
            .ok_or_else(|| {
                std::io::Error::new(std::io::ErrorKind::NotFound, format!("no member {name}"))
                    .into()
            })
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

    fn run(self: Box<Self>, _ctx: &TaskContext<()>) -> Planned {
        // RGL names no number for its limit of files per folder.
        const FOLDER_LIMIT: usize = 200;
        let Planning {
            root,
            entries,
            fat,
            folders,
        } = *self;
        // A source without a folder: every game is unreadable there.
        if root.as_os_str().is_empty() {
            return Planned::default();
        }
        let shapes: Vec<_> = entries.iter().map(|entry| entry.shape(fat)).collect();

        // Files that stay where they are keep their names.
        let mut names = Names::default();
        for shape in &shapes {
            if let Ok((_, Shape::InPlace(path))) = shape {
                let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
                names.add(folder, name.rsplit_once('.').map_or(name, |(stem, _)| stem));
            }
        }

        // The games of each group folder below the kind's folder, in sort order.
        let mut groups: BTreeMap<(&str, String), Vec<usize>> = BTreeMap::new();
        for (index, (entry, shape)) in entries.iter().zip(&shapes).enumerate() {
            if matches!(shape, Ok((_, Shape::InPlace(_))) | Err(_)) {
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
                (PrepFolders::Letters, _) => match game.sort_title.chars().next() {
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
            members.sort_by(|&a, &b| entries[a].game.sort_title.cmp(&entries[b].game.sort_title));
            let folder = format!("{kind}/{group}");
            if members.len() <= FOLDER_LIMIT {
                for index in members {
                    folder_of[index] = folder.clone();
                }
                continue;
            }
            let prefix = |index: usize| {
                let start: String = entries[index].game.sort_title.chars().take(2).collect();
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

        let works = entries
            .into_iter()
            .zip(shapes)
            .zip(folder_of)
            .map(|((entry, shape), folder)| {
                let (candidate, shape) = shape?;
                Ok(entry.work(candidate, shape, folder, &mut names, &root))
            })
            .collect();
        Planned {
            works,
            package: root.join("THEA1200/version.txt").is_file(),
        }
    }
}

impl Work {
    /// True when a file still to be written is unpacked or converted.
    fn converts(&self) -> bool {
        self.pieces.iter().any(|piece| match &piece.content {
            Content::Copy(origin) => !origin.inner.is_empty(),
            Content::Adf(..) => true,
            Content::Text(_) => false,
        })
    }
}

impl Task for Preparation {
    type Update = ();
    type Done = Report;

    fn run(self: Box<Self>, ctx: &TaskContext<()>) -> Report {
        if self.root.as_os_str().is_empty() {
            return Report::default();
        }
        let mut written = Written {
            ctx,
            done: 0,
            total: self
                .works
                .iter()
                .flat_map(|work| &work.pieces)
                .map(|piece| piece.size)
                .sum(),
        };
        let mut report = Report::default();
        let mut placed = Vec::new();
        let ended = self
            .works
            .iter()
            .enumerate()
            .try_for_each(|(index, work)| {
                let pieces = &work.pieces;
                match pieces
                    .iter()
                    .try_for_each(|piece| piece.write(&self.root, &mut written))
                {
                    Ok(()) => {
                        match (pieces.is_empty(), work.converts()) {
                            (true, _) => {}
                            (false, true) => report.converted += 1,
                            (false, false) => report.copied += 1,
                        }
                        placed.push(work);
                        Ok(())
                    }
                    Err(Stop::Game(obstacle)) => {
                        report.failed.push((index, obstacle));
                        Ok(())
                    }
                    Err(stop) => Err(stop),
                }
            })
            .and_then(|()| self.write_catalog(placed));
        if let Err(Stop::Write(failure)) = ended {
            report.failure = Some(failure);
        }
        report
    }

    fn failure(report: &Report) -> Option<JobFailure> {
        report.failure.clone()
    }
}

impl Preparation {
    /// The catalog of the games on the stick, with covers made where missing or older than the image.
    fn write_catalog(&self, mut placed: Vec<&Work>) -> Result<(), Stop> {
        let folder = self.root.join(StickCatalog::FOLDER);
        let covers = folder.join("covers");
        let (width, height) = StickCatalog::COVER_SIZE;
        let modified = |path: &Path| fs::metadata(path).and_then(|found| found.modified()).ok();
        placed.sort_by(|a, b| a.entry.game.sort_title.cmp(&b.entry.game.sort_title));
        let mut catalog = StickCatalog {
            created: self.created,
            games: Vec::with_capacity(placed.len()),
            categories: Vec::new(),
        };
        let mut drawn = HashSet::new();
        for (index, work) in placed.into_iter().enumerate() {
            let index = index as u32;
            let entry = &work.entry;
            let mut game = entry.game.clone();
            if let Some(genre) = &entry.genre {
                let path = genre.0.split('/').map(genre_name);
                game.genre = catalog.add_to_category(CatalogTree::Genres, path, index);
            }
            catalog.add_to_category(CatalogTree::Folders, work.folder.split('/'), index);
            if let Some(year) = game.year {
                catalog.add_to_category(CatalogTree::Years, [year.0.to_string()], index);
            }
            if let Some(publisher) = &entry.publisher {
                catalog.add_to_category(CatalogTree::Publishers, [publisher], index);
            }
            if let (Some(encoder), Some(image)) = (&self.covers, &entry.cover) {
                let name = format!("{}.iff", game.id);
                let path = covers.join(&name);
                let made = modified(&path);
                let fresh = made.is_some() && made >= modified(image);
                let cover = (!fresh)
                    .then(|| fs::read(image).ok())
                    .flatten()
                    .and_then(|bytes| encoder(&bytes, width, height));
                if let Some(cover) = &cover {
                    SafeFile::save(&path, cover)?;
                }
                if fresh || cover.is_some() {
                    game.cover = name.clone();
                    drawn.insert(name);
                }
            }
            catalog.games.push(game);
        }
        for file in fs::read_dir(&covers).into_iter().flatten().flatten() {
            if !drawn.contains(file.file_name().to_string_lossy().as_ref()) {
                let _ = fs::remove_file(file.path());
            }
        }
        Ok(catalog.write(&folder)?)
    }
}

impl Piece {
    fn write(&self, root: &Path, written: &mut Written) -> Result<(), Stop> {
        const CHUNK: usize = 1 << 20;
        let unreadable = |_| Stop::Game(PrepObstacle::Unreadable);
        let mut file = SafeFile::create(&root.join(&self.target))?;
        match &self.content {
            Content::Copy(origin) => {
                let mut source = origin.open().map_err(unreadable)?;
                let mut buffer = vec![0; CHUNK];
                loop {
                    written.ctx.checkpoint().map_err(|_| Stop::Cancelled)?;
                    let read = source
                        .read(&mut buffer)
                        .map_err(|_| Stop::Game(PrepObstacle::Unreadable))?;
                    if read == 0 {
                        break;
                    }
                    file.write_all(&buffer[..read]).map_err(StoreError::from)?;
                    written.add(read as u64);
                }
            }
            Content::Adf(origin, image) => {
                written.ctx.checkpoint().map_err(|_| Stop::Cancelled)?;
                file.write_all(&origin.adf(*image).map_err(Stop::Game)?)
                    .map_err(StoreError::from)?;
                written.add(self.size);
            }
            Content::Text(text) => file.write_all(text.as_bytes()).map_err(StoreError::from)?,
        }
        Ok(file.commit()?)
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
    fn add(&mut self, bytes: u64) {
        self.done += bytes;
        self.ctx.progress(self.done, Some(self.total));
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
