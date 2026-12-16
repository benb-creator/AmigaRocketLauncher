use std::cell::{Cell, RefCell};
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use arl_emulator::FakeEmulator;
use arl_model::{
    AmigaModel, CdImage, ControlDevice, ControlLine, Cover, DetailsState, Disk, DiskImage, FileRef,
    FloppySet, GameId, GameKey, GameRow, HardFile, Hashes, KickstartVersion, Kind, MatchState,
    MetadataState, ParsedName, RelPath, RomIdentity, RomRole, Source, SourceKind, StickId,
    TitleKey, VariantId, VariantRow, WhdloadPackage, WhdloadPacking,
};
use arl_platform::FakePlatform;
use arl_testkit::{AdfBuilder, IsoBuilder, LhaBuilder, SevenZipBuilder, StickTree, ZipBuilder};

use super::*;
use crate::Environment;
use crate::context::TestHome;

const STICK: StickId = StickId([7; 16]);

/// A launcher with a fake emulator over one writable stick with Kickstart 1.3 (A500) and 3.1.
struct Fixture {
    ctx: Context,
    emulator: Arc<FakeEmulator>,
    platform: Arc<FakePlatform>,
    source: Rc<Source>,
    launcher: Rc<Launcher>,
    stick: StickTree,
    next_id: Cell<u32>,
    home: TestHome,
}

impl Fixture {
    fn new(name: &str) -> Fixture {
        Fixture::with_whdload(name, WhdloadState::Ready)
    }

    /// With the WHDLoad state the emulator reports at the start.
    fn with_whdload(name: &str, whdload: WhdloadState) -> Fixture {
        let home = TestHome::new(&format!("launch-{name}"));
        let emulator = Arc::new(FakeEmulator::new());
        emulator.set_whdload(whdload);
        let platform = Arc::new(FakePlatform::new(home.path()));
        let environment = Environment {
            emulator: emulator.clone(),
            platform: platform.clone(),
            ..Environment::for_tests(home.path())
        };
        let ctx = Context::new(environment);
        let stick = StickTree::at(&home.path().join("stick"));
        let source = Source::new(
            SourceId::Stick(STICK),
            SourceKind::Stick,
            "GAMES".into(),
            Some(stick.root().into()),
            None,
        );
        source.set_writable(true);
        ctx.library.sources().push(source.clone());
        let launcher = Launcher::new(&ctx, &Metadata::new(&ctx));
        let fixture = Fixture {
            ctx,
            emulator,
            platform,
            source,
            launcher,
            stick,
            next_id: Cell::new(1),
            home,
        };
        fixture.add_rom(
            "kick13.rom",
            KickstartVersion::V1_3,
            (34, 5),
            &[AmigaModel::A500],
            RomRole::Kickstart,
        );
        fixture.add_rom(
            "kick31.rom",
            KickstartVersion::V3_1,
            (40, 68),
            &[AmigaModel::A1200],
            RomRole::Kickstart,
        );
        let launcher = fixture.launcher.clone();
        fixture.pump_until(|| launcher.whdload().get() != WhdloadState::Unknown);
        fixture
    }

    fn add_rom(
        &self,
        name: &str,
        version: KickstartVersion,
        revision: (u16, u16),
        models: &[AmigaModel],
        role: RomRole,
    ) -> PathBuf {
        let path = self
            .stick
            .add_file(&format!("Kickstarts/{name}"), name.as_bytes());
        self.ctx.roms.list().push(Rc::new(KickstartRom {
            identity: RomIdentity {
                kickstart: Kickstart { version, revision },
                models: models.to_vec(),
                role,
                crc32: 0,
                sha1: [0; 20],
            },
            source: SourceId::Stick(STICK),
            path: path.clone().into(),
            encoded: false,
            from_thea1200: false,
        }));
        path
    }

    /// A file on the stick.
    fn put(&self, path: &str, data: &[u8]) -> FileRef {
        self.stick.add_file(path, data);
        FileRef {
            source: SourceId::Stick(STICK),
            path: RelPath::new(path),
            inner: Vec::new(),
            size: data.len() as u64,
            mtime: Timestamp(1_700_000_000),
        }
    }

    /// A game with one copy on the stick.
    fn game(&self, media: Media) -> Rc<Game> {
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        let title = format!("Game {id}");
        let game = GameRow {
            id: GameId(id),
            key: GameKey::Title {
                key: TitleKey::of(&title),
                year: None,
                kind: Kind::Game,
            },
            title: title.as_str().into(),
            sort_title: title.as_str().into(),
            kind: Kind::Game,
            year: None,
            genre: None,
            genres: Arc::new([]),
            publisher: None,
            developer: None,
            players: None,
            models: Arc::new([]),
            controls: Arc::new([]),
            languages: Arc::new([]),
            formats: Arc::new([]),
            rating: None,
            has_manual: false,
            cover: Cover::default(),
            favourite: false,
            last_played: None,
            play_count: 0,
            added: Timestamp(0),
            metadata_state: MetadataState::default(),
            match_state: MatchState::default(),
            chosen: None,
        };
        let variant = VariantRow {
            id: VariantId(id),
            source: SourceId::Stick(STICK),
            folder: RelPath::new(""),
            media,
            name: ParsedName::default(),
            languages: Arc::new([]),
            licence: None,
            // As after the scan's hash job; `a_first_start_waits_for_the_checksums` has none.
            hashes_known: true,
            embedded_ids: Vec::new(),
            settings: Vec::new(),
        };
        self.ctx.library.add(variant, game).0
    }

