use arl_testkit::{RomBuilder, SlaveBuilder};

use super::*;
use crate::context::TestHome;

/// ARL's fetch of WHDLoad's files and a stick with the THEA1200's own Kickstarts.
struct Fixture {
    home: TestHome,
    /// Kickstart 1.3 and 3.1 of the A1200, as the device writes them: plain, with `.RTB`.
    ks13: Vec<u8>,
    ks31: Vec<u8>,
}

impl Fixture {
    fn new(name: &str) -> Fixture {
        let home = TestHome::new(&format!("kit-{name}"));
        let fixture = Fixture {
            home,
            ks13: RomBuilder::new(34, 5).small().exec().build(),
            ks31: RomBuilder::new(40, 68).exec().build(),
        };
        let whdboot = fixture.path("whdboot");
        fs::create_dir_all(&whdboot).unwrap();
        fs::write(
            whdboot.join("WHDLoad"),
            b"\0\0\x03\xF3...$VER: WHDLoad 20.1 [build 7190] (13.10.2026)\0",
        )
        .unwrap();
        let thea = fixture.stick(WhdloadKit::THEA);
        fs::create_dir_all(&thea).unwrap();
        for (name, rom) in [
            ("kick34005.A500", &fixture.ks13),
            ("kick40068.A1200", &fixture.ks31),
        ] {
            fs::write(thea.join(name), rom).unwrap();
            fs::write(thea.join(format!("{name}.RTB")), b"RTB").unwrap();
        }
        // An image without its relocation file: WHDLoad cannot use it.
        fs::write(
            thea.join("kick40063.A600"),
            RomBuilder::new(40, 63).exec().build(),
        )
        .unwrap();
        fixture
    }

    fn path(&self, name: &str) -> PathBuf {
        self.home.path().join(name)
    }

    fn kit(&self) -> WhdloadKit {
        WhdloadKit::new(&self.path("whdboot"), &self.path("stick"))
    }

    fn stick(&self, path: &str) -> PathBuf {
        self.path("stick").join(path)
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
fn the_thea1200s_kickstarts_by_name_size_and_crc() {
    let f = Fixture::new("names");
    let kit = f.kit();
    assert!(kit.has_kickstarts());
    assert_eq!(kit.version(), Some((20, 1)));
    let ks13 = kit.kickstart(&slave("34005.A500", &f.ks13)).unwrap();
    assert_eq!(
        ks13,
        Some(KickstartFile {
            name: "kick34005.A500".to_string(),
            size: 262_144,
        })
    );
    let none = Slave::parse(&SlaveBuilder::new().build()).unwrap();
    assert_eq!(kit.kickstart(&none), Ok(None));
    // A table takes the first image the stick has.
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
    assert_eq!(ks31.name, "kick40068.A1200");
}

#[test]
fn why_a_kickstart_is_missing() {
    let f = Fixture::new("missing");
    let kit = f.kit();
    // Another image of that name and size.
    let other = slave(
        "34005.A500",
        &RomBuilder::new(34, 5).small().seed(9).exec().build(),
    );
    assert!(matches!(
        kit.kickstart(&other),
        Err(KickstartMissing::NotFound(image)) if image.name == "34005.A500"
    ));
    // The image is there, its relocation file is not.
    let a600 = slave("40063.A600", &RomBuilder::new(40, 63).exec().build());
    assert!(matches!(
        kit.kickstart(&a600),
        Err(KickstartMissing::NotFound(_))
    ));
    // No THEA1200/Kickstarts: the user's ROMs never stand in.
    fs::remove_dir_all(f.stick("THEA1200")).unwrap();
    let kit = f.kit();
    assert!(!kit.has_kickstarts());
    assert_eq!(
        kit.kickstart(&slave("34005.A500", &f.ks13)),
        Err(KickstartMissing::NoKickstarts)
    );
}

/// What earlier preparations put into `ARL/devs/Kickstarts/` goes; anything else there stays.
#[test]
fn the_users_kickstarts_leave_the_stick() {
    let f = Fixture::new("leave");
    let old = f.stick(WhdloadKit::KICKSTARTS);
    fs::create_dir_all(&old).unwrap();
    for name in ["kick34005.A500", "kick34005.A500.RTB", "rom.key", "README"] {
        fs::write(old.join(name), name).unwrap();
    }
    let kit = f.kit();
    kit.write().unwrap();
    assert_eq!(
        fs::read(f.stick(WhdloadKit::WHDLOAD)).unwrap(),
        fs::read(f.path("whdboot/WHDLoad")).unwrap()
    );
    let left: Vec<_> = (fs::read_dir(&old).unwrap().flatten())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(left, ["README"]);
    fs::remove_file(old.join("README")).unwrap();
    kit.write().unwrap();
    assert!(!f.stick("ARL/devs").exists());
    // The device's own stay as they are.
    assert!(f.stick("THEA1200/Kickstarts/kick34005.A500").is_file());
}

#[test]
fn without_whdload_none_is_written() {
    let f = Fixture::new("no-whdload");
    fs::remove_file(f.path("whdboot/WHDLoad")).unwrap();
    let kit = f.kit();
    assert_eq!(kit.version(), None);
    assert_eq!(kit.write(), Err(KitError::WhdloadMissing));
    assert!(!f.stick("ARL").exists());
}
