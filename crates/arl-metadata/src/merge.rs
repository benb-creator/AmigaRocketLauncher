use std::sync::Arc;

use arl_model::{
    ControlDevice, ControlLine, Document, GenreId, ImageKind, ImageRef, Kind, KnownId, Language,
    Link, MetadataRecord, PartialDate, Players, ProviderId, Rating, Review, SettingKey,
    SettingValue, Sourced, Text, Video,
};

use crate::provider::catalog::OnlineCatalog;
use crate::provider::local::LocalFiles;
use crate::{
    AmigaVision, GenreMapper, GenreTree, LibretroThumbnails, Mapping, Naming, WhdloadDb, WhdloadDe,
    Wikidata, Wikipedia,
};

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
    /// Descriptions in this language come first.
    language: Option<Language>,
}

impl MergePolicy {
    /// The provider of the user's own edits.
    pub const USER: &'static str = "user";

    pub fn new(
        orders: Vec<(MetadataField, Vec<ProviderId>)>,
        language: Option<Language>,
    ) -> MergePolicy {
        MergePolicy { orders, language }
    }

    /// The orders of `architecture.md` 4.5, with the user's edits first; descriptions in the UI
    /// language first. The file name of 4.5 is `LocalFiles`, which is also last for the genre (a
    /// genre in a Pegasus file of another tool).
    pub fn standard(language: Language) -> MergePolicy {
        let (user, local, catalog) = (Self::USER, LocalFiles::ID, OnlineCatalog::ID);
        let (amigavision, whdload_db) = (AmigaVision::ID, WhdloadDb::ID);
        let (wikidata, wikipedia) = (Wikidata::ID, Wikipedia::ID);
        let (whdload_de, libretro) = (WhdloadDe::ID, LibretroThumbnails::ID);
        let ids = |list: &[&str]| list.iter().map(|&id| ProviderId(id.into())).collect();
        let names = [
            user,
            amigavision,
            wikidata,
            catalog,
            whdload_db,
            whdload_de,
            local,
        ];
        let images = [user, local, catalog, libretro];
        use MetadataField::*;
        MergePolicy::new(
            vec![
                (Title, ids(&names)),
                (Date, ids(&names)),
                (Publisher, ids(&names)),
                (Developer, ids(&names)),
                (Players, ids(&names)),
                (Description, ids(&[user, catalog, local, wikipedia])),
                (Cover, ids(&images)),
                (Images, ids(&images)),
                (Genre, ids(&[user, amigavision, catalog, wikidata, local])),
                (
                    Controls,
                    ids(&[user, whdload_db, amigavision, whdload_de, local]),
                ),
                // `architecture.md` 4.11: the user, game databases, a catalog's machine hint,
                // guesses.
                (
                    Settings,
                    ids(&[user, amigavision, whdload_db, whdload_de, catalog, local]),
                ),
            ],
            Some(language),
        )
    }

