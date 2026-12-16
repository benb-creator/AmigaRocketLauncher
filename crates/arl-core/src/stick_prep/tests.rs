use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use arl_model::{
    CdImage, Cover, CoverKind, Disk, GameId, GameKey, GameRow, HardFile, Hashes, MatchState,
    MetadataState, OnlineKey, ParsedName, RelPath, SourceKind, StickId, TitleKey, VariantId,
    VariantRow, WhdloadPackage, Year,
};
use arl_platform::{FakePlatform, VolumeInfo};
use arl_testkit::{AdfBuilder, DmsBuilder, StickTree, ZipBuilder};

use super::*;
use crate::context::TestHome;
use crate::{Environment, JobState};

const GAMES: StickId = StickId([1; 16]);
const THEA: StickId = StickId([2; 16]);

/// The sample stick of `arl-testkit` as a source, and an empty FAT32 stick as the target.
struct Fixture {
    ctx: Context,
    prep: Rc<StickPrep>,
    platform: Arc<FakePlatform>,
    games: StickTree,
    thea: StickTree,
    target: Rc<Source>,
    next: Cell<u32>,
    _home: TestHome,
}

impl Fixture {
    fn new(name: &str) -> Fixture {
        let home = TestHome::new(&format!("prep-{name}"));
        let platform = Arc::new(FakePlatform::new(home.path()));
        let ctx = Context::new(Environment {
            platform: platform.clone(),
            ..Environment::for_tests(home.path())
        });
        let games = StickTree::at(&home.path().join("games"));
        games.add_sample();
        let thea = StickTree::at(&home.path().join("thea"));
        for (id, tree, name) in [(GAMES, &games, "GAMES"), (THEA, &thea, "THEA")] {
            let source = Source::new(
                SourceId::Stick(id),
                SourceKind::Stick,
                name.into(),
                Some(tree.root().into()),
                None,
            );
            source.set_writable(true);
            ctx.library.sources().push(source);
        }
        let target = ctx.library.sources().snapshot()[1].clone();
        let fixture = Fixture {
            prep: StickPrep::new(&ctx),
            ctx,
            platform,
            games,
            thea,
            target,
            next: Cell::new(1),
            _home: home,
        };
        fixture.set_file_system("vfat");
        fixture
    }

    fn set_file_system(&self, name: &str) {
        self.platform.set_volumes(vec![VolumeInfo {
            mount: self.thea.root().to_path_buf(),
            label: "THEA".into(),
            file_system: name.into(),
            serial: None,
            capacity: 32 << 30,
            free: 16 << 30,
            read_only: false,
            removable: true,
        }]);
    }

    /// A file on the games stick.
    fn file(&self, path: &str) -> FileRef {
        FileRef {
            source: SourceId::Stick(GAMES),
            path: RelPath::new(path),
            inner: Vec::new(),
            size: fs::metadata(self.games.path(path)).map_or(0, |found| found.len()),
            mtime: Timestamp(0),
        }
    }

    /// A member of an archive on the games stick, with the size the scan recorded.
    fn member(&self, path: &str, inner: &[&str], size: u64) -> FileRef {
        FileRef {
            inner: inner.iter().map(|name| name.to_string()).collect(),
            size,
            ..self.file(path)
        }
    }

    /// A copy of the game `title` on the source of its first file; the game is made by the first.
    fn game(&self, title: &str, kind: Kind, media: Media) -> Rc<Game> {
        self.game_with(title, kind, media, |_| {})
    }

