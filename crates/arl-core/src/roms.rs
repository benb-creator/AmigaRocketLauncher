use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::fs::{self, File};
use std::io::Read;
use std::iter;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::{Duration, Instant};

use arl_formats::{RomImage, RomTable};
use arl_model::{KickstartRom, RomRole, RomSet, Source, SourceId, SourceKind};
use arl_observable::{List, ListChange, Subscriptions, Value};
use arl_platform::Platform;

use crate::{
    Context, Job, JobEnd, JobKind, JobSpec, JobSubject, Lane, Notice, NoticeAction, NoticeKind,
    Priority, Task, TaskContext,
};

/// Searches the places for Kickstart ROMs and fills the `RomSet` (`architecture.md` 4.10). ROM
/// files are only read: never copied, moved or uploaded.
pub struct Roms {
    ctx: Context,
    table: RomTable,
    scanning: Value<bool>,
    /// The searches whose result is not in the set yet, by source: a number that tells the latest
    /// search of a source from earlier ones, and its job.
    searches: RefCell<HashMap<SourceId, (u64, Rc<Job>)>>,
    /// The quick look for ROMs below the game folders (`RomWalk`) while it runs, with its number.
    walk: RefCell<Option<(u64, Rc<Job>)>>,
    next: Cell<u64>,
    /// `check_again` waits for its searches, to point to the shop when nothing was found.
    asked: Cell<bool>,
    /// The licence notice for THEA1200 ROMs was given in this run.
    thea1200_told: Cell<bool>,
    this: Weak<Roms>,
    _subscriptions: Subscriptions,
}

impl Roms {
    /// Where the user can buy ROMs (Amiga Forever).
    pub const SHOP_ADDRESS: &'static str = "https://www.amigaforever.com/";
    /// The folder on a stick to copy ROMs to.
    pub const FOLDER_NAME: &'static str = "Kickstarts";

    /// Identifies ROMs by the table built into the program.
    pub fn new(ctx: &Context) -> Rc<Roms> {
        Roms::with_table(ctx, RomTable::standard())
    }

    /// Searches this device at once, each stick when it joins `Library::sources()`, this device
    /// again when the ROM folder of the settings changes; a stick that leaves takes its ROMs along.
    /// Without a ROM folder, the game folders are looked through for one when they change, so a
    /// ROM folder the user removed stays removed. On a desktop only the places the user chose are
    /// searched: the ROM folder, the game folders and the sticks in use.
    pub fn with_table(ctx: &Context, table: RomTable) -> Rc<Roms> {
        let roms = Rc::new_cyclic(|this: &Weak<Roms>| {
            let mut subscriptions = Subscriptions::default();
            subscriptions.add(ctx.library.sources().changed().subscribe({
                let this = this.clone();
                move |change| {
                    if let Some(roms) = this.upgrade() {
                        roms.sources_changed(change);
                    }
                }
            }));
            subscriptions.add(
                ctx.settings
                    .emulation
                    .rom_folder
                    .value()
                    .changed()
                    .subscribe({
                        let this = this.clone();
                        move |_| {
                            if let Some(roms) = this.upgrade() {
                                roms.search_device();
                            }
                        }
                    }),
            );
            subscriptions.add(
                (ctx.settings.library.device_folders.value().changed()).subscribe({
                    let this = this.clone();
                    move |_| {
                        if let Some(roms) = this.upgrade() {
                            roms.walk();
                        }
                    }
                }),
            );
            Roms {
                ctx: ctx.clone(),
                table,
                scanning: Value::new(false),
                searches: RefCell::new(HashMap::new()),
                walk: RefCell::new(None),
                next: Cell::new(0),
                asked: Cell::new(false),
                thea1200_told: Cell::new(false),
                this: this.clone(),
                _subscriptions: subscriptions,
            }
        });
        roms.search_all();
        roms
    }

    pub fn set(&self) -> &Rc<RomSet> {
        &self.ctx.roms
    }

    /// True while a search runs.
    pub fn scanning(&self) -> &Value<bool> {
        &self.scanning
    }

    /// Searches all places again; when no ROM at all is found, a notice points to the shop.
    pub fn check_again(&self) {
        self.asked.set(true);
        self.search_all();
    }

    fn search_all(&self) {
        self.search_device();
        for source in self.ctx.library.sources().snapshot() {
            self.search_stick(&source);
        }
    }

    /// Looks through the game folders for one with Kickstarts, shallow folders first; the first
    /// becomes the ROM folder, unless the user has chosen one meanwhile. Nothing to do with a ROM
    /// folder.
    fn walk(&self) {
        let settings = &self.ctx.settings;
        let roots = settings.library.device_folders.value().get().to_vec();
        if roots.is_empty() || settings.emulation.rom_folder.value().get().is_some() {
            return;
        }
        let spec = JobSpec {
            kind: JobKind::RomSearch,
            subject: JobSubject::Source(SourceId::Device),
            lane: Lane::Cpu,
            priority: Priority::Interactive,
            visible: false,
            can_pause: false,
            can_cancel: true,
        };
        let task = RomWalk {
            roots,
            table: self.table.clone(),
        };
        let number = self.next.get();
        self.next.set(number + 1);
        let this = self.this.clone();
        let job = self.ctx.jobs.start(
            spec,
            task,
            |()| {},
            move |end| {
                let Some(roms) = this.upgrade() else {
                    return;
                };
                let chosen = &roms.ctx.settings.emulation.rom_folder;
                if let (JobEnd::Done(Some(folder)), None) = (end, chosen.value().get()) {
                    log::info!("Kickstart ROMs in {}", folder.display());
                    chosen.set(Some(folder));
                }
                let mut walk = roms.walk.borrow_mut();
                if walk.as_ref().is_some_and(|(latest, _)| *latest == number) {
                    *walk = None;
                    drop(walk);
                    roms.update_scanning();
                }
            },
        );
        if let Some((_, earlier)) = self.walk.borrow_mut().replace((number, job)) {
            earlier.cancel();
        }
        self.scanning.set(true);
    }

