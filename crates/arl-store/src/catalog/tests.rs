use std::collections::HashSet;
use std::path::PathBuf;

use super::*;

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let path = std::env::temp_dir().join(format!("arl-catalog-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Folder(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The picture named `key` in the sample: pixel (x, y) is `key × 256 + y × 16 + x`.
fn picture(key: u64, (width, height): (u16, u16)) -> Vec<u8> {
    (0..height)
        .flat_map(|y| (0..width).flat_map(move |x| (key as u16 * 256 + y * 16 + x).to_be_bytes()))
        .collect()
}

fn game(id: u32, title: &str, section: u8) -> CatalogGame {
    CatalogGame {
        id,
        title: title.to_string(),
        publisher: String::new(),
        reason: String::new(),
        launches: Vec::new(),
        description: String::new(),
        credit: String::new(),
        tile: None,
        cover: None,
        year: None,
        genre: None,
        ambient: 0,
        ntsc: false,
        favourite: false,
        cd32_pad: false,
        mouse: false,
        recent: 0,
        kind: Kind::Game,
        media: Some(CatalogMedia::WhdloadInstall),
        disks: 0,
        chipset: Some(Chipset::Ocs),
        model: Some(AmigaModel::A500),
        players: 1,
        section,
    }
}

fn install(drawer: &str, slave: &str) -> CatalogLaunch {
    CatalogLaunch {
        drawer: drawer.to_string(),
        slave: slave.to_string(),
        options: "Preload NoWriteInfo SplashDelay=0".to_string(),
        quit_key: "F10".to_string(),
        returns: Returns::Returns,
        memory: 0x10_0000,
        ..CatalogLaunch::default()
    }
}

/// The sample of `stick-catalog.md` 9, written into `folder` with its pictures.
fn sample(folder: &Path) -> StickCatalog {
    const TILE: (u16, u16) = (4, 5);
    const COVER: (u16, u16) = (6, 8);
    let mut catalog = StickCatalog::new(Timestamp(1_797_379_200));
    catalog.games = vec![
        CatalogGame {
            publisher: "Psygnosis".into(),
            launches: vec![install("Games/A/Agony", "Agony.slave")],
            description: "Agony is a horizontal shooter.\nIt was released in 1992.".into(),
            credit: "From Wikipedia, CC BY-SA 4.0".into(),
            year: Some(Year(1992)),
            ambient: 0xF800,
            ..game(101, "Agony", b'A')
        },
        CatalogGame {
            launches: vec![
                CatalogLaunch {
                    made_from: MadeFrom::FilledInstall,
                    disks: 2,
                    kickstart: "kick34005.A500".into(),
                    kickstart_size: 262_144,
                    ..install("Games/B/Börje's Quest", "BorjesQuest.slave")
                },
                CatalogLaunch {
                    made_from: MadeFrom::GenericSlave,
                    disks: 2,
                    options: "Preload NoWriteInfo SplashDelay=0 Custom1=2".into(),
                    disk_key: "F9".into(),
                    returns: Returns::NotTested,
                    kickstart: "kick34005.A500".into(),
                    kickstart_size: 262_144,
                    memory: 0,
                    ..install("Games/B/Börje's Quest (disks)", "ARLBoot.slave")
                },
            ],
            ambient: 0x07E0,
            ntsc: true,
            media: Some(CatalogMedia::Floppies),
            disks: 2,
            players: 2,
            ..game(102, "Börje's Quest", b'B')
        },
        CatalogGame {
            publisher: "Virgin Games".into(),
            launches: vec![
                install("Games/C/Cannon Fodder", "CannonFodder.slave"),
                CatalogLaunch {
                    made_from: MadeFrom::FilledInstall,
                    disks: 2,
                    ..install("Games/C/Cannon Fodder (disks)", "CannonFodder.slave")
                },
            ],
            year: Some(Year(1993)),
            ambient: 0x001F,
            favourite: true,
            mouse: true,
            recent: 1,
            chipset: Some(Chipset::Ecs),
            ..game(103, "Cannon Fodder", b'C')
        },
        CatalogGame {
            publisher: "Domark".into(),
            reason: "Hard files are not supported yet.".into(),
            year: Some(Year(1989)),
            ambient: 0xFFE0,
            media: Some(CatalogMedia::HardFile),
            ..game(104, "Hard Drivin'", b'H')
        },
        CatalogGame {
            launches: vec![CatalogLaunch {
                kickstart: "kick40068.A1200".into(),
                kickstart_size: 524_288,
                archive: "Demos/Lodz Demo.lha".into(),
                unpacked: 1 << 20,
                saves: "ARL/saves".into(),
                ..install("LodzDemo", "LodzDemo.slave")
            }],
            ambient: 0xF81F,
            recent: 2,
            kind: Kind::Demo,
            chipset: Some(Chipset::Aga),
            model: Some(AmigaModel::A1200),
            ..game(105, "Lodz Demo", b'L')
        },
        CatalogGame {
            publisher: "Gremlin Graphics".into(),
            launches: vec![CatalogLaunch {
                quit_key: "Del".into(),
                returns: Returns::DoesNotReturn,
                ..install("Games/Zool", "Zool.slave")
            }],
            year: Some(Year(1992)),
            ambient: 0x07FF,
            cd32_pad: true,
            chipset: Some(Chipset::Aga),
            model: Some(AmigaModel::A1200),
            ..game(106, "Zool", b'Z')
        },
    ];

    let mut genres = CategoryNode::default();
    for (path, game) in [
        (&["Shooter", "Horizontal"][..], 0),
        (&["Shooter", "Run and gun"], 2),
        (&["Racing"], 3),
        (&["Platform"], 5),
        (&["Genre not known"], 1),
    ] {
        genres.add(path, game);
    }
    let mut folders = CategoryNode::default();
    for (path, game) in [
        (&["Games", "A"][..], 0),
        (&["Games", "B"], 1),
        (&["Games", "C"], 2),
        (&["Games", "H"], 3),
        (&["Demos"], 4),
        (&["Games"], 5),
    ] {
        folders.add(path, game);
    }
    let mut years = CategoryNode::default();
    for (path, game) in [
        (["1980s", "1989"], 3),
        (["1990s", "1992"], 0),
        (["1990s", "1993"], 2),
        (["1990s", "1992"], 5),
    ] {
        years.add(path, game);
    }
    for (name, tab, kind) in [
        ("Recently played", "Recent", TreeKind::RecentlyPlayed),
        ("Favourites", "Favourites", TreeKind::Favourites),
    ] {
        catalog.trees.push(CatalogTree {
            name: name.into(),
            tab: tab.into(),
            kind,
        });
    }
    let genre_tree = catalog.add_tree("Genres", "Genres", genres);
    catalog.add_tree("Folders", "Folders", folders);
    for (name, tab, kind) in [
        ("All games", "All", TreeKind::Games(vec![0, 1, 2, 3, 5])),
        ("Browse by", "Browse by", TreeKind::BrowseBy),
    ] {
        catalog.trees.push(CatalogTree {
            name: name.into(),
            tab: tab.into(),
            kind,
        });
    }
    catalog.add_tree("Years", "", years);
    catalog.trees.push(CatalogTree {
        name: "Can't start on THEA1200".into(),
        tab: String::new(),
        kind: TreeKind::Games(vec![3]),
    });
    for (index, category) in catalog.categories.iter().enumerate() {
        if category.tree == genre_tree {
            for &game in &category.games {
                catalog.games[game as usize].genre = Some(index as u16);
            }
        }
    }

    // Pictures: tiles and covers for all games but Börje's Quest, then a tile for every category
    // but "Demos", and an "All" tile for each category with children.
    let none = HashSet::new();
    let mut tiles = PicturePack::open(folder, StickCatalog::TILES, TILE, &none, &[]).unwrap();
    let mut covers = PicturePack::open(folder, StickCatalog::COVERS, COVER, &none, &[]).unwrap();
    let mut key = 0;
    let mut tile = |tiles: &mut PicturePack| {
        key += 1;
        tiles.place(key, || Some(picture(key, TILE))).unwrap()
    };
    for (index, game) in catalog.games.iter_mut().enumerate() {
        game.tile = (index != 1).then(|| tile(&mut tiles)).flatten();
        game.cover = (index != 1)
            .then(|| covers.place(index as u64 + 1, || Some(picture(index as u64 + 1, COVER))))
            .transpose()
            .unwrap()
            .flatten();
    }
    let parents: HashSet<u16> = catalog.categories.iter().filter_map(|c| c.parent).collect();
    for (index, category) in catalog.categories.iter_mut().enumerate() {
        if category.name != "Demos" {
            category.tile = tile(&mut tiles);
        }
        if parents.contains(&(index as u16)) {
            category.all_tile = tile(&mut tiles);
        }
    }
    catalog.tiles = tiles.finish().unwrap();
    catalog.covers = covers.finish().unwrap();
    catalog
}

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../amiga/tests/fixtures/catalog")
}

/// The C reader's tests read the files of the repository: the writer must still make them byte
/// for byte. `ARL_WRITE_FIXTURES=1` writes them anew after a change of the format.
#[test]
fn sample_is_the_fixture_of_the_c_tests() {
    if std::env::var_os("ARL_WRITE_FIXTURES").is_some() {
        let _ = fs::remove_dir_all(fixture());
        sample(&fixture()).write(&fixture()).unwrap();
    }
    let folder = Folder::new("sample");
    sample(&folder.0).write(&folder.0).unwrap();
    let names = |folder: &Path| -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    };
    assert_eq!(names(&fixture()), names(&folder.0));
    for name in names(&folder.0) {
        assert!(
            fs::read(folder.0.join(&name)).unwrap() == fs::read(fixture().join(&name)).unwrap(),
            "{name} differs from amiga/tests/fixtures/catalog; ARL_WRITE_FIXTURES=1 writes it anew"
        );
    }
}