    pub fn order(&self, field: MetadataField) -> &[ProviderId] {
        self.orders
            .iter()
            .find(|(of, _)| *of == field)
            .map_or(&[], |(_, order)| order)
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

    /// Single values come from the first provider of the field's order that has one; providers
    /// outside the order give none. Lists are unions: images in the order of `Images`, control
    /// devices in that of `Controls`, the others in that of `Title`, then the providers outside the
    /// order. Kind and languages follow `Title`, instructions and the controls (as one list)
    /// `Controls`. Games of another kind than `Game` get no genre.
    pub fn merge(&self, records: &[MetadataRecord], policy: &MergePolicy) -> MergedMetadata {
        use MetadataField::*;
        let text = |value: &Option<String>| {
            value
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(String::from)
        };
        let description = |language: Option<Language>| {
            Self::first(records, policy.order(Description), |record| {
                record
                    .descriptions
                    .iter()
                    .find(|text| {
                        language.is_none_or(|language| text.language == Some(language))
                            && !text.text.trim().is_empty()
                    })
                    .cloned()
            })
        };
        let mut merged = MergedMetadata {
            title: Self::first(records, policy.order(Title), |record| text(&record.title)),
            date: Self::first(records, policy.order(Date), |record| record.date),
            publisher: Self::first(records, policy.order(Publisher), |record| {
                text(&record.publisher)
            }),
            developer: Self::first(records, policy.order(Developer), |record| {
                text(&record.developer)
            }),
            players: Self::first(records, policy.order(Players), |record| record.players),
            kind: Self::first(records, policy.order(Title), |record| record.kind),
            description: policy
                .language
                .and_then(|language| description(Some(language)))
                .or_else(|| description(None)),
            cover: Self::first(records, policy.order(Cover), |record| record.cover.clone()),
            instructions: Self::first(records, policy.order(Controls), |record| {
                (record.instructions.as_ref())
                    .filter(|text| !text.text.trim().is_empty())
                    .cloned()
            }),
            ..MergedMetadata::default()
        };
        let controls = Self::first(records, policy.order(Controls), |record| {
            (!record.controls.is_empty()).then(|| record.controls.clone())
        });
        let mut providers: Vec<&ProviderId> = [
            merged.title.as_ref().map(|value| &value.provider),
            merged.date.as_ref().map(|value| &value.provider),
            merged.publisher.as_ref().map(|value| &value.provider),
            merged.developer.as_ref().map(|value| &value.provider),
            merged.players.as_ref().map(|value| &value.provider),
            merged.kind.as_ref().map(|value| &value.provider),
            merged.description.as_ref().map(|value| &value.provider),
            merged.cover.as_ref().map(|value| &value.provider),
            merged.instructions.as_ref().map(|value| &value.provider),
            controls.as_ref().map(|value| &value.provider),
        ]
        .into_iter()
        .flatten()
        .collect();
        if let Some(controls) = &controls {
            merged.controls = controls.value.clone();
        }

        for record in Self::ranked(records, policy.order(Title)) {
            let mut added = union(&mut merged.languages, &record.languages, |language| {
                language
            });
            added |= union(&mut merged.videos, &record.videos, |video| &video.address);
            added |= union(&mut merged.documents, &record.documents, |document| {
                document
            });
            added |= union(&mut merged.reviews, &record.reviews, |review| review);
            added |= union(&mut merged.ratings, &record.ratings, |rating| {
                &rating.provider
            });
            added |= union(&mut merged.links, &record.links, |link| &link.address);
            added |= union(&mut merged.ids, &record.ids, |id| id);
            if added {
                providers.push(&record.provider);
            }
        }
        for record in Self::ranked(records, policy.order(Images)) {
            if union(&mut merged.images, &record.images, |(_, image)| image) {
                providers.push(&record.provider);
            }
        }
        for record in Self::ranked(records, policy.order(Controls)) {
            if union(
                &mut merged.control_devices,
                &record.control_devices,
                |device| device,
            ) {
                providers.push(&record.provider);
            }
        }
        for record in Self::ranked(records, policy.order(Settings)) {
            if !record.settings.is_empty() {
                merged
                    .settings
                    .push((record.provider.clone(), record.settings.clone()));
                providers.push(&record.provider);
            }
        }

        // The genre: the first provider whose labels name one of their own (not only "Action" or
        // `other`), else the first that names one at all. The labels of the providers after it
        // and the title may name the sub-genre its labels leave open (AmigaVision's "Shoot'em Up"
        // with a "vertically scrolling shooter", "Sports" with "Sensible Soccer"), or a genre where
        // none names one of its own. Secondary genres of all providers.
        let labelled = Self::ranked(records, policy.order(Genre));
        merged.genre_labels = labelled
            .iter()
            .filter(|record| !record.genre_labels.is_empty())
            .map(|record| (record.provider.clone(), record.genre_labels.clone()))
            .collect();
        let order = policy.order(Genre);
        let labelled: Vec<&MetadataRecord> = labelled
            .into_iter()
            .filter(|record| !record.genre_labels.is_empty() && order.contains(&record.provider))
            .collect();
        let mapped: Vec<Mapping> = labelled
            .iter()
            .map(|record| self.genres.map(&record.genre_labels))
            .collect();
        let chosen = (mapped.iter())
            .position(|mapping| mapping.naming > Naming::Weak)
            .or_else(|| mapped.iter().position(|mapping| mapping.primary.is_some()));
        let mut labels: Vec<String> = labelled[chosen.unwrap_or(0)..]
            .iter()
            .flat_map(|record| record.genre_labels.iter().cloned())
            .collect();
        labels.extend(
            merged
                .title
                .iter()
                .map(|title| GenreMapper::hint(&title.value)),
        );
        let mapping = chosen.map_or_else(Mapping::default, |at| mapped[at].clone());
        merged.genre = self.genres.narrow(mapping, &labels).primary;
        if let Some(at) = chosen {
            providers.push(&labelled[at].provider);
        }
        if let Some(genre) = &merged.genre {
            let top = GenreTree::top(genre);
            for other in (mapped.iter())
                .filter(|mapping| mapping.naming > Naming::Weak)
                .flat_map(|mapping| mapping.primary.iter().chain(&mapping.secondary))
            {
                if &*other.0 != GenreTree::OTHER
                    && GenreTree::top(other) != top
                    && !merged.genres.contains(other)
                {
                    merged.genres.push(other.clone());
                }
            }
        }
        if merged
            .kind
            .as_ref()
            .is_some_and(|kind| kind.value != Kind::Game)
        {
            merged.genre = None;
            merged.genres.clear();
        }

        for provider in providers {
            if !merged.providers.contains(provider) {
                merged.providers.push(provider.clone());
            }
        }
        merged
    }

    /// The first value in the order, with its provider.
    fn first<T>(
        records: &[MetadataRecord],
        order: &[ProviderId],
        value: impl Fn(&MetadataRecord) -> Option<T>,
    ) -> Option<Sourced<T>> {
        order.iter().find_map(|provider| {
            records
                .iter()
                .filter(|record| record.provider == *provider)
                .find_map(|record| {
                    value(record).map(|value| Sourced {
                        value,
                        provider: record.provider.clone(),
                        fetched: record.fetched,
                    })
                })
        })
    }

    /// The records of the order's providers in its order, then the others as given.
    fn ranked<'a>(records: &'a [MetadataRecord], order: &[ProviderId]) -> Vec<&'a MetadataRecord> {
        let mut ranked: Vec<&MetadataRecord> = records.iter().collect();
        ranked.sort_by_key(|record| {
            order
                .iter()
                .position(|provider| *provider == record.provider)
                .unwrap_or(order.len())
        });
        ranked
    }
}

