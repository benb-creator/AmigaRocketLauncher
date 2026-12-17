//! Launching: the check, the plan, extraction, the hand-over of the display, the outcome.

mod cache;
mod rom_folder;
#[cfg(test)]
mod tests;
mod unpack;

use std::cell::RefCell;
use std::fmt;
use std::fs;
use std::io;
use std::iter;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::Duration;

use arl_emulator::{
    ControllerFiles, Emulator, GameScreen, HostConfig, LaunchMedia, LaunchPlan, RunOutcome,
    SaveFolders, StartFailure, WhdloadFailure, WhdloadState,
};
use arl_model::{
    Availability, CdFormat, Details, Format, Game, Kickstart, KickstartRom, KickstartVersion,
    Media, PadButton, SettingKey, SettingOrigin, SourceId, SourceState, Timestamp, WhdloadPacking,
};
use arl_observable::{List, ListChange, Subscription, Value};

pub use cache::ExtractionCache;
use rom_folder::RomFolder;
use unpack::{Piece, Unpack};

use crate::jobs::task::Call;
use crate::{
    Context, DeviceClass, Job, JobEnd, JobFailure, JobKind, JobSpec, JobSubject, Lane, Metadata,
    Priority, Task, TaskContext,
};

/// Starts games and carries the hand-over protocol in `Launch` phases.
pub struct Launcher {
    ctx: Context,
    /// Takes the checksums of a game's disks before its first start.
    metadata: Rc<Metadata>,
    current: Value<Option<Rc<Launch>>>,
    whdload: Value<WhdloadState>,
    cache: Arc<ExtractionCache>,
    /// The Workbench drawer with "Back to launcher", when the install has it.
    drawer: Option<PathBuf>,
    /// Fetches WHDLoad when the first WHDLoad game appears.
    _games: Subscription,
    this: Weak<Launcher>,
}

impl Launcher {
    pub fn new(ctx: &Context, metadata: &Rc<Metadata>) -> Rc<Launcher> {
        let environment = &ctx.environment;
        let limit = match environment.device_class() {
            DeviceClass::Small => 512 << 20,
            DeviceClass::Standard | DeviceClass::Large => 2 << 30,
        };
        let cache = Arc::new(ExtractionCache::new(
            environment.paths.cache.join("extract"),
            limit,
        ));
        let drawer = environment.install.data.join("amiga");
        let launcher = Rc::new_cyclic(|this: &Weak<Launcher>| Launcher {
            ctx: ctx.clone(),
            metadata: metadata.clone(),
            current: Value::new(None),
            whdload: Value::new(WhdloadState::Unknown),
            cache: cache.clone(),
            drawer: drawer.is_dir().then_some(drawer),
            _games: ctx.library.games().changed().subscribe({
                let this = this.clone();
                move |change| {
                    let Some(launcher) = this.upgrade() else {
                        return;
                    };
                    match change {
                        ListChange::Inserted { item, .. } | ListChange::Changed { item, .. } => {
                            launcher.fetch_for(iter::once(item.clone()))
                        }
                        ListChange::Reset => {
                            launcher.fetch_for(launcher.ctx.library.games().snapshot())
                        }
                        ListChange::Removed { .. } | ListChange::Moved { .. } => {}
                    }
                }
            }),
            this: this.clone(),
        });
        // The cache is cleaned at the start; whether WHDLoad is there is a file check.
        let emulator = environment.emulator.clone();
        let this = Rc::downgrade(&launcher);
        ctx.jobs.start(
            JobSpec::internal(Lane::Disk(SourceId::Device)),
            Call(move || {
                cache.load();
                emulator.whdload_state()
            }),
            |_| {},
            move |end| {
                if let (Some(launcher), JobEnd::Done(state)) = (this.upgrade(), end)
                    && launcher.whdload.get() == WhdloadState::Unknown
                {
                    launcher.whdload.set(state);
                    launcher.fetch_for(launcher.ctx.library.games().snapshot());
                }
            },
        );
        launcher
    }

    pub fn check(&self, game: &Rc<Game>) -> LaunchCheck {
        match self.draft(game) {
            Ok(_) => LaunchCheck::Ok,
            Err(check) => check,
        }
    }

