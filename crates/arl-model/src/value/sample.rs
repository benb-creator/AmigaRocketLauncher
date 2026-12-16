//! Sample values for tests of this crate, and the JSON round trip of every value and record.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::{
    AmigaModel, CdFormat, CdImage, Disk, DiskImage, DocumentKind, FileRef, FloppySet, HardFile,
    Hashes, ImageKind, ImageRef, Kind, KnownId, Language, Media, MetadataRecord, ParsedName,
    ProviderId, RelPath, ScannedGame, SlaveInfo, SourceId, StickId, Timestamp, WhdloadPackage,
    WhdloadPacking, Year,
};

/// A file of `size` bytes on a stick, not inside a container.
pub(crate) fn file(path: &str, size: u64) -> FileRef {
    FileRef {
        source: SourceId::Stick(StickId([7; 16])),
        path: RelPath::new(path),
        inner: Vec::new(),
        size,
        mtime: Timestamp(1_700_000_000),
    }
}

/// An ADF disk at position `index`; the first one boots.
pub(crate) fn disk(file: FileRef, index: u8) -> Disk {
    Disk {
        file,
        image: DiskImage::Adf,
        index,
        label: Some(format!("Disk {}", index + 1)),
        volume_name: None,
        bootable: index == 0,
        hashes: Hashes::default(),
    }
}

/// `count` loose ADF files that announce their number.
pub(crate) fn floppies(count: u8) -> Media {
    let disks = (0..count)
        .map(|i| {
            disk(
                file(
                    &format!(
                        "Games/Black Crypt/Black Crypt (Disk {} of {count}).adf",
                        i + 1
                    ),
                    901_120,
                ),
                i,
            )
        })
        .collect();
    Media::Floppies(FloppySet {
        disks,
        save_disks: Vec::new(),
        total: Some(count),
    })
}

/// A WHDLoad archive with one slave.
pub(crate) fn whdload(path: &str) -> Media {
    Media::Whdload(WhdloadPackage {
        file: file(path, 524_288),
        packed: WhdloadPacking::Lha,
        slaves: vec![SlaveInfo {
            name: "Agony.slave".into(),
            needs_aga: false,
            needs_68020: false,
            title: Some("Agony".into()),
        }],
        hashes: Hashes {
            sha1: Some([0xab; 20]),
            crc32: Some(0x1234_5678),
            md5: None,
        },
    })
}

/// A CD image for CD32 or CDTV.
pub(crate) fn cd(path: &str, system: AmigaModel) -> Media {
    Media::Cd(CdImage {
        file: file(path, 650_000_000),
        image: CdFormat::Cue,
        system,
        audio_tracks: true,
    })
}

pub(crate) fn hard_file(path: &str) -> Media {
    Media::HardFile(HardFile {
        file: file(path, 104_857_600),
        partitioned: false,
    })
}

/// What a scan finds for `media` with the given title.
pub(crate) fn scanned(title: &str, media: Media) -> ScannedGame {
    let folder = media.files()[0].path.parent();
    ScannedGame {
        media,
        folder,
        name: ParsedName {
            title: title.into(),
            ..ParsedName::default()
        },
        kind: Kind::Game,
        texts: Vec::new(),
        images: Vec::new(),
        embedded_ids: Vec::new(),
        written: Vec::new(),
    }
}

