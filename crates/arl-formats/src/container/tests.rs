use std::io::{Cursor, Read, Seek, SeekFrom};

use arl_testkit::{
    AdfBuilder, IsoBuilder, Lh5Sample, LhaBuilder, SevenZipBuilder, StickTree, ZipBuilder,
};
use hadris_iso::read::PathSeparator;
use hadris_iso::write::options::{CreationFeatures, IsoFormatOptions};
use hadris_iso::write::{InputEntry, InputTree, IsoImageWriter};

use super::*;
use crate::bytes::FileSource;

/// 1 May 1994, 12:00 UTC, the time the builders write.
const BUILT: Timestamp = Timestamp(767_793_600);

fn open_with(
    file_type: FileType,
    bytes: Vec<u8>,
    limits: &Limits,
) -> Result<Box<dyn Container>, ContainerError> {
    Containers::open(file_type, Box::new(Cursor::new(bytes)), limits)
}

fn open(file_type: FileType, bytes: Vec<u8>) -> Box<dyn Container> {
    open_with(file_type, bytes, &Limits::default()).unwrap()
}

fn names(container: &mut dyn Container) -> Vec<String> {
    container
        .entries()
        .unwrap()
        .into_iter()
        .map(|e| e.name)
        .collect()
}

fn entry(container: &mut dyn Container, name: &str) -> ContainerEntry {
    let entries = container.entries().unwrap();
    entries
        .into_iter()
        .find(|e| e.name == name)
        .unwrap_or_else(|| panic!("no member {name}"))
}

fn content(container: &mut dyn Container, name: &str) -> Vec<u8> {
    let entry = entry(container, name);
    let mut member = container.open(&entry).unwrap();
    assert_eq!(member.len(), entry.size, "{name}");
    let mut data = Vec::new();
    member.read_to_end(&mut data).unwrap();
    data
}

fn adf(volume: &str) -> Vec<u8> {
    AdfBuilder::new().bootable().volume(volume).build()
}

/// An ISO image with Rock Ridge and Joliet names, made with `hadris-iso`: `IsoBuilder` writes no
/// Rock Ridge.
fn rock_ridge_iso(entries: Vec<InputEntry>) -> Vec<u8> {
    let options = IsoFormatOptions {
        volume_name: "SYNTHETIC".into(),
        system_id: None,
        volume_set_id: None,
        publisher_id: None,
        preparer_id: None,
        application_id: None,
        sector_size: 2048,
        path_separator: PathSeparator::ForwardSlash,
        features: CreationFeatures::extensions(),
        strict_charset: false,
    };
    let tree = InputTree {
        path_separator: PathSeparator::ForwardSlash,
        entries,
    };
    IsoImageWriter::create(Cursor::new(Vec::new()), tree, options)
        .unwrap()
        .into_inner()
}

// Names, limits and helpers

#[test]
fn safe_names_lose_empty_parts_and_unsafe_names_are_refused() {
    assert_eq!(
        safe_name("Game//data/./level.dat").unwrap(),
        "Game/data/level.dat"
    );
    assert_eq!(safe_name("Game\\Game.slave").unwrap(), "Game/Game.slave");
    assert_eq!(safe_name("Game/").unwrap(), "Game");
    assert_eq!(safe_name("./").unwrap(), "");
    for name in [
        "../evil",
        "Game/../../evil",
        "..\\evil",
        "/etc/passwd",
        "C:/evil",
        "DH0:evil",
        "a\0b",
    ] {
        assert!(
            matches!(safe_name(name), Err(ContainerError::UnsafeName(_))),
            "{name:?}"
        );
    }
}

#[test]
fn timestamps_count_from_1970() {
    assert_eq!(timestamp(1994, 5, 1, 12, 0, 0), Some(BUILT));
    assert_eq!(timestamp(1970, 1, 1, 0, 0, 0), Some(Timestamp(0)));
    assert_eq!(timestamp(1969, 12, 31, 23, 59, 59), Some(Timestamp(-1)));
    assert_eq!(timestamp(2000, 3, 1, 0, 0, 0), Some(Timestamp(951_868_800)));
    assert_eq!(timestamp(1985, 0, 1, 0, 0, 0), None);
    assert_eq!(timestamp(1985, 1, 32, 0, 0, 0), None);
}

