use std::cell::RefCell;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use arl_formats::RomImage;
use arl_model::{
    AmigaModel, CdFormat, CoverKind, DocumentKind, Format, Kickstart, KickstartVersion, Media,
    RomIdentity, RomRole, SourceId, StickId, WhdloadPacking,
};
use arl_observable::Observable;
use arl_store::CacheDb;
use arl_testkit::{
    AdfBuilder, IsoBuilder, LhaBuilder, RomBuilder, SlaveBuilder, StickTree, ZipBuilder,
};

use super::*;
use crate::context::TestHome;
use crate::{
    Environment, Job, JobEnd, JobKind, JobSpec, JobState, JobSubject, Jobs, Lane, Priority,
};

const STICK: SourceId = SourceId::Stick(StickId([7; 16]));

const SPEEDBALL: &str = "Speedball 2 - Brutal Deluxe\n\nThe Bitmap Brothers' future sport \
    classic: lead Brutal Deluxe from the bottom of the league to the top. Released by Image Works \
    in 1990.\n";

/// What a test scan sent and how it ended.
type Sent = Rc<RefCell<Vec<ScanUpdate>>>;
type Ended = Rc<RefCell<Option<JobEnd<ScanEnd>>>>;

/// A stick, the jobs that scan it, and a database that keeps the fingerprints the scans send, as
/// the sync stores them.
struct Bench {
    home: TestHome,
    stick: StickTree,
    jobs: Rc<Jobs>,
    db: CacheDb,
    roms: RomTable,
}

impl Bench {
    fn new(name: &str) -> Bench {
        let home = TestHome::new(name);
        let stick = StickTree::at(&home.path().join("stick"));
        let jobs = Jobs::new(&Environment::for_tests(home.path()));
        Bench {
            stick,
            jobs,
            db: CacheDb::open_in_memory().unwrap(),
            roms: RomTable::standard(),
            home,
        }
    }

    /// The scan of the whole stick, with what the scans before it stored.
    fn order(&self) -> ScanOrder {
        ScanOrder {
            source: STICK,
            root: self.stick.root().to_path_buf(),
            folders: vec![self.stick.root().to_path_buf()],
            writable: true,
            known: self.db.fingerprints(&STICK).unwrap(),
        }
    }

    fn scan(&mut self) -> Vec<ScanUpdate> {
        self.run(self.order())
    }

    /// Runs a scan to its end; stores the fingerprints it sends and forgets the files gone.
    fn run(&mut self, order: ScanOrder) -> Vec<ScanUpdate> {
        let (sent, ended, _) = self.start(order);
        self.pump_until(|| ended.borrow().is_some());
        let end = ended.borrow_mut().take().unwrap();
        assert!(matches!(end, JobEnd::Done(Ok(()))), "{end:?}");
        let updates = sent.take();
        for update in &updates {
            match update {
                ScanUpdate::Fingerprints(files) => self.db.set_fingerprints(&STICK, files),
                ScanUpdate::Gone(paths) => self.db.remove_files(&STICK, paths),
                _ => Ok(()),
            }
            .unwrap();
        }
        updates
    }

    fn start(&self, order: ScanOrder) -> (Sent, Ended, Rc<Job>) {
        let spec = JobSpec {
            kind: JobKind::Scan,
            subject: JobSubject::Source(order.source.clone()),
            lane: Lane::Disk(order.source.clone()),
            priority: Priority::Normal,
            visible: true,
            can_pause: true,
            can_cancel: true,
        };
        let scanner = Scanner {
            roms: self.roms.clone(),
            ..Scanner::new(order)
        };
        let (sent, ended) = (Sent::default(), Ended::default());
        let job = self.jobs.start(
            spec,
            scanner,
            {
                let sent = sent.clone();
                move |update| sent.borrow_mut().push(update)
            },
            {
                let ended = ended.clone();
                move |end| *ended.borrow_mut() = Some(end)
            },
        );
        (sent, ended, job)
    }

    /// Pumps until `done` holds; fails after ten seconds.
    fn pump_until(&self, done: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !done() {
            assert!(Instant::now() < deadline, "timed out");
            self.jobs.wait(Some(Duration::from_millis(10)));
            self.jobs.pump(Duration::from_secs(1));
        }
    }
}