#[test]
fn read_back_equal() {
    let folder = Folder::new("round-trip");
    let catalog = sample(&folder.0);
    catalog.write(&folder.0).unwrap();
    assert_eq!(StickCatalog::read(&folder.0).unwrap(), catalog);

    // Written again over the old files, smaller.
    let smaller = StickCatalog {
        games: vec![CatalogGame {
            genre: None,
            ..catalog.games[0].clone()
        }],
        trees: Vec::new(),
        categories: Vec::new(),
        ..catalog
    };
    smaller.write(&folder.0).unwrap();
    assert_eq!(StickCatalog::read(&folder.0).unwrap(), smaller);
}

/// Method 3: the generic slave with the disk images' folder in the archive's field.
#[test]
fn reads_back_the_generic_slave_with_disk_images_in_place() {
    let folder = Folder::new("disks-in-place");
    let mut catalog = sample(&folder.0);
    let disks = CatalogLaunch {
        made_from: MadeFrom::GenericSlave,
        disks: 2,
        data: "Games/B".into(),
        options: "NoWriteInfo SplashDelay=0 Custom=\"Quest.m3u\"".into(),
        ..install("ARL", "ARLDisk13.slave")
    };
    catalog.games[1].launches = vec![disks.clone()];
    catalog.write(&folder.0).unwrap();
    let launches = fs::read(folder.0.join("launch.dat")).unwrap();
    let first = catalog.games[0].launches.len() * 48;
    assert_eq!(launches[first], 3);
    let read = StickCatalog::read(&folder.0).unwrap();
    assert_eq!(read.games[1].launches, [disks]);
    assert_eq!(read.games[1].launches[0].place(), "Games/B");
}