    /// Pumps until `done` holds; fails after ten seconds.
    fn pump_until(&self, done: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !done() {
            assert!(Instant::now() < deadline, "timed out");
            self.ctx.jobs.wait(Some(Duration::from_millis(10)));
            self.ctx.jobs.pump(Duration::from_secs(1));
            self.ctx.turn.flush();
        }
    }

    /// Pumps for a while, to see that nothing more happens.
    fn pump_for(&self, time: Duration) {
        let deadline = Instant::now() + time;
        while Instant::now() < deadline {
            self.ctx.jobs.wait(Some(Duration::from_millis(5)));
            self.ctx.jobs.pump(Duration::from_secs(1));
        }
    }

    /// Runs a launch as the UI does: releases the display when asked, waits for the end.
    fn finish(&self, launch: &Rc<Launch>) -> LaunchOutcome {
        self.pump_until(|| {
            matches!(
                launch.phase().get(),
                LaunchPhase::ReadyForDisplay | LaunchPhase::Ended(_)
            )
        });
        launch.display_released(Vec::new());
        self.pump_until(|| launch.ended());
        match launch.phase().get() {
            LaunchPhase::Ended(outcome) => outcome,
            _ => unreachable!(),
        }
    }

    /// Plays the game to the end and returns the plan the emulator got.
    fn plan(&self, game: &Rc<Game>) -> LaunchPlan {
        let outcome = self.finish(&self.launcher.play(game));
        assert!(
            matches!(outcome, LaunchOutcome::Normal { .. }),
            "{outcome:?}"
        );
        self.emulator.plans().pop().unwrap()
    }

    fn data(&self) -> PathBuf {
        self.ctx.environment.paths.data.clone()
    }
}

fn whdload(file: FileRef) -> Media {
    Media::Whdload(WhdloadPackage {
        file,
        packed: WhdloadPacking::Lha,
        slaves: Vec::new(),
        hashes: Hashes::default(),
    })
}