/// Appends the items whose key `into` does not have yet; true if it appended any.
pub(crate) fn union<T: Clone, K: PartialEq + ?Sized>(
    into: &mut Vec<T>,
    items: &[T],
    key: impl Fn(&T) -> &K,
) -> bool {
    let before = into.len();
    for item in items {
        if !into.iter().any(|known| key(known) == key(item)) {
            into.push(item.clone());
        }
    }
    into.len() > before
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
    /// The providers whose data is in the result, for their credits.
    pub providers: Vec<ProviderId>,
}

#[cfg(test)]
mod tests {
    use arl_model::{Link, Timestamp, Year};

    use super::*;
    use crate::genre::tests::tree;
    use MetadataField::*;

    fn merger() -> Merger {
        Merger::new(Arc::new(GenreMapper::new(tree())))
    }

    fn english() -> MergePolicy {
        MergePolicy::standard(Language(*b"en"))
    }

    fn record(provider: &str) -> MetadataRecord {
        MetadataRecord::new(ProviderId(provider.into()), Timestamp(1_765_000_000))
    }

    fn names(order: &[ProviderId]) -> Vec<&str> {
        order.iter().map(|provider| &*provider.0).collect()
    }

    fn text(language: &[u8; 2], text: &str) -> Text {
        Text {
            language: Some(Language(*language)),
            text: text.to_string(),
            licence: None,
            address: None,
        }
    }