    /// Starts the game; while a launch is in progress, that launch is returned instead. A game that
    /// fails its check gives a launch that has ended at once.
    pub fn play(&self, game: &Rc<Game>) -> Rc<Launch> {
        if let Some(launch) = self.current.get() {
            return launch;
        }
        let draft = match self.draft(game) {
            Ok(draft) => draft,
            Err(check) => {
                let reason = match check {
                    LaunchCheck::RomMissing { .. } => StartFailure::RomRejected,
                    LaunchCheck::NoSpace { needed, free } => {
                        StartFailure::NotLaunched(format!("{needed} bytes needed, {free} free"))
                    }
                    LaunchCheck::Ok
                    | LaunchCheck::FilesUnreachable
                    | LaunchCheck::FileMissing(_) => StartFailure::MediaUnreadable,
                };
                let outcome = LaunchOutcome::DidNotStart {
                    reason,
                    log: Rc::from(Vec::new()),
                };
                return Launch::new(game, None, LaunchPhase::Ended(outcome), self.this.clone());
            }
        };
        if !draft.pieces.is_empty() {
            self.cache.hold(&draft.key);
        }
        let phase = LaunchPhase::Preparing(Step::Unpacking, None);
        let launch = Launch::new(game, Some(draft), phase, self.this.clone());
        // A game may write to its disks: their checksums, which identify it, come first.
        match game.play_count() {
            0 => {
                let this = Rc::downgrade(&launch);
                self.metadata.hash(game, move || {
                    if let Some(launch) = this.upgrade()
                        && !launch.ended()
                    {
                        launch.unpack();
                    }
                });
            }
            _ => launch.unpack(),
        }
        self.current.set(Some(launch.clone()));
        launch
    }

    /// The launch in progress.
    pub fn current(&self) -> &Value<Option<Rc<Launch>>> {
        &self.current
    }

    pub fn whdload(&self) -> &Value<WhdloadState> {
        &self.whdload
    }

    /// Fetches WHDLoad in the background unless it is there or on its way.
    pub fn fetch_whdload(&self) {
        if matches!(
            self.whdload.get(),
            WhdloadState::Ready | WhdloadState::Fetching(_)
        ) {
            return;
        }
        self.whdload.set(WhdloadState::Fetching(None));
        let spec = JobSpec {
            kind: JobKind::WhdloadFetch,
            subject: JobSubject::Nothing,
            lane: Lane::Net("whdload.de".to_string()),
            priority: Priority::Normal,
            visible: true,
            can_pause: false,
            can_cancel: false,
        };
        let (this, that) = (self.this.clone(), self.this.clone());
        self.ctx.jobs.start(
            spec,
            Fetch(self.ctx.environment.emulator.clone()),
            move |progress| {
                if let Some(launcher) = this.upgrade() {
                    launcher.whdload.set(WhdloadState::Fetching(progress));
                }
            },
            move |end| {
                if let Some(launcher) = that.upgrade() {
                    launcher.whdload.set(match end {
                        JobEnd::Done(Ok(())) => WhdloadState::Ready,
                        JobEnd::Done(Err(failure)) => WhdloadState::Failed(failure),
                        JobEnd::Cancelled => WhdloadState::Missing,
                        JobEnd::Panicked(message) => {
                            WhdloadState::Failed(WhdloadFailure::DownloadFailed(message))
                        }
                    });
                }
            },
        );
    }

    /// Fetches WHDLoad when it is missing and one of the games needs it.
    fn fetch_for(&self, games: impl IntoIterator<Item = Rc<Game>>) {
        if self.whdload.get() == WhdloadState::Missing
            && games
                .into_iter()
                .any(|game| game.formats().contains(&Format::Whdload))
        {
            self.fetch_whdload();
        }
    }

