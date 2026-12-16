//! Files next to the game: its block of the Pegasus file, the pictures and texts found with it, the
//! slave header and the file name.

use std::fs::File;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use arl_formats::Encoding;
use arl_model::{
    Chipset, CoverKind, Cpu, Credit, Document, DocumentBody, DocumentKind, GenreId, ImageKind,
    ImageRef, Media, MetadataRecord, PartialDate, Players, ProviderId, SettingKey, SettingValue,
    Text, Timestamp, Year,
};
use arl_net::WorkContext;

use crate::merge::union;
use crate::{Clues, GenreMapper, KnownGame, Provider, ProviderError};

/// A game's block of a Pegasus file, as `arl-store`'s `Group` reads it (this crate cannot depend on
/// `arl-store`).
pub trait PegasusBlock {
    /// The flowing text of the last entry with this key.
    fn text(&self, key: &str) -> Option<String>;
    /// The values of all entries with this key, one per line.
    fn list(&self, key: &str) -> Vec<&str>;
}

/// What lies next to one copy, for `LocalFiles::new`.
pub struct LocalCopy<'a> {
    pub media: &'a Media,
    /// The copy's block of its folder's Pegasus file.
    pub pegasus: Option<&'a dyn PegasusBlock>,
    /// The folder of that file, where relative asset paths start.
    pub folder: &'a Path,
    /// Pictures found with the game (`LocalMedia`), the cover candidate first, as files on disk.
    pub images: &'a [(CoverKind, PathBuf)],
    /// Texts found with the game (`LocalMedia`), as files on disk.
    pub texts: &'a [(DocumentKind, PathBuf)],
}

/// The data of one copy's own files; made per copy. Its Pegasus block comes before the slave
/// header, the slave header before the file name.
pub struct LocalFiles {
    /// What the Pegasus block, the pictures and the slaves say.
    record: MetadataRecord,
    /// Read when the record is asked for.
    texts: Vec<(DocumentKind, PathBuf)>,
}

impl LocalFiles {
    pub const ID: &'static str = "local";

    pub fn new(copy: &LocalCopy<'_>, now: Timestamp) -> LocalFiles {
        let mut record = MetadataRecord::new(ProviderId(LocalFiles::ID.into()), now);
        if let Some(block) = copy.pegasus {
            LocalFiles::add_pegasus(&mut record, block, copy.folder);
        }

        if let Media::Whdload(package) = copy.media {
            if record.title.is_none() {
                record.title = package
                    .slaves
                    .iter()
                    .filter_map(|slave| slave.title.as_deref().map(str::trim))
                    .find(|title| !title.is_empty())
                    .map(String::from);
            }
            if package.slaves.iter().any(|slave| slave.needs_aga) {
                record
                    .settings
                    .push((SettingKey::Chipset, SettingValue::Chipset(Chipset::Aga)));
            }
            if package.slaves.iter().any(|slave| slave.needs_68020) {
                record
                    .settings
                    .push((SettingKey::Cpu, SettingValue::Cpu(Cpu::M68020)));
            }
        }
        if let Media::Cd(cd) = copy.media {
            record
                .settings
                .push((SettingKey::Model, SettingValue::Model(cd.system)));
        }

        for (kind, path) in copy.images {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            let has = |words: &[&str]| words.iter().any(|word| name.contains(word));
            let image = ImageRef::File(path.clone());
            let kind = match kind {
                CoverKind::BoxFront if record.cover.is_none() => {
                    record.cover = Some(image);
                    continue;
                }
                CoverKind::Screenshot if has(&["title"]) => ImageKind::TitleScreen,
                CoverKind::Screenshot => ImageKind::InGame,
                CoverKind::OtherImage if has(&["back"]) => ImageKind::BoxBack,
                CoverKind::OtherImage if has(&["disk", "label", "cart"]) => ImageKind::Disk,
                CoverKind::OtherImage if has(&["map"]) => ImageKind::Map,
                CoverKind::BoxFront | CoverKind::OtherImage => ImageKind::Other,
                CoverKind::Nothing => continue,
            };
            if record.cover.as_ref() != Some(&image) {
                union(&mut record.images, &[(kind, image)], |(_, image)| image);
            }
        }

        LocalFiles {
            record,
            texts: copy.texts.to_vec(),
        }
    }