    fn labels(labels: &[&str]) -> Vec<String> {
        labels.iter().map(|label| label.to_string()).collect()
    }

    fn genre(id: &str) -> GenreId {
        GenreId(id.into())
    }

    #[test]
    fn standard_orders_are_those_of_4_5_after_the_user() {
        let policy = english();
        let names_ = [
            "user",
            "amigavision",
            "wikidata",
            "catalog",
            "whdload-db",
            "whdload-de",
            "local",
        ];
        for field in [Title, Date, Publisher, Developer, Players] {
            assert_eq!(names(policy.order(field)), names_, "{field:?}");
        }
        let fields: [(MetadataField, &[&str]); 6] = [
            (Description, &["user", "catalog", "local", "wikipedia"]),
            (Cover, &["user", "local", "catalog", "libretro"]),
            (Images, &["user", "local", "catalog", "libretro"]),
            (
                Genre,
                &["user", "amigavision", "catalog", "wikidata", "local"],
            ),
            (
                Controls,
                &["user", "whdload-db", "amigavision", "whdload-de", "local"],
            ),
            (
                Settings,
                &[
                    "user",
                    "amigavision",
                    "whdload-db",
                    "whdload-de",
                    "catalog",
                    "local",
                ],
            ),
        ];
        for (field, order) in fields {
            assert_eq!(names(policy.order(field)), order, "{field:?}");
        }
        assert!(MergePolicy::new(Vec::new(), None).order(Title).is_empty());
    }

    /// Every provider of a field's order has a value; the providers are taken away from the front
    /// one by one, and the records are given in the opposite order.
    #[test]
    fn the_first_provider_of_each_order_wins() {
        // Labels of distinct level-1 genres, by place in the genre order.
        const GENRES: [(&str, &str); 5] = [
            ("Racing", "racing"),
            ("Puzzle", "puzzle"),
            ("Chess", "board"),
            ("Golf", "sports"),
            ("Fighting", "fighting"),
        ];
        let (merger, policy) = (merger(), english());
        for field in [
            Title,
            Date,
            Publisher,
            Developer,
            Players,
            Description,
            Cover,
            Controls,
            Genre,
        ] {
            let order = policy.order(field);
            for first in 0..order.len() {
                let records: Vec<MetadataRecord> = (first..order.len())
                    .rev()
                    .map(|at| {
                        let provider = &order[at];
                        let mut record = record(&provider.0);
                        let name = Some(provider.0.to_string());
                        match field {
                            Title => record.title = name,
                            Date => {
                                record.date = Some(PartialDate {
                                    year: Year(1990 + at as u16),
                                    month: None,
                                    day: None,
                                })
                            }
                            Publisher => record.publisher = name,
                            Developer => record.developer = name,
                            Players => record.players = Some(arl_model::Players::One),
                            Description => record.descriptions = vec![text(b"en", &provider.0)],
                            Cover => record.cover = Some(ImageRef::Remote(provider.0.to_string())),
                            Controls => record.instructions = Some(text(b"en", &provider.0)),
                            _ => record.genre_labels = labels(&[GENRES[at].0]),
                        }
                        record
                    })
                    .collect();
                let merged = merger.merge(&records, &policy);
                let winner = match field {
                    Title => merged.title.map(|value| value.provider),
                    Date => merged.date.map(|value| value.provider),
                    Publisher => merged.publisher.map(|value| value.provider),
                    Developer => merged.developer.map(|value| value.provider),
                    Players => merged.players.map(|value| value.provider),
                    Description => merged.description.map(|value| value.provider),
                    Cover => merged.cover.map(|value| value.provider),
                    Controls => merged.instructions.map(|value| value.provider),
                    _ => merged.genre.and_then(|genre| {
                        let at = GENRES
                            .iter()
                            .position(|(_, top)| *top == GenreTree::top(&genre))?;
                        order.get(at).cloned()
                    }),
                };
                assert_eq!(winner.as_ref(), Some(&order[first]), "{field:?}");
                assert!(merged.providers.contains(&order[first]), "{field:?}");
            }
        }
    }

