//! Volumes to sources: this device and the sticks with their identity, start-up loading, eject,
//! rescan and the download target. `sync` keeps library, database and Pegasus files in step.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::Duration;

use arl_model::{
    ScanState, Source, SourceChange, SourceId, SourceKind, SourceState, StickId, Timestamp,
};
use arl_observable::{List, Observable, ObservableVec};
use arl_platform::{PlatformError, VolumeEvent, VolumeInfo, VolumeWatcher};
use arl_store::StoreError;
use arl_store::db::SourceRow;
use arl_store::stick::{Mounted, MountedSticks, StickIdentity, StickVolume};

use crate::sync::{LibrarySync, Scan, ScanOrder};
use crate::{
    ChosenStick, Context, DatabasePlace, JobKind, JobState, JobSubject, Notice, NoticeAction,
    NoticeKind,
};

/// This device, the sticks and the online sources; turns volumes into sources and scans them.
pub struct Sources {
    ctx: Context,
    sync: Rc<LibrarySync>,
    /// The stored row of each connected local source.
    rows: RefCell<HashMap<SourceId, SourceRow>>,
    watcher: RefCell<Option<VolumeWatcher>>,
    /// What start-up still waits for.
    starting: RefCell<Option<Starting>>,
    /// The stick that holds the database (`DatabasePlace::FirstWritableStick`).
    database: RefCell<Option<SourceId>>,
    /// Sticks put in that are not scanned until the user chooses them; not in the library.
    offered: Rc<ObservableVec<Rc<Source>>>,
    /// The serial of each offered stick, for its row once chosen.
    waiting: RefCell<Vec<(Rc<Source>, Option<String>)>>,
    /// What the library remembers of the sticks in use that are not plugged in: when each was last
    /// scanned and its games. From the database at the start, then from each stick that goes.
    away: RefCell<HashMap<SourceId, (Option<Timestamp>, u32)>>,
    this: Weak<Sources>,
}

/// Start-up waits for the known games of this device and of the volumes mounted at the start.
struct Starting {
    device: bool,
    mounts: Vec<PathBuf>,
    then: Box<dyn FnOnce()>,
}

/// A change of the volumes; a new volume comes with its stick identity, read on the watcher's thread.
#[expect(clippy::large_enum_variant, reason = "a few per inserted stick")]
enum Arrival {
    Added(VolumeInfo, Result<Mounted, StoreError>),
    Changed(VolumeInfo),
    Removed(PathBuf),
}

impl Sources {
    pub fn new(ctx: &Context) -> Rc<Sources> {
        Rc::new_cyclic(|this| Sources {
            ctx: ctx.clone(),
            sync: LibrarySync::new(ctx),
            rows: RefCell::new(HashMap::new()),
            watcher: RefCell::new(None),
            starting: RefCell::new(None),
            database: RefCell::new(None),
            offered: ObservableVec::new(),
            waiting: RefCell::new(Vec::new()),
            away: RefCell::new(HashMap::new()),
            this: this.clone(),
        })
    }

    /// The same list as `Library::sources()`.
    pub fn list(&self) -> &Rc<ObservableVec<Rc<Source>>> {
        self.ctx.library.sources()
    }

    /// USB sticks put in that a desktop does not use until the user chooses them (`use_stick`):
    /// nothing on them is read or written. They are not in the library.
    pub fn offered(&self) -> &Rc<ObservableVec<Rc<Source>>> {
        &self.offered
    }

    /// The plugged-in USB sticks, in use and offered, by their mount points (`ux.md` 2.16).
    pub fn plugged_in(&self) -> Vec<Rc<Source>> {
        let mut sticks: Vec<Rc<Source>> = (self.list().snapshot().into_iter())
            .filter(|source| *source.kind() == SourceKind::Stick)
            .chain(self.offered.snapshot())
            .collect();
        sticks.sort_by_key(|stick| stick.root());
        sticks
    }

