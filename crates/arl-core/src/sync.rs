//! Keeping library, database and Pegasus files in step with the local sources: the known games of a
//! source, the scan job and its updates, the user's data of games.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

use arl_model::{
    EmulatorSettingsChange, Game, GameChange, GameId, GameKey, GameRow, KnownId, Media, RelPath,
    RomRole, ScanUpdate, ScannedGame, SettingKey, SettingOrigin, SettingValue, Source,
    SourceFailure, SourceId, SourceKind, SourceState, Timestamp, TitleKey, Variant, VariantId,
    VariantRow,
};
use arl_observable::{List, ListChange, Observable, TurnKey};
use arl_store::db::Fingerprints;
use arl_store::db::metadata::FoundMedia;
use arl_store::files::UserData;
use arl_store::pegasus::{PegasusFile, PegasusFiles};

use crate::jobs::task::Call;
use crate::scan::Scanner;
use crate::{
    Context, Job, JobChange, JobCounts, JobEnd, JobFailure, JobKind, JobSpec, JobSubject, Lane,
    Notice, NoticeKind, Priority, Task, TaskContext,
};

/// What the scan of one local source needs; the `Scanner` is made from it.
#[derive(Clone, Debug)]
pub struct ScanOrder {
    pub source: SourceId,
    /// The paths of the files found are relative to it: a stick's mount point, `/` for this
    /// device, whose paths are the absolute ones.
    pub root: PathBuf,
    /// The folders to walk; one that does not exist is empty. A scan skips `.arl/` and temporary
    /// files (`SafeFile::TEMP_SUFFIX`).
    pub folders: Vec<PathBuf>,
    /// Pictures and texts taken from archives may be copied to the source; else to the cache.
    pub writable: bool,
    /// The files as the last scan saw them.
    pub known: Fingerprints,
}

/// How a scan ended: a folder that cannot be read fails it.
pub type ScanEnd = Result<(), SourceFailure>;

/// The scan of one source as a job: the `Scanner`, or a scripted scan in tests.
pub struct Scan(Box<dyn Task<Update = ScanUpdate, Done = ScanEnd>>);

impl Scan {
    pub fn new(task: impl Task<Update = ScanUpdate, Done = ScanEnd>) -> Scan {
        Scan(Box::new(task))
    }
}

impl Task for Scan {
    type Update = ScanUpdate;
    type Done = ScanEnd;

    fn run(self: Box<Self>, ctx: &TaskContext<ScanUpdate>) -> ScanEnd {
        let Scan(task) = *self;
        task.run(ctx)
    }

    fn failure(done: &ScanEnd) -> Option<JobFailure> {
        match done {
            Ok(()) => None,
            Err(SourceFailure::Unreadable(text) | SourceFailure::ListFailed(text)) => {
                Some(JobFailure::Failed(text.clone()))
            }
        }
    }
}

/// The job of a scan from its start: it runs the scan that comes once the source's fingerprints
/// are read, so the job is there (and can be seen, paused and cancelled) at once.
struct Waiting(mpsc::Receiver<Scan>);

impl Task for Waiting {
    type Update = ScanUpdate;
    type Done = ScanEnd;

    fn run(self: Box<Self>, ctx: &TaskContext<ScanUpdate>) -> ScanEnd {
        loop {
            if ctx.checkpoint().is_err() {
                return Ok(());
            }
            match self.0.recv_timeout(Duration::from_millis(20)) {
                Ok(scan) => return Box::new(scan).run(ctx),
                Err(RecvTimeoutError::Timeout) => {}
                // The source went away before its scan began.
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
            }
        }
    }

    fn failure(done: &ScanEnd) -> Option<JobFailure> {
        Scan::failure(done)
    }
}

/// Keeps the library, the database and the Pegasus files of the local sources in step: loads the
/// known games of a source, runs its scan and applies what it finds, stores the user's data of
/// games when it changes.
///
/// The ids of new games and variants count on from the database's next ids (`Context::ids`,
/// shared with the online service), so rows can be made on the main thread. Every update of a scan goes through the database lane in order,
/// also those that need no answer, so the end of a scan is applied after all its updates.
pub(crate) struct LibrarySync {
    ctx: Context,
    scanner: RefCell<Rc<dyn Fn(ScanOrder) -> Scan>>,
    /// The running scan of each source.
    scans: RefCell<HashMap<SourceId, Rc<Job>>>,
    /// Sources whose last scan was stopped before its end.
    stopped: RefCell<HashSet<SourceId>>,
    /// Pegasus writes queued or running, per source.
    writes: RefCell<HashMap<SourceId, u32>>,
    /// Games whose user data changed in this turn: their rows and Pegasus blocks are written at its end.
    changed: RefCell<Vec<Rc<Game>>>,
    /// Copies whose user's settings changed in this turn: their layers are stored at its end.
    settings: RefCell<Vec<Rc<Variant>>>,
    /// Games with new copies on writable sources: their Pegasus blocks are written at the end of the turn.
    found: RefCell<Vec<Rc<Game>>>,
    /// The files a scan wrote beside new copies, for their Pegasus blocks.
    written: RefCell<HashMap<VariantId, Vec<RelPath>>>,
    this: Weak<LibrarySync>,
}

impl LibrarySync {
    pub(crate) fn new(ctx: &Context) -> Rc<LibrarySync> {
        let sync = Rc::new_cyclic(|this| LibrarySync {
            ctx: ctx.clone(),
            scanner: RefCell::new(Rc::new(|order| Scan::new(Scanner::new(order)))),
            scans: RefCell::new(HashMap::new()),
            stopped: RefCell::new(HashSet::new()),
            writes: RefCell::new(HashMap::new()),
            changed: RefCell::new(Vec::new()),
            settings: RefCell::new(Vec::new()),
            found: RefCell::new(Vec::new()),
            written: RefCell::new(HashMap::new()),
            this: this.clone(),
        });
        let this = sync.this.clone();
        ctx.library.games().changed().attach(move |change| {
            let Some(sync) = this.upgrade() else {
                return;
            };
            match change {
                ListChange::Inserted { item, .. } => {
                    sync.watch(item);
                    sync.flush_later();
                }
                ListChange::Removed { .. } | ListChange::Reset => sync.flush_later(),
                ListChange::Moved { .. } | ListChange::Changed { .. } => {}
            }
        });
        sync
    }

    pub(crate) fn set_scanner(&self, scanner: impl Fn(ScanOrder) -> Scan + 'static) {
        *self.scanner.borrow_mut() = Rc::new(scanner);
    }