    /// Works out the start of the game's chosen copy, or why it cannot start.
    fn draft(&self, game: &Rc<Game>) -> Result<Draft, LaunchCheck> {
        let ctx = &self.ctx;
        let variant = game
            .chosen()
            .filter(|variant| variant.availability() == Availability::Local)
            .ok_or(LaunchCheck::FilesUnreachable)?;
        let settings = variant.settings();
        let mut machine = settings.machine();
        if settings.origin(SettingKey::Video) == SettingOrigin::Default {
            machine.video = ctx.settings.emulation.video.value().get();
        }
        let roms = &ctx.roms;
        let Some(kickstart) = roms.best_for(&machine) else {
            let (needed, found) = roms.needed_and_found(&machine);
            return Err(LaunchCheck::RomMissing { needed, found });
        };

        let sources = ctx.library.sources().snapshot();
        let source = sources
            .iter()
            .find(|source| {
                source.id() == variant.source()
                    && !matches!(
                        source.state(),
                        SourceState::Offline | SourceState::Failed(_)
                    )
            })
            .ok_or(LaunchCheck::FilesUnreachable)?;
        let root = source.root().ok_or(LaunchCheck::FilesUnreachable)?;
        let media = variant.media();
        let files = media.files();
        let missing = (files.iter())
            .map(|file| root.join(file.path.as_str()))
            .find(|path| fs::metadata(path).is_err());
        if let Some(path) = missing {
            return Err(LaunchCheck::FileMissing(path));
        }

        // Amiberry opens disk images inside one ZIP, 7z or LHA by member path; the rows of
        // `architecture.md` 4.11 that it cannot open are unpacked into the cache.
        let unpack = media.needs_extraction();
        let whdload = matches!(media, Media::Whdload(_));
        // A WHDLoad install in a folder of an archive, or at its root, is unpacked as a folder.
        let folder = unpack
            && matches!(media, Media::Whdload(package) if package.packed == WhdloadPacking::Folder);
        let key = ExtractionCache::key(&files);
        let entry = self.cache.folder(&key);
        let mut pieces = Vec::new();
        let paths: Vec<PathBuf> = files
            .iter()
            .enumerate()
            .map(|(index, file)| {
                let path = root.join(file.path.as_str());
                let name = file.inner.last().map_or(file.path.name(), |member| {
                    member.rsplit('/').next().unwrap_or(member)
                });
                // Amiberry 8.5 autoloads only `.lha`; a `.lzh` is the same format.
                let stem = name
                    .rsplit_once('.')
                    .filter(|(_, extension)| whdload && extension.eq_ignore_ascii_case("lzh"))
                    .map(|(stem, _)| stem);
                match (file.inner.as_slice(), stem) {
                    ([], None) if !folder => path,
                    ([member], None) if !unpack => path.join(member),
                    _ => {
                        let name = match stem {
                            Some(stem) => format!("{stem}.lha"),
                            // The folder of an install at an archive's root is named after it.
                            None if folder && file.inner.is_empty() => name
                                .rsplit_once('.')
                                .map_or(name, |(stem, _)| stem)
                                .to_string(),
                            None => name.to_string(),
                        };
                        let target = entry.join(index.to_string()).join(name);
                        pieces.push(Piece {
                            file: path,
                            inner: file.inner.clone(),
                            size: file.size,
                            target: target.clone(),
                            read_only: matches!(media, Media::Floppies(_)),
                            tracks: matches!(media, Media::Cd(cd) if cd.image == CdFormat::Cue),
                            folder,
                        });
                        target
                    }
                }
            })
            .collect();

        let needed: u64 = pieces
            .iter()
            .filter(|piece| piece.unpacks())
            .map(|piece| piece.size)
            .sum();
        if needed > 0 && !self.cache.contains(&key) {
            // The cache's volume, if the platform lists it; the cache can give back all it holds.
            let volume = ctx
                .environment
                .platform
                .volumes()
                .into_iter()
                .filter(|volume| self.cache.root().starts_with(&volume.mount))
                .max_by_key(|volume| volume.mount.components().count());
            if let Some(volume) = volume {
                let free = volume.free + self.cache.size();
                if needed > free {
                    return Err(LaunchCheck::NoSpace { needed, free });
                }
            }
        }

        let chosen: Vec<Rc<KickstartRom>> = iter::once(kickstart)
            .chain(roms.extended_for(&machine))
            .collect();
        let plan_roms: Vec<PathBuf> = chosen.iter().map(|rom| rom.path.to_path_buf()).collect();
        // WHDLoad loads further Kickstarts itself, which WHDBooter links from Amiberry's ROM list; but
        // with Kickstart 2.05 there WHDBooter builds an A600, which the chosen Kickstart may not fit.
        let linked = if whdload {
            roms.list()
                .snapshot()
                .into_iter()
                .filter(|rom| {
                    rom.identity.kickstart.version != KickstartVersion::V2_05
                        || chosen.contains(rom)
                })
                .collect()
        } else {
            chosen
        };
        let amiberry = ctx.environment.paths.data.join("amiberry");
        let rom_folder = RomFolder {
            // Amiberry's own name: at its start it renames a folder `roms` in its home to `ROMs`.
            folder: amiberry.join("ROMs"),
            roms: linked.iter().map(|rom| rom.path.to_path_buf()).collect(),
            keys: linked
                .iter()
                .find(|rom| rom.encoded)
                .and_then(|rom| rom.path.parent().map(Path::to_path_buf)),
            fallback: plan_roms[0]
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_default(),
        };

        // On the stick when it can be written, else on the device.
        let data = &ctx.environment.paths.data;
        let base = match variant.source() {
            SourceId::Stick(_) if source.writable() => root.join(".arl"),
            SourceId::Stick(id) => data.join("sticks").join(id.to_string()),
            SourceId::Device | SourceId::Online(_) => data.clone(),
        };
        let saves = base.join("saves");
        let first = paths.first().cloned().unwrap_or_default();
        let media = match media {
            Media::Floppies(_) => LaunchMedia::Floppies {
                drives: paths.iter().take(1).cloned().collect(),
                swapper: if paths.len() > 1 { paths } else { Vec::new() },
            },
            Media::Whdload(_) => LaunchMedia::Whdload(first),
            Media::Cd(cd) => LaunchMedia::Cd {
                image: first,
                system: cd.system,
            },
            Media::HardFile(_) => LaunchMedia::HardFile(first),
        };
        Ok(Draft {
            plan: RefCell::new(LaunchPlan {
                game: *game.id(),
                variant: *variant.id(),
                machine,
                roms: plan_roms,
                rom_folder: rom_folder.folder.clone(),
                media,
                overrides: Vec::new(),
                saves: SaveFolders {
                    whdload: saves.join("whdload"),
                    states: saves.join("states"),
                    screenshots: saves.join("screenshots"),
                    configs: base.join("emulator").join("conf"),
                    disks: saves.join("disks"),
                },
                needs_whdload: whdload,
                amiga_drawer: self.drawer.clone().filter(|_| !whdload),
                pads: Vec::new(),
                controls: Vec::new(),
                screen: if ctx.environment.platform.capabilities().kiosk {
                    GameScreen::Kiosk
                } else if ctx.settings.screen.fullscreen.value().get() {
                    GameScreen::FullScreen
                } else {
                    GameScreen::Window
                },
            }),
            controllers: ControllerFiles::new(HostConfig::new(amiberry).controllers()),
            details: self.metadata.details(game),
            pieces,
            key,
            rom_folder,
        })
    }
}