    fn game_with(
        &self,
        title: &str,
        kind: Kind,
        media: Media,
        change: impl FnOnce(&mut GameRow),
    ) -> Rc<Game> {
        let id = self.next.get();
        self.next.set(id + 1);
        let mut game = GameRow {
            id: GameId(id),
            key: GameKey::Title {
                key: TitleKey::of(title),
                year: None,
                kind,
            },
            title: title.into(),
            sort_title: title.to_lowercase().into(),
            kind,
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
        change(&mut game);
        let variant = VariantRow {
            id: VariantId(id),
            source: media.files()[0].source.clone(),
            folder: RelPath::new("Games"),
            media,
            name: ParsedName::default(),
            languages: Arc::new([]),
            licence: None,
            hashes_known: false,
            embedded_ids: Vec::new(),
            settings: Vec::new(),
        };
        self.ctx.library.add(variant, game).0
    }

    fn plan(&self) -> PrepPlan {
        let plan = Rc::new(RefCell::new(None));
        self.prep.plan(&self.target, {
            let plan = plan.clone();
            move |made| *plan.borrow_mut() = Some(made)
        });
        self.pump_until(|| plan.borrow().is_some());
        plan.take().unwrap()
    }

    fn run(&self, plan: PrepPlan) -> (Rc<Job>, Rc<PrepResult>) {
        self.prep.result().set(None);
        let job = self.prep.start(plan);
        self.pump_until(|| job.state().is_ended());
        (job, self.prep.result().get().expect("a result"))
    }

    fn pump_until(&self, done: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !done() {
            assert!(Instant::now() < deadline, "timed out");
            self.ctx.jobs.wait(Some(Duration::from_millis(10)));
            self.ctx.jobs.pump(Duration::from_secs(1));
            self.ctx.turn.flush();
        }
    }

    /// The files on the target outside the catalog, relative, with `/`.
    fn written(&self) -> Vec<String> {
        fn walk(folder: &Path, root: &Path, files: &mut Vec<String>) {
            for entry in fs::read_dir(folder).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(&path, root, files);
                } else {
                    files.push(
                        path.strip_prefix(root)
                            .unwrap()
                            .to_string_lossy()
                            .replace('\\', "/"),
                    );
                }
            }
        }
        let mut files = Vec::new();
        walk(self.thea.root(), self.thea.root(), &mut files);
        files.retain(|file| !file.starts_with("ARL/"));
        files.sort();
        files
    }
}

fn whdload(file: FileRef, packed: WhdloadPacking) -> Media {
    Media::Whdload(WhdloadPackage {
        file,
        packed,
        slaves: Vec::new(),
        hashes: Hashes::default(),
    })
}

fn floppies(disks: Vec<(FileRef, DiskImage)>) -> Media {
    let disks = disks
        .into_iter()
        .enumerate()
        .map(|(index, (file, image))| Disk {
            file,
            image,
            index: index as u8,
            label: None,
            volume_name: None,
            bootable: index == 0,
            hashes: Hashes::default(),
        })
        .collect();
    Media::Floppies(arl_model::FloppySet {
        disks,
        save_disks: Vec::new(),
        total: None,
    })
}

fn cd(file: FileRef, image: CdFormat) -> Media {
    Media::Cd(CdImage {
        file,
        image,
        system: AmigaModel::Cd32,
        audio_tracks: false,
    })
}

fn titles(games: &[Rc<Game>]) -> Vec<String> {
    let mut titles: Vec<String> = games.iter().map(|game| game.title().to_string()).collect();
    titles.sort();
    titles
}

/// The disk the sample stick packs into `Games/Zeta (1989)(Synthetic).dms`.
fn zeta() -> Vec<u8> {
    AdfBuilder::new().bootable().volume("Zeta").seed(0).build()
}