    /// Reads the next ids of the open database; without one they count on from where they are.
    pub(crate) fn start(&self, then: impl FnOnce() + 'static) {
        let ids = self.ctx.ids.clone();
        self.ctx.db.read(
            |db| Ok((db.next_game_id()?, db.next_variant_id()?)),
            move |next| {
                match next {
                    Ok(next) => ids.count_from(next),
                    Err(error) => log::warn!("no ids from the database: {error}"),
                }
                then();
            },
        );
    }

    /// Adds the games the database knows on the source to the library, in batches; then `then`.
    pub(crate) fn load(&self, source: &Rc<Source>, then: impl FnOnce() + 'static) {
        let this = self.this.clone();
        self.ctx.load_games(
            source,
            None,
            Box::new(move || {
                if let Some(sync) = this.upgrade() {
                    sync.flush_later();
                }
                then();
            }),
        );
    }

    /// Scans the folders of a local source; `scanned` runs when the scan ended well. The job starts
    /// at once; its scan follows when the source's fingerprints are read.
    pub(crate) fn scan(
        &self,
        source: &Rc<Source>,
        folders: Vec<PathBuf>,
        scanned: impl FnOnce() + 'static,
    ) {
        let Some(root) = source.root() else {
            return;
        };
        self.stop(source);
        let id = source.id().clone();
        let (this, weak) = (self.this.clone(), Rc::downgrade(source));
        let new = Rc::new(Cell::new(0));
        let spec = JobSpec {
            kind: JobKind::Scan,
            subject: JobSubject::Source(id.clone()),
            lane: Lane::Disk(id.clone()),
            priority: Priority::Normal,
            visible: true,
            can_pause: true,
            can_cancel: true,
        };
        let on_update = {
            let (this, weak, new) = (this.clone(), weak.clone(), new.clone());
            move |update| {
                if let (Some(sync), Some(source)) = (this.upgrade(), weak.upgrade()) {
                    sync.apply(&source, update, &new);
                }
            }
        };
        let on_done = {
            let (this, weak, db) = (this.clone(), weak.clone(), self.ctx.db.clone());
            move |end| {
                // Through the database lane, after the answers to the scan's updates.
                db.read(
                    |_| Ok(()),
                    move |_| {
                        if let (Some(sync), Some(source)) = (this.upgrade(), weak.upgrade()) {
                            sync.finish(&source, end, new.get(), scanned);
                        }
                    },
                );
            }
        };
        let (send, receive) = mpsc::channel();
        let job = self
            .ctx
            .jobs
            .start(spec, Waiting(receive), on_update, on_done);
        source.set_state(SourceState::Scanning {
            done: 0,
            total: None,
        });
        let watched = Rc::downgrade(&job);
        job.changed().attach({
            let weak = weak.clone();
            move |change| {
                if let (JobChange::Progress, Some(job), Some(source)) =
                    (change, watched.upgrade(), weak.upgrade())
                {
                    let progress = job.progress();
                    source.set_state(SourceState::Scanning {
                        done: progress.done as u32,
                        total: progress.total.map(|total| total as u32),
                    });
                }
            }
        });
        self.scans.borrow_mut().insert(id.clone(), job);
        self.ctx.db.read(
            move |db| db.fingerprints(&id),
            move |known| {
                // Without the source the scan is not sent: its job ends.
                let (Some(sync), Some(source)) = (this.upgrade(), weak.upgrade()) else {
                    return;
                };
                if !sync.is_connected(&source) {
                    return;
                }
                let scanner = sync.scanner.borrow().clone();
                let scan = scanner(ScanOrder {
                    source: source.id().clone(),
                    root: root.to_path_buf(),
                    folders,
                    writable: source.writable(),
                    known: known.unwrap_or_default(),
                });
                // A job cancelled meanwhile no longer waits for it.
                let _ = send.send(scan);
            },
        );
    }

    /// Whether the last scan of the source was stopped before its end.
    pub(crate) fn was_stopped(&self, source: &SourceId) -> bool {
        self.stopped.borrow().contains(source)
    }

    /// Cancels the scan of the source.
    pub(crate) fn stop(&self, source: &Source) {
        if let Some(job) = self.scans.borrow().get(source.id()) {
            job.cancel();
        }
    }

    /// Whether Pegasus files of the source are being written or wait to be.
    pub(crate) fn is_writing(&self, source: &SourceId) -> bool {
        self.writes
            .borrow()
            .get(source)
            .is_some_and(|count| *count > 0)
    }

    /// Whether the source is in the library's list: answers for a source that was removed since
    /// (or replaced by a new object for the same stick) are not applied.
    pub(crate) fn is_connected(&self, source: &Rc<Source>) -> bool {
        self.ctx.library.sources().position(source).is_some()
    }