    fn search_device(&self) {
        let environment = &self.ctx.environment;
        // A desktop uses only what the user chose (decision "Only the folders the user selected").
        let own = (environment.platform.capabilities().kiosk).then(|| {
            (
                environment.paths.data.join("roms"),
                environment.platform.clone(),
            )
        });
        self.search(
            SourceId::Device,
            Places::Device {
                own,
                chosen: self.ctx.settings.emulation.rom_folder.value().get(),
            },
        );
    }

    /// Only sticks have places; this device's are searched apart from its games source.
    fn search_stick(&self, source: &Source) {
        if let (SourceKind::Stick, Some(root)) = (source.kind(), source.root()) {
            self.search(source.id().clone(), Places::Stick(root));
        }
    }

    /// Starts a search of the source's places in place of one that runs.
    fn search(&self, source: SourceId, places: Places) {
        let number = self.next.get();
        self.next.set(number + 1);
        let spec = JobSpec {
            kind: JobKind::RomSearch,
            subject: JobSubject::Source(source.clone()),
            // Not the source's disk lane: a scan holds that for minutes, and a search reads a few
            // small files while the user may wait to play.
            lane: Lane::Cpu,
            priority: Priority::Interactive,
            visible: false,
            can_pause: false,
            can_cancel: true,
        };
        let task = RomSearch {
            source: source.clone(),
            places,
            table: self.table.clone(),
        };
        let (this, id) = (self.this.clone(), source.clone());
        let job = self.ctx.jobs.start(
            spec,
            task,
            |()| {},
            move |end| {
                let Some(roms) = this.upgrade() else {
                    return;
                };
                match end {
                    JobEnd::Done(found) => roms.searched(id, number, found),
                    JobEnd::Cancelled | JobEnd::Panicked(_) => roms.finish(&id, number),
                }
            },
        );
        let earlier = self.searches.borrow_mut().insert(source, (number, job));
        if let Some((_, job)) = earlier {
            job.cancel();
        }
        self.scanning.set(true);
    }

    /// Reads the ROMs the database knows of the source, to tell new ones, then fills the set.
    fn searched(&self, source: SourceId, number: u64, found: Vec<KickstartRom>) {
        if !self.is_latest(&source, number) {
            return;
        }
        let (this, id) = (self.this.clone(), source.clone());
        self.ctx.db.read(
            move |db| db.roms(&id),
            move |stored| {
                let Some(roms) = this.upgrade() else {
                    return;
                };
                if roms.is_latest(&source, number) {
                    let stored = stored.unwrap_or_else(|error| {
                        log::debug!("the stored ROMs are not known: {error}");
                        Vec::new()
                    });
                    roms.apply(&source, found, stored);
                    roms.finish(&source, number);
                }
            },
        );
    }

    /// Puts the ROMs found on a source into the set in place of its earlier ones, in the order of
    /// the places: sticks in the order of the sources, then this device. Tells of ROMs that are new
    /// to the source and stores the result.
    fn apply(&self, source: &SourceId, found: Vec<KickstartRom>, stored: Vec<KickstartRom>) {
        let list = self.ctx.roms.list();
        let sources = self.ctx.library.sources().snapshot();
        let before = list.snapshot();
        let new: Vec<&KickstartRom> = found
            .iter()
            .filter(|rom| {
                !before
                    .iter()
                    .any(|old| old.source == *source && old.identity == rom.identity)
                    && !stored.iter().any(|old| old.identity == rom.identity)
            })
            .collect();

        let rank = |rom: &KickstartRom| match &rom.source {
            SourceId::Device => sources.len(),
            id => sources
                .iter()
                .position(|other| other.id() == id)
                .unwrap_or(sources.len()),
        };
        let mut target: Vec<Rc<KickstartRom>> = before
            .iter()
            .filter(|rom| rom.source != *source)
            .cloned()
            .chain(found.iter().cloned().map(Rc::new))
            .collect();
        target.sort_by_key(|rom| rank(rom));
        for (at, rom) in before.iter().enumerate().rev() {
            if !target.contains(rom) {
                list.remove_at(at);
            }
        }
        for (at, rom) in target.iter().enumerate() {
            match list.position(rom) {
                Some(from) => list.move_to(from, at),
                None => list.insert(at, rom.clone()),
            }
        }

        let stick = sources
            .iter()
            .find(|other| other.id() == source && *other.kind() == SourceKind::Stick);
        let newest = new
            .iter()
            .filter(|rom| rom.identity.role != RomRole::Extended)
            .map(|rom| rom.identity.kickstart)
            .max_by_key(|kickstart| (kickstart.version, kickstart.revision));
        if let (Some(stick), Some(version)) = (stick, newest) {
            self.ctx.notices.emit(Notice {
                kind: NoticeKind::RomFound {
                    version,
                    source: stick.name(),
                },
                technical: None,
                actions: Vec::new(),
            });
        }
        if new.iter().any(|rom| rom.from_thea1200) && !self.thea1200_told.replace(true) {
            self.ctx.notices.emit(Notice {
                kind: NoticeKind::Thea1200Roms,
                technical: None,
                actions: Vec::new(),
            });
        }

        if found.len() != stored.len() || found.iter().any(|rom| !stored.contains(rom)) {
            let source = source.clone();
            self.ctx.db.write(move |db| db.set_roms(&source, &found));
        }
    }

    fn is_latest(&self, source: &SourceId, number: u64) -> bool {
        self.searches
            .borrow()
            .get(source)
            .is_some_and(|(latest, _)| *latest == number)
    }