#[test]
fn the_header_alone_gives_when_and_how_many_games() {
    let folder = Folder::new("made");
    assert_eq!(StickCatalog::made(&folder.0), None);
    let catalog = sample(&folder.0);
    catalog.write(&folder.0).unwrap();
    assert_eq!(
        StickCatalog::made(&folder.0),
        Some((catalog.created, catalog.games.len() as u32))
    );
    fs::write(folder.0.join("catalog.hdr"), b"ARLC").unwrap();
    assert_eq!(StickCatalog::made(&folder.0), None);
}

/// The values the C reader finds where the specification puts them.
#[test]
fn records_hold_the_ranges_of_the_specification() {
    let folder = Folder::new("ranges");
    let catalog = sample(&folder.0);
    catalog.write(&folder.0).unwrap();
    let file = |name: &str| fs::read(folder.0.join(name)).unwrap();
    let header = file("catalog.hdr");
    assert_eq!(header.len(), 64);
    assert_eq!((word(&header, 4), word(&header, 6)), (2, 1));
    // Games, launch records, trees, categories.
    let counts: Vec<u32> = (12..28).step_by(4).map(|at| long(&header, at)).collect();
    assert_eq!(counts, [6, 7, 8, catalog.categories.len() as u32]);
    let sizes: Vec<u16> = (48..64).step_by(2).map(|at| word(&header, at)).collect();
    assert_eq!(sizes, [64, 48, 24, 36, 4, 5, 6, 8]);

    let strings = file("strings.dat");
    let string = |offset: u32| {
        let tail = &strings[offset as usize..];
        tail[..tail.iter().position(|&byte| byte == 0).unwrap()].to_vec()
    };
    let games = file("games.dat");
    let record = |index: usize| &games[index * 64..][..64];
    assert_eq!(string(long(record(1), 4)), b"B\xF6rje's Quest");
    // Hard Drivin' cannot start: no launch record, its reason.
    assert_eq!((record(3)[48], long(record(3), 16)), (0, 0));
    assert_eq!(
        string(long(record(3), 12)),
        b"Hard files are not supported yet."
    );
    // Cannon Fodder's two records follow Börje's Quest's two.
    assert_eq!((long(record(2), 16), record(2)[48]), (3, 2));
    let launches = file("launch.dat");
    let launch = |index: usize| &launches[index * 48..][..48];
    assert_eq!(&launch(3)[..4], &[1, 0, 0, 1]);
    assert_eq!(&launch(4)[..4], &[1, 1, 2, 1]);
    assert_eq!((long(launch(4), 36), long(launch(4), 40)), (0, 0));
    // Lodz Demo starts from its archive (method 2), with the drawer in the archive.
    assert_eq!(&launch(5)[..4], &[2, 0, 0, 1]);
    assert_eq!(string(long(launch(5), 36)), b"Demos/Lodz Demo.lha");
    assert_eq!(string(long(launch(5), 4)), b"LodzDemo");
    assert_eq!(
        (long(launch(5), 40), string(long(launch(5), 44))),
        (1 << 20, b"ARL/saves".to_vec())
    );
    // Börje's Quest's generic slave is not tested; Zool takes over the keyboard.
    assert_eq!((launch(2)[3], launch(6)[3]), (0, 2));
    let texts = file("texts.dat");
    let description = &texts[long(record(0), 20) as usize..][..usize::from(word(record(0), 36))];
    assert_eq!(
        description,
        b"Agony is a horizontal shooter.\nIt was released in 1992."
    );

    let entries = file("catgames.dat");
    let list = |record: &[u8], at: usize| -> Vec<u32> {
        let (first, count) = (long(record, at) as usize, long(record, at + 4) as usize);
        (first..first + count)
            .map(|entry| long(&entries, entry * 4))
            .collect()
    };
    let trees = file("trees.dat");
    let tree = |index: usize| &trees[index * 24..][..24];
    // Genres, the third tab: its four top categories from 0.
    assert_eq!(
        (tree(2)[8], word(tree(2), 10), word(tree(2), 12)),
        (0, 0, 4)
    );
    assert_eq!(list(tree(4), 16), [0, 1, 2, 3, 5]);
    assert_eq!(string(long(tree(5), 4)), b"Browse by");
    assert_eq!((tree(7)[8], long(tree(7), 4)), (1, 0));

    let categories = file("cats.dat");
    let category = |index: usize| &categories[index * 36..][..36];
    let named = |name: &[u8]| {
        (0..catalog.categories.len())
            .find(|&index| string(long(category(index), 4)) == name)
            .unwrap()
    };
    // Shooter: no games of its own, both of its children's below it, an "All" tile.
    let shooter = category(named(b"Shooter"));
    let horizontal = named(b"Horizontal");
    assert_eq!(word(shooter, 8) as usize, horizontal);
    assert_eq!(word(shooter, 10), 2);
    assert_eq!((list(shooter, 12), list(shooter, 20)), (vec![], vec![0, 2]));
    assert_ne!(long(shooter, 32), NONE32);
    // Without children: no "All" tile, and the two lists are one.
    let racing = category(named(b"Racing"));
    assert_eq!((word(racing, 10), long(racing, 32)), (0, NONE32));
    assert_eq!(&racing[12..20], &racing[20..28]);
    // Games: its own game after its children's.
    let games_folder = category(named(b"Games"));
    assert_eq!(list(games_folder, 12), [5]);
    assert_eq!(list(games_folder, 20), [0, 1, 2, 3, 5]);
    assert_eq!(long(category(named(b"Demos")), 28), NONE32);
}