    fn apply(&self, source: &Rc<Source>, update: ScanUpdate, new: &Rc<Cell<u32>>) {
        let id = source.id().clone();
        let (this, weak) = (self.this.clone(), Rc::downgrade(source));
        match update {
            ScanUpdate::Found(games) => {
                let root = source.root();
                let new = new.clone();
                self.ctx.db.read(
                    move |db| {
                        let mut files = HashMap::new();
                        games
                            .into_iter()
                            .map(|game| {
                                let paths: Vec<RelPath> = game
                                    .media
                                    .files()
                                    .iter()
                                    .map(|file| file.path.clone())
                                    .collect();
                                let key = GameKey::Title {
                                    key: TitleKey::of(&game.name.title),
                                    year: game.name.year,
                                    kind: game.kind,
                                };
                                let variants = db.variants_using(&id, &paths)?;
                                let stored = db.game_by_key(&key)?;
                                // Only a copy new to the database needs what its Pegasus file says.
                                let restored = match &root {
                                    Some(root) if variants.is_empty() => {
                                        Restored::read(&mut files, root, &game)
                                    }
                                    _ => None,
                                };
                                let known = Known {
                                    variants,
                                    key,
                                    stored,
                                    restored,
                                };
                                Ok((game, known))
                            })
                            .collect::<Result<Vec<_>, _>>()
                    },
                    move |found| {
                        let (Some(sync), Some(source)) = (this.upgrade(), weak.upgrade()) else {
                            return;
                        };
                        match found {
                            Ok(found) if sync.is_connected(&source) => {
                                sync.add(&source, found, &new)
                            }
                            Ok(_) => {}
                            Err(error) => log::warn!("found games are not stored: {error}"),
                        }
                    },
                );
            }
            ScanUpdate::Gone(paths) => self.ctx.db.read(
                move |db| Ok((db.variants_using(&id, &paths)?, id, paths)),
                move |gone| {
                    let Some(sync) = this.upgrade() else {
                        return;
                    };
                    let (variants, id, paths) = match gone {
                        Ok(gone) => gone,
                        Err(error) => {
                            log::warn!("vanished files are kept: {error}");
                            return;
                        }
                    };
                    // The Pegasus blocks of the copies on a writable source lose the files.
                    let root = weak
                        .upgrade()
                        .filter(|source| source.writable())
                        .and_then(|source| source.root());
                    let gone: HashSet<&RelPath> = paths.iter().collect();
                    let (mut blocks, mut owners) = (Vec::new(), Vec::new());
                    for variant in &variants {
                        let Some((game, copy)) = sync.ctx.library.variant(*variant) else {
                            continue;
                        };
                        if root.is_some() {
                            let folder = copy.folder();
                            let mut names: Vec<String> = (copy.media().files().iter())
                                .filter(|file| gone.contains(&file.path))
                                .map(|file| Block::name(folder, &file.path))
                                .collect();
                            names.dedup();
                            blocks.push((folder.clone(), names));
                        }
                        owners.push(*game.id());
                        sync.ctx.library.remove_variant(*variant);
                    }
                    if let Some(root) = root.filter(|_| !blocks.is_empty()) {
                        let pegasus = sync.ctx.pegasus.clone();
                        sync.ctx.jobs.start(
                            JobSpec::internal(Lane::Disk(id.clone())),
                            Call(move || Block::remove(&pegasus, &root, blocks)),
                            |()| {},
                            |_| {},
                        );
                    }
                    // A game without copies is gone from the cache too.
                    sync.ctx.db.write(move |db| {
                        db.remove_variants(&variants)?;
                        db.remove_files(&id, &paths)?;
                        db.remove_empty_games(&owners)
                    });
                    sync.flush_later();
                },
            ),
            // After the copies found before them are stored: a file stored as seen is not read again.
            ScanUpdate::Fingerprints(files) => self.ctx.db.read(
                |_| Ok(()),
                move |_| {
                    if let (Some(sync), Some(source)) = (this.upgrade(), weak.upgrade())
                        && sync.is_connected(&source)
                    {
                        sync.ctx
                            .db
                            .write(move |db| db.set_fingerprints(&id, &files));
                    }
                },
            ),
            // Kickstarts in the user's game folders: their folder becomes the ROM folder, which the
            // ROMs service searches, unless the user has one. Sticks' ROMs come from that service.
            ScanUpdate::Roms(roms) => {
                let chosen = &self.ctx.settings.emulation.rom_folder;
                let kickstart = roms
                    .iter()
                    .find(|rom| rom.identity.role == RomRole::Kickstart)
                    .and_then(|rom| rom.path.parent());
                if let (SourceId::Device, Some(folder), None) =
                    (&id, kickstart, chosen.value().get())
                {
                    chosen.set(Some(folder.to_path_buf()));
                }
            }
        }
    }

    /// Adds copies a scan found to the library and stores them. A copy found again keeps its
    /// variant and game; a new copy joins the game with its key in the library, else the stored
    /// one, else a new game named after it, with the user's data of its Pegasus block.
    fn add(&self, source: &Rc<Source>, mut found: Vec<(ScannedGame, Known)>, new: &Cell<u32>) {
        let (library, writable) = (&self.ctx.library, source.writable());
        let now = Timestamp(self.ctx.environment.clock.now());
        // A new game is named after its first copy; the one the library would choose comes first.
        found.sort_by_key(|(game, _)| game.media.format() as u8);
        let (mut rows, mut variants, mut stale) = (Vec::new(), Vec::new(), Vec::new());
        let mut media = Vec::new();
        let mut used = HashSet::new();
        for (game, known) in found {
            // The copies in one archive or ISO share its path: a stored copy is this one only if
            // it has one of its members too.
            let files = game.media.files();
            let mut ids = known
                .variants
                .into_iter()
                .filter(|id| {
                    library.variant(*id).is_none_or(|(_, variant)| {
                        variant.media().files().iter().any(|stored| {
                            files
                                .iter()
                                .any(|file| file.path == stored.path && file.inner == stored.inner)
                        })
                    })
                })
                .filter(|id| used.insert(*id));
            let again = ids.next();
            stale.extend(ids);
            let old = again.and_then(|id| library.variant(id));
            let id = again.unwrap_or_else(|| {
                new.set(new.get() + 1);
                self.ctx.ids.variant()
            });
            if writable && !game.written.is_empty() {
                self.written.borrow_mut().insert(id, game.written.clone());
            }
            let row = match (&old, library.game_by_key(&known.key), known.stored) {
                (Some((owner, _)), _, _) => owner.row(),
                (None, Some(owner), _) => owner.row(),
                (None, None, Some(mut row)) => {
                    if let Some(restored) = &known.restored {
                        restored.apply(&mut row);
                    }
                    rows.push(row.clone());
                    row
                }
                (None, None, None) => {
                    let row = self.new_row(&game, known.key, known.restored.as_ref(), now);
                    rows.push(row.clone());
                    row
                }
            };
            let mut embedded_ids = game.embedded_ids;
            if let Some(restored) = &known.restored {
                embedded_ids.extend(restored.ids.iter().cloned());
            }
            // The user's settings of a copy found again stay; a new copy gets those of its Pegasus block.
            let settings = match (&old, &known.restored) {
                (Some((_, variant)), _) => variant.settings().layers(),
                (None, Some(restored)) => {
                    restored.settings(&Block::names(&game.folder, &game.media))
                }
                (None, None) => Vec::new(),
            };
            media.push((
                id,
                FoundMedia {
                    images: game.images,
                    texts: game.texts,
                },
            ));
            let variant = VariantRow {
                id,
                source: source.id().clone(),
                folder: game.folder,
                languages: game.name.languages.clone().into(),
                media: game.media,
                name: game.name,
                licence: None,
                hashes_known: false,
                embedded_ids,
                settings,
            };
            let (owner, copy) = library.add(variant.clone(), row);
            variants.push((*owner.id(), variant));
            if known.restored.is_some_and(|restored| restored.chosen)
                && owner.row().chosen.is_none()
            {
                owner.choose(&copy);
            }
            if writable {
                self.found.borrow_mut().push(owner);
            }
        }
        for id in &stale {
            library.remove_variant(*id);
        }
        self.ctx.db.write(move |db| {
            db.set_games(&rows)?;
            db.set_variants(&variants)?;
            db.set_found_media(&media)?;
            db.remove_variants(&stale)
        });
        self.flush_later();
    }

    /// A game named after a copy's file name, with the user's data of its Pegasus block.
    fn new_row(
        &self,
        game: &ScannedGame,
        key: GameKey,
        restored: Option<&Restored>,
        now: Timestamp,
    ) -> GameRow {
        let title = restored
            .map(|restored| restored.title.as_str())
            .filter(|title| !title.is_empty())
            .unwrap_or(&game.name.title);
        let mut row = GameRow {
            year: game.name.year,
            publisher: game.name.publisher.as_deref().map(Arc::from),
            languages: game.name.languages.clone().into(),
            ..GameRow::new(self.ctx.ids.game(), key, title, game.kind, now)
        };
        if let Some(restored) = restored {
            restored.apply(&mut row);
        }
        row
    }