#[test]
fn inner_limits_are_one_level_less_deep() {
    let limits = Limits::default();
    assert_eq!(limits.inner().depth, 2);
    assert_eq!(limits.inner().inner().inner().inner().depth, 0);
    assert_eq!(limits.inner().entries, limits.entries);
}

#[test]
fn only_archives_and_isos_open_and_never_at_depth_0() {
    let zip = ZipBuilder::new().add_file("a.adf", b"1").build();
    let other = open_with(FileType::Adf, zip.clone(), &Limits::default());
    assert!(matches!(other, Err(ContainerError::NotSupported)));
    let limits = Limits {
        depth: 0,
        ..Limits::default()
    };
    assert!(matches!(
        open_with(FileType::Zip, zip, &limits),
        Err(ContainerError::TooDeep)
    ));
}

// ZIP

#[test]
fn zip_lists_and_reads_members() {
    let disk = adf("Kappa");
    let bytes = ZipBuilder::new()
        .add_folder("Kappa")
        .add_file("Kappa/Kappa (1990)(Synthetic).adf", &disk)
        .add_file("Kappa/ReadMe.txt", b"Kappa\n")
        .build();
    let mut zip = open(FileType::Zip, bytes);
    assert_eq!(
        names(&mut *zip),
        [
            "Kappa",
            "Kappa/Kappa (1990)(Synthetic).adf",
            "Kappa/ReadMe.txt"
        ]
    );
    assert!(entry(&mut *zip, "Kappa").is_folder);
    let image = entry(&mut *zip, "Kappa/Kappa (1990)(Synthetic).adf");
    assert!(!image.is_folder);
    assert_eq!(image.size, disk.len() as u64);
    assert_eq!(image.crc32, Some(crc32fast::hash(&disk)));
    assert_eq!(image.mtime, Some(BUILT));
    assert_eq!(zip.read(&image, 1024).unwrap(), disk[..1024]);
    assert_eq!(
        content(&mut *zip, "Kappa/Kappa (1990)(Synthetic).adf"),
        disk
    );
    assert_eq!(content(&mut *zip, "Kappa/ReadMe.txt"), b"Kappa\n");
}

#[test]
fn stored_zip_member_is_read_in_place() {
    let disk = adf("Stored");
    let mut zip = open(
        FileType::Zip,
        ZipBuilder::new()
            .stored()
            .add_file("Stored.adf", &disk)
            .build(),
    );
    let entry = entry(&mut *zip, "Stored.adf");
    let mut member = zip.open(&entry).unwrap();
    member.seek(SeekFrom::Start(1024)).unwrap();
    let mut block = [0u8; 512];
    member.read_exact(&mut block).unwrap();
    assert_eq!(block, disk[1024..1536]);
    assert_eq!(content(&mut *zip, "Stored.adf"), disk);
    // A stored member is not unpacked, so the size limit does not apply.
    let limits = Limits {
        entry_size: 100,
        ..Limits::default()
    };
    let mut zip = open_with(
        FileType::Zip,
        ZipBuilder::new()
            .stored()
            .add_file("Stored.adf", &disk)
            .build(),
        &limits,
    )
    .unwrap();
    assert!(zip.open(&entry).is_ok());
}

#[test]
fn rp9_package_opens_as_zip() {
    let bytes = ZipBuilder::new()
        .add_file("rp9-manifest.xml", b"<rp9/>")
        .build();
    let mut rp9 = open(FileType::Rp9, bytes);
    assert_eq!(names(&mut *rp9), ["rp9-manifest.xml"]);
}

#[test]
fn zip_names_in_cp437_and_latin1_are_decoded() {
    let bytes = ZipBuilder::new()
        .add_file_raw(b"M\x81ller (Disk 1).adf", b"1")
        .add_file_raw(b"Stra\xDFe.adf", b"2")
        .add_file("Größe.adf", b"3")
        .build();
    let mut zip = open(FileType::Zip, bytes);
    assert_eq!(
        names(&mut *zip),
        ["Müller (Disk 1).adf", "Straße.adf", "Größe.adf"]
    );
    assert_eq!(content(&mut *zip, "Müller (Disk 1).adf"), b"1");
    assert_eq!(content(&mut *zip, "Straße.adf"), b"2");
}