fn found(updates: &[ScanUpdate]) -> Vec<&ScannedGame> {
    updates
        .iter()
        .flat_map(|update| match update {
            ScanUpdate::Found(games) => games.iter().collect(),
            _ => Vec::new(),
        })
        .collect()
}

fn titles(updates: &[ScanUpdate]) -> Vec<&str> {
    let mut titles: Vec<&str> = found(updates)
        .into_iter()
        .map(|game| game.name.title.as_str())
        .collect();
    titles.sort();
    titles
}

fn game<'a>(updates: &'a [ScanUpdate], title: &str) -> &'a ScannedGame {
    let games = found(updates);
    let mut named = games.into_iter().filter(|game| game.name.title == title);
    let game = named.next().unwrap_or_else(|| panic!("no {title}"));
    assert!(named.next().is_none(), "{title} twice");
    game
}

fn prints(updates: &[ScanUpdate]) -> Vec<&str> {
    let mut paths: Vec<&str> = updates
        .iter()
        .flat_map(|update| match update {
            ScanUpdate::Fingerprints(files) => {
                files.iter().map(|file| file.path.as_str()).collect()
            }
            _ => Vec::new(),
        })
        .collect();
    paths.sort();
    paths
}

fn gone(updates: &[ScanUpdate]) -> Vec<&str> {
    let mut paths: Vec<&str> = updates
        .iter()
        .flat_map(|update| match update {
            ScanUpdate::Gone(paths) => paths.iter().map(RelPath::as_str).collect(),
            _ => Vec::new(),
        })
        .collect();
    paths.sort();
    paths
}

fn disks(game: &ScannedGame) -> Vec<&str> {
    let Media::Floppies(set) = &game.media else {
        panic!("not floppies: {game:?}");
    };
    set.disks
        .iter()
        .map(|disk| {
            disk.file
                .inner
                .last()
                .map_or(disk.file.path.as_str(), String::as_str)
        })
        .collect()
}

/// The files below a folder, at any depth.
fn files_below(folder: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(files_below(&path));
        } else {
            files.push(path);
        }
    }
    files
}

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut data = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    data.extend(width.to_be_bytes());
    data.extend(height.to_be_bytes());
    data.extend([8, 6, 0, 0, 0, 0, 0, 0, 0]);
    data
}

fn boot(seed: u32) -> Vec<u8> {
    AdfBuilder::new().bootable().seed(seed).build()
}

/// The two ROM-like files of `StickTree::add_sample` as known ROMs.
fn sample_roms() -> RomTable {
    let identity = |file: Vec<u8>, version, revision, model| {
        let image = RomImage::new(&file, None).unwrap();
        RomIdentity {
            kickstart: Kickstart { version, revision },
            models: vec![model],
            role: RomRole::Kickstart,
            crc32: image.crc32,
            sha1: image.sha1,
        }
    };
    RomTable::new(vec![
        identity(
            RomBuilder::new(34, 5).small().build(),
            KickstartVersion::V1_3,
            (34, 5),
            AmigaModel::A500,
        ),
        identity(
            RomBuilder::new(40, 68).build(),
            KickstartVersion::V3_1,
            (40, 68),
            AmigaModel::A1200,
        ),
    ])
}

