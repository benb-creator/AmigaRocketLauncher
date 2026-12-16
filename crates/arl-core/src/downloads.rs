//! Downloads of online games: the files of an entry go onto the download target, are checked,
//! unpacked where Amiberry needs it and put in the target's game folder; the copies a scan of that
//! folder finds join the game, so the online copy and the downloaded one are one game, and get a
//! Pegasus file.
//!
//! A download happens only when the user picks a game; nothing is mirrored.

use std::cell::{Cell, RefCell};
use std::fs::{self, File};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

use arl_formats::{Checksums, ContainerError, Containers, FileName, FileSource, FileType, Limits};
use arl_model::{
    Availability, CatalogEntry, DownloadFailure, DownloadPhase, FileRef, Fingerprint, Format, Game,
    GameId, HardFile, Media, RelPath, RemoteFile, ScanUpdate, ScannedGame, Source, SourceFailure,
    SourceId, SourceKind, SourceState, Timestamp, Variant, VariantRow, Year,
};
use arl_net::{Cancelled, HttpError, Proceed, Request, WorkContext};
use arl_observable::{List, ListChange, Notifier, Observable, ObservableVec, Prop, observable};
use arl_online::{OnlineSource, SourceError};
use arl_platform::{Platform, VolumeInfo};
use arl_store::db::Fingerprints;
use arl_store::files::UserData;
use arl_store::pegasus::PegasusFile;

use crate::jobs::task::Call;
use crate::sync::Block;
use crate::{
    Context, Job, JobChange, JobEnd, JobFailure, JobKind, JobSpec, JobSubject, Lane, Notice,
    NoticeAction, NoticeKind, Online, Priority, Prompt, PromptChoice, PromptKind, ScanEnd,
    ScanOrder, Scanner, Sources, Task, TaskContext,
};

observable! {
    /// One download of an online game to a stick or this device.
    pub struct Download: DownloadChange {
        game: Rc<Game>,
        /// The online copy the files come from.
        variant: Rc<Variant>,
        target: Rc<Source>,
        /// The size of all files, once the source has named it.
        bytes_total / set_bytes_total: Option<u64> => BytesTotal,
        phase / set_phase: DownloadPhase => Phase,
        bytes_done / set_bytes_done: u64 => BytesDone,
        failure / set_failure: Option<DownloadFailure> => Failure,
        /// The text behind "Details".
        technical / set_technical: Option<Arc<str>> => Technical,
    }
    private {
        job: RefCell<Option<Rc<Job>>>,
        /// The target went away while the job ran: its end is a failure, not a cancel.
        removed: Cell<bool>,
    }
}

impl Download {
    fn new(game: &Rc<Game>, variant: Rc<Variant>, target: Rc<Source>) -> Rc<Download> {
        let size = variant.size();
        Rc::new(Download {
            game: game.clone(),
            variant,
            target,
            bytes_total: Prop::new(Some(size).filter(|&size| size > 0)),
            phase: Prop::new(DownloadPhase::Queued),
            bytes_done: Prop::new(0),
            failure: Prop::new(None),
            technical: Prop::new(None),
            job: RefCell::new(None),
            removed: Cell::new(false),
            changed: Notifier::new(),
        })
    }

    /// Keeps the job that works on the download now; its states go to the log.
    fn set_job(&self, job: Rc<Job>, step: &'static str) {
        let (title, watched) = (self.game.title(), Rc::downgrade(&job));
        log::info!("download of {title}: {step} {:?}", job.state());
        job.changed().attach(move |change| {
            if let (JobChange::State, Some(job)) = (change, watched.upgrade()) {
                log::info!("download of {title}: {step} {:?}", job.state());
            }
        });
        *self.job.borrow_mut() = Some(job);
    }

    /// Shows phase and progress as the online copy's availability, and so on the game.
    fn set_availability(&self) {
        let progress = match self.bytes_total() {
            Some(total) if total > 0 => (self.bytes_done() as f64 / total as f64).min(1.0) as f32,
            _ => 0.0,
        };
        self.variant.set_availability(Availability::Downloading {
            progress,
            phase: self.phase(),
        });
    }
}

/// Downloads online games to the download target: checks, unpacks where needed, adds the copies
/// to the game.
pub struct Downloads {
    ctx: Context,
    list: Rc<ObservableVec<Rc<Download>>>,
    /// `Sources` gives the target, `Online` the clients; `App` sets them.
    services: RefCell<Option<(Rc<Sources>, Rc<Online>)>>,
    this: Weak<Downloads>,
}

impl Downloads {
    pub fn new(ctx: &Context) -> Rc<Downloads> {
        let downloads = Rc::new_cyclic(|this| Downloads {
            ctx: ctx.clone(),
            list: ObservableVec::new(),
            services: RefCell::new(None),
            this: this.clone(),
        });
        // A download to a source that goes away fails.
        let this = downloads.this.clone();
        ctx.library.sources().changed().attach(move |change| {
            let (ListChange::Removed { item, .. }, Some(downloads)) = (change, this.upgrade())
            else {
                return;
            };
            for download in downloads.list.snapshot() {
                let job = download.job.borrow().clone();
                if let Some(job) = job.filter(|job| !job.state().is_ended())
                    && download.target().id() == item.id()
                {
                    download.removed.set(true);
                    job.cancel();
                }
            }
        });
        downloads
    }

    /// The services downloads need; `App` sets them after creating them.
    pub fn set_services(&self, sources: &Rc<Sources>, online: &Rc<Online>) {
        *self.services.borrow_mut() = Some((sources.clone(), online.clone()));
    }

    /// Running, queued and failed downloads; a download leaves when it is done, cancelled or
    /// dismissed.
    pub fn list(&self) -> &Rc<ObservableVec<Rc<Download>>> {
        &self.list
    }

    pub fn of(&self, game: &Rc<Game>) -> Option<Rc<Download>> {
        let downloads = self.list.snapshot();
        downloads
            .into_iter()
            .find(|download| download.game().id() == game.id())
    }

    /// Downloads the game's online copy (the chosen one, else the first) to the download target.
    /// None when the game has no online copy, or while the user is asked for the target: the
    /// download starts with the answer. A failed download of the game is tried again.
    pub fn start(&self, game: &Rc<Game>) -> Option<Rc<Download>> {
        if let Some(download) = self.of(game) {
            self.retry(&download);
            return Some(download);
        }
        let online = |variant: &Rc<Variant>| matches!(variant.source(), SourceId::Online(_));
        let variant = game.chosen().filter(online).or_else(|| {
            let variants = game.variants().snapshot();
            variants.into_iter().find(online)
        })?;
        let Some((sources, _)) = self.services.borrow().clone() else {
            log::error!("downloads cannot start before App sets their services");
            return None;
        };
        let Some(target) = sources.download_target() else {
            self.ask_target(game, &sources);
            return None;
        };
        let download = Download::new(game, variant, target);
        self.list.push(download.clone());
        self.run(&download);
        Some(download)
    }

    /// Stops a running download; its files are removed. A failed one is dismissed.
    pub fn cancel(&self, download: &Rc<Download>) {
        let job = download.job.borrow().clone();
        match job {
            Some(job) if !job.state().is_ended() => job.cancel(),
            _ => self.dismiss(download),
        }
    }

    /// Starts a failed download again, to the same target.
    pub fn retry(&self, download: &Rc<Download>) {
        if download.failure().is_some() && self.list.position(download).is_some() {
            self.run(download);
        }
    }

    /// Removes a failed download from the list; its game shows the online copy again.
    pub fn dismiss(&self, download: &Rc<Download>) {
        if download.failure().is_some() {
            self.close(download);
        }
    }

    /// Deletes the downloaded copies of a game, when the Pegasus file of the copy names its online
    /// origin: the copy's files, its Pegasus block with the files ARL wrote for it, and the folders
    /// of the download that are left empty. Files the user put there stay. The online copy stays.
    pub fn delete_files(&self, game: &Rc<Game>) {
        let sources = self.ctx.library.sources().snapshot();
        for variant in game.variants().snapshot() {
            let source = sources.iter().find(|source| {
                source.id() == variant.source() && *source.kind() != SourceKind::Online
            });
            let parts: Vec<&str> = variant.folder().as_str().split('/').collect();
            // A download's folder is `…/Amiga/<Title (Year)>`.
            let made = parts[..parts.len().saturating_sub(1)]
                .iter()
                .rposition(|part| *part == "Amiga");
            let (Some(root), Some(at)) = (source.and_then(|source| source.root()), made) else {
                continue;
            };
            let place = variant.folder().clone();
            let copy = root.join(place.as_str());
            let folder = root.join(parts[..at + 2].join("/"));
            let (id, source) = (*variant.id(), variant.source().clone());
            let media = variant.media().files().into_iter();
            let paths: Vec<RelPath> = media.map(|file| file.path.clone()).collect();
            let mut names = Block::names(&place, variant.media());
            names.dedup();
            let (this, pegasus) = (self.this.clone(), self.ctx.pegasus.clone());
            self.ctx.jobs.start(
                JobSpec::internal(Lane::Disk(source.clone())),
                Call(move || {
                    let file = PegasusFile::read(&copy.join(PegasusFile::NAME))
                        .unwrap_or_else(|_| PegasusFile::new());
                    let downloaded = file
                        .games()
                        .any(|group| !group.list("x-arl-online").is_empty());
                    if !downloaded {
                        return false;
                    }
                    // Another copy in the folder may have taken them already.
                    for name in &names {
                        let path = copy.join(name);
                        if path.is_file() {
                            Block::delete(&path, &copy);
                        }
                    }
                    let gone = names.iter().all(|name| !copy.join(name).exists());
                    Block::remove(&pegasus, &root, vec![(place, names)]);
                    let mut parent = Some(copy.as_path());
                    while let Some(empty) = parent.filter(|empty| empty.starts_with(&folder)) {
                        if fs::remove_dir(empty).is_err() {
                            break;
                        }
                        parent = empty.parent();
                    }
                    gone
                }),
                |()| {},
                move |end| {
                    let (JobEnd::Done(true), Some(downloads)) = (end, this.upgrade()) else {
                        return;
                    };
                    let library = &downloads.ctx.library;
                    let owner: Vec<GameId> = library
                        .variant(id)
                        .map(|(game, _)| *game.id())
                        .into_iter()
                        .collect();
                    library.remove_variant(id);
                    downloads.ctx.db.write(move |db| {
                        db.remove_variants(&[id])?;
                        db.remove_files(&source, &paths)?;
                        db.remove_empty_games(&owner)
                    });
                },
            );
        }
    }