/// What one start needs, worked out from the game before a file is touched.
struct Draft {
    /// Complete but for the ROM folder, which `Starting` sets.
    plan: RefCell<LaunchPlan>,
    /// What goes into the extraction cache under `key`.
    pieces: Vec<Piece>,
    key: String,
    rom_folder: RomFolder,
    /// Amiberry's controller folder, which gets ARL's gamepad mappings before the start.
    controllers: ControllerFiles,
    /// The game's controls go into the plan at the start; filled by then.
    details: Rc<Details>,
}

/// One start of a game.
pub struct Launch {
    game: Rc<Game>,
    phase: Value<LaunchPhase>,
    hints: Hints,
    /// None for a launch that failed its check.
    draft: Option<Draft>,
    launcher: Weak<Launcher>,
    /// The job of the step that runs now.
    job: RefCell<Option<Rc<Job>>>,
    /// Follows the WHDLoad state while the launch waits for it.
    waiting: RefCell<Option<Subscription>>,
    this: Weak<Launch>,
}

impl Launch {
    fn new(
        game: &Rc<Game>,
        draft: Option<Draft>,
        phase: LaunchPhase,
        launcher: Weak<Launcher>,
    ) -> Rc<Launch> {
        let disk_swap = draft
            .as_ref()
            .is_some_and(|draft| match &draft.plan.borrow().media {
                LaunchMedia::Floppies { drives, swapper } => swapper.len() > drives.len(),
                _ => false,
            });
        Rc::new_cyclic(|this| Launch {
            game: game.clone(),
            phase: Value::new(phase),
            // The chords of the controller files and the keys of the host configuration.
            hints: Hints {
                quit_chord: ControllerFiles::QUIT_CHORD,
                quit_key: HostConfig::QUIT_KEY,
                menu_key: HostConfig::MENU_KEY,
                disk_swap: disk_swap.then_some(ControllerFiles::DISK_CHORD),
            },
            draft,
            launcher,
            job: RefCell::new(None),
            waiting: RefCell::new(None),
            this: this.clone(),
        })
    }

