use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::{
    ControlDevice, Kind, KnownId, Language, PartialDate, Players, ProviderId, SettingKey,
    SettingValue, Timestamp,
};

/// A metadata value with its origin.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sourced<T> {
    pub value: T,
    pub provider: ProviderId,
    pub fetched: Timestamp,
}

/// What one provider says about one game.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MetadataRecord {
    pub provider: ProviderId,
    pub fetched: Timestamp,
    pub title: Option<String>,
    pub date: Option<PartialDate>,
    pub publisher: Option<String>,
    pub developer: Option<String>,
    pub players: Option<Players>,
    pub languages: Vec<Language>,
    pub kind: Option<Kind>,
    pub descriptions: Vec<Text>,
    /// Genre labels as the provider writes them; mapped by the genre mapper. A label
    /// `about:<text>` is a text that may name the genre, such as a short description.
    pub genre_labels: Vec<String>,
    pub cover: Option<ImageRef>,
    pub images: Vec<(ImageKind, ImageRef)>,
    pub videos: Vec<Video>,
    pub documents: Vec<Document>,
    pub reviews: Vec<Review>,
    pub ratings: Vec<Rating>,
    pub links: Vec<Link>,
    pub controls: Vec<ControlLine>,
    pub control_devices: Vec<ControlDevice>,
    pub instructions: Option<Text>,
    /// Emulator setting hints.
    pub settings: Vec<(SettingKey, SettingValue)>,
    /// Ids of the game at other sites.
    pub ids: Vec<KnownId>,
}

impl MetadataRecord {
    /// A record without any value.
    pub fn new(provider: ProviderId, fetched: Timestamp) -> MetadataRecord {
        MetadataRecord {
            provider,
            fetched,
            title: None,
            date: None,
            publisher: None,
            developer: None,
            players: None,
            languages: Vec::new(),
            kind: None,
            descriptions: Vec::new(),
            genre_labels: Vec::new(),
            cover: None,
            images: Vec::new(),
            videos: Vec::new(),
            documents: Vec::new(),
            reviews: Vec::new(),
            ratings: Vec::new(),
            links: Vec::new(),
            controls: Vec::new(),
            control_devices: Vec::new(),
            instructions: None,
            settings: Vec::new(),
            ids: Vec::new(),
        }
    }
}

/// A text with its language and, where required, licence and address.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Text {
    pub language: Option<Language>,
    pub text: String,
    pub licence: Option<String>,
    pub address: Option<String>,
}

/// An image a record points to: a local file or a web address.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ImageRef {
    File(PathBuf),
    Remote(String),
}

/// What an image shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ImageKind {
    InGame,
    TitleScreen,
    BoxBack,
    Disk,
    Map,
    Other,
}

/// A local image of a game.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Image {
    pub path: Arc<Path>,
    pub width: u32,
    pub height: u32,
    pub kind: ImageKind,
}

/// A video about a game, shown as a link.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Video {
    pub title: String,
    /// The site, e.g. "YouTube".
    pub source: String,
    pub address: String,
    pub preview: Option<ImageRef>,
    pub seconds: Option<u32>,
}

/// A manual, instructions or a readme.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Document {
    pub kind: DocumentKind,
    pub title: String,
    pub body: DocumentBody,
}

/// What a document is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DocumentKind {
    Manual,
    Instructions,
    Readme,
}

/// The content of a document: text, page scans or a link.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DocumentBody {
    Text(Arc<str>),
    Pages(Vec<Arc<Path>>),
    Link(String),
}

/// A magazine review.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Review {
    /// The magazine.
    pub source: String,
    pub issue: Option<String>,
    pub date: Option<PartialDate>,
    /// The score as printed: "92%".
    pub score_text: Option<String>,
    /// 0–100.
    pub score: Option<u8>,
    pub excerpt: Option<String>,
    pub body: DocumentBody,
}

/// A user rating at one provider.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rating {
    pub provider: ProviderId,
    /// 0–5.
    pub score: f32,
    pub votes: Option<u32>,
}

/// A web link about a game.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Link {
    pub name: String,
    pub address: String,
}

/// One control: device, input and what it does ("Fire", "jump").
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlLine {
    pub device: ControlDevice,
    pub input: String,
    pub action: String,
}

/// Credit for a provider whose data is shown.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Credit {
    pub provider: ProviderId,
    pub name: String,
    pub licence: Option<String>,
    pub address: Option<String>,
}