    /// Asks which of the sources that can hold downloads becomes the target; the answer starts
    /// the download.
    fn ask_target(&self, game: &Rc<Game>, sources: &Rc<Sources>) {
        let holders: Vec<Rc<Source>> = sources
            .list()
            .snapshot()
            .into_iter()
            .filter(|source| source.can_hold_downloads())
            .collect();
        if holders.is_empty() {
            log::warn!("no source can hold the download of {}", game.title());
            return;
        }
        let (this, game, sources) = (self.this.clone(), game.clone(), sources.clone());
        let prompt = Prompt::new(PromptKind::ChooseDownloadTarget(holders), move |choice| {
            if let (PromptChoice::Target(target), Some(downloads)) = (choice, this.upgrade()) {
                sources.set_download_target(&target);
                downloads.start(&game);
            }
        });
        self.ctx.notices.add_prompt(prompt);
    }

    /// Starts the job of a download; its entry follows from the database.
    fn run(&self, download: &Rc<Download>) {
        download.set_failure(None);
        download.set_technical(None);
        download.set_bytes_done(0);
        download.set_phase(DownloadPhase::Queued);
        download.removed.set(false);
        download.set_availability();
        let (game, variant) = (download.game(), download.variant());
        let SourceId::Online(key) = variant.source() else {
            return;
        };
        // A stick connected again is a new source with the same id.
        let sources = self.ctx.library.sources().snapshot();
        let target = sources
            .into_iter()
            .find(|source| source.id() == download.target().id());
        let Some((target, root)) =
            target.and_then(|target| target.root().map(|root| (target, root)))
        else {
            return self.fail(download, DownloadFailure::TargetRemoved, None);
        };
        if !target.can_hold_downloads() {
            return self.fail(download, DownloadFailure::TargetReadOnly, None);
        }
        let services = self.services.borrow().clone();
        let Some(client) = services.and_then(|(_, online)| online.client(key)) else {
            let technical = format!("no client for {}", key.0);
            return self.fail(download, DownloadFailure::FileGone, Some(technical));
        };
        // The user's folders take downloads into the first; without folders they take none.
        let base = match target.kind() {
            SourceKind::Device => {
                let folders = self.ctx.settings.library.device_folders.value().get();
                let Some(first) = folders.first().cloned() else {
                    return self.fail(download, DownloadFailure::TargetReadOnly, None);
                };
                first
            }
            SourceKind::Stick | SourceKind::Online => root.to_path_buf(),
        };
        let (send, receive) = mpsc::channel();
        let task = Fetch {
            entry: receive,
            client,
            platform: self.ctx.environment.platform.clone(),
            target: target.id().clone(),
            root: root.to_path_buf(),
            tmp: base.join(".arl/tmp").join(variant.id().0.to_string()),
            base,
            title: game.title().to_string(),
            year: game.year(),
            format: variant.format(),
            cover: game.cover().image.map(|image| image.to_path_buf()),
            now: Timestamp(self.ctx.environment.clock.now()),
        };
        let spec = JobSpec {
            kind: JobKind::Download,
            // The eject check sees the job by its subject.
            subject: JobSubject::Source(target.id().clone()),
            lane: Lane::Net(key.0.to_string()),
            priority: Priority::Interactive,
            visible: true,
            can_pause: false,
            can_cancel: true,
        };
        let (this, weak) = (self.this.clone(), Rc::downgrade(download));
        let on_update = {
            let weak = weak.clone();
            move |step| {
                let Some(download) = weak.upgrade() else {
                    return;
                };
                match step {
                    Step::Phase(phase) => {
                        log::info!("download of {}: {phase:?}", download.game().title());
                        download.set_phase(phase);
                    }
                    Step::Total(total) => download.set_bytes_total(Some(total)),
                }
                download.set_availability();
            }
        };
        let on_done = {
            let weak = weak.clone();
            move |end| {
                if let (Some(downloads), Some(download)) = (this.upgrade(), weak.upgrade()) {
                    downloads.end(&download, end);
                }
            }
        };
        let job = self.ctx.jobs.start(spec, task, on_update, on_done);
        let watched = Rc::downgrade(&job);
        job.changed().attach(move |change| {
            if let (JobChange::Progress, Some(job), Some(download)) =
                (change, watched.upgrade(), weak.upgrade())
            {
                download.set_bytes_done(job.progress().done);
                download.set_availability();
            }
        });
        download.set_job(job, "fetch");
        let id = *variant.id();
        self.ctx.db.read(
            move |db| db.online_entry(id),
            move |entry| {
                let entry = entry.unwrap_or_else(|error| {
                    log::warn!("the entry of copy {} cannot be read: {error}", id.0);
                    None
                });
                // A job cancelled meanwhile no longer waits for it.
                let _ = send.send(entry);
            },
        );
    }

    /// The end of a download's job: the files are in the game's folder, which is scanned next.
    fn end(&self, download: &Rc<Download>, end: JobEnd<Result<Landed, Stop>>) {
        match end {
            JobEnd::Done(Ok(landed)) => self.scan(download, landed),
            JobEnd::Done(Err(Stop::Failed(failure, technical))) => {
                self.fail(download, failure, Some(technical))
            }
            JobEnd::Panicked(message) => {
                self.fail(download, DownloadFailure::FileDamaged, Some(message))
            }
            JobEnd::Cancelled | JobEnd::Done(Err(Stop::Cancelled)) => self.stop(download),
        }
    }

    /// Ends a download whose job was cancelled; it failed if its target went away.
    fn stop(&self, download: &Rc<Download>) {
        match download.removed.get() {
            true => self.fail(download, DownloadFailure::TargetRemoved, None),
            false => self.close(download),
        }
    }

    /// Scans the game's new folder as a source's scan does; its copies join the game. When the
    /// scan finds no game or does not end well, the folder goes again.
    ///
    /// This and the rest of the download's work on the target run on the CPU lane, not on the
    /// target's disk lane: a scan or hash job of the target holds that one for minutes, while
    /// these touch only the new folder.
    fn scan(&self, download: &Rc<Download>, landed: Landed) {
        let target = download.target().id().clone();
        let order = ScanOrder {
            source: target.clone(),
            root: landed.root.clone(),
            folders: vec![landed.folder.clone()],
            writable: true,
            known: Fingerprints::default(),
        };
        let spec = JobSpec {
            kind: JobKind::Download,
            subject: JobSubject::Source(target.clone()),
            lane: Lane::Cpu,
            priority: Priority::Interactive,
            visible: true,
            can_pause: false,
            can_cancel: true,
        };
        let found = Rc::new(RefCell::new((Vec::new(), Vec::new())));
        let on_update = {
            let found = found.clone();
            move |update| {
                let mut found = found.borrow_mut();
                match update {
                    ScanUpdate::Found(copies) => found.0.extend(copies),
                    ScanUpdate::Fingerprints(prints) => found.1.extend(prints),
                    // Nothing was known in the folder; ROM files are the `Roms` service's.
                    ScanUpdate::Gone(_) | ScanUpdate::Roms(_) => {}
                }
            }
        };
        let (this, weak) = (self.this.clone(), Rc::downgrade(download));
        let on_done = move |end: JobEnd<ScanEnd>| {
            let (Some(downloads), Some(download)) = (this.upgrade(), weak.upgrade()) else {
                return;
            };
            let (mut copies, prints) = found.take();
            if copies.is_empty() {
                copies.extend(landed.fallback.clone());
            }
            let (failure, technical) = match end {
                JobEnd::Done(Ok(())) if !copies.is_empty() => {
                    return downloads.add(&download, landed, copies, prints);
                }
                JobEnd::Done(Ok(())) => (
                    Some(DownloadFailure::FileDamaged),
                    Some("no game found in the files".to_owned()),
                ),
                JobEnd::Done(Err(
                    SourceFailure::Unreadable(text) | SourceFailure::ListFailed(text),
                )) => (Some(DownloadFailure::FileDamaged), Some(text.to_string())),
                JobEnd::Panicked(message) => (Some(DownloadFailure::FileDamaged), Some(message)),
                JobEnd::Cancelled => (None, None),
            };
            let (this, weak, folder) = (downloads.this.clone(), weak, landed.folder);
            downloads.ctx.jobs.start(
                JobSpec {
                    priority: Priority::Interactive,
                    ..JobSpec::internal(Lane::Cpu)
                },
                Call(move || {
                    if let Err(error) = fs::remove_dir_all(&folder)
                        && error.kind() != ErrorKind::NotFound
                    {
                        log::warn!("{} is left: {error}", folder.display());
                    }
                }),
                |()| {},
                move |_| {
                    if let (Some(downloads), Some(download)) = (this.upgrade(), weak.upgrade()) {
                        match failure {
                            Some(failure) => downloads.fail(&download, failure, technical),
                            None => downloads.stop(&download),
                        }
                    }
                },
            );
        };
        let job = self
            .ctx
            .jobs
            .start(spec, Scanner::new(order), on_update, on_done);
        download.set_job(job, "scan");
    }