    pub fn game(&self) -> &Rc<Game> {
        &self.game
    }

    pub fn phase(&self) -> &Value<LaunchPhase> {
        &self.phase
    }

    pub fn hints(&self) -> Hints {
        self.hints
    }

    /// Allowed while preparing and until the display is released.
    pub fn cancel(&self) {
        if !matches!(
            self.phase.get(),
            LaunchPhase::Preparing(..) | LaunchPhase::ReadyForDisplay
        ) {
            return;
        }
        if let Some(job) = self.job.take() {
            job.cancel();
        }
        self.end(LaunchOutcome::Cancelled);
    }

    /// The UI has given up the display; the emulator may start. `pads` are the names of the connected pads,
    /// which get the emulator's controller files.
    pub fn display_released(&self, pads: Vec<String>) {
        let (Some(draft), Some(launcher)) = (&self.draft, self.launcher.upgrade()) else {
            return;
        };
        if self.phase.get() != LaunchPhase::ReadyForDisplay {
            return;
        }
        self.phase.set(LaunchPhase::Running);
        let plan = LaunchPlan {
            pads,
            controls: draft.details.controls().snapshot(),
            ..draft.plan.borrow().clone()
        };
        let emulator = launcher.ctx.environment.emulator.clone();
        let this = self.this.clone();
        let job = launcher.ctx.jobs.start(
            self.spec(Lane::Emulator),
            Call(move || emulator.run(&emulator.command(&plan))),
            |_| {},
            move |end| {
                let Some(launch) = this.upgrade() else {
                    return;
                };
                launch.end(match end {
                    JobEnd::Done(RunOutcome::Normal { play_time }) => {
                        LaunchOutcome::Normal { play_time }
                    }
                    JobEnd::Done(RunOutcome::DidNotStart { reason, log }) => {
                        LaunchOutcome::DidNotStart {
                            reason,
                            log: log.into(),
                        }
                    }
                    JobEnd::Done(RunOutcome::Crashed { log }) => {
                        LaunchOutcome::Crashed { log: log.into() }
                    }
                    JobEnd::Cancelled => LaunchOutcome::Cancelled,
                    JobEnd::Panicked(message) => LaunchOutcome::Crashed {
                        log: Rc::from(vec![message]),
                    },
                });
            },
        );
        self.job.replace(Some(job));
    }

    /// Step `Unpacking`: what Amiberry cannot open where it lies goes into the extraction cache.
    fn unpack(&self) {
        let (Some(draft), Some(launcher)) = (&self.draft, self.launcher.upgrade()) else {
            return;
        };
        if draft.pieces.is_empty() {
            return self.get_whdload();
        }
        let task = Unpack {
            cache: launcher.cache.clone(),
            key: draft.key.clone(),
            pieces: draft.pieces.clone(),
        };
        let (this, that) = (self.this.clone(), self.this.clone());
        let job = launcher.ctx.jobs.start(
            // Not the source's disk lane: a scan holds that for minutes while the user waits.
            self.spec(Lane::Cpu),
            task,
            move |progress| {
                if let Some(launch) = this.upgrade()
                    && matches!(
                        launch.phase.get(),
                        LaunchPhase::Preparing(Step::Unpacking, _)
                    )
                {
                    launch
                        .phase
                        .set(LaunchPhase::Preparing(Step::Unpacking, Some(progress)));
                }
            },
            move |end| match that.upgrade() {
                Some(launch) if !launch.ended() => match end {
                    JobEnd::Done(Ok(())) => launch.get_whdload(),
                    JobEnd::Done(Err(error)) => launch.end(error.outcome()),
                    JobEnd::Cancelled => launch.end(LaunchOutcome::Cancelled),
                    JobEnd::Panicked(message) => launch.end(LaunchOutcome::not_launched(message)),
                },
                _ => {}
            },
        );
        self.job.replace(Some(job));
    }