    /// The standard Pegasus keys, `x-arl-genre` (a genre id) and `x-arl-controls`.
    fn add_pegasus(record: &mut MetadataRecord, block: &dyn PegasusBlock, folder: &Path) {
        // Pegasus spells the asset keys in two ways; the box front is the cover.
        const ASSETS: [(&str, Option<ImageKind>); 9] = [
            ("assets.box_front", None),
            ("assets.boxfront", None),
            ("assets.boxart2d", None),
            ("assets.titlescreen", Some(ImageKind::TitleScreen)),
            ("assets.screenshot", Some(ImageKind::InGame)),
            ("assets.screenshots", Some(ImageKind::InGame)),
            ("assets.box_back", Some(ImageKind::BoxBack)),
            ("assets.boxback", Some(ImageKind::BoxBack)),
            ("assets.cartridge", Some(ImageKind::Disk)),
        ];
        let text = |key: &str| {
            block
                .text(key)
                .map(|text| text.trim().to_string())
                .filter(|text| !text.is_empty())
        };
        let joined = |key: &str| {
            let values: Vec<&str> = block
                .list(key)
                .into_iter()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .collect();
            (!values.is_empty()).then(|| values.join(", "))
        };
        let plain = |text: String| Text {
            language: None,
            text,
            licence: None,
            address: None,
        };

        record.title = text("game");
        record.developer = joined("developer");
        record.publisher = joined("publisher");
        // "1991", "1991-05" or "1991-05-02".
        record.date = text("release").and_then(|release| {
            let mut parts = release.split('-').map(str::trim);
            let year = parts
                .next()?
                .parse::<u16>()
                .ok()
                .filter(|year| (1950..=2100).contains(year))?;
            let mut number = |range: std::ops::RangeInclusive<u8>| {
                parts
                    .next()
                    .and_then(|part| part.parse::<u8>().ok())
                    .filter(|number| range.contains(number))
            };
            let month = number(1..=12);
            Some(PartialDate {
                year: Year(year),
                month,
                day: month.and(number(1..=31)),
            })
        });
        // "1", "2" or "1-4"; Pegasus does not say whether two play together.
        record.players = text("players").and_then(|players| {
            let most = players.rsplit('-').next()?.trim().parse::<u8>().ok()?;
            match most {
                0 => None,
                1 => Some(Players::One),
                2 => Some(Players::TwoTogether),
                _ => Some(Players::ThreeOrMore),
            }
        });
        record
            .descriptions
            .extend(text("description").or_else(|| text("summary")).map(plain));
        record.instructions = text("x-arl-controls").map(plain);
        // The genre ARL stored first, then the labels of other tools.
        for key in ["x-arl-genre", "genre", "tag"] {
            for label in block
                .list(key)
                .into_iter()
                .flat_map(|value| value.split(','))
            {
                let label = match label.trim() {
                    "" => continue,
                    id if key == "x-arl-genre" => GenreMapper::label(&GenreId(id.into())),
                    label => label.to_string(),
                };
                if !record.genre_labels.contains(&label) {
                    record.genre_labels.push(label);
                }
            }
        }

        for (key, kind) in ASSETS {
            for value in block.list(key) {
                let value = value.trim();
                let path = Path::new(value);
                // Asset paths of a file on a stick stay inside its folder.
                let image = if value.starts_with("https://") || value.starts_with("http://") {
                    ImageRef::Remote(value.to_string())
                } else if !value.is_empty()
                    && path
                        .components()
                        .all(|part| matches!(part, Component::Normal(_) | Component::CurDir))
                {
                    ImageRef::File(folder.join(path))
                } else {
                    continue;
                };
                if kind.is_none() && record.cover.is_none() {
                    record.cover = Some(image);
                } else {
                    let kind = kind.unwrap_or(ImageKind::Other);
                    union(&mut record.images, &[(kind, image)], |(_, image)| image);
                }
            }
        }
    }
}