#[test]
fn the_first_scan_finds_all_games() {
    let mut bench = Bench::new("scan-first");
    bench.stick.add_sample();
    bench.roms = sample_roms();
    let updates = bench.scan();

    assert_eq!(
        titles(&updates),
        [
            "Alpha", "Beta", "Delta", "Epsilon", "Eta", "Gamma", "Iota", "Theta", "Zeta"
        ]
    );
    let formats = |format: Format| {
        let mut titles: Vec<&str> = found(&updates)
            .into_iter()
            .filter(|game| game.media.format() == format)
            .map(|game| game.name.title.as_str())
            .collect();
        titles.sort();
        titles
    };
    assert_eq!(formats(Format::Whdload), ["Alpha", "Beta", "Gamma"]);
    assert_eq!(formats(Format::Cd), ["Iota"]);
    assert!(
        found(&updates)
            .iter()
            .all(|game| game.folder.as_str() == "Games")
    );
    assert!(
        found(&updates)
            .iter()
            .flat_map(|game| game.media.files())
            .all(|file| file.source == STICK)
    );
    assert_eq!(disks(game(&updates, "Delta")).len(), 2);
    assert_eq!(disks(game(&updates, "Eta")), ["Eta (1992)(Synthetic).adf"]);
    let Media::Whdload(gamma) = &game(&updates, "Gamma").media else {
        panic!("Gamma is no install");
    };
    assert_eq!(
        (gamma.file.path.as_str(), gamma.packed),
        ("Games/Gamma", WhdloadPacking::Folder)
    );

    // Every file read is stored as seen; an install as one; nothing the scan passes by.
    let seen = prints(&updates);
    for game in found(&updates) {
        for file in game.media.files() {
            assert!(seen.contains(&file.path.as_str()), "{file:?}");
        }
    }
    assert!(seen.contains(&"Kickstarts/kick34005.A500"));
    assert!(!seen.iter().any(|path| path.starts_with("Games/Gamma/")));
    assert!(gone(&updates).is_empty());

    let mut roms: Vec<(Kickstart, String)> = updates
        .iter()
        .flat_map(|update| match update {
            ScanUpdate::Roms(roms) => roms.clone(),
            _ => Vec::new(),
        })
        .map(|rom| {
            let name = rom.path.file_name().unwrap().to_string_lossy().into_owned();
            (rom.identity.kickstart, name)
        })
        .collect();
    roms.sort_by_key(|(kickstart, _)| kickstart.revision);
    assert_eq!(
        roms,
        [
            (
                Kickstart {
                    version: KickstartVersion::V1_3,
                    revision: (34, 5)
                },
                "kick34005.A500".to_string()
            ),
            (
                Kickstart {
                    version: KickstartVersion::V3_1,
                    revision: (40, 68)
                },
                "kick40068.A1200".to_string()
            ),
        ]
    );
}

#[test]
fn operating_system_and_launcher_files_are_passed_by() {
    let mut bench = Bench::new("scan-skipped");
    let stick = &bench.stick;
    stick.add_system_files();
    stick.add_file("System Volume Information/Lost.adf", &boot(1));
    stick.add_file("$RECYCLE.BIN/S-1-5-21/Deleted.adf", &boot(2));
    stick.add_file(".arl/tmp/Download.adf", &boot(3));
    stick.add_file("Games/Half.adf.arl-tmp", &boot(4));
    stick.add_file("Games/metadata.pegasus.txt", b"game: Mu\nfile: Mu.adf\n");
    stick.add_file("Games/._Mu.adf", &boot(5));
    stick.add_file("Games/Mu.adf", &boot(6));
    stick.add_file("ARL/catalog/covers/1.iff", b"FORM\0\0\0\x04ILBM");
    let updates = bench.scan();
    assert_eq!(titles(&updates), ["Mu"]);
    assert_eq!(prints(&updates), ["Games/Mu.adf"]);
}

#[test]
fn os_disks_are_passed_by_and_leave_a_library_that_listed_them() {
    let mut bench = Bench::new("scan-os-disks");
    let workbench = "Amiga Forever/adf/amiga-os-310-workbench.adf";
    // As an earlier scan stored it.
    let earlier = Fingerprint {
        path: RelPath::new(workbench),
        size: 901_120,
        mtime: Timestamp(1000),
    };
    bench.db.set_fingerprints(&STICK, &[earlier]).unwrap();
    let stick = &bench.stick;
    stick.add_file(workbench, &boot(1));
    stick.add_file("Amiga Forever/adf/af-boot.adf", &boot(2));
    stick.add_file("Amiga Forever/adf/aros-20250422-boot.adf", &boot(3));
    stick.add_file("Amiga Forever/hdf/workbench-311.hdf", &[0; 4096]);
    stick.add_file("Amiga Forever/adf/Mu.adf", &boot(4));
    let updates = bench.scan();
    assert_eq!(titles(&updates), ["Mu"]);
    assert_eq!(prints(&updates), ["Amiga Forever/adf/Mu.adf"]);
    assert_eq!(gone(&updates), [workbench]);
}

#[test]
fn a_second_scan_reads_no_file_content() {
    let mut bench = Bench::new("scan-again");
    bench.stick.add_sample();
    assert!(found(&bench.scan()).len() >= 9);

    // Other bytes in every file, at the same size and time: a scan that read one would see them.
    for path in files_below(bench.stick.root()) {
        let file = File::options().write(true).open(&path).unwrap();
        let metadata = file.metadata().unwrap();
        fs::write(&path, vec![0x5A; metadata.len() as usize]).unwrap();
        file.set_modified(metadata.modified().unwrap()).unwrap();
    }
    let updates = bench.scan();
    assert!(updates.is_empty(), "{updates:?}");
}