#[test]
fn zip_with_unsafe_names_is_refused() {
    for name in [
        "../evil.adf",
        "Game/../../evil.adf",
        "/evil.adf",
        "C:/evil.adf",
    ] {
        let bytes = ZipBuilder::new()
            .add_file("good.adf", b"1")
            .add_file(name, b"2")
            .build();
        let result = open_with(FileType::Zip, bytes, &Limits::default());
        assert!(
            matches!(result, Err(ContainerError::UnsafeName(_))),
            "{name}"
        );
    }
}

#[test]
fn zip_with_too_many_members_is_refused() {
    let bytes = ZipBuilder::new()
        .add_file("a", b"1")
        .add_file("b", b"2")
        .add_file("c", b"3")
        .build();
    let limits = Limits {
        entries: 3,
        ..Limits::default()
    };
    assert!(open_with(FileType::Zip, bytes.clone(), &limits).is_ok());
    let limits = Limits {
        entries: 2,
        ..Limits::default()
    };
    assert!(matches!(
        open_with(FileType::Zip, bytes, &limits),
        Err(ContainerError::TooMany)
    ));
}

#[test]
fn large_member_is_not_unpacked_but_its_head_is_read() {
    let disk = adf("Large");
    let limits = Limits {
        entry_size: 100_000,
        ..Limits::default()
    };
    let mut zip = open_with(
        FileType::Zip,
        ZipBuilder::new().add_file("Large.adf", &disk).build(),
        &limits,
    )
    .unwrap();
    let entry = entry(&mut *zip, "Large.adf");
    assert!(matches!(zip.open(&entry), Err(ContainerError::TooLarge)));
    assert_eq!(zip.read(&entry, 4).unwrap(), b"DOS\0");
}

#[test]
fn damaged_zip_is_reported() {
    let garbage = open_with(
        FileType::Zip,
        b"PK\x03\x04 but not a zip".to_vec(),
        &Limits::default(),
    );
    assert!(matches!(garbage, Err(ContainerError::Damaged(_))));
    let disk = adf("Broken");
    let mut bytes = ZipBuilder::new().add_file("Broken.adf", &disk).build();
    // The deflated data starts after the 30-byte local header and the name.
    bytes[30 + "Broken.adf".len() + 40] ^= 0x55;
    let mut zip = open(FileType::Zip, bytes);
    let entry = entry(&mut *zip, "Broken.adf");
    assert!(zip.open(&entry).is_err());
}

#[test]
fn folders_and_unknown_members_cannot_be_opened() {
    let mut zip = open(
        FileType::Zip,
        ZipBuilder::new()
            .add_folder("Game")
            .add_file("Game/a", b"1")
            .build(),
    );
    let folder = entry(&mut *zip, "Game");
    let error = zip.open(&folder).err().unwrap();
    assert!(matches!(error, ContainerError::Io(e) if e.kind() == io::ErrorKind::IsADirectory));
    let unknown = ContainerEntry {
        name: "Game/b".into(),
        ..folder
    };
    let error = zip.read(&unknown, 10).err().unwrap();
    assert!(matches!(error, ContainerError::Io(e) if e.kind() == io::ErrorKind::NotFound));
}

// 7z

#[test]
fn seven_zip_lists_and_reads_members() {
    let disk = adf("Spiel");
    let bytes = SevenZipBuilder::new()
        .add_folder("Spiel")
        .add_file("Spiel/Spiel.adf", &disk)
        .add_file("Spiel/Lösung.txt", b"links, rechts")
        .build();
    let mut archive = open(FileType::SevenZip, bytes);
    assert_eq!(
        names(&mut *archive),
        ["Spiel", "Spiel/Spiel.adf", "Spiel/Lösung.txt"]
    );
    assert!(entry(&mut *archive, "Spiel").is_folder);
    let image = entry(&mut *archive, "Spiel/Spiel.adf");
    assert_eq!(image.size, disk.len() as u64);
    assert_eq!(image.crc32, Some(crc32fast::hash(&disk)));
    assert_eq!(archive.read(&image, 512).unwrap(), disk[..512]);
    assert_eq!(content(&mut *archive, "Spiel/Spiel.adf"), disk);
    assert_eq!(content(&mut *archive, "Spiel/Lösung.txt"), b"links, rechts");
}

