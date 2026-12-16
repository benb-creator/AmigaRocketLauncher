use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::{
    AmigaModel, Chipset, ControlDevice, Cover, CoverKind, DocumentKind, FileRef, Format, GameId,
    GameKey, GenreId, Kickstart, Kind, KnownId, Language, MachineProfile, MatchState, Media,
    MetadataRecord, MetadataState, OnlineKey, Players, RelPath, SettingKey, SettingOrigin,
    SettingValue, SourceId, Timestamp, TitleKey, VariantId, VideoStandard, Year,
};

/// What a file name says (TOSEC, No-Intro, WHDLoad archive names).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedName {
    pub title: String,
    pub year: Option<Year>,
    pub publisher: Option<String>,
    pub languages: Vec<Language>,
    pub chipset: Option<Chipset>,
    pub video: Option<VideoStandard>,
    pub version: Option<String>,
    /// Further flags as written: "cr", "a2", "h".
    pub flags: Vec<String>,
    pub demo: bool,
}

/// One playable thing a scan found.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScannedGame {
    pub media: Media,
    pub folder: RelPath,
    pub name: ParsedName,
    pub kind: Kind,
    pub texts: Vec<(DocumentKind, FileRef)>,
    pub images: Vec<(CoverKind, FileRef)>,
    /// Ids found in the files (Pegasus file, `igame.data`).
    pub embedded_ids: Vec<KnownId>,
    /// The files the scan wrote beside the game: pictures and texts copied out of its archive.
    #[serde(default)]
    pub written: Vec<RelPath>,
}

/// What a scan sends to the main thread, in batches.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScanUpdate {
    Found(Vec<ScannedGame>),
    Gone(Vec<RelPath>),
    Roms(Vec<RomFound>),
    Fingerprints(Vec<Fingerprint>),
}

/// What tells whether a file changed since the last scan.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Fingerprint {
    pub path: RelPath,
    pub size: u64,
    pub mtime: Timestamp,
}

/// An identified Kickstart ROM file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RomFound {
    pub path: PathBuf,
    pub identity: RomIdentity,
    /// The file has the `AMIROMTYPE1` header and needs `rom.key`.
    pub encoded: bool,
}

/// What a ROM is.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RomIdentity {
    pub kickstart: Kickstart,
    pub models: Vec<AmigaModel>,
    pub role: RomRole,
    pub crc32: u32,
    pub sha1: [u8; 20],
}

/// Which part of the system software a ROM holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RomRole {
    Kickstart,
    /// The extended ROM of CD32 or CDTV.
    Extended,
    KickstartWithExtended,
}

/// One entry of an online source's list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CatalogEntry {
    pub source: OnlineKey,
    /// Stable id at the source.
    pub entry: String,
    pub kind: Kind,
    pub record: MetadataRecord,
    pub files: Vec<RemoteFile>,
    pub machine: Option<MachineProfile>,
    pub licence: String,
    pub updated: Option<Timestamp>,
}

/// A file to download.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteFile {
    pub address: String,
    pub name: String,
    pub size: Option<u64>,
    pub md5: Option<[u8; 16]>,
    pub format: Option<Format>,
}

/// The stored properties of a `Game`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GameRow {
    pub id: GameId,
    pub key: GameKey,
    pub title: Arc<str>,
    pub sort_title: Arc<str>,
    pub kind: Kind,
    pub year: Option<Year>,
    pub genre: Option<GenreId>,
    pub genres: Arc<[GenreId]>,
    pub publisher: Option<Arc<str>>,
    pub developer: Option<Arc<str>>,
    pub players: Option<Players>,
    pub models: Arc<[AmigaModel]>,
    pub controls: Arc<[ControlDevice]>,
    pub languages: Arc<[Language]>,
    pub formats: Arc<[Format]>,
    pub rating: Option<f32>,
    pub has_manual: bool,
    pub cover: Cover,
    pub favourite: bool,
    pub last_played: Option<Timestamp>,
    pub play_count: u32,
    pub added: Timestamp,
    pub metadata_state: MetadataState,
    pub match_state: MatchState,
    /// The variant the user chose.
    pub chosen: Option<VariantId>,
}

impl GameRow {
    /// A new game named `title`, with nothing else known yet.
    pub fn new(id: GameId, key: GameKey, title: &str, kind: Kind, added: Timestamp) -> GameRow {
        // The title key has no articles and one form of numbers; padded numbers sort 2 before 10.
        let full = TitleKey::of(title).full;
        let (mut sort, mut rest) = (String::with_capacity(full.len() + 8), &*full);
        while let Some(start) = rest.find(|c: char| c.is_ascii_digit()) {
            let (text, digits) = rest.split_at(start);
            let end = digits
                .find(|c: char| !c.is_ascii_digit())
                .unwrap_or(digits.len());
            sort.push_str(text);
            sort.push_str(&format!("{:0>5}", &digits[..end]));
            rest = &digits[end..];
        }
        sort.push_str(rest);
        GameRow {
            id,
            key,
            title: title.into(),
            sort_title: sort.into(),
            kind,
            year: None,
            genre: None,
            genres: Arc::from([]),
            publisher: None,
            developer: None,
            players: None,
            models: Arc::from([]),
            controls: Arc::from([]),
            languages: Arc::from([]),
            formats: Arc::from([]),
            rating: None,
            has_manual: false,
            cover: Cover::default(),
            favourite: false,
            last_played: None,
            play_count: 0,
            added,
            metadata_state: MetadataState::Never,
            match_state: MatchState::Unknown,
            chosen: None,
        }
    }
}

/// The stored properties of a `Variant`; built from a `ScannedGame` or a `CatalogEntry`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VariantRow {
    pub id: VariantId,
    pub source: SourceId,
    pub folder: RelPath,
    pub media: Media,
    pub name: ParsedName,
    pub languages: Arc<[Language]>,
    /// The licence of an online variant.
    pub licence: Option<Arc<str>>,
    pub hashes_known: bool,
    /// Ids found in the files; a clue for matching.
    pub embedded_ids: Vec<KnownId>,
    /// The layers of the emulator settings below the user's, and the user's.
    pub settings: Vec<(SettingOrigin, Vec<(SettingKey, SettingValue)>)>,
}