/// A record with every field set.
pub(crate) fn record() -> MetadataRecord {
    use crate::{
        ControlDevice, ControlLine, Document, DocumentBody, Link, PartialDate, Players, Rating,
        Review, SettingKey, SettingValue, Text, Video,
    };
    let text = |text: &str| Text {
        language: Some(Language(*b"en")),
        text: text.into(),
        licence: Some("CC BY-SA 4.0".into()),
        address: Some("https://example.org/agony".into()),
    };
    MetadataRecord {
        title: Some("Agony".into()),
        date: Some(PartialDate {
            year: Year(1992),
            month: Some(5),
            day: None,
        }),
        publisher: Some("Psygnosis".into()),
        developer: Some("Art & Magic".into()),
        players: Some(Players::One),
        languages: vec![Language(*b"en"), Language(*b"de")],
        kind: Some(Kind::Game),
        descriptions: vec![text("A horizontal shooter.")],
        genre_labels: vec!["Shoot 'em up".into()],
        cover: Some(ImageRef::Remote("https://example.org/agony.png".into())),
        images: vec![(
            ImageKind::InGame,
            ImageRef::File(PathBuf::from("media/agony/1.png")),
        )],
        videos: vec![Video {
            title: "Longplay".into(),
            source: "YouTube".into(),
            address: "https://example.org/watch".into(),
            preview: None,
            seconds: Some(1800),
        }],
        documents: vec![Document {
            kind: DocumentKind::Manual,
            title: "Manual".into(),
            body: DocumentBody::Pages(vec![Arc::from(Path::new("media/agony/manual-1.png"))]),
        }],
        reviews: vec![Review {
            source: "Amiga Format".into(),
            issue: Some("36".into()),
            date: Some(PartialDate {
                year: Year(1992),
                month: None,
                day: None,
            }),
            score_text: Some("84%".into()),
            score: Some(84),
            excerpt: None,
            body: DocumentBody::Text("Lovely parallax.".into()),
        }],
        ratings: vec![Rating {
            provider: ProviderId("lemon".into()),
            score: 3.75,
            votes: Some(120),
        }],
        links: vec![Link {
            name: "Hall of Light".into(),
            address: "https://example.org/hol/1".into(),
        }],
        controls: vec![ControlLine {
            device: ControlDevice::Joystick,
            input: "Fire".into(),
            action: "Shoot".into(),
        }],
        control_devices: vec![ControlDevice::Joystick],
        instructions: Some(text("Collect the scrolls.")),
        settings: vec![(
            SettingKey::Chipset,
            SettingValue::Chipset(crate::Chipset::Ecs),
        )],
        ids: vec![KnownId("hol:1".into()), KnownId("wd:Q1".into())],
        ..MetadataRecord::new(ProviderId("openretro".into()), Timestamp(1_765_000_000))
    }
}

mod tests {
    use std::fmt::Debug;

    use serde::Serialize;
    use serde::de::DeserializeOwned;

    use super::*;
    use crate::*;

    fn round_trip<T: Serialize + DeserializeOwned + PartialEq + Debug>(value: &T) -> String {
        let json = serde_json::to_string(value).unwrap();
        let back: T = serde_json::from_str(&json).unwrap_or_else(|e| panic!("{e}: {json}"));
        assert_eq!(&back, value, "{json}");
        json
    }

    fn round_trip_all<T: Serialize + DeserializeOwned + PartialEq + Debug>(values: &[T]) {
        for value in values {
            round_trip(value);
        }
    }

    #[test]
    fn values_are_plain_data() {
        fn plain<T: Clone + Send + Sync + 'static>() {}
        plain::<Media>();
        plain::<Machine>();
        plain::<GameKey>();
        plain::<Cover>();
        plain::<Availability>();
        plain::<Sourced<String>>();
        plain::<MetadataRecord>();
        plain::<ScanUpdate>();
        plain::<CatalogEntry>();
        plain::<GameRow>();
        plain::<VariantRow>();
    }

    #[test]
    fn ids() {
        round_trip_all(&[GameId(0), GameId(u32::MAX)]);
        round_trip(&VariantId(42));
        round_trip(&EntryId(u64::MAX));
        round_trip(&CategoryId("genre:shooter/shmup/horizontal".into()));
        round_trip(&ProviderId("wikidata".into()));
        assert_eq!(round_trip(&KnownId("hol:1535".into())), "\"hol:1535\"");
        let stick = StickId([
            0x6f, 0x1c, 0x2a, 0x3b, 0x0d, 0x4e, 0x4f, 0x5a, 0x8b, 0x6c, 0x7d, 0x8e, 0x9f, 0xa0,
            0xb1, 0xc2,
        ]);
        assert_eq!(
            round_trip(&stick),
            "\"6f1c2a3b-0d4e-4f5a-8b6c-7d8e9fa0b1c2\""
        );
        round_trip_all(&[
            SourceId::Device,
            SourceId::Stick(stick),
            SourceId::Online(OnlineKey("aminet".into())),
        ]);
        assert!(serde_json::from_str::<StickId>("\"not-a-uuid\"").is_err());
        assert!(serde_json::from_str::<StickId>("[1,2,3]").is_err());
    }

    #[test]
    fn time() {
        round_trip(&Timestamp(-1));
        round_trip(&Year(1987));
        round_trip_all(&[
            PartialDate {
                year: Year(1990),
                month: None,
                day: None,
            },
            PartialDate {
                year: Year(1990),
                month: Some(12),
                day: Some(24),
            },
        ]);
    }