    #[test]
    fn the_users_edit_wins() {
        let mut user = record(MergePolicy::USER);
        user.title = Some("Turrican II".into());
        user.genre_labels = vec![GenreMapper::label(&genre("shooter/run-and-gun"))];
        user.links = vec![Link {
            name: "Fan page".into(),
            address: "https://example.org/t2".into(),
        }];
        let mut amigavision = record(AmigaVision::ID);
        amigavision.title = Some("Turrican 2".into());
        amigavision.publisher = Some("Rainbow Arts".into());
        amigavision.genre_labels = labels(&["Platform"]);
        let merged = merger().merge(&[amigavision, user], &english());

        let title = merged.title.unwrap();
        assert_eq!(
            (title.value.as_str(), &*title.provider.0),
            ("Turrican II", "user")
        );
        assert_eq!(merged.publisher.unwrap().provider.0.as_ref(), "amigavision");
        assert_eq!(merged.genre, Some(genre("shooter/run-and-gun")));
        assert_eq!(merged.genres, [genre("platform/action")]);
        assert_eq!(merged.links.len(), 1);
    }

    #[test]
    fn lists_are_unions() {
        let file = |name: &str| ImageRef::File(name.into());
        let mut local = record(LocalFiles::ID);
        local.images = vec![(ImageKind::InGame, file("a.png"))];
        local.languages = vec![Language(*b"de")];
        local.settings = vec![(
            SettingKey::Chipset,
            SettingValue::Chipset(arl_model::Chipset::Aga),
        )];
        let mut catalog = record(OnlineCatalog::ID);
        catalog.images = vec![
            (ImageKind::TitleScreen, file("a.png")),
            (ImageKind::InGame, file("b.png")),
        ];
        catalog.languages = vec![Language(*b"de"), Language(*b"en")];
        catalog.videos = vec![Video {
            title: "Longplay".into(),
            source: "YouTube".into(),
            address: "https://www.youtube.com/watch?v=1".into(),
            preview: None,
            seconds: None,
        }];
        catalog.ids = vec![KnownId("hol:1535".into())];
        let mut libretro = record("libretro");
        libretro.images = vec![(ImageKind::TitleScreen, file("c.png"))];
        let mut wikidata = record("wikidata");
        wikidata.videos = vec![Video {
            title: "Gameplay".into(),
            ..catalog.videos[0].clone()
        }];
        wikidata.ids = vec![KnownId("wd:Q2269628".into()), KnownId("hol:1535".into())];
        wikidata.control_devices = vec![ControlDevice::Joystick];
        let mut amigavision = record(AmigaVision::ID);
        amigavision.control_devices = vec![ControlDevice::Cd32Pad, ControlDevice::Joystick];
        amigavision.settings = vec![(
            SettingKey::Chipset,
            SettingValue::Chipset(arl_model::Chipset::Ecs),
        )];

        let merged = merger().merge(
            &[libretro, wikidata, catalog, local, amigavision],
            &english(),
        );
        assert_eq!(
            merged.images,
            [
                (ImageKind::InGame, file("a.png")),
                (ImageKind::InGame, file("b.png")),
                (ImageKind::TitleScreen, file("c.png")),
            ]
        );
        assert_eq!(merged.languages, [Language(*b"de"), Language(*b"en")]);
        assert_eq!(merged.videos.len(), 1);
        assert_eq!(merged.ids.len(), 2);
        assert_eq!(
            merged.control_devices,
            [ControlDevice::Cd32Pad, ControlDevice::Joystick]
        );
        assert_eq!(
            names(
                &merged
                    .settings
                    .iter()
                    .map(|(provider, _)| provider.clone())
                    .collect::<Vec<_>>()
            ),
            ["amigavision", "local"]
        );
        for provider in ["libretro", "wikidata", "catalog", "local", "amigavision"] {
            assert!(
                merged.providers.contains(&ProviderId(provider.into())),
                "{provider}"
            );
        }
    }

