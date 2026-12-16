//! The entries of the online sources already in the database (Amigaland, archive.org, Aminet).

use std::collections::{HashMap, HashSet};
use std::iter;
use std::sync::{Arc, PoisonError, RwLock};

use arl_model::{
    CatalogEntry, Credit, Kind, KnownId, MachineProfile, MetadataRecord, OnlineKey, ProviderId,
    SettingKey, SettingValue, Timestamp, TitleKey,
};
use arl_net::WorkContext;

use crate::merge::union;
use crate::{Clues, KnownGame, Provider, ProviderError};

/// Metadata from the catalog entries of the online sources: description, genre, year, cover,
/// screenshots, manual and video links, machine hint. An index that each list of a source updates.
pub struct OnlineCatalog {
    index: RwLock<Index>,
}

#[derive(Default)]
struct Index {
    entries: HashMap<KnownId, Entry>,
    /// Entries by the ids of their records.
    by_id: HashMap<KnownId, Vec<KnownId>>,
    /// Entries by the full key of their title.
    by_title: HashMap<Arc<str>, Vec<KnownId>>,
}

struct Entry {
    source: OnlineKey,
    kind: Kind,
    record: MetadataRecord,
    machine: Option<MachineProfile>,
    title: Arc<str>,
}

impl OnlineCatalog {
    pub const ID: &'static str = "catalog";

    pub fn new() -> OnlineCatalog {
        OnlineCatalog {
            index: RwLock::new(Index::default()),
        }
    }

    /// The id of an entry among known ids: "aminet:game/shoot/FatalM2.lha".
    pub fn known_id(entry: &CatalogEntry) -> KnownId {
        KnownId(format!("{}:{}", entry.source.0, entry.entry).into())
    }

    /// Adds or replaces entries of a source; with `complete` (a whole list) the source's other
    /// entries go.
    pub fn update(&self, source: &OnlineKey, entries: &[CatalogEntry], complete: bool) {
        let mut index = self.index.write().unwrap_or_else(PoisonError::into_inner);
        if complete {
            let listed: HashSet<KnownId> = entries.iter().map(OnlineCatalog::known_id).collect();
            let gone: Vec<KnownId> = index
                .entries
                .iter()
                .filter(|(id, entry)| entry.source == *source && !listed.contains(*id))
                .map(|(id, _)| id.clone())
                .collect();
            for id in &gone {
                index.remove(id);
            }
        }
        for entry in entries {
            let id = OnlineCatalog::known_id(entry);
            index.remove(&id);
            let title = TitleKey::of(entry.record.title.as_deref().unwrap_or_default()).full;
            if !title.is_empty() {
                index
                    .by_title
                    .entry(title.clone())
                    .or_default()
                    .push(id.clone());
            }
            for known in &entry.record.ids {
                index
                    .by_id
                    .entry(known.clone())
                    .or_default()
                    .push(id.clone());
            }
            index.entries.insert(
                id,
                Entry {
                    source: entry.source.clone(),
                    kind: entry.kind,
                    record: entry.record.clone(),
                    machine: entry.machine,
                    title,
                },
            );
        }
    }
}

impl Default for OnlineCatalog {
    fn default() -> Self {
        OnlineCatalog::new()
    }
}

impl Index {
    fn remove(&mut self, id: &KnownId) {
        let Some(entry) = self.entries.remove(id) else {
            return;
        };
        let drop = |ids: Option<&mut Vec<KnownId>>| -> bool {
            ids.is_some_and(|ids| {
                ids.retain(|other| other != id);
                ids.is_empty()
            })
        };
        if drop(self.by_title.get_mut(&entry.title)) {
            self.by_title.remove(&entry.title);
        }
        for known in &entry.record.ids {
            if drop(self.by_id.get_mut(known)) {
                self.by_id.remove(known);
            }
        }
    }
}

impl Provider for OnlineCatalog {
    fn id(&self) -> ProviderId {
        ProviderId(OnlineCatalog::ID.into())
    }

    fn credit(&self) -> Credit {
        Credit {
            provider: self.id(),
            name: "Online sources".to_string(),
            licence: None,
            address: None,
        }
    }