    #[test]
    fn title_keys() {
        let key = TitleKey::of("Turrican II - The Final Fight");
        let back: TitleKey = serde_json::from_str(&round_trip(&key)).unwrap();
        assert_eq!(
            (back.main, back.compact),
            (key.main.clone(), key.compact.clone())
        );
        round_trip_all(&[
            GameKey::Known(KnownId("wd:Q2269628".into())),
            GameKey::Title {
                key: key.clone(),
                year: Some(Year(1991)),
                kind: Kind::Game,
            },
            GameKey::Title {
                key,
                year: None,
                kind: Kind::DiskMagazine,
            },
        ]);
    }

    #[test]
    fn amiga_terms() {
        round_trip_all(&[
            Kind::Game,
            Kind::Application,
            Kind::Demo,
            Kind::DiskMagazine,
        ]);
        round_trip_all(&[
            Format::Whdload,
            Format::Floppy,
            Format::Cd,
            Format::HardFile,
        ]);
        round_trip_all(&[
            AmigaModel::A500,
            AmigaModel::A500Plus,
            AmigaModel::A600,
            AmigaModel::A1200,
            AmigaModel::A4000,
            AmigaModel::Cd32,
            AmigaModel::Cdtv,
        ]);
        round_trip_all(&[Chipset::Ocs, Chipset::Ecs, Chipset::Aga]);
        round_trip_all(&[
            Kickstart {
                version: KickstartVersion::V1_3,
                revision: (34, 5),
            },
            Kickstart {
                version: KickstartVersion::V3_1,
                revision: (40, 68),
            },
        ]);
        round_trip_all(&[
            KickstartVersion::V1_2,
            KickstartVersion::V2_04,
            KickstartVersion::V2_05,
            KickstartVersion::V3_0,
            KickstartVersion::V3_1_4,
            KickstartVersion::V3_2,
        ]);
        round_trip_all(&[VideoStandard::Pal, VideoStandard::Ntsc]);
        round_trip_all(&[Cpu::M68000, Cpu::M68020, Cpu::M68030, Cpu::M68040]);
        round_trip_all(&[CpuSpeed::Real, CpuSpeed::Fastest]);
        round_trip_all(&[
            ControlDevice::Joystick,
            ControlDevice::Mouse,
            ControlDevice::Keyboard,
            ControlDevice::Cd32Pad,
            ControlDevice::LightGun,
        ]);
        round_trip_all(&[
            Players::One,
            Players::TwoTogether,
            Players::TwoInTurns,
            Players::ThreeOrMore,
        ]);
        assert_eq!(round_trip(&Language(*b"de")), "\"de\"");
        assert_eq!(
            serde_json::from_str::<Language>("\"FR\"").unwrap(),
            Language(*b"fr")
        );
        assert!(serde_json::from_str::<Language>("\"deu\"").is_err());
        round_trip(&GenreId("shooter/run-and-gun".into()));
        round_trip_all(&[
            PadButton::South,
            PadButton::Guide,
            PadButton::DpadLeft,
            PadButton::Misc,
        ]);
    }

    #[test]
    fn paths_and_files() {
        assert_eq!(
            round_trip(&RelPath::new("Games/Agony/Agony.lha")),
            "\"Games/Agony/Agony.lha\""
        );
        assert_eq!(
            serde_json::from_str::<RelPath>("\"/Games/Agony/\"")
                .unwrap()
                .as_str(),
            "Games/Agony"
        );
        round_trip(&FileRef {
            inner: vec!["Games/".into(), "Agony.adf".into()],
            ..file("Collections/Psygnosis.iso", 1024)
        });
        round_trip_all(&[
            Hashes::default(),
            Hashes {
                sha1: Some([0x5a; 20]),
                crc32: Some(0xdead_beef),
                md5: Some([0xc3; 16]),
            },
        ]);
    }