impl Provider for LocalFiles {
    fn id(&self) -> ProviderId {
        ProviderId(LocalFiles::ID.into())
    }

    fn credit(&self) -> Credit {
        Credit {
            provider: self.id(),
            name: "Files next to the game".to_string(),
            licence: None,
            address: None,
        }
    }

    /// Adds what the file name says and the texts; a text that cannot be read is left out.
    fn record(
        &self,
        _known: Option<&KnownGame>,
        clues: &Clues,
        ctx: &dyn WorkContext,
    ) -> Result<Option<MetadataRecord>, ProviderError> {
        // `LocalMedia` takes texts up to this size.
        const LIMIT: u64 = 256 * 1024;
        let mut record = self.record.clone();
        let name = &clues.name;
        if record.title.is_none() && !name.title.trim().is_empty() {
            record.title = Some(name.title.trim().to_string());
        }
        record.date = record.date.or(name.year.map(|year| PartialDate {
            year,
            month: None,
            day: None,
        }));
        if record.publisher.is_none() {
            record.publisher = name.publisher.clone();
        }
        union(&mut record.languages, &name.languages, |language| language);
        let hints = [
            name.chipset
                .map(|chipset| (SettingKey::Chipset, SettingValue::Chipset(chipset))),
            name.video
                .map(|video| (SettingKey::Video, SettingValue::Video(video))),
        ];
        union(
            &mut record.settings,
            &hints.into_iter().flatten().collect::<Vec<_>>(),
            |(key, _)| key,
        );

        for (kind, path) in &self.texts {
            ctx.checkpoint()?;
            let title = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            if *kind == DocumentKind::Manual
                && path
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("pdf"))
            {
                // The viewer opens the file; a PDF is the manual's one "page".
                record.documents.push(Document {
                    kind: *kind,
                    title,
                    body: DocumentBody::Pages(vec![path.as_path().into()]),
                });
                continue;
            }
            let mut bytes = Vec::new();
            if let Err(error) =
                File::open(path).and_then(|file| file.take(LIMIT).read_to_end(&mut bytes))
            {
                log::warn!("{} cannot be read: {error}", path.display());
                continue;
            }
            let text = Encoding::of(&bytes).decode(&bytes);
            let text = text.trim();
            if text.is_empty() {
                continue;
            }
            let plain = || Text {
                language: None,
                text: text.to_string(),
                licence: None,
                address: None,
            };
            match kind {
                DocumentKind::Readme => record.descriptions.push(plain()),
                DocumentKind::Instructions | DocumentKind::Manual => {
                    if *kind == DocumentKind::Instructions && record.instructions.is_none() {
                        record.instructions = Some(plain());
                    }
                    record.documents.push(Document {
                        kind: *kind,
                        title,
                        body: DocumentBody::Text(text.into()),
                    });
                }
            }
        }
        Ok(Some(record))
    }
}

#[cfg(test)]
mod tests {
    use arl_model::{
        AmigaModel, CdFormat, CdImage, FileRef, FloppySet, Format, Hashes, Language, ParsedName,
        RelPath, SlaveInfo, SourceId, VideoStandard, WhdloadPackage, WhdloadPacking,
    };
    use arl_testkit::StickTree;

    use super::*;
    use crate::index::tests::Context;

    /// Entries as `Group` holds them: key and values (lines).
    struct Block(Vec<(&'static str, Vec<&'static str>)>);