#[test]
fn trees_keep_siblings_together() {
    let mut catalog = StickCatalog::new(Timestamp(0));
    let mut root = CategoryNode::default();
    for (path, game) in [(["a", "x"], 0), (["b", "y"], 1), (["a", "z"], 2)] {
        root.add(path, game);
    }
    root.add(["b"], 3);
    root.add(["a", "x"], 4);
    catalog.add_tree("Tree", "", root);
    let shown: Vec<(Option<u16>, &str)> = (catalog.categories.iter())
        .map(|category| (category.parent, category.name.as_str()))
        .collect();
    assert_eq!(
        shown,
        [
            (None, "a"),
            (None, "b"),
            (Some(0), "x"),
            (Some(0), "z"),
            (Some(1), "y")
        ]
    );
    assert_eq!(catalog.categories[2].games, [0, 4]);
    let all = catalog.category_games();
    assert_eq!((&all[0], &all[1]), (&vec![0, 2, 4], &vec![1, 3]));
}

#[test]
fn strings_in_latin1() {
    let mut strings = Strings::default();
    let titles = ["Börje", "Łódź – “Ša”…", "Œuvre\ttwo", "日本", ""];
    let offsets: Vec<u32> = titles.iter().map(|title| strings.add(title)).collect();
    assert_eq!(offsets[4], 0);
    assert_eq!(strings.add("Börje"), offsets[0]);
    let text = |offset: u32| {
        let tail = &strings.bytes[offset as usize..];
        tail[..tail.iter().position(|&b| b == 0).unwrap()].to_vec()
    };
    assert_eq!(text(offsets[0]), b"B\xF6rje");
    assert_eq!(text(offsets[1]), b"L\xF3dz - \"Sa\"...");
    assert_eq!(text(offsets[2]), b"OEuvre two");
    assert_eq!(text(offsets[3]), b"??");
    assert_eq!(latin1("one\ntwo", false), b"one two");
    assert_eq!(latin1("one\ntwo", true), b"one\ntwo");
}