    /// Ends the search, if it is the latest of its source.
    fn finish(&self, source: &SourceId, number: u64) {
        if self.is_latest(source, number) {
            self.searches.borrow_mut().remove(source);
            self.update_scanning();
        }
    }

    fn sources_changed(&self, change: &ListChange<Rc<Source>>) {
        match change {
            ListChange::Inserted { item, .. } => self.search_stick(item),
            ListChange::Removed { item, .. } if *item.id() != SourceId::Device => {
                self.remove_source(item.id())
            }
            ListChange::Reset => {
                let sources = self.ctx.library.sources().snapshot();
                let left: Vec<SourceId> = self
                    .ctx
                    .roms
                    .list()
                    .snapshot()
                    .iter()
                    .map(|rom| rom.source.clone())
                    .chain(self.searches.borrow().keys().cloned())
                    .filter(|id| {
                        *id != SourceId::Device && !sources.iter().any(|source| source.id() == id)
                    })
                    .collect();
                for id in &left {
                    self.remove_source(id);
                }
                for source in &sources {
                    self.search_stick(source);
                }
            }
            ListChange::Removed { .. } | ListChange::Moved { .. } | ListChange::Changed { .. } => {}
        }
    }

    /// Drops the search and the ROMs of a stick that left.
    fn remove_source(&self, source: &SourceId) {
        let search = self.searches.borrow_mut().remove(source);
        if let Some((_, job)) = search {
            job.cancel();
        }
        let list = self.ctx.roms.list();
        for (at, rom) in list.snapshot().iter().enumerate().rev() {
            if rom.source == *source {
                list.remove_at(at);
            }
        }
        self.update_scanning();
    }

    /// `scanning` follows the searches; when those of `check_again` end without any ROM, a notice
    /// offers to get ROMs (the dialog with the shop).
    fn update_scanning(&self) {
        let scanning = !self.searches.borrow().is_empty() || self.walk.borrow().is_some();
        self.scanning.set(scanning);
        if !scanning && self.asked.replace(false) && self.ctx.roms.list().is_empty() {
            self.ctx.notices.emit(Notice {
                kind: NoticeKind::Other {
                    what: "Kickstart ROM".into(),
                },
                technical: None,
                actions: vec![NoticeAction::GetRoms],
            });
        }
    }
}

/// Where a search looks.
enum Places {
    /// The root of a stick.
    Stick(Arc<Path>),
    /// On a kiosk, `<data>/roms` and the platform's ROM folders (Amiga Forever, Amiberry); the
    /// folder of the settings or the first folder below it with Kickstarts.
    Device {
        own: Option<(PathBuf, Arc<dyn Platform>)>,
        chosen: Option<PathBuf>,
    },
}

/// Reads and identifies the ROM files of a source's places (Command); the files are only read.
struct RomSearch {
    source: SourceId,
    places: Places,
    table: RomTable,
}

impl RomSearch {
    /// The folders in the order of `architecture.md` 4.10 but the chosen one, each with whether it
    /// is a THEA1200 stick's. Folders below them are not searched.
    fn folders(&self) -> Vec<(PathBuf, bool)> {
        match &self.places {
            Places::Stick(root) => {
                let folders: [(&[&str], bool); 4] = [
                    (&[Roms::FOLDER_NAME], false),
                    (&[], false),
                    (&["THEA1200", Roms::FOLDER_NAME], true),
                    (&["roms"], false),
                ];
                folders
                    .into_iter()
                    .filter_map(|(names, thea1200)| {
                        // Names without case: FAT ignores it, a stick formatted with ext4 keeps it.
                        let folder =
                            names.iter().try_fold(root.to_path_buf(), |folder, name| {
                                let exact = folder.join(name);
                                if exact.is_dir() {
                                    return Some(exact);
                                }
                                fs::read_dir(&folder)
                                    .ok()?
                                    .flatten()
                                    .map(|entry| entry.path())
                                    .find(|path| {
                                        path.file_name()
                                            .is_some_and(|other| other.eq_ignore_ascii_case(name))
                                            && path.is_dir()
                                    })
                            })?;
                        Some((folder, thea1200))
                    })
                    .collect()
            }
            Places::Device { own: None, .. } => Vec::new(),
            Places::Device {
                own: Some((roms, platform)),
                ..
            } => {
                let mut folders: Vec<(PathBuf, bool)> = Vec::new();
                for folder in iter::once(roms.clone()).chain(platform.rom_folders()) {
                    if !folders.iter().any(|(known, _)| *known == folder) {
                        folders.push((folder, false));
                    }
                }
                folders
            }
        }
    }
}

impl RomSearch {
    /// The Kickstart ROMs among the files of one folder; those found so far when the task is
    /// cancelled.
    fn identify(
        table: &RomTable,
        source: &SourceId,
        mut files: Vec<PathBuf>,
        from_thea1200: bool,
        ctx: &TaskContext<()>,
    ) -> Vec<KickstartRom> {
        files.sort();
        // Amiga Forever's key for encoded ROMs lies beside them.
        let key = files
            .iter()
            .find(|file| {
                file.file_name()
                    .is_some_and(|name| name.eq_ignore_ascii_case("rom.key"))
            })
            .and_then(|file| fs::read(file).ok());
        let mut roms = Vec::new();
        for path in files {
            if ctx.checkpoint().is_err() {
                break;
            }
            let Ok(mut file) = File::open(&path) else {
                continue;
            };
            let size = match file.metadata() {
                Ok(metadata) if metadata.is_file() => metadata.len(),
                _ => continue,
            };
            // The head tells a ROM; only ROMs are read whole.
            let mut content = Vec::new();
            if (&mut file).take(16).read_to_end(&mut content).is_err()
                || !RomImage::fits(&content, size)
                || file.read_to_end(&mut content).is_err()
            {
                continue;
            }
            let image = RomImage::new(&content, key.as_deref());
            match image.and_then(|image| Ok((table.identify(&image)?, image.encoded))) {
                Ok((identity, encoded)) => roms.push(KickstartRom {
                    identity,
                    source: source.clone(),
                    path: path.into(),
                    encoded,
                    from_thea1200,
                }),
                Err(error) => log::info!("{}: {error}", path.display()),
            }
        }
        roms
    }
}