    impl PegasusBlock for Block {
        fn text(&self, key: &str) -> Option<String> {
            let (_, values) = self
                .0
                .iter()
                .rfind(|(other, _)| other.eq_ignore_ascii_case(key))?;
            Some(values.join(" "))
        }

        fn list(&self, key: &str) -> Vec<&str> {
            self.0
                .iter()
                .filter(|(other, _)| other.eq_ignore_ascii_case(key))
                .flat_map(|(_, values)| values.iter().copied())
                .collect()
        }
    }

    fn file(path: &str) -> FileRef {
        FileRef {
            source: SourceId::Device,
            path: RelPath::new(path),
            inner: Vec::new(),
            size: 1,
            mtime: Timestamp(0),
        }
    }

    fn whdload(title: Option<&str>, aga: bool) -> Media {
        Media::Whdload(WhdloadPackage {
            file: file("games/Turrican2_v1.4.lha"),
            packed: WhdloadPacking::Lha,
            slaves: vec![SlaveInfo {
                name: "Turrican2.slave".into(),
                needs_aga: aga,
                needs_68020: aga,
                title: title.map(String::from),
            }],
            hashes: Hashes::default(),
        })
    }

    fn floppies() -> Media {
        Media::Floppies(FloppySet {
            disks: Vec::new(),
            save_disks: Vec::new(),
            total: None,
        })
    }

    fn clues(name: ParsedName) -> Clues {
        Clues {
            name,
            format: Format::Whdload,
            slaves: Vec::new(),
            hashes: Vec::new(),
            embedded_ids: Vec::new(),
        }
    }

    fn named(title: &str) -> ParsedName {
        ParsedName {
            title: title.into(),
            ..ParsedName::default()
        }
    }

    fn record(copy: &LocalCopy<'_>, name: ParsedName) -> MetadataRecord {
        let context = Context::new(copy.folder);
        LocalFiles::new(copy, Timestamp(1_765_000_000))
            .record(None, &clues(name), &context)
            .unwrap()
            .unwrap()
    }

    fn record_of(copy: &LocalCopy<'_>) -> MetadataRecord {
        record(copy, ParsedName::default())
    }

    #[test]
    fn the_pegasus_block_gives_its_values() {
        let stick = StickTree::new();
        let folder = stick.root();
        let block = Block(vec![
            ("game", vec!["Turrican II: The Final Fight"]),
            ("developer", vec!["Factor 5"]),
            ("publisher", vec!["Rainbow Arts"]),
            ("release", vec!["1991-05"]),
            ("players", vec!["1-2"]),
            ("description", vec!["First paragraph", "…"]),
            ("genre", vec!["Run and gun"]),
            ("tag", vec!["shooter, platform"]),
            ("x-arl-genre", vec!["shooter/run-and-gun"]),
            ("x-arl-controls", vec!["F10 quits."]),
            ("assets.box_front", vec!["media/box_front.jpg"]),
            ("assets.titleScreen", vec!["media/title.png"]),
            (
                "assets.screenshot",
                vec![
                    "media/shot.png",
                    "https://example.org/shot.png",
                    "../../secret.png",
                    "/shot.png",
                    "",
                ],
            ),
        ]);
        let media = whdload(Some("Turrican 2"), false);
        let copy = LocalCopy {
            media: &media,
            pegasus: Some(&block),
            folder,
            images: &[],
            texts: &[],
        };
        let record = record(&copy, named("Turrican2"));
        assert_eq!(record.provider, ProviderId("local".into()));
        assert_eq!(
            record.title.as_deref(),
            Some("Turrican II: The Final Fight")
        );
        assert_eq!(record.developer.as_deref(), Some("Factor 5"));
        assert_eq!(record.publisher.as_deref(), Some("Rainbow Arts"));
        assert_eq!(
            record.date,
            Some(PartialDate {
                year: Year(1991),
                month: Some(5),
                day: None
            })
        );
        assert_eq!(record.players, Some(Players::TwoTogether));
        assert_eq!(record.descriptions[0].text, "First paragraph …");
        assert_eq!(
            record.genre_labels,
            [
                "genre:shooter/run-and-gun",
                "Run and gun",
                "shooter",
                "platform"
            ]
        );
        assert_eq!(record.instructions.unwrap().text, "F10 quits.");
        assert_eq!(
            record.cover,
            Some(ImageRef::File(folder.join("media/box_front.jpg")))
        );
        assert_eq!(record.images.len(), 3);
        for image in [
            (
                ImageKind::TitleScreen,
                ImageRef::File(folder.join("media/title.png")),
            ),
            (
                ImageKind::InGame,
                ImageRef::File(folder.join("media/shot.png")),
            ),
            (
                ImageKind::InGame,
                ImageRef::Remote("https://example.org/shot.png".into()),
            ),
        ] {
            assert!(record.images.contains(&image), "{image:?}");
        }
    }

