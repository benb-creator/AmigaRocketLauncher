use arl_testkit::{AdfBuilder, HardDiskBuilder, LhaBuilder, SlaveBuilder};

use super::*;
use crate::context::TestHome;

/// An install script of wepl's template, with its method's part of `P_MakeImages`.
fn script(version: u8, sub_dir: &str, images: &str) -> String {
    format!(
        "; $Id: Install 1.26 $\n\
         (set #multiple-versions \"\")\t\t;set to <> \"\" if there are multiple versions\n\
         (set #version {version})\t\t;0=RawDIC 1=Patcher 2=DIC 3=Files\n\
         (set #sub-dir \"{sub_dir}\")\t\t;sub directory containing data files\n\
         (procedure P_MakeImages\n\
           (select #version\n\
             ((set #last-file \"Disk.1\") (P_AskSrcDrvRaw) (run \"RawDIC SLAVE=x.islave\"))\n\
             (\"\")\n\
             ({images})\n\
             ((set #AD_disk \"es2\") (P_AskDisk) (copyfiles (source (\"%s:\" #AD_disk)) (dest #dest) (all)))\n\
           )\n\
         )\n\
         (procedure P_CreateImage (run \"DIC\"))\n"
    )
}

/// Two images, as the template's example makes them.
const TWO_IMAGES: &str = "(set #CI_disknum 1) (set #CI_diskname (\"%s Disk %ld\" @app-name #CI_disknum)) \
    (set #CI_disklen 901120) (P_CreateImage) (set #CI_disknum 2) (P_CreateImage)";

#[test]
fn the_method_comes_from_the_install_script() {
    let method = |text: &str| WhdInstall::method(text);
    assert_eq!(
        method(&script(2, "", TWO_IMAGES)),
        (InstallMethod::Images { disks: 2 }, String::new())
    );
    // A loop over the disks: the number it stays below.
    let looped = "(set #CI_disknum 1) (while (< #CI_disknum 4) (P_CreateImage) \
        (set #CI_disknum (+ #CI_disknum 1)))";
    assert_eq!(
        method(&script(2, "data", looped)).0,
        InstallMethod::Images { disks: 3 }
    );
    assert_eq!(
        method(&script(3, "data", TWO_IMAGES)),
        (InstallMethod::Files, "data".to_string())
    );
    assert_eq!(method(&script(0, "", TWO_IMAGES)).0, InstallMethod::RawDic);
    assert_eq!(method(&script(1, "", TWO_IMAGES)).0, InstallMethod::Other);
    let versions = script(2, "", TWO_IMAGES).replace(
        "(set #multiple-versions \"\")",
        "(set #multiple-versions \"yes\")",
    );
    assert_eq!(method(&versions).0, InstallMethod::Other);
    // The older template: the select picks the release, `#version` is set at the end.
    let older = "(set #multiple-versions \"\")\n(set #sub-dir \"data\")\n\
        (procedure P_MakeImages (select #version ((set #AD_disk @app-name) (P_Disk) \
        (copyfiles (source (\"%s:\" #AD_disk)) (dest #dest) (pattern \"(688|688.mlb)\")))))\n\
        (set #version 0)\n";
    assert_eq!(method(older), (InstallMethod::Files, "data".to_string()));
    let plain = "(procedure P_MakeImages (set #CI_disknum 1) (set #CI_skiptrk 1) (P_CreateImage))";
    assert_eq!(method(plain).0, InstallMethod::Images { disks: 1 });
    let releases = older
        .replace(
            "(set #multiple-versions \"\")",
            "(set #multiple-versions \"y\")",
        )
        .replace(
            "(select #version (",
            "(select #version ((copyfiles (source \"Disk:\") (all))) (",
        );
    assert_eq!(method(&releases).0, InstallMethod::Files);
    let mixed = releases.replace(
        "((copyfiles (source \"Disk:\") (all)))",
        "((P_CreateImage))",
    );
    // A script of its own copies the files of a disk it asks for, and the slave.
    let own = "(procedure P_disk (askdisk (dest \"Eagle's Rider\")))\n\
        (copyfiles (source (\"%s.slave\" #name)) (dest #dest))\n\
        (P_disk) (copyfiles (source \"Eagle's Rider:\") (dest #dest) (all))";
    assert_eq!(method(own).0, InstallMethod::Files);
    let slave_only = "(copyfiles (source (\"%s.slave\" #name)) (dest #dest))";
    assert_eq!(method(slave_only).0, InstallMethod::Other);
    assert_eq!(method(&mixed).0, InstallMethod::Other);
    // Comments and texts with parentheses do not break the forms.
    let odd = script(
        2,
        "",
        "(message \"Insert (disk) 1; now\") (P_CreateImage) ; (P_CreateImage)",
    );
    assert_eq!(method(&odd).0, InstallMethod::Images { disks: 1 });
}