/// A catalog of 2.0, as sticks prepared before 2.1 have it: launch records of 36 bytes.
#[test]
fn reads_2_0() {
    let folder = Folder::new("two-zero");
    let catalog = sample(&folder.0);
    catalog.write(&folder.0).unwrap();
    let path = |name: &str| folder.0.join(name);
    let launches: Vec<u8> = (fs::read(path("launch.dat"))
        .unwrap()
        .as_chunks::<48>()
        .0
        .iter())
    .flat_map(|record| record[..36].to_vec())
    .collect();
    fs::write(path("launch.dat"), launches).unwrap();
    let mut header = fs::read(path("catalog.hdr")).unwrap();
    header[6..8].copy_from_slice(&0u16.to_be_bytes());
    header[50..52].copy_from_slice(&36u16.to_be_bytes());
    fs::write(path("catalog.hdr"), header).unwrap();
    let read = StickCatalog::read(&folder.0).unwrap();
    assert_eq!(read.games[0].launches, catalog.games[0].launches);
    assert_eq!(read.games[2].launches, catalog.games[2].launches);
    let lodz = &read.games[4].launches[0];
    assert_eq!(
        (lodz.drawer.as_str(), lodz.archive.as_str()),
        ("LodzDemo", "")
    );
}

/// A reader of 2.1 reads a catalog of 2.2: longer records, a longer header, another file, and
/// codes it does not know.
#[test]
fn reads_a_later_minor_version() {
    let folder = Folder::new("minor");
    let catalog = sample(&folder.0);
    catalog.write(&folder.0).unwrap();
    let path = |name: &str| folder.0.join(name);
    let mut header = fs::read(path("catalog.hdr")).unwrap();
    for (name, at) in [
        ("games.dat", 48),
        ("launch.dat", 50),
        ("trees.dat", 52),
        ("cats.dat", 54),
    ] {
        let size = usize::from(word(&header, at));
        let records: Vec<u8> = (fs::read(path(name)).unwrap().chunks_exact(size))
            .flat_map(|record| [record, &[0xAB; 4]].concat())
            .collect();
        fs::write(path(name), records).unwrap();
        header[at..at + 2].copy_from_slice(&(size as u16 + 4).to_be_bytes());
    }
    header[6..8].copy_from_slice(&2u16.to_be_bytes());
    header.extend([0xCD; 8]);
    fs::write(path("catalog.hdr"), &header).unwrap();
    fs::write(path("screens.dat"), [1, 2, 3]).unwrap();
    assert_eq!(StickCatalog::read(&folder.0).unwrap(), catalog);

    // A new kind for Agony, a new method for Börje's Quest's second record, a new media code for
    // Zool, a new kind for the Genres tree: Agony and the Genres tree with its categories are left
    // out, and so are the references to them.
    let mut games = fs::read(path("games.dat")).unwrap();
    games[49] = 9;
    games[5 * 68 + 50] = 9;
    fs::write(path("games.dat"), games).unwrap();
    let mut launches = fs::read(path("launch.dat")).unwrap();
    launches[2 * 52] = 9;
    fs::write(path("launch.dat"), launches).unwrap();
    let mut trees = fs::read(path("trees.dat")).unwrap();
    trees[2 * 28 + 8] = 9;
    fs::write(path("trees.dat"), trees).unwrap();
    let read = StickCatalog::read(&folder.0).unwrap();
    let titles: Vec<&str> = read.games.iter().map(|game| game.title.as_str()).collect();
    assert_eq!(titles[0], "Börje's Quest");
    assert_eq!(read.games[0].launches.len(), 1);
    assert_eq!(read.games[4].media, None);
    assert!(read.games.iter().all(|game| game.genre.is_none()));
    assert_eq!(read.trees.len(), 7);
    assert!(read.trees.iter().all(|tree| tree.name != "Genres"));
    let folders = read
        .trees
        .iter()
        .position(|tree| tree.name == "Folders")
        .unwrap();
    assert!(read.categories[0].tree == folders as u16);
    assert_eq!(read.trees[3].kind, TreeKind::Games(vec![0, 1, 2, 4]));
}