impl Task for RomSearch {
    type Update = ();
    type Done = Vec<KickstartRom>;

    fn run(self: Box<Self>, ctx: &TaskContext<()>) -> Vec<KickstartRom> {
        let mut roms = Vec::new();
        let folders = self.folders();
        for (folder, from_thea1200) in &folders {
            if ctx.checkpoint().is_err() {
                break;
            }
            let Ok(entries) = fs::read_dir(folder) else {
                continue;
            };
            let files = entries.flatten().map(|entry| entry.path()).collect();
            let found = Self::identify(&self.table, &self.source, files, *from_thea1200, ctx);
            roms.extend(found);
        }
        // The folder the user chose may hold the ROMs in a folder below it, as Amiga Forever's
        // folder holds `rom` (`Shared/rom` on Windows).
        if let Places::Device {
            chosen: Some(chosen),
            ..
        } = &self.places
            && !folders.iter().any(|(folder, _)| folder == chosen)
        {
            let walk = RomWalk {
                roots: vec![chosen.clone()],
                table: self.table.clone(),
            };
            roms.extend(walk.first(ctx).map_or_else(Vec::new, |(_, found)| found));
        }
        roms
    }
}

/// A quick look for the folder of the user's Kickstarts below the game folders, which often hold
/// them: breadth first, so shallow folders come first; within a few levels, folders and seconds.
/// Hidden folders, links to folders and archives are left out.
struct RomWalk {
    roots: Vec<PathBuf>,
    table: RomTable,
}

impl RomWalk {
    /// The first folder with a Kickstart ROM, and the ROMs in it.
    fn first(&self, ctx: &TaskContext<()>) -> Option<(PathBuf, Vec<KickstartRom>)> {
        const DEPTH: usize = 4;
        const FOLDERS: usize = 2000;
        const TIME: Duration = Duration::from_millis(1500);
        let start = Instant::now();
        let mut queue: VecDeque<(PathBuf, usize)> =
            self.roots.iter().map(|root| (root.clone(), 0)).collect();
        let mut seen = 0;
        while let Some((folder, depth)) = queue.pop_front() {
            if seen == FOLDERS || start.elapsed() > TIME || ctx.checkpoint().is_err() {
                break;
            }
            seen += 1;
            let Ok(entries) = fs::read_dir(&folder) else {
                continue;
            };
            let (mut folders, mut files) = (Vec::new(), Vec::new());
            for entry in entries.flatten() {
                let hidden = entry.file_name().to_string_lossy().starts_with('.');
                match entry.file_type() {
                    Ok(kind) if kind.is_dir() => {
                        if !hidden && depth < DEPTH {
                            folders.push(entry.path());
                        }
                    }
                    _ => files.push(entry.path()),
                }
            }
            let roms = RomSearch::identify(&self.table, &SourceId::Device, files, false, ctx);
            if roms
                .iter()
                .any(|rom| rom.identity.role == RomRole::Kickstart)
            {
                return Some((folder, roms));
            }
            folders.sort();
            queue.extend(folders.into_iter().map(|folder| (folder, depth + 1)));
        }
        None
    }
}

impl Task for RomWalk {
    type Update = ();
    type Done = Option<PathBuf>;

    fn run(self: Box<Self>, ctx: &TaskContext<()>) -> Option<PathBuf> {
        self.first(ctx).map(|(folder, _)| folder)
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use arl_model::{
        AmigaModel, Kickstart, KickstartVersion, MachineProfile, RomIdentity, StickId,
    };
    use arl_observable::Subscription;
    use arl_platform::{Capabilities, FakePlatform};
    use arl_testkit::{RomBuilder, RomKey, StickTree};

    use super::*;
    use crate::Environment;
    use crate::context::TestHome;

    /// A generated ROM file and the identity the test table gives it.
    struct TestRom {
        file: Vec<u8>,
        identity: RomIdentity,
    }

    /// ROMs of 1.2, 1.3, 2.04, 2.05, 3.0, 3.1 (A600) and 3.1 (A1200).
    fn test_roms() -> [TestRom; 7] {
        use AmigaModel::{A500, A500Plus, A600, A1200};
        use KickstartVersion::{V1_2, V1_3, V2_04, V2_05, V3_0, V3_1};
        [
            (V1_2, (33, 180), A500),
            (V1_3, (34, 5), A500),
            (V2_04, (37, 175), A500Plus),
            (V2_05, (37, 350), A600),
            (V3_0, (39, 106), A1200),
            (V3_1, (40, 63), A600),
            (V3_1, (40, 68), A1200),
        ]
        .map(|(version, revision, model)| {
            let builder = RomBuilder::new(revision.0, revision.1);
            let file = if revision.0 < 36 {
                builder.small()
            } else {
                builder
            }
            .build();
            let image = RomImage::new(&file, None).unwrap();
            TestRom {
                identity: RomIdentity {
                    kickstart: Kickstart { version, revision },
                    models: vec![model],
                    role: RomRole::Kickstart,
                    crc32: image.crc32,
                    sha1: image.sha1,
                },
                file,
            }
        })
    }

    fn table(roms: &[TestRom]) -> RomTable {
        RomTable::new(roms.iter().map(|rom| rom.identity.clone()).collect())
    }

    /// A context on a kiosk's fake platform whose ROM folders are `rom_folders` below the home,
    /// with a database in memory.
    fn context(home: &TestHome, rom_folders: &[&str]) -> Context {
        let platform = Arc::new(FakePlatform::new(home.path()));
        platform.set_capabilities(Capabilities {
            kiosk: true,
            ..platform.capabilities()
        });
        platform.set_rom_folders(
            rom_folders
                .iter()
                .map(|folder| home.path().join(folder))
                .collect(),
        );
        let ctx = Context::new(Environment {
            platform,
            ..Environment::for_tests(home.path())
        });
        ctx.db
            .open(None, |opened| opened.expect("a database in memory"));
        ctx
    }

    /// Pumps until no search runs; fails after five seconds.
    fn settle(ctx: &Context, roms: &Roms) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while roms.scanning().get() {
            assert!(Instant::now() < deadline, "the search did not end");
            ctx.jobs.wait(Some(Duration::from_millis(10)));
            ctx.jobs.pump(Duration::from_secs(1));
        }
    }