    #[test]
    fn a_description_in_the_ui_language_comes_first() {
        let mut catalog = record(OnlineCatalog::ID);
        catalog.descriptions = vec![text(b"de", "Ein Spiel."), text(b"de", "")];
        let mut wikipedia = record("wikipedia");
        wikipedia.descriptions = vec![text(b"en", "A game.")];
        let records = [wikipedia, catalog];
        let description = |policy: &MergePolicy| {
            merger()
                .merge(&records, policy)
                .description
                .map(|text| text.value.text)
        };
        assert_eq!(description(&english()).as_deref(), Some("A game."));
        assert_eq!(
            description(&MergePolicy::standard(Language(*b"de"))).as_deref(),
            Some("Ein Spiel.")
        );
        assert_eq!(
            description(&MergePolicy::standard(Language(*b"fr"))).as_deref(),
            Some("Ein Spiel.")
        );
    }

    #[test]
    fn providers_outside_the_order_give_no_single_values() {
        let mut lemon = record("lemon");
        lemon.title = Some("Turrican".into());
        lemon.genre_labels = labels(&["Platform"]);
        lemon.links = vec![Link {
            name: "Lemon Amiga".into(),
            address: "https://www.lemonamiga.com/games/details.php?id=1081".into(),
        }];
        let merged = merger().merge(&[lemon], &english());
        assert_eq!(merged.title, None);
        assert_eq!(merged.genre, None);
        assert_eq!(merged.genre_labels.len(), 1);
        assert_eq!(merged.links.len(), 1);
    }

    #[test]
    fn later_genre_labels_narrow_the_genre_within_its_level_1_genre() {
        let merger = merger();
        let genre_of = |sources: &[(&str, &[&str])]| {
            let records: Vec<MetadataRecord> = sources
                .iter()
                .map(|(provider, list)| {
                    let mut record = record(provider);
                    record.genre_labels = labels(list);
                    record
                })
                .collect();
            let merged = merger.merge(&records, &english());
            (merged.genre, merged.genres)
        };
        assert_eq!(
            genre_of(&[
                ("amigavision", &["Shoot'em Up"]),
                ("wikidata", &["vertically scrolling shooter"]),
            ]),
            (Some(genre("shooter/shmup/vertical")), Vec::new())
        );
        assert_eq!(
            genre_of(&[
                ("amigavision", &["Platform"]),
                ("wikidata", &["shoot 'em up"]),
            ]),
            (
                Some(genre("platform/action")),
                vec![genre("shooter/shmup/other")]
            )
        );
        // "Action" alone names no genre of its own; the next provider's counts more.
        assert_eq!(
            genre_of(&[
                ("amigavision", &["Action"]),
                ("catalog", &["Rennspiel", "Action"])
            ]),
            (Some(genre("racing/behind-view")), Vec::new())
        );
        assert_eq!(
            genre_of(&[
                ("amigavision", &["Action"]),
                ("catalog", &["Midi-Programm"])
            ]),
            (Some(genre(GenreTree::ACTION)), Vec::new())
        );
        assert_eq!(
            genre_of(&[
                ("amigavision", &["Simulation"]),
                ("wikidata", &["business simulation game"])
            ]),
            (Some(genre("strategy/economy")), Vec::new()),
            "\"Simulation\" alone says how, not what"
        );
        assert_eq!(
            genre_of(&[
                ("amigavision", &["Sports"]),
                ("wikidata", &["association football video game"])
            ]),
            (Some(genre("sports/football/action")), Vec::new())
        );
        assert_eq!(
            genre_of(&[
                ("amigavision", &["Compilation"]),
                ("wikidata", &["platform game"])
            ]),
            (Some(genre("platform/action")), Vec::new())
        );
        assert_eq!(
            genre_of(&[("catalog", &["Midi-Programm"])]),
            (None, Vec::new())
        );
    }