    /// Writes the Pegasus file of the copies found in a download's folder, then adds them to the
    /// game and stores them with the files the scan read; the download is done.
    fn add(
        &self,
        download: &Rc<Download>,
        landed: Landed,
        copies: Vec<ScannedGame>,
        prints: Vec<Fingerprint>,
    ) {
        let (this, download) = (self.this.clone(), download.clone());
        self.ctx.db.read(
            |db| Ok((db.next_game_id()?, db.next_variant_id()?)),
            move |next| {
                let Some(downloads) = this.upgrade() else {
                    return;
                };
                match next {
                    Ok(next) => downloads.ctx.ids.count_from(next),
                    Err(error) => log::warn!("no next ids from the database: {error}"),
                }
                let variant = download.variant();
                let now = Timestamp(downloads.ctx.environment.clock.now());
                let blocks = landed.pegasus(&download.game().title(), &copies, now);
                let rows: Vec<VariantRow> = copies
                    .into_iter()
                    .map(|copy| VariantRow {
                        id: downloads.ctx.ids.variant(),
                        source: download.target().id().clone(),
                        folder: copy.folder,
                        languages: copy.name.languages.clone().into(),
                        media: copy.media,
                        name: copy.name,
                        licence: variant.licence().clone(),
                        hashes_known: false,
                        embedded_ids: landed.entry.record.ids.clone(),
                        // What the source tells about its copy holds for the files.
                        settings: variant.settings().layers(),
                    })
                    .collect();
                // The download ends once its Pegasus file is written, so no eject comes between.
                // The copies join the game after it: the blocks the library writes for them then
                // go into the file as it is. The write runs beside the drive's lane, so it takes
                // its turn with the other writers of the file.
                let spec = JobSpec {
                    kind: JobKind::Download,
                    subject: JobSubject::Source(download.target().id().clone()),
                    lane: Lane::Cpu,
                    priority: Priority::Interactive,
                    visible: true,
                    can_pause: false,
                    can_cancel: false,
                };
                let (this, weak) = (downloads.this.clone(), Rc::downgrade(&download));
                let pegasus = downloads.ctx.pegasus.clone();
                let write = Call(move || {
                    let places: Vec<PathBuf> = (blocks.iter())
                        .filter_map(|(path, _)| Some(path.parent()?.to_path_buf()))
                        .collect();
                    for (path, file) in blocks {
                        // All else the download put in the game's folder is ARL's, to go with the
                        // game: its cover, the other files of its archive, what the scan copied.
                        let place = path.parent().unwrap_or(Path::new(""));
                        let mut folders = vec![place.to_path_buf()];
                        let mut written = Vec::new();
                        while let Some(folder) = folders.pop() {
                            for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
                                let found = entry.path();
                                if found.is_dir() && !places.contains(&found) {
                                    folders.push(found);
                                } else if found.is_file() && found != path {
                                    let name = found.strip_prefix(place).unwrap_or(&found);
                                    written.push(name.to_string_lossy().replace('\\', "/"));
                                }
                            }
                        }
                        let Some(block) = file.games().next() else {
                            continue;
                        };
                        let names: Vec<String> =
                            block.list("files").into_iter().map(str::to_owned).collect();
                        written.retain(|name| {
                            !names
                                .iter()
                                .any(|file| RelPath::new(file) == RelPath::new(name))
                        });
                        written.sort();
                        // A block a scan of the drive wrote for the copies meanwhile keeps its data.
                        let updated = pegasus.update(&path, |file| {
                            let group = match Block::find(file, &names) {
                                Some(at) => file.games_mut().nth(at).expect("the block found"),
                                None => file.add_game(block.name()),
                            };
                            group.merge(block);
                            group.add_written(&written);
                        });
                        if let Err(error) = updated {
                            log::warn!("{}: {error}", path.display());
                        }
                    }
                });
                let job = downloads.ctx.jobs.start(
                    spec,
                    write,
                    |()| {},
                    move |_| {
                        if let (Some(downloads), Some(download)) = (this.upgrade(), weak.upgrade())
                        {
                            downloads.join(&download, rows, prints, now);
                        }
                    },
                );
                download.set_job(job, "write");
            },
        );
    }

    /// Adds the copies of a download to its game, as added `now`, and stores them; the download is
    /// done.
    fn join(
        &self,
        download: &Rc<Download>,
        rows: Vec<VariantRow>,
        prints: Vec<Fingerprint>,
        now: Timestamp,
    ) {
        let library = &self.ctx.library;
        let target = download.target().id().clone();
        // A stick pulled out meanwhile shows the copies when it is back.
        let sources = library.sources().snapshot();
        let connected = sources.iter().any(|source| *source.id() == target);
        // The user who chose the online copy gets the downloaded one.
        let chosen = download.game().row().chosen == Some(*download.variant().id());
        let (mut owner, mut stored) = (download.game().clone(), Vec::new());
        for row in rows {
            if connected {
                let (game, added) = library.add(row.clone(), owner.row());
                if chosen && stored.is_empty() {
                    game.choose(&added);
                }
                owner = game;
            }
            stored.push((*owner.id(), row));
        }
        // Listed under "Recently added".
        owner.set_added(now);
        let row = owner.row();
        self.ctx.db.write(move |db| {
            db.set_games(&[row])?;
            db.set_variants(&stored)?;
            db.set_fingerprints(&target, &prints)
        });
        self.close(download);
        self.ctx.notices.emit(Notice {
            kind: NoticeKind::DownloadFinished {
                game: owner.clone(),
            },
            technical: None,
            actions: vec![NoticeAction::ShowGame(owner)],
        });
    }

    fn fail(&self, download: &Rc<Download>, failure: DownloadFailure, technical: Option<String>) {
        let title = download.game().title();
        log::warn!("download of {title} failed: {failure:?} {technical:?}");
        let technical: Option<Arc<str>> = technical.map(Arc::from);
        download.set_failure(Some(failure));
        download.set_technical(technical.clone());
        download
            .variant()
            .set_availability(Availability::Failed(failure));
        self.ctx.notices.emit(Notice {
            kind: NoticeKind::DownloadFailed {
                game: download.game().clone(),
                failure,
            },
            technical,
            actions: vec![NoticeAction::RetryDownload(download.clone())],
        });
    }

    /// Takes an ended download from the list; its online copy shows as online again.
    fn close(&self, download: &Rc<Download>) {
        log::info!("download of {}: closed", download.game().title());
        self.list.remove(download);
        let variant = download.variant();
        let sources = self.ctx.library.sources().snapshot();
        let offline = sources.iter().any(|source| {
            source.id() == variant.source() && source.state() == SourceState::Offline
        });
        variant.set_availability(match offline {
            false => Availability::Online {
                size: variant.size(),
            },
            true => Availability::SourceOffline,
        });
    }
}

/// What a download's job reports on the way.
enum Step {
    Phase(DownloadPhase),
    /// The size of all files, once the source named it.
    Total(u64),
}

/// The files of a download in the game's folder on the target.
struct Landed {
    /// The target's root: paths of copies are relative to it.
    root: PathBuf,
    folder: PathBuf,
    entry: CatalogEntry,
    cover: Option<RelPath>,
    /// The copy when a scan finds no game: an installable online copy's first file as a hard
    /// file.
    fallback: Option<ScannedGame>,
}

impl Landed {
    /// A Pegasus file for each folder of the copies, with a block for the game: the files there,
    /// what the entry tells, where it came from and when it was added.
    fn pegasus(
        &self,
        title: &str,
        copies: &[ScannedGame],
        added: Timestamp,
    ) -> Vec<(PathBuf, PegasusFile)> {
        // A path as the Pegasus file of a folder names it.
        let below = |folder: &RelPath, path: &RelPath| match folder.as_str() {
            "" => Some(path.as_str().to_owned()),
            folder => path
                .as_str()
                .strip_prefix(folder)?
                .strip_prefix('/')
                .map(str::to_owned),
        };
        let mut blocks: Vec<(&RelPath, Vec<String>)> = Vec::new();
        for copy in copies {
            let files = copy.media.files().into_iter();
            let names = files.map(|file| below(&copy.folder, &file.path).unwrap_or_default());
            match blocks.iter_mut().find(|(other, _)| **other == copy.folder) {
                Some((_, list)) => list.extend(names),
                None => blocks.push((&copy.folder, names.collect())),
            }
        }
        let record = &self.entry.record;
        let mut files = Vec::new();
        for (place, mut names) in blocks {
            names.dedup();
            let mut file = PegasusFile::new();
            let group = file.add_game(title);
            group.set_list(if names.len() == 1 { "file" } else { "files" }, &names);
            for (key, value) in [
                ("developer", &record.developer),
                ("publisher", &record.publisher),
            ] {
                if let Some(value) = value {
                    group.set_text(key, value);
                }
            }
            if let Some(date) = record.date {
                let mut release = format!("{:04}", date.year.0);
                if let Some(month) = date.month {
                    release += &format!("-{month:02}");
                    if let Some(day) = date.day {
                        release += &format!("-{day:02}");
                    }
                }
                group.set_text("release", &release);
            }
            if let Some(description) = record.descriptions.first() {
                group.set_text("description", &description.text);
            }
            group.set_known_ids(&record.ids);
            // Source key, then entry id: keys have no spaces.
            let online = format!("{} {}", self.entry.source.0, self.entry.entry);
            group.set_text("x-arl-online", &online);
            group.set_user_data(&UserData {
                added: Some(added),
                ..UserData::default()
            });
            if let Some(cover) = self.cover.as_ref().and_then(|cover| below(place, cover)) {
                group.set_text("assets.boxFront", &cover);
            }
            files.push((self.root.join(place.as_str()).join(PegasusFile::NAME), file));
        }
        files
    }
}