    fn insert(ctx: &Context, stick: &StickTree, n: u8, name: &str) -> SourceId {
        let id = SourceId::Stick(StickId([n; 16]));
        ctx.library.sources().push(Source::new(
            id.clone(),
            SourceKind::Stick,
            name.into(),
            Some(stick.root().into()),
            None,
        ));
        id
    }

    fn paths(ctx: &Context) -> Vec<PathBuf> {
        ctx.roms
            .list()
            .snapshot()
            .iter()
            .map(|rom| rom.path.to_path_buf())
            .collect()
    }

    fn heard(ctx: &Context) -> (Rc<RefCell<Vec<Notice>>>, Subscription) {
        let notices = Rc::new(RefCell::new(Vec::new()));
        let subscription = ctx.notices.events().subscribe({
            let notices = notices.clone();
            move |notice: &Notice| notices.borrow_mut().push(notice.clone())
        });
        (notices, subscription)
    }

    #[test]
    fn a_desktop_searches_only_the_rom_folder_the_user_chose() {
        let [.., ks30, _, ks31] = test_roms();
        let home = TestHome::new("roms-desktop");
        let files = StickTree::at(home.path());
        files.add_file("data/roms/kick39106.A1200", &ks30.file);
        files.add_file("Amiberry/ROMs/kick39106.A1200", &ks30.file);
        files.add_file("mine/kick40068.A1200", &ks31.file);
        let platform = Arc::new(FakePlatform::new(home.path()));
        platform.set_rom_folders(vec![home.path().join("Amiberry/ROMs")]);
        let ctx = Context::new(Environment {
            platform,
            ..Environment::for_tests(home.path())
        });
        ctx.db
            .open(None, |opened| opened.expect("a database in memory"));
        let roms = Roms::with_table(&ctx, table(&test_roms()));
        settle(&ctx, &roms);
        assert!(
            ctx.roms.list().is_empty(),
            "nothing the user did not choose"
        );
        let mine = home.path().join("mine");
        ctx.settings.emulation.rom_folder.set(Some(mine));
        settle(&ctx, &roms);
        assert_eq!(paths(&ctx), [files.path("mine/kick40068.A1200")]);
    }

    #[test]
    fn the_game_folders_are_looked_through_for_kickstarts_shallow_first() {
        let [_, ks13, _, _, _, _, ks31] = test_roms();
        let home = TestHome::new("roms-walk");
        let files = StickTree::at(home.path());
        files.add_file("Amiga/Games/Agony.adf", &[0; 1024]);
        // A hidden folder and a deeper one come later, though they sort first.
        files.add_file("Amiga/.cache/kick34005.A500", &ks13.file);
        files.add_file("Amiga/Games/A/Old/kick34005.A500", &ks13.file);
        files.add_file("Amiga/ROMs/kick40068.A1200", &ks31.file);
        let ctx = context(&home, &[]);
        let roms = Roms::with_table(&ctx, table(&test_roms()));
        settle(&ctx, &roms);
        assert!(ctx.roms.list().is_empty());
        ctx.settings
            .library
            .add_folders([home.path().join("Amiga")]);
        assert!(roms.scanning().get(), "looking");
        settle(&ctx, &roms);
        let folder = ctx.settings.emulation.rom_folder.value().get();
        assert_eq!(folder, Some(home.path().join("Amiga/ROMs")));
        assert_eq!(paths(&ctx), [files.path("Amiga/ROMs/kick40068.A1200")]);
    }

    #[test]
    fn a_rom_folder_the_user_chose_is_kept() {
        let [.., ks31] = test_roms();
        let home = TestHome::new("roms-walk-chosen");
        let files = StickTree::at(home.path());
        files.add_file("Amiga/ROMs/kick40068.A1200", &ks31.file);
        let ctx = context(&home, &[]);
        let roms = Roms::with_table(&ctx, table(&test_roms()));
        settle(&ctx, &roms);
        // Chosen while the look through the game folders runs.
        ctx.settings
            .library
            .add_folders([home.path().join("Amiga")]);
        let mine = Some(home.path().join("mine"));
        ctx.settings.emulation.rom_folder.set(mine.clone());
        settle(&ctx, &roms);
        assert_eq!(ctx.settings.emulation.rom_folder.value().get(), mine);
        assert!(ctx.roms.list().is_empty());
    }