#[test]
fn bad_references_count_as_none() {
    let folder = Folder::new("references");
    let catalog = sample(&folder.0);
    catalog.write(&folder.0).unwrap();
    let path = folder.0.join("games.dat");
    let mut games = fs::read(&path).unwrap();
    games[4..8].copy_from_slice(&0x7FFF_FFFFu32.to_be_bytes()); // title
    games[20..24].copy_from_slice(&0x7FFF_FFFFu32.to_be_bytes()); // description
    games[28..32].copy_from_slice(&1000u32.to_be_bytes()); // tile slot
    games[40..42].copy_from_slice(&900u16.to_be_bytes()); // genre
    games[64 + 16..64 + 20].copy_from_slice(&7u32.to_be_bytes()); // launch records beyond the file
    fs::write(&path, games).unwrap();
    let read = StickCatalog::read(&folder.0).unwrap();
    let agony = &read.games[0];
    assert_eq!((agony.title.as_str(), agony.description.as_str()), ("", ""));
    assert_eq!((agony.tile, agony.genre), (None, None));
    assert_eq!(agony.cover, catalog.games[0].cover);
    assert!(read.games[1].launches.is_empty());
}

#[test]
fn refuses_another_major_version_and_damage() {
    let folder = Folder::new("refused");
    sample(&folder.0).write(&folder.0).unwrap();
    let path = |name: &str| folder.0.join(name);
    let damaged = |change: &dyn Fn()| {
        let saved: Vec<(PathBuf, Vec<u8>)> =
            ["catalog.hdr", "cats.dat", "strings.dat", "catgames.dat"]
                .map(|name| (path(name), fs::read(path(name)).unwrap()))
                .into();
        change();
        let read = StickCatalog::read(&folder.0);
        for (path, bytes) in saved {
            fs::write(path, bytes).unwrap();
        }
        matches!(read, Err(StoreError::Damaged(_)))
    };
    let header = fs::read(path("catalog.hdr")).unwrap();
    let set = |at: usize, bytes: &[u8]| {
        let mut header = header.clone();
        header[at..at + bytes.len()].copy_from_slice(bytes);
        fs::write(path("catalog.hdr"), header).unwrap();
    };
    assert!(damaged(&|| set(4, &3u16.to_be_bytes())));
    assert!(damaged(&|| set(12, &7u32.to_be_bytes())));
    assert!(damaged(&|| set(54, &20u16.to_be_bytes())));
    assert!(damaged(&|| set(40, &1000u32.to_be_bytes())));
    assert!(damaged(
        &|| fs::write(path("catalog.hdr"), &header[..40]).unwrap()
    ));
    assert!(damaged(&|| {
        let mut strings = fs::read(path("strings.dat")).unwrap();
        *strings.last_mut().unwrap() = b'x';
        fs::write(path("strings.dat"), strings).unwrap();
    }));
    assert!(damaged(&|| {
        let mut categories = fs::read(path("cats.dat")).unwrap();
        categories[16..20].copy_from_slice(&1000u32.to_be_bytes());
        fs::write(path("cats.dat"), categories).unwrap();
    }));
    // A game index past games.dat, as the C reader sees it.
    assert!(damaged(&|| {
        let mut entries = fs::read(path("catgames.dat")).unwrap();
        entries[..4].copy_from_slice(&6u32.to_be_bytes());
        fs::write(path("catgames.dat"), entries).unwrap();
    }));
    assert!(StickCatalog::read(&folder.0).is_ok());
    fs::remove_file(path("catalog.hdr")).unwrap();
    assert!(StickCatalog::read(&folder.0).is_err());
}