    #[test]
    fn a_damaged_block_gives_nothing_wrong() {
        let block = Block(vec![
            ("game", vec!["  "]),
            ("release", vec!["about 1990"]),
            ("players", vec!["many"]),
            ("x-arl-genre", vec![""]),
        ]);
        let media = floppies();
        let copy = LocalCopy {
            media: &media,
            pegasus: Some(&block),
            folder: Path::new("/nowhere"),
            images: &[],
            texts: &[],
        };
        let record = record(&copy, named("Lemmings"));
        assert_eq!(record.title.as_deref(), Some("Lemmings"));
        assert_eq!((record.date, record.players), (None, None));
        assert!(record.genre_labels.is_empty());
        let block = Block(vec![("release", vec!["1990-13-40"])]);
        let copy = LocalCopy {
            pegasus: Some(&block),
            ..copy
        };
        assert_eq!(
            record_of(&copy).date,
            Some(PartialDate {
                year: Year(1990),
                month: None,
                day: None
            })
        );
    }

    #[test]
    fn the_title_comes_from_the_block_then_the_slave_then_the_file_name() {
        let block = Block(vec![("game", vec!["Turrican II: The Final Fight"])]);
        let slave = whdload(Some("Turrican II"), false);
        let plain = whdload(None, false);
        let folder = Path::new("/nowhere");
        let title = |media: &Media, pegasus: Option<&dyn PegasusBlock>| {
            let copy = LocalCopy {
                media,
                pegasus,
                folder,
                images: &[],
                texts: &[],
            };
            record(&copy, named("Turrican2")).title.unwrap()
        };
        assert_eq!(title(&slave, Some(&block)), "Turrican II: The Final Fight");
        assert_eq!(title(&slave, None), "Turrican II");
        assert_eq!(title(&plain, None), "Turrican2");
    }