/// The sample stick and more: what THEA1200 loads, what is converted, what cannot go.
fn sample(f: &Fixture) {
    use DiskImage::{Adf, Dms};
    use WhdloadPacking::{Folder, Lha};
    let adf = |path: &str| (f.file(path), Adf);
    f.game("Alpha", Kind::Game, whdload(f.file("Games/Alpha.lha"), Lha));
    f.game(
        "Beta",
        Kind::Game,
        whdload(f.file("Games/Beta_v2.0_AGA.lha"), Lha),
    );
    f.game("Gamma", Kind::Game, whdload(f.file("Games/Gamma"), Folder));
    f.game(
        "Delta",
        Kind::Game,
        floppies(vec![
            adf("Games/Delta (1990)(Synthetic)(Disk 1 of 2).adf"),
            adf("Games/Delta (1990)(Synthetic)(Disk 2 of 2).adf"),
        ]),
    );
    f.game(
        "Epsilon",
        Kind::Game,
        floppies(vec![adf("Games/Epsilon (1991)(Synthetic).adf")]),
    );
    let zeta = (f.file("Games/Zeta (1989)(Synthetic).dms"), Dms);
    f.game("Zeta", Kind::Demo, floppies(vec![zeta]));
    let eta = |size| {
        f.member(
            "Games/Eta (1992)(Synthetic).zip",
            &["Eta (1992)(Synthetic).adf"],
            size,
        )
    };
    f.game("Eta", Kind::Game, floppies(vec![(eta(901_120), Adf)]));
    let theta = f.member(
        "Games/Theta (1993)(Synthetic).7z",
        &["Theta (1993)(Synthetic).adf"],
        901_120,
    );
    f.game("Theta", Kind::Application, floppies(vec![(theta, Adf)]));
    f.game(
        "Iota",
        Kind::Game,
        cd(f.file("Games/Iota (1994)(Synthetic).iso"), CdFormat::Iso),
    );

    let encrypted = DmsBuilder::new(&AdfBuilder::new().seed(5).build())
        .password("secret")
        .build();
    f.games.add_file("Games/Kappa.dms", &encrypted);
    f.game(
        "Kappa",
        Kind::Game,
        floppies(vec![(f.file("Games/Kappa.dms"), Dms)]),
    );
    f.games.add_file("Games/Lambda.ipf", b"CAPS");
    f.game(
        "Lambda",
        Kind::Game,
        floppies(vec![(f.file("Games/Lambda.ipf"), DiskImage::Ipf)]),
    );
    let online = FileRef {
        source: SourceId::Online(OnlineKey("amigaland".into())),
        ..f.file("Mu.lha")
    };
    f.game("Mu", Kind::Game, whdload(online, Lha));
    let cue = "FILE \"nu.bin\" BINARY\r\n  TRACK 01 MODE1/2352\r\n    INDEX 01 00:00:00\r\n";
    let nu = ZipBuilder::new()
        .add_file("Nu/Nu.cue", cue.as_bytes())
        .add_file("Nu/Nu.bin", &[7; 4704])
        .build();
    f.games.add_file("Games/Nu.zip", &nu);
    f.game(
        "Nu",
        Kind::Game,
        cd(
            f.member("Games/Nu.zip", &["Nu/Nu.cue"], cue.len() as u64),
            CdFormat::Cue,
        ),
    );
    let disk = |seed| DmsBuilder::new(&AdfBuilder::new().seed(seed).build()).build();
    let xi = ZipBuilder::new()
        .add_file("Xi 1.dms", &disk(11))
        .add_file("Xi 2.dms", &disk(12))
        .build();
    f.games.add_file("Games/Xi.zip", &xi);
    let xi = |name: &str| (f.member("Games/Xi.zip", &[name], 0), Dms);
    f.game(
        "Xi",
        Kind::Game,
        floppies(vec![xi("Xi 1.dms"), xi("Xi 2.dms")]),
    );
    // The chosen copy is encrypted; the other one goes.
    f.game(
        "Omicron",
        Kind::Game,
        floppies(vec![(f.file("Games/Kappa.dms"), Dms)]),
    );
    f.game(
        "Omicron",
        Kind::Game,
        floppies(vec![adf("Games/Epsilon (1991)(Synthetic).adf")]),
    );
    f.game("Pi", Kind::Game, floppies(vec![(eta(5 << 30), Adf)]));
    f.game("Rho", Kind::Game, whdload(f.file("Games/Rho.lha"), Lha));
    f.games.add_file("Games/Sigma.hda", b"RDSK and more");
    let sigma = Media::HardFile(HardFile {
        file: f.file("Games/Sigma.hda"),
        partitioned: true,
    });
    f.game("Sigma", Kind::Application, sigma);
}

