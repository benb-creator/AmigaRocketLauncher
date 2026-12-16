// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::sync::Arc;

use arl_model::{
    ControlDevice, ControlLine, Credit, Document, GenreId, ImageKind, ImageRef, Kind, KnownId,
    Language, Link, MetadataRecord, PartialDate, Players, ProviderId, Rating, Review, SettingKey,
    SettingValue, Sourced, Text, Video,
};

use crate::GenreMapper;

/// A field of the merged metadata that has its own order of providers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MetadataField {
    Title,
    Date,
    Publisher,
    Developer,
    Players,
    Description,
    Cover,
    Images,
    Genre,
    Controls,
    Settings,
}

/// Per field an ordered list of providers; the first that has a value wins.
pub struct MergePolicy {
    orders: Vec<(MetadataField, Vec<ProviderId>)>,
}

impl MergePolicy {
    pub fn new(orders: Vec<(MetadataField, Vec<ProviderId>)>) -> MergePolicy {
        MergePolicy { orders }
    }

    /// The orders of `architecture.md` 4.5, with the user's edits first.
    pub fn standard() -> MergePolicy {
        todo!()
    }

    pub fn order(&self, field: MetadataField) -> &[ProviderId] {
        todo!()
    }
}

/// Merges the records of several providers per field.
pub struct Merger {
    genres: Arc<GenreMapper>,
}

impl Merger {
    pub fn new(genres: Arc<GenreMapper>) -> Merger {
        Merger { genres }
    }

    pub fn merge(&self, records: &[MetadataRecord], policy: &MergePolicy) -> MergedMetadata {
        todo!()
    }
}

/// The merged metadata of one game; every single value with its provider, lists as unions.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MergedMetadata {
    pub title: Option<Sourced<String>>,
    pub date: Option<Sourced<PartialDate>>,
    pub publisher: Option<Sourced<String>>,
    pub developer: Option<Sourced<String>>,
    pub players: Option<Sourced<Players>>,
    pub kind: Option<Sourced<Kind>>,
    pub languages: Vec<Language>,
    pub description: Option<Sourced<Text>>,
    pub genre: Option<GenreId>,
    pub genres: Vec<GenreId>,
    /// The raw genre labels per provider.
    pub genre_labels: Vec<(ProviderId, Vec<String>)>,
    pub cover: Option<Sourced<ImageRef>>,
    pub images: Vec<(ImageKind, ImageRef)>,
    pub videos: Vec<Video>,
    pub documents: Vec<Document>,
    pub reviews: Vec<Review>,
    pub ratings: Vec<Rating>,
    pub links: Vec<Link>,
    pub controls: Vec<ControlLine>,
    pub control_devices: Vec<ControlDevice>,
    pub instructions: Option<Sourced<Text>>,
    /// Emulator setting hints per provider, for the game-database layers.
    pub settings: Vec<(ProviderId, Vec<(SettingKey, SettingValue)>)>,
    pub ids: Vec<KnownId>,
    pub credits: Vec<Credit>,
}
