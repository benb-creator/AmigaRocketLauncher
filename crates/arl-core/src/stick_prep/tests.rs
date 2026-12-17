use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use arl_model::{
    AmigaModel, CdImage, Cover, Disk, GameId, GameKey, GameRow, HardFile, Hashes, KnownId,
    MatchState, MetadataState, OnlineKey, ParsedName, RelPath, SourceKind, StickId, TitleKey,
    VariantId, VariantRow, WhdloadPackage, Year,
};
use arl_model::{CategoryName, TreeId};
use arl_observable::Observable;
use arl_platform::{FakePlatform, VolumeInfo};
use arl_store::catalog::{CatalogLaunch, MadeFrom, Returns, TreeKind};
use arl_store::stick_state::{StateGame, StickState};
use arl_testkit::{
    AdfBuilder, DmsBuilder, HardDiskBuilder, LhaBuilder, SlaveBuilder, StickTree, ZipBuilder,
};

use super::*;
use crate::context::TestHome;
use crate::{Environment, JobChange, JobState};

/// English words, and a painter that fills pictures with one byte and counts what it draws.
#[derive(Default)]
struct TestLook {
    drawn: Arc<AtomicUsize>,
}

impl StickLook for TestLook {
    fn tree(&self, tree: TreeId) -> String {
        match tree {
            TreeId::RecentlyPlayed => "Recently played",
            TreeId::All => "All games",
            TreeId::AmigaModel => "Amiga model",
            TreeId::AppsAndDemos => "Apps and demos",
            _ => return format!("{tree:?}"),
        }
        .to_string()
    }

    fn tab(&self, tree: TreeId) -> String {
        match tree {
            TreeId::RecentlyPlayed => "Recent".to_string(),
            TreeId::All => "All".to_string(),
            tree => self.tree(tree),
        }
    }

    fn browse_by(&self) -> String {
        "Browse by".to_string()
    }

    fn category(&self, name: &CategoryName) -> String {
        match name {
            CategoryName::Genre(genre) if &*genre.0 == "unknown" => "Genre not known".to_string(),
            CategoryName::Genre(genre) => {
                genre_name(genre.0.rsplit('/').next().unwrap_or_default())
            }
            CategoryName::Decade(year) => format!("{year}s"),
            CategoryName::Year(year) => year.0.to_string(),
            CategoryName::Text(text) => text.to_string(),
            name => format!("{name:?}"),
        }
    }

    fn games(&self, count: u32) -> String {
        format!("{count} games")
    }

    fn all(&self) -> String {
        "All".to_string()
    }

    fn reason(&self, obstacle: StartObstacle) -> String {
        format!("{obstacle:?}")
    }

    fn credit(&self, source: &str, licence: &str) -> String {
        format!("From {source}, {licence}")
    }

    fn cover_label(&self, _game: &Game) -> Option<String> {
        None
    }

    fn version(&self) -> u32 {
        1
    }

    fn painter(&self, _data: &Path) -> Box<dyn StickPainter> {
        Box::new(TestPainter(self.drawn.clone()))
    }
}

struct TestPainter(Arc<AtomicUsize>);

impl TestPainter {
    fn picture(&self, (width, height): (u16, u16), byte: u8) -> Vec<u8> {
        self.0.fetch_add(1, Ordering::Relaxed);
        vec![byte; usize::from(width) * usize::from(height) * 2]
    }
}

impl StickPainter for TestPainter {
    fn game(&mut self, _art: &GameArt) -> GamePictures {
        GamePictures {
            tile: self.picture(StickCatalog::TILE, 1),
            cover: self.picture(StickCatalog::COVER, 2),
            ambient: 0x1234,
        }
    }

    fn category(&mut self, _name: &str, _count: &str, _covers: &[GameArt]) -> Vec<u8> {
        self.picture(StickCatalog::TILE, 3)
    }

    fn all(&mut self, _word: &str, _count: &str) -> Vec<u8> {
        self.picture(StickCatalog::TILE, 4)
    }

    fn ui(&mut self) -> Vec<(String, Vec<u8>)> {
        vec![("meta.fnt".to_string(), b"ARLF".to_vec())]
    }
}

const GAMES: StickId = StickId([1; 16]);
const THEA: StickId = StickId([2; 16]);