/// Why a download's job stopped early; the technical text travels along.
enum Stop {
    Cancelled,
    Failed(DownloadFailure, String),
}

impl From<Cancelled> for Stop {
    fn from(_: Cancelled) -> Stop {
        Stop::Cancelled
    }
}

impl From<SourceError> for Stop {
    fn from(error: SourceError) -> Stop {
        let failure = match &error {
            SourceError::Cancelled | SourceError::Http(HttpError::Stopped) => {
                return Stop::Cancelled;
            }
            SourceError::Http(HttpError::Offline) => DownloadFailure::NoNetwork,
            SourceError::Gone
            | SourceError::NotForThisMachine
            | SourceError::Http(HttpError::Status(401 | 403 | 404 | 410)) => {
                DownloadFailure::FileGone
            }
            SourceError::Http(_) | SourceError::Format(_) => DownloadFailure::SourceNotAnswering,
        };
        Stop::Failed(failure, error.to_string())
    }
}

/// What a download has written to the target; removed unless the download lands.
struct Written {
    tmp: PathBuf,
    folder: Option<PathBuf>,
    landed: bool,
}

impl Drop for Written {
    fn drop(&mut self) {
        if self.landed {
            return;
        }
        for path in std::iter::once(&self.tmp).chain(&self.folder) {
            if let Err(error) = fs::remove_dir_all(path)
                && error.kind() != ErrorKind::NotFound
            {
                log::warn!("{} is left: {error}", path.display());
            }
        }
    }
}

/// The work of one download on the source's network lane: the entry's files into
/// `<base>/.arl/tmp/<online copy id>/`, checked and unpacked there, then moved to
/// `<base>/Amiga/<Title (Year)>/` with the game's cover.
struct Fetch {
    /// The entry, once read from the database; none when it is not stored.
    entry: mpsc::Receiver<Option<CatalogEntry>>,
    client: Arc<dyn OnlineSource>,
    platform: Arc<dyn Platform>,
    target: SourceId,
    /// The target's root: paths of copies are relative to it.
    root: PathBuf,
    /// The stick's root, or this device's first folder.
    base: PathBuf,
    tmp: PathBuf,
    title: String,
    year: Option<Year>,
    /// The online copy's format.
    format: Format,
    cover: Option<PathBuf>,
    now: Timestamp,
}

impl Task for Fetch {
    type Update = Step;
    type Done = Result<Landed, Stop>;

    fn run(self: Box<Self>, ctx: &TaskContext<Step>) -> Self::Done {
        let mut written = Written {
            tmp: self.tmp.clone(),
            folder: None,
            landed: false,
        };
        ctx.send(Step::Phase(DownloadPhase::Downloading));
        let entry = loop {
            ctx.checkpoint()?;
            match self.entry.recv_timeout(Duration::from_millis(20)) {
                Ok(Some(entry)) => break entry,
                Err(RecvTimeoutError::Timeout) => {}
                Ok(None) | Err(RecvTimeoutError::Disconnected) => {
                    let technical = "the entry is no longer stored".into();
                    return Err(Stop::Failed(DownloadFailure::FileGone, technical));
                }
            }
        };
        let files = self.client.files(&entry, ctx)?;
        if files.is_empty() {
            let technical = "the source names no files".into();
            return Err(Stop::Failed(DownloadFailure::FileGone, technical));
        }
        let downloaded = self.download(&files, ctx)?;
        ctx.send(Step::Phase(DownloadPhase::Checking));
        self.check(&downloaded, &files, ctx)?;
        self.unpack(&downloaded, ctx)?;
        ctx.send(Step::Phase(DownloadPhase::Adding));
        let landed = self.place(entry, &downloaded, &mut written)?;
        // A cancel now would drop the result: the files go with it.
        ctx.checkpoint()?;
        written.landed = true;
        Ok(landed)
    }

    fn failure(done: &Self::Done) -> Option<JobFailure> {
        let Err(Stop::Failed(failure, technical)) = done else {
            return None;
        };
        let technical: Arc<str> = technical.as_str().into();
        Some(match failure {
            DownloadFailure::NoNetwork => JobFailure::Offline,
            DownloadFailure::TargetFull { .. } | DownloadFailure::FileTooLarge { .. } => {
                JobFailure::StorageFull
            }
            DownloadFailure::TargetReadOnly => JobFailure::ReadOnly,
            DownloadFailure::FileDamaged => JobFailure::Damaged(technical),
            DownloadFailure::SourceNotAnswering
            | DownloadFailure::FileGone
            | DownloadFailure::TargetRemoved => JobFailure::Failed(technical),
        })
    }
}

impl Fetch {
    /// Downloads the files into the temporary folder, once the target can take them; gives
    /// each file's path and size.
    fn download(
        &self,
        files: &[RemoteFile],
        ctx: &TaskContext<Step>,
    ) -> Result<Vec<(PathBuf, u64)>, Stop> {
        let total: u64 = files.iter().filter_map(|file| file.size).sum();
        let known = files
            .iter()
            .all(|file| file.size.is_some())
            .then_some(total);
        if let Some(total) = known {
            ctx.send(Step::Total(total));
        }
        let largest = files.iter().filter_map(|file| file.size).max();
        if let Some((failure, technical)) = self.trouble(total, largest.unwrap_or(0)) {
            return Err(Stop::Failed(failure, technical));
        }
        // A folder left by a download that was cut off goes first.
        let _ = fs::remove_dir_all(&self.tmp);
        fs::create_dir_all(&self.tmp).map_err(|error| self.writing(error, total))?;
        let mut downloaded: Vec<(PathBuf, u64)> = Vec::new();
        let mut done = 0;
        for file in files {
            let server = file.name.rsplit(['/', '\\']).next().unwrap_or_default();
            let mut name = safe_name(server, "download");
            // FAT compares names without case.
            while downloaded.iter().any(|(path, _)| {
                (path.file_name()).is_some_and(|other| other.eq_ignore_ascii_case(&name))
            }) {
                name.insert(0, '_');
            }
            let path = self.tmp.join(&name);
            let before = done;
            let progress = move |now: u64, _: Option<u64>| {
                ctx.progress(before + now, known);
                match ctx.checkpoint() {
                    Ok(()) => Proceed::Continue,
                    Err(Cancelled) => Proceed::Stop,
                }
            };
            let request = Request::new(file.address.as_str());
            let size = match ctx.http().download(&request, &path, &progress) {
                Ok(size) => size,
                // Writing to the target or reading from the connection failed.
                Err(HttpError::Io(technical)) => {
                    let trouble = self.trouble(total.saturating_sub(before), 0);
                    let failure = trouble.map_or(DownloadFailure::SourceNotAnswering, |(f, _)| f);
                    return Err(Stop::Failed(failure, technical));
                }
                Err(error) => return Err(SourceError::Http(error).into()),
            };
            done += size;
            downloaded.push((path, size));
        }
        Ok(downloaded)
    }

    /// Compares each file with the size and MD5 the source names; a web page is no file of a game.
    fn check(
        &self,
        downloaded: &[(PathBuf, u64)],
        files: &[RemoteFile],
        ctx: &TaskContext<Step>,
    ) -> Result<(), Stop> {
        let hex =
            |sum: &[u8; 16]| -> String { sum.iter().map(|byte| format!("{byte:02x}")).collect() };
        for ((path, size), file) in downloaded.iter().zip(files) {
            if let Some(expected) = file.size.filter(|expected| expected != size) {
                let technical = format!("{}: {size} bytes, the source names {expected}", file.name);
                return Err(Stop::Failed(DownloadFailure::FileDamaged, technical));
            }
            // A login or error page that a server sends with status 200.
            let mut head = Vec::new();
            File::open(path)
                .and_then(|file| file.take(64).read_to_end(&mut head))
                .map_err(|error| self.writing(error, 0))?;
            let head = String::from_utf8_lossy(&head)
                .trim_start()
                .to_ascii_lowercase();
            if head.starts_with("<!doctype html") || head.starts_with("<html") {
                let technical = format!("{}: a web page instead of the file", file.name);
                return Err(Stop::Failed(DownloadFailure::FileDamaged, technical));
            }
            let Some(expected) = file.md5 else {
                continue;
            };
            let mut reader = File::open(path).map_err(|error| self.writing(error, 0))?;
            let sum = match Checksums::read(&mut reader, &|| ctx.checkpoint().is_ok()) {
                Ok(hashes) => hashes.md5.unwrap_or_default(),
                Err(error) => {
                    ctx.checkpoint()?;
                    return Err(self.writing(error, 0));
                }
            };
            if sum != expected {
                let (sum, expected) = (hex(&sum), hex(&expected));
                let technical = format!("{}: MD5 {sum} instead of {expected}", file.name);
                return Err(Stop::Failed(DownloadFailure::FileDamaged, technical));
            }
        }
        Ok(())
    }