    /// Ends a scan: the source is ready, or failed. A cancelled scan leaves the state to the scan
    /// that replaced it.
    fn finish(&self, source: &Rc<Source>, end: JobEnd<ScanEnd>, new: u32, scanned: impl FnOnce()) {
        let id = source.id();
        // The job that ended, unless another scan of the source runs already.
        let (ended, running) = {
            let mut scans = self.scans.borrow_mut();
            let ended = match scans.get(id).is_some_and(|job| job.state().is_ended()) {
                true => scans.remove(id),
                false => None,
            };
            (ended, scans.contains_key(id))
        };
        if !self.is_connected(source) {
            return;
        }
        match end {
            JobEnd::Done(Ok(())) => {
                self.count();
                self.stopped.borrow_mut().remove(id);
                if let Some(job) = &ended {
                    let games = source.game_count();
                    job.set_counts(Some(JobCounts { games, new }));
                }
                source.set_state(SourceState::Ready);
                // This device is scanned at every start; it reports only what is new.
                if *source.kind() == SourceKind::Stick || new > 0 {
                    let kind = NoticeKind::ScanFinished {
                        name: source.name(),
                        games: source.game_count(),
                        new,
                    };
                    self.ctx.notices.emit(Notice {
                        kind,
                        technical: None,
                        actions: Vec::new(),
                    });
                }
                scanned();
            }
            JobEnd::Done(Err(failure)) => source.set_state(SourceState::Failed(failure)),
            JobEnd::Panicked(message) => source.set_state(SourceState::Failed(
                SourceFailure::Unreadable(message.into()),
            )),
            JobEnd::Cancelled if !running => {
                self.stopped.borrow_mut().insert(id.clone());
                source.set_state(SourceState::Ready);
            }
            JobEnd::Cancelled => {}
        }
    }

    /// Stores the user's data of the game when it changes.
    fn watch(&self, game: &Rc<Game>) {
        let (this, weak) = (self.this.clone(), Rc::downgrade(game));
        game.changed().attach(move |change| {
            let (Some(sync), Some(game)) = (this.upgrade(), weak.upgrade()) else {
                return;
            };
            // The chosen copy follows the copies too; only the user's choice is stored.
            let stored = match change {
                GameChange::Favourite | GameChange::PlayCount | GameChange::LastPlayed => true,
                GameChange::Chosen => game.row().chosen.is_some(),
                _ => false,
            };
            if stored {
                sync.changed.borrow_mut().push(game);
                sync.flush_later();
            }
        });
        for variant in game.variants().snapshot() {
            self.watch_settings(game, &variant);
        }
        let (this, weak) = (self.this.clone(), Rc::downgrade(game));
        game.variants().changed().attach(move |change| {
            if let (ListChange::Inserted { item, .. }, Some(sync), Some(game)) =
                (change, this.upgrade(), weak.upgrade())
            {
                sync.watch_settings(&game, item);
            }
        });
    }

    /// Stores the user's settings of a copy when they change: in the database, and in the game's Pegasus
    /// block, so that they come back with the copy on another device.
    fn watch_settings(&self, game: &Rc<Game>, variant: &Rc<Variant>) {
        let (this, game, weak) = (
            self.this.clone(),
            Rc::downgrade(game),
            Rc::downgrade(variant),
        );
        variant.settings().changed().attach(move |change| {
            if let (EmulatorSettingsChange::User, Some(sync), Some(game), Some(variant)) =
                (change, this.upgrade(), game.upgrade(), weak.upgrade())
            {
                sync.settings.borrow_mut().push(variant);
                sync.changed.borrow_mut().push(game);
                sync.flush_later();
            }
        });
    }

    fn flush_later(&self) {
        let this = self.this.clone();
        self.ctx.turn.defer(TurnKey::new(self, 0), move || {
            if let Some(sync) = this.upgrade() {
                sync.flush();
            }
        });
    }

    /// Stores the rows of games whose user data changed, writes the Pegasus blocks of those and of
    /// games with new copies, and counts the games of each source.
    fn flush(&self) {
        let changed = self.changed.take();
        if !changed.is_empty() {
            let mut rows: Vec<GameRow> = changed.iter().map(|game| game.row()).collect();
            rows.sort_by_key(|row| row.id);
            rows.dedup_by_key(|row| row.id);
            self.ctx.db.write(move |db| db.set_games(&rows));
        }
        let mut settings: Vec<_> = (self.settings.take().iter())
            .map(|variant| (*variant.id(), variant.settings().layers()))
            .collect();
        if !settings.is_empty() {
            settings.sort_by_key(|(id, _)| *id);
            settings.dedup_by_key(|(id, _)| *id);
            self.ctx
                .db
                .write(move |db| db.set_variant_settings(&settings));
        }
        let mut games = self.found.take();
        games.extend(changed);
        games.sort_by_key(|game| *game.id());
        games.dedup();

        // One block per game and folder of its copies on writable local sources.
        let sources = self.ctx.library.sources().snapshot();
        let mut blocks: HashMap<SourceId, (Arc<Path>, Vec<Block>)> = HashMap::new();
        for game in games {
            let row = game.row();
            for variant in game.variants().snapshot() {
                let place = sources.iter().find_map(|source| {
                    let local = source.id() == variant.source() && source.writable();
                    source.root().filter(|_| local)
                });
                let Some(root) = place else {
                    continue;
                };
                let names = Block::names(variant.folder(), variant.media());
                let chosen = names
                    .first()
                    .filter(|_| row.chosen == Some(*variant.id()))
                    .cloned();
                let overrides = variant.settings().overrides();
                let settings = names
                    .first()
                    .filter(|_| !overrides.is_empty())
                    .map(|name| (name.clone(), overrides));
                let written: Vec<String> = (self.written.borrow_mut().remove(variant.id()))
                    .into_iter()
                    .flatten()
                    .map(|path| Block::name(variant.folder(), &path))
                    .collect();
                let list = &mut blocks
                    .entry(variant.source().clone())
                    .or_insert_with(|| (root, Vec::new()))
                    .1;
                match list
                    .iter_mut()
                    .find(|block| block.game == row.id && block.folder == *variant.folder())
                {
                    Some(block) => {
                        block.files.extend(names);
                        block.written.extend(written);
                        block.data.chosen = chosen.or(block.data.chosen.take());
                        block.data.settings.extend(settings);
                    }
                    None => list.push(Block {
                        game: row.id,
                        folder: variant.folder().clone(),
                        title: row.title.clone(),
                        files: names,
                        written,
                        data: UserData {
                            favourite: row.favourite,
                            play_count: row.play_count,
                            last_played: row.last_played,
                            added: Some(row.added),
                            chosen,
                            settings: settings.into_iter().collect(),
                        },
                    }),
                }
            }
        }
        for (source, (root, blocks)) in blocks {
            *self.writes.borrow_mut().entry(source.clone()).or_default() += 1;
            let (this, pegasus) = (self.this.clone(), self.ctx.pegasus.clone());
            let done = source.clone();
            self.ctx.jobs.start(
                JobSpec::internal(Lane::Disk(source)),
                Call(move || Block::write(&pegasus, &root, blocks)),
                |()| {},
                move |_| {
                    if let Some(sync) = this.upgrade()
                        && let Some(count) = sync.writes.borrow_mut().get_mut(&done)
                    {
                        *count -= 1;
                    }
                },
            );
        }
        self.count();
    }