/// A cache folder with one bulk archive of four installs and refs.txt.
fn cache(home: &TestHome) -> PathBuf {
    let folder = home.path().join("whdload-installs");
    add_bulk(&folder);
    folder
}

/// Writes into `folder` a bulk archive of four installs and refs.txt: GoldenAxe and Gem-X take
/// two disk images, Gods copies files into `data`, Gauntlet2 uses RawDIC.
pub(crate) fn add_bulk(folder: &Path) {
    fs::create_dir_all(folder).unwrap();
    let package = |name: &str, script: String| {
        // Gods's slave reads its files from `data`, as its script copies them there.
        let slave = match name {
            "Gods" => SlaveBuilder::new().current_dir("data").build(),
            _ => SlaveBuilder::new().build(),
        };
        LhaBuilder::new()
            .level(2)
            .add_folder(&format!("{name}Install"))
            .add_file(&format!("{name}Install/{name}.slave"), &slave)
            .add_file(&format!("{name}Install/OSEmu.400"), b"emulation")
            .add_file(&format!("{name}Install/Install"), script.as_bytes())
            .add_file(&format!("{name}Install/Install.info"), b"\xE3\x10")
            .add_file(&format!("{name}Install/ReadMe"), b"Read me")
            .add_file(&format!("{name}Install/src/{name}.asm"), b"; source")
            .add_file(&format!("{name}Install.info"), b"\xE3\x10")
            .build()
    };
    let bulk = LhaBuilder::new()
        .add_file(
            "GoldenAxe.lha",
            &package("GoldenAxe", script(2, "", TWO_IMAGES)),
        )
        .add_file("Gods.lha", &package("Gods", script(3, "data", "")))
        .add_file("Gauntlet2.lha", &package("Gauntlet2", script(0, "", "")))
        .add_file("Gem-X.lha", &package("Gem-X", script(2, "", TWO_IMAGES)))
        .build();
    fs::write(folder.join("WHDIGamesG-I.lzh"), bulk).unwrap();
    let refs = "# database\n\
        games#GoldenAxe#Golden Axe#Virgin#w##1300#700###\n\
        games#Gods#Gods*Gods - Deluxe#Renegade/Bitmap Brothers#w##1316#679###\n\
        games#Gauntlet2#Gauntlet II#U.S. Gold#w##!1290#!650###\n\
        games#Gem-X#Gem'X#Kaneko#w##2000#900###\n\
        demos#Gods#Gods Demo#Nobody#w##1#1###\n";
    fs::write(folder.join("refs.txt"), refs).unwrap();
}

#[test]
fn installs_are_indexed_once_and_matched_by_id_and_name() {
    let home = TestHome::new("whd-installs-find");
    let folder = cache(&home);
    let installs = WhdInstalls::read(&folder);
    let methods: Vec<(&str, InstallMethod)> = (installs.installs.iter())
        .map(|install| (install.name.as_str(), install.method))
        .collect();
    assert_eq!(
        methods,
        [
            ("GoldenAxe", InstallMethod::Images { disks: 2 }),
            ("Gods", InstallMethod::Files),
            ("Gauntlet2", InstallMethod::RawDic),
            ("Gem-X", InstallMethod::Images { disks: 2 }),
        ]
    );
    assert_eq!(installs.installs[1].slave, "GodsInstall/Gods.slave");
    // The index is kept and read again while the archive stays the same.
    let index = folder.join("WHDIGamesG-I.lzh.idx");
    let text = fs::read_to_string(&index).unwrap();
    fs::write(&index, text.replace("Gods\tfiles", "Gods\trawdic")).unwrap();
    let again = WhdInstalls::read(&folder);
    assert_eq!(again.installs[1].method, InstallMethod::RawDic);

    let find = |title: &str, publisher: &str, ids: &[&str]| {
        let ids: Vec<String> = ids.iter().map(|id| id.to_string()).collect();
        let clues = InstallClues {
            title,
            publisher,
            ids: &ids,
        };
        installs.find(&clues).map(|install| install.name.clone())
    };
    assert_eq!(
        find("Something", "", &["whdload:goldenaxe"]).as_deref(),
        Some("GoldenAxe")
    );
    assert_eq!(
        find("Something", "", &["hol:1290"]).as_deref(),
        Some("Gauntlet2")
    );
    assert_eq!(find("Other", "", &["lemon:679"]).as_deref(), Some("Gods"));
    assert_eq!(find("Gods - Deluxe", "", &[]).as_deref(), Some("Gods"));
    assert_eq!(
        find("Golden Axe", "Virgin Games", &[]).as_deref(),
        Some("GoldenAxe")
    );
    assert_eq!(find("Gem'X", "", &[]).as_deref(), Some("Gem-X"));
    assert_eq!(find("Gods Demo", "", &[]), None);
    assert_eq!(find("Galaxy Force", "", &["hol:1"]), None);
}