#[test]
fn solid_and_stored_seven_zip_read_any_member() {
    let files = [
        ("a.adf", adf("A")),
        ("b.adf", adf("B")),
        ("c.txt", b"C".to_vec()),
    ];
    for builder in [
        SevenZipBuilder::new().solid(),
        SevenZipBuilder::new().stored(),
    ] {
        let builder = files
            .iter()
            .fold(builder, |b, (name, data)| b.add_file(name, data));
        let mut archive = open(FileType::SevenZip, builder.build());
        for (name, data) in files.iter().rev() {
            assert_eq!(content(&mut *archive, name), *data);
            let entry = entry(&mut *archive, name);
            assert_eq!(archive.read(&entry, 3).unwrap(), data[..data.len().min(3)]);
        }
    }
}

#[test]
fn seven_zip_limits_apply() {
    let bytes = SevenZipBuilder::new()
        .add_file("a.adf", &adf("A"))
        .add_file("b", b"1")
        .build();
    let limits = Limits {
        entries: 1,
        ..Limits::default()
    };
    assert!(matches!(
        open_with(FileType::SevenZip, bytes.clone(), &limits),
        Err(ContainerError::TooMany)
    ));
    let limits = Limits {
        entry_size: 1000,
        ..Limits::default()
    };
    let mut archive = open_with(FileType::SevenZip, bytes, &limits).unwrap();
    let entry = entry(&mut *archive, "a.adf");
    assert!(matches!(
        archive.open(&entry),
        Err(ContainerError::TooLarge)
    ));
    assert_eq!(archive.read(&entry, 3).unwrap(), b"DOS");
    let damaged = open_with(
        FileType::SevenZip,
        b"7z\xBC\xAF\x27\x1C garbage".to_vec(),
        &Limits::default(),
    );
    assert!(damaged.is_err());
}

// LHA

#[test]
fn lha_lists_and_reads_members_at_each_level() {
    let slave = b"slave bytes".to_vec();
    let data = vec![0x90u8; 3000];
    for level in 0..=2 {
        let bytes = LhaBuilder::new()
            .level(level)
            .add_folder("Spiel")
            .add_file("Spiel/Spiel.slave", &slave)
            .add_file("Spiel/data/Über", &data)
            .add_file("Spiel.info", b"\xE3\x10\x00\x01")
            .build();
        let mut lha = open(FileType::Lha, bytes);
        assert_eq!(
            names(&mut *lha),
            [
                "Spiel",
                "Spiel/Spiel.slave",
                "Spiel/data/Über",
                "Spiel.info"
            ],
            "level {level}"
        );
        assert!(entry(&mut *lha, "Spiel").is_folder);
        let file = entry(&mut *lha, "Spiel/data/Über");
        assert_eq!(file.size, 3000);
        assert_eq!(file.mtime, Some(BUILT), "level {level}");
        assert_eq!(lha.read(&file, 10).unwrap(), data[..10]);
        assert_eq!(content(&mut *lha, "Spiel/data/Über"), data);
        assert_eq!(content(&mut *lha, "Spiel/Spiel.slave"), slave);
    }
}

#[test]
fn lh5_samples_unpack_to_their_files() {
    for sample in Lh5Sample::ALL {
        let mut lha = open(FileType::Lha, sample.bytes().to_vec());
        let files = sample.files();
        let listed = lha
            .entries()
            .unwrap()
            .iter()
            .filter(|e| !e.is_folder)
            .count();
        assert_eq!(listed, files.len(), "{sample:?}");
        for (path, data) in &files {
            assert_eq!(content(&mut *lha, path), *data, "{sample:?} {path}");
            let entry = entry(&mut *lha, path);
            assert_eq!(lha.read(&entry, 16).unwrap(), data[..data.len().min(16)]);
        }
    }
}

#[test]
fn lha_member_with_wrong_crc_is_damaged() {
    let mut bytes = LhaBuilder::new().add_file("a.adf", &[7u8; 2000]).build();
    // The member's data ends before the end mark.
    let at = bytes.len() - 2;
    bytes[at] ^= 0xFF;
    let mut lha = open(FileType::Lha, bytes);
    let entry = entry(&mut *lha, "a.adf");
    assert!(matches!(lha.open(&entry), Err(ContainerError::Damaged(_))));
}