    /// Amiberry opens disk images inside an archive where they lie, but not a CD image or a
    /// WHDLoad archive inside another archive: such archives are unpacked in their place.
    fn unpack(&self, downloaded: &[(PathBuf, u64)], ctx: &TaskContext<Step>) -> Result<(), Stop> {
        let mut buffer = vec![0; 1 << 16];
        for (path, size) in downloaded {
            let mut head = Vec::new();
            File::open(path)
                .and_then(|file| file.take(FileType::HEAD as u64).read_to_end(&mut head))
                .map_err(|error| self.writing(error, 0))?;
            let name = path.to_string_lossy();
            let file_type = FileType::detect(&head, &name, *size);
            if !matches!(file_type, FileType::Zip | FileType::SevenZip) {
                continue;
            }
            let damaged = |error: ContainerError| match error {
                ContainerError::Io(error) => self.writing(error, 0),
                error => Stop::Failed(DownloadFailure::FileDamaged, format!("{name}: {error}")),
            };
            let source = FileSource::open(path).map_err(|error| self.writing(error, 0))?;
            let mut archive = Containers::open(file_type, Box::new(source), &Limits::default())
                .map_err(&damaged)?;
            let mut members = archive.entries().map_err(&damaged)?;
            members.retain(|member| !member.is_folder);
            let mut inner = false;
            for member in &members {
                let head = archive.read(member, FileType::CD_HEAD).map_err(&damaged)?;
                inner |= matches!(
                    FileType::detect(&head, &member.name, member.size),
                    FileType::Iso | FileType::Cue | FileType::Chd | FileType::Lha | FileType::Lzx
                );
            }
            if !inner {
                continue;
            }
            ctx.send(Step::Phase(DownloadPhase::Unpacking));
            let needed = members.iter().map(|member| member.size).sum();
            let largest = members.iter().map(|member| member.size).max();
            if let Some((failure, technical)) = self.trouble(needed, largest.unwrap_or(0)) {
                return Err(Stop::Failed(failure, technical));
            }
            for member in &members {
                // Member names are checked by the container: no absolute paths, no "..".
                let unpacked = self.tmp.join(&member.name);
                if let Some(parent) = unpacked.parent() {
                    fs::create_dir_all(parent).map_err(|error| self.writing(error, needed))?;
                }
                let mut reader = archive.open(member).map_err(&damaged)?;
                let mut out =
                    File::create(&unpacked).map_err(|error| self.writing(error, needed))?;
                loop {
                    ctx.checkpoint()?;
                    let count = reader.read(&mut buffer).map_err(|error| {
                        let technical = format!("{name}: {}: {error}", member.name);
                        Stop::Failed(DownloadFailure::FileDamaged, technical)
                    })?;
                    if count == 0 {
                        break;
                    }
                    out.write_all(&buffer[..count])
                        .map_err(|error| self.writing(error, needed))?;
                }
                // Sticks may be pulled out right after.
                out.sync_all()
                    .map_err(|error| self.writing(error, needed))?;
            }
            drop(archive);
            fs::remove_file(path).map_err(|error| self.writing(error, 0))?;
        }
        Ok(())
    }

    /// Moves the files to the game's folder and copies the game's cover there.
    fn place(
        &self,
        entry: CatalogEntry,
        downloaded: &[(PathBuf, u64)],
        written: &mut Written,
    ) -> Result<Landed, Stop> {
        let games = self.base.join("Amiga");
        fs::create_dir_all(&games).map_err(|error| self.writing(error, 0))?;
        let title = match self.year {
            Some(year) => format!("{} ({})", self.title, year.0),
            None => self.title.clone(),
        };
        let name = safe_name(&title, "Game");
        // A second copy of a title, or a folder of the user's with that name, keeps its place.
        let (mut folder, mut number) = (games.join(&name), 1);
        while folder.exists() {
            number += 1;
            folder = games.join(format!("{name} {number}"));
        }
        fs::rename(&self.tmp, &folder).map_err(|error| self.writing(error, 0))?;
        written.folder = Some(folder.clone());
        let cover = self
            .cover
            .as_ref()
            .filter(|cover| cover.is_file())
            .and_then(|cover| {
                let copy = folder
                    .join("media")
                    .join(format!("boxFront.{}", cover.extension()?.to_str()?));
                let copied =
                    fs::create_dir_all(folder.join("media")).and_then(|()| fs::copy(cover, &copy));
                match copied {
                    Ok(_) => Some(self.relative(&copy)),
                    Err(error) => {
                        log::warn!("the cover {} is not copied: {error}", cover.display());
                        None
                    }
                }
            });
        // A program to install, as the online copy says, is no game a scan knows: its archive
        // is kept as a hard-drive game.
        let first = downloaded.first().and_then(|(path, _)| path.file_name());
        let fallback = first
            .map(|name| folder.join(name))
            .filter(|path| self.format == Format::HardFile && path.is_file())
            .map(|path| {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                ScannedGame {
                    media: Media::HardFile(HardFile {
                        file: FileRef {
                            source: self.target.clone(),
                            path: self.relative(&path),
                            inner: Vec::new(),
                            size: fs::metadata(&path).map_or(0, |metadata| metadata.len()),
                            mtime: self.now,
                        },
                        partitioned: false,
                    }),
                    folder: self.relative(&folder),
                    name: FileName::parse(&name).name,
                    kind: entry.kind,
                    texts: Vec::new(),
                    images: Vec::new(),
                    embedded_ids: Vec::new(),
                    written: Vec::new(),
                }
            });
        Ok(Landed {
            root: self.root.clone(),
            folder,
            entry,
            cover,
            fallback,
        })
    }

    /// The volume the target is on; none for this device's folders, which the platform does not
    /// list.
    fn volume(&self) -> Option<VolumeInfo> {
        let volumes = self.platform.volumes().into_iter();
        volumes
            .filter(|volume| self.base.starts_with(&volume.mount))
            .max_by_key(|volume| volume.mount.components().count())
    }

    /// What keeps the target from taking `needed` bytes more in files of up to `largest` bytes:
    /// gone, read-only, a file too large for FAT, too little space. None when it looks able.
    fn trouble(&self, needed: u64, largest: u64) -> Option<(DownloadFailure, String)> {
        // FAT keeps file sizes in 32 bits.
        const FAT_LIMIT: u64 = u32::MAX as u64;
        let stick = matches!(self.target, SourceId::Stick(_));
        Some(match self.volume() {
            None if stick || !self.root.is_dir() => (
                DownloadFailure::TargetRemoved,
                format!("{} is gone", self.root.display()),
            ),
            None => return None,
            Some(volume) if volume.read_only => (
                DownloadFailure::TargetReadOnly,
                format!("{} is mounted read-only", volume.mount.display()),
            ),
            Some(volume)
                if largest > FAT_LIMIT
                    && matches!(
                        volume.file_system.to_ascii_lowercase().as_str(),
                        "vfat" | "fat" | "fat12" | "fat16" | "fat32" | "msdos"
                    ) =>
            {
                (
                    DownloadFailure::FileTooLarge { size: largest },
                    format!(
                        "{} is {}: files must be smaller than 4 GiB, one has {largest} bytes",
                        volume.mount.display(),
                        volume.file_system
                    ),
                )
            }
            Some(volume) if needed > volume.free => (
                DownloadFailure::TargetFull {
                    needed,
                    free: volume.free,
                },
                format!(
                    "{needed} bytes needed, {} free on {}",
                    volume.free,
                    volume.mount.display()
                ),
            ),
            Some(_) => return None,
        })
    }

    /// Why a write to the target failed: by the error's kind, else by what the target tells.
    fn writing(&self, error: io::Error, needed: u64) -> Stop {
        let failure = match error.kind() {
            ErrorKind::ReadOnlyFilesystem | ErrorKind::PermissionDenied => {
                DownloadFailure::TargetReadOnly
            }
            ErrorKind::StorageFull | ErrorKind::FileTooLarge => DownloadFailure::TargetFull {
                needed,
                free: self.volume().map_or(0, |volume| volume.free),
            },
            _ => self
                .trouble(needed, 0)
                .map_or(DownloadFailure::TargetRemoved, |(failure, _)| failure),
        };
        Stop::Failed(failure, error.to_string())
    }

    /// A path below the target's root as the source names it.
    fn relative(&self, path: &Path) -> RelPath {
        let below = path.strip_prefix(&self.root).unwrap_or(path);
        RelPath::new(&below.to_string_lossy().replace('\\', "/"))
    }
}