    /// One record of all entries of the game: those with one of its ids, then those with its title
    /// whose year is at most one off (by source and entry). Single values come from the first entry
    /// that has one, lists are unions; a machine hint gives model and chipset.
    fn record(
        &self,
        known: Option<&KnownGame>,
        clues: &Clues,
        _ctx: &dyn WorkContext,
    ) -> Result<Option<MetadataRecord>, ProviderError> {
        let index = self.index.read().unwrap_or_else(PoisonError::into_inner);
        let mut found: Vec<&KnownId> = Vec::new();
        let ids = known
            .into_iter()
            .flat_map(|known| iter::once(&known.id).chain(&known.ids))
            .chain(&clues.embedded_ids);
        for id in ids {
            found.extend(index.entries.get_key_value(id).map(|(id, _)| id));
            found.extend(index.by_id.get(id).into_iter().flatten());
        }
        let year = known.and_then(|known| known.year).or(clues.name.year);
        let mut titled: Vec<&KnownId> = known
            .map(|known| known.title.as_str())
            .into_iter()
            .chain([clues.name.title.as_str()])
            .flat_map(|title| {
                index
                    .by_title
                    .get(&TitleKey::of(title).full)
                    .into_iter()
                    .flatten()
            })
            .filter(|id| {
                let other = index.entries[*id].record.date.map(|date| date.year);
                match (year, other) {
                    (Some(year), Some(other)) => year.0.abs_diff(other.0) <= 1,
                    _ => true,
                }
            })
            .collect();
        titled.sort_by(|a, b| a.0.cmp(&b.0));
        found.extend(titled);
        let mut seen = HashSet::new();
        found.retain(|id| seen.insert(*id));
        if found.is_empty() {
            return Ok(None);
        }

        let mut record = MetadataRecord::new(self.id(), Timestamp(0));
        for id in found {
            let entry = &index.entries[id];
            let from = &entry.record;
            record.fetched = record.fetched.max(from.fetched);
            record.title = record.title.take().or_else(|| from.title.clone());
            record.date = record.date.or(from.date);
            record.publisher = record.publisher.take().or_else(|| from.publisher.clone());
            record.developer = record.developer.take().or_else(|| from.developer.clone());
            record.players = record.players.or(from.players);
            record.kind = record.kind.or(from.kind).or(Some(entry.kind));
            record.cover = record.cover.take().or_else(|| from.cover.clone());
            record.instructions = record
                .instructions
                .take()
                .or_else(|| from.instructions.clone());
            union(&mut record.languages, &from.languages, |language| language);
            union(&mut record.descriptions, &from.descriptions, |text| text);
            union(&mut record.genre_labels, &from.genre_labels, |label| label);
            union(&mut record.images, &from.images, |(_, image)| image);
            union(&mut record.videos, &from.videos, |video| &video.address);
            union(&mut record.documents, &from.documents, |document| document);
            union(&mut record.reviews, &from.reviews, |review| review);
            union(&mut record.ratings, &from.ratings, |rating| {
                &rating.provider
            });
            union(&mut record.links, &from.links, |link| &link.address);
            union(&mut record.controls, &from.controls, |line| line);
            union(
                &mut record.control_devices,
                &from.control_devices,
                |device| device,
            );
            union(&mut record.ids, &from.ids, |id| id);
            union(&mut record.settings, &from.settings, |(key, _)| key);
            if let Some(profile) = entry.machine {
                let machine = profile.machine();
                let hints = [
                    (SettingKey::Model, SettingValue::Model(machine.model)),
                    (SettingKey::Chipset, SettingValue::Chipset(machine.chipset)),
                ];
                union(&mut record.settings, &hints, |(key, _)| key);
            }
        }
        Ok(Some(record))
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use arl_model::{
        AmigaModel, Chipset, Format, ImageRef, Language, ParsedName, PartialDate, SettingKey, Text,
        Video, Year,
    };

    use super::*;
    use crate::index::tests::Context;

    fn entry(source: &str, id: &str, title: &str, year: Option<u16>) -> CatalogEntry {
        let mut record = MetadataRecord::new(ProviderId(source.into()), Timestamp(1_765_000_000));
        record.title = Some(title.into());
        record.date = year.map(|year| PartialDate {
            year: Year(year),
            month: None,
            day: None,
        });
        CatalogEntry {
            source: OnlineKey(source.into()),
            entry: id.into(),
            kind: Kind::Game,
            record,
            files: Vec::new(),
            machine: None,
            licence: "PD".into(),
            updated: None,
        }
    }

    fn text(language: &[u8; 2], text: &str) -> Text {
        Text {
            language: Some(Language(*language)),
            text: text.into(),
            licence: None,
            address: None,
        }
    }

    fn clues(title: &str, year: Option<u16>) -> Clues {
        Clues {
            name: ParsedName {
                title: title.into(),
                year: year.map(Year),
                ..ParsedName::default()
            },
            format: Format::Floppy,
            slaves: Vec::new(),
            hashes: Vec::new(),
            embedded_ids: Vec::new(),
        }
    }

    fn known(title: &str, ids: &[&str]) -> KnownGame {
        KnownGame {
            id: KnownId(ids[0].into()),
            ids: ids.iter().map(|id| KnownId((*id).into())).collect(),
            title: title.into(),
            year: None,
            publisher: None,
        }
    }

    fn record(
        catalog: &OnlineCatalog,
        known: Option<&KnownGame>,
        clues: &Clues,
    ) -> Option<MetadataRecord> {
        catalog
            .record(known, clues, &Context::new(Path::new("/nowhere")))
            .unwrap()
    }

    /// Amigaland and Aminet have the game; archive.org has a game of the same name from another
    /// year.
    fn sample() -> OnlineCatalog {
        let mut amigaland = entry("amigaland", "1525/T2.zip", "Turrican II", Some(1991));
        amigaland.record.descriptions = vec![text(b"de", "Ein Klassiker.")];
        amigaland.record.genre_labels = vec!["Shoot-‚em-up".into()];
        amigaland.record.cover = Some(ImageRef::Remote("https://amigaland.de/t2.jpg".into()));
        amigaland.record.videos = vec![Video {
            title: "Turrican II".into(),
            source: "YouTube".into(),
            address: "https://www.youtube.com/watch?v=1".into(),
            preview: None,
            seconds: None,
        }];
        amigaland.machine = Some(MachineProfile::A500);
        let mut aminet = entry("aminet", "game/shoot/T2.lha", "Turrican 2", None);
        aminet.record.descriptions = vec![text(b"en", "Run and gun classic.")];
        aminet.record.genre_labels = vec!["Shooter".into()];
        aminet.record.videos = amigaland.record.videos.clone();
        aminet.record.settings = vec![(SettingKey::Chipset, SettingValue::Chipset(Chipset::Ecs))];
        let other_year = entry("archive.org", "turrican-2-1995", "Turrican II", Some(1995));
        let other_game = entry("aminet", "game/jump/Giana.lha", "Giana Sisters", Some(1987));
        let catalog = OnlineCatalog::new();
        catalog.update(&OnlineKey("amigaland".into()), &[amigaland], true);
        catalog.update(&OnlineKey("aminet".into()), &[aminet, other_game], true);
        catalog.update(&OnlineKey("archive.org".into()), &[other_year], true);
        catalog
    }

    #[test]
    fn entries_of_the_title_and_year_give_one_record() {
        let catalog = sample();
        let record = record(&catalog, None, &clues("Turrican2", Some(1991))).unwrap();
        assert_eq!(record.provider, ProviderId("catalog".into()));
        assert_eq!(record.title.as_deref(), Some("Turrican II"));
        assert_eq!(record.date.map(|date| date.year), Some(Year(1991)));
        assert_eq!(record.kind, Some(Kind::Game));
        assert_eq!(record.descriptions.len(), 2);
        assert_eq!(record.genre_labels, ["Shoot-‚em-up", "Shooter"]);
        assert_eq!(record.videos.len(), 1);
        assert!(record.cover.is_some());
        // Amigaland's machine hint, then Aminet's own settings where they say something new.
        assert_eq!(
            record.settings,
            [
                (SettingKey::Model, SettingValue::Model(AmigaModel::A500)),
                (SettingKey::Chipset, SettingValue::Chipset(Chipset::Ocs)),
            ]
        );
    }

    #[test]
    fn a_game_without_year_takes_every_entry_of_its_title() {
        let catalog = sample();
        let turrican = record(&catalog, None, &clues("Turrican II", None)).unwrap();
        assert_eq!(turrican.date.map(|date| date.year), Some(Year(1991)));
        assert_eq!(turrican.descriptions.len(), 2);
        assert!(record(&catalog, None, &clues("Lemmings", None)).is_none());
    }

    #[test]
    fn entries_are_found_by_id() {
        let catalog = sample();
        let mut hol = entry("amigaland", "99/Other.zip", "Ein anderer Name", None);
        hol.record.ids = vec![KnownId("hol:1535".into())];
        catalog.update(&OnlineKey("amigaland".into()), &[hol], false);
        let known = known("Turrican II", &["hol:1535", "aminet:game/jump/Giana.lha"]);
        let record = record(&catalog, Some(&known), &clues("T2", None)).unwrap();
        // By id first (Amigaland's by its record's id, Giana by its own), then by the known title.
        assert_eq!(record.title.as_deref(), Some("Ein anderer Name"));
        assert_eq!(record.genre_labels, ["Shoot-‚em-up", "Shooter"]);
        assert_eq!(
            OnlineCatalog::known_id(&entry("aminet", "game/jump/Giana.lha", "", None)),
            KnownId("aminet:game/jump/Giana.lha".into())
        );
    }

    #[test]
    fn updates_replace_and_remove_entries_step_by_step() {
        let catalog = sample();
        let aminet = OnlineKey("aminet".into());
        // A list of changes keeps the other entries; a renamed entry leaves its old title.
        catalog.update(
            &aminet,
            &[entry(
                "aminet",
                "game/jump/Giana.lha",
                "Great Giana Sisters",
                None,
            )],
            false,
        );
        assert!(record(&catalog, None, &clues("Giana Sisters", None)).is_none());
        assert!(record(&catalog, None, &clues("Great Giana Sisters", None)).is_some());
        let turrican = record(&catalog, None, &clues("Turrican 2", Some(1991))).unwrap();
        assert_eq!(turrican.descriptions.len(), 2);
        // A whole list drops what it does not have, of that source only.
        catalog.update(&aminet, &[], true);
        assert!(record(&catalog, None, &clues("Great Giana Sisters", None)).is_none());
        let turrican = record(&catalog, None, &clues("Turrican 2", Some(1991))).unwrap();
        assert_eq!(turrican.descriptions, [text(b"de", "Ein Klassiker.")]);
        let index = catalog.index.read().unwrap();
        assert_eq!(index.entries.len(), 2);
        assert!(index.by_title.values().all(|ids| !ids.is_empty()));
    }
}