    /// Step `GettingWhdload`: a WHDLoad start waits for WHDLoad, and fetches it if needed.
    fn get_whdload(&self) {
        let (Some(draft), Some(launcher)) = (&self.draft, self.launcher.upgrade()) else {
            return;
        };
        let whdload = launcher.whdload();
        let state = whdload.get();
        if !draft.plan.borrow().needs_whdload || state == WhdloadState::Ready {
            return self.start();
        }
        if matches!(state, WhdloadState::Missing | WhdloadState::Failed(_)) {
            launcher.fetch_whdload();
        }
        self.phase
            .set(LaunchPhase::Preparing(Step::GettingWhdload, None));
        let this = self.this.clone();
        let waiting = whdload.observe(move |state| {
            let Some(launch) = this.upgrade().filter(|launch| {
                matches!(
                    launch.phase.get(),
                    LaunchPhase::Preparing(Step::GettingWhdload, _)
                )
            }) else {
                return;
            };
            match state {
                WhdloadState::Ready => {
                    launch.waiting.take();
                    launch.start();
                }
                WhdloadState::Fetching(progress) => launch
                    .phase
                    .set(LaunchPhase::Preparing(Step::GettingWhdload, *progress)),
                WhdloadState::Unknown => {}
                // The check at the start found it missing.
                WhdloadState::Missing => {
                    if let Some(launcher) = launch.launcher.upgrade() {
                        launcher.fetch_whdload();
                    }
                }
                WhdloadState::Failed(failure) => launch.end(LaunchOutcome::DidNotStart {
                    reason: StartFailure::WhdloadMissing,
                    log: Rc::from(vec![failure.to_string()]),
                }),
            }
        });
        self.waiting.replace(Some(waiting));
    }

    /// Step `Starting`: links the ROMs into Amiberry's ROM folder and gives it the gamepad mappings, which
    /// Remap may have changed; then the display can go.
    fn start(&self) {
        let (Some(draft), Some(launcher)) = (&self.draft, self.launcher.upgrade()) else {
            return;
        };
        self.phase.set(LaunchPhase::Preparing(Step::Starting, None));
        let rom_folder = draft.rom_folder.clone();
        let controllers = draft.controllers.clone();
        let environment = &launcher.ctx.environment;
        let (bundled, user) = (
            environment.install.gamepad_mappings(),
            environment.user_mappings(),
        );
        let this = self.this.clone();
        let job = launcher.ctx.jobs.start(
            // Not the disk lane of the user's game folders, which their scan holds for minutes.
            self.spec(Lane::Cpu),
            Call(move || {
                // Without them a pad may have another name in the game and miss its controller file.
                if let Err(error) = controllers.set_mappings(&bundled, &user) {
                    log::warn!("the gamepad mappings cannot be given to Amiberry: {error}");
                }
                rom_folder.fill()
            }),
            |_| {},
            move |end| match this.upgrade() {
                Some(launch) if !launch.ended() => match end {
                    JobEnd::Done(folder) => {
                        if let Some(draft) = &launch.draft {
                            draft.plan.borrow_mut().rom_folder = folder;
                        }
                        launch.phase.set(LaunchPhase::ReadyForDisplay);
                    }
                    JobEnd::Cancelled => launch.end(LaunchOutcome::Cancelled),
                    JobEnd::Panicked(message) => launch.end(LaunchOutcome::not_launched(message)),
                },
                _ => {}
            },
        );
        self.job.replace(Some(job));
    }

    /// Ends the launch: play data, the cache, the launcher's current launch.
    fn end(&self, outcome: LaunchOutcome) {
        self.waiting.take();
        self.job.take();
        if let Some(launcher) = self.launcher.upgrade() {
            let ctx = &launcher.ctx;
            if matches!(
                outcome,
                LaunchOutcome::Normal { .. } | LaunchOutcome::Crashed { .. }
            ) {
                let game = &self.game;
                game.set_last_played(Some(Timestamp(ctx.environment.clock.now())));
                game.set_play_count(game.play_count() + 1);
                let row = game.row();
                ctx.db.write(move |db| db.set_games(&[row]));
            }
            if let Some(draft) = &self.draft {
                launcher.cache.release(&draft.key);
            }
            let cache = launcher.cache.clone();
            ctx.jobs.start(
                JobSpec::internal(Lane::Disk(SourceId::Device)),
                Call(move || cache.make_room(0)),
                |_| {},
                |_| {},
            );
            // Before the phase, so that a listener of the phase can start the game again.
            if launcher
                .current
                .get()
                .is_some_and(|current| std::ptr::eq(&*current, self))
            {
                launcher.current.set(None);
            }
        }
        self.phase.set(LaunchPhase::Ended(outcome));
    }