/// A file or folder name that FAT and every system accept: no separators, reserved or control
/// characters, no dot or space at the end, at most 100 characters; `fallback` when nothing is left.
fn safe_name(text: &str, fallback: &str) -> String {
    let cleaned: String = text
        .replace(':', " - ")
        .chars()
        .filter_map(|c| match c {
            '/' | '\\' | '|' => Some('-'),
            '<' | '>' | '"' | '*' | '?' => None,
            c if c.is_control() => None,
            c => Some(c),
        })
        .collect();
    let words: Vec<&str> = cleaned.split_whitespace().collect();
    let name: String = words.join(" ").chars().take(100).collect();
    let name = name.trim_start_matches('.').trim_end_matches(['.', ' ']);
    match name {
        "" => fallback.to_owned(),
        name => name.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use std::slice;
    use std::sync::{Condvar, Mutex};
    use std::time::Instant;

    use arl_model::{
        AmigaModel, Kickstart, KickstartRom, KickstartVersion, Kind, MetadataRecord, OnlineKey,
        PartialDate, ProviderId, RomIdentity, RomRole, WhdloadPacking,
    };
    use arl_observable::Subscription;
    use arl_online::{Catalog, ListState};
    use arl_platform::FakePlatform;
    use arl_testkit::{AdfBuilder, LhaBuilder, SlaveBuilder, ZipBuilder};

    use super::*;
    use crate::context::TestHome;
    use crate::sync::Scan;
    use crate::{
        DatabasePlace, EjectRefusal, Environment, LaunchCheck, LaunchPhase, Launcher, Metadata,
    };

    /// The clock of every run starts here (2026-01-01).
    const START: i64 = 1_767_225_600;

    fn address(name: &str) -> String {
        format!("https://files.example/{name}")
    }

    /// A file of the site with the size of `body` and, if asked, its MD5.
    fn remote(name: &str, body: &[u8], md5: bool) -> RemoteFile {
        let mut sum = Checksums::new();
        sum.update(body);
        RemoteFile {
            address: address(name),
            name: name.into(),
            size: Some(body.len() as u64),
            md5: sum.finish().md5.filter(|_| md5),
            format: Some(Format::Floppy),
        }
    }

    /// A site that lists Nebula Run; `files()` answers what the test sets and waits while the
    /// site is closed.
    struct Site {
        files: Mutex<Result<Vec<RemoteFile>, SourceError>>,
        open: Mutex<bool>,
        opened: Condvar,
    }

    impl Site {
        fn new(files: Vec<RemoteFile>) -> Arc<Site> {
            Arc::new(Site {
                files: Mutex::new(Ok(files)),
                open: Mutex::new(true),
                opened: Condvar::new(),
            })
        }

        fn set_files(&self, files: Result<Vec<RemoteFile>, SourceError>) {
            *self.files.lock().unwrap() = files;
        }

        fn set_open(&self, open: bool) {
            *self.open.lock().unwrap() = open;
            self.opened.notify_all();
        }
    }

    impl OnlineSource for Site {
        fn key(&self) -> OnlineKey {
            OnlineKey("aminet".into())
        }

        fn name(&self) -> &str {
            "Aminet"
        }

        fn licence(&self) -> &str {
            "Freely distributable"
        }

        fn refresh_after(&self) -> Duration {
            Duration::from_secs(7 * 24 * 60 * 60)
        }

        fn list(
            &self,
            _previous: Option<&ListState>,
            _ctx: &dyn WorkContext,
        ) -> Result<Catalog, SourceError> {
            let mut record = MetadataRecord::new(ProviderId("aminet".into()), Timestamp(START));
            record.title = Some("Nebula Run".into());
            record.developer = Some("Nebula Soft".into());
            record.date = Some(PartialDate {
                year: Year(1991),
                month: Some(5),
                day: None,
            });
            let entry = CatalogEntry {
                source: self.key(),
                entry: "game/actio/NebulaRun.adf".into(),
                kind: Kind::Game,
                record,
                files: vec![RemoteFile {
                    address: address("NebulaRun.adf"),
                    name: "NebulaRun.adf".into(),
                    size: Some(901_120),
                    md5: None,
                    format: Some(Format::Floppy),
                }],
                machine: None,
                licence: "Freely distributable".into(),
                updated: None,
            };
            Ok(Catalog {
                entries: vec![entry],
                complete: true,
                state: ListState {
                    fetched: Timestamp(START),
                    marker: None,
                },
            })
        }

        fn files(
            &self,
            _entry: &CatalogEntry,
            ctx: &dyn WorkContext,
        ) -> Result<Vec<RemoteFile>, SourceError> {
            let mut open = self.open.lock().unwrap();
            while !*open {
                ctx.checkpoint()?;
                open = (self.opened)
                    .wait_timeout(open, Duration::from_millis(10))
                    .unwrap()
                    .0;
            }
            drop(open);
            self.files.lock().unwrap().clone()
        }
    }

    /// Scans find nothing: the copies in these tests come from downloads.
    struct Nothing;

    impl Task for Nothing {
        type Update = ScanUpdate;
        type Done = ScanEnd;

        fn run(self: Box<Self>, _ctx: &TaskContext<ScanUpdate>) -> ScanEnd {
            Ok(())
        }
    }

    /// One run of the program without UI over a database file in `home`: this device, the
    /// stick GAMES-1 (FAT32, 4 GB free) and the site.
    struct World {
        home: PathBuf,
        ctx: Context,
        platform: Arc<FakePlatform>,
        sources: Rc<Sources>,
        downloads: Rc<Downloads>,
        notices: Rc<RefCell<Vec<NoticeKind>>>,
        _listening: Subscription,
    }

    impl World {
        fn start(home: &Path, site: &Arc<Site>) -> World {
            let platform = Arc::new(FakePlatform::new(home));
            fs::create_dir_all(home.join("stick")).unwrap();
            platform.set_volumes(vec![FakePlatform::stick(&home.join("stick"), "GAMES-1")]);
            let database = home.join("library.sqlite");
            let ctx = Context::new(Environment {
                platform: platform.clone(),
                database: DatabasePlace::File(database.clone()),
                ..Environment::for_tests(home)
            });
            ctx.db.open(Some(database), |opened| opened.unwrap());
            ctx.settings.online.confirmed.set(true);
            ctx.settings.library.all_sticks.set(true);
            let folders = Arc::from([home.join("games")]);
            ctx.settings.library.device_folders.set(folders);
            let sources = Sources::new(&ctx);
            sources.set_scanner(|_| Scan::new(Nothing));
            let online = Online::new(&ctx);
            online.set_clients(vec![site.clone()]);
            let downloads = Downloads::new(&ctx);
            downloads.set_services(&sources, &online);
            let notices = Rc::new(RefCell::new(Vec::new()));
            let listening = ctx.notices.events().subscribe({
                let notices = notices.clone();
                move |notice: &Notice| notices.borrow_mut().push(notice.kind.clone())
            });
            let loaded = Rc::new(Cell::new(0));
            let count = || {
                let loaded = loaded.clone();
                move || loaded.set(loaded.get() + 1)
            };
            sources.load(count());
            online.load(count());
            let world = World {
                home: home.to_path_buf(),
                ctx,
                platform,
                sources,
                downloads,
                notices,
                _listening: listening,
            };
            world.pump_until(|| {
                loaded.get() == 2
                    && world.game().is_some()
                    && world
                        .stick()
                        .is_some_and(|stick| stick.state() == SourceState::Ready)
            });
            world
        }

        /// Pumps until `done` holds; fails after five seconds.
        fn pump_until(&self, done: impl Fn() -> bool) {
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                self.ctx.turn.flush();
                if done() {
                    return;
                }
                assert!(Instant::now() < deadline, "timed out");
                self.ctx.jobs.wait(Some(Duration::from_millis(10)));
                self.ctx.jobs.pump(Duration::from_secs(1));
            }
        }

        /// Waits until the download failed or left the list.
        fn wait_for(&self, download: &Rc<Download>) {
            self.pump_until(|| {
                download.failure().is_some() || self.downloads.list().position(download).is_none()
            });
        }

        fn stick(&self) -> Option<Rc<Source>> {
            let sources = self.sources.list().snapshot();
            sources
                .into_iter()
                .find(|source| *source.kind() == SourceKind::Stick)
        }

        fn device(&self) -> Rc<Source> {
            let sources = self.sources.list().snapshot();
            let device = sources
                .into_iter()
                .find(|source| *source.id() == SourceId::Device);
            device.unwrap()
        }

        fn game(&self) -> Option<Rc<Game>> {
            let games = self.ctx.library.games().snapshot();
            games
                .into_iter()
                .find(|game| &*game.title() == "Nebula Run")
        }

        /// Serves `body` at the address of `name`; a body such as `!404` is a recorded failure.
        fn serve(&self, name: &str, body: &[u8]) {
            let folder = self.home.join("http");
            fs::create_dir_all(&folder).unwrap();
            let address = address(name);
            let answer = match body.starts_with(b"!") {
                true => String::from_utf8(body.to_vec()).unwrap(),
                false => {
                    fs::write(folder.join(name), body).unwrap();
                    name.to_owned()
                }
            };
            let index = folder.join("answers.txt");
            let old = fs::read_to_string(&index).unwrap_or_default();
            let mut lines: Vec<&str> = old
                .lines()
                .filter(|line| line.split(' ').next() != Some(address.as_str()))
                .collect();
            let line = format!("{address} {answer}");
            lines.push(&line);
            fs::write(&index, lines.join("\n")).unwrap();
        }

        /// Sets the stick's volume as `change` makes it.
        fn set_volume(&self, change: impl Fn(&mut VolumeInfo)) {
            let mut volume = FakePlatform::stick(&self.home.join("stick"), "GAMES-1");
            change(&mut volume);
            self.platform.set_volumes(vec![volume]);
        }

        /// What downloads left in the stick's folders for downloads in progress and for games.
        fn leftovers(&self) -> Vec<PathBuf> {
            let stick = self.home.join("stick");
            [stick.join(".arl/tmp"), stick.join("Amiga")]
                .iter()
                .filter_map(|folder| fs::read_dir(folder).ok())
                .flatten()
                .map(|item| item.unwrap().path())
                .collect()
        }

        fn failures(&self) -> Vec<DownloadFailure> {
            let notices = self.notices.borrow();
            let failures = notices.iter().filter_map(|kind| match kind {
                NoticeKind::DownloadFailed { failure, .. } => Some(*failure),
                _ => None,
            });
            failures.collect()
        }

        fn finished(&self) -> usize {
            let notices = self.notices.borrow();
            let finished = notices
                .iter()
                .filter(|kind| matches!(kind, NoticeKind::DownloadFinished { .. }));
            finished.count()
        }
    }

    impl Drop for World {
        fn drop(&mut self) {
            self.ctx.turn.flush();
            self.ctx.db.close();
            self.ctx.jobs.shutdown();
        }
    }

    /// Records the phases a download goes through.
    fn phases(download: &Rc<Download>) -> (Rc<RefCell<Vec<DownloadPhase>>>, Subscription) {
        let phases = Rc::new(RefCell::new(Vec::new()));
        let subscription = download.changed().subscribe({
            let (phases, download) = (phases.clone(), Rc::downgrade(download));
            move |change| {
                if let (DownloadChange::Phase, Some(download)) = (change, download.upgrade()) {
                    phases.borrow_mut().push(download.phase());
                }
            }
        });
        (phases, subscription)
    }

    #[test]
    fn a_download_goes_through_its_phases_and_the_game_is_local_afterwards() {
        let home = TestHome::new("downloads-local");
        let adf = AdfBuilder::new().bootable().build();
        let site = Site::new(vec![remote("NebulaRun.adf", &adf, true)]);
        let world = World::start(home.path(), &site);
        world.serve("NebulaRun.adf", &adf);
        let stick = world.stick().unwrap();
        world.sources.set_download_target(&stick);
        let game = world.game().unwrap();
        assert_eq!(game.availability(), Availability::Online { size: 901_120 });

        let download = world.downloads.start(&game).unwrap();
        assert_eq!(world.downloads.of(&game), Some(download.clone()));
        assert!(matches!(
            game.availability(),
            Availability::Downloading {
                phase: DownloadPhase::Queued,
                ..
            }
        ));
        let (phases, _recording) = phases(&download);
        world.wait_for(&download);
        assert_eq!(download.failure(), None, "{:?}", download.technical());
        assert_eq!(
            *phases.borrow(),
            [
                DownloadPhase::Downloading,
                DownloadPhase::Checking,
                DownloadPhase::Adding
            ]
        );
        assert_eq!(
            (download.bytes_done(), download.bytes_total()),
            (901_120, Some(901_120))
        );
        assert!(world.downloads.list().is_empty());
        assert_eq!(world.finished(), 1);

        // One game with both copies; the downloaded one is local and chosen.
        assert_eq!(game.availability(), Availability::Local);
        assert_eq!(game.variants().len(), 2);
        let copy = game.chosen().unwrap();
        assert_eq!(copy.source(), stick.id());
        assert_eq!(copy.format(), Format::Floppy);
        assert_eq!(copy.folder().as_str(), "Amiga/Nebula Run (1991)");
        assert_eq!(
            copy.media().files()[0].path.as_str(),
            "Amiga/Nebula Run (1991)/NebulaRun.adf"
        );
        assert_eq!(copy.licence().as_deref(), Some("Freely distributable"));
        assert_eq!(game.added(), Timestamp(START));
        let online = download.variant();
        assert_eq!(
            online.availability(),
            Availability::Online { size: 901_120 }
        );

        let folder = home.path().join("stick/Amiga/Nebula Run (1991)");
        assert_eq!(fs::read(folder.join("NebulaRun.adf")).unwrap(), adf);
        let pegasus = PegasusFile::read(&folder.join(PegasusFile::NAME)).unwrap();
        let block = pegasus.games().next().unwrap();
        assert_eq!(block.name(), "Nebula Run");
        assert_eq!(block.list("file"), ["NebulaRun.adf"]);
        assert_eq!(block.text("release").as_deref(), Some("1991-05"));
        assert_eq!(block.text("developer").as_deref(), Some("Nebula Soft"));
        assert_eq!(
            block.text("x-arl-online").as_deref(),
            Some("aminet game/actio/NebulaRun.adf")
        );
        assert_eq!(block.user_data().added, Some(Timestamp(START)));
        // The files the scan read are stored as seen: the next scan does not read them again.
        let seen = Rc::new(RefCell::new(None));
        world.ctx.db.read(
            {
                let stick = stick.id().clone();
                move |db| db.fingerprints(&stick)
            },
            {
                let seen = seen.clone();
                move |prints| *seen.borrow_mut() = Some(prints.unwrap())
            },
        );
        world.pump_until(|| seen.borrow().is_some());
        let seen = seen.take().unwrap();
        let file = RelPath::new("Amiga/Nebula Run (1991)/NebulaRun.adf");
        assert!(seen.paths().any(|path| *path == file));
        assert!(world.leftovers() == [home.path().join("stick/Amiga/Nebula Run (1991)")]);
        let (id, copy_id) = (*game.id(), *copy.id());
        drop(world);

        // The next run knows the downloaded copy from the database.
        let world = World::start(home.path(), &site);
        let game = world.game().unwrap();
        assert_eq!(*game.id(), id);
        assert_eq!(game.variants().len(), 2);
        assert_eq!(game.availability(), Availability::Local);
        assert_eq!(*game.chosen().unwrap().id(), copy_id);
    }

    /// Holds its lane until it is cancelled, as a long scan of the target does.
    struct Busy;

    impl Task for Busy {
        type Update = ();
        type Done = ();

        fn run(self: Box<Self>, ctx: &TaskContext<()>) {
            while ctx.checkpoint().is_ok() {
                std::thread::sleep(Duration::from_millis(2));
            }
        }
    }

    /// The whole way while scans hold the disk lanes of the target and of the game folders:
    /// download, add, Play.
    #[test]
    fn a_download_becomes_a_game_to_play_while_its_target_is_busy() {
        let home = TestHome::new("downloads-busy");
        let adf = AdfBuilder::new().bootable().build();
        let site = Site::new(vec![remote("NebulaRun.adf", &adf, true)]);
        let world = World::start(home.path(), &site);
        world.serve("NebulaRun.adf", &adf);
        let stick = world.stick().unwrap();
        world.sources.set_download_target(&stick);
        let launcher = Launcher::new(&world.ctx, &Metadata::new(&world.ctx));
        let kickstart = home.path().join("kick13.rom");
        fs::write(&kickstart, b"rom").unwrap();
        world.ctx.roms.list().push(Rc::new(KickstartRom {
            identity: RomIdentity {
                kickstart: Kickstart {
                    version: KickstartVersion::V1_3,
                    revision: (34, 5),
                },
                models: vec![AmigaModel::A500],
                role: RomRole::Kickstart,
                crc32: 0,
                sha1: [0; 20],
            },
            source: SourceId::Device,
            path: kickstart.into(),
            encoded: false,
            from_thea1200: false,
        }));
        // Scans of the stick and of the user's game folders.
        let scans = [stick.id().clone(), SourceId::Device].map(|source| {
            let spec = JobSpec {
                can_cancel: true,
                ..JobSpec::internal(Lane::Disk(source))
            };
            world.ctx.jobs.start(spec, Busy, |()| {}, |_| {})
        });
        let game = world.game().unwrap();
        assert_eq!(launcher.check(&game), LaunchCheck::FilesUnreachable);

        let download = world.downloads.start(&game).unwrap();
        world.wait_for(&download);
        assert_eq!(download.failure(), None, "{:?}", download.technical());
        assert!(scans.iter().all(|scan| !scan.state().is_ended()));
        assert_eq!(game.availability(), Availability::Local);
        assert_eq!(launcher.check(&game), LaunchCheck::Ok);
        let folder = home.path().join("stick/Amiga/Nebula Run (1991)");
        assert!(folder.join(PegasusFile::NAME).is_file());
        // Its first start hashes its disks before it hands over, also while the scan runs.
        let launch = launcher.play(&game);
        world.pump_until(|| launch.phase().get() == LaunchPhase::ReadyForDisplay);
        assert!(scans.iter().all(|scan| !scan.state().is_ended()));
        launch.cancel();
        scans.iter().for_each(|scan| scan.cancel());
    }

    #[test]
    fn a_whdload_archive_inside_a_zip_is_unpacked() {
        let home = TestHome::new("downloads-unpack");
        let slave = SlaveBuilder::new().name("Nebula Run").build();
        let lha = LhaBuilder::new()
            .add_file("NebulaRun/NebulaRun.slave", &slave)
            .build();
        let zip = ZipBuilder::new()
            .add_file("NebulaRun.lha", &lha)
            .add_file("Docs/Manual.txt", b"How to play Nebula Run.")
            .build();
        let site = Site::new(vec![remote("NebulaRun.zip", &zip, false)]);
        let world = World::start(home.path(), &site);
        world.serve("NebulaRun.zip", &zip);
        world.sources.set_download_target(&world.stick().unwrap());
        let game = world.game().unwrap();
        let download = world.downloads.start(&game).unwrap();
        let (phases, _recording) = phases(&download);
        world.wait_for(&download);
        assert_eq!(download.failure(), None, "{:?}", download.technical());
        assert_eq!(
            *phases.borrow(),
            [
                DownloadPhase::Downloading,
                DownloadPhase::Checking,
                DownloadPhase::Unpacking,
                DownloadPhase::Adding
            ]
        );
        let folder = home.path().join("stick/Amiga/Nebula Run (1991)");
        assert_eq!(fs::read(folder.join("NebulaRun.lha")).unwrap(), lha);
        assert!(folder.join("Docs/Manual.txt").is_file());
        assert!(!folder.join("NebulaRun.zip").exists());
        let copy = game.chosen().unwrap();
        let Media::Whdload(package) = copy.media() else {
            panic!("not WHDLoad: {:?}", copy.media());
        };
        assert_eq!(package.packed, WhdloadPacking::Lha);
        assert_eq!(
            package.file.path.as_str(),
            "Amiga/Nebula Run (1991)/NebulaRun.lha"
        );
        assert_eq!(game.availability(), Availability::Local);
    }

    #[test]
    fn every_failure_is_told_and_leaves_no_files() {
        let home = TestHome::new("downloads-failures");
        let adf = AdfBuilder::new().bootable().build();
        let site = Site::new(vec![remote("NebulaRun.adf", &adf, true)]);
        let world = World::start(home.path(), &site);
        world.sources.set_download_target(&world.stick().unwrap());
        let game = world.game().unwrap();
        let mut told = Vec::new();
        let mut check = |download: &Rc<Download>, failure: DownloadFailure| {
            world.wait_for(download);
            assert_eq!(
                download.failure(),
                Some(failure),
                "{:?}",
                download.technical()
            );
            assert_eq!(game.availability(), Availability::Failed(failure));
            assert_eq!(world.downloads.list().snapshot(), slice::from_ref(download));
            assert!(world.leftovers().is_empty(), "{:?}", world.leftovers());
            told.push(failure);
            assert_eq!(world.failures(), told);
        };

        // The connection and the source.
        world.serve("NebulaRun.adf", b"!offline");
        let download = world.downloads.start(&game).unwrap();
        check(&download, DownloadFailure::NoNetwork);
        for (answer, failure) in [
            (&b"!timeout"[..], DownloadFailure::SourceNotAnswering),
            (b"!500", DownloadFailure::SourceNotAnswering),
            (b"!404", DownloadFailure::FileGone),
        ] {
            world.serve("NebulaRun.adf", answer);
            world.downloads.retry(&download);
            check(&download, failure);
        }
        site.set_files(Err(SourceError::Gone));
        world.downloads.retry(&download);
        check(&download, DownloadFailure::FileGone);

        // Files that are not what the source names: another checksum, another size, no game.
        site.set_files(Ok(vec![remote("NebulaRun.adf", &adf, true)]));
        let mut other = adf.clone();
        other[1000] ^= 1;
        for body in [&other[..], &adf[..1000]] {
            world.serve("NebulaRun.adf", body);
            world.downloads.retry(&download);
            check(&download, DownloadFailure::FileDamaged);
        }
        let text = b"Nebula Run is a game for the Amiga. ".repeat(4);
        site.set_files(Ok(vec![remote("NebulaRun.txt", &text, false)]));
        world.serve("NebulaRun.txt", &text);
        world.downloads.retry(&download);
        check(&download, DownloadFailure::FileDamaged);
        // A page in place of the file, where the source names no size.
        let page = b"\n<!DOCTYPE html><html><body>Please log in</body></html>";
        let listed = RemoteFile {
            size: None,
            ..remote("NebulaRun.adf", page, false)
        };
        site.set_files(Ok(vec![listed]));
        world.serve("NebulaRun.adf", page);
        world.downloads.retry(&download);
        check(&download, DownloadFailure::FileDamaged);
        let technical = download.technical().unwrap_or_default();
        assert!(technical.contains("web page"), "{technical}");

        // The first of two files came, the second is gone: the first is removed too.
        site.set_files(Ok(vec![
            remote("NebulaRun.adf", &adf, true),
            remote("Extras.adf", &adf, false),
        ]));
        world.serve("NebulaRun.adf", &adf);
        world.serve("Extras.adf", b"!410");
        world.downloads.retry(&download);
        check(&download, DownloadFailure::FileGone);

        // The stick: too little space, a file too large for FAT32, read-only.
        site.set_files(Ok(vec![remote("NebulaRun.adf", &adf, true)]));
        world.set_volume(|volume| volume.free = 1000);
        world.downloads.retry(&download);
        let full = DownloadFailure::TargetFull {
            needed: 901_120,
            free: 1000,
        };
        check(&download, full);
        world.set_volume(|volume| volume.free = 100_000_000_000);
        let huge = RemoteFile {
            size: Some(5 << 30),
            ..remote("NebulaRun.adf", &adf, false)
        };
        site.set_files(Ok(vec![huge]));
        world.downloads.retry(&download);
        let fat = DownloadFailure::FileTooLarge { size: 5 << 30 };
        check(&download, fat);
        site.set_files(Ok(vec![remote("NebulaRun.adf", &adf, true)]));
        world.set_volume(|volume| volume.read_only = true);
        world.downloads.retry(&download);
        check(&download, DownloadFailure::TargetReadOnly);
        world.set_volume(|_| {});
        world.pump_until(|| world.stick().is_some_and(|stick| stick.writable()));

        // The stick is pulled out while the download runs.
        site.set_open(false);
        world.downloads.retry(&download);
        world.pump_until(|| download.phase() == DownloadPhase::Downloading);
        world.platform.set_volumes(Vec::new());
        check(&download, DownloadFailure::TargetRemoved);
        site.set_open(true);

        // Put back, the download goes to it.
        world.set_volume(|_| {});
        world.pump_until(|| {
            world
                .stick()
                .is_some_and(|stick| stick.state() == SourceState::Ready)
        });
        world.downloads.retry(&download);
        world.wait_for(&download);
        assert_eq!(download.failure(), None, "{:?}", download.technical());
        assert_eq!(game.availability(), Availability::Local);
        assert_eq!(world.finished(), 1);
    }

    #[test]
    fn a_failed_download_can_be_dismissed() {
        let home = TestHome::new("downloads-dismiss");
        let adf = AdfBuilder::new().bootable().build();
        let site = Site::new(vec![remote("NebulaRun.adf", &adf, true)]);
        let world = World::start(home.path(), &site);
        world.sources.set_download_target(&world.stick().unwrap());
        world.serve("NebulaRun.adf", b"!404");
        let game = world.game().unwrap();
        let download = world.downloads.start(&game).unwrap();
        world.wait_for(&download);
        assert_eq!(download.failure(), Some(DownloadFailure::FileGone));
        world.downloads.dismiss(&download);
        assert!(world.downloads.list().is_empty());
        assert_eq!(game.availability(), Availability::Online { size: 901_120 });
    }

    #[test]
    fn a_running_download_keeps_its_stick_from_ejecting_and_can_be_cancelled() {
        let home = TestHome::new("downloads-cancel");
        let adf = AdfBuilder::new().bootable().build();
        let site = Site::new(vec![remote("NebulaRun.adf", &adf, true)]);
        let world = World::start(home.path(), &site);
        world.serve("NebulaRun.adf", &adf);
        let stick = world.stick().unwrap();
        world.sources.set_download_target(&stick);
        let game = world.game().unwrap();
        site.set_open(false);
        let download = world.downloads.start(&game).unwrap();
        world.pump_until(|| download.phase() == DownloadPhase::Downloading);
        assert_eq!(
            world.sources.eject(&stick),
            Err(EjectRefusal::Busy(JobKind::Download))
        );

        world.downloads.cancel(&download);
        world.wait_for(&download);
        assert_eq!(download.failure(), None);
        assert!(world.downloads.list().is_empty());
        assert_eq!(game.availability(), Availability::Online { size: 901_120 });
        assert!(world.leftovers().is_empty(), "{:?}", world.leftovers());
        assert!(world.failures().is_empty());
        site.set_open(true);
        assert_eq!(world.sources.eject(&stick), Ok(()));
    }

    #[test]
    fn the_target_is_asked_for_when_several_sources_can_hold_it() {
        let home = TestHome::new("downloads-target");
        let adf = AdfBuilder::new().bootable().build();
        let site = Site::new(vec![remote("NebulaRun.adf", &adf, true)]);
        let world = World::start(home.path(), &site);
        world.serve("NebulaRun.adf", &adf);
        let (game, stick, device) = (
            world.game().unwrap(),
            world.stick().unwrap(),
            world.device(),
        );
        let prompts = world.ctx.notices.prompts();

        // This device and the stick can hold it and none is chosen: the user is asked.
        assert!(world.downloads.start(&game).is_none());
        let prompt = prompts.get(0).unwrap();
        let PromptKind::ChooseDownloadTarget(choices) = prompt.kind() else {
            panic!("{:?}", prompt.kind());
        };
        assert_eq!(*choices, [device.clone(), stick.clone()]);
        prompt.answer(PromptChoice::Cancel);
        assert!(prompts.is_empty());
        assert!(world.downloads.list().is_empty());

        // This device is chosen: the download goes into its first folder.
        assert!(world.downloads.start(&game).is_none());
        prompts
            .get(0)
            .unwrap()
            .answer(PromptChoice::Target(device.clone()));
        let download = world.downloads.of(&game).unwrap();
        assert_eq!(download.target().id(), &SourceId::Device);
        let target = &world.ctx.settings.library.download_target;
        assert_eq!(target.value().get(), Some(SourceId::Device));
        world.wait_for(&download);
        assert_eq!(download.failure(), None, "{:?}", download.technical());
        let copy = game.chosen().unwrap();
        assert_eq!(copy.source(), &SourceId::Device);
        let folders = world.ctx.settings.library.device_folders.value().get();
        let folder = folders[0].join("Amiga/Nebula Run (1991)");
        assert!(folder.join("NebulaRun.adf").is_file());
        assert_eq!(
            Path::new("/").join(copy.folder().as_str()),
            folder,
            "this device's paths count from /"
        );

        // Deleting the downloaded files leaves the online copy.
        world.downloads.delete_files(&game);
        world.pump_until(|| game.variants().len() == 1);
        assert!(!folder.exists());
        assert_eq!(game.availability(), Availability::Online { size: 901_120 });

        // The next download asks no more.
        let download = world.downloads.start(&game).unwrap();
        assert!(prompts.is_empty());
        world.wait_for(&download);
        assert!(folder.join("NebulaRun.adf").is_file());
        assert_eq!(game.availability(), Availability::Local);

        // A file the user put into the folder stays, and the folder with it.
        fs::write(folder.join("mine.txt"), "mine").unwrap();
        world.downloads.delete_files(&game);
        world.pump_until(|| game.variants().len() == 1);
        let left: Vec<_> = fs::read_dir(&folder).unwrap().flatten().collect();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].file_name(), "mine.txt");
    }

    #[test]
    fn names_are_safe_on_every_file_system() {
        assert_eq!(
            safe_name("Turrican II: The Final Fight (1991)", "Game"),
            "Turrican II - The Final Fight (1991)"
        );
        assert_eq!(safe_name("AC/DC <Live>?", "Game"), "AC-DC Live");
        assert_eq!(safe_name("..hidden. ", "Game"), "hidden");
        assert_eq!(safe_name("\u{7}\"*", "Game"), "Game");
        assert_eq!(safe_name(&"x".repeat(300), "Game").len(), 100);
    }
}