/// The sample stick of `arl-testkit` as a source, and an empty FAT32 stick as the target.
struct Fixture {
    ctx: Context,
    prep: Rc<StickPrep>,
    /// Pictures drawn so far.
    drawn: Arc<AtomicUsize>,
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
        // An install with the repository's scripts and nothing built, so that a build in the
        // repository changes no test; tests add the front end's other files.
        let tests = Environment::for_tests(home.path());
        let install = home.path().join("install");
        let scripts = install.join("amiga/scripts");
        fs::create_dir_all(&scripts).unwrap();
        for entry in fs::read_dir(tests.install.root.join("amiga/scripts")).unwrap() {
            let entry = entry.unwrap();
            fs::copy(entry.path(), scripts.join(entry.file_name())).unwrap();
        }
        let ctx = Context::new(Environment {
            platform: platform.clone(),
            install: crate::Install {
                root: install,
                data: tests.install.data.clone(),
            },
            ..tests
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
            drawn: Arc::default(),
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
        let look = Rc::new(TestLook {
            drawn: self.drawn.clone(),
        });
        self.prep.plan(&self.target, look, {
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
    f.prep.target().set(PrepTarget::TheaMenu);
    sample(&f);
    let plan = f.plan();
    assert_eq!(
        titles(&plan.copy),
        [
            "Alpha", "Beta", "Delta", "Epsilon", "Iota", "Omicron", "Sigma"
        ]
    );
    assert_eq!(
        titles(&plan.convert),
        ["Eta", "Gamma", "Nu", "Theta", "Xi", "Zeta"]
    );
    let mut impossible: Vec<(String, PrepObstacle)> = plan
        .impossible
        .iter()
        .map(|(game, obstacle)| (game.title().to_string(), *obstacle))
        .collect();
    impossible.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        impossible,
        [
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
        (7, 6, 0)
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
    // A drawer goes on the stick as its archive, with its icon.
    let mut gamma =
        Containers::open_path(&f.thea.path("Games/G/Gamma.lha"), &[], &Limits::default()).unwrap();
    let slave = gamma.entry("Gamma/Gamma.slave").unwrap();
    assert_eq!(
        gamma.read(&slave, 1 << 20).unwrap(),
        read(&f.games, "Games/Gamma/Gamma.slave")
    );
    assert!(gamma.entry("Gamma").unwrap().is_folder);
    assert!(gamma.entry("Gamma.info").is_ok());
    assert!(
        !written
            .iter()
            .any(|file| file.ends_with(SafeFile::TEMP_SUFFIX))
    );

    // The THEA1200's own menu needs no catalog.
    assert!(!f.thea.path("ARL").exists());

    // Again: everything is there, and nothing is written twice.
    let again = f.plan();
    assert!(again.copy.is_empty() && again.convert.is_empty());
    assert_eq!((again.needed, again.impossible.len()), (0, 5));
    let (_, result) = f.run(again);
    assert_eq!((result.copied, result.converted), (0, 0));
    assert_eq!(f.written(), written);
}

#[test]
fn exfat_takes_large_files_and_the_package_is_found() {
    let f = Fixture::new("exfat");
    f.prep.target().set(PrepTarget::TheaMenu);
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
    let alpha = whdload(f.file("Games/Alpha.lha"), WhdloadPacking::Lha);
    f.game_with(
        "Alpha",
        Kind::Game,
        slaves(alpha, &["Alpha.slave"]),
        |game| {
            game.genre = Some(GenreId("shooter/run-and-gun".into()));
            game.year = Some(Year(1990));
            game.publisher = Some("Synthetic".into());
        },
    );
    let beta = whdload(f.file("Games/Beta_v2.0_AGA.lha"), WhdloadPacking::Lha);
    f.game("Beta", Kind::Game, slaves(beta, &["Beta.slave"]));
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
    let named = |tree: &str| {
        let tree = catalog
            .trees
            .iter()
            .position(|found| found.name == tree)
            .unwrap();
        let category = (catalog.categories.iter().rev())
            .find(|category| usize::from(category.tree) == tree)
            .unwrap();
        (category.name.as_str(), category.games.clone())
    };
    assert_eq!(named("Years"), ("1990", vec![0]));
    assert_eq!(named("Publishers"), ("Synthetic", vec![0]));
    // Beta has no genre: it is under "Genre not known", after Shooter.
    let unknown = &catalog.categories[usize::from(catalog.games[1].genre.unwrap())];
    assert_eq!(
        (unknown.parent, unknown.name.as_str()),
        (None, "Genre not known")
    );
}

#[test]
fn large_folders_are_split() {
    let f = Fixture::new("split");
    f.prep.target().set(PrepTarget::TheaMenu);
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
    f.prep.target().set(PrepTarget::TheaMenu);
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
    let targets: Vec<Vec<&str>> = (plan.works.iter())
        .map(|(_, work)| {
            work.pieces
                .iter()
                .map(|piece| piece.target.as_str())
                .collect()
        })
        .collect();
    assert_eq!(targets, [vec![], vec!["Games/A/Alpha (2).lha"]]);
    f.run(plan);
    assert_eq!(f.written(), ["Games/A/Alpha (2).lha", "Games/A/Alpha.lha"]);
    let copied = fs::read(f.thea.path("Games/A/Alpha (2).lha")).unwrap();
    assert_eq!(
        copied,
        fs::read(f.games.path("Games/Beta_v2.0_AGA.lha")).unwrap()
    );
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

/// What the ARL target cannot start, and what it does with the rest.
fn arl_sample(f: &Fixture) {
    use DiskImage::{Adf, Ipf};
    let adf = |path: &str| (f.file(path), Adf);
    let install = |title: &str, file: &str, packed| {
        let media = slaves(whdload(f.file(file), packed), &[&format!("{title}.slave")]);
        f.game(title, Kind::Game, media);
    };
    install("Alpha", "Games/Alpha.lha", WhdloadPacking::Lha);
    install("Beta", "Games/Beta_v2.0_AGA.lha", WhdloadPacking::Lha);
    install("Gamma", "Games/Gamma", WhdloadPacking::Folder);
    f.game(
        "Delta",
        Kind::Game,
        floppies(vec![
            adf("Games/Delta (1990)(Synthetic)(Disk 1 of 2).adf"),
            adf("Games/Delta (1990)(Synthetic)(Disk 2 of 2).adf"),
        ]),
    );
    f.games.add_file("Games/Lambda.ipf", b"CAPS");
    f.game(
        "Lambda",
        Kind::Game,
        floppies(vec![(f.file("Games/Lambda.ipf"), Ipf)]),
    );
    f.game(
        "Iota",
        Kind::Game,
        cd(f.file("Games/Iota (1994)(Synthetic).iso"), CdFormat::Iso),
    );
    f.games.add_file("Games/Sigma.hdf", b"DOS\0 and more");
    let sigma = Media::HardFile(HardFile {
        file: f.file("Games/Sigma.hdf"),
        partitioned: false,
    });
    f.game("Sigma", Kind::Game, sigma);
    let online = FileRef {
        source: SourceId::Online(OnlineKey("amigaland".into())),
        ..f.file("Mu.lha")
    };
    f.game("Mu", Kind::Game, whdload(online, WhdloadPacking::Lha));
    f.games.add_file("Games/Nu.lzx", b"LZX");
    f.game(
        "Nu",
        Kind::Game,
        whdload(f.file("Games/Nu.lzx"), WhdloadPacking::Lzx),
    );
    let kick = SlaveBuilder::new()
        .kickstart("34005.A500", 262_144, 0xF9E3)
        .build();
    let kappa = LhaBuilder::new()
        .add_file("Kappa/Kappa.slave", &kick)
        .build();
    f.games.add_file("Games/Kappa.lha", &kappa);
    let kappa = whdload(f.file("Games/Kappa.lha"), WhdloadPacking::Lha);
    f.game("Kappa", Kind::Game, slaves(kappa, &["Kappa.slave"]));
    let odd = LhaBuilder::new()
        .add_file("Omega/Omega.slave", &SlaveBuilder::new().build())
        .add_file("Omega/data/Why?", b"?")
        .build();
    f.games.add_file("Games/Omega.lha", &odd);
    let omega = whdload(f.file("Games/Omega.lha"), WhdloadPacking::Lha);
    f.game("Omega", Kind::Game, slaves(omega, &["Omega.slave"]));
}

/// A WHDLoad copy with the slaves the scan found in it.
fn slaves(media: Media, names: &[&str]) -> Media {
    let Media::Whdload(mut package) = media else {
        unreachable!("a WHDLoad copy")
    };
    package.slaves = (names.iter())
        .map(|name| arl_model::SlaveInfo {
            name: name.to_string(),
            needs_aga: false,
            needs_68020: false,
            title: None,
        })
        .collect();
    Media::Whdload(package)
}

/// WHDLoad, as ARL fetches it.
fn fetch_whdload(f: &Fixture) {
    let whdboot = f.ctx.environment.paths.data.join("amiberry/whdboot");
    fs::create_dir_all(&whdboot).unwrap();
    fs::write(
        whdboot.join("WHDLoad"),
        b"\0$VER: WHDLoad 20.1 (13.10.2026)\0",
    )
    .unwrap();
}

/// The titles and reasons of a plan's games ARL cannot start, by title.
fn cannot_start(plan: &PrepPlan) -> Vec<(String, StartObstacle)> {
    let mut cannot: Vec<(String, StartObstacle)> = (plan.cannot_start.iter())
        .map(|(game, obstacle)| (game.title().to_string(), *obstacle))
        .collect();
    cannot.sort_by(|a, b| a.0.cmp(&b.0));
    cannot
}

/// The titles and reasons of a plan's games that stay off the stick, by title.
fn impossible(plan: &PrepPlan) -> Vec<(String, PrepObstacle)> {
    let mut left_out: Vec<(String, PrepObstacle)> = (plan.impossible.iter())
        .map(|(game, obstacle)| (game.title().to_string(), *obstacle))
        .collect();
    left_out.sort_by(|a, b| a.0.cmp(&b.0));
    left_out
}

/// Floppy games get whdload.de's install filled with their disks, as an `.lha` that ARL starts
/// (method 2) and the Carousel loads; those whose install can't be filled stay as disk images.
#[test]
fn floppy_games_go_as_filled_installs() {
    let f = Fixture::new("filled");
    fetch_whdload(&f);
    let folder = WhdInstalls::cache_folder(&f.ctx.environment.paths.cache);
    crate::whd_install::tests::add_bulk(&folder);
    // Fetched today: nothing is asked for.
    let now = f.ctx.environment.clock.now();
    let fetched: String = ["refs.txt", "WHDIGamesG-I.lzh"]
        .iter()
        .map(|name| format!("{name}\t{now}\t\"x\"\n"))
        .collect();
    fs::write(folder.join("fetched.txt"), fetched).unwrap();
    let files = HardDiskBuilder::new()
        .boot_type(0x444F_5300)
        .volume("Gods")
        .file("Gods", b"code")
        .file("level/1", &[7; 2000])
        .adf();
    f.games.add_file("Floppies/Gods.adf", &files);
    let disk = |seed| AdfBuilder::new().bootable().seed(seed).build();
    for (name, seed) in [("Axe 1", 1), ("Axe 2", 2), ("Gauntlet", 3), ("Galaxy", 4)] {
        f.games
            .add_file(&format!("Floppies/{name}.adf"), &disk(seed));
    }
    let adf = |path: &str| (f.file(path), DiskImage::Adf);
    f.game("Gods", Kind::Game, floppies(vec![adf("Floppies/Gods.adf")]));
    let axe = floppies(vec![adf("Floppies/Axe 1.adf"), adf("Floppies/Axe 2.adf")]);
    f.game_with("Golden Axe", Kind::Game, axe, |game| {
        game.publisher = Some("Virgin".into());
    });
    f.game_with(
        "Gauntlet II",
        Kind::Game,
        floppies(vec![adf("Floppies/Gauntlet.adf")]),
        |game| game.key = GameKey::Known(KnownId("hol:1290".into())),
    );
    f.game(
        "Galaxy Force",
        Kind::Game,
        floppies(vec![adf("Floppies/Galaxy.adf")]),
    );
    // Its disk is on the stick already: no second copy beside it.
    f.thea.add_file("Games/G/Gem'X.adf", &disk(5));
    let on_stick = FileRef {
        source: SourceId::Stick(THEA),
        path: RelPath::new("Games/G/Gem'X.adf"),
        ..f.file("Floppies/Galaxy.adf")
    };
    f.game(
        "Gem'X",
        Kind::Game,
        floppies(vec![(on_stick, DiskImage::Adf)]),
    );

    let plan = f.plan();
    assert_eq!(
        cannot_start(&plan),
        [
            (
                "Galaxy Force".to_string(),
                StartObstacle::FloppiesWithoutInstall
            ),
            ("Gauntlet II".to_string(), StartObstacle::NeedsRawDic),
            ("Gem'X".to_string(), StartObstacle::DisksOnStick),
        ]
    );
    assert_eq!(titles(&plan.convert), ["Gods", "Golden Axe"]);
    let (_, result) = f.run(plan);
    assert_eq!((result.startable, result.cannot_start), (2, 3));
    assert_eq!(
        f.written(),
        [
            "Games/G/Galaxy Force.adf",
            "Games/G/Gauntlet II.adf",
            "Games/G/Gem'X.adf",
            "Games/G/Gods.lha",
            "Games/G/Golden Axe.lha",
        ]
    );
    let catalog = StickCatalog::read(&f.thea.path(StickCatalog::FOLDER)).unwrap();
    let launch = |title: &str| {
        let game = (catalog.games.iter())
            .find(|game| game.title == title)
            .unwrap();
        game.launches[0].clone()
    };
    let gods = launch("Gods");
    assert_eq!(
        (gods.made_from, gods.disks, gods.returns),
        (MadeFrom::FilledInstall, 0, Returns::NotTested)
    );
    assert_eq!(
        (
            gods.drawer.as_str(),
            gods.slave.as_str(),
            gods.archive.as_str()
        ),
        ("Gods", "Gods.slave", "Games/G/Gods.lha")
    );
    let axe = launch("Golden Axe");
    assert_eq!((axe.made_from, axe.disks), (MadeFrom::FilledInstall, 2));
    assert!(axe.unpacked > 2 * 901_120);
    let mut archive =
        Containers::open_path(&f.thea.path(&axe.archive), &[], &Limits::default()).unwrap();
    let second = archive.entry("GoldenAxe/Disk.2").unwrap();
    assert_eq!(archive.read(&second, 1 << 21).unwrap(), disk(2));
    let mut archive =
        Containers::open_path(&f.thea.path(&gods.archive), &[], &Limits::default()).unwrap();
    let level = archive.entry("Gods/data/level/1").unwrap();
    assert_eq!(archive.read(&level, 4000).unwrap(), [7; 2000]);

    // Again: the archives are made the same, so nothing is written twice.
    let again = f.plan();
    assert!(again.copy.is_empty() && again.convert.is_empty());
}

/// The default: each game once in the Carousel's formats, and ARL's catalog of the games it can
/// start, from the same files.
#[test]
fn prepares_one_stick_for_both() {
    let f = Fixture::new("both");
    arl_sample(&f);
    fetch_whdload(&f);
    let plan = f.plan();
    assert_eq!(plan.target, PrepTarget::Both);
    assert!(plan.whdload);
    // On the stick for the Carousel, not in ARL's catalog.
    assert_eq!(
        cannot_start(&plan),
        [
            ("Delta".to_string(), StartObstacle::FloppiesWithoutInstall),
            ("Iota".to_string(), StartObstacle::CdWithoutInstall),
            ("Kappa".to_string(), StartObstacle::NoKickstarts),
            ("Sigma".to_string(), StartObstacle::HardFile),
        ]
    );
    assert!(!plan.kickstarts);
    // Neither the Carousel nor ARL can take these.
    assert_eq!(
        impossible(&plan),
        [
            ("Lambda".to_string(), PrepObstacle::UnsupportedImage),
            ("Mu".to_string(), PrepObstacle::OnlineOnly),
            ("Nu".to_string(), PrepObstacle::UnsupportedWhdload),
        ]
    );
    assert_eq!((plan.games(), plan.startable()), (8, 4));
    assert!(plan.old_drawers.is_empty());
    assert!(plan.needed > 3 * (144 * 180 + 224 * 280) * 2);

    let (job, result) = f.run(plan);
    assert_eq!(job.state(), JobState::Done);
    assert_eq!(
        (result.games, result.startable, result.cannot_start),
        (8, 4, 4)
    );
    // No drawers, no second copy: a drawer on the PC goes as its archive.
    assert_eq!(
        f.written(),
        [
            "Games/A/Alpha.lha",
            "Games/B/Beta.lha",
            "Games/D/Delta.m3u",
            "Games/D/Delta/Delta (Disk 1 of 2).adf",
            "Games/D/Delta/Delta (Disk 2 of 2).adf",
            "Games/G/Gamma.lha",
            "Games/I/Iota.iso",
            "Games/K/Kappa.lha",
            "Games/O/Omega.lha",
            "Games/S/Sigma.hdf",
        ]
    );
    for file in [
        "ARL/WHDLoad",
        "ARL/start",
        "ARL/install",
        "ARL/uninstall",
        "ARL/ui/meta.fnt",
    ] {
        assert!(f.thea.path(file).is_file(), "{file}");
    }
    assert!(f.thea.path(StickState::FOLDER).is_dir() && f.thea.path("ARL/saves").is_dir());

    // Only the games ARL can start, each from its archive on the stick.
    let catalog = StickCatalog::read(&f.thea.path(StickCatalog::FOLDER)).unwrap();
    let names: Vec<&str> = (catalog.games.iter())
        .map(|game| game.title.as_str())
        .collect();
    assert_eq!(names, ["Alpha", "Beta", "Gamma", "Omega"]);
    let launch = &catalog.games[0].launches[0];
    assert!(launch.unpacked > 0);
    assert_eq!(
        *launch,
        CatalogLaunch {
            drawer: "Alpha".to_string(),
            slave: "Alpha.slave".to_string(),
            options: "Preload NoWriteInfo SplashDelay=0".to_string(),
            quit_key: "F10".to_string(),
            memory: 0x8_0000,
            returns: Returns::NotTested,
            archive: "Games/A/Alpha.lha".to_string(),
            unpacked: launch.unpacked,
            saves: "ARL/saves".to_string(),
            ..CatalogLaunch::default()
        }
    );
    // The drawer on the PC is in its archive under its name.
    let gamma = &catalog.games[2].launches[0];
    assert_eq!(
        (gamma.drawer.as_str(), gamma.archive.as_str()),
        ("Gamma", "Games/G/Gamma.lha")
    );
    assert!(gamma.unpacked > 0);
    // A file the stick cannot hold is no matter in RAM:.
    assert_eq!(catalog.games[3].launches[0].drawer, "Omega");
    for game in &catalog.games {
        assert!(game.reason.is_empty() && !game.launches.is_empty());
        assert!(
            f.thea.path(&game.launches[0].archive).is_file(),
            "{}",
            game.title
        );
        assert!(game.tile.is_some() && game.cover.is_some());
        assert_eq!(game.ambient, 0x1234);
    }
    let tabs: Vec<(&str, &str)> = (catalog.trees.iter())
        .map(|tree| (tree.name.as_str(), tree.tab.as_str()))
        .collect();
    assert_eq!(
        tabs[..6],
        [
            ("Recently played", "Recent"),
            ("Favourites", "Favourites"),
            ("Genres", "Genres"),
            ("Folders", "Folders"),
            ("All games", "All"),
            ("Browse by", "Browse by"),
        ]
    );
    assert!(
        catalog
            .trees
            .iter()
            .all(|tree| !tree.name.contains("start"))
    );
    assert_eq!(catalog.trees[4].kind, TreeKind::Games(vec![0, 1, 2, 3]));
    assert!(
        catalog
            .categories
            .iter()
            .all(|category| category.tile.is_some())
    );

    // Again: nothing is written twice, no picture is drawn twice.
    let drawn = f.drawn.load(Ordering::Relaxed);
    let again = f.plan();
    assert!(again.copy.is_empty() && again.convert.is_empty());
    assert_eq!(again.startable(), 4);
    f.run(again);
    assert_eq!(f.drawn.load(Ordering::Relaxed), drawn);
    let again = StickCatalog::read(&f.thea.path(StickCatalog::FOLDER)).unwrap();
    assert_eq!(again.games, catalog.games);
}

/// ARL alone: only the games it can start go on the stick, in the same places as for both.
#[test]
fn arl_alone_takes_only_the_games_it_can_start() {
    let f = Fixture::new("arl");
    arl_sample(&f);
    f.prep.target().set(PrepTarget::Arl);
    let plan = f.plan();
    assert_eq!(cannot_start(&plan).len(), 4);
    assert_eq!((plan.games(), plan.startable()), (4, 4));
    assert_eq!(titles(&plan.copy), ["Alpha", "Beta", "Omega"]);
    assert_eq!(titles(&plan.convert), ["Gamma"]);
    let (_, result) = f.run(plan);
    assert_eq!((result.games, result.cannot_start), (4, 4));
    assert_eq!(
        f.written(),
        [
            "Games/A/Alpha.lha",
            "Games/B/Beta.lha",
            "Games/G/Gamma.lha",
            "Games/O/Omega.lha"
        ]
    );

    // Both afterwards add the Carousel's games and copy nothing twice.
    f.prep.target().set(PrepTarget::Both);
    let plan = f.plan();
    assert_eq!(
        titles(
            &plan
                .convert
                .iter()
                .chain(&plan.copy)
                .cloned()
                .collect::<Vec<_>>()
        ),
        ["Delta", "Iota", "Kappa", "Sigma"]
    );
    f.run(plan);
    assert_eq!(f.written().len(), 10);
}

/// WHDLoad uses the THEA1200's own Kickstarts; the user's ROMs never go on the stick, and those
/// an earlier preparation put there go.
#[test]
fn kickstarts_are_the_thea1200s_own() {
    let f = Fixture::new("arl-kickstarts");
    let rom = arl_testkit::RomBuilder::new(34, 5).small().exec().build();
    let crc = arl_formats::rom::RomImage::new(&rom, None).unwrap().crc16;
    let slave = SlaveBuilder::new()
        .kickstart("34005.A500", rom.len() as u32, crc)
        .build();
    let archive = LhaBuilder::new()
        .add_file("Kappa/Kappa.slave", &slave)
        .build();
    f.games.add_file("Games/Kappa.lha", &archive);
    let kappa = whdload(f.file("Games/Kappa.lha"), WhdloadPacking::Lha);
    f.game("Kappa", Kind::Game, slaves(kappa, &["Kappa.slave"]));
    f.thea.add_file("THEA1200/Kickstarts/kick34005.A500", &rom);
    f.thea
        .add_file("THEA1200/Kickstarts/kick34005.A500.RTB", b"RTB");
    f.thea.add_file("ARL/devs/Kickstarts/kick34005.A500", &rom);
    f.thea.add_file("ARL/devs/Kickstarts/rom.key", b"key");
    let plan = f.plan();
    assert!(plan.kickstarts && plan.cannot_start.is_empty());
    f.run(plan);
    let catalog = StickCatalog::read(&f.thea.path(StickCatalog::FOLDER)).unwrap();
    let launch = &catalog.games[0].launches[0];
    assert_eq!(
        (launch.kickstart.as_str(), launch.kickstart_size),
        ("kick34005.A500", 262_144)
    );
    assert!(!f.thea.path("ARL/devs").exists());
    assert!(f.thea.path("THEA1200/Kickstarts/kick34005.A500").is_file());
}

#[test]
fn an_install_on_the_stick_starts_where_it_is() {
    let f = Fixture::new("arl-in-place");
    f.thea.add_file(
        "Games/Z/Zeta/Zeta.slave",
        &SlaveBuilder::new().quit_key(0x46).build(),
    );
    let mine = FileRef {
        source: SourceId::Stick(THEA),
        path: RelPath::new("Games/Z/Zeta"),
        ..f.file("Games/Alpha.lha")
    };
    let zeta = slaves(whdload(mine, WhdloadPacking::Folder), &["Zeta.slave"]);
    f.game("Zeta", Kind::Game, zeta);
    let plan = f.plan();
    assert_eq!(plan.copy.len() + plan.convert.len(), 0);
    assert!(plan.old_drawers.is_empty());
    f.run(plan);
    let catalog = StickCatalog::read(&f.thea.path(StickCatalog::FOLDER)).unwrap();
    let launch = &catalog.games[0].launches[0];
    assert_eq!(
        (launch.drawer.as_str(), launch.quit_key.as_str()),
        ("Games/Z/Zeta", "Del")
    );
    assert_eq!((launch.archive.as_str(), launch.unpacked), ("", 0));
    assert_eq!(f.written(), ["Games/Z/Zeta/Zeta.slave"]);
}

/// A stick prepared before catalog 2.1, with a drawer unpacked from each archive: the archive goes
/// beside it, and the drawer stays with what the game saved in it, named in the plan.
#[test]
fn drawers_of_an_earlier_preparation_stay() {
    let f = Fixture::new("arl-old");
    let alpha = whdload(f.file("Games/Alpha.lha"), WhdloadPacking::Lha);
    f.game("Alpha", Kind::Game, slaves(alpha, &["Alpha.slave"]));
    let slave = SlaveBuilder::new().build();
    f.thea.add_file("Games/A/Alpha/Alpha.slave", &slave);
    f.thea.add_file("Games/A/Alpha/highscores", b"1000");
    f.thea
        .add_file("Games/B/BA-BE/Bomb Jack/BombJack.Slave", &slave);
    // Disks of a game for the Carousel are no drawer.
    f.thea
        .add_file("Games/D/Delta/Delta (Disk 1 of 2).adf", b"disk");
    let plan = f.plan();
    let size = (slave.len() + 4) as u64;
    assert_eq!(
        plan.old_drawers,
        [
            OldDrawer {
                path: "Games/A/Alpha".to_string(),
                size,
            },
            OldDrawer {
                path: "Games/B/BA-BE/Bomb Jack".to_string(),
                size: slave.len() as u64,
            },
        ]
    );
    assert_eq!(titles(&plan.copy), ["Alpha"]);
    f.run(plan);
    assert!(f.thea.path("Games/A/Alpha/highscores").is_file());
    assert!(f.thea.path("Games/A/Alpha.lha").is_file());
    let catalog = StickCatalog::read(&f.thea.path(StickCatalog::FOLDER)).unwrap();
    assert_eq!(catalog.games[0].launches[0].archive, "Games/A/Alpha.lha");
    // They stay named until the user deletes them.
    assert_eq!(f.plan().old_drawers.len(), 2);
}

#[test]
fn descriptions_with_their_credit() {
    let f = Fixture::new("arl-texts");
    let alpha = whdload(f.file("Games/Alpha.lha"), WhdloadPacking::Lha);
    let alpha = f.game("Alpha", Kind::Game, slaves(alpha, &["Alpha.slave"]));
    let opened = Rc::new(Cell::new(false));
    f.ctx.db.open(None, {
        let opened = opened.clone();
        move |result| {
            result.unwrap();
            opened.set(true);
        }
    });
    f.pump_until(|| opened.get());
    let (row, id) = (alpha.row(), *alpha.id());
    let provider = arl_model::ProviderId("wikipedia".into());
    let details = arl_store::db::metadata::StoredDetails {
        description: Some(arl_model::Sourced {
            value: arl_model::Text {
                language: None,
                text: "Alpha is a game.\nIt has two paragraphs.".to_string(),
                licence: Some("CC BY-SA 4.0".to_string()),
                address: None,
            },
            provider: provider.clone(),
            fetched: Timestamp(0),
        }),
        credits: vec![arl_model::Credit {
            provider,
            name: "Wikipedia".to_string(),
            licence: None,
            address: None,
        }],
        ..Default::default()
    };
    f.ctx.db.write(move |db| {
        db.set_games(&[row])?;
        db.set_details(id, &details)
    });
    let plan = f.plan();
    f.run(plan);
    let catalog = StickCatalog::read(&f.thea.path(StickCatalog::FOLDER)).unwrap();
    let alpha = &catalog.games[0];
    assert_eq!(
        alpha.description,
        "Alpha is a game.\nIt has two paragraphs."
    );
    assert_eq!(alpha.credit, "From Wikipedia, CC BY-SA 4.0");
}

/// R07: what the front end recorded comes into the library once, and a launch record that failed
/// there is not written again.
#[test]
fn takes_back_what_the_front_end_recorded() {
    let f = Fixture::new("arl-state");
    arl_sample(&f);
    let plan = f.plan();
    f.run(plan);
    let catalog = StickCatalog::read(&f.thea.path(StickCatalog::FOLDER)).unwrap();
    let id = |title: &str| {
        catalog
            .games
            .iter()
            .find(|game| game.title == title)
            .unwrap()
            .id
    };
    let state = StickState {
        catalog: Some(catalog.created),
        last_start: 3,
        games: vec![
            StateGame {
                id: id("Alpha"),
                last_start: Some(3),
                starts: 2,
                result: 0,
                launch: Some(0),
                ..StateGame::default()
            },
            StateGame {
                id: id("Beta"),
                favourite: Some(true),
                ..StateGame::default()
            },
            StateGame {
                id: id("Omega"),
                last_start: Some(1),
                starts: 1,
                result: 109,
                launch: Some(0),
                ..StateGame::default()
            },
        ],
        ..StickState::default()
    };
    // Torn while the front end wrote it: the new copy counts.
    let folder = f.thea.path(StickState::FOLDER);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("state.dat"), &state.encode()[..20]).unwrap();
    fs::write(folder.join("state.new"), state.encode()).unwrap();

    let plan = f.plan();
    let failed: Vec<_> = (plan.cannot_start.iter())
        .filter(|(_, obstacle)| *obstacle == StartObstacle::FailedOnDevice)
        .map(|(game, _)| game.title().to_string())
        .collect();
    assert_eq!(failed, ["Omega"]);
    f.run(plan);
    let game = |title: &str| {
        let games = f.ctx.library.games().snapshot();
        games
            .into_iter()
            .find(|game| &*game.title() == title)
            .unwrap()
    };
    assert_eq!(game("Alpha").play_count(), 2);
    assert_eq!(game("Omega").play_count(), 1);
    assert!(game("Alpha").last_played() > game("Omega").last_played());
    assert!(game("Beta").favourite() && !game("Alpha").favourite());
    assert!(!folder.join("state.dat").exists() && !folder.join("state.new").exists());
    let catalog = StickCatalog::read(&f.thea.path(StickCatalog::FOLDER)).unwrap();
    let record = |title: &str| catalog.games.iter().find(|game| game.title == title);
    assert!(record("Beta").unwrap().favourite);
    assert_eq!(record("Alpha").unwrap().recent, 1);
    // A game that failed there leaves the catalog; its file stays for the Carousel.
    assert!(record("Omega").is_none());
    assert!(f.thea.path("Games/O/Omega.lha").is_file());

    // Once: a preparation without a state file changes nothing, and Omega still does not start.
    let plan = f.plan();
    assert_eq!(
        (plan.cannot_start.iter())
            .filter(|(_, obstacle)| *obstacle == StartObstacle::FailedOnDevice)
            .count(),
        1
    );
    f.run(plan);
    assert_eq!(game("Alpha").play_count(), 2);
    let catalog = StickCatalog::read(&f.thea.path(StickCatalog::FOLDER)).unwrap();
    assert!(catalog.games.iter().all(|game| game.title != "Omega"));
}

#[test]
fn a_catalog_holds_at_most_16000_games() {
    let f = Fixture::new("arl-limit");
    let file = f.file("Games/Alpha.lha");
    for i in 0..=StickCatalog::MAX_GAMES {
        let alpha = whdload(file.clone(), WhdloadPacking::Lha);
        f.game(
            &format!("Game {i:05}"),
            Kind::Game,
            slaves(alpha, &["Alpha.slave"]),
        );
    }
    let plan = f.plan();
    assert_eq!(plan.games(), StickCatalog::MAX_GAMES);
    let left_out: Vec<_> = (plan.impossible.iter())
        .map(|(game, obstacle)| (game.title().to_string(), *obstacle))
        .collect();
    assert_eq!(
        left_out,
        [("Game 16000".to_string(), PrepObstacle::TooMany)]
    );
}

#[test]
fn progress_names_each_stage_and_reaches_the_total() {
    let f = Fixture::new("arl-progress");
    arl_sample(&f);
    let plan = f.plan();
    let planning = f.prep.job().get().expect("the planning job");
    let games = f.ctx.library.games().len() as u32;
    assert!(matches!(
        planning.progress().stage,
        Stage::Checking { total, .. } if total == games
    ));
    let copying = plan.copy.len() as u32;

    let progresses = Rc::new(RefCell::new(Vec::new()));
    let job = f.prep.start(plan);
    assert!(Rc::ptr_eq(&f.prep.job().get().unwrap(), &job));
    let _subscription = job.changed().subscribe({
        let (progresses, job) = (progresses.clone(), Rc::downgrade(&job));
        move |change| {
            if let (JobChange::Progress, Some(job)) = (change, job.upgrade()) {
                progresses.borrow_mut().push(job.progress());
            }
        }
    });
    f.pump_until(|| job.state().is_ended());
    let progresses = progresses.borrow();
    let stages: Vec<Stage> = progresses.iter().map(|progress| progress.stage).collect();
    let at = |stage: &Stage| stages.iter().position(|seen| seen == stage).unwrap();
    let drawing = (stages.iter())
        .position(|stage| matches!(stage, Stage::Drawing { done: 1, .. }))
        .unwrap();
    let first = Stage::Copying {
        done: 1,
        total: copying,
    };
    assert!(at(&first) < drawing);
    assert!(drawing < at(&Stage::CopyingArl));
    assert!(at(&Stage::CopyingArl) < at(&Stage::WritingLists));
    assert!(at(&Stage::WritingLists) < at(&Stage::AddingToWorkbench));
    assert_eq!(stages.last(), Some(&Stage::Finishing));
    let progress = job.progress();
    assert_eq!(progress.total, Some(progress.done));
    // The steps are weighted by their expected time, not their bytes alone: ARL's files and the
    // game lists move the bar too, and the share never goes back.
    let done = |stage: &Stage| progresses[at(stage)].done;
    assert!(done(&Stage::CopyingArl) < done(&Stage::WritingLists));
    assert!(done(&Stage::WritingLists) < done(&Stage::AddingToWorkbench));
    let shares: Vec<f64> = (progresses.iter())
        .filter_map(|progress| Some(progress.done as f64 / progress.total? as f64))
        .collect();
    assert!(
        shares.windows(2).all(|pair| pair[0] <= pair[1]),
        "{shares:?}"
    );

    // Again, with every picture on the stick: they leave the total, which is still reached.
    let (again, _) = f.run(f.plan());
    let progress = again.progress();
    assert_eq!(progress.total, Some(progress.done));
}

#[test]
fn preparation_for_arl_adds_the_start_hook_to_the_sticks_workbench() {
    let f = Fixture::new("arl-hook");
    arl_sample(&f);
    // The look foresees what the preparation does with the hook, and writes nothing.
    let plan = f.plan();
    assert_eq!(plan.hook, Some(StartHook::NoSystemDisk));
    let (_, result) = f.run(plan);
    assert_eq!(result.hook, Some(StartHook::NoSystemDisk));

    let sequence = b"If EXISTS S:User-Startup\n  Execute S:User-Startup\nEndIf\n";
    let disk = (HardDiskBuilder::new().file("S/Startup-Sequence", sequence)).build();
    f.thea.add_file("thea1200_system.vhd", &disk);
    let plan = f.plan();
    assert_eq!(plan.hook, Some(StartHook::Written));
    assert_eq!(fs::read(f.thea.path("thea1200_system.vhd")).unwrap(), disk);
    let (_, result) = f.run(plan);
    assert_eq!(result.hook, Some(StartHook::Written));
    assert_ne!(fs::read(f.thea.path("thea1200_system.vhd")).unwrap(), disk);
    let plan = f.plan();
    assert_eq!(plan.hook, Some(StartHook::Present));
    let (_, result) = f.run(plan);
    assert_eq!(result.hook, Some(StartHook::Present));

    // A disk that is not as expected: the summary knows before Start, with the reason.
    f.thea.add_file("thea1200_system.vhd", b"not a disk");
    assert!(matches!(f.plan().hook, Some(StartHook::Refused(_))));
    f.prep.target().set(PrepTarget::TheaMenu);
    assert_eq!(f.plan().hook, None);
}

/// ARL's generic slaves among the front end's files, and the THEA1200's Kickstarts 1.3 and 3.1
/// they need on the stick.
fn generic_slaves(f: &Fixture) {
    let dist = f.ctx.environment.install.root.join("amiga/dist/ARL");
    fs::create_dir_all(&dist).unwrap();
    fs::write(dist.join("arl"), b"program").unwrap();
    let variants = [
        ("ARLDisk13.slave", (34, 5), "34005.a500", "kick34005.A500"),
        (
            "ARLDisk31.slave",
            (40, 68),
            "40068.a1200",
            "kick40068.A1200",
        ),
    ];
    for (slave, (version, revision), name, file) in variants {
        let rom = arl_testkit::RomBuilder::new(version, revision)
            .small()
            .exec()
            .build();
        let crc = arl_formats::rom::RomImage::new(&rom, None).unwrap().crc16;
        let header = SlaveBuilder::new().kickstart(name, rom.len() as u32, crc);
        fs::write(dist.join(slave), header.build()).unwrap();
        f.thea
            .add_file(&format!("THEA1200/Kickstarts/{file}"), &rom);
        f.thea
            .add_file(&format!("THEA1200/Kickstarts/{file}.RTB"), b"RTB");
    }
}

/// R09: a floppy game without a WHDLoad install starts in ARL from an `.lha` of its own below
/// `ARL/floppies/`, a drawer with the generic slave and the game disks as `Disk.1`, `Disk.2`, …;
/// the Carousel keeps its disks. By default only disks with an AmigaDOS file system.
#[test]
fn floppy_games_start_with_the_generic_slave() {
    use DiskImage::{Adf, Dms};
    let f = Fixture::new("generic");
    generic_slaves(&f);
    fetch_whdload(&f);
    let adf = |path: &str| (f.file(path), Adf);
    let delta = floppies(vec![
        adf("Games/Delta (1990)(Synthetic)(Disk 1 of 2).adf"),
        adf("Games/Delta (1990)(Synthetic)(Disk 2 of 2).adf"),
    ]);
    f.game("Delta", Kind::Game, delta);
    let zeta = (f.file("Games/Zeta (1989)(Synthetic).dms"), Dms);
    f.game("Zeta", Kind::Game, floppies(vec![zeta]));
    let loader = AdfBuilder::new().trackloader().seed(7).build();
    f.games.add_file("Games/Loader.adf", &loader);
    f.game(
        "Loader",
        Kind::Game,
        floppies(vec![adf("Games/Loader.adf")]),
    );
    let fast = AdfBuilder::new().bootable().dos_type(1).volume("Fast");
    f.games.add_file("Games/Fast.adf", &fast.seed(8).build());
    f.game("Fast", Kind::Game, floppies(vec![adf("Games/Fast.adf")]));

    let plan = f.plan();
    assert_eq!(
        cannot_start(&plan),
        [("Loader".to_string(), StartObstacle::FloppiesWithoutInstall)]
    );
    let (_, result) = f.run(plan);
    assert_eq!((result.startable, result.cannot_start), (3, 1));
    let written = f.written();
    for file in [
        "Games/D/Delta.m3u",
        "Games/F/Fast.adf",
        "Games/L/Loader.adf",
        "Games/Z/Zeta.adf",
    ] {
        assert!(written.contains(&file.to_string()), "{file}");
    }

    let catalog = StickCatalog::read(&f.thea.path(StickCatalog::FOLDER)).unwrap();
    let launch = |title: &str| {
        let game = catalog
            .games
            .iter()
            .find(|game| game.title == title)
            .unwrap();
        assert_eq!(game.launches.len(), 1);
        game.launches[0].clone()
    };
    let dist = f.ctx.environment.install.root.join("amiga/dist/ARL");
    let slave = fs::read(dist.join("ARLDisk13.slave")).unwrap();
    let delta = launch("Delta");
    assert!(delta.memory > 0);
    assert_eq!(
        delta,
        CatalogLaunch {
            made_from: MadeFrom::GenericSlave,
            disks: 2,
            returns: Returns::NotTested,
            drawer: "Delta".to_string(),
            slave: "ARLDisk13.slave".to_string(),
            options: "Preload NoWriteInfo SplashDelay=0 Custom1=2".to_string(),
            quit_key: "F10".to_string(),
            disk_key: "F9".to_string(),
            // WHDLoad's name; AmigaDOS finds the THEA1200's kick34005.A500 by it.
            kickstart: "kick34005.a500".to_string(),
            kickstart_size: 262_144,
            memory: delta.memory,
            archive: "ARL/floppies/Games/D/Delta.lha".to_string(),
            unpacked: (slave.len() + 2 * AdfBuilder::DD_SIZE) as u32,
            saves: "ARL/saves".to_string(),
        }
    );

    // The drawer holds the slave and the disks as they are.
    let file = f.thea.path(&delta.archive);
    let mut archive = Containers::open_path(&file, &[], &Limits::default()).unwrap();
    let mut names: Vec<String> = (archive.entries().unwrap().into_iter())
        .filter(|entry| !entry.is_folder)
        .map(|entry| entry.name)
        .collect();
    names.sort();
    assert_eq!(
        names,
        ["Delta/ARLDisk13.slave", "Delta/Disk.1", "Delta/Disk.2"]
    );
    assert_eq!(member(&f, &delta.archive, "Delta/ARLDisk13.slave"), slave);
    let disk = fs::read(
        f.games
            .path("Games/Delta (1990)(Synthetic)(Disk 2 of 2).adf"),
    );
    assert_eq!(member(&f, &delta.archive, "Delta/Disk.2"), disk.unwrap());

    // One disk needs no disk key; a DMS goes unpacked; Kickstart 1.3 can't boot an FFS disk.
    let zeta = launch("Zeta");
    assert_eq!(
        (zeta.disks, zeta.disk_key.as_str(), zeta.options.as_str()),
        (1, "", "Preload NoWriteInfo SplashDelay=0")
    );
    assert_eq!(member(&f, &zeta.archive, "Zeta/Disk.1"), self::zeta());
    let fast = launch("Fast");
    assert_eq!(
        (fast.slave.as_str(), fast.kickstart.as_str()),
        ("ARLDisk31.slave", "kick40068.a1200")
    );

    // A second preparation writes no archive again.
    let plan = f.plan();
    assert!(plan.copy.is_empty() && plan.convert.is_empty());

    // The setting for every floppy game takes the disk with its own loader too.
    f.prep.floppies().set(PrepFloppies::All);
    let plan = f.plan();
    assert!(plan.cannot_start.is_empty());
    assert_eq!(titles(&plan.convert), ["Loader"]);
}

/// A member of an archive on the target stick.
fn member(f: &Fixture, archive: &str, name: &str) -> Vec<u8> {
    let file = f.thea.path(archive);
    let mut archive = Containers::open_path(&file, &[], &Limits::default()).unwrap();
    let entries = archive.entries().unwrap();
    let entry = entries.iter().find(|entry| entry.name == name).unwrap();
    archive.read(entry, 1 << 21).unwrap()
}

/// Without the generic slave among the front end's files floppy games can't start in ARL.
#[test]
fn floppy_games_need_the_generic_slave() {
    let f = Fixture::new("generic-missing");
    generic_slaves(&f);
    fetch_whdload(&f);
    let dist = f.ctx.environment.install.root.join("amiga/dist/ARL");
    fs::remove_file(dist.join("ARLDisk13.slave")).unwrap();
    let epsilon = (
        f.file("Games/Epsilon (1991)(Synthetic).adf"),
        DiskImage::Adf,
    );
    f.game("Epsilon", Kind::Game, floppies(vec![epsilon]));
    let plan = f.plan();
    assert_eq!(
        cannot_start(&plan),
        [("Epsilon".to_string(), StartObstacle::FloppiesWithoutInstall)]
    );
}

/// The install filled with the disks comes first, the generic slave second (`thea1200-route-b.md`
/// 1.4); the Carousel gets the filled install.
#[test]
fn a_filled_install_comes_before_the_generic_slave() {
    let f = Fixture::new("filled-generic");
    generic_slaves(&f);
    fetch_whdload(&f);
    let folder = WhdInstalls::cache_folder(&f.ctx.environment.paths.cache);
    crate::whd_install::tests::add_bulk(&folder);
    let now = f.ctx.environment.clock.now();
    let fetched: String = ["refs.txt", "WHDIGamesG-I.lzh"]
        .iter()
        .map(|name| format!("{name}\t{now}\t\"x\"\n"))
        .collect();
    fs::write(folder.join("fetched.txt"), fetched).unwrap();
    let disk = |seed| AdfBuilder::new().bootable().seed(seed).build();
    f.games.add_file("Floppies/Axe 1.adf", &disk(1));
    f.games.add_file("Floppies/Axe 2.adf", &disk(2));
    let adf = |path: &str| (f.file(path), DiskImage::Adf);
    let axe = floppies(vec![adf("Floppies/Axe 1.adf"), adf("Floppies/Axe 2.adf")]);
    f.game_with("Golden Axe", Kind::Game, axe, |game| {
        game.publisher = Some("Virgin".into());
    });
    // The disks have no file system: only with every floppy game.
    f.prep.floppies().set(PrepFloppies::All);

    f.run(f.plan());
    let mut written = f.written();
    written.retain(|file| file.starts_with("Games/"));
    assert_eq!(written, ["Games/G/Golden Axe.lha"]);
    let catalog = StickCatalog::read(&f.thea.path(StickCatalog::FOLDER)).unwrap();
    let ways: Vec<(MadeFrom, &str)> = (catalog.games[0].launches.iter())
        .map(|launch| (launch.made_from, launch.archive.as_str()))
        .collect();
    assert_eq!(
        ways,
        [
            (MadeFrom::FilledInstall, "Games/G/Golden Axe.lha"),
            (
                MadeFrom::GenericSlave,
                "ARL/floppies/Games/G/Golden Axe.lha"
            ),
        ]
    );
    assert!(f.thea.path("ARL/floppies/Games/G/Golden Axe.lha").is_file());
}