#[test]
fn packs_keep_their_slots() {
    const SIZE: (u16, u16) = (2, 2);
    let folder = Folder::new("pack");
    let pack_file = folder.0.join(StickCatalog::TILES);
    let keys = |keys: &[u64]| keys.iter().copied().collect::<HashSet<u64>>();
    let mut pack =
        PicturePack::open(&folder.0, StickCatalog::TILES, SIZE, &keys(&[]), &[]).unwrap();
    for key in [10, 20, 30, 40] {
        assert_eq!(
            pack.place(key, || Some(picture(key, SIZE))).unwrap(),
            Some(key as u32 / 10 - 1)
        );
    }
    assert_eq!(pack.place(50, || None).unwrap(), None);
    assert_eq!(pack.finish().unwrap().slots, 4);

    // 20 and 40 go: 40 was last, so the pack gets shorter; 50 takes the slot of 20; 10 and 30
    // stay where they are and are not drawn again.
    fs::write(folder.0.join("catalog.hdr"), b"ARLC").unwrap();
    let mut pack = PicturePack::open(
        &folder.0,
        StickCatalog::TILES,
        SIZE,
        &keys(&[10, 30, 50]),
        &[],
    )
    .unwrap();
    assert!(!folder.0.join("catalog.hdr").exists());
    let drawn = |key: u64| -> Option<Vec<u8>> { panic!("{key} is in the pack") };
    assert_eq!(pack.place(30, || drawn(30)).unwrap(), Some(2));
    assert_eq!(pack.place(50, || Some(picture(50, SIZE))).unwrap(), Some(1));
    assert_eq!(pack.place(10, || drawn(10)).unwrap(), Some(0));
    assert_eq!(pack.finish().unwrap().slots, 3);
    let bytes = fs::read(&pack_file).unwrap();
    assert_eq!(bytes.len(), 3 * 8);
    assert_eq!(&bytes[8..16], picture(50, SIZE));
    assert_eq!(&bytes[16..24], picture(30, SIZE));

    // Pictures of another size: every slot is free.
    let mut pack =
        PicturePack::open(&folder.0, StickCatalog::TILES, (1, 1), &keys(&[10]), &[]).unwrap();
    assert_eq!(
        pack.place(10, || Some(picture(10, (1, 1)))).unwrap(),
        Some(0)
    );
}