#[test]
fn ids_come_from_the_addresses_of_pages() {
    let id = |address| InstallClues::id_of(address);
    assert_eq!(
        id("https://whdload.de/games/Turrican2.html").as_deref(),
        Some("whdload:Turrican2")
    );
    assert_eq!(id("http://hol.abime.net/925").as_deref(), Some("hol:925"));
    assert_eq!(
        id("https://www.lemonamiga.com/games/details.php?id=1081").as_deref(),
        Some("lemon:1081")
    );
    assert_eq!(id("https://whdload.de/games/all.html?x=1"), None);
    assert_eq!(id("https://en.wikipedia.org/wiki/Gods_(video_game)"), None);
}

#[test]
fn an_install_is_filled_with_disk_images_or_their_files() {
    let home = TestHome::new("whd-installs-build");
    let installs = WhdInstalls::read(&cache(&home));
    let build = |name: &str, disks: &[Vec<u8>]| {
        (installs.installs.iter())
            .find(|install| install.name == name)
            .unwrap()
            .build(installs.folder(), disks)
    };
    let disk = |seed| AdfBuilder::new().bootable().seed(seed).build();

    let built = build("GoldenAxe", &[disk(1), disk(2), disk(3)]).unwrap();
    let paths: Vec<&str> = (built.members.iter())
        .map(|(path, _)| path.as_str())
        .collect();
    assert_eq!(
        paths,
        [
            "GoldenAxe",
            "GoldenAxe/Disk.1",
            "GoldenAxe/Disk.2",
            "GoldenAxe/GoldenAxe.slave",
            "GoldenAxe/OSEmu.400",
            "GoldenAxe/ReadMe"
        ]
    );
    assert_eq!(built.members[1].1.as_deref(), Some(disk(1).as_slice()));
    assert_eq!(
        (built.drawer.as_str(), built.slave.as_str(), built.disks),
        ("GoldenAxe", "GoldenAxe.slave", 2)
    );
    assert_eq!(
        built.unpacked(),
        2 * 901_120 + 9 + 7 + built.members[3].1.as_ref().unwrap().len() as u64
    );
    let mut bytes = Vec::new();
    built.write(&mut bytes).unwrap();
    assert_eq!(bytes.len() as u64, built.size());
    assert!(matches!(
        build("GoldenAxe", &[disk(1)]),
        Err(FillObstacle::Disks)
    ));

    let files = HardDiskBuilder::new()
        .boot_type(0x444F_5300)
        .volume("Gods")
        .file("Gods", b"code")
        .file("level/1", &[7; 2000])
        .adf();
    let built = build("Gods", &[files]).unwrap();
    let paths: Vec<&str> = (built.members.iter())
        .map(|(path, _)| path.as_str())
        .collect();
    assert_eq!(
        paths,
        [
            "Gods",
            "Gods/Gods.slave",
            "Gods/ReadMe",
            "Gods/data",
            "Gods/data/Gods",
            "Gods/data/OSEmu.400",
            "Gods/data/level",
            "Gods/data/level/1"
        ]
    );
    assert_eq!(built.members[7].1.as_deref(), Some(&[7; 2000][..]));
    assert_eq!(built.disks, 0);
    assert!(matches!(
        build("Gods", &[AdfBuilder::new().trackloader().build()]),
        Err(FillObstacle::Data)
    ));
    assert!(matches!(
        build("Gauntlet2", &[disk(1)]),
        Err(FillObstacle::RawDic)
    ));
}