#[test]
fn prepares_a_stick_with_only_accepted_formats() {
    let f = Fixture::new("sample");
    sample(&f);
    let plan = f.plan();
    assert_eq!(
        titles(&plan.copy),
        [
            "Alpha", "Beta", "Delta", "Epsilon", "Iota", "Omicron", "Sigma"
        ]
    );
    assert_eq!(titles(&plan.convert), ["Eta", "Nu", "Theta", "Xi", "Zeta"]);
    let mut impossible: Vec<(String, PrepObstacle)> = plan
        .impossible
        .iter()
        .map(|(game, obstacle)| (game.title().to_string(), *obstacle))
        .collect();
    impossible.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        impossible,
        [
            ("Gamma".to_string(), PrepObstacle::UnsupportedWhdload),
            ("Kappa".to_string(), PrepObstacle::EncryptedDms),
            ("Lambda".to_string(), PrepObstacle::UnsupportedImage),
            ("Mu".to_string(), PrepObstacle::OnlineOnly),
            ("Pi".to_string(), PrepObstacle::TooLarge),
            ("Rho".to_string(), PrepObstacle::Unreadable),
        ]
    );
    assert_eq!(plan.free, 16 << 30);
    assert!(!plan.package);
    let needed = plan.needed;

    let (job, result) = f.run(plan);
    assert_eq!(job.state(), JobState::Done);
    assert_eq!(
        (result.copied, result.converted, result.failed.len()),
        (7, 5, 0)
    );

    let written = f.written();
    let sizes = written
        .iter()
        .map(|file| fs::metadata(f.thea.path(file)).unwrap().len());
    assert_eq!(sizes.sum::<u64>(), needed);
    for file in &written {
        let extension = file.rsplit_once('.').map_or("", |(_, extension)| extension);
        // `.bin` only as the track of a cue sheet.
        let accepted = ["lha", "adf", "hdf", "iso", "cue", "m3u"].contains(&extension)
            || file == "Games/N/Nu/nu.bin";
        assert!(accepted, "{file} is not for THEA1200");
    }
    for playlist in ["Games/D/Delta.m3u", "Games/X/Xi.m3u"] {
        let text = fs::read_to_string(f.thea.path(playlist)).unwrap();
        let disks: Vec<&str> = text.lines().collect();
        assert_eq!(disks.len(), 2, "{text}");
        for disk in disks {
            assert!(disk.ends_with(".adf") && !disk.contains('\\'));
            let folder = playlist.rsplit_once('/').unwrap().0;
            let image = fs::read(f.thea.path(&format!("{folder}/{disk}"))).unwrap();
            assert_eq!(image.len(), 901_120);
        }
    }
    let read = |tree: &StickTree, path: &str| fs::read(tree.path(path)).unwrap();
    assert_eq!(
        read(&f.thea, "Games/A/Alpha.lha"),
        read(&f.games, "Games/Alpha.lha")
    );
    assert_eq!(
        read(&f.thea, "Games/B/Beta.lha"),
        read(&f.games, "Games/Beta_v2.0_AGA.lha")
    );
    assert_eq!(read(&f.thea, "Demos/Z/Zeta.adf"), zeta());
    assert!(written.contains(&"Programs/T/Theta.adf".to_string()));
    assert!(written.contains(&"Programs/S/Sigma.hdf".to_string()));
    assert_eq!(read(&f.thea, "Games/N/Nu/nu.bin"), [7; 4704]);
    assert!(f.thea.path("Games/N/Nu/Nu.cue").is_file());
    assert!(f.thea.path("Games/I/Iota.iso").is_file());
    assert!(
        !written
            .iter()
            .any(|file| file.ends_with(SafeFile::TEMP_SUFFIX))
    );

    let catalog = StickCatalog::read(&f.thea.path(StickCatalog::FOLDER)).unwrap();
    let names: Vec<&str> = catalog
        .games
        .iter()
        .map(|game| game.title.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "Alpha", "Beta", "Delta", "Epsilon", "Eta", "Iota", "Nu", "Omicron", "Sigma", "Theta",
            "Xi", "Zeta"
        ]
    );
    assert!(
        catalog
            .games
            .iter()
            .all(|game| f.thea.path(&game.path).is_file())
    );
    let delta = &catalog.games[2];
    assert_eq!(
        (delta.format, delta.disks, delta.path.as_str()),
        (CatalogFormat::FloppyPlaylist, 2, "Games/D/Delta.m3u")
    );
    assert_eq!(catalog.games[0].format, CatalogFormat::WhdloadArchive);
    let folders: Vec<&str> = catalog
        .categories
        .iter()
        .filter(|category| category.tree == CatalogTree::Folders && category.parent.is_none())
        .map(|category| category.name.as_str())
        .collect();
    assert_eq!(folders, ["Games", "Programs", "Demos"]);

    // Again: everything is there, and nothing is written twice.
    let again = f.plan();
    assert!(again.copy.is_empty() && again.convert.is_empty());
    assert_eq!((again.needed, again.impossible.len()), (0, 6));
    let (_, result) = f.run(again);
    assert_eq!((result.copied, result.converted), (0, 0));
    assert_eq!(f.written(), written);
    let catalog = StickCatalog::read(&f.thea.path(StickCatalog::FOLDER)).unwrap();
    assert_eq!(catalog.games.len(), 12);
}