fn floppies(files: Vec<FileRef>) -> Media {
    let disks = files
        .into_iter()
        .enumerate()
        .map(|(index, file)| Disk {
            file,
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

fn cd(file: FileRef, image: CdFormat, system: AmigaModel) -> Media {
    Media::Cd(CdImage {
        file,
        image,
        system,
        audio_tracks: false,
    })
}

fn hard_file(file: FileRef) -> Media {
    Media::HardFile(HardFile {
        file,
        partitioned: false,
    })
}

/// The same file, seen as members of containers inside it.
fn inside(file: &FileRef, inner: &[&str], size: u64) -> FileRef {
    FileRef {
        inner: inner.iter().map(|member| member.to_string()).collect(),
        size,
        ..file.clone()
    }
}

/// The phases from now on, the current one first.
fn phases(launch: &Rc<Launch>) -> (Subscription, Rc<RefCell<Vec<LaunchPhase>>>) {
    let seen = Rc::new(RefCell::new(vec![launch.phase().get()]));
    let subscription = launch.phase().changed().subscribe({
        let seen = seen.clone();
        move |phase| seen.borrow_mut().push(phase.clone())
    });
    (subscription, seen)
}

/// The phases without progress, each once in a row.
fn steps(seen: &[LaunchPhase]) -> Vec<LaunchPhase> {
    let mut steps: Vec<LaunchPhase> = Vec::new();
    for phase in seen {
        let phase = match phase {
            LaunchPhase::Preparing(step, _) => LaunchPhase::Preparing(*step, None),
            LaunchPhase::Ended(LaunchOutcome::Normal { .. }) => {
                LaunchPhase::Ended(LaunchOutcome::Normal {
                    play_time: Duration::ZERO,
                })
            }
            phase => phase.clone(),
        };
        if steps.last() != Some(&phase) {
            steps.push(phase);
        }
    }
    steps
}

#[test]
fn phases_come_in_order_and_the_emulator_waits_for_the_display() {
    let fixture = Fixture::new("phases");
    let game = fixture.game(whdload(fixture.put("Games/Turrican.lha", b"lha")));
    let launch = fixture.launcher.play(&game);
    let (_subscription, seen) = phases(&launch);
    assert_eq!(fixture.launcher.current().get(), Some(launch.clone()));
    assert!(Rc::ptr_eq(&fixture.launcher.play(&game), &launch));

    fixture.pump_until(|| launch.phase().get() == LaunchPhase::ReadyForDisplay);
    fixture.pump_for(Duration::from_millis(100));
    assert_eq!(launch.phase().get(), LaunchPhase::ReadyForDisplay);
    assert!(fixture.emulator.runs().is_empty());

    launch.display_released(Vec::new());
    assert_eq!(launch.phase().get(), LaunchPhase::Running);
    fixture.pump_until(|| launch.ended());
    assert_eq!(
        steps(&seen.borrow()),
        [
            LaunchPhase::Preparing(Step::Starting, None),
            LaunchPhase::ReadyForDisplay,
            LaunchPhase::Running,
            LaunchPhase::Ended(LaunchOutcome::Normal {
                play_time: Duration::ZERO
            }),
        ]
    );
    assert_eq!(fixture.emulator.runs().len(), 1);
    assert_eq!(fixture.launcher.current().get(), None);
    assert_eq!(game.play_count(), 1);
    assert_eq!(
        game.last_played(),
        Some(Timestamp(fixture.ctx.environment.clock.now()))
    );
    // Released again after the end: nothing more starts.
    launch.display_released(Vec::new());
    fixture.pump_for(Duration::from_millis(50));
    assert_eq!(fixture.emulator.runs().len(), 1);
}

#[test]
fn the_start_brings_the_pads_the_controls_and_the_mappings() {
    let fixture = Fixture::new("pads");
    let game = fixture.game(whdload(fixture.put("Games/Turrican.lha", b"lha")));
    let details = fixture.launcher.metadata.details(&game);
    fixture.pump_until(|| details.state() == DetailsState::Ready);
    let fire = ControlLine {
        device: ControlDevice::Joystick,
        input: "a".to_string(),
        action: "Joy2 Fire/Mouse2 Left Button".to_string(),
    };
    // As stored; the details page holds the object while the game starts.
    details.controls().replace_all(vec![fire.clone()]);
    let launch = fixture.launcher.play(&game);
    fixture.pump_until(|| launch.phase().get() == LaunchPhase::ReadyForDisplay);
    launch.display_released(vec!["THEGamepad".to_string()]);
    fixture.pump_until(|| launch.ended());
    let plan = fixture.emulator.plans().pop().unwrap();
    assert_eq!(plan.pads, ["THEGamepad"]);
    assert_eq!(plan.controls, [fire]);
    assert_eq!(launch.hints().quit_chord, ControllerFiles::QUIT_CHORD);
    // SDL's database with Amiberry's pads, and the user's file, which is empty without one.
    let controllers = fixture.data().join("amiberry/controllers");
    let database = fs::read_to_string(controllers.join("gamecontrollerdb.txt")).unwrap();
    assert!(database.contains(",8BitDo 64,") && database.contains(",Competition Pro,"));
    assert!(controllers.join("gamecontrollerdb_user.txt").is_file());
}

#[test]
fn unpacking_and_getting_whdload_come_before_starting() {
    let fixture = Fixture::with_whdload("whdload-wait", WhdloadState::Missing);
    let lha = LhaBuilder::new()
        .add_file("Agony/Agony.slave", b"slave")
        .build();
    let zip = fixture.put(
        "Games/Agony.zip",
        &ZipBuilder::new().add_file("Agony.lha", &lha).build(),
    );
    // Not fetched before: the game below is the first WHDLoad game.
    assert_eq!(fixture.launcher.whdload().get(), WhdloadState::Missing);
    fixture.emulator.set_fetch(Err(WhdloadFailure::Offline));
    let game = fixture.game(whdload(inside(&zip, &["Agony.lha"], lha.len() as u64)));
    fixture.pump_until(|| {
        fixture.launcher.whdload().get() == WhdloadState::Failed(WhdloadFailure::Offline)
    });

    fixture.emulator.set_fetch(Ok(()));
    let launch = fixture.launcher.play(&game);
    let (_subscription, seen) = phases(&launch);
    assert_eq!(
        launch.phase().get(),
        LaunchPhase::Preparing(Step::Unpacking, None)
    );
    let outcome = fixture.finish(&launch);
    assert!(matches!(outcome, LaunchOutcome::Normal { .. }));
    assert_eq!(
        steps(&seen.borrow())[..4],
        [
            LaunchPhase::Preparing(Step::Unpacking, None),
            LaunchPhase::Preparing(Step::GettingWhdload, None),
            LaunchPhase::Preparing(Step::Starting, None),
            LaunchPhase::ReadyForDisplay,
        ]
    );
    assert!(
        seen.borrow()
            .iter()
            .any(|phase| matches!(phase, LaunchPhase::Preparing(Step::GettingWhdload, Some(_))))
    );
    assert_eq!(fixture.launcher.whdload().get(), WhdloadState::Ready);
    let plan = fixture.emulator.plans().pop().unwrap();
    assert!(plan.needs_whdload);
    let LaunchMedia::Whdload(file) = plan.media else {
        panic!("{:?}", plan.media)
    };
    assert!(file.starts_with(fixture.launcher.cache.root()));
    assert_eq!(fs::read(&file).unwrap(), lha);
}

#[test]
fn whdload_that_cannot_be_fetched_ends_the_launch() {
    let fixture = Fixture::with_whdload("whdload-offline", WhdloadState::Missing);
    fixture.emulator.set_fetch(Err(WhdloadFailure::Offline));
    let game = fixture.game(whdload(fixture.put("Games/Agony.lha", b"lha")));
    let launch = fixture.launcher.play(&game);
    fixture.pump_until(|| launch.ended());
    assert!(matches!(
        launch.phase().get(),
        LaunchPhase::Ended(LaunchOutcome::DidNotStart {
            reason: StartFailure::WhdloadMissing,
            ..
        })
    ));
    assert!(fixture.emulator.plans().is_empty());
    assert_eq!(game.play_count(), 0);

    // Other games are not affected.
    let floppy = fixture.game(floppies(vec![fixture.put("Games/Lemmings.adf", b"adf")]));
    assert!(matches!(
        fixture.finish(&fixture.launcher.play(&floppy)),
        LaunchOutcome::Normal { .. }
    ));
}

#[test]
fn cancel_while_getting_whdload() {
    let fixture = Fixture::with_whdload("cancel-whdload", WhdloadState::Missing);
    let game = fixture.game(whdload(fixture.put("Games/Agony.lha", b"lha")));
    let launch = fixture.launcher.play(&game);
    assert!(matches!(
        launch.phase().get(),
        LaunchPhase::Preparing(Step::GettingWhdload, _)
    ));
    launch.cancel();
    assert_eq!(
        launch.phase().get(),
        LaunchPhase::Ended(LaunchOutcome::Cancelled)
    );
    assert_eq!(fixture.launcher.current().get(), None);
    fixture.pump_until(|| fixture.launcher.whdload().get() == WhdloadState::Ready);
    fixture.pump_for(Duration::from_millis(50));
    assert_eq!(
        launch.phase().get(),
        LaunchPhase::Ended(LaunchOutcome::Cancelled)
    );
    assert!(fixture.emulator.plans().is_empty());
    assert_eq!(game.play_count(), 0);
}

#[test]
fn cancel_while_unpacking_leaves_nothing_behind() {
    let fixture = Fixture::new("cancel-unpack");
    let image = vec![0x55; 24 << 20];
    let zip = fixture.put(
        "Apps/Big.zip",
        &ZipBuilder::new()
            .stored()
            .add_file("Big.hdf", &image)
            .build(),
    );
    let game = fixture.game(hard_file(inside(&zip, &["Big.hdf"], image.len() as u64)));
    let launch = fixture.launcher.play(&game);
    let job = launch.job.borrow().clone().unwrap();
    let key = launch.draft.as_ref().unwrap().key.clone();
    launch.cancel();
    assert_eq!(
        launch.phase().get(),
        LaunchPhase::Ended(LaunchOutcome::Cancelled)
    );
    fixture.pump_until(|| job.state().is_ended());
    let cache = &fixture.launcher.cache;
    // Cancelled before the end: the partial files are gone. A job that was done first leaves a
    // complete entry.
    assert!(!cache.folder(&key).exists() || cache.contains(&key));
    fixture.pump_for(Duration::from_millis(50));
    assert_eq!(
        launch.phase().get(),
        LaunchPhase::Ended(LaunchOutcome::Cancelled)
    );
    assert!(fixture.emulator.plans().is_empty());
    // Cancel has no effect once ended; a new launch can start.
    launch.cancel();
    let again = fixture.launcher.play(&game);
    assert!(!Rc::ptr_eq(&again, &launch));
    assert!(matches!(
        fixture.finish(&again),
        LaunchOutcome::Normal { .. }
    ));
}

#[test]
fn cancel_while_starting_and_not_while_running() {
    let fixture = Fixture::new("cancel-start");
    let game = fixture.game(floppies(vec![fixture.put("Games/Lemmings.adf", b"adf")]));
    let launch = fixture.launcher.play(&game);
    assert_eq!(
        launch.phase().get(),
        LaunchPhase::Preparing(Step::Starting, None)
    );
    launch.cancel();
    fixture.pump_for(Duration::from_millis(50));
    assert_eq!(
        launch.phase().get(),
        LaunchPhase::Ended(LaunchOutcome::Cancelled)
    );

    fixture.emulator.set_hold(true);
    let launch = fixture.launcher.play(&game);
    fixture.pump_until(|| launch.phase().get() == LaunchPhase::ReadyForDisplay);
    launch.display_released(Vec::new());
    fixture.pump_until(|| !fixture.emulator.runs().is_empty());
    launch.cancel();
    assert_eq!(launch.phase().get(), LaunchPhase::Running);
    fixture.emulator.stop();
    fixture.pump_until(|| launch.ended());
    assert!(matches!(
        launch.phase().get(),
        LaunchPhase::Ended(LaunchOutcome::Normal { .. })
    ));
}

#[test]
fn check_cases() {
    let fixture = Fixture::new("check");
    let loose = fixture.game(whdload(fixture.put("Games/Agony.lha", b"lha")));
    assert_eq!(fixture.launcher.check(&loose), LaunchCheck::Ok);

    // A CD32 needs Kickstart 3.1 of the CD32; 1.3 and 3.1 of the A1200 are there.
    let cd32 = fixture.game(cd(
        fixture.put("CD32/Fire Force.iso", b"iso"),
        CdFormat::Iso,
        AmigaModel::Cd32,
    ));
    let one_three = Kickstart {
        version: KickstartVersion::V1_3,
        revision: (34, 5),
    };
    let three_one = Kickstart {
        version: KickstartVersion::V3_1,
        revision: (40, 68),
    };
    assert_eq!(
        fixture.launcher.check(&cd32),
        LaunchCheck::RomMissing {
            needed: vec![Kickstart {
                version: KickstartVersion::V3_1,
                revision: (40, 60)
            }],
            found: vec![one_three, three_one],
        }
    );
    let launch = fixture.launcher.play(&cd32);
    assert!(matches!(
        launch.phase().get(),
        LaunchPhase::Ended(LaunchOutcome::DidNotStart {
            reason: StartFailure::RomRejected,
            ..
        })
    ));
    assert_eq!(fixture.launcher.current().get(), None);

    // The file is gone; then the stick.
    let gone = fixture.game(whdload(fixture.put("Games/Gone.lha", b"lha")));
    fixture.stick.remove("Games/Gone.lha");
    let missing = fixture.stick.root().join("Games/Gone.lha");
    assert_eq!(
        fixture.launcher.check(&gone),
        LaunchCheck::FileMissing(missing)
    );
    fixture.source.set_state(SourceState::Offline);
    assert_eq!(
        fixture.launcher.check(&loose),
        LaunchCheck::FilesUnreachable
    );
    fixture.source.set_state(SourceState::Ready);
    assert_eq!(fixture.launcher.check(&loose), LaunchCheck::Ok);

    // Unpacking needs more than the cache's volume has free.
    let zip = fixture.put(
        "Apps/Workbench.zip",
        &ZipBuilder::new().add_file("Workbench.hdf", b"hdf").build(),
    );
    let packed = fixture.game(hard_file(inside(&zip, &["Workbench.hdf"], 3 << 30)));
    assert_eq!(fixture.launcher.check(&packed), LaunchCheck::Ok);
    let mut volume = FakePlatform::stick(fixture.home.path(), "DEVICE");
    volume.free = 1 << 20;
    fixture.platform.set_volumes(vec![volume]);
    assert_eq!(
        fixture.launcher.check(&packed),
        LaunchCheck::NoSpace {
            needed: 3 << 30,
            free: 1 << 20
        }
    );
    // Loose files need no space.
    assert_eq!(fixture.launcher.check(&loose), LaunchCheck::Ok);
}

#[test]
fn whdload_rows() {
    let fixture = Fixture::new("rows-whdload");
    let stick = fixture.stick.root().to_path_buf();
    let cache = fixture.launcher.cache.root().to_path_buf();

    let loose = fixture.game(whdload(fixture.put("Games/Turrican.lha", b"lha")));
    let plan = fixture.plan(&loose);
    assert_eq!(
        plan.media,
        LaunchMedia::Whdload(stick.join("Games/Turrican.lha"))
    );
    assert_eq!(plan.amiga_drawer, None);
    assert!(!cache.exists() || fs::read_dir(&cache).unwrap().next().is_none());

    // Amiberry 8.5 autoloads only `.lha`: the `.lzh` gets that name in the cache.
    let lzh = fixture.game(whdload(fixture.put("Games/Gods.LZH", b"lzh")));
    let LaunchMedia::Whdload(file) = fixture.plan(&lzh).media else {
        unreachable!()
    };
    assert!(file.starts_with(&cache));
    assert_eq!(file.file_name().unwrap(), "Gods.lha");
    assert_eq!(fs::read(&file).unwrap(), b"lzh");

    // An install in a folder of an archive, and one at an archive's root, become folders.
    let folder = |file: FileRef| {
        fixture.game(Media::Whdload(WhdloadPackage {
            file,
            packed: WhdloadPacking::Folder,
            slaves: Vec::new(),
            hashes: Hashes::default(),
        }))
    };
    let pack = fixture.put(
        "Games/Pack.zip",
        &ZipBuilder::new()
            .add_file("Agony/Agony.slave", b"slave")
            .add_file("Agony/data/disk.1", b"data")
            .add_file("Lotus/Lotus.slave", b"other")
            .build(),
    );
    let root = fixture.put(
        "Games/Gods.zip",
        &ZipBuilder::new()
            .add_file("Gods.slave", b"slave")
            .add_file("data/disk.1", b"data")
            .build(),
    );
    for (game, name) in [
        (folder(inside(&pack, &["Agony"], 9)), "Agony"),
        (folder(root), "Gods"),
    ] {
        let LaunchMedia::Whdload(file) = fixture.plan(&game).media else {
            unreachable!()
        };
        assert!(file.starts_with(&cache));
        assert_eq!(file.file_name().unwrap(), name);
        assert!(file.join(format!("{name}.slave")).is_file());
        assert_eq!(fs::read(file.join("data/disk.1")).unwrap(), b"data");
        assert!(!file.join("Lotus").exists());
    }
}

#[test]
fn floppy_rows() {
    let fixture = Fixture::new("rows-floppy");
    let stick = fixture.stick.root().to_path_buf();
    let cache = fixture.launcher.cache.root().to_path_buf();
    let disk1 = AdfBuilder::new().seed(1).build();
    let disk2 = AdfBuilder::new().seed(2).build();

    // Loose files: the first disk in DF0, all in the disk swapper.
    let loose = fixture.game(floppies(vec![
        fixture.put("Games/Black Crypt/Disk1.adf", &disk1),
        fixture.put("Games/Black Crypt/Disk2.adf", &disk2),
    ]));
    let launch = fixture.launcher.play(&loose);
    assert_eq!(
        launch.hints().disk_swap,
        Some((PadButton::Start, PadButton::RightShoulder))
    );
    assert_eq!(launch.hints().quit_key, HostConfig::QUIT_KEY);
    fixture.finish(&launch);
    let plan = fixture.emulator.plans().pop().unwrap();
    let disks = [
        stick.join("Games/Black Crypt/Disk1.adf"),
        stick.join("Games/Black Crypt/Disk2.adf"),
    ];
    assert_eq!(
        plan.media,
        LaunchMedia::Floppies {
            drives: disks[..1].to_vec(),
            swapper: disks.to_vec(),
        }
    );
    assert!(plan.amiga_drawer.is_some());

    // In one ZIP: member paths, nothing unpacked.
    let zip = fixture.put(
        "Games/Lemmings.zip",
        &ZipBuilder::new().add_file("Lemmings.adf", &disk1).build(),
    );
    let zipped = fixture.game(floppies(vec![inside(&zip, &["Lemmings.adf"], 901_120)]));
    let launch = fixture.launcher.play(&zipped);
    assert_eq!(launch.hints().disk_swap, None);
    fixture.finish(&launch);
    let plan = fixture.emulator.plans().pop().unwrap();
    assert_eq!(
        plan.media,
        LaunchMedia::Floppies {
            drives: vec![stick.join("Games/Lemmings.zip/Lemmings.adf")],
            swapper: Vec::new(),
        }
    );
    assert!(!cache.exists() || fs::read_dir(&cache).unwrap().next().is_none());

    // Inside an ISO, and two containers deep: unpacked and write-protected.
    let iso = fixture.put(
        "Collections/Psygnosis.iso",
        &IsoBuilder::new()
            .add_file("Disks/Shadow1.adf", &disk1)
            .add_file("Disks/Shadow2.adf", &disk2)
            .build(),
    );
    let in_iso = fixture.game(floppies(vec![
        inside(&iso, &["Disks/Shadow1.adf"], 901_120),
        inside(&iso, &["Disks/Shadow2.adf"], 901_120),
    ]));
    let nested = fixture.put(
        "Collections/All.zip",
        &ZipBuilder::new()
            .add_file(
                "Black Crypt.zip",
                &ZipBuilder::new().add_file("Disk1.adf", &disk1).build(),
            )
            .build(),
    );
    let deep = fixture.game(floppies(vec![inside(
        &nested,
        &["Black Crypt.zip", "Disk1.adf"],
        901_120,
    )]));
    for (game, contents) in [(&in_iso, vec![&disk1, &disk2]), (&deep, vec![&disk1])] {
        let LaunchMedia::Floppies { drives, swapper } = fixture.plan(game).media else {
            unreachable!()
        };
        let files = if swapper.is_empty() { drives } else { swapper };
        assert_eq!(files.len(), contents.len());
        for (file, content) in files.iter().zip(contents) {
            assert!(file.starts_with(&cache), "{}", file.display());
            assert_eq!(&fs::read(file).unwrap(), content);
            assert!(fs::metadata(file).unwrap().permissions().readonly());
        }
    }
}

#[test]
fn cd_rows() {
    let fixture = Fixture::new("rows-cd");
    let stick = fixture.stick.root().to_path_buf();
    let cache = fixture.launcher.cache.root().to_path_buf();
    let kickstart = fixture.add_rom(
        "cd32.rom",
        KickstartVersion::V3_1,
        (40, 60),
        &[AmigaModel::Cd32],
        RomRole::Kickstart,
    );
    let extended = fixture.add_rom(
        "cd32ext.rom",
        KickstartVersion::V3_1,
        (40, 60),
        &[AmigaModel::Cd32],
        RomRole::Extended,
    );

    let loose = fixture.game(cd(
        fixture.put("CD32/Fire Force.iso", b"iso"),
        CdFormat::Iso,
        AmigaModel::Cd32,
    ));
    let plan = fixture.plan(&loose);
    assert_eq!(
        plan.media,
        LaunchMedia::Cd {
            image: stick.join("CD32/Fire Force.iso"),
            system: AmigaModel::Cd32
        }
    );
    // The extended ROM follows the Kickstart (K.13).
    assert_eq!(plan.roms, [kickstart.clone(), extended.clone()]);

    // A cue sheet in an archive brings its track files.
    let sheet = "FILE \"Game (Track 01).bin\" BINARY\n  TRACK 01 MODE1/2352\n  INDEX 01 00:00:00\n\
                 FILE \"Game (Track 02).bin\" BINARY\n  TRACK 02 AUDIO\n    INDEX 01 00:00:00\n";
    let zip = fixture.put(
        "CD32/Game.zip",
        &ZipBuilder::new()
            .add_file("CD/Game.cue", sheet.as_bytes())
            .add_file("CD/Game (Track 01).bin", b"data track")
            .add_file("CD/Game (Track 02).bin", b"audio track")
            .add_file("CD/Other.txt", b"not named")
            .build(),
    );
    let packed = fixture.game(cd(
        inside(&zip, &["CD/Game.cue"], sheet.len() as u64),
        CdFormat::Cue,
        AmigaModel::Cd32,
    ));
    let LaunchMedia::Cd { image, .. } = fixture.plan(&packed).media else {
        unreachable!()
    };
    assert!(image.starts_with(&cache));
    assert_eq!(fs::read(&image).unwrap(), sheet.as_bytes());
    let folder = image.parent().unwrap();
    assert_eq!(
        fs::read(folder.join("Game (Track 02).bin")).unwrap(),
        b"audio track"
    );
    assert!(folder.join("Game (Track 01).bin").is_file());
    assert!(!folder.join("Other.txt").exists());
}

#[test]
fn hard_file_rows() {
    let fixture = Fixture::new("rows-hard-file");
    let stick = fixture.stick.root().to_path_buf();
    let cache = fixture.launcher.cache.root().to_path_buf();
    let image = vec![0xA5; 64 << 10];

    let loose = fixture.game(hard_file(fixture.put("Apps/Workbench.hdf", &image)));
    assert_eq!(
        fixture.plan(&loose).media,
        LaunchMedia::HardFile(stick.join("Apps/Workbench.hdf"))
    );

    let seven_zip = fixture.put(
        "Apps/Workbench.7z",
        &SevenZipBuilder::new()
            .add_file("Workbench.hdf", &image)
            .build(),
    );
    let packed = fixture.game(hard_file(inside(
        &seven_zip,
        &["Workbench.hdf"],
        image.len() as u64,
    )));
    let LaunchMedia::HardFile(file) = fixture.plan(&packed).media else {
        unreachable!()
    };
    assert!(file.starts_with(&cache));
    assert_eq!(fs::read(&file).unwrap(), image);
    // Only floppies are write-protected.
    assert!(!fs::metadata(&file).unwrap().permissions().readonly());
}

#[test]
fn unreadable_archive_does_not_start() {
    let fixture = Fixture::new("unreadable");
    let zip = fixture.put("Apps/Broken.zip", b"PK\x03\x04 not really a ZIP");
    let game = fixture.game(hard_file(inside(&zip, &["Broken.hdf"], 100)));
    let launch = fixture.launcher.play(&game);
    fixture.pump_until(|| launch.ended());
    let LaunchPhase::Ended(LaunchOutcome::DidNotStart { reason, log }) = launch.phase().get()
    else {
        panic!("{:?}", launch.phase().get())
    };
    assert_eq!(reason, StartFailure::MediaUnreadable);
    assert!(!log.is_empty());
    let key = launch.draft.as_ref().unwrap().key.clone();
    assert!(!fixture.launcher.cache.folder(&key).exists());
}

#[test]
fn a_second_start_uses_the_unpacked_files() {
    let fixture = Fixture::new("reuse");
    let image = vec![0x11; 4096];
    let zip = fixture.put(
        "Apps/Tool.zip",
        &ZipBuilder::new().add_file("Tool.hdf", &image).build(),
    );
    let game = fixture.game(hard_file(inside(&zip, &["Tool.hdf"], image.len() as u64)));
    let LaunchMedia::HardFile(first) = fixture.plan(&game).media else {
        unreachable!()
    };
    // Changed in the cache: a second unpacking would bring the original back.
    fs::write(&first, b"used").unwrap();
    let LaunchMedia::HardFile(second) = fixture.plan(&game).media else {
        unreachable!()
    };
    assert_eq!(second, first);
    assert_eq!(fs::read(&second).unwrap(), b"used");
}

#[test]
fn rom_folder_has_links_to_the_roms_of_the_start() {
    let fixture = Fixture::new("rom-folder");
    let folder = fixture.data().join("amiberry/ROMs");
    let linked = |folder: &PathBuf| {
        let mut names: Vec<String> = fs::read_dir(folder)
            .unwrap()
            .flatten()
            .filter(|entry| entry.file_type().unwrap().is_symlink())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    };

    // Amiberry put its AROS ROM here once; it stays.
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("aros-rom.bin"), b"aros").unwrap();
    let floppy = fixture.game(floppies(vec![fixture.put("Games/Lemmings.adf", b"adf")]));
    let plan = fixture.plan(&floppy);
    assert_eq!(plan.rom_folder, folder);
    assert_eq!(plan.roms, [fixture.stick.path("Kickstarts/kick13.rom")]);
    assert_eq!(linked(&folder), ["kick13.rom"]);
    assert_eq!(fs::read(folder.join("kick13.rom")).unwrap(), b"kick13.rom");

    // A WHDLoad start gets the Kickstarts but 2.05, with which WHDBooter would build an A600 for
    // the A1200's Kickstart; an encoded one brings its key, also into Amiberry's home, where
    // Amiberry reads it before it scans the folder.
    let encoded = Rc::new(KickstartRom {
        encoded: true,
        path: fixture.stick.add_file("Other/kick13.rom", b"other").into(),
        ..KickstartRom::clone(&fixture.ctx.roms.list().get(0).unwrap())
    });
    fixture.ctx.roms.list().push(encoded);
    fixture.stick.add_file("Other/rom.key", b"key");
    fixture.add_rom(
        "kick205.rom",
        KickstartVersion::V2_05,
        (37, 350),
        &[AmigaModel::A600],
        RomRole::Kickstart,
    );
    let game = fixture.game(whdload(fixture.put("Games/Agony.lha", b"lha")));
    let plan = fixture.plan(&game);
    assert_eq!(plan.roms, [fixture.stick.path("Kickstarts/kick31.rom")]);
    assert_eq!(
        linked(&folder),
        ["2-kick13.rom", "kick13.rom", "kick31.rom", "rom.key"]
    );
    assert_eq!(fs::read(folder.join("rom.key")).unwrap(), b"key");
    let home_key = fixture.data().join("amiberry/rom.key");
    assert_eq!(fs::read(&home_key).unwrap(), b"key");
    assert!(folder.join("aros-rom.bin").is_file());

    // The next start without an encoded ROM takes the key away again.
    fixture.plan(&floppy);
    assert_eq!(linked(&folder), ["kick13.rom"]);
    assert!(!home_key.is_symlink());
}

#[test]
fn saves_go_to_the_stick_or_to_the_device() {
    let fixture = Fixture::new("saves");
    let game = fixture.game(whdload(fixture.put("Games/Agony.lha", b"lha")));
    let saves = fixture.plan(&game).saves;
    let arl = fixture.stick.path(".arl");
    assert_eq!(saves.whdload, arl.join("saves/whdload"));
    assert_eq!(saves.disks, arl.join("saves/disks"));
    assert_eq!(saves.configs, arl.join("emulator/conf"));

    fixture.source.set_writable(false);
    let saves = fixture.plan(&game).saves;
    let device = fixture.data().join("sticks").join(STICK.to_string());
    assert_eq!(saves.states, device.join("saves/states"));
    assert_eq!(saves.screenshots, device.join("saves/screenshots"));
}

#[test]
fn outcomes_and_play_data() {
    let fixture = Fixture::new("outcomes");
    let game = fixture.game(floppies(vec![fixture.put("Games/Lemmings.adf", b"adf")]));
    fixture.emulator.add_outcome(RunOutcome::DidNotStart {
        reason: StartFailure::EndedEarly { code: Some(1) },
        log: vec!["boom".to_string()],
    });
    fixture.emulator.add_outcome(RunOutcome::Crashed {
        log: vec!["crash".to_string()],
    });
    assert_eq!(
        fixture.finish(&fixture.launcher.play(&game)),
        LaunchOutcome::DidNotStart {
            reason: StartFailure::EndedEarly { code: Some(1) },
            log: Rc::from(vec!["boom".to_string()]),
        }
    );
    assert_eq!((game.play_count(), game.last_played()), (0, None));
    assert_eq!(
        fixture.finish(&fixture.launcher.play(&game)),
        LaunchOutcome::Crashed {
            log: Rc::from(vec!["crash".to_string()]),
        }
    );
    assert_eq!(game.play_count(), 1);
    assert!(matches!(
        fixture.finish(&fixture.launcher.play(&game)),
        LaunchOutcome::Normal { .. }
    ));
    assert_eq!(game.play_count(), 2);
}

#[test]
fn whdload_is_fetched_when_the_first_whdload_game_appears() {
    let fixture = Fixture::with_whdload("fetch", WhdloadState::Missing);
    fixture.game(floppies(vec![fixture.put("Games/Lemmings.adf", b"adf")]));
    fixture.pump_for(Duration::from_millis(50));
    assert_eq!(fixture.launcher.whdload().get(), WhdloadState::Missing);
    fixture.game(whdload(fixture.put("Games/Agony.lha", b"lha")));
    assert_eq!(
        fixture.launcher.whdload().get(),
        WhdloadState::Fetching(None)
    );
    fixture.pump_until(|| fixture.launcher.whdload().get() == WhdloadState::Ready);
}

#[test]
fn a_first_start_waits_for_the_checksums() {
    let fixture = Fixture::new("checksums");
    let disk = AdfBuilder::new().bootable().seed(5).build();
    let game = fixture.game(floppies(vec![fixture.put("Games/Lemmings.adf", &disk)]));
    let variant = game.variants().get(0).unwrap();
    variant.set_hashes_known(false);
    let launch = fixture.launcher.play(&game);
    assert_eq!(
        launch.phase().get(),
        LaunchPhase::Preparing(Step::Unpacking, None)
    );
    assert!(matches!(
        fixture.finish(&launch),
        LaunchOutcome::Normal { .. }
    ));
    assert!(variant.hashes_known());

    // Once played, a game starts at once.
    let played = fixture.game(floppies(vec![fixture.put("Games/Zool.adf", &disk)]));
    played.variants().get(0).unwrap().set_hashes_known(false);
    played.set_play_count(1);
    let launch = fixture.launcher.play(&played);
    assert_eq!(
        launch.phase().get(),
        LaunchPhase::Preparing(Step::Starting, None)
    );
    fixture.finish(&launch);
}