#[test]
fn a_changed_file_is_read_again_alone() {
    let mut bench = Bench::new("scan-changed");
    bench.stick.add_sample();
    bench.scan();

    let eta = "Games/Eta (1992)(Synthetic).zip";
    let zip = ZipBuilder::new()
        .add_file("Eta (1992)(Synthetic)(Disk 1 of 2).adf", &boot(7))
        .add_file(
            "Eta (1992)(Synthetic)(Disk 2 of 2).adf",
            &AdfBuilder::new().build(),
        )
        .build();
    bench.stick.add_file(eta, &zip);
    let updates = bench.scan();
    assert_eq!(titles(&updates), ["Eta"]);
    assert_eq!(disks(game(&updates, "Eta")).len(), 2);
    assert_eq!(prints(&updates), [eta]);
    assert!(gone(&updates).is_empty());

    // A file of an install changes the install.
    bench
        .stick
        .add_file("Games/Gamma/Gamma.info", &[0xE3, 0x10, 0x00, 0x01, 0, 0]);
    let updates = bench.scan();
    assert_eq!(titles(&updates), ["Gamma"]);
    assert_eq!(prints(&updates), ["Games/Gamma"]);
}

#[test]
fn a_new_file_is_read_with_the_loose_files_beside_it() {
    let mut bench = Bench::new("scan-new");
    bench.stick.add_sample();
    bench.scan();

    let kappa = "Games/Kappa (1995)(Synthetic).adf";
    bench.stick.add_file(kappa, &boot(8));
    let updates = bench.scan();
    // Disks group with those beside them, so the loose files of the folder are read again; the
    // archives there are not.
    assert_eq!(
        titles(&updates),
        ["Delta", "Epsilon", "Iota", "Kappa", "Zeta"]
    );
    assert_eq!(prints(&updates), [kappa]);
    assert!(gone(&updates).is_empty());
}

#[test]
fn deleted_files_are_gone() {
    let mut bench = Bench::new("scan-deleted");
    bench.stick.add_sample();
    bench.scan();

    let (theta, delta) = (
        "Games/Theta (1993)(Synthetic).7z",
        "Games/Delta (1990)(Synthetic)(Disk 2 of 2).adf",
    );
    bench.stick.remove(theta);
    bench.stick.remove("Games/Gamma");
    bench.stick.remove(delta);
    let updates = bench.scan();
    assert_eq!(gone(&updates), [delta, "Games/Gamma", theta]);
    assert!(
        matches!(updates.first(), Some(ScanUpdate::Gone(_))),
        "before the games found again"
    );
    assert_eq!(titles(&updates), ["Delta", "Epsilon", "Iota", "Zeta"]);
    assert_eq!(
        disks(game(&updates, "Delta")),
        ["Games/Delta (1990)(Synthetic)(Disk 1 of 2).adf"]
    );
    assert!(prints(&updates).is_empty());

    // An install whose slave is deleted is gone; its other files are files of a folder.
    bench.stick.add_file(
        "Games/Omega/Omega.slave",
        &SlaveBuilder::new().name("Omega").build(),
    );
    bench
        .stick
        .add_file("Games/Omega/Omega.info", &[0xE3, 0x10, 0x00, 0x01]);
    assert_eq!(titles(&bench.scan()), ["Omega"]);
    bench.stick.remove("Games/Omega/Omega.slave");
    let updates = bench.scan();
    assert_eq!(gone(&updates), ["Games/Omega"]);
    assert!(!titles(&updates).contains(&"Omega"));
    assert_eq!(prints(&updates), ["Games/Omega/Omega.info"]);
}

#[test]
fn a_missing_folder_is_empty() {
    let mut bench = Bench::new("scan-missing");
    bench.stick.add_file("Games/Mu.adf", &boot(1));
    bench.scan();
    let order = ScanOrder {
        folders: vec![
            bench.stick.path("Elsewhere"),
            bench.home.path().join("not on the stick"),
        ],
        ..bench.order()
    };
    let updates = bench.run(order);
    assert_eq!(
        updates,
        [ScanUpdate::Gone(vec![RelPath::new("Games/Mu.adf")])]
    );
}

