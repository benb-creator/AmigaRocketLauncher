//! Sample rows for the tests of the database, with every field set.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use arl_model::{
    AmigaModel, ControlDevice, Cover, CoverFetch, CoverKind, FileRef, Format, GameId, GameKey,
    GameRow, GenreId, Hashes, Kickstart, KickstartRom, KickstartVersion, Kind, KnownId, Language,
    MatchMethod, MatchState, Media, MetadataState, ParsedName, Players, ProviderId, RelPath,
    RomIdentity, RomRole, SettingKey, SettingOrigin, SettingValue, SlaveInfo, SourceId, StickId,
    Timestamp, TitleKey, VariantId, VariantRow, WhdloadPackage, WhdloadPacking, Year,
};

use super::SourceRow;

pub fn stick(number: u8) -> SourceId {
    SourceId::Stick(StickId([number; 16]))
}

pub fn source(id: SourceId) -> SourceRow {
    SourceRow {
        id,
        name: "GAMES".into(),
        serial: Some("1A2B-3C4D".into()),
        last_seen: Timestamp(1_700_000_000),
        ticked: true,
        download_target: false,
        last_scan: Some(Timestamp(1_700_000_060)),
    }
}

pub fn game(id: u32, title: &str) -> GameRow {
    GameRow {
        id: GameId(id),
        key: GameKey::Title {
            key: TitleKey::of(title),
            year: Some(Year(1992)),
            kind: Kind::Game,
        },
        title: title.into(),
        sort_title: title.to_lowercase().into(),
        kind: Kind::Game,
        year: Some(Year(1992)),
        genre: Some(GenreId("shooter/shmup/horizontal".into())),
        genres: Arc::new([GenreId("action".into())]),
        publisher: Some("Psygnosis".into()),
        developer: Some("Art & Magic".into()),
        players: Some(Players::One),
        models: Arc::new([AmigaModel::A500, AmigaModel::A1200]),
        controls: Arc::new([ControlDevice::Joystick]),
        languages: Arc::new([Language(*b"en"), Language(*b"de")]),
        formats: Arc::new([Format::Whdload]),
        rating: Some(4.25),
        has_manual: true,
        cover: Cover {
            image: Some(Path::new("/media/GAMES/Games/media/cover.png").into()),
            kind: CoverKind::BoxFront,
            version: 2,
            fetch: CoverFetch::Ready,
        },
        favourite: false,
        last_played: Some(Timestamp(1_700_050_000)),
        play_count: 1,
        added: Timestamp(1_700_000_000),
        metadata_state: MetadataState::Done,
        match_state: MatchState::Sure {
            known: KnownId("hol:15".into()),
            method: MatchMethod::WhdloadName,
            score: 0.875,
        },
        chosen: Some(VariantId(id)),
    }
}

/// A WHDLoad archive at `path`.
pub fn variant(id: u32, source: SourceId, path: &str) -> VariantRow {
    let file = FileRef {
        source: source.clone(),
        path: RelPath::new(path),
        inner: Vec::new(),
        size: 524_288,
        mtime: Timestamp(1_700_000_000),
    };
    VariantRow {
        id: VariantId(id),
        source,
        folder: file.path.parent(),
        media: Media::Whdload(WhdloadPackage {
            file,
            packed: WhdloadPacking::Lha,
            slaves: vec![SlaveInfo {
                name: "Game.slave".into(),
                needs_aga: false,
                needs_68020: false,
                title: Some("Game".into()),
            }],
            hashes: Hashes {
                sha1: Some([0xab; 20]),
                crc32: Some(0x1234_5678),
                md5: None,
            },
        }),
        name: ParsedName {
            title: "Game".into(),
            year: Some(Year(1992)),
            languages: vec![Language(*b"en")],
            flags: vec!["cr".into()],
            ..ParsedName::default()
        },
        languages: Arc::new([Language(*b"en")]),
        licence: None,
        hashes_known: true,
        embedded_ids: vec![KnownId("hol:15".into())],
        settings: vec![
            (
                SettingOrigin::GameDatabase(ProviderId("whdload".into())),
                vec![(SettingKey::Model, SettingValue::Model(AmigaModel::A1200))],
            ),
            (
                SettingOrigin::User,
                vec![(SettingKey::Jit, SettingValue::Flag(true))],
            ),
        ],
    }
}

pub fn rom(source: SourceId, path: &str) -> KickstartRom {
    KickstartRom {
        identity: RomIdentity {
            kickstart: Kickstart {
                version: KickstartVersion::V1_3,
                revision: (34, 5),
            },
            models: vec![AmigaModel::A500],
            role: RomRole::Kickstart,
            crc32: 0xc4f0f55f,
            sha1: [1; 20],
        },
        source,
        path: Path::new(path).into(),
        encoded: false,
        from_thea1200: false,
    }
}

/// A new folder for one test, removed afterwards.
pub struct Folder(PathBuf);

impl Folder {
    pub fn new(name: &str) -> Folder {
        let path = std::env::temp_dir().join(format!("arl-store-db-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Folder(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