    /// The stick whose root is `mount`, to prepare it: one in use or offered, else any mounted
    /// volume there (a card reader, a stick the system does not report as USB), which the user
    /// named; it is not put among the sources. None when no volume has its root there.
    pub fn stick_for(&self, mount: &Path) -> Option<Rc<Source>> {
        let mount = fs::canonicalize(mount).unwrap_or_else(|_| mount.to_path_buf());
        let same =
            |root: &Path| fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf()) == mount;
        if let Some(stick) = (self.plugged_in().into_iter())
            .find(|stick| stick.root().is_some_and(|root| same(&root)))
        {
            return Some(stick);
        }
        let volumes = self.ctx.environment.platform.volumes();
        let volume = volumes.into_iter().find(|volume| same(&volume.mount))?;
        // Its id as a desktop gives it: derived, nothing is read or written on the volume.
        let mut sticks = MountedSticks::new();
        sticks.set_markers(false);
        let stick = StickVolume {
            mount: volume.mount,
            label: volume.label,
            serial: volume.serial,
            capacity: volume.capacity,
            read_only: volume.read_only,
        };
        let now = Timestamp(self.ctx.environment.clock.now());
        let mounted = sticks.add(stick, now).ok()?;
        Some(Self::stick_source(&mounted.stick, Some(volume.free)))
    }

    /// Scans an offered stick, now and whenever it comes again (`chosen_sticks`).
    pub fn use_stick(&self, source: &Rc<Source>) {
        let mut waiting = self.waiting.borrow_mut();
        let Some(at) = waiting
            .iter()
            .position(|(offered, _)| Rc::ptr_eq(offered, source))
        else {
            return;
        };
        let (source, serial) = waiting.remove(at);
        drop(waiting);
        self.offered.remove(&source);
        self.choose(&source);
        self.connect(source.clone(), serial);
        self.tell(NoticeKind::SourceConnected {
            name: source.name(),
        });
    }

    /// Puts a stick among the chosen ones, under its name now.
    fn choose(&self, source: &Source) {
        let SourceId::Stick(id) = source.id() else {
            return;
        };
        let chosen = &self.ctx.settings.library.chosen_sticks;
        let mut sticks = chosen.value().get().to_vec();
        sticks.retain(|stick| stick.id != *id);
        sticks.push(ChosenStick {
            id: *id,
            name: source.name(),
        });
        chosen.set(sticks.into());
    }

    /// The user takes a stick off the chosen ones: it is not used any more; when it is in, it
    /// leaves the library with its games and is offered again.
    pub fn drop_stick(&self, id: &StickId) {
        let chosen = &self.ctx.settings.library.chosen_sticks;
        let sticks = chosen.value().get();
        chosen.set(
            sticks
                .iter()
                .filter(|stick| stick.id != *id)
                .cloned()
                .collect(),
        );
        let id = SourceId::Stick(*id);
        let sources = self.list().snapshot();
        let Some(source) = sources.iter().find(|source| *source.id() == id) else {
            return;
        };
        let serial = self
            .rows
            .borrow()
            .get(&id)
            .and_then(|row| row.serial.clone());
        let offer = Source::new(id, SourceKind::Stick, source.name(), source.root(), None);
        offer.set_writable(source.writable());
        offer.set_free_space(source.free_space());
        self.disconnect(source);
        self.waiting.borrow_mut().push((offer.clone(), serial));
        self.offered.push(offer);
    }

    /// Refused with the reason while a job works on the source or its files are being written.
    pub fn eject(&self, source: &Rc<Source>) -> Result<(), EjectRefusal> {
        let subject = JobSubject::Source(source.id().clone());
        let result = match source.root().filter(|_| source.can_eject()) {
            None => Err(EjectRefusal::NotEjectable),
            Some(_) if self.sync.is_writing(source.id()) => {
                Err(EjectRefusal::Busy(JobKind::Internal))
            }
            Some(mount) => {
                let jobs = self.ctx.jobs.running().snapshot();
                match jobs.iter().find(|job| *job.subject() == subject) {
                    Some(job) => Err(EjectRefusal::Busy(*job.kind())),
                    None => {
                        self.ctx
                            .environment
                            .platform
                            .eject(&mount)
                            .map_err(|error| match error {
                                PlatformError::NotSupported => EjectRefusal::NotEjectable,
                                error => EjectRefusal::Failed(error.to_string()),
                            })
                    }
                }
            }
        };
        let name = source.name();
        self.tell(match &result {
            Ok(()) => {
                self.disconnect(source);
                NoticeKind::EjectDone { name }
            }
            Err(reason) => NoticeKind::EjectRefused {
                name,
                reason: reason.clone(),
            },
        });
        result
    }

    /// Scans a local source again; online sources are updated by `Online`.
    pub fn rescan(&self, source: &Rc<Source>) {
        let folders = match source.kind() {
            SourceKind::Device => self
                .ctx
                .settings
                .library
                .device_folders
                .value()
                .get()
                .to_vec(),
            SourceKind::Stick => source
                .root()
                .map(|root| root.to_path_buf())
                .into_iter()
                .collect(),
            SourceKind::Online => return,
        };
        let (this, weak) = (self.this.clone(), Rc::downgrade(source));
        self.sync.scan(source, folders, move || {
            let (Some(sources), Some(source)) = (this.upgrade(), weak.upgrade()) else {
                return;
            };
            let now = Timestamp(sources.ctx.environment.clock.now());
            source.set_last_scan(Some(now));
            if let Some(row) = sources.rows.borrow_mut().get_mut(source.id()) {
                row.last_scan = Some(now);
            }
            sources.store(&source);
        });
    }

    /// Whether a local source was scanned: scanning or waiting for its scan, or when the last scan
    /// ended well with the games it has; not finished with the games so far when it failed or
    /// was stopped.
    pub fn scan_state(&self, source: &Source) -> ScanState {
        let subject = JobSubject::Source(source.id().clone());
        let queued = (self.ctx.jobs.running().snapshot().iter()).any(|job| {
            *job.kind() == JobKind::Scan
                && *job.subject() == subject
                && job.state() == JobState::Queued
        });
        let games = source.game_count();
        match (source.state(), source.last_scan()) {
            (SourceState::Scanning { .. }, _) if queued => ScanState::Waiting,
            (SourceState::Scanning { done, total }, _) => ScanState::Scanning { done, total },
            (SourceState::Failed(_), _) => ScanState::NotFinished { games },
            _ if self.sync.was_stopped(source.id()) => ScanState::NotFinished { games },
            (_, Some(at)) => ScanState::Scanned { at, games },
            (_, None) => ScanState::Never,
        }
    }

    /// The scan state of a stick in use that is not plugged in: when it was last scanned and its
    /// games, as the library remembers them.
    pub fn away_scan(&self, stick: &StickId) -> ScanState {
        let (at, games) = (self.away.borrow().get(&SourceId::Stick(*stick)))
            .copied()
            .unwrap_or_default();
        ScanState::NotPluggedIn { at, games }
    }

    /// The scan state of one of the user's game folders: that of the source they make up, with
    /// the games in this folder.
    pub fn folder_scan(&self, folder: &Path) -> ScanState {
        let sources = self.list().snapshot();
        let Some(device) = (sources.iter()).find(|source| *source.kind() == SourceKind::Device)
        else {
            return ScanState::Never;
        };
        let ScanState::Scanned { at, .. } = self.scan_state(device) else {
            return self.scan_state(device);
        };
        // This device's files are relative to the root.
        let folder = folder.strip_prefix("/").unwrap_or(folder);
        let games = (self.ctx.library.games().snapshot().iter())
            .filter(|game| {
                game.variants().snapshot().iter().any(|variant| {
                    *variant.source() == SourceId::Device
                        && (variant.media().files().iter())
                            .any(|file| Path::new(file.path.as_str()).starts_with(folder))
                })
            })
            .count();
        ScanState::Scanned {
            at,
            games: games as u32,
        }
    }

    /// Downloads go to this source from now on.
    pub fn set_download_target(&self, source: &Rc<Source>) {
        if !source.can_hold_downloads() {
            return;
        }
        let library = &self.ctx.settings.library;
        library.download_target.set(Some(source.id().clone()));
        for other in self.list().snapshot() {
            other.set_download_target(Rc::ptr_eq(&other, source));
        }
    }

    /// The chosen source while it can hold downloads, else the only one that can; none: ask.
    pub fn download_target(&self) -> Option<Rc<Source>> {
        let chosen = self.ctx.settings.library.download_target.value().get();
        let holding: Vec<Rc<Source>> = self
            .list()
            .snapshot()
            .into_iter()
            .filter(|source| source.can_hold_downloads())
            .collect();
        let target = holding
            .iter()
            .find(|source| Some(source.id()) == chosen.as_ref());
        match (target, holding.as_slice()) {
            (Some(target), _) => Some(target.clone()),
            (None, [only]) => Some(only.clone()),
            (None, _) => None,
        }
    }

    /// Replaces the scan task, the `Scanner` (task T28) by default; tests give scripted scans.
    pub fn set_scanner(&self, scanner: impl Fn(ScanOrder) -> Scan + 'static) {
        self.sync.set_scanner(scanner);
    }

    /// Start-up, once the database is open: this device, then the sticks as the volume watcher
    /// finds them. `then` runs when the known games of this device and of the volumes mounted now
    /// are in the library; their scans go on.
    pub(crate) fn load(&self, then: impl FnOnce() + 'static) {
        let platform = &self.ctx.environment.platform;
        let mounts = platform.volumes().into_iter().map(|volume| volume.mount);
        *self.starting.borrow_mut() = Some(Starting {
            device: false,
            mounts: mounts.collect(),
            then: Box::new(then),
        });
        // Without writable storage the database is in memory until a writable stick holds it.
        if self.ctx.environment.database == DatabasePlace::FirstWritableStick {
            self.ctx.db.open(None, |opened| {
                if let Err(error) = opened {
                    log::error!("no database in memory: {error}");
                }
            });
        }
        let this = self.this.clone();
        self.sync.start(move || {
            let Some(sources) = this.upgrade() else {
                return;
            };
            let root = Path::new("/").into();
            let device = Source::new(
                SourceId::Device,
                SourceKind::Device,
                "".into(),
                Some(root),
                None,
            );
            let folders = sources.ctx.settings.library.device_folders.value();
            Self::name_folders(&device, &folders.get());
            sources.connect(device, None);
            sources.watch();
            sources.remember_sticks();
            let this = sources.this.clone();
            folders.changed().attach(move |folders: &Arc<[PathBuf]>| {
                if let Some(sources) = this.upgrade()
                    && let Some(device) = sources
                        .list()
                        .snapshot()
                        .into_iter()
                        .find(|source| *source.kind() == SourceKind::Device)
                {
                    Self::name_folders(&device, folders);
                    sources.rescan(&device);
                }
            });
        });
    }

    /// Reads what the database remembers of the chosen sticks, for those that are not plugged in;
    /// a stick that went meanwhile is remembered as it went.
    fn remember_sticks(&self) {
        let sticks = self.ctx.settings.library.chosen_sticks.value().get();
        let ids: Vec<SourceId> = sticks
            .iter()
            .map(|stick| SourceId::Stick(stick.id))
            .collect();
        let this = self.this.clone();
        self.ctx.db.read(
            move |db| {
                (ids.into_iter())
                    .map(|id| {
                        let at = db.source(&id)?.and_then(|row| row.last_scan);
                        let games = db.game_count(&id)?;
                        Ok((id, (at, games)))
                    })
                    .collect::<Result<Vec<_>, StoreError>>()
            },
            move |remembered| {
                let Some(sources) = this.upgrade() else {
                    return;
                };
                match remembered {
                    Ok(remembered) => {
                        let mut away = sources.away.borrow_mut();
                        for (id, stick) in remembered {
                            away.entry(id).or_insert(stick);
                        }
                    }
                    Err(error) => {
                        log::warn!("the rows of the chosen sticks cannot be read: {error}")
                    }
                }
            },
        );
    }

    /// The device source is the user's game folders: named after the only one (empty for several,
    /// which the UI calls "Your folders"), and without folders it takes no downloads.
    fn name_folders(device: &Source, folders: &[PathBuf]) {
        let name = match folders {
            [folder] => folder
                .file_name()
                .unwrap_or(folder.as_os_str())
                .to_string_lossy()
                .into(),
            _ => "".into(),
        };
        device.set_name(name);
        device.set_writable(!folders.is_empty());
    }

    /// Starts the volume watcher; it identifies new sticks on its own thread.
    fn watch(&self) {
        // Quicker in this crate's tests, which insert and remove sticks.
        const INTERVAL: Duration = if cfg!(test) {
            Duration::from_millis(20)
        } else {
            VolumeWatcher::INTERVAL
        };
        let this = self.this.clone();
        let feed = self.ctx.jobs.feed(move |arrival: Arrival| {
            if let Some(sources) = this.upgrade() {
                sources.arrive(arrival);
            }
        });
        let clock = self.ctx.environment.clock.clone();
        let mut sticks = MountedSticks::new();
        let platform = self.ctx.environment.platform.clone();
        // A kiosk marks its sticks; a desktop neither reads nor writes anything on a stick the user
        // did not choose, and takes no fixed drive for a stick.
        let kiosk = platform.capabilities().kiosk;
        sticks.set_markers(kiosk);
        let watcher = VolumeWatcher::start(platform, INTERVAL, move |event| {
            feed.send(match event {
                // Passed by as if it went, which also ends the start-up's wait for it.
                VolumeEvent::Added(volume) if !kiosk && !volume.removable => {
                    Arrival::Removed(volume.mount)
                }
                VolumeEvent::Added(volume) => {
                    let stick = StickVolume {
                        mount: volume.mount.clone(),
                        label: volume.label.clone(),
                        serial: volume.serial.clone(),
                        capacity: volume.capacity,
                        read_only: volume.read_only,
                    };
                    let mounted = sticks.add(stick, Timestamp(clock.now()));
                    Arrival::Added(volume, mounted)
                }
                VolumeEvent::Changed(volume) => Arrival::Changed(volume),
                VolumeEvent::Removed(mount) => {
                    sticks.remove(&mount);
                    Arrival::Removed(mount)
                }
            })
        });
        *self.watcher.borrow_mut() = Some(watcher);
        // Every stick from now on: the offered ones too.
        let this = self.this.clone();
        let all = self.ctx.settings.library.all_sticks.value();
        all.changed().attach(move |all: &bool| {
            let Some(sources) = this.upgrade() else {
                return;
            };
            if *all {
                for source in sources.offered.snapshot() {
                    sources.use_stick(&source);
                }
            }
        });
    }

    fn arrive(&self, arrival: Arrival) {
        match arrival {
            Arrival::Added(volume, Ok(mounted)) => {
                // A copy of this stick mounted before gives the id to it and gets a new one.
                if let Some(copy) = mounted.displaced
                    && let Some(old) = self.stick_at(&copy.volume.mount)
                {
                    let free = old.free_space();
                    self.disconnect(&old);
                    self.add_stick(copy, free);
                }
                let stick = mounted.stick;
                let settings = &self.ctx.settings.library;
                let listed = (settings.chosen_sticks.value().get())
                    .iter()
                    .any(|chosen| chosen.id == stick.id);
                let all = settings.all_sticks.value().get();
                if stick.marker.is_some() || all || listed {
                    let source = self.add_stick(stick, Some(volume.free));
                    // A desktop lists every stick it uses, also those of "all sticks".
                    if !listed && !self.ctx.environment.platform.capabilities().kiosk {
                        self.choose(&source);
                    }
                    self.tell(NoticeKind::SourceConnected {
                        name: source.name(),
                    });
                } else {
                    self.offer(stick, Some(volume.free));
                    self.settle(Some(&volume.mount));
                }
            }
            Arrival::Added(volume, Err(error)) => {
                self.ctx.notices.emit(Notice {
                    kind: NoticeKind::Other {
                        what: "stick".into(),
                    },
                    technical: Some(format!("{}: {error}", volume.mount.display()).into()),
                    actions: Vec::new(),
                });
                self.settle(Some(&volume.mount));
            }
            Arrival::Changed(volume) => {
                if let Some(source) = self.stick_at(&volume.mount) {
                    source.set_free_space(Some(volume.free));
                    source.set_writable(!volume.read_only);
                }
            }
            Arrival::Removed(mount) => {
                let left: Vec<_> = (self.waiting.borrow_mut())
                    .extract_if(.., |(offered, _)| {
                        offered.root().is_some_and(|root| *root == *mount)
                    })
                    .collect();
                for (offered, _) in left {
                    self.offered.remove(&offered);
                }
                if let Some(source) = self.stick_at(&mount) {
                    let (name, writing) = (source.name(), self.sync.is_writing(source.id()));
                    let hidden = self.disconnect(&source);
                    self.tell(match writing {
                        false => NoticeKind::SourceRemoved { name, hidden },
                        true => NoticeKind::SourceRemovedWhileWriting { name },
                    });
                }
                self.settle(Some(&mount));
            }
        }
    }

    /// A connected source for an identified stick.
    fn add_stick(&self, stick: StickIdentity, free: Option<u64>) -> Rc<Source> {
        let source = Self::stick_source(&stick, free);
        self.connect(source.clone(), stick.volume.serial);
        source
    }

    /// Lists a stick the user has not chosen and asks whether to look for games on it.
    fn offer(&self, stick: StickIdentity, free: Option<u64>) {
        let source = Self::stick_source(&stick, free);
        self.waiting
            .borrow_mut()
            .push((source.clone(), stick.volume.serial));
        self.offered.push(source.clone());
        self.ctx.notices.emit(Notice {
            kind: NoticeKind::StickOffered {
                name: source.name(),
            },
            technical: None,
            actions: vec![NoticeAction::UseStick(source)],
        });
    }

    /// The source of a stick, not connected yet.
    fn stick_source(stick: &StickIdentity, free: Option<u64>) -> Rc<Source> {
        let StickIdentity { volume, id, .. } = stick;
        // A volume without a label is named after its mount point.
        let name = match volume.label.as_str() {
            "" => volume
                .mount
                .file_name()
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned()),
            label => label.to_owned(),
        };
        let root = Some(volume.mount.as_path().into());
        let source = Source::new(
            SourceId::Stick(*id),
            SourceKind::Stick,
            name.into(),
            root,
            None,
        );
        source.set_writable(!volume.read_only);
        source.set_free_space(free);
        source
    }

    /// Lists a local source with its stored tick, loads its known games, then scans it.
    fn connect(&self, source: Rc<Source>, serial: Option<String>) {
        let id = source.id().clone();
        let target = self.ctx.settings.library.download_target.value().get();
        source.set_download_target(target.as_ref() == Some(&id));
        let (this, weak) = (self.this.clone(), Rc::downgrade(&source));
        source.changed().attach({
            let (this, weak) = (this.clone(), weak.clone());
            move |change| {
                if let (
                    SourceChange::Ticked | SourceChange::DownloadTarget,
                    Some(sources),
                    Some(source),
                ) = (change, this.upgrade(), weak.upgrade())
                {
                    sources.store(&source);
                }
            }
        });
        self.ctx.library.sources().push(source.clone());
        // The database of a device without writable storage goes on the first writable stick; the
        // calls queued after this one use it.
        if *source.kind() == SourceKind::Stick
            && source.writable()
            && self.ctx.environment.database == DatabasePlace::FirstWritableStick
            && self.database.borrow().is_none()
            && let Some(root) = source.root()
        {
            *self.database.borrow_mut() = Some(id.clone());
            self.ctx
                .db
                .open(Some(root.join(".arl/library.sqlite")), |opened| {
                    if let Err(error) = opened {
                        log::warn!("no database on the stick: {error}");
                    }
                });
            self.sync.start(|| {});
        }
        self.ctx.db.read(
            move |db| db.source(&id),
            move |stored| {
                let (Some(sources), Some(source)) = (this.upgrade(), weak.upgrade()) else {
                    return;
                };
                if !sources.sync.is_connected(&source) {
                    return;
                }
                let stored = stored.unwrap_or_else(|error| {
                    log::warn!("the row of {:?} cannot be read: {error}", source.id());
                    None
                });
                let row = SourceRow {
                    id: source.id().clone(),
                    name: source.name(),
                    serial,
                    last_seen: Timestamp(sources.ctx.environment.clock.now()),
                    ticked: stored.as_ref().is_none_or(|row| row.ticked),
                    download_target: source.download_target(),
                    last_scan: stored.and_then(|row| row.last_scan),
                };
                source.set_ticked(row.ticked);
                source.set_last_scan(row.last_scan);
                sources.rows.borrow_mut().insert(row.id.clone(), row);
                sources.store(&source);
                let (this, weak) = (sources.this.clone(), Rc::downgrade(&source));
                sources.sync.load(&source, move || {
                    let (Some(sources), Some(source)) = (this.upgrade(), weak.upgrade()) else {
                        return;
                    };
                    let root = source.root();
                    sources.settle(match source.kind() {
                        SourceKind::Device => None,
                        SourceKind::Stick | SourceKind::Online => root.as_deref(),
                    });
                    if sources.sync.is_connected(&source) {
                        sources.rescan(&source);
                    }
                });
            },
        );
    }

    /// Removes a local source with its copies; gives the number of games that leave with it.
    fn disconnect(&self, source: &Rc<Source>) -> u32 {
        let id = source.id();
        self.sync.stop(source);
        let games = self.ctx.library.games().snapshot();
        let hidden = games.iter().filter(|game| {
            let variants = game.variants().snapshot();
            !variants.is_empty() && variants.iter().all(|variant| variant.source() == id)
        });
        let hidden = hidden.count() as u32;
        (self.away.borrow_mut()).insert(id.clone(), (source.last_scan(), source.game_count()));
        self.ctx.library.remove_source(id);
        if let Some(row) = self.rows.borrow_mut().get_mut(id) {
            row.last_seen = Timestamp(self.ctx.environment.clock.now());
        }
        self.store(source);
        self.rows.borrow_mut().remove(id);
        // The database on this stick goes with it; until another writable stick comes, it is in memory.
        if self.database.borrow().as_ref() == Some(id) {
            *self.database.borrow_mut() = None;
            self.ctx.db.open(None, |_| {});
        }
        hidden
    }

    /// Writes the row of a local source with its tick and download target.
    fn store(&self, source: &Source) {
        let Some(mut row) = self.rows.borrow().get(source.id()).cloned() else {
            return;
        };
        row.ticked = source.ticked();
        row.download_target = source.download_target();
        self.ctx.db.write(move |db| db.set_source(&row));
    }

    /// Start-up: the known games of this device (`None`) or of a volume mounted at the start are
    /// loaded, or the volume is gone or could not be read.
    fn settle(&self, mount: Option<&Path>) {
        let then = {
            let mut starting = self.starting.borrow_mut();
            let Some(start) = starting.as_mut() else {
                return;
            };
            match mount {
                None => start.device = true,
                Some(mount) => start.mounts.retain(|other| other != mount),
            }
            // A stick pulled out before the watcher saw it is never reported.
            if !start.mounts.is_empty() {
                let volumes = self.ctx.environment.platform.volumes();
                start
                    .mounts
                    .retain(|mount| volumes.iter().any(|volume| volume.mount == *mount));
            }
            if !start.device || !start.mounts.is_empty() {
                return;
            }
            starting.take().map(|start| start.then)
        };
        if let Some(then) = then {
            then();
        }
    }

    fn stick_at(&self, mount: &Path) -> Option<Rc<Source>> {
        self.list().snapshot().into_iter().find(|source| {
            *source.kind() == SourceKind::Stick && source.root().is_some_and(|root| *root == *mount)
        })
    }

    fn tell(&self, kind: NoticeKind) {
        self.ctx.notices.emit(Notice {
            kind,
            technical: None,
            actions: Vec::new(),
        });
    }
}