    #[test]
    fn found_on_sticks_and_device_in_the_order_of_the_places() {
        let [ks12, ks13, ks204, ks205, ks30, ks31_a600, ks31_a1200] = test_roms();
        let home = TestHome::new("roms-order");
        let device = StickTree::at(home.path());
        device.add_file("data/roms/kick37175.A500", &ks204.file);
        device.add_file("amiberry/roms/kick37350.A600", &ks205.file);
        device.add_file("mine/kick39106.A1200", &ks30.file);
        let ctx = context(&home, &["amiberry/roms", "data/roms"]);
        ctx.settings
            .emulation
            .rom_folder
            .set(Some(home.path().join("mine")));
        let roms = Roms::with_table(&ctx, table(&test_roms()));
        assert!(roms.scanning().get());
        settle(&ctx, &roms);
        let on_device = [
            device.path("data/roms/kick37175.A500"),
            device.path("amiberry/roms/kick37350.A600"),
            device.path("mine/kick39106.A1200"),
        ];
        assert_eq!(paths(&ctx), on_device);

        let stick = StickTree::new();
        stick.add_file("Kickstarts/kick40068.A1200", &ks31_a1200.file);
        stick.add_file("kick34005.A500", &ks13.file);
        stick.add_file("thea1200/KickStarts/kick40063.A600", &ks31_a600.file);
        stick.add_file("roms/kick33180.A500", &ks12.file);
        // Not ROMs, ROMs of no known Kickstart, and folders below the places.
        stick.add_file("readme.txt", b"Kickstarts go to Kickstarts/");
        stick.add_file("Kickstarts/blank.rom", &vec![0; 524_288]);
        stick.add_file(
            "Kickstarts/other.rom",
            &RomBuilder::new(40, 68).seed(9).build(),
        );
        stick.add_file("Kickstarts/old/kick39106.A1200", &ks30.file);
        let first = insert(&ctx, &stick, 1, "GAMES-1");
        let other = StickTree::new();
        other.add_file("amiga-os-130.rom", &ks13.file);
        insert(&ctx, &other, 2, "GAMES-2");
        settle(&ctx, &roms);

        let on_sticks = [
            stick.path("Kickstarts/kick40068.A1200"),
            stick.path("kick34005.A500"),
            stick.path("thea1200/KickStarts/kick40063.A600"),
            stick.path("roms/kick33180.A500"),
            other.path("amiga-os-130.rom"),
        ];
        assert_eq!(paths(&ctx), [&on_sticks[..], &on_device[..]].concat());
        let list = ctx.roms.list().snapshot();
        let identities: Vec<&RomIdentity> = list.iter().map(|rom| &rom.identity).collect();
        assert_eq!(
            identities,
            [
                &ks31_a1200,
                &ks13,
                &ks31_a600,
                &ks12,
                &ks13,
                &ks204,
                &ks205,
                &ks30
            ]
            .map(|rom| &rom.identity)
        );
        let thea1200: Vec<bool> = list.iter().map(|rom| rom.from_thea1200).collect();
        assert_eq!(
            thea1200,
            [false, false, true, false, false, false, false, false]
        );
        assert!(list[..4].iter().all(|rom| rom.source == first));
        assert!(list[5..].iter().all(|rom| rom.source == SourceId::Device));
        assert!(list.iter().all(|rom| !rom.encoded));
        let best = ctx.roms.best_for(&MachineProfile::A1200.machine()).unwrap();
        assert_eq!(*best.path, stick.path("Kickstarts/kick40068.A1200"));

        // A search again changes nothing.
        let changes = Rc::new(Cell::new(0));
        let _counting = ctx.roms.list().changed().subscribe({
            let changes = changes.clone();
            move |_| changes.set(changes.get() + 1)
        });
        roms.check_again();
        settle(&ctx, &roms);
        assert_eq!(changes.get(), 0);
    }

    #[test]
    fn encoded_files_are_read_with_the_key_beside_them() {
        let [_, ks13, _, _, ks30, _, ks31_a1200] = test_roms();
        let key = RomKey::generated(5);
        let home = TestHome::new("roms-encoded");
        let device = StickTree::at(home.path());
        device.add_file("data/roms/rom.key", key.bytes());
        device.add_file("data/roms/amiga-os-300-a1200.rom", &key.encode(&ks30.file));
        let stick = StickTree::new();
        stick.add_file("Kickstarts/rom.key", key.bytes());
        stick.add_file(
            "Kickstarts/amiga-os-310-a1200.rom",
            &key.encode(&ks31_a1200.file),
        );
        // No key beside it, and one in another place does not count.
        stick.add_file("roms/amiga-os-130.rom", &key.encode(&ks13.file));

        let ctx = context(&home, &[]);
        let roms = Roms::with_table(&ctx, table(&test_roms()));
        insert(&ctx, &stick, 1, "GAMES-1");
        settle(&ctx, &roms);

        let list = ctx.roms.list().snapshot();
        assert_eq!(
            paths(&ctx),
            [
                stick.path("Kickstarts/amiga-os-310-a1200.rom"),
                device.path("data/roms/amiga-os-300-a1200.rom"),
            ]
        );
        assert!(list.iter().all(|rom| rom.encoded));
        assert_eq!(list[0].identity, ks31_a1200.identity);
        assert_eq!(list[1].identity, ks30.identity);
        // The files stay as they are; Amiberry gets them with their key.
        assert_eq!(
            fs::read(stick.path("Kickstarts/amiga-os-310-a1200.rom")).unwrap(),
            key.encode(&ks31_a1200.file)
        );
    }