#[test]
fn lha_with_unsafe_names_is_refused() {
    for level in 0..=2 {
        let bytes = LhaBuilder::new()
            .level(level)
            .add_file("Game/../../evil", b"1")
            .build();
        let result = open_with(FileType::Lha, bytes, &Limits::default());
        assert!(
            matches!(result, Err(ContainerError::UnsafeName(_))),
            "level {level}"
        );
    }
    let bytes = LhaBuilder::new()
        .add_file("a", b"1")
        .add_file("b", b"2")
        .build();
    let limits = Limits {
        entries: 1,
        ..Limits::default()
    };
    assert!(matches!(
        open_with(FileType::Lha, bytes, &limits),
        Err(ContainerError::TooMany)
    ));
}

#[test]
fn written_lha_reads_back() {
    let at = |seconds| LhaAttributes {
        protect: 0,
        mtime: Timestamp(seconds),
    };
    let disk = adf("Spiel");
    let mut bytes = Vec::new();
    let mut writer = LhaWriter::new(&mut bytes);
    writer.add_folder("Spiel", at(1_000_000_000)).unwrap();
    writer
        .add_file("Spiel/Spiel.slave", b"slave bytes", at(1_000_000_001))
        .unwrap();
    writer
        .add_file("Spiel/Disk.1", &disk, at(1_000_000_002))
        .unwrap();
    writer.add_file("Spiel/data/Über", b"", at(0)).unwrap();
    writer.add_file("Spiel.info", b"\xE3\x10", at(5)).unwrap();
    writer.finish().unwrap();
    let members = [
        ("Spiel", None),
        ("Spiel/Spiel.slave", Some(11)),
        ("Spiel/Disk.1", Some(disk.len() as u64)),
        ("Spiel/data/Über", Some(0)),
        ("Spiel.info", Some(2)),
    ];
    assert_eq!(LhaWriter::size(members), bytes.len() as u64);
    assert_eq!(
        (&bytes[2..7], bytes[20], bytes[23]),
        (&b"-lhd-"[..], 2, b'A')
    );
    let mut lha = open(FileType::Lha, bytes);
    assert_eq!(
        names(&mut *lha),
        [
            "Spiel",
            "Spiel/Spiel.slave",
            "Spiel/Disk.1",
            "Spiel/data/Über",
            "Spiel.info"
        ]
    );
    assert!(entry(&mut *lha, "Spiel").is_folder);
    assert_eq!(content(&mut *lha, "Spiel/Disk.1"), disk);
    assert_eq!(content(&mut *lha, "Spiel/Spiel.slave"), b"slave bytes");
    assert_eq!(content(&mut *lha, "Spiel/data/Über"), b"");
    let slave = entry(&mut *lha, "Spiel/Spiel.slave");
    assert_eq!(slave.mtime, Some(Timestamp(1_000_000_001)));
}

#[test]
fn written_lha_keeps_the_protection_bits_and_never_starts_a_header_with_0() {
    let attributes = LhaAttributes {
        protect: 0b0100_0010,
        mtime: BUILT,
    };
    // Names around 256 bytes of header hit the padding rule.
    for len in 200..260 {
        let name = "n".repeat(len);
        let mut bytes = Vec::new();
        let mut writer = LhaWriter::new(&mut bytes);
        writer.add_file(&name, b"x", attributes).unwrap();
        writer.finish().unwrap();
        assert_eq!(
            LhaWriter::size([(name.as_str(), Some(1))]),
            bytes.len() as u64
        );
        assert_ne!(bytes[0], 0);
        assert_eq!(bytes[19], 0b0100_0010);
        let mut lha = open(FileType::Lha, bytes);
        assert_eq!(content(&mut *lha, &name), b"x");
    }
}

// ISO