/// Why a source cannot be ejected now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EjectRefusal {
    Busy(JobKind),
    NotEjectable,
    /// The technical text.
    Failed(String),
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::fs;
    use std::sync::{Arc, Condvar, Mutex};
    use std::time::Instant;

    use arl_model::{
        AmigaModel, Disk, DiskImage, FileRef, FloppySet, Game, Hashes, Kickstart, KickstartVersion,
        Kind, Media, ParsedName, RelPath, RomFound, RomIdentity, RomRole, ScanUpdate, ScannedGame,
        SettingKey, SettingValue, SourceState, VariantId,
    };
    use arl_platform::{AppPaths, Capabilities, FakePlatform, Platform};
    use arl_store::CacheDb;
    use arl_store::pegasus::PegasusFile;
    use arl_store::stick::StickMarker;
    use arl_testkit::StickTree;

    use super::*;
    use crate::context::TestHome;
    use crate::sync::ScanEnd;
    use crate::{App, Environment, JobCounts, Startup, Task, TaskContext};

    const GAMES: [(&str, &str); 2] = [("Games/Alpha.adf", "Alpha"), ("Games/Beta.adf", "Beta")];

    /// Holds scripted scans until it is opened.
    #[derive(Default)]
    struct Gate {
        open: Mutex<bool>,
        changed: Condvar,
    }

    impl Gate {
        fn closed() -> Arc<Gate> {
            Arc::new(Gate::default())
        }

        fn opened() -> Arc<Gate> {
            let gate = Gate::closed();
            gate.open();
            gate
        }

        fn open(&self) {
            *self.open.lock().unwrap() = true;
            self.changed.notify_all();
        }
    }

    /// What a scripted scan of the stick reports.
    #[derive(Clone, Default)]
    struct Script {
        found: Vec<(&'static str, &'static str)>,
        gone: Vec<&'static str>,
        roms: Vec<RomFound>,
    }

    /// A scan that reports its script for the stick at `root` once the gate is open.
    struct Scripted {
        order: ScanOrder,
        root: PathBuf,
        script: Script,
        gate: Arc<Gate>,
    }

    impl Task for Scripted {
        type Update = ScanUpdate;
        type Done = ScanEnd;

        fn run(self: Box<Self>, ctx: &TaskContext<ScanUpdate>) -> ScanEnd {
            let mut open = self.gate.open.lock().unwrap();
            while !*open {
                if ctx.checkpoint().is_err() {
                    return Ok(());
                }
                open = (self.gate.changed)
                    .wait_timeout(open, Duration::from_millis(10))
                    .unwrap()
                    .0;
            }
            drop(open);
            if self.order.root != self.root {
                return Ok(());
            }
            let source = &self.order.source;
            let found = self.script.found.iter();
            let found = found
                .map(|(path, title)| floppy(source, path, title))
                .collect();
            ctx.send(ScanUpdate::Found(found));
            let gone = self.script.gone.iter().map(|path| RelPath::new(path));
            ctx.send(ScanUpdate::Gone(gone.collect()));
            if !self.script.roms.is_empty() {
                ctx.send(ScanUpdate::Roms(self.script.roms.clone()));
            }
            Ok(())
        }
    }

    /// A disk at `path`; "archive|member" is a member of an archive.
    fn floppy(source: &SourceId, path: &str, title: &str) -> ScannedGame {
        let (path, inner) = match path.split_once('|') {
            Some((path, member)) => (path, vec![member.to_string()]),
            None => (path, Vec::new()),
        };
        let path = RelPath::new(path);
        let disk = Disk {
            file: FileRef {
                source: source.clone(),
                path: path.clone(),
                inner,
                size: 901_120,
                mtime: Timestamp(1_700_000_000),
            },
            image: DiskImage::Adf,
            index: 0,
            label: None,
            volume_name: None,
            bootable: true,
            hashes: Hashes::default(),
        };
        ScannedGame {
            media: Media::Floppies(FloppySet {
                disks: vec![disk],
                save_disks: Vec::new(),
                total: None,
            }),
            folder: path.parent(),
            name: ParsedName {
                title: title.into(),
                ..ParsedName::default()
            },
            kind: Kind::Game,
            texts: Vec::new(),
            images: Vec::new(),
            embedded_ids: Vec::new(),
            written: Vec::new(),
        }
    }

    /// A home with a stick folder and a database file; each `App` started over it is one run of
    /// the program.
    struct World {
        home: TestHome,
        stick: PathBuf,
        database: PathBuf,
    }

    impl World {
        fn new(name: &str) -> World {
            let home = TestHome::new(name);
            let stick = home.path().join("stick");
            for (path, _) in GAMES {
                let file = stick.join(path);
                fs::create_dir_all(file.parent().unwrap()).unwrap();
                fs::write(file, [0u8; 64]).unwrap();
            }
            World {
                database: home.path().join("data/library.sqlite"),
                stick,
                home,
            }
        }

        fn volume(&self) -> VolumeInfo {
            FakePlatform::stick(&self.stick, "GAMES")
        }

        /// A run on a desktop with these volumes mounted at its start; scans of the stick report
        /// the script.
        fn desktop(
            &self,
            volumes: Vec<VolumeInfo>,
            script: Script,
        ) -> (Rc<App>, Arc<FakePlatform>) {
            let platform = Arc::new(FakePlatform::new(self.home.path()));
            platform.set_volumes(volumes);
            let app = App::new(Environment {
                platform: platform.clone(),
                database: DatabasePlace::File(self.database.clone()),
                ..Environment::for_tests(self.home.path())
            });
            let root = self.stick.clone();
            app.sources().set_scanner(move |order| {
                Scan::new(Scripted {
                    order,
                    root: root.clone(),
                    script: script.clone(),
                    gate: Gate::opened(),
                })
            });
            (app, platform)
        }

        /// A run on a kiosk with these volumes mounted at its start, whose scans of the stick
        /// report the script once the gate is open.
        fn start(
            &self,
            volumes: Vec<VolumeInfo>,
            script: Script,
            gate: &Arc<Gate>,
        ) -> (Rc<App>, Arc<FakePlatform>) {
            let platform = Arc::new(FakePlatform::new(self.home.path()));
            platform.set_volumes(volumes);
            // A kiosk: every stick is scanned and gets ARL's marker.
            platform.set_capabilities(Capabilities {
                kiosk: true,
                ..platform.capabilities()
            });
            let app = App::new(Environment {
                platform: platform.clone(),
                database: DatabasePlace::File(self.database.clone()),
                ..Environment::for_tests(self.home.path())
            });
            let (root, gate) = (self.stick.clone(), gate.clone());
            app.sources().set_scanner(move |order| {
                Scan::new(Scripted {
                    order,
                    root: root.clone(),
                    script: script.clone(),
                    gate: gate.clone(),
                })
            });
            (app, platform)
        }
    }

    /// Pumps until `done` holds; fails after five seconds.
    fn pump_until(app: &App, done: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !done() {
            assert!(Instant::now() < deadline, "timed out");
            app.wait(Some(Duration::from_millis(10)));
            app.pump(Duration::from_secs(1));
        }
    }

    fn source(app: &App, kind: SourceKind) -> Option<Rc<Source>> {
        let sources = app.sources().list().snapshot();
        sources.into_iter().find(|source| *source.kind() == kind)
    }

    fn is_ready(app: &App, kind: SourceKind) -> bool {
        source(app, kind).is_some_and(|source| source.state() == SourceState::Ready)
    }

    /// Pumps until the stick is scanned and its Pegasus files are written.
    fn pump_until_written(app: &App) {
        pump_until(app, || is_ready(app, SourceKind::Stick));
        let stick = source(app, SourceKind::Stick).unwrap();
        pump_until(app, || !app.sources().sync.is_writing(stick.id()));
    }

    fn titles(app: &App) -> Vec<String> {
        let mut titles: Vec<String> = app
            .library()
            .games()
            .snapshot()
            .iter()
            .map(|game| game.title().to_string())
            .collect();
        titles.sort();
        titles
    }

    fn game(app: &App, title: &str) -> Rc<Game> {
        let games = app.library().games().snapshot();
        games
            .into_iter()
            .find(|game| &*game.title() == title)
            .unwrap()
    }

    fn notices(app: &App) -> (Rc<RefCell<Vec<NoticeKind>>>, arl_observable::Subscription) {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let subscription = app.notices().events().subscribe({
            let seen = seen.clone();
            move |notice: &Notice| seen.borrow_mut().push(notice.kind.clone())
        });
        (seen, subscription)
    }

    fn found() -> Script {
        Script {
            found: GAMES.to_vec(),
            ..Script::default()
        }
    }

    #[test]
    fn known_games_appear_before_the_scan_ends() {
        let world = World::new("sources-known");
        let (app, _) = world.start(vec![world.volume()], found(), &Gate::opened());
        pump_until_written(&app);
        assert_eq!(titles(&app), ["Alpha", "Beta"]);
        let ids = [*game(&app, "Alpha").id(), *game(&app, "Beta").id()];
        app.shutdown();
        drop(app);

        // The next run: the stick comes after the start; its scan waits.
        let gate = Gate::closed();
        let (app, platform) = world.start(Vec::new(), found(), &gate);
        pump_until(&app, || app.startup().get() == Startup::Ready);
        assert!(app.library().games().is_empty());
        let (seen, _subscription) = notices(&app);
        platform.set_volumes(vec![world.volume()]);
        pump_until(&app, || app.library().games().len() == 2);
        let stick = source(&app, SourceKind::Stick).unwrap();
        assert_ne!(stick.state(), SourceState::Ready);
        pump_until(&app, || {
            matches!(stick.state(), SourceState::Scanning { .. })
        });
        assert_eq!(app.library().games().len(), 2);
        assert_eq!(stick.game_count(), 2);
        assert_eq!(&*stick.name(), "GAMES");
        assert!(
            matches!(&seen.borrow()[0], NoticeKind::SourceConnected { name } if &**name == "GAMES")
        );

        gate.open();
        pump_until(&app, || stick.state() == SourceState::Ready);
        assert_eq!(titles(&app), ["Alpha", "Beta"]);
        assert_eq!(
            [*game(&app, "Alpha").id(), *game(&app, "Beta").id()],
            ids,
            "copies found again keep their games"
        );
        assert!(seen.borrow().iter().any(|notice| matches!(
            notice,
            NoticeKind::ScanFinished {
                games: 2,
                new: 0,
                ..
            }
        )));
        app.shutdown();
    }

    #[test]
    fn a_stopped_scan_and_a_stick_that_is_out_keep_what_was_found() {
        let world = World::new("sources-stopped");
        let (app, _) = world.start(vec![world.volume()], found(), &Gate::opened());
        pump_until_written(&app);
        let stick = source(&app, SourceKind::Stick).unwrap();
        let SourceId::Stick(id) = stick.id().clone() else {
            unreachable!("a stick")
        };
        // A finished scan's row counts the games and the new ones.
        let subject = JobSubject::Source(stick.id().clone());
        let scan = |app: &App| {
            (app.jobs().history().snapshot().into_iter())
                .chain(app.jobs().running().snapshot())
                .find(|job| *job.kind() == JobKind::Scan && *job.subject() == subject)
                .unwrap()
        };
        assert_eq!(scan(&app).counts(), Some(JobCounts { games: 2, new: 2 }));
        app.shutdown();
        drop(app);

        // The next run: the scan is stopped before its end and says so, with the games so far.
        let (app, platform) = world.start(vec![world.volume()], found(), &Gate::closed());
        pump_until(&app, || {
            source(&app, SourceKind::Stick)
                .is_some_and(|stick| matches!(stick.state(), SourceState::Scanning { .. }))
        });
        let stick = source(&app, SourceKind::Stick).unwrap();
        pump_until(&app, || stick.game_count() == 2);
        scan(&app).cancel();
        pump_until(&app, || stick.state() == SourceState::Ready);
        assert_eq!(
            app.sources().scan_state(&stick),
            ScanState::NotFinished { games: 2 }
        );
        // Pulled out, it is remembered as it was.
        platform.set_volumes(Vec::new());
        pump_until(&app, || source(&app, SourceKind::Stick).is_none());
        assert!(matches!(
            app.sources().away_scan(&id),
            ScanState::NotPluggedIn {
                at: Some(_),
                games: 2
            }
        ));
        app.shutdown();
        drop(app);

        // A run without it: what the database remembers of the chosen stick.
        let (app, _) = world.desktop(Vec::new(), Script::default());
        let chosen = ChosenStick {
            id,
            name: "GAMES".into(),
        };
        app.settings()
            .library
            .chosen_sticks
            .set(Arc::from([chosen]));
        pump_until(&app, || {
            matches!(
                app.sources().away_scan(&id),
                ScanState::NotPluggedIn { at: Some(_), .. }
            )
        });
        assert!(matches!(
            app.sources().away_scan(&id),
            ScanState::NotPluggedIn { games: 2, .. }
        ));
        app.shutdown();
    }

    #[test]
    fn copies_in_one_archive_keep_their_variants_when_found_again() {
        let world = World::new("sources-archive");
        let script = Script {
            found: vec![
                ("Games/Pack.zip|Alpha.adf", "Alpha"),
                ("Games/Pack.zip|Beta.adf", "Beta"),
            ],
            ..Script::default()
        };
        let (app, _) = world.start(vec![world.volume()], script, &Gate::opened());
        pump_until_written(&app);
        let variants = |app: &App| {
            ["Alpha", "Beta"].map(|title| {
                let copies = game(app, title).variants().snapshot();
                let ids: Vec<VariantId> = copies.iter().map(|copy| *copy.id()).collect();
                ids
            })
        };
        let first = variants(&app);
        assert!(first.iter().all(|ids| ids.len() == 1));
        app.sources()
            .rescan(&source(&app, SourceKind::Stick).unwrap());
        pump_until_written(&app);
        assert_eq!(variants(&app), first);
        app.shutdown();
    }

    #[test]
    fn a_removed_stick_takes_its_games_along() {
        let world = World::new("sources-removed");
        let (app, platform) = world.start(vec![world.volume()], found(), &Gate::opened());
        pump_until_written(&app);
        let (seen, _subscription) = notices(&app);
        platform.set_volumes(Vec::new());
        pump_until(&app, || source(&app, SourceKind::Stick).is_none());
        app.pump(Duration::ZERO);
        assert!(app.library().games().is_empty());
        assert!(matches!(
            &seen.borrow()[..],
            [NoticeKind::SourceRemoved { hidden: 2, .. }]
        ));
        assert!(source(&app, SourceKind::Device).is_some());
        app.shutdown();
    }

    #[test]
    fn on_a_desktop_only_the_sticks_the_user_chose_are_used() {
        let world = World::new("sources-desktop");
        // An older build's marker, a fixed drive with games, and the stick.
        StickMarker::new(None, "GAMES".into(), Timestamp(0))
            .write(&world.stick)
            .unwrap();
        let marker = fs::read(world.stick.join(StickMarker::PATH)).unwrap();
        let fixed = world.home.path().join("data-disk");
        fs::create_dir_all(fixed.join("Games")).unwrap();
        fs::write(fixed.join("Games/Gamma.adf"), [0u8; 64]).unwrap();
        let fixed = VolumeInfo {
            removable: false,
            ..FakePlatform::stick(&fixed, "DATA")
        };
        let (app, platform) = world.desktop(vec![fixed.clone()], found());
        pump_until(&app, || app.startup().get() == Startup::Ready);
        let (seen, _subscription) = notices(&app);
        platform.set_volumes(vec![fixed.clone(), world.volume()]);
        pump_until(&app, || !app.sources().offered().is_empty());
        app.pump(Duration::from_millis(100));
        assert_eq!(
            app.sources().offered().len(),
            1,
            "a fixed drive is not offered"
        );
        assert!(source(&app, SourceKind::Stick).is_none(), "not scanned");
        assert!(app.library().games().is_empty());
        assert!(matches!(
            &seen.borrow()[..],
            [NoticeKind::StickOffered { name }] if &**name == "GAMES"
        ));

        // Chosen: used and listed; nothing of ARL's is written on it but the games' files.
        let offered = app.sources().offered().get(0).unwrap();
        app.sources().use_stick(&offered);
        pump_until_written(&app);
        assert_eq!(titles(&app), ["Alpha", "Beta"]);
        assert!(app.sources().offered().is_empty());
        let SourceId::Stick(id) = *offered.id() else {
            panic!("{:?}", offered.id());
        };
        let chosen = app.settings().library.chosen_sticks.value().get();
        assert_eq!(
            chosen
                .iter()
                .map(|stick| (stick.id, &*stick.name))
                .collect::<Vec<_>>(),
            [(id, "GAMES")]
        );
        assert_eq!(
            fs::read(world.stick.join(StickMarker::PATH)).unwrap(),
            marker
        );

        // Out and in again: used at once.
        platform.set_volumes(vec![fixed.clone()]);
        pump_until(&app, || source(&app, SourceKind::Stick).is_none());
        platform.set_volumes(vec![fixed.clone(), world.volume()]);
        pump_until(&app, || is_ready(&app, SourceKind::Stick));
        assert!(app.sources().offered().is_empty());

        // Taken off the chosen ones: its games go and it is offered again.
        app.sources().drop_stick(&id);
        pump_until(&app, || source(&app, SourceKind::Stick).is_none());
        app.pump(Duration::ZERO);
        assert!(app.library().games().is_empty());
        assert!(
            app.settings()
                .library
                .chosen_sticks
                .value()
                .get()
                .is_empty()
        );
        assert_eq!(app.sources().offered().len(), 1);
        app.shutdown();
    }

    #[test]
    fn a_kiosk_scans_every_stick() {
        let world = World::new("sources-kiosk");
        let platform = Arc::new(FakePlatform::new(world.home.path()));
        platform.set_capabilities(Capabilities {
            kiosk: true,
            ..platform.capabilities()
        });
        platform.set_volumes(vec![world.volume()]);
        let app = App::new(Environment {
            platform,
            ..Environment::for_tests(world.home.path())
        });
        assert!(app.settings().library.all_sticks.value().get());
        pump_until(&app, || source(&app, SourceKind::Stick).is_some());
        assert!(app.sources().offered().is_empty());
        assert!(StickMarker::read(&world.stick).unwrap().is_some());
        app.shutdown();
    }

    #[test]
    fn a_new_run_restores_favourites_play_data_and_settings() {
        let world = World::new("sources-restore");
        let played = Some(Timestamp(1_767_000_000));
        let jit = (SettingKey::Jit, SettingValue::Flag(true));
        let (app, _) = world.start(vec![world.volume()], found(), &Gate::opened());
        pump_until_written(&app);
        let alpha = game(&app, "Alpha");
        alpha.set_favourite(true);
        alpha.set_play_count(3);
        alpha.set_last_played(played);
        let settings = alpha.chosen().unwrap().settings().clone();
        settings.set_override(jit.0, jit.1);
        app.pump(Duration::ZERO);
        pump_until(&app, || {
            !app.sources()
                .sync
                .is_writing(alpha.chosen().unwrap().source())
        });
        app.shutdown();
        drop(app);
        let check = |app: &App| {
            assert_eq!(titles(app), ["Alpha", "Beta"]);
            let (alpha, beta) = (game(app, "Alpha"), game(app, "Beta"));
            assert!(alpha.favourite());
            assert_eq!(alpha.play_count(), 3);
            assert_eq!(alpha.last_played(), played);
            assert_eq!(alpha.chosen().unwrap().settings().overrides(), [jit]);
            assert!(!beta.favourite());
            assert_eq!(beta.play_count(), 0);
            assert!(beta.chosen().unwrap().settings().overrides().is_empty());
        };

        // From the database: the games are there when start-up is done.
        let (app, _) = world.start(vec![world.volume()], Script::default(), &Gate::opened());
        pump_until(&app, || app.startup().get() == Startup::Ready);
        check(&app);
        app.shutdown();
        drop(app);

        // From the Pegasus files alone.
        let pegasus = PegasusFile::read(&world.stick.join("Games").join(PegasusFile::NAME));
        let names: Vec<String> = pegasus
            .unwrap()
            .games()
            .map(|game| game.name().into())
            .collect();
        assert_eq!(names, ["Alpha", "Beta"]);
        fs::remove_file(&world.database).unwrap();
        let (app, _) = world.start(vec![world.volume()], found(), &Gate::opened());
        pump_until(&app, || is_ready(&app, SourceKind::Stick));
        check(&app);
        app.shutdown();
    }

    #[test]
    fn a_vanished_file_takes_its_copy_along() {
        let world = World::new("sources-gone");
        let (app, _) = world.start(vec![world.volume()], found(), &Gate::opened());
        pump_until_written(&app);
        app.shutdown();
        drop(app);

        let script = Script {
            gone: vec!["Games/Beta.adf"],
            ..Script::default()
        };
        let (app, _) = world.start(vec![world.volume()], script, &Gate::opened());
        pump_until(&app, || is_ready(&app, SourceKind::Stick));
        app.pump(Duration::ZERO);
        assert_eq!(titles(&app), ["Alpha"]);
        assert_eq!(source(&app, SourceKind::Stick).unwrap().game_count(), 1);
        app.shutdown();
        drop(app);

        let (app, _) = world.start(vec![world.volume()], Script::default(), &Gate::opened());
        pump_until(&app, || app.startup().get() == Startup::Ready);
        assert_eq!(titles(&app), ["Alpha"], "gone from the database too");
        app.shutdown();
    }

    #[test]
    fn eject_is_refused_while_the_stick_is_written() {
        let world = World::new("sources-eject");
        let gate = Gate::closed();
        let (app, platform) = world.start(vec![world.volume()], found(), &gate);
        pump_until(&app, || {
            source(&app, SourceKind::Stick)
                .is_some_and(|stick| matches!(stick.state(), SourceState::Scanning { .. }))
        });
        let stick = source(&app, SourceKind::Stick).unwrap();
        let (seen, _subscription) = notices(&app);
        assert_eq!(
            app.sources().eject(&stick),
            Err(EjectRefusal::Busy(JobKind::Scan))
        );
        assert!(matches!(
            &seen.borrow()[..],
            [NoticeKind::EjectRefused {
                reason: EjectRefusal::Busy(JobKind::Scan),
                ..
            }]
        ));

        gate.open();
        pump_until_written(&app);
        game(&app, "Alpha").set_favourite(true);
        // The end of the turn queues the Pegasus write.
        app.pump(Duration::ZERO);
        assert_eq!(
            app.sources().eject(&stick),
            Err(EjectRefusal::Busy(JobKind::Internal))
        );
        pump_until(&app, || !app.sources().sync.is_writing(stick.id()));

        let device = source(&app, SourceKind::Device).unwrap();
        assert_eq!(
            app.sources().eject(&device),
            Err(EjectRefusal::NotEjectable)
        );
        assert_eq!(app.sources().eject(&stick), Ok(()));
        assert_eq!(platform.ejected(), std::slice::from_ref(&world.stick));
        assert!(source(&app, SourceKind::Stick).is_none());
        app.pump(Duration::ZERO);
        assert!(app.library().games().is_empty());
        assert!(matches!(
            seen.borrow().last(),
            Some(NoticeKind::EjectDone { .. })
        ));
        app.shutdown();
    }

    #[test]
    fn a_copied_stick_gets_its_own_id_when_the_original_comes() {
        let world = World::new("sources-copy");
        let (app, _) = world.start(vec![world.volume()], Script::default(), &Gate::opened());
        pump_until(&app, || is_ready(&app, SourceKind::Stick));
        let original = source(&app, SourceKind::Stick).unwrap().id().clone();
        app.shutdown();
        drop(app);

        // A copy of all files, marker included, on a volume with another serial.
        let copy = world.home.path().join("copy");
        for path in [".arl/stick.json", "Games/Alpha.adf"] {
            fs::create_dir_all(copy.join(path).parent().unwrap()).unwrap();
            fs::copy(world.stick.join(path), copy.join(path)).unwrap();
        }
        let copied = VolumeInfo {
            mount: copy.clone(),
            serial: Some("C0FF-EE00".into()),
            ..world.volume()
        };
        let (app, platform) = world.start(vec![copied.clone()], Script::default(), &Gate::opened());
        pump_until(&app, || app.startup().get() == Startup::Ready);
        let alone = source(&app, SourceKind::Stick).unwrap();
        assert_eq!(*alone.id(), original, "a copy mounted alone keeps the id");

        platform.set_volumes(vec![copied, world.volume()]);
        let sticks = || {
            let sources = app.sources().list().snapshot();
            let sticks = sources
                .into_iter()
                .filter(|source| *source.kind() == SourceKind::Stick);
            sticks
                .map(|source| (source.root().unwrap().to_path_buf(), source.id().clone()))
                .collect::<Vec<_>>()
        };
        pump_until(&app, || sticks().len() == 2);
        let sticks = sticks();
        let id_at = |mount: &Path| {
            sticks
                .iter()
                .find(|(root, _)| root == mount)
                .unwrap()
                .1
                .clone()
        };
        assert_eq!(id_at(&world.stick), original);
        assert_ne!(id_at(&copy), original);
        app.shutdown();
    }

    #[test]
    fn kickstarts_the_scan_finds_in_the_game_folders_give_the_rom_folder() {
        let home = TestHome::new("sources-scan-roms");
        let app = App::new(Environment::for_tests(home.path()));
        let folder = home.path().join("Amiga");
        let rom = |role, name: &str| RomFound {
            path: folder.join("ROMs").join(name),
            identity: RomIdentity {
                kickstart: Kickstart {
                    version: KickstartVersion::V3_1,
                    revision: (40, 68),
                },
                models: vec![AmigaModel::A1200],
                role,
                crc32: 0,
                sha1: [0; 20],
            },
            encoded: false,
        };
        let roms = vec![rom(RomRole::Kickstart, "kick40068.A1200")];
        app.sources().set_scanner(move |order: ScanOrder| {
            let root = order.root.clone();
            let script = Script {
                roms: roms.clone(),
                ..Script::default()
            };
            Scan::new(Scripted {
                order,
                root,
                script,
                gate: Gate::opened(),
            })
        });
        pump_until(&app, || is_ready(&app, SourceKind::Device));
        // No folder with a ROM chosen yet: the scan's gives it. The user's choice stays.
        let chosen = &app.settings().emulation.rom_folder;
        app.settings().library.add_folders([folder.clone()]);
        pump_until(&app, || chosen.value().get().is_some());
        assert_eq!(chosen.value().get(), Some(folder.join("ROMs")));
        let mine = Some(home.path().join("mine"));
        chosen.set(mine.clone());
        app.sources()
            .rescan(&source(&app, SourceKind::Device).unwrap());
        pump_until(&app, || is_ready(&app, SourceKind::Device));
        assert_eq!(chosen.value().get(), mine);
        app.shutdown();
    }

    #[test]
    fn a_chosen_folder_is_kept_though_its_scan_runs_and_the_program_is_killed() {
        for portable in [true, false] {
            let home = TestHome::new(&format!("sources-kept-{portable}"));
            let environment = || {
                let mut environment = Environment::for_tests(home.path());
                if !portable {
                    environment.paths = AppPaths::linux(home.path(), |_| None);
                }
                environment
            };
            let folder = home.path().join("Amiga games");
            fs::create_dir_all(&folder).unwrap();
            // The scan of the folder does not end: it holds this device's disk lane.
            let gate = Gate::closed();
            let app = App::new(environment());
            app.sources().set_scanner({
                let gate = gate.clone();
                move |order: ScanOrder| {
                    let gate = match order.folders.is_empty() {
                        true => Gate::opened(),
                        false => gate.clone(),
                    };
                    let root = order.root.clone();
                    Scan::new(Scripted {
                        order,
                        root,
                        script: Script::default(),
                        gate,
                    })
                }
            });
            pump_until(&app, || is_ready(&app, SourceKind::Device));
            app.settings().library.add_folders([folder.clone()]);
            let file = environment().paths.config.join("settings.json");
            pump_until(&app, || {
                fs::read_to_string(&file).is_ok_and(|text| text.contains("Amiga games"))
            });
            assert!(
                app.jobs()
                    .running()
                    .snapshot()
                    .iter()
                    .any(|job| *job.kind() == JobKind::Scan)
            );
            // Gone without ending (Ctrl+C), then started again.
            drop(app);
            let app = App::new(environment());
            let folders = app.settings().library.device_folders.value().get();
            assert_eq!(&*folders, [folder], "portable: {portable}");
            gate.open();
            app.shutdown();
        }
    }

    #[test]
    fn this_device_is_scanned_again_when_its_folders_change() {
        let home = TestHome::new("sources-device");
        let app = App::new(Environment::for_tests(home.path()));
        let orders = Arc::new(Mutex::new(Vec::new()));
        app.sources().set_scanner({
            let orders = orders.clone();
            move |order: ScanOrder| {
                orders.lock().unwrap().push(order.clone());
                Scan::new(Scripted {
                    order,
                    root: PathBuf::new(),
                    script: Script::default(),
                    gate: Gate::opened(),
                })
            }
        });
        pump_until(&app, || is_ready(&app, SourceKind::Device));
        let device = source(&app, SourceKind::Device).unwrap();
        assert!(
            !device.writable(),
            "a desktop starts without folders: no downloads"
        );
        let folders = [home.path().join("games"), home.path().join("more games")];
        let setting = &app.settings().library.device_folders;
        setting.set(Arc::from(folders.clone()));
        pump_until(&app, || orders.lock().unwrap().len() == 2);
        assert_eq!(
            &*device.name(),
            "",
            "several folders: the UI says \"Your folders\""
        );
        assert!(device.writable());
        setting.set(Arc::from([home.path().join("Amiga games")]));
        assert_eq!(&*device.name(), "Amiga games", "one folder by its name");

        let orders = orders.lock().unwrap();
        assert_eq!(orders[0].source, SourceId::Device);
        assert_eq!(orders[0].root, Path::new("/"));
        assert!(orders[0].folders.is_empty());
        assert_eq!(orders[1].folders, folders);
        app.shutdown();
    }

    #[test]
    fn the_download_target_is_the_chosen_or_the_only_writable_source() {
        let world = World::new("sources-target");
        let (app, _) = world.start(vec![world.volume()], Script::default(), &Gate::opened());
        let folder = world.home.path().join("games");
        app.settings()
            .library
            .device_folders
            .set(Arc::from([folder]));
        pump_until(&app, || is_ready(&app, SourceKind::Stick));
        let (device, stick) = (
            source(&app, SourceKind::Device).unwrap(),
            source(&app, SourceKind::Stick).unwrap(),
        );
        assert_eq!(
            app.sources().download_target(),
            None,
            "two can hold downloads: ask"
        );
        app.sources().set_download_target(&stick);
        assert_eq!(app.sources().download_target(), Some(stick.clone()));
        assert!(stick.download_target() && !device.download_target());
        stick.set_ticked(false);
        app.shutdown();
        drop(app);

        let (app, _) = world.start(vec![world.volume()], Script::default(), &Gate::opened());
        pump_until(&app, || app.startup().get() == Startup::Ready);
        let stick = source(&app, SourceKind::Stick).unwrap();
        assert!(stick.download_target());
        assert!(!stick.ticked(), "the tick is stored");
        app.shutdown();
    }

    #[test]
    fn without_writable_storage_the_database_goes_on_the_first_writable_stick() {
        let world = World::new("sources-on-stick");
        let start = || {
            let platform = Arc::new(FakePlatform::new(world.home.path()));
            platform.set_volumes(vec![world.volume()]);
            let app = App::new(Environment {
                platform,
                database: DatabasePlace::FirstWritableStick,
                ..Environment::for_tests(world.home.path())
            });
            // Sticks without ARL's marker are scanned, as on a kiosk.
            app.settings().library.all_sticks.set(true);
            let root = world.stick.clone();
            app.sources().set_scanner(move |order| {
                Scan::new(Scripted {
                    order,
                    root: root.clone(),
                    script: found(),
                    gate: Gate::opened(),
                })
            });
            app
        };
        let app = start();
        pump_until_written(&app);
        let stick = source(&app, SourceKind::Stick).unwrap().id().clone();
        app.shutdown();
        drop(app);

        let database = CacheDb::open(&world.stick.join(".arl/library.sqlite")).unwrap();
        assert_eq!(database.games_on(&stick, None, 10).unwrap().len(), 2);
        assert!(!world.database.exists());
        drop(database);
        let app = start();
        pump_until(&app, || app.startup().get() == Startup::Ready);
        assert_eq!(
            titles(&app),
            ["Alpha", "Beta"],
            "known from the stick's database"
        );
        app.shutdown();
    }

    /// The `Scanner` of task T28 finds the games of a generated stick; a new run after the database
    /// is deleted restores the user's data from the Pegasus files it wrote.
    #[test]
    fn a_real_scan_restores_favourites_from_pegasus_files() {
        let home = TestHome::new("sources-scanner");
        let tree = StickTree::at(&home.path().join("stick"));
        tree.add_sample();
        let database = home.path().join("data/library.sqlite");
        let start = || {
            let platform = Arc::new(FakePlatform::new(home.path()));
            platform.set_volumes(vec![FakePlatform::stick(tree.root(), "SAMPLE")]);
            let app = App::new(Environment {
                platform,
                database: DatabasePlace::File(database.clone()),
                ..Environment::for_tests(home.path())
            });
            // Sticks without ARL's marker are scanned, as on a kiosk.
            app.settings().library.all_sticks.set(true);
            app
        };
        let app = start();
        pump_until(&app, || is_ready(&app, SourceKind::Stick));
        assert!(app.library().games().len() >= 9);
        let favourite = game(&app, "Delta");
        favourite.set_favourite(true);
        favourite.set_play_count(2);
        app.shutdown();
        drop(app);

        fs::remove_file(&database).unwrap();
        let app = start();
        pump_until(&app, || is_ready(&app, SourceKind::Stick));
        let delta = game(&app, "Delta");
        assert!(delta.favourite());
        assert_eq!(delta.play_count(), 2);
        app.shutdown();
    }

    #[test]
    fn game_folders_tell_when_they_were_scanned_and_their_games() {
        let home = TestHome::new("sources-scan-state");
        let app = App::new(Environment::for_tests(home.path()));
        assert_eq!(app.sources().folder_scan(home.path()), ScanState::Never);
        let (folder, other) = (home.path().join("Amiga"), home.path().join("More"));
        // This device's paths are relative to the root.
        let below = |name: &str| -> &'static str {
            let path = folder.join(name);
            let path = path.strip_prefix("/").unwrap_or(&path).to_string_lossy();
            Box::leak(path.into_owned().into_boxed_str())
        };
        let found = vec![(below("Alpha.adf"), "Alpha"), (below("Beta.adf"), "Beta")];
        app.sources().set_scanner(move |order: ScanOrder| {
            let script = Script {
                found: match order.folders.is_empty() {
                    true => Vec::new(),
                    false => found.clone(),
                },
                ..Script::default()
            };
            Scan::new(Scripted {
                root: order.root.clone(),
                order,
                script,
                gate: Gate::opened(),
            })
        });
        pump_until(&app, || is_ready(&app, SourceKind::Device));
        app.settings()
            .library
            .add_folders([folder.clone(), other.clone()]);
        pump_until(&app, || {
            matches!(
                app.sources().folder_scan(&folder),
                ScanState::Scanned { games: 2, .. }
            )
        });
        assert!(matches!(
            app.sources().folder_scan(&other),
            ScanState::Scanned { games: 0, .. }
        ));
        let device = source(&app, SourceKind::Device).unwrap();
        assert!(matches!(
            app.sources().scan_state(&device),
            ScanState::Scanned { games: 2, .. }
        ));
        app.shutdown();
    }

    #[test]
    fn sticks_to_prepare_are_the_plugged_in_ones_or_any_volume_named() {
        let world = World::new("sources-plugged-in");
        let card = world.home.path().join("card");
        fs::create_dir_all(&card).unwrap();
        let fixed = VolumeInfo {
            removable: false,
            ..FakePlatform::stick(&card, "CARD")
        };
        let (app, _) = world.desktop(vec![world.volume(), fixed], Script::default());
        pump_until(&app, || app.startup().get() == Startup::Ready);
        // The stick is offered, not used; the card reader is no stick.
        let plugged: Vec<_> = (app.sources().plugged_in().iter())
            .map(|stick| stick.name().to_string())
            .collect();
        assert_eq!(plugged, ["GAMES"]);
        assert!(
            app.library()
                .sources()
                .snapshot()
                .iter()
                .all(|source| *source.kind() != SourceKind::Stick)
        );

        let offered = app.sources().offered().get(0).unwrap();
        let named = app.sources().stick_for(&world.stick.join(".")).unwrap();
        assert!(Rc::ptr_eq(&named, &offered));
        // Named by the user, the card reader can be prepared too, and stays no source.
        let card = app.sources().stick_for(&card).unwrap();
        assert_eq!(&*card.name(), "CARD");
        assert!(matches!(card.id(), SourceId::Stick(_)));
        assert_eq!(app.sources().plugged_in().len(), 1);
        assert!(
            app.sources()
                .stick_for(&world.stick.join("Games"))
                .is_none()
        );
        app.shutdown();
    }
}