    #[test]
    fn pictures_and_texts_found_with_the_game() {
        let stick = StickTree::new();
        let path = |name: &str| stick.path(name);
        stick.add_file(
            "readme.txt",
            b"Turrican 2 by Factor 5: a fine game for the Amiga, f\xe4hig.",
        );
        stick.add_file(
            "keys.txt",
            b"Joystick: fire shoots, up jumps. Space: smart bomb.",
        );
        stick.add_file("manual.txt", b"Chapter 1. The story so far.");
        stick.add_file("empty.txt", b"   ");
        let images = [
            (CoverKind::BoxFront, path("cover.png")),
            (CoverKind::BoxFront, path("box2.jpg")),
            (CoverKind::Screenshot, path("Title.png")),
            (CoverKind::Screenshot, path("shot1.png")),
            (CoverKind::OtherImage, path("back.jpg")),
            (CoverKind::OtherImage, path("disk1.png")),
            (CoverKind::OtherImage, path("map.png")),
            (CoverKind::OtherImage, path("poster.png")),
            (CoverKind::Nothing, path("nothing.png")),
        ];
        let texts = [
            (DocumentKind::Readme, path("readme.txt")),
            (DocumentKind::Readme, path("missing.txt")),
            (DocumentKind::Readme, path("empty.txt")),
            (DocumentKind::Instructions, path("keys.txt")),
            (DocumentKind::Manual, path("Manual.PDF")),
            (DocumentKind::Manual, path("manual.txt")),
        ];
        let media = floppies();
        let copy = LocalCopy {
            media: &media,
            pegasus: None,
            folder: stick.root(),
            images: &images,
            texts: &texts,
        };
        let name = ParsedName {
            title: "Turrican 2".into(),
            year: Some(Year(1991)),
            publisher: Some("Rainbow Arts".into()),
            languages: vec![Language(*b"de")],
            chipset: Some(Chipset::Ecs),
            video: Some(VideoStandard::Ntsc),
            ..ParsedName::default()
        };
        let record = record(&copy, name);

        assert_eq!(record.cover, Some(ImageRef::File(path("cover.png"))));
        let file = |name: &str| ImageRef::File(path(name));
        assert_eq!(
            record.images,
            [
                (ImageKind::Other, file("box2.jpg")),
                (ImageKind::TitleScreen, file("Title.png")),
                (ImageKind::InGame, file("shot1.png")),
                (ImageKind::BoxBack, file("back.jpg")),
                (ImageKind::Disk, file("disk1.png")),
                (ImageKind::Map, file("map.png")),
                (ImageKind::Other, file("poster.png")),
            ]
        );
        assert_eq!(record.descriptions.len(), 1);
        assert!(record.descriptions[0].text.contains("fähig"));
        assert!(record.instructions.unwrap().text.contains("smart bomb"));
        let documents: Vec<(DocumentKind, &str)> = record
            .documents
            .iter()
            .map(|document| (document.kind, document.title.as_str()))
            .collect();
        assert_eq!(
            documents,
            [
                (DocumentKind::Instructions, "keys.txt"),
                (DocumentKind::Manual, "Manual.PDF"),
                (DocumentKind::Manual, "manual.txt"),
            ]
        );
        assert!(
            matches!(&record.documents[1].body, DocumentBody::Pages(pages) if pages.len() == 1)
        );
        assert_eq!(record.date.map(|date| date.year), Some(Year(1991)));
        assert_eq!(record.publisher.as_deref(), Some("Rainbow Arts"));
        assert_eq!(record.languages, [Language(*b"de")]);
        assert_eq!(
            record.settings,
            [
                (SettingKey::Chipset, SettingValue::Chipset(Chipset::Ecs)),
                (SettingKey::Video, SettingValue::Video(VideoStandard::Ntsc)),
            ]
        );
    }

    #[test]
    fn slave_flags_and_cd_systems_are_setting_hints() {
        let folder = Path::new("/nowhere");
        let aga = whdload(None, true);
        let copy = LocalCopy {
            media: &aga,
            pegasus: None,
            folder,
            images: &[],
            texts: &[],
        };
        // The slave's flag comes before the name's.
        let name = ParsedName {
            chipset: Some(Chipset::Ecs),
            ..ParsedName::default()
        };
        assert_eq!(
            record(&copy, name).settings,
            [
                (SettingKey::Chipset, SettingValue::Chipset(Chipset::Aga)),
                (SettingKey::Cpu, SettingValue::Cpu(Cpu::M68020)),
            ]
        );
        let cd = Media::Cd(CdImage {
            file: file("cd/game.cue"),
            image: CdFormat::Cue,
            system: AmigaModel::Cd32,
            audio_tracks: true,
        });
        let copy = LocalCopy { media: &cd, ..copy };
        assert_eq!(
            record_of(&copy).settings,
            [(SettingKey::Model, SettingValue::Model(AmigaModel::Cd32))]
        );
    }
}