#[test]
fn games_of_this_device_have_absolute_paths() {
    let mut bench = Bench::new("scan-device");
    bench.stick.add_file("Games/Mu.adf", &boot(1));
    let games = bench.stick.path("Games");
    let order = ScanOrder {
        source: SourceId::Device,
        root: PathBuf::from("/"),
        folders: vec![games.clone()],
        ..bench.order()
    };
    let updates = bench.run(order);
    let mu = game(&updates, "Mu");
    let file = mu.media.files()[0];
    assert_eq!(file.source, SourceId::Device);
    assert_eq!(
        Path::new("/").join(file.path.as_str()),
        games.join("Mu.adf")
    );
    assert_eq!(Path::new("/").join(mu.folder.as_str()), games);
}

#[test]
fn pictures_and_texts_in_archives_become_plain_files() {
    let mut bench = Bench::new("scan-media");
    let name = "Speedball 2 (1990)(Image Works)";
    let zip = ZipBuilder::new()
        .add_file(&format!("{name}.adf"), &boot(1))
        .add_file("Scans/cover.png", &png(300, 400))
        .add_file("readme.txt", SPEEDBALL.as_bytes())
        .build();
    bench.stick.add_file(&format!("Games/{name}.zip"), &zip);
    let updates = bench.scan();
    let speedball = game(&updates, "Speedball 2");
    let (kind, cover) = &speedball.images[0];
    assert_eq!(*kind, CoverKind::BoxFront);
    let beside = format!("Games/media/{name}/Scans/cover.png");
    assert_eq!(
        (cover.path.as_str(), cover.source.clone()),
        (beside.as_str(), STICK)
    );
    assert!(cover.inner.is_empty());
    assert_eq!(fs::read(bench.stick.path(&beside)).unwrap(), png(300, 400));
    let (kind, text) = &speedball.texts[0];
    assert_eq!(*kind, DocumentKind::Readme);
    assert_eq!(
        fs::read_to_string(bench.stick.path(text.path.as_str())).unwrap(),
        SPEEDBALL
    );
    assert!(
        prints(&updates).contains(&beside.as_str()),
        "the copy counts as seen"
    );
    assert!(
        speedball.written.contains(&RelPath::new(&beside)),
        "the copy is ARL's, to go with the game"
    );
    assert_eq!(speedball.written.len(), 2);
    assert!(bench.scan().is_empty());

    // A read-only stick keeps its copies in the cache.
    bench.stick.remove("Games/media");
    let order = ScanOrder {
        writable: false,
        known: Default::default(),
        ..bench.order()
    };
    let updates = bench.run(order);
    let speedball = game(&updates, "Speedball 2");
    assert!(
        speedball.written.is_empty(),
        "nothing is written beside the game"
    );
    let cover = &speedball.images[0].1;
    assert_eq!(cover.source, SourceId::Device);
    let copy = Path::new("/").join(cover.path.as_str());
    assert!(copy.starts_with(bench.home.path()), "{copy:?}");
    assert_eq!(fs::read(copy).unwrap(), png(300, 400));
    assert!(!bench.stick.path("Games/media").exists());
}

#[test]
fn containers_in_containers() {
    let mut bench = Bench::new("scan-nested");
    let one = |title: &str, seed| {
        ZipBuilder::new()
            .add_file(&format!("{title}.adf"), &boot(seed))
            .build()
    };
    let collection = ZipBuilder::new()
        .add_file("Alpha.zip", &one("Alpha", 1))
        .add_file("More/Beta.zip", &one("Beta", 2))
        .build();
    bench.stick.add_file("Games/Collection.zip", &collection);
    let wrapper = ZipBuilder::new()
        .add_file("Gamma.zip", &one("Gamma", 3))
        .build();
    bench.stick.add_file("Games/Wrapper.zip", &wrapper);
    let install = LhaBuilder::new()
        .add_file(
            "Delta/Delta.slave",
            &SlaveBuilder::new().name("Delta").build(),
        )
        .build();
    let pack = ZipBuilder::new().add_file("Delta.lha", &install).build();
    bench.stick.add_file("Games/Pack.zip", &pack);
    let updates = bench.scan();

    assert_eq!(titles(&updates), ["Alpha", "Beta", "Delta", "Gamma"]);
    // A container of several games is a folder, also when they are in containers in it.
    assert_eq!(
        game(&updates, "Alpha").folder.as_str(),
        "Games/Collection.zip"
    );
    assert_eq!(
        game(&updates, "Beta").folder.as_str(),
        "Games/Collection.zip/More"
    );
    assert_eq!(game(&updates, "Gamma").folder.as_str(), "Games");
    let delta = game(&updates, "Delta");
    let Media::Whdload(package) = &delta.media else {
        panic!("Delta is no install");
    };
    assert_eq!(package.file.inner, ["Delta.lha"]);
    assert_eq!(package.packed, WhdloadPacking::Lha);
    assert_eq!(delta.folder.as_str(), "Games");
}