    #[test]
    fn media() {
        let mut set = floppies(3);
        if let Media::Floppies(set) = &mut set {
            set.save_disks.push(Disk {
                label: Some("Save".into()),
                ..disk(file("Games/Black Crypt/Save.adf", 901_120), 0)
            });
            set.disks[1].image = DiskImage::Dms;
            set.disks[1].volume_name = Some("BC2".into());
        }
        round_trip_all(&[
            set,
            whdload("Games/Agony_v2.1_0960.lha"),
            cd("CD32/Fire Force.cue", AmigaModel::Cd32),
            cd("CDTV/Xenon 2.iso", AmigaModel::Cdtv),
            hard_file("Apps/Workbench.hdf"),
        ]);
        round_trip_all(&[
            DiskImage::ExtendedAdf,
            DiskImage::Adz,
            DiskImage::Ipf,
            DiskImage::Scp,
            DiskImage::Fdi,
        ]);
        round_trip_all(&[WhdloadPacking::Lzx, WhdloadPacking::Folder]);
        round_trip_all(&[CdFormat::Iso, CdFormat::Chd]);
    }

    #[test]
    fn machines_and_settings() {
        for profile in [
            MachineProfile::A500,
            MachineProfile::A500Plus,
            MachineProfile::A600,
            MachineProfile::A1200,
            MachineProfile::A1200Fast,
            MachineProfile::Cd32,
            MachineProfile::Cdtv,
        ] {
            round_trip(&profile);
            round_trip(&profile.machine());
        }
        round_trip_all(&[PortDevice::Keyboard, PortDevice::Nothing]);
        round_trip_all(&[
            SettingKey::Model,
            SettingKey::HardDriveUse,
            SettingKey::Port1,
        ]);
        round_trip_all(&[
            SettingValue::Model(AmigaModel::A600),
            SettingValue::Chipset(Chipset::Aga),
            SettingValue::Kickstart(KickstartVersion::V3_1),
            SettingValue::Cpu(Cpu::M68030),
            SettingValue::Speed(CpuSpeed::Fastest),
            SettingValue::Flag(true),
            SettingValue::Kilobytes(512),
            SettingValue::Megabytes(8),
            SettingValue::Video(VideoStandard::Ntsc),
            SettingValue::Port(PortDevice::Cd32Pad),
            SettingValue::HardDriveUse(HardDriveUse::Installable),
        ]);
        round_trip_all(&[
            SettingOrigin::User,
            SettingOrigin::GameDatabase(ProviderId("amigavision".into())),
            SettingOrigin::Guessed,
            SettingOrigin::Default,
        ]);
    }

    #[test]
    fn states() {
        round_trip_all(&[
            Availability::Local,
            Availability::Online { size: 1_234_567 },
            Availability::Downloading {
                progress: 0.37,
                phase: DownloadPhase::Unpacking,
            },
            Availability::Failed(DownloadFailure::TargetFull {
                needed: 10,
                free: 3,
            }),
            Availability::Failed(DownloadFailure::FileDamaged),
            Availability::SourceOffline,
        ]);
        round_trip_all(&[
            Cover::default(),
            Cover {
                image: Some(Arc::from(Path::new(
                    "/media/GAMES-1/Amiga/Agony (1992)/media/boxFront.png",
                ))),
                kind: CoverKind::BoxFront,
                version: 3,
                fetch: CoverFetch::Ready,
            },
        ]);
        round_trip_all(&[
            MetadataState::Never,
            MetadataState::Fetching,
            MetadataState::Failed,
        ]);
        round_trip_all(&[
            MatchState::Sure {
                known: KnownId("hol:1".into()),
                method: MatchMethod::WhdloadName,
                score: 0.97,
            },
            MatchState::Unsure,
            MatchState::Unknown,
        ]);
    }

    #[test]
    fn metadata() {
        round_trip(&record());
        round_trip(&MetadataRecord::new(
            ProviderId("user".into()),
            Timestamp(0),
        ));
        round_trip(&Sourced {
            value: "Psygnosis".to_string(),
            provider: ProviderId("wikidata".into()),
            fetched: Timestamp(5),
        });
        round_trip(&Sourced {
            value: Players::TwoInTurns,
            provider: ProviderId("lemon".into()),
            fetched: Timestamp(5),
        });
        round_trip(&Image {
            path: Arc::from(Path::new("media/agony/2.png")),
            width: 320,
            height: 256,
            kind: ImageKind::TitleScreen,
        });
        round_trip_all(&[
            DocumentBody::Text("Read me".into()),
            DocumentBody::Link("https://example.org/manual.pdf".into()),
        ]);
        round_trip(&Credit {
            provider: ProviderId("wikidata".into()),
            name: "Wikidata".into(),
            licence: Some("CC0".into()),
            address: None,
        });
    }