    /// Sets the number of games of each source.
    fn count(&self) {
        let mut counts: HashMap<SourceId, u32> = HashMap::new();
        for game in self.ctx.library.games().snapshot() {
            let variants = game.variants().snapshot();
            for (at, variant) in variants.iter().enumerate() {
                // Each source once per game.
                if variants[..at]
                    .iter()
                    .all(|other| other.source() != variant.source())
                {
                    *counts.entry(variant.source().clone()).or_default() += 1;
                }
            }
        }
        for source in self.ctx.library.sources().snapshot() {
            source.set_game_count(counts.get(source.id()).copied().unwrap_or(0));
        }
    }
}

impl Context {
    /// Adds the games the database knows on the source to the library, in batches, while the
    /// source is in the library's list; then `then`. Used for local and online sources.
    pub(crate) fn load_games(
        &self,
        source: &Rc<Source>,
        after: Option<GameId>,
        then: Box<dyn FnOnce()>,
    ) {
        // A batch is one message of the main loop: 200 games take about 3 ms on a desktop.
        const BATCH: usize = 200;
        let id = source.id().clone();
        let (ctx, weak) = (self.clone(), Rc::downgrade(source));
        self.db.read(
            move |db| db.games_on(&id, after, BATCH),
            move |batch| {
                let Some(source) = weak.upgrade() else {
                    return then();
                };
                let batch = batch.unwrap_or_else(|error| {
                    log::warn!(
                        "the known games of {:?} cannot be read: {error}",
                        source.id()
                    );
                    Vec::new()
                });
                // Removed or switched off meanwhile.
                let library = &ctx.library;
                if library.sources().position(&source).is_none() {
                    return then();
                }
                let (full, last) = (batch.len() == BATCH, batch.last().map(|(game, _)| game.id));
                let mut moved = Vec::new();
                for (game, variants) in batch {
                    for variant in variants {
                        // The key decides the game; a copy stored under another game of that key
                        // is stored again under the library's.
                        if let Some(owner) = library.game_by_key(&game.key)
                            && *owner.id() != game.id
                        {
                            moved.push((*owner.id(), variant.clone()));
                        }
                        library.add(variant, game.clone());
                    }
                }
                if !moved.is_empty() {
                    ctx.db.write(move |db| db.set_variants(&moved));
                }
                match last {
                    Some(last) if full => ctx.load_games(&source, Some(last), then),
                    _ => then(),
                }
            },
        );
    }
}

/// What the database and the Pegasus file know of a copy a scan found.
struct Known {
    /// Stored variants that use its files; the first is the copy found again.
    variants: Vec<VariantId>,
    key: GameKey,
    /// The stored game with that key.
    stored: Option<GameRow>,
    restored: Option<Restored>,
}

/// What the Pegasus block of a copy's game says.
struct Restored {
    title: String,
    data: UserData,
    /// The block names the copy as the one the user chose.
    chosen: bool,
    /// The game's ids at other sites (`x-arl-id-<site>`), for the matcher's first step.
    ids: Vec<KnownId>,
}

impl Restored {
    /// Reads the block that lists one of the game's files from the Pegasus file of its folder;
    /// `files` keeps the files read before.
    fn read(
        files: &mut HashMap<RelPath, PegasusFile>,
        root: &Path,
        game: &ScannedGame,
    ) -> Option<Restored> {
        let file = files.entry(game.folder.clone()).or_insert_with(|| {
            let path = root.join(game.folder.as_str()).join(PegasusFile::NAME);
            PegasusFile::read(&path).unwrap_or_else(|error| {
                log::warn!("{} cannot be read: {error}", path.display());
                PegasusFile::new()
            })
        });
        let names = Block::names(&game.folder, &game.media);
        let group = file.games().nth(Block::find(file, &names)?)?;
        let data = group.user_data();
        let chosen = data.chosen.as_deref().is_some_and(|chosen| {
            names
                .iter()
                .any(|name| RelPath::new(name) == RelPath::new(chosen))
        });
        Some(Restored {
            title: group.name().to_owned(),
            data,
            chosen,
            ids: group.known_ids(),
        })
    }

    /// The user's settings of the copy with these files, as its layers.
    fn settings(&self, names: &[String]) -> Vec<(SettingOrigin, Vec<(SettingKey, SettingValue)>)> {
        let Some(first) = names.first().map(|name| RelPath::new(name)) else {
            return Vec::new();
        };
        (self.data.settings.iter())
            .find(|(copy, _)| RelPath::new(copy) == first)
            .map(|(_, values)| vec![(SettingOrigin::User, values.clone())])
            .unwrap_or_default()
    }

    /// Adds the user's data to a game's row: every copy's block holds the game's data, so the
    /// larger count and the later time count.
    fn apply(&self, row: &mut GameRow) {
        let data = &self.data;
        row.favourite |= data.favourite;
        row.play_count = row.play_count.max(data.play_count);
        row.last_played = row.last_played.max(data.last_played);
        row.added = data.added.map_or(row.added, |added| row.added.min(added));
    }
}

/// What ARL writes into the Pegasus file of a folder for one game: the game's files there and the
/// user's data.
pub(crate) struct Block {
    game: GameId,
    folder: RelPath,
    /// For a new block.
    title: Arc<str>,
    /// Relative to the folder.
    files: Vec<String>,
    /// What the scan wrote for the game, relative to the folder.
    written: Vec<String>,
    data: UserData,
}

impl Block {
    /// The files of a copy relative to its folder, as a Pegasus file in that folder names them.
    pub(crate) fn names(folder: &RelPath, media: &Media) -> Vec<String> {
        (media.files().iter())
            .map(|file| Block::name(folder, &file.path))
            .collect()
    }