/// Fetches into `folder` on a job, as the look at a stick does; gives the number of installs.
fn fetch(ctx: &crate::Context, folder: &Path, now: i64) -> usize {
    use std::cell::Cell;
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    use crate::{JobEnd, JobSpec, Lane, Task};

    struct Fetch(PathBuf, i64);
    impl Task for Fetch {
        type Update = ();
        type Done = usize;
        fn run(self: Box<Self>, ctx: &TaskContext<()>) -> usize {
            WhdInstalls::fetch(&self.0, ctx, self.1).installs.len()
        }
    }
    let found = Rc::new(Cell::new(None));
    let spec = JobSpec::internal(Lane::Net("archive.whdload.de".into()));
    ctx.jobs
        .start(spec, Fetch(folder.to_path_buf(), now), |()| {}, {
            let found = found.clone();
            move |end| {
                if let JobEnd::Done(count) = end {
                    found.set(Some(count));
                }
            }
        });
    let deadline = Instant::now() + Duration::from_secs(10);
    while found.get().is_none() {
        assert!(Instant::now() < deadline, "timed out");
        ctx.jobs.wait(Some(Duration::from_millis(10)));
        ctx.jobs.pump(Duration::from_secs(1));
    }
    found.get().unwrap()
}

#[test]
fn the_archives_are_fetched_at_most_weekly_and_only_when_changed() {
    const DAY: i64 = 86_400;
    let home = TestHome::new("whd-installs-fetch");
    let ctx = crate::Context::new(crate::Environment::for_tests(home.path()));
    // The recorded site: refs.txt and one bulk archive, the others missing.
    let source = home.path().join("source");
    add_bulk(&source);
    let http = home.path().join("http");
    fs::create_dir_all(&http).unwrap();
    let record = |name: &str, etag: &str, body: &[u8]| {
        let mut answer = format!("HTTP/1.1 200 OK\nETag: \"{etag}\"\n\n").into_bytes();
        answer.extend_from_slice(body);
        fs::write(http.join(name), answer).unwrap();
    };
    let bulk = fs::read(source.join("WHDIGamesG-I.lzh")).unwrap();
    record("bulk", "v1", &bulk);
    record("refs", "r1", &fs::read(source.join("refs.txt")).unwrap());
    let answers = "https://www.whdload.de/db/refs.txt refs\n\
        http://archive.whdload.de/WHDIGamesG-I.lzh bulk\n";
    fs::write(http.join("answers.txt"), answers).unwrap();

    let folder = WhdInstalls::cache_folder(&ctx.environment.paths.cache);
    let now = 1_800_000_000;
    assert_eq!(fetch(&ctx, &folder, now), 4);
    assert_eq!(fs::read(folder.join("WHDIGamesG-I.lzh")).unwrap(), bulk);
    let state = fs::read_to_string(folder.join("fetched.txt")).unwrap();
    assert!(state.contains(&format!("WHDIGamesG-I.lzh\t{now}\t\"v1\"")));

    // Within a week nothing is asked for, also without the network.
    fs::write(http.join("answers.txt"), "").unwrap();
    assert_eq!(fetch(&ctx, &folder, now + 6 * DAY), 4);

    // After a week: unchanged on the site (304), so only the time of the check moves.
    fs::write(http.join("answers.txt"), answers).unwrap();
    let later = now + 8 * DAY;
    assert_eq!(fetch(&ctx, &folder, later), 4);
    let state = fs::read_to_string(folder.join("fetched.txt")).unwrap();
    assert!(state.contains(&format!("WHDIGamesG-I.lzh\t{later}\t\"v1\"")));

    // Changed on the site: fetched again, and indexed again.
    let changed = LhaBuilder::new()
        .add_file("Gods.lha", b"not an install")
        .build();
    record("bulk", "v2", &changed);
    let latest = later + 8 * DAY;
    assert_eq!(fetch(&ctx, &folder, latest), 1);
    assert_eq!(fs::read(folder.join("WHDIGamesG-I.lzh")).unwrap(), changed);
}