#[test]
fn a_cue_sheets_iso_track_is_no_container() {
    let mut bench = Bench::new("scan-cue");
    let iso = IsoBuilder::new().cd32().add_file("GAME", b"exe").build();
    bench.stick.add_file("CD32/Omega.iso", &iso);
    bench.stick.add_file(
        "CD32/Omega.cue",
        b"FILE \"Omega.iso\" BINARY\n  TRACK 01 MODE1/2048\n    INDEX 01 00:00:00\n",
    );
    // Another ISO beside it is listed as a container.
    bench
        .stick
        .add_file("CD32/Sigma.iso", &IsoBuilder::new().cd32().build());
    let updates = bench.scan();
    let images: Vec<(&str, CdFormat)> = found(&updates)
        .into_iter()
        .map(|game| match &game.media {
            Media::Cd(cd) => (cd.file.path.as_str(), cd.image),
            other => panic!("not a CD: {other:?}"),
        })
        .collect();
    assert_eq!(
        images,
        [
            ("CD32/Omega.cue", CdFormat::Cue),
            ("CD32/Sigma.iso", CdFormat::Iso)
        ]
    );
}

#[test]
fn games_come_in_batches_and_a_cancel_stops_the_scan_quickly() {
    const INSTALLS: usize = 1000;
    let bench = Bench::new("scan-cancel");
    let slave = SlaveBuilder::new().name("Game").build();
    for n in 0..INSTALLS {
        bench
            .stick
            .add_file(&format!("Games/G{n:04}/G{n:04}.slave"), &slave);
    }
    let (sent, ended, job) = bench.start(bench.order());
    bench.pump_until(|| !sent.borrow().is_empty());
    job.cancel();
    let cancelled = Instant::now();
    bench.pump_until(|| ended.borrow().is_some());
    assert!(cancelled.elapsed() < Duration::from_millis(500));
    assert_eq!(job.state(), JobState::Cancelled);

    let updates = sent.take();
    let ScanUpdate::Found(first) = &updates[0] else {
        panic!("{:?}", updates[0]);
    };
    assert_eq!(first.len(), Batch::SIZE);
    let found = found(&updates).len();
    assert!(found < INSTALLS, "{found} found after the cancel");
}

#[test]
fn a_scan_lists_the_files_then_reads_what_is_new() {
    let bench = Bench::new("scan-stages");
    bench
        .stick
        .add_file("Games/Alpha.adf", &AdfBuilder::new().build());
    bench
        .stick
        .add_file("Games/Beta.adf", &AdfBuilder::new().build());
    let (_, ended, job) = bench.start(bench.order());
    let stages = Rc::new(RefCell::new(Vec::new()));
    let _subscription = job.changed().subscribe({
        let (stages, job) = (stages.clone(), Rc::downgrade(&job));
        move |change| {
            if let (crate::JobChange::Progress, Some(job)) = (change, job.upgrade()) {
                stages.borrow_mut().push(job.progress().stage);
            }
        }
    });
    bench.pump_until(|| ended.borrow().is_some());
    let stages = stages.borrow();
    let listing = stages
        .iter()
        .position(|stage| matches!(stage, Stage::Listing { .. }));
    let reading = stages
        .iter()
        .position(|stage| matches!(stage, Stage::Reading { total: 1, .. }));
    assert!(listing.unwrap() < reading.unwrap(), "{stages:?}");
    let progress = job.progress();
    assert_eq!(progress.total, Some(progress.done));
}