    /// A path below the source's root as the Pegasus file in `folder` names it.
    pub(crate) fn name(folder: &RelPath, path: &RelPath) -> String {
        let (folder, path) = (folder.as_str(), path.as_str());
        let below = path.strip_prefix(folder).and_then(|rest| match folder {
            "" => Some(rest),
            _ => rest.strip_prefix('/'),
        });
        below.unwrap_or(path).to_owned()
    }

    /// The place among the game blocks of the block that lists one of the files.
    pub(crate) fn find(file: &PegasusFile, names: &[String]) -> Option<usize> {
        let names: Vec<RelPath> = names.iter().map(|name| RelPath::new(name)).collect();
        file.games().position(|group| {
            group
                .list("files")
                .iter()
                .any(|listed| names.contains(&RelPath::new(listed)))
        })
    }

    /// Writes the blocks into the Pegasus files of their folders below `root`: the game block
    /// that lists one of the files, else a new one, gets the files and the user's data. A file is
    /// written only when it changed; failures are logged.
    fn write(pegasus: &PegasusFiles, root: &Path, mut blocks: Vec<Block>) {
        blocks.sort_by(|a, b| a.folder.folded().cmp(b.folder.folded()));
        for folder in blocks.chunk_by(|a, b| a.folder == b.folder) {
            let place = root.join(folder[0].folder.as_str());
            // The game's folder is gone with its stick: no folders are made below a mount point.
            if !place.is_dir() {
                continue;
            }
            let path = place.join(PegasusFile::NAME);
            let updated = pegasus.update(&path, |file| {
                for block in folder {
                    let group = match Block::find(file, &block.files) {
                        Some(at) => file.games_mut().nth(at).expect("the block found"),
                        None => file.add_game(&block.title),
                    };
                    let mut files: Vec<String> =
                        group.list("files").into_iter().map(str::to_owned).collect();
                    for name in &block.files {
                        if !files
                            .iter()
                            .any(|listed| RelPath::new(listed) == RelPath::new(name))
                        {
                            files.push(name.clone());
                        }
                    }
                    // Pegasus' spelling for one file; an existing entry keeps its own.
                    group.set_list(if files.len() == 1 { "file" } else { "files" }, &files);
                    group.add_written(&block.written);
                    group.set_user_data(&block.data);
                }
            });
            if let Err(error) = updated {
                log::warn!("{} cannot be updated: {error}", path.display());
            }
        }
    }

    /// Deletes a file and the folders it leaves empty below `top`; failures are logged.
    pub(crate) fn delete(file: &Path, top: &Path) {
        if let Err(error) = fs::remove_file(file) {
            return log::warn!("{} cannot be deleted: {error}", file.display());
        }
        let mut parent = file.parent();
        while let Some(folder) = parent.filter(|folder| *folder != top && folder.starts_with(top)) {
            if fs::remove_dir(folder).is_err() {
                break;
            }
            parent = folder.parent();
        }
    }