#[test]
fn iso_with_joliet_keeps_names_and_reads_ranges() {
    let disk = adf("Turrican");
    let bytes = IsoBuilder::new()
        .add_file("Spiele/Turrican II (1991)(Rainbow Arts).adf", &disk)
        .add_file("ReadMe.txt", b"Read me\n")
        .build();
    let mut iso = open(FileType::Iso, bytes);
    let mut listed = names(&mut *iso);
    listed.sort();
    assert_eq!(
        listed,
        [
            "ReadMe.txt",
            "Spiele",
            "Spiele/Turrican II (1991)(Rainbow Arts).adf"
        ]
    );
    assert!(entry(&mut *iso, "Spiele").is_folder);
    let image = entry(&mut *iso, "Spiele/Turrican II (1991)(Rainbow Arts).adf");
    assert_eq!(image.size, disk.len() as u64);
    assert_eq!(iso.read(&image, 100).unwrap(), disk[..100]);
    assert_eq!(
        content(&mut *iso, "Spiele/Turrican II (1991)(Rainbow Arts).adf"),
        disk
    );
    assert_eq!(content(&mut *iso, "ReadMe.txt"), b"Read me\n");
}

#[test]
fn iso_without_joliet_has_primary_names_without_version() {
    let bytes = IsoBuilder::new()
        .cd32()
        .add_file("Game.exe", b"code")
        .build();
    let mut iso = open(FileType::Iso, bytes);
    let mut listed = names(&mut *iso);
    listed.sort();
    assert_eq!(listed, ["CD32.TM", "GAME.EXE", "S", "S/STARTUP_SEQUENCE"]);
    assert_eq!(content(&mut *iso, "S/STARTUP_SEQUENCE"), b"Game\n");
}

#[test]
fn rock_ridge_names_come_first() {
    let long = format!(
        "{} (1992)(Synthetic)(Disk 1 of 3).adf",
        "A very long title".repeat(4)
    );
    let bytes = rock_ridge_iso(vec![
        InputEntry::directory(
            "Spiele",
            vec![InputEntry::file(long.as_str(), b"disk".to_vec())],
        ),
        InputEntry::file("Mxller.txt", b"text".to_vec()),
    ]);
    // A name that is not UTF-8 is ISO-8859-1: make "Mxller" "Müller" in the Rock Ridge record.
    let mut latin1 = bytes.clone();
    let at = latin1.windows(6).position(|w| w == b"Mxller").unwrap();
    latin1[at + 1] = 0xFC;

    let mut iso = open(FileType::Iso, bytes);
    let mut listed = names(&mut *iso);
    listed.sort();
    assert_eq!(
        listed,
        [
            "Mxller.txt".to_string(),
            "Spiele".into(),
            format!("Spiele/{long}")
        ]
    );
    assert_eq!(content(&mut *iso, &format!("Spiele/{long}")), b"disk");
    let mut iso = open(FileType::Iso, latin1);
    assert!(names(&mut *iso).contains(&"Müller.txt".to_string()));
    assert_eq!(content(&mut *iso, "Müller.txt"), b"text");
}

#[test]
fn damaged_iso_is_reported() {
    let result = open_with(FileType::Iso, vec![0u8; 40 * 2048], &Limits::default());
    assert!(matches!(result, Err(ContainerError::Damaged(_))));
    let bytes = IsoBuilder::new()
        .add_file("a", b"1")
        .add_file("b", b"2")
        .build();
    let limits = Limits {
        entries: 1,
        ..Limits::default()
    };
    assert!(matches!(
        open_with(FileType::Iso, bytes, &limits),
        Err(ContainerError::TooMany)
    ));
}

// Nesting

#[test]
fn adf_in_zip_in_iso_is_read_from_the_iso_file() {
    let disk = adf("Kappa");
    let zip = ZipBuilder::new()
        .add_file("Kappa (Disk 1).adf", &disk)
        .build();
    let stick = StickTree::new();
    let path = stick.add_file(
        "Games.iso",
        &IsoBuilder::new().add_file("Games/Kappa.zip", &zip).build(),
    );
    let source = Box::new(FileSource::open(&path).unwrap());
    let mut iso = Containers::open(FileType::Iso, source, &Limits::default()).unwrap();
    let member = entry(&mut *iso, "Games/Kappa.zip");
    assert_eq!(iso.open(&member).unwrap().len(), zip.len() as u64);
    let mut inner = iso.open_container(&member, FileType::Zip).unwrap();
    assert_eq!(inner.limits().depth, 2);
    assert_eq!(names(&mut *inner), ["Kappa (Disk 1).adf"]);
    assert_eq!(content(&mut *inner, "Kappa (Disk 1).adf"), disk);
    // The ISO stays readable beside its member.
    assert_eq!(content(&mut *iso, "Games/Kappa.zip"), zip);
}

