use arl_testkit::{RomBuilder, RomKey, SlaveBuilder};

use super::*;
use crate::context::TestHome;

/// ARL's fetch of WHDLoad's files, the user's ROM folder and an empty stick.
struct Fixture {
    home: TestHome,
    /// Kickstart 1.3, encoded with `key`; 3.1 of the A1200, plain; another 3.1 nobody asks for.
    ks13: Vec<u8>,
    ks31: Vec<u8>,
    key: RomKey,
}

impl Fixture {
    fn new(name: &str) -> Fixture {
        let home = TestHome::new(&format!("kit-{name}"));
        let fixture = Fixture {
            home,
            ks13: RomBuilder::new(34, 5).small().exec().build(),
            ks31: RomBuilder::new(40, 68).exec().build(),
            key: RomKey::generated(5),
        };
        let whdboot = fixture.path("whdboot");
        fs::create_dir_all(whdboot.join("save-data/Kickstarts")).unwrap();
        fs::write(
            whdboot.join("WHDLoad"),
            b"\0\0\x03\xF3...$VER: WHDLoad 20.1 [build 7190] (13.10.2026)\0",
        )
        .unwrap();
        for name in ["kick34005.A500.RTB", "kick40068.A1200.RTB"] {
            fs::write(whdboot.join("save-data/Kickstarts").join(name), name).unwrap();
        }
        let roms = fixture.path("roms");
        fs::create_dir_all(&roms).unwrap();
        fs::write(
            roms.join("amiga-os-130.rom"),
            fixture.key.encode(&fixture.ks13),
        )
        .unwrap();
        fs::write(roms.join("rom.key"), fixture.key.bytes()).unwrap();
        fs::write(roms.join("kick31.rom"), &fixture.ks31).unwrap();
        fs::write(
            roms.join("other.rom"),
            RomBuilder::new(40, 63).exec().build(),
        )
        .unwrap();
        fs::create_dir_all(fixture.path("stick")).unwrap();
        fixture
    }

    fn path(&self, name: &str) -> PathBuf {
        self.home.path().join(name)
    }

    fn kit(&self) -> WhdloadKit {
        let roms = ["amiga-os-130.rom", "kick31.rom", "other.rom"]
            .map(|name| self.path("roms").join(name));
        WhdloadKit::new(&self.path("whdboot"), &roms, &self.path("stick"))
    }

    fn stick(&self, path: &str) -> PathBuf {
        self.path("stick").join(path)
    }