    #[test]
    fn worker_records() {
        let found = scanned("Agony", whdload("Games/Agony_v2.1_0960.lha"));
        let found = ScannedGame {
            name: ParsedName {
                title: "Agony".into(),
                year: Some(Year(1992)),
                publisher: Some("Psygnosis".into()),
                languages: vec![Language(*b"en")],
                chipset: Some(Chipset::Ecs),
                video: Some(VideoStandard::Pal),
                version: Some("2.1".into()),
                flags: vec!["cr".into()],
                demo: false,
            },
            texts: vec![(DocumentKind::Readme, file("Games/Agony.txt", 900))],
            images: vec![(CoverKind::Screenshot, file("Games/Agony.png", 9000))],
            embedded_ids: vec![KnownId("lemon:30".into())],
            ..found
        };
        let identity = RomIdentity {
            kickstart: Kickstart {
                version: KickstartVersion::V3_1,
                revision: (40, 68),
            },
            models: vec![AmigaModel::A1200],
            role: RomRole::Kickstart,
            crc32: 0x1483_a091,
            sha1: [0x11; 20],
        };
        let rom = RomFound {
            path: PathBuf::from("/media/GAMES-1/Kickstarts/kick40068.A1200"),
            identity,
            encoded: true,
        };
        round_trip_all(&[
            ScanUpdate::Found(vec![found.clone(), scanned("Black Crypt", floppies(2))]),
            ScanUpdate::Gone(vec![RelPath::new("Games/Old.lha")]),
            ScanUpdate::Roms(vec![rom]),
            ScanUpdate::Fingerprints(vec![Fingerprint {
                path: RelPath::new("Games/Agony.lha"),
                size: 3,
                mtime: Timestamp(4),
            }]),
        ]);
        round_trip_all(&[RomRole::Extended, RomRole::KickstartWithExtended]);

        let entry = CatalogEntry {
            source: OnlineKey("amigaland".into()),
            entry: "agony".into(),
            kind: Kind::Game,
            record: record(),
            files: vec![RemoteFile {
                address: "https://example.org/agony.zip".into(),
                name: "agony.zip".into(),
                size: Some(880_000),
                md5: Some([0x42; 16]),
                format: Some(Format::Floppy),
            }],
            machine: Some(MachineProfile::A500),
            licence: "Free download with the publisher's permission".into(),
            updated: Some(Timestamp(1_765_000_000)),
        };
        round_trip(&entry);

        let game = GameRow {
            id: GameId(1),
            key: GameKey::Known(KnownId("hol:1".into())),
            title: "Agony".into(),
            sort_title: "agony".into(),
            kind: Kind::Game,
            year: Some(Year(1992)),
            genre: Some(GenreId("shooter/shmup/horizontal".into())),
            genres: Arc::from([GenreId("shooter".into())]),
            publisher: Some("Psygnosis".into()),
            developer: None,
            players: Some(Players::One),
            models: Arc::from([AmigaModel::A500]),
            controls: Arc::from([ControlDevice::Joystick]),
            languages: Arc::from([Language(*b"en")]),
            formats: Arc::from([Format::Whdload, Format::Floppy]),
            rating: Some(4.5),
            has_manual: true,
            cover: Cover::default(),
            favourite: true,
            last_played: Some(Timestamp(1_765_100_000)),
            play_count: 7,
            added: Timestamp(1_765_000_000),
            metadata_state: MetadataState::Done,
            match_state: MatchState::Sure {
                known: KnownId("hol:1".into()),
                method: MatchMethod::Hash,
                score: 1.0,
            },
            chosen: Some(VariantId(2)),
        };
        round_trip(&game);

        let variant = VariantRow {
            id: VariantId(2),
            source: found.media.files()[0].source.clone(),
            folder: found.folder.clone(),
            media: found.media.clone(),
            name: found.name.clone(),
            languages: Arc::from([Language(*b"en")]),
            licence: None,
            hashes_known: true,
            embedded_ids: found.embedded_ids.clone(),
            settings: vec![
                (
                    SettingOrigin::GameDatabase(ProviderId("whdload_db".into())),
                    vec![(SettingKey::FastMemory, SettingValue::Megabytes(8))],
                ),
                (
                    SettingOrigin::User,
                    vec![(SettingKey::Jit, SettingValue::Flag(true))],
                ),
            ],
        };
        round_trip(&variant);
    }
}