    #[test]
    fn the_title_narrows_the_genre_or_names_one() {
        let merger = merger();
        let genre_of = |title: &str, amigavision: &[&str]| {
            let mut local = record(LocalFiles::ID);
            local.title = Some(title.into());
            let mut av = record(AmigaVision::ID);
            av.genre_labels = labels(amigavision);
            merger.merge(&[local, av], &english()).genre
        };
        assert_eq!(
            genre_of("Sensible Soccer", &["Sports"]),
            Some(genre("sports/football/action"))
        );
        assert_eq!(
            genre_of("Pinball Dreams", &["Action"]),
            Some(genre("arcade/pinball"))
        );
        assert_eq!(
            genre_of("Flight of the Amazon Queen", &["Adventure"]),
            Some(genre("adventure/other")),
            "never another level-1 genre than the labels"
        );
        assert_eq!(
            genre_of("Pinball Dreams", &[]),
            Some(genre("arcade/pinball"))
        );
        // Other holds what no genre fits; a game nothing is known of has no genre.
        assert_eq!(
            genre_of("Some Game", &["Compilation"]),
            Some(genre(GenreTree::OTHER))
        );
        assert_eq!(genre_of("Xyzzy", &[]), None);
    }

    /// File names as users have them, through matcher, providers and merge, with the shipped
    /// AmigaVision and Wikidata snapshots.
    #[test]
    fn real_names_get_their_genre_and_sub_genre() {
        use std::path::Path;

        use arl_formats::FileName;
        use arl_model::{Format, MatchState};

        use crate::{Clues, KnownGame, Matcher, Providers, Reference, ReferenceIndex};

        const NAMES: [(&str, &str); 32] = [
            (
                "Xenon 2 - Megablast (1989)(Image Works)(Disk 1 of 2).adf",
                "shooter/shmup/vertical",
            ),
            ("Silkworm (1989)(Virgin).adf", "shooter/shmup/horizontal"),
            ("SWIV (1991)(Storm).adf", "shooter/shmup/vertical"),
            (
                "Gloom (1995)(Black Magic)(Disk 1 of 2).adf",
                "shooter/first-person",
            ),
            ("Operation Wolf (1988)(Ocean).adf", "shooter/gallery"),
            (
                "Bubble Bobble (1989)(Firebird).adf",
                "platform/single-screen",
            ),
            ("Another World (1991)(Delphine).adf", "platform/cinematic"),
            (
                "Street Fighter II (1992)(U.S. Gold)(Disk 1 of 5).adf",
                "fighting/one-on-one",
            ),
            ("Golden Axe (1990)(Virgin).adf", "fighting/beat-em-up"),
            (
                "Arkanoid (1987)(Discovery Software).adf",
                "arcade/bat-and-ball",
            ),
            ("Pac-Mania (1988)(Grandslam).adf", "arcade/maze"),
            (
                "Pinball Dreams (1992)(21st Century)(Disk 1 of 2).adf",
                "arcade/pinball",
            ),
            (
                "Indiana Jones and the Fate of Atlantis (1992)(LucasArts)(Disk 1 of 11).adf",
                "adventure/point-and-click",
            ),
            (
                "Hitchhiker's Guide to the Galaxy, The (1986)(Infocom).adf",
                "adventure/text",
            ),
            ("Dungeon Master (1988)(FTL).adf", "rpg/dungeon"),
            (
                "Bard's Tale, The (1986)(Electronic Arts).adf",
                "rpg/dungeon",
            ),
            (
                "Dune II - The Battle for Arrakis (1993)(Virgin)(Disk 1 of 3).adf",
                "strategy/real-time",
            ),
            ("Populous (1989)(Electronic Arts).adf", "strategy/real-time"),
            ("SimCity (1989)(Maxis).adf", "strategy/economy"),
            (
                "Sid Meier's Civilization (1992)(MicroProse)(Disk 1 of 4).adf",
                "strategy/turn-based",
            ),
            (
                "F-19 Stealth Fighter (1990)(MicroProse)(Disk 1 of 3).adf",
                "simulation/flight",
            ),
            (
                "Lotus Esprit Turbo Challenge (1990)(Gremlin)[cr Crystal].adf",
                "racing/behind-view",
            ),
            (
                "Sensible Soccer v1.1 (1992)(Renegade)[cr Crystal].adf",
                "sports/football/action",
            ),
            (
                "Player Manager (1990)(Anco).adf",
                "sports/football/management",
            ),
            ("Pro Tennis Tour (1989)(Ubi Soft).adf", "sports/racket"),
            ("Winter Games (1987)(Epyx).adf", "sports/multi-event"),
            (
                "Lemmings (1991)(Psygnosis)[cr Skid Row][f].adf",
                "puzzle/action",
            ),
            ("Tetris (1988)(Mirrorsoft).adf", "puzzle/falling-blocks"),
            ("Battle Chess (1988)(Interplay).adf", "board/board"),
            ("DungeonMaster_v1.2_0833.lha", "rpg/dungeon"),
            (
                "SensibleWorldOfSoccer_v1.7_0840.lha",
                "sports/football/action",
            ),
            ("Populous_v1.1_0069.lha", "strategy/real-time"),
        ];
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let providers = Providers::all(&assets, &assets.join("none"), &[], Language(*b"en"));
        let index = Arc::new(ReferenceIndex::new(providers.references()));
        let matcher = Matcher::new(index.clone());
        let ctx = crate::index::tests::Context::new(&assets.join("none"));
        let merger = merger();
        let mut wrong = Vec::new();
        for (file, expected) in NAMES {
            let whdload = file.ends_with(".lha");
            let name = FileName::parse(file).name;
            let clues = Clues {
                slaves: (whdload.then(|| format!("{}.slave", Reference::whdload_name(file))))
                    .into_iter()
                    .collect(),
                format: if whdload {
                    Format::Whdload
                } else {
                    Format::Floppy
                },
                hashes: Vec::new(),
                embedded_ids: Vec::new(),
                name,
            };
            let known = match matcher.matches(&clues).0 {
                MatchState::Sure { known, .. } => index.get(&known).cloned(),
                _ => None::<KnownGame>,
            };
            let mut local = record(LocalFiles::ID);
            local.title = Some(clues.name.title.clone());
            let mut records = vec![local];
            for provider in providers.offline() {
                records.extend(provider.record(known.as_ref(), &clues, &ctx).unwrap());
            }
            let genre = merger.merge(&records, &english()).genre;
            if genre != Some(GenreId(expected.into())) {
                wrong.push((file, genre));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn demos_and_applications_have_no_genre() {
        let mut amigavision = record(AmigaVision::ID);
        amigavision.kind = Some(Kind::Demo);
        amigavision.genre_labels = labels(&["Music Disk"]);
        let mut catalog = record(OnlineCatalog::ID);
        catalog.genre_labels = labels(&["Shooter", "Puzzle"]);
        let merged = merger().merge(&[amigavision, catalog], &english());
        assert_eq!(merged.kind.map(|kind| kind.value), Some(Kind::Demo));
        assert_eq!((merged.genre, merged.genres), (None, Vec::new()));
        assert_eq!(merged.genre_labels.len(), 2);
    }
}