    /// Takes files that are gone (relative to their folder below `root`) out of the game blocks of
    /// the Pegasus files there. A block left without files goes, and with it the files ARL wrote
    /// for its game and the folders below the game's folder that they leave empty; a Pegasus file
    /// left as ARL starts one goes too. Nothing else is deleted; failures are logged.
    pub(crate) fn remove(pegasus: &PegasusFiles, root: &Path, gone: Vec<(RelPath, Vec<String>)>) {
        for (folder, names) in gone {
            let place = root.join(folder.as_str());
            let path = place.join(PegasusFile::NAME);
            if !path.is_file() {
                continue;
            }
            let gone: Vec<RelPath> = names.iter().map(|name| RelPath::new(name)).collect();
            let updated = pegasus.update(&path, |file| {
                // The files each block that lists a gone one keeps.
                let kept: Vec<(usize, Vec<String>)> = (file.games().enumerate())
                    .filter_map(|(at, group)| {
                        let listed = group.list("files");
                        let files: Vec<String> = (listed.iter())
                            .filter(|name| !gone.contains(&RelPath::new(name)))
                            .map(|name| name.to_string())
                            .collect();
                        (files.len() < listed.len()).then_some((at, files))
                    })
                    .collect();
                let mut written = Vec::new();
                // The last first: the places of the others stay.
                for (at, files) in kept.into_iter().rev() {
                    if files.is_empty() {
                        let group = file.remove_game(at).expect("the block found");
                        written.extend(group.written().into_iter().map(str::to_owned));
                    } else {
                        let group = file.games_mut().nth(at).expect("the block found");
                        group.set_list("files", &files);
                    }
                }
                written
            });
            let written = match updated {
                Ok(written) => written,
                Err(error) => {
                    log::warn!("{} cannot be updated: {error}", path.display());
                    continue;
                }
            };
            // Only plain paths below the game's folder: the file may have been edited by hand.
            let Ok(inside) = place.canonicalize() else {
                continue;
            };
            for name in written {
                let relative = Path::new(&name);
                let target = place.join(relative);
                let plain = relative
                    .components()
                    .all(|part| matches!(part, Component::Normal(_)));
                let below = target
                    .parent()
                    .and_then(|parent| parent.canonicalize().ok())
                    .is_some_and(|parent| parent.starts_with(&inside));
                if plain && below && target.is_file() {
                    Block::delete(&target, &place);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use arl_model::{
        Cover, DiskImage, FileRef, FloppySet, Format, Hashes, Kind, MatchState, MetadataState,
        ParsedName, StickId, Year,
    };

    use std::time::Instant;

    use arl_platform::FakePlatform;
    use arl_store::CacheDb;
    use arl_store::pegasus::Group;
    use arl_testkit::AdfBuilder;

    use super::*;
    use crate::context::TestHome;
    use crate::{App, DatabasePlace, Environment};

    fn floppies(folder: &str, files: &[&str]) -> Media {
        let disks = files
            .iter()
            .enumerate()
            .map(|(index, name)| arl_model::Disk {
                file: FileRef {
                    source: SourceId::Stick(StickId([1; 16])),
                    path: RelPath::new(&format!("{folder}/{name}")),
                    inner: Vec::new(),
                    size: 901_120,
                    mtime: Timestamp(0),
                },
                image: DiskImage::Adf,
                index: index as u8,
                label: None,
                volume_name: None,
                bootable: index == 0,
                hashes: Hashes::default(),
            })
            .collect();
        Media::Floppies(FloppySet {
            disks,
            save_disks: Vec::new(),
            total: None,
        })
    }

    fn block(game: u32, folder: &str, files: &[&str], favourite: bool) -> Block {
        Block {
            game: GameId(game),
            folder: RelPath::new(folder),
            title: "Delta".into(),
            files: files.iter().map(|file| file.to_string()).collect(),
            written: Vec::new(),
            data: UserData {
                favourite,
                play_count: 3,
                added: Some(Timestamp(1_767_225_600)),
                ..UserData::default()
            },
        }
    }

    #[test]
    fn names_are_relative_to_the_folder() {
        let media = floppies("Games/Delta", &["Delta-1.adf", "Delta-2.adf"]);
        assert_eq!(
            Block::names(&RelPath::new("Games/Delta"), &media),
            ["Delta-1.adf", "Delta-2.adf"]
        );
        assert_eq!(
            Block::names(&RelPath::new(""), &floppies("", &["Delta.adf"])),
            ["Delta.adf"]
        );
        // A folder that only starts like the file's is not its folder.
        assert_eq!(
            Block::names(&RelPath::new("Games/Del"), &media)[0],
            "Games/Delta/Delta-1.adf"
        );
    }

    #[test]
    fn blocks_join_the_game_that_lists_a_file_and_keep_other_entries() {
        let home = TestHome::new("sync-blocks");
        let folder = home.path().join("Games");
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join(PegasusFile::NAME);
        fs::write(
            &path,
            "collection: Amiga\n\ngame: Delta, the Game\nfile: DELTA-1.ADF\ndeveloper: Someone\nx-other: kept\n",
        )
        .unwrap();

        Block::write(
            &PegasusFiles::default(),
            home.path(),
            vec![
                block(1, "Games", &["Delta-1.adf", "Delta-2.adf"], true),
                block(2, "Games", &["Epsilon.adf"], false),
            ],
        );
        let file = PegasusFile::read(&path).unwrap();
        let games: Vec<_> = file.games().collect();
        assert_eq!(games.len(), 2);
        assert_eq!(games[0].name(), "Delta, the Game");
        assert_eq!(games[0].list("files"), ["DELTA-1.ADF", "Delta-2.adf"]);
        assert_eq!(games[0].text("x-other").as_deref(), Some("kept"));
        assert_eq!(games[0].text("developer").as_deref(), Some("Someone"));
        assert!(games[0].user_data().favourite);
        assert_eq!(games[0].user_data().play_count, 3);
        assert_eq!(games[1].list("file"), ["Epsilon.adf"]);

        // Unchanged blocks leave the file as it is.
        let written = fs::metadata(&path).unwrap().modified().unwrap();
        let text = fs::read_to_string(&path).unwrap();
        Block::write(
            &PegasusFiles::default(),
            home.path(),
            vec![block(2, "Games", &["Epsilon.adf"], false)],
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
        assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), written);
    }

    #[test]
    fn no_folder_is_made_for_a_block() {
        let home = TestHome::new("sync-gone");
        Block::write(
            &PegasusFiles::default(),
            home.path(),
            vec![block(1, "Games", &["Delta-1.adf"], true)],
        );
        assert!(!home.path().join("Games").exists());
    }

    #[test]
    fn a_block_restores_title_data_choice_and_settings() {
        let home = TestHome::new("sync-restore");
        fs::create_dir_all(home.path().join("Games")).unwrap();
        Block::write(
            &PegasusFiles::default(),
            home.path(),
            vec![Block {
                data: UserData {
                    favourite: true,
                    play_count: 7,
                    last_played: Some(Timestamp(1_767_000_000)),
                    added: Some(Timestamp(1_700_000_000)),
                    chosen: Some("Delta-1.adf".into()),
                    settings: vec![(
                        "Delta-1.adf".into(),
                        vec![(SettingKey::Jit, SettingValue::Flag(true))],
                    )],
                },
                ..block(1, "Games", &["Delta-1.adf", "Delta-2.adf"], true)
            }],
        );
        let game = ScannedGame {
            media: floppies("Games", &["delta-1.adf", "delta-2.adf"]),
            folder: RelPath::new("Games"),
            name: ParsedName {
                title: "Delta".into(),
                year: Some(Year(1990)),
                ..ParsedName::default()
            },
            kind: Kind::Game,
            texts: Vec::new(),
            images: Vec::new(),
            embedded_ids: Vec::new(),
            written: Vec::new(),
        };
        let restored = Restored::read(&mut HashMap::new(), home.path(), &game).unwrap();
        assert_eq!(restored.title, "Delta");
        assert!(restored.chosen);
        let names = Block::names(&game.folder, &game.media);
        assert_eq!(
            restored.settings(&names),
            [(
                SettingOrigin::User,
                vec![(SettingKey::Jit, SettingValue::Flag(true))]
            )]
        );
        assert!(restored.settings(&names[1..]).is_empty());

        let mut row = GameRow {
            id: GameId(1),
            key: GameKey::Title {
                key: TitleKey::of("Delta"),
                year: None,
                kind: Kind::Game,
            },
            title: "Delta".into(),
            sort_title: "delta".into(),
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
            formats: Arc::from([Format::Floppy]),
            rating: None,
            has_manual: false,
            cover: Cover::default(),
            favourite: false,
            last_played: Some(Timestamp(1_767_100_000)),
            play_count: 9,
            added: Timestamp(1_767_225_600),
            metadata_state: MetadataState::Never,
            match_state: MatchState::Unknown,
            chosen: None,
        };
        restored.apply(&mut row);
        assert!(row.favourite);
        assert_eq!(row.play_count, 9);
        assert_eq!(row.last_played, Some(Timestamp(1_767_100_000)));
        assert_eq!(row.added, Timestamp(1_700_000_000));

        let other = ScannedGame {
            media: floppies("Games", &["Zeta.adf"]),
            ..game
        };
        assert!(Restored::read(&mut HashMap::new(), home.path(), &other).is_none());
    }

    #[test]
    fn a_gone_copy_takes_its_block_and_what_arl_wrote_for_it() {
        let home = TestHome::new("sync-remove");
        let games = home.path().join("Games");
        let mut file = PegasusFile::new();
        let delta = file.add_game("Delta");
        delta.set_list("files", &["Delta-1.adf", "Delta-2.adf"]);
        delta.add_written(&[
            "media/Delta-1/boxFront.png",
            "media/Delta-1/manual.txt",
            "../outside.txt",
            "media/Delta-1",
        ]);
        file.add_game("Sigma").set_list("file", &["Sigma.adf"]);
        let path = games.join(PegasusFile::NAME);
        for name in [
            "media/Delta-1/boxFront.png",
            "media/Delta-1/manual.txt",
            "media/Delta-1/mine.png",
            "notes.txt",
            "../outside.txt",
        ] {
            fs::create_dir_all(games.join(name).parent().unwrap()).unwrap();
            fs::write(games.join(name), name).unwrap();
        }
        file.write(&path).unwrap();
        let gone = |name: &str| vec![(RelPath::new("Games"), vec![name.to_string()])];

        // One disk of two: the block stays, and with it the pictures.
        Block::remove(&PegasusFiles::default(), home.path(), gone("delta-1.adf"));
        let file = PegasusFile::read(&path).unwrap();
        assert_eq!(file.games().next().unwrap().list("files"), ["Delta-2.adf"]);
        assert!(games.join("media/Delta-1/boxFront.png").is_file());

        // The last: ARL's files go, the user's stay, and so do files outside the folder.
        Block::remove(&PegasusFiles::default(), home.path(), gone("Delta-2.adf"));
        let file = PegasusFile::read(&path).unwrap();
        assert_eq!(file.games().map(Group::name).collect::<Vec<_>>(), ["Sigma"]);
        assert!(!games.join("media/Delta-1/boxFront.png").exists());
        assert!(!games.join("media/Delta-1/manual.txt").exists());
        assert!(games.join("media/Delta-1/mine.png").is_file());
        assert!(games.join("notes.txt").is_file());
        assert!(home.path().join("outside.txt").is_file());

        // A file as ARL starts one goes with its last game; one of the user's stays.
        Block::remove(&PegasusFiles::default(), home.path(), gone("Sigma.adf"));
        assert!(!path.exists());
        assert!(games.is_dir(), "the user's folder stays");
        let own = "collection: Mine\n\ngame: Sigma\nfile: Sigma.adf\n";
        fs::write(&path, own).unwrap();
        Block::remove(&PegasusFiles::default(), home.path(), gone("Sigma.adf"));
        assert_eq!(fs::read_to_string(&path).unwrap(), "collection: Mine\n\n");
    }

    #[test]
    fn media_folders_left_empty_go_with_the_game() {
        let home = TestHome::new("sync-media");
        let games = home.path().join("Games");
        let mut file = PegasusFile::new();
        let game = file.add_game("Delta");
        game.set_list("file", &["Delta.lha"]);
        game.add_written(&["media/Delta/boxFront.png", "media/Delta/Delta/ReadMe"]);
        for name in ["media/Delta/boxFront.png", "media/Delta/Delta/ReadMe"] {
            fs::create_dir_all(games.join(name).parent().unwrap()).unwrap();
            fs::write(games.join(name), name).unwrap();
        }
        file.write(&games.join(PegasusFile::NAME)).unwrap();
        Block::remove(
            &PegasusFiles::default(),
            home.path(),
            vec![(RelPath::new("Games"), vec!["Delta.lha".to_string()])],
        );
        assert!(games.is_dir());
        assert_eq!(
            fs::read_dir(&games).unwrap().count(),
            0,
            "nothing of ARL's is left"
        );
    }

    /// Plays the app's turns until `done` holds.
    fn pump_until(app: &App, done: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !done() {
            assert!(Instant::now() < deadline, "timed out");
            app.wait(Some(Duration::from_millis(10)));
            app.pump(Duration::from_secs(1));
        }
    }

    /// The files below a folder with their sizes and times.
    fn listing(folder: &Path) -> Vec<(PathBuf, u64, std::time::SystemTime)> {
        let mut files = Vec::new();
        let mut folders = vec![folder.to_path_buf()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(&folder).unwrap().flatten() {
                let metadata = entry.metadata().unwrap();
                if metadata.is_dir() {
                    folders.push(entry.path());
                }
                files.push((entry.path(), metadata.len(), metadata.modified().unwrap()));
            }
        }
        files.sort();
        files
    }

    #[test]
    fn only_the_chosen_folder_is_written_and_a_deleted_game_leaves_nothing_of_arl() {
        let home = TestHome::new("sync-chosen");
        let (games, other) = (home.path().join("Games"), home.path().join("Other"));
        let stick = home.path().join("PHOTOS");
        for (file, seed) in [
            (games.join("Delta.adf"), 1),
            (games.join("Sigma.adf"), 2),
            (other.join("Other.adf"), 3),
            (stick.join("Games/Photo.adf"), 4),
        ] {
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, AdfBuilder::new().seed(seed).build()).unwrap();
        }
        fs::write(games.join("notes.txt"), "mine").unwrap();
        // What an earlier run wrote: Delta's block and a picture it fetched.
        let pegasus = games.join(PegasusFile::NAME);
        let mut file = PegasusFile::new();
        let delta = file.add_game("Delta");
        delta.set_list("file", &["Delta.adf"]);
        delta.add_written(&["media/Delta/boxFront.png"]);
        file.write(&pegasus).unwrap();
        fs::create_dir_all(games.join("media/Delta")).unwrap();
        fs::write(games.join("media/Delta/boxFront.png"), "fetched").unwrap();
        fs::write(games.join("media/Delta/mine.png"), "mine").unwrap();
        let untouched = [listing(&other), listing(&stick)];

        let platform = Arc::new(FakePlatform::new(home.path()));
        platform.set_volumes(vec![FakePlatform::stick(&stick, "PHOTOS")]);
        let database = home.path().join("library.sqlite");
        let app = App::new(Environment {
            platform,
            database: DatabasePlace::File(database.clone()),
            ..Environment::for_tests(home.path())
        });
        app.settings()
            .library
            .device_folders
            .set(Arc::from([games.clone()]));
        let titles = || {
            let mut titles: Vec<String> = (app.library().games().snapshot().iter())
                .map(|game| game.title().to_string())
                .collect();
            titles.sort();
            titles
        };
        let text = || fs::read_to_string(&pegasus).unwrap_or_default();
        pump_until(&app, || {
            titles() == ["Delta", "Sigma"] && text().contains("Sigma.adf")
        });
        let device = (app.sources().list().snapshot().into_iter())
            .find(|source| *source.kind() == SourceKind::Device)
            .unwrap();
        pump_until(&app, || device.state() == SourceState::Ready);

        fs::remove_file(games.join("Delta.adf")).unwrap();
        app.sources().rescan(&device);
        pump_until(&app, || titles() == ["Sigma"] && !text().contains("Delta"));
        pump_until(&app, || !games.join("media/Delta/boxFront.png").exists());
        assert!(games.join("media/Delta/mine.png").is_file());
        assert!(games.join("notes.txt").is_file());

        fs::remove_file(games.join("Sigma.adf")).unwrap();
        pump_until(&app, || device.state() == SourceState::Ready);
        app.sources().rescan(&device);
        pump_until(&app, || titles().is_empty() && !pegasus.exists());
        app.shutdown();
        drop(app);

        assert_eq!([listing(&other), listing(&stick)], untouched);
        let db = CacheDb::open(&database).unwrap();
        for title in ["Delta", "Sigma"] {
            let key = GameKey::Title {
                key: TitleKey::of(title),
                year: None,
                kind: Kind::Game,
            };
            assert_eq!(db.game_by_key(&key).unwrap(), None, "{title} is gone");
        }
    }
}