    /// The files of ARL's Kickstart folder on the stick.
    fn kickstarts(&self) -> Vec<String> {
        let mut names: Vec<String> = (fs::read_dir(self.stick(WhdloadKit::KICKSTARTS)).into_iter())
            .flatten()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

fn crc16(rom: &[u8]) -> u16 {
    RomImage::new(rom, None).unwrap().crc16
}

fn slave(name: &str, rom: &[u8]) -> Slave {
    let file = SlaveBuilder::new()
        .kickstart(name, rom.len() as u32, crc16(rom))
        .build();
    Slave::parse(&file).unwrap()
}

#[test]
fn kickstarts_by_size_and_crc_under_whdloads_names() {
    let f = Fixture::new("names");
    let kit = f.kit();
    assert_eq!(kit.version(), Some((20, 1)));
    let ks13 = kit
        .kickstart(&slave("34005.A500", &f.ks13))
        .unwrap()
        .unwrap();
    // The file as the user has it, encoded: the front end checks its size.
    assert_eq!(ks13.name, "kick34005.A500");
    assert_eq!(ks13.size, 11 + 262_144);
    let none = Slave::parse(&SlaveBuilder::new().build()).unwrap();
    assert_eq!(kit.kickstart(&none), Ok(None));

    kit.write(std::slice::from_ref(&ks13)).unwrap();
    assert_eq!(
        fs::read(f.stick(WhdloadKit::WHDLOAD)).unwrap(),
        fs::read(f.path("whdboot/WHDLoad")).unwrap()
    );
    assert_eq!(
        f.kickstarts(),
        ["kick34005.A500", "kick34005.A500.RTB", "rom.key"]
    );
    let placed = fs::read(f.stick(WhdloadKit::KICKSTARTS).join("kick34005.A500")).unwrap();
    assert_eq!(placed, f.key.encode(&f.ks13));
    assert_eq!(
        fs::read(f.stick(WhdloadKit::KICKSTARTS).join("rom.key")).unwrap(),
        f.key.bytes()
    );
}

/// A slave with a table takes the first image the user has; a plain image needs no key, and
/// what the stick no longer needs goes.
#[test]
fn kickstart_table_and_files_that_go() {
    let f = Fixture::new("table");
    let kit = f.kit();
    let ks13 = kit
        .kickstart(&slave("34005.A500", &f.ks13))
        .unwrap()
        .unwrap();
    kit.write(&[ks13]).unwrap();
    let file = SlaveBuilder::new()
        .kickstarts(
            524_288,
            &[("40068.A4000", 0x1234), ("40068.A1200", crc16(&f.ks31))],
        )
        .build();
    let ks31 = kit
        .kickstart(&Slave::parse(&file).unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(
        (ks31.name.as_str(), ks31.size),
        ("kick40068.A1200", 524_288)
    );
    kit.write(&[ks31]).unwrap();
    assert_eq!(f.kickstarts(), ["kick40068.A1200", "kick40068.A1200.RTB"]);

    // No Kickstart at all: ARL/devs goes, so ARL/start assigns nothing; WHDLoad stays.
    kit.write(&[]).unwrap();
    assert!(!f.stick("ARL/devs").exists());
    assert!(f.stick(WhdloadKit::WHDLOAD).is_file());
}

#[test]
fn why_a_kickstart_cannot_be_on_the_stick() {
    let f = Fixture::new("missing");
    let kit = f.kit();
    // An image of the right size that is none of the user's.
    let unknown = slave(
        "34005.A500",
        &RomBuilder::new(34, 5).small().seed(9).exec().build(),
    );
    assert!(matches!(
        kit.kickstart(&unknown),
        Err(KickstartMissing::NotFound(image)) if image.name == "34005.A500"
    ));
    // The user has 3.1 of the A600, but ARL fetched no relocation file for it.
    let a600 = slave("40063.A600", &RomBuilder::new(40, 63).exec().build());
    assert!(matches!(
        kit.kickstart(&a600),
        Err(KickstartMissing::NoRelocation(_))
    ));
    // A table reports its first image.
    let file = SlaveBuilder::new()
        .kickstarts(524_288, &[("40068.A4000", 0x1234), ("40068.A1200", 0x4321)])
        .build();
    assert!(matches!(
        kit.kickstart(&Slave::parse(&file).unwrap()),
        Err(KickstartMissing::NotFound(image)) if image.name == "40068.A4000"
    ));
}

/// `THEA1200/Kickstarts/` comes first in `DEVS:`: an image there is used as it is, another of
/// the same name hides the user's, and a `rom.key` there must be the user's.
#[test]
fn thea1200_kickstarts_come_first() {
    let f = Fixture::new("thea");
    let thea = f.stick("THEA1200/Kickstarts");
    fs::create_dir_all(&thea).unwrap();
    fs::write(thea.join("kick40068.A1200"), &f.ks31).unwrap();
    fs::write(thea.join("kick40068.A1200.RTB"), b"RTB").unwrap();
    fs::write(
        thea.join("kick34005.A500"),
        RomBuilder::new(34, 5).small().seed(2).exec().build(),
    )
    .unwrap();
    let kit = f.kit();
    let ks31 = kit
        .kickstart(&slave("40068.A1200", &f.ks31))
        .unwrap()
        .unwrap();
    assert_eq!(ks31.size, 524_288);
    assert!(matches!(
        kit.kickstart(&slave("34005.A500", &f.ks13)),
        Err(KickstartMissing::Shadowed(_))
    ));
    kit.write(&[ks31]).unwrap();
    assert!(!f.stick("ARL/devs").exists());

    // Another rom.key there: the user's encoded images cannot be decoded through DEVS:.
    fs::remove_file(thea.join("kick34005.A500")).unwrap();
    fs::write(thea.join("rom.key"), RomKey::generated(6).bytes()).unwrap();
    assert!(matches!(
        f.kit().kickstart(&slave("34005.A500", &f.ks13)),
        Err(KickstartMissing::NotFound(_))
    ));
}

#[test]
fn without_whdload_nothing_is_written() {
    let f = Fixture::new("no-whdload");
    fs::remove_file(f.path("whdboot/WHDLoad")).unwrap();
    let kit = f.kit();
    assert_eq!(kit.version(), None);
    assert_eq!(kit.write(&[]), Err(KitError::WhdloadMissing));
    assert!(!f.stick("ARL").exists());
}