#[test]
fn nesting_stops_at_the_depth_limit() {
    let disk = adf("Deep");
    let lha = LhaBuilder::new().add_file("Deep.adf", &disk).build();
    let zip = ZipBuilder::new().add_file("Deep.lha", &lha).build();
    let seven_zip = SevenZipBuilder::new().add_file("Deep.zip", &zip).build();
    let iso = IsoBuilder::new().add_file("Deep.7z", &seven_zip).build();
    let levels = [
        ("Deep.7z", FileType::SevenZip),
        ("Deep.zip", FileType::Zip),
        ("Deep.lha", FileType::Lha),
    ];

    let mut container = open(FileType::Iso, iso.clone());
    for (name, file_type) in &levels[..2] {
        let member = entry(&mut *container, name);
        container = container.open_container(&member, *file_type).unwrap();
    }
    let member = entry(&mut *container, "Deep.lha");
    let fourth = container.open_container(&member, FileType::Lha);
    assert!(matches!(fourth, Err(ContainerError::TooDeep)));

    let limits = Limits {
        depth: 4,
        ..Limits::default()
    };
    let mut container = open_with(FileType::Iso, iso, &limits).unwrap();
    for (name, file_type) in levels {
        let member = entry(&mut *container, name);
        container = container.open_container(&member, file_type).unwrap();
    }
    assert_eq!(content(&mut *container, "Deep.adf"), disk);
}

// Folder

#[test]
fn folder_lists_files_and_subfolders() {
    let stick = StickTree::new();
    stick.add_file("Lambda/Lambda.slave", b"slave");
    stick.add_file("Lambda/data/level.dat", &[1, 2, 3]);
    stick.add_file("Lambda/Lambda.info", b"icon");
    stick.set_modified("Lambda/Lambda.slave", BUILT.0 as u64);
    let mut folder = FolderContainer::new(&stick.path("Lambda"), &Limits::default());
    assert_eq!(
        names(&mut folder),
        ["Lambda.info", "Lambda.slave", "data", "data/level.dat"]
    );
    assert!(entry(&mut folder, "data").is_folder);
    let slave = entry(&mut folder, "Lambda.slave");
    assert_eq!(slave.mtime, Some(BUILT));
    assert_eq!(folder.read(&slave, 3).unwrap(), b"sla");
    assert_eq!(content(&mut folder, "data/level.dat"), [1, 2, 3]);
    let outside = ContainerEntry {
        name: "../Lambda/Lambda.slave".into(),
        ..slave
    };
    assert!(matches!(
        folder.open(&outside),
        Err(ContainerError::UnsafeName(_))
    ));
    let limits = Limits {
        entries: 3,
        ..Limits::default()
    };
    let mut folder = FolderContainer::new(&stick.path("Lambda"), &limits);
    assert!(matches!(folder.entries(), Err(ContainerError::TooMany)));
}

#[cfg(unix)]
#[test]
fn folder_leaves_out_symbolic_links() {
    let stick = StickTree::new();
    stick.add_file("Game/Game.adf", b"disk");
    std::os::unix::fs::symlink(stick.root(), stick.path("Game/loop")).unwrap();
    let mut folder = FolderContainer::new(&stick.path("Game"), &Limits::default());
    assert_eq!(names(&mut folder), ["Game.adf"]);
}

#[test]
fn container_in_a_folder_is_the_outermost() {
    let inner = ZipBuilder::new().add_file("Game.adf", b"disk").build();
    let stick = StickTree::new();
    stick.add_file(
        "Game/Game.zip",
        &ZipBuilder::new().add_file("Inner.zip", &inner).build(),
    );
    let limits = Limits {
        depth: 1,
        ..Limits::default()
    };
    let mut folder = FolderContainer::new(&stick.path("Game"), &limits);
    let member = entry(&mut folder, "Game.zip");
    let mut zip = folder.open_container(&member, FileType::Zip).unwrap();
    assert_eq!(zip.limits().depth, 1);
    let member = entry(&mut *zip, "Inner.zip");
    assert!(matches!(
        zip.open_container(&member, FileType::Zip),
        Err(ContainerError::TooDeep)
    ));
}