    #[test]
    fn a_removed_stick_takes_its_roms_along() {
        let [_, ks13, _, _, ks30, _, ks31_a1200] = test_roms();
        let home = TestHome::new("roms-removed");
        StickTree::at(home.path()).add_file("data/roms/kick34005.A500", &ks13.file);
        let first = StickTree::new();
        first.add_file("Kickstarts/kick40068.A1200", &ks31_a1200.file);
        let second = StickTree::new();
        second.add_file("Kickstarts/kick39106.A1200", &ks30.file);

        let ctx = context(&home, &[]);
        let roms = Roms::with_table(&ctx, table(&test_roms()));
        let one = insert(&ctx, &first, 1, "GAMES-1");
        let two = insert(&ctx, &second, 2, "GAMES-2");
        settle(&ctx, &roms);
        let a1200 = MachineProfile::A1200.machine();
        assert_eq!(ctx.roms.list().len(), 3);
        assert!(ctx.roms.best_for(&a1200).is_some());

        ctx.library.remove_source(&one);
        let sources: Vec<SourceId> = ctx
            .roms
            .list()
            .snapshot()
            .iter()
            .map(|rom| rom.source.clone())
            .collect();
        assert_eq!(sources, [two.clone(), SourceId::Device]);
        assert_eq!(ctx.roms.best_for(&a1200), None);

        // Removed while its search runs: nothing of it arrives.
        insert(&ctx, &first, 1, "GAMES-1");
        assert!(roms.scanning().get());
        ctx.library.remove_source(&one);
        assert!(!roms.scanning().get());
        for _ in 0..5 {
            ctx.jobs.wait(Some(Duration::from_millis(20)));
            ctx.jobs.pump(Duration::from_secs(1));
        }
        assert!(
            ctx.roms
                .list()
                .snapshot()
                .iter()
                .all(|rom| rom.source != one)
        );
        assert_eq!(ctx.roms.list().len(), 2);

        // The whole list replaced: a stick that left takes its ROMs along, the other stays.
        insert(&ctx, &first, 1, "GAMES-1");
        settle(&ctx, &roms);
        assert_eq!(ctx.roms.list().len(), 3);
        let kept: Vec<Rc<Source>> = ctx
            .library
            .sources()
            .snapshot()
            .into_iter()
            .filter(|source| *source.id() == two)
            .collect();
        ctx.library.sources().replace_all(kept);
        settle(&ctx, &roms);
        let sources: Vec<SourceId> = ctx
            .roms
            .list()
            .snapshot()
            .iter()
            .map(|rom| rom.source.clone())
            .collect();
        assert_eq!(sources, [two, SourceId::Device]);
    }

    #[test]
    fn the_thea1200_notice_comes_once() {
        let [_, ks13, _, _, _, ks31_a600, ks31_a1200] = test_roms();
        let home = TestHome::new("roms-thea1200");
        let first = StickTree::new();
        first.add_file("THEA1200/Kickstarts/kick34005.A500", &ks13.file);
        first.add_file("THEA1200/Kickstarts/kick40068.A1200", &ks31_a1200.file);
        let second = StickTree::new();
        second.add_file("THEA1200/Kickstarts/kick40063.A600", &ks31_a600.file);

        let ctx = context(&home, &[]);
        let (notices, _heard) = heard(&ctx);
        let roms = Roms::with_table(&ctx, table(&test_roms()));
        let one = insert(&ctx, &first, 1, "THEA1200");
        settle(&ctx, &roms);
        let thea1200 = || {
            notices
                .borrow()
                .iter()
                .filter(|notice| matches!(notice.kind, NoticeKind::Thea1200Roms))
                .count()
        };
        assert_eq!(thea1200(), 1);
        assert!(
            ctx.roms
                .list()
                .snapshot()
                .iter()
                .all(|rom| rom.from_thea1200)
        );

        roms.check_again();
        settle(&ctx, &roms);
        ctx.library.remove_source(&one);
        insert(&ctx, &first, 1, "THEA1200");
        settle(&ctx, &roms);
        insert(&ctx, &second, 2, "GAMES-2");
        settle(&ctx, &roms);
        assert_eq!(ctx.roms.list().len(), 3);
        assert_eq!(thea1200(), 1);
    }

    #[test]
    fn a_stick_tells_of_its_new_roms_only() {
        let [_, ks13, _, _, ks30, _, ks31_a1200] = test_roms();
        let home = TestHome::new("roms-found");
        StickTree::at(home.path()).add_file("data/roms/kick39106.A1200", &ks30.file);
        let stick = StickTree::new();
        stick.add_file("Kickstarts/kick34005.A500", &ks13.file);
        stick.add_file("Kickstarts/kick40068.A1200", &ks31_a1200.file);

        let ctx = context(&home, &[]);
        let (notices, _heard) = heard(&ctx);
        let roms = Roms::with_table(&ctx, table(&test_roms()));
        let id = insert(&ctx, &stick, 1, "GAMES-1");
        settle(&ctx, &roms);
        let found = || -> Vec<(Kickstart, Arc<str>)> {
            notices
                .borrow()
                .iter()
                .filter_map(|notice| match &notice.kind {
                    NoticeKind::RomFound { version, source } => Some((*version, source.clone())),
                    _ => None,
                })
                .collect()
        };
        // One notice per stick, with the newest Kickstart; none for this device.
        assert_eq!(found(), [(ks31_a1200.identity.kickstart, "GAMES-1".into())]);

        ctx.library.remove_source(&id);
        insert(&ctx, &stick, 1, "GAMES-1");
        settle(&ctx, &roms);
        roms.check_again();
        settle(&ctx, &roms);
        assert_eq!(found().len(), 1);

        stick.remove("Kickstarts/kick40068.A1200");
        stick.add_file("roms/kick39106.A1200", &ks30.file);
        roms.check_again();
        settle(&ctx, &roms);
        assert_eq!(found()[1..], [(ks30.identity.kickstart, "GAMES-1".into())]);
        assert_eq!(
            paths(&ctx),
            [
                stick.path("Kickstarts/kick34005.A500"),
                stick.path("roms/kick39106.A1200"),
                home.path().join("data/roms/kick39106.A1200"),
            ]
        );
    }