    fn ended(&self) -> bool {
        matches!(self.phase.get(), LaunchPhase::Ended(_))
    }

    /// The job of a step: the user waits for it.
    fn spec(&self, lane: Lane) -> JobSpec {
        JobSpec {
            kind: JobKind::Internal,
            subject: JobSubject::Game(*self.game.id()),
            lane,
            priority: Priority::Interactive,
            visible: false,
            can_pause: false,
            can_cancel: true,
        }
    }
}

impl PartialEq for Launch {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl fmt::Debug for Launch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Launch")
            .field("game", self.game.id())
            .field("phase", &self.phase.get())
            .finish()
    }
}

/// `amiberry --download-whdboot` and the like.
struct Fetch(Arc<dyn Emulator>);

impl Task for Fetch {
    /// Progress 0–1 where known.
    type Update = Option<f32>;
    type Done = Result<(), WhdloadFailure>;

    fn run(self: Box<Self>, ctx: &TaskContext<Option<f32>>) -> Result<(), WhdloadFailure> {
        self.0.fetch_whdload(&|progress| ctx.send(progress))
    }

    fn failure(done: &Result<(), WhdloadFailure>) -> Option<JobFailure> {
        done.as_ref().err().map(|failure| match failure {
            WhdloadFailure::Offline => JobFailure::Offline,
            WhdloadFailure::NotWritable(_) => JobFailure::ReadOnly,
            WhdloadFailure::DownloadFailed(text) => JobFailure::Failed(text.as_str().into()),
        })
    }
}

/// A symbolic link at `link` to `original`.
fn link(original: &Path, link: &Path) -> io::Result<()> {
    #[cfg(unix)]
    return std::os::unix::fs::symlink(original, link);
    #[cfg(windows)]
    return std::os::windows::fs::symlink_file(original, link);
    #[cfg(not(any(unix, windows)))]
    return Err(io::ErrorKind::Unsupported.into());
}

/// Whether a game can be started now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LaunchCheck {
    Ok,
    RomMissing {
        needed: Vec<Kickstart>,
        found: Vec<Kickstart>,
    },
    /// The chosen copy is not on a drive here: it is online, or its drive is not connected.
    FilesUnreachable,
    /// A file of the chosen copy is not where the library has it.
    FileMissing(PathBuf),
    NoSpace {
        needed: u64,
        free: u64,
    },
}

/// The phases of a launch; the UI follows them.
#[derive(Clone, Debug, PartialEq)]
pub enum LaunchPhase {
    /// Progress 0–1 where known; `cancel()` is allowed.
    Preparing(Step, Option<f32>),
    /// The UI releases the display and calls `display_released()`.
    ReadyForDisplay,
    Running,
    Ended(LaunchOutcome),
}

/// What preparing does now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Step {
    Unpacking,
    GettingWhdload,
    Starting,
}

/// How a launch ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LaunchOutcome {
    Normal {
        play_time: Duration,
    },
    DidNotStart {
        reason: StartFailure,
        log: Rc<[String]>,
    },
    Crashed {
        log: Rc<[String]>,
    },
    Cancelled,
}

impl LaunchOutcome {
    fn not_launched(technical: String) -> LaunchOutcome {
        LaunchOutcome::DidNotStart {
            reason: StartFailure::NotLaunched(technical),
            log: Rc::from(Vec::new()),
        }
    }
}

/// What the launch screen tells about quitting and swapping disks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hints {
    pub quit_chord: (PadButton, PadButton),
    /// Quits the emulator.
    pub quit_key: &'static str,
    /// Opens the emulator's menu, which has Quit.
    pub menu_key: &'static str,
    /// The chord for the next disk, when the game has more disks than drives.
    pub disk_swap: Option<(PadButton, PadButton)>,
}
