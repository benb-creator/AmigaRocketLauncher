//! The service with a real scan of a generated stick, the trimmed AmigaVision data of `arl-metadata`
//! and recorded answers; every request is counted.

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use arl_model::{
    CoverKind, DetailsState, GameChange, GameKey, HardFile, Kind, KnownId, MatchMethod, MatchState,
    MetadataState, ParsedName, RelPath, SourceKind, SourceState, TitleKey, VariantRow,
};
use arl_net::{Http, HttpError, Proceed, ReplayHttp, Request, Response};
use arl_observable::{List, Observable};
use arl_platform::FakePlatform;
use arl_store::pegasus::PegasusFile;
use arl_testkit::{AdfBuilder, StickTree};

use super::*;
use crate::context::TestHome;
use crate::{App, DatabasePlace, Environment, JobState, Startup};

/// Recorded answers, counted.
struct Counted {
    replay: ReplayHttp,
    count: Arc<AtomicUsize>,
}

impl Http for Counted {
    fn get(&self, request: &Request) -> Result<Response, HttpError> {
        self.count.fetch_add(1, Ordering::SeqCst);
        self.replay.get(request)
    }

    fn download(
        &self,
        request: &Request,
        into: &Path,
        progress: &dyn Fn(u64, Option<u64>) -> Proceed,
    ) -> Result<u64, HttpError> {
        self.count.fetch_add(1, Ordering::SeqCst);
        self.replay.download(request, into, progress)
    }
}

const LOTUS: &str = "Games/Lotus Turbo Challenge 2 (1991)(Gremlin).adf";
const ZETA: &str = "Games/Zeta Quest (1990).adf";
const COVER: &str = "https://raw.githubusercontent.com/libretro-thumbnails/Commodore_-_Amiga/master/Named_Boxarts/Lotus%20Turbo%20Challenge%202.png";

/// A home with a stick of two floppy games, the bulk data of the tests and a recorded cover.
struct World {
    home: TestHome,
    stick: StickTree,
    database: PathBuf,
    requests: Arc<AtomicUsize>,
}

impl World {
    fn new(name: &str) -> World {
        let home = TestHome::new(name);
        let stick = StickTree::at(&home.path().join("stick"));
        stick.add_file(LOTUS, &AdfBuilder::new().bootable().seed(1).build());
        stick.add_file(ZETA, &AdfBuilder::new().bootable().seed(2).build());

        let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let db = home.path().join("install/db");
        fs::create_dir_all(&db).unwrap();
        fs::copy(
            repository.join("assets/db/genres.json"),
            db.join("genres.json"),
        )
        .unwrap();
        fs::copy(
            repository.join("crates/arl-metadata/tests/fixtures/amigavision/titles.csv"),
            db.join("amigavision-titles.csv"),
        )
        .unwrap();
        let cache = Environment::for_tests(home.path()).paths.cache;
        fs::create_dir_all(cache.join("db")).unwrap();
        fs::write(
            cache.join("db/libretro-thumbnails.txt"),
            "Commodore_-_Amiga/Named_Boxarts/Lotus Turbo Challenge 2.png\n",
        )
        .unwrap();
        let http = home.path().join("http");
        fs::create_dir_all(&http).unwrap();
        fs::write(http.join("answers.txt"), format!("{COVER} lotus2.png\n")).unwrap();
        fs::write(http.join("lotus2.png"), b"\x89PNG\r\n\x1a\n a cover").unwrap();
        World {
            database: home.path().join("data/library.sqlite"),
            requests: Arc::new(AtomicUsize::new(0)),
            stick,
            home,
        }
    }

    /// A run with the stick inserted; `App` loads the metadata service once the library is there.
    fn start(&self) -> Rc<App> {
        let platform = Arc::new(FakePlatform::new(self.home.path()));
        platform.set_volumes(vec![FakePlatform::stick(self.stick.root(), "GAMES")]);
        let mut environment = Environment::for_tests(self.home.path());
        environment.install.data = self.home.path().join("install");
        let app = App::new(Environment {
            platform,
            database: DatabasePlace::File(self.database.clone()),
            http: Arc::new(Counted {
                replay: ReplayHttp::new(self.home.path().join("http")),
                count: self.requests.clone(),
            }),
            ..environment
        });
        // Sticks without ARL's marker are scanned, as on a kiosk.
        app.settings().library.all_sticks.set(true);
        pump_until(&app, || app.startup().get() == Startup::Ready);
        app
    }