    #[test]
    fn check_again_without_any_rom_points_to_the_shop() {
        let [_, ks13, _, _, ks30, _, _] = test_roms();
        let home = TestHome::new("roms-none");
        let ctx = context(&home, &[]);
        let (notices, _heard) = heard(&ctx);
        let roms = Roms::with_table(&ctx, table(&test_roms()));
        settle(&ctx, &roms);
        assert!(ctx.roms.list().is_empty());
        assert!(notices.borrow().is_empty(), "not at start");

        roms.check_again();
        settle(&ctx, &roms);
        let get_roms = || {
            notices
                .borrow()
                .iter()
                .filter(|notice| {
                    matches!(notice.actions[..], [NoticeAction::GetRoms])
                        && matches!(notice.kind, NoticeKind::Other { .. })
                })
                .count()
        };
        assert_eq!(get_roms(), 1);

        StickTree::at(home.path()).add_file("data/roms/kick34005.A500", &ks13.file);
        roms.check_again();
        settle(&ctx, &roms);
        assert_eq!(get_roms(), 1);
        assert_eq!(ctx.roms.list().len(), 1);

        // A folder set in the settings is searched at once.
        let mine = StickTree::new();
        mine.add_file("kick39106.A1200", &ks30.file);
        ctx.settings
            .emulation
            .rom_folder
            .set(Some(mine.root().to_path_buf()));
        assert!(roms.scanning().get());
        settle(&ctx, &roms);
        assert_eq!(
            paths(&ctx),
            [
                home.path().join("data/roms/kick34005.A500"),
                mine.path("kick39106.A1200"),
            ]
        );
        assert_eq!(get_roms(), 1);
    }

    /// The user's own Amiga Forever ROMs with the standard table, read in place when the folder
    /// exists (`ARL_ROMS` names another one); skipped elsewhere.
    #[test]
    fn real_encoded_roms_when_present() {
        let folder = std::env::var_os("ARL_ROMS")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/workspace/arl-roms"));
        let Some(name) = folder.to_str().filter(|_| folder.join("rom.key").is_file()) else {
            return;
        };
        let home = TestHome::new("roms-real");
        let ctx = context(&home, &[name]);
        let roms = Roms::new(&ctx);
        settle(&ctx, &roms);
        let list = ctx.roms.list().snapshot();
        assert!(!list.is_empty());
        assert!(
            list.iter()
                .all(|rom| rom.encoded && rom.path.starts_with(&folder))
        );
        for (profile, file) in [
            (MachineProfile::A500, "amiga-os-130.rom"),
            (MachineProfile::A1200, "amiga-os-310-a1200.rom"),
        ] {
            if folder.join(file).is_file() {
                let best = ctx.roms.best_for(&profile.machine()).expect(file);
                assert_eq!(*best.path, folder.join(file));
            }
        }
    }

    #[test]
    fn an_amiga_forever_folder_yields_its_kickstarts_among_other_files() {
        let [.., ks31] = test_roms();
        let key = RomKey::generated(9);
        let home = TestHome::new("roms-forever");
        let files = StickTree::at(home.path());
        let rom =
            |name: &str, content: &[u8]| files.add_file(&format!("Forever/rom/{name}"), content);
        rom("rom.key", key.bytes());
        rom("amiga-os-310-a1200.rom", &key.encode(&ks31.file));
        // Missing from the table: known by the header.
        let ks11 = RomBuilder::new(31, 34).small().exec().build();
        rom("amiga-os-110-pal.rom", &key.encode(&ks11));
        rom(
            "amiga-os-3x0-a1200.rom",
            &key.encode(&RomBuilder::new(45, 66).exec().build()),
        );
        // A pre-release, an extended ROM, boot and expansion ROMs, AROS, random and broken files.
        rom(
            "amiga-os-320-walker.rom",
            &key.encode(&RomBuilder::new(43, 1).exec().build()),
        );
        rom(
            "amiga-os-310-cd32-ext.rom",
            &key.encode(&RomBuilder::new(40, 60).build()),
        );
        rom("amiga-boot-a1000.rom", &key.encode(&ks11[..8192]));
        rom("amiga-crt-310-cd32-fmv.rom", &key.encode(&[0x5A; 262_144]));
        rom(
            "aros-20250422.rom",
            &RomBuilder::new(46, 12).exec().aros().build(),
        );
        rom("logica-dialoga-200.rom", &[0xD0; 32_768]);
        rom("amiga-os-204.rom", &b"AMIROMTYPE1"[..]);
        rom("amiga-os-120.rom", &ks11[..200_000]);
        let mut broken = ks11.clone();
        broken[1000] ^= 1;
        rom("amiga-os-100.rom", &broken);
        fs::create_dir_all(files.path("Forever/rom/mt32-roms.rom")).unwrap();
        files.add_file(
            "Forever/adf/aros-rom.bin",
            &RomBuilder::new(46, 12).exec().aros().build(),
        );

        let ctx = context(&home, &[]);
        let roms = Roms::with_table(&ctx, table(&test_roms()));
        settle(&ctx, &roms);
        // The folder above `rom` is chosen.
        let chosen = home.path().join("Forever");
        ctx.settings.emulation.rom_folder.set(Some(chosen.clone()));
        settle(&ctx, &roms);
        assert_eq!(
            ctx.settings.emulation.rom_folder.value().get(),
            Some(chosen)
        );
        let names: Vec<String> = (paths(&ctx).iter())
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            names,
            [
                "amiga-os-110-pal.rom",
                "amiga-os-310-a1200.rom",
                "amiga-os-3x0-a1200.rom"
            ]
        );
        let list = ctx.roms.list().snapshot();
        let versions: Vec<KickstartVersion> = (list.iter())
            .map(|rom| rom.identity.kickstart.version)
            .collect();
        use KickstartVersion::{V1_1, V3_1, V3X};
        assert_eq!(versions, [V1_1, V3_1, V3X]);
        assert_eq!(list[0].identity.kickstart.revision, (31, 34));
        assert!(list.iter().all(|rom| rom.encoded));
        assert_eq!(list[1].identity, ks31.identity);
    }
}