#[test]
fn exfat_takes_large_files_and_the_package_is_found() {
    let f = Fixture::new("exfat");
    f.set_file_system("exfat");
    f.thea.add_file("THEA1200/version.txt", b"Version 1.0.0");
    let eta = f.member(
        "Games/Eta (1992)(Synthetic).zip",
        &["Eta (1992)(Synthetic).adf"],
        5 << 30,
    );
    f.game("Pi", Kind::Game, floppies(vec![(eta, DiskImage::Adf)]));
    let plan = f.plan();
    assert_eq!(titles(&plan.convert), ["Pi"]);
    assert!(plan.package);
}

#[test]
fn genre_folders_and_categories() {
    let f = Fixture::new("genres");
    f.prep.folders().set(PrepFolders::Genres);
    f.game_with(
        "Alpha",
        Kind::Game,
        whdload(f.file("Games/Alpha.lha"), WhdloadPacking::Lha),
        |game| {
            game.genre = Some(GenreId("shooter/run-and-gun".into()));
            game.year = Some(Year(1990));
            game.publisher = Some("Synthetic".into());
        },
    );
    f.game(
        "Beta",
        Kind::Game,
        whdload(f.file("Games/Beta_v2.0_AGA.lha"), WhdloadPacking::Lha),
    );
    let plan = f.plan();
    f.run(plan);
    assert_eq!(
        f.written(),
        ["Games/Other/Beta.lha", "Games/Shooter/Alpha.lha"]
    );

    let catalog = StickCatalog::read(&f.thea.path(StickCatalog::FOLDER)).unwrap();
    let alpha = &catalog.games[0];
    let genre = &catalog.categories[usize::from(alpha.genre.unwrap())];
    let parent = &catalog.categories[usize::from(genre.parent.unwrap())];
    assert_eq!(
        (parent.name.as_str(), genre.name.as_str()),
        ("Shooter", "Run and gun")
    );
    assert_eq!(genre.games, [0]);
    let named = |tree: CatalogTree| {
        let category = catalog
            .categories
            .iter()
            .find(|category| category.tree == tree)
            .unwrap();
        (category.name.as_str(), category.games.clone())
    };
    assert_eq!(named(CatalogTree::Years), ("1990", vec![0]));
    assert_eq!(named(CatalogTree::Publishers), ("Synthetic", vec![0]));
    assert_eq!(catalog.games[1].genre, None);
}

#[test]
fn large_folders_are_split() {
    let f = Fixture::new("split");
    for i in 0..205u32 {
        let title = format!("A{} {i:03}", char::from(b'a' + (i / 10) as u8));
        f.games.add_file(&format!("Many/{title}.lha"), b"-lh5-");
        f.game(
            &title,
            Kind::Game,
            whdload(f.file(&format!("Many/{title}.lha")), WhdloadPacking::Lha),
        );
    }
    let plan = f.plan();
    assert_eq!(plan.copy.len(), 205);
    let folders: HashSet<String> = plan
        .works
        .iter()
        .map(|(_, work)| work.folder.clone())
        .collect();
    let mut folders: Vec<String> = folders.into_iter().collect();
    folders.sort();
    assert_eq!(folders, ["Games/A/AA-AT", "Games/A/AU-AU"]);
}