#[test]
fn front_pictures_move_to_the_first_slots() {
    const SIZE: (u16, u16) = (2, 2);
    let folder = Folder::new("front");
    let keys = |keys: &[u64]| keys.iter().copied().collect::<HashSet<u64>>();
    let mut pack =
        PicturePack::open(&folder.0, StickCatalog::TILES, SIZE, &keys(&[]), &[]).unwrap();
    for key in [10, 20, 30, 40] {
        pack.place(key, || Some(picture(key, SIZE))).unwrap();
    }
    pack.finish().unwrap();

    // 40 and 10 move to the front without being drawn, 50 is drawn into its place between them;
    // 20 and 30 leave the front's slots for free ones behind it.
    let wanted = keys(&[10, 20, 30, 40, 50]);
    let front = [40, 50, 10];
    let mut pack =
        PicturePack::open(&folder.0, StickCatalog::TILES, SIZE, &wanted, &front).unwrap();
    let drawn = |key: u64| -> Option<Vec<u8>> { panic!("{key} is in the pack") };
    assert_eq!(pack.place(10, || drawn(10)).unwrap(), Some(2));
    assert_eq!(pack.place(20, || drawn(20)).unwrap(), Some(3));
    assert_eq!(pack.place(30, || drawn(30)).unwrap(), Some(4));
    assert_eq!(pack.place(40, || drawn(40)).unwrap(), Some(0));
    assert_eq!(pack.place(50, || Some(picture(50, SIZE))).unwrap(), Some(1));
    assert_eq!(pack.finish().unwrap().slots, 5);
    let bytes = fs::read(folder.0.join(StickCatalog::TILES)).unwrap();
    for (slot, key) in [40, 50, 10, 20, 30].into_iter().enumerate() {
        assert_eq!(bytes[slot * 8..slot * 8 + 8], picture(key, SIZE));
    }

    // The same front again: nothing moves.
    let mut pack =
        PicturePack::open(&folder.0, StickCatalog::TILES, SIZE, &wanted, &front).unwrap();
    for (slot, key) in [40, 50, 10, 20, 30].into_iter().enumerate() {
        assert_eq!(pack.place(key, || drawn(key)).unwrap(), Some(slot as u32));
    }
}

#[test]
fn first_tiles_are_where_a_start_opens() {
    let folder = Folder::new("first");
    let old = sample(&folder.0);
    // Recently played by rank, Favourites, All games; each tile once.
    let tops = [
        Tile::Game(2),
        Tile::Game(4),
        Tile::Game(0),
        Tile::Game(1),
        Tile::Game(3),
        Tile::Game(5),
    ];
    assert_eq!(old.first_tiles(None), tops);

    // In Genres › Shooter, on "Run and gun": its "All" tile and children first.
    let session = Session {
        tree: 2,
        category: Some(0),
        focused_category: Some(5),
        ..Session::default()
    };
    let first = old.first_tiles(Some((&old, &session)));
    assert_eq!(
        first[..3],
        [Tile::All(0), Tile::Category(4), Tile::Category(5)]
    );
    assert_eq!(first[3..], tops);

    // A catalog built anew: the tree and categories are found by their names.
    let mut new = old.clone();
    new.trees.clear();
    new.categories.clear();
    let mut folders = CategoryNode::default();
    for (path, game) in [(&["Demos"][..], 4), (&["Games", "C"], 2), (&["Games"], 5)] {
        folders.add(path, game);
    }
    new.add_tree("Folders", "Folders", folders);
    let mut session = Session {
        tree: 3,
        category: Some(6),
        focused_category: Some(10),
        ..Session::default()
    };
    let games = [Tile::All(1), Tile::Category(2), Tile::Game(5)];
    assert_eq!(new.first_tiles(Some((&old, &session))), games);
    session.all = true;
    assert_eq!(
        new.first_tiles(Some((&old, &session))),
        [Tile::Game(2), Tile::Game(5)]
    );

    // Far down a view: the rows around the focus, the focused row second, as the grid reads them.
    new.games
        .extend((6..70).map(|index| game(1000 + index, "More", b'M')));
    new.trees[0].kind = TreeKind::Games((0..70).collect());
    let session = Session {
        tree: 3,
        focused_game: Some(1040),
        ..Session::default()
    };
    // The tree is now also the catalog's All games: its first rows follow, those not read yet.
    let first = new.first_tiles(Some((&old, &session)));
    let rows = [4, 5, 6, 7, 3, 2, 8, 0, 1].into_iter();
    let rows: Vec<Tile> = (rows.flat_map(|row| row * 7..row * 7 + 7))
        .map(Tile::Game)
        .collect();
    assert_eq!(first, rows);
}