    fn requests(&self) -> usize {
        self.requests.load(Ordering::SeqCst)
    }

    fn pegasus(&self) -> String {
        fs::read_to_string(self.stick.path("Games").join(PegasusFile::NAME)).unwrap()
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

/// Pumps until the stick is scanned and no job runs; then a little longer for written files.
fn pump_until_idle(app: &App) {
    pump_until(app, || {
        let stick = app.sources().list().snapshot().into_iter().find(|source| {
            *source.kind() == SourceKind::Stick && source.state() == SourceState::Ready
        });
        stick.is_some() && app.jobs().running().is_empty() && app.metadata().busy.get().is_none()
    });
    let until = Instant::now() + Duration::from_millis(100);
    while Instant::now() < until {
        app.wait(Some(Duration::from_millis(10)));
        app.pump(Duration::from_secs(1));
    }
}

fn game(app: &App, file: &str) -> Rc<Game> {
    let games = app.library().games().snapshot();
    games
        .into_iter()
        .find(|game| {
            game.variants()
                .snapshot()
                .iter()
                .any(|variant| variant.media().files()[0].path.as_str() == file)
        })
        .unwrap()
}

fn done(app: &App, file: &str) -> bool {
    let games = app.library().games().snapshot();
    games.iter().any(|game| {
        game.metadata_state() == MetadataState::Done
            && game
                .variants()
                .snapshot()
                .iter()
                .any(|variant| variant.media().files()[0].path.as_str() == file)
    })
}

#[test]
fn a_new_game_is_enriched_once_and_never_again_without_refetch() {
    let world = World::new("metadata-once");
    let app = world.start();
    pump_until(&app, || done(&app, LOTUS) && done(&app, ZETA));
    pump_until_idle(&app);

    let lotus = game(&app, LOTUS);
    assert_eq!(&*lotus.title(), "Lotus Turbo Challenge 2");
    assert_eq!(lotus.key(), GameKey::Known(KnownId("hol:930".into())));
    assert!(matches!(lotus.match_state(), MatchState::Sure { .. }));
    assert_eq!(lotus.publisher().as_deref(), Some("Gremlin"));
    let cover = lotus.cover();
    assert_eq!(cover.kind, CoverKind::BoxFront);
    let image = cover.image.unwrap();
    assert!(image.starts_with(world.stick.path("Games/media")));
    assert!(image.is_file());
    // One request: the cover. The floppies were hashed before.
    assert_eq!(world.requests(), 1);
    assert!(lotus.variants().get(0).unwrap().hashes_known());
    let text = world.pegasus();
    for line in [
        "x-arl-fetched: ",
        "x-arl-id-hol: 930",
        "x-arl-match: title ",
        "assets.box_front: media/",
        "x-arl-sha1: ",
        "publisher: Gremlin",
    ] {
        assert!(text.contains(line), "{line} in\n{text}");
    }

    let details = app.metadata().details(&lotus);
    pump_until(&app, || details.state() == DetailsState::Ready);
    let credits = details.credits().snapshot();
    assert!(
        credits
            .iter()
            .any(|credit| &*credit.provider.0 == "amigavision")
    );

    let zeta = game(&app, ZETA);
    assert_eq!(zeta.metadata_state(), MetadataState::Done);
    assert!(!matches!(zeta.match_state(), MatchState::Sure { .. }));
    app.shutdown();
    drop(app);

    // The next run asks nothing and enriches nothing.
    let app = world.start();
    pump_until(&app, || app.library().games().len() == 2);
    pump_until_idle(&app);
    assert_eq!(world.requests(), 1);
    let lotus = game(&app, LOTUS);
    assert_eq!(lotus.metadata_state(), MetadataState::Done);
    assert!(lotus.cover().image.is_some());
    assert!(app.metadata().worker.borrow().is_none());

    // Until the user asks: the estimate names the game and its requests, the refetch makes them.
    let estimate = app.metadata().estimate(&Scope::Game(lotus.clone()));
    assert_eq!(estimate.games, 1);
    assert!(estimate.requests >= 1);
    assert_eq!(estimate.seconds, estimate.requests);
    let all = app.metadata().estimate(&Scope::All);
    assert_eq!(all.games, 2);
    assert!(all.requests > estimate.requests * 2);
    let states = Rc::new(RefCell::new(Vec::new()));
    let _subscription = lotus.changed().subscribe({
        let (states, weak) = (states.clone(), Rc::downgrade(&lotus));
        move |change| {
            if let (GameChange::MetadataState, Some(game)) = (change, weak.upgrade()) {
                states.borrow_mut().push(game.metadata_state());
            }
        }
    });
    let job = app.metadata().refetch(Scope::Game(lotus.clone()));
    assert_eq!(*job.kind(), JobKind::Metadata);
    pump_until(&app, || job.state().is_ended());
    assert_eq!(job.state(), JobState::Done);
    assert_eq!(
        *states.borrow(),
        [
            MetadataState::Queued,
            MetadataState::Fetching,
            MetadataState::Done
        ]
    );
    // The cover the first fetch put beside the game is the game's own file now.
    assert_eq!(world.requests(), 1);
    assert!(lotus.cover().image.is_some_and(|image| image.is_file()));
    app.shutdown();
}

#[test]
fn want_covers_puts_the_visible_games_first() {
    let world = World::new("metadata-want");
    world.stick.add_file(
        "Games/Alpha Run (1989).adf",
        &AdfBuilder::new().seed(3).build(),
    );
    let platform = Arc::new(FakePlatform::new(world.home.path()));
    platform.set_volumes(vec![FakePlatform::stick(world.stick.root(), "GAMES")]);
    let mut environment = Environment::for_tests(world.home.path());
    environment.install.data = world.home.path().join("install");
    let app = App::new(Environment {
        platform,
        ..environment
    });
    app.settings().library.all_sticks.set(true);
    // Nothing is queued by itself: the test queues all three in one turn.
    app.settings().library.fetch_new.set(false);
    pump_until(&app, || app.library().games().len() == 3);
    let metadata = app.metadata().clone();
    let (alpha, lotus, zeta) = (
        game(&app, "Games/Alpha Run (1989).adf"),
        game(&app, LOTUS),
        game(&app, ZETA),
    );
    let order = Rc::new(RefCell::new(Vec::new()));
    let mut subscriptions = Vec::new();
    for game in [&alpha, &lotus, &zeta] {
        let (order, weak, metadata) = (order.clone(), Rc::downgrade(game), metadata.clone());
        let (alpha, zeta) = (alpha.clone(), zeta.clone());
        subscriptions.push(game.changed().subscribe(move |change| {
            let Some(game) = weak.upgrade() else { return };
            if *change == GameChange::MetadataState
                && game.metadata_state() == MetadataState::Fetching
            {
                order.borrow_mut().push(game.title().to_string());
                // The rows on screen change while the first game is fetched.
                if Rc::ptr_eq(&game, &zeta) {
                    metadata.want_covers(std::slice::from_ref(&alpha));
                }
            }
        }));
    }
    // Queued in this order; the last one is on screen.
    metadata.load(|| {});
    for game in [&alpha, &lotus, &zeta] {
        metadata.refetch(Scope::Game(game.clone()));
    }
    metadata.want_covers(std::slice::from_ref(&zeta));
    pump_until(&app, || order.borrow().len() == 3);
    assert_eq!(order.borrow()[0], "Zeta Quest");
    assert_eq!(order.borrow()[1], "Alpha Run");
    app.shutdown();
}

#[test]
fn a_correction_survives_a_rebuild_from_the_stick() {
    let world = World::new("metadata-rebuild");
    let app = world.start();
    pump_until(&app, || done(&app, LOTUS) && done(&app, ZETA));
    pump_until_idle(&app);
    let zeta = game(&app, ZETA);
    let turrican = KnownId("hol:1535".into());
    let found = Rc::new(RefCell::new(Vec::new()));
    app.metadata().candidates_for(&zeta, "turrican ii", {
        let found = found.clone();
        move |candidates| *found.borrow_mut() = candidates
    });
    pump_until(&app, || !found.borrow().is_empty());
    assert!(
        found
            .borrow()
            .iter()
            .any(|candidate| candidate.known == turrican)
    );

    app.metadata().choose(&zeta, &turrican);
    pump_until(&app, || {
        game(&app, ZETA).key() == GameKey::Known(turrican.clone())
            && game(&app, ZETA).metadata_state() == MetadataState::Done
    });
    pump_until_idle(&app);
    assert_eq!(&*game(&app, ZETA).title(), "Turrican II: The Final Fight");
    assert!(world.pegasus().contains("x-arl-match: user hol:1535"));
    let requests = world.requests();
    app.shutdown();
    drop(app);

    // The database is lost: the stick alone restores the games, without asking any site.
    fs::remove_file(&world.database).unwrap();
    let app = world.start();
    pump_until(&app, || done(&app, LOTUS) && done(&app, ZETA));
    pump_until_idle(&app);
    let zeta = game(&app, ZETA);
    assert_eq!(zeta.key(), GameKey::Known(turrican.clone()));
    assert_eq!(&*zeta.title(), "Turrican II: The Final Fight");
    assert!(matches!(
        zeta.match_state(),
        MatchState::Sure {
            method: MatchMethod::User,
            ..
        }
    ));
    // The other game is matched by the ids its Pegasus block keeps; its cover is there.
    let lotus = game(&app, LOTUS);
    assert!(matches!(
        lotus.match_state(),
        MatchState::Sure {
            method: MatchMethod::EmbeddedId,
            ..
        }
    ));
    assert!(lotus.cover().image.is_some_and(|image| image.is_file()));
    assert_eq!(world.requests(), requests);
    app.shutdown();
}

#[test]
fn none_of_these_and_the_users_genre_stay() {
    let world = World::new("metadata-user");
    let app = world.start();
    pump_until(&app, || done(&app, LOTUS) && done(&app, ZETA));
    pump_until_idle(&app);
    let zeta = game(&app, ZETA);
    app.metadata().none_of_these(&zeta);
    app.metadata()
        .set_genre(&zeta, Some(GenreId("puzzle".into())));
    pump_until(&app, || zeta.genre() == Some(GenreId("puzzle".into())));
    pump_until_idle(&app);
    assert_eq!(zeta.match_state(), MatchState::Unknown);
    assert!(
        app.metadata()
            .unsure()
            .snapshot()
            .iter()
            .all(|game| game != &zeta)
    );
    let text = world.pegasus();
    assert!(text.contains("x-arl-match: user none"), "{text}");
    assert!(text.contains("x-arl-genre: puzzle"), "{text}");
    app.shutdown();
    drop(app);

    fs::remove_file(&world.database).unwrap();
    let app = world.start();
    pump_until(&app, || done(&app, ZETA));
    pump_until_idle(&app);
    let zeta = game(&app, ZETA);
    assert_eq!(zeta.genre(), Some(GenreId("puzzle".into())));
    assert_eq!(zeta.match_state(), MatchState::Unknown);
    app.shutdown();
}

#[test]
fn a_launch_can_wait_for_the_hashes() {
    let world = World::new("metadata-hash");
    let app = world.start();
    pump_until(&app, || app.library().games().len() == 2);
    let lotus = game(&app, LOTUS);
    let hashed = Rc::new(Cell::new(false));
    app.metadata().hash(&lotus, {
        let hashed = hashed.clone();
        move || hashed.set(true)
    });
    pump_until(&app, || hashed.get());
    let variant = lotus.variants().get(0).unwrap();
    assert!(variant.hashes_known());
    pump_until_idle(&app);
    assert!(
        world
            .pegasus()
            .contains("x-arl-sha1: Lotus Turbo Challenge 2 (1991)(Gremlin).adf=")
    );
    // Known hashes: at once.
    let again = Rc::new(Cell::new(false));
    app.metadata().hash(&lotus, {
        let again = again.clone();
        move || again.set(true)
    });
    assert!(again.get());
    app.shutdown();
}

#[test]
fn copies_of_a_game_stay_one_game_under_its_known_key() {
    let world = World::new("metadata-copies");
    world.stick.add_file(
        "More/Lotus Turbo Challenge 2 (1991)(Gremlin).adf",
        &AdfBuilder::new().bootable().seed(4).build(),
    );
    // Nothing is enriched by itself, so the play data is there before the refetch.
    let config = Environment::for_tests(world.home.path()).paths.config;
    fs::create_dir_all(&config).unwrap();
    fs::write(
        config.join("settings.json"),
        r#"{"format": 1, "settings": {"library.fetch_new": "off"}}"#,
    )
    .unwrap();
    let app = world.start();
    pump_until(&app, || {
        app.library().games().len() == 2 && game(&app, LOTUS).variants().len() == 2
    });
    let lotus = game(&app, LOTUS);
    let id = *lotus.id();
    lotus.set_favourite(true);
    lotus.set_play_count(3);
    let job = app.metadata().refetch(Scope::Game(lotus.clone()));
    pump_until(&app, || job.state().is_ended());
    pump_until_idle(&app);

    let lotus = game(&app, LOTUS);
    assert_eq!(*lotus.id(), id);
    assert_eq!(lotus.key(), GameKey::Known(KnownId("hol:930".into())));
    assert_eq!(lotus.variants().len(), 2);
    assert!(lotus.favourite());
    assert_eq!(lotus.play_count(), 3);
    assert_eq!(app.library().games().len(), 2);
    app.shutdown();
}

#[test]
fn without_fetching_what_lies_beside_a_game_still_shows() {
    let world = World::new("metadata-local");
    // A PNG head of 320×400: the scanner reads no more of a picture.
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    png.extend(320u32.to_be_bytes());
    png.extend(400u32.to_be_bytes());
    png.extend([8, 6, 0, 0, 0, 0, 0, 0, 0]);
    world.stick.add_file("Games/Zeta Quest (1990).png", &png);
    world.stick.add_file(
        "Games/Zeta Quest (1990).txt",
        b"Zeta Quest (1990)\n\nFly the courier ship through the zeta sector and bring the crystals home before the storm.\n",
    );
    let config = Environment::for_tests(world.home.path()).paths.config;
    fs::create_dir_all(&config).unwrap();
    fs::write(
        config.join("settings.json"),
        r#"{"format": 1, "settings": {"library.fetch_new": "off"}}"#,
    )
    .unwrap();
    let app = world.start();
    pump_until(&app, || {
        app.library().games().len() == 2 && game(&app, ZETA).cover().image.is_some()
    });
    pump_until_idle(&app);
    let zeta = game(&app, ZETA);
    let image = zeta.cover().image.unwrap();
    assert!(image.ends_with("Zeta Quest (1990).png"), "{image:?}");
    assert_eq!(zeta.metadata_state(), MetadataState::Never);
    let details = app.metadata().details(&zeta);
    pump_until(&app, || details.state() == DetailsState::Ready);
    let description = details.description().expect("the text beside the game");
    assert!(description.value.text.contains("courier ship"));
    assert_eq!(world.requests(), 0, "no site was asked");
    app.shutdown();
    drop((app, details));

    // The next start keeps it and asks nothing.
    let app = world.start();
    pump_until(&app, || app.library().games().len() == 2);
    pump_until_idle(&app);
    assert!(game(&app, ZETA).cover().image.is_some());
    assert_eq!(world.requests(), 0);
    app.shutdown();
}

#[test]
fn the_games_there_at_the_start_are_queued_in_parts() {
    let home = TestHome::new("metadata-parts");
    let ctx = Context::new(Environment::for_tests(home.path()));
    for id in 1..=250 {
        let file = FileRef {
            source: SourceId::Device,
            path: RelPath::new(&format!("Games/Game {id}.hdf")),
            inner: Vec::new(),
            size: 1 << 20,
            mtime: Timestamp(1_700_000_000),
        };
        let variant = VariantRow {
            id: VariantId(id),
            source: SourceId::Device,
            folder: file.path.parent(),
            media: Media::HardFile(HardFile {
                file,
                partitioned: false,
            }),
            name: ParsedName::default(),
            languages: Arc::from([]),
            licence: None,
            hashes_known: false,
            embedded_ids: Vec::new(),
            settings: Vec::new(),
        };
        let title = format!("Game {id}");
        let key = GameKey::Title {
            key: TitleKey::of(&title),
            year: None,
            kind: Kind::Game,
        };
        let row = GameRow::new(GameId(id), key, &title, Kind::Game, Timestamp(0));
        ctx.library.add(variant, row);
    }
    let metadata = Metadata::new(&ctx);
    metadata.load(|| {});
    // The queue after each message, as the main loop applies them between frames.
    let mut counts = vec![metadata.queue.borrow().len()];
    let deadline = Instant::now() + Duration::from_secs(5);
    while counts.last() != Some(&250) {
        assert!(Instant::now() < deadline, "timed out: {counts:?}");
        ctx.jobs.wait(Some(Duration::from_millis(10)));
        ctx.jobs.pump(Duration::ZERO);
        ctx.turn.flush();
        counts.push(metadata.queue.borrow().len());
    }
    let most = counts.windows(2).map(|pair| pair[1] - pair[0]).max();
    assert_eq!((counts[0], most), (100, Some(100)), "{counts:?}");
}