#[test]
fn files_on_the_target_stay_and_names_stay_unique() {
    let f = Fixture::new("in-place");
    let lha = fs::read(f.games.path("Games/Alpha.lha")).unwrap();
    f.thea.add_file("Games/A/Alpha.lha", &lha);
    let mine = FileRef {
        source: SourceId::Stick(THEA),
        path: RelPath::new("Games/A/Alpha.lha"),
        ..f.file("Games/Alpha.lha")
    };
    f.game("Alpha", Kind::Game, whdload(mine, WhdloadPacking::Lha));
    // Another game of the same name, from another year.
    f.game_with(
        "Alpha",
        Kind::Game,
        whdload(f.file("Games/Beta_v2.0_AGA.lha"), WhdloadPacking::Lha),
        |game| {
            game.key = GameKey::Title {
                key: TitleKey::of("Alpha"),
                year: Some(Year(1995)),
                kind: Kind::Game,
            };
        },
    );
    let plan = f.plan();
    assert_eq!(plan.copy.len(), 1);
    let paths: Vec<String> = plan
        .works
        .iter()
        .map(|(_, work)| work.entry.game.path.clone())
        .collect();
    assert_eq!(paths, ["Games/A/Alpha.lha", "Games/A/Alpha (2).lha"]);
    f.run(plan);
    assert_eq!(f.written(), ["Games/A/Alpha (2).lha", "Games/A/Alpha.lha"]);
    let copied = fs::read(f.thea.path("Games/A/Alpha (2).lha")).unwrap();
    assert_eq!(
        copied,
        fs::read(f.games.path("Games/Beta_v2.0_AGA.lha")).unwrap()
    );
}

#[test]
fn covers_made_once_and_old_ones_removed() {
    let f = Fixture::new("covers");
    let calls = Arc::new(AtomicUsize::new(0));
    f.prep.set_cover_encoder({
        let calls = calls.clone();
        Arc::new(move |bytes: &[u8], width: u32, height: u32| {
            calls.fetch_add(1, Ordering::Relaxed);
            (bytes == b"PNG" && (width, height) == StickCatalog::COVER_SIZE)
                .then(|| b"FORM".to_vec())
        })
    });
    let image = f.games.add_file("Covers/Alpha.png", b"PNG");
    let alpha = f.game_with(
        "Alpha",
        Kind::Game,
        whdload(f.file("Games/Alpha.lha"), WhdloadPacking::Lha),
        |game| {
            game.cover = Cover {
                image: Some(image.into()),
                kind: CoverKind::BoxFront,
                ..Cover::default()
            };
        },
    );
    f.game(
        "Beta",
        Kind::Game,
        whdload(f.file("Games/Beta_v2.0_AGA.lha"), WhdloadPacking::Lha),
    );
    let covers = f.thea.path(&format!("{}/covers", StickCatalog::FOLDER));
    f.thea
        .add_file(&format!("{}/covers/999.iff", StickCatalog::FOLDER), b"old");

    f.run(f.plan());
    let name = format!("{}.iff", alpha.id().0);
    assert_eq!(fs::read(covers.join(&name)).unwrap(), b"FORM");
    assert!(!covers.join("999.iff").exists());
    let catalog = StickCatalog::read(&f.thea.path(StickCatalog::FOLDER)).unwrap();
    assert_eq!(
        (
            catalog.games[0].cover.as_str(),
            catalog.games[1].cover.as_str()
        ),
        (name.as_str(), "")
    );

    f.run(f.plan());
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    let catalog = StickCatalog::read(&f.thea.path(StickCatalog::FOLDER)).unwrap();
    assert_eq!(catalog.games[0].cover, name);
}

#[test]
fn file_names_for_fat() {
    assert_eq!(
        fat_name("Monkey Island 2: LeChuck's Revenge"),
        "Monkey Island 2 - LeChuck's Revenge"
    );
    assert_eq!(fat_name("What?* \"Now\" <AGA>"), "What 'Now' AGA");
    assert_eq!(fat_name("AC/DC\tLive. "), "AC-DC Live");
    assert_eq!(fat_name("..."), "Untitled");
    assert_eq!(fat_name(&"x".repeat(300)).len(), 100);
    assert_eq!(genre_name("run-and-gun"), "Run and gun");

    let mut names = Names::default();
    assert_eq!(names.add("Games/A", "Agony"), "Agony");
    assert_eq!(names.add("Games/A", "AGONY"), "AGONY (2)");
    assert_eq!(names.add("Games/A", "Agony"), "Agony (3)");
    assert_eq!(names.add("Games/B", "Agony"), "Agony");
}
