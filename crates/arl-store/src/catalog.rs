//! The stick catalog for THEA1200 route B (`docs/design/stick-catalog.md`): fixed-size big-endian
//! records that a small 68020 program reads without a parser.

use std::collections::HashMap;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use arl_model::{AmigaModel, Chipset, Kind, Timestamp, Year};

use crate::StoreError;
use crate::safe_file::SafeFile;

/// The catalog of one stick: games sorted by sort title, and the categories that list them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StickCatalog {
    pub created: Timestamp,
    pub games: Vec<CatalogGame>,
    /// Parents before children.
    pub categories: Vec<CatalogCategory>,
}

/// One game of the catalog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogGame {
    pub id: u32,
    pub title: String,
    pub sort_title: String,
    /// Relative to the stick root with `/`: the `.lha`, the `.m3u`, the single image or the drawer.
    pub path: String,
    /// Slave name and options of a WHDLoad drawer; else empty.
    pub arguments: String,
    /// The file name in `covers/`; empty when there is none.
    pub cover: String,
    pub year: Option<Year>,
    pub kind: Kind,
    pub format: CatalogFormat,
    pub chipset: Chipset,
    pub model: AmigaModel,
    /// 0 when unknown.
    pub players: u8,
    pub disks: u8,
    /// The primary genre: an index into the categories.
    pub genre: Option<u16>,
    pub ntsc: bool,
    pub favourite: bool,
    pub cd32_pad: bool,
    pub mouse: bool,
}

/// What `CatalogGame::path` names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CatalogFormat {
    WhdloadArchive,
    WhdloadDrawer,
    FloppyPlaylist,
    Floppy,
    Cd,
    HardFile,
}

/// The tree a category belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CatalogTree {
    Genres,
    Folders,
    Years,
    Publishers,
}

/// A node of a category tree with the games listed under it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogCategory {
    pub parent: Option<u16>,
    pub tree: CatalogTree,
    pub name: String,
    /// Indexes into the games.
    pub games: Vec<u32>,
}

// The codes on the stick are the positions in these tables.
const KINDS: [Kind; 4] = [
    Kind::Game,
    Kind::Application,
    Kind::Demo,
    Kind::DiskMagazine,
];
const FORMATS: [CatalogFormat; 6] = [
    CatalogFormat::WhdloadArchive,
    CatalogFormat::WhdloadDrawer,
    CatalogFormat::FloppyPlaylist,
    CatalogFormat::Floppy,
    CatalogFormat::Cd,
    CatalogFormat::HardFile,
];
const CHIPSETS: [Chipset; 3] = [Chipset::Ocs, Chipset::Ecs, Chipset::Aga];
const MODELS: [AmigaModel; 7] = [
    AmigaModel::A500,
    AmigaModel::A500Plus,
    AmigaModel::A600,
    AmigaModel::A1200,
    AmigaModel::A4000,
    AmigaModel::Cd32,
    AmigaModel::Cdtv,
];
const TREES: [CatalogTree; 4] = [
    CatalogTree::Genres,
    CatalogTree::Folders,
    CatalogTree::Years,
    CatalogTree::Publishers,
];
/// "None" for a 2-byte index.
const NONE: u16 = 0xFFFF;

impl StickCatalog {
    /// The folder of the catalog, relative to the stick root.
    pub const FOLDER: &'static str = "ARL/catalog";
    /// The size of a cover in `covers/`.
    pub const COVER_SIZE: (u32, u32) = (144, 180);
    const HEADER: &'static str = "catalog.hdr";
    const MAGIC: &'static [u8; 4] = b"ARLC";
    const MAJOR: u16 = 1;
    const MINOR: u16 = 0;
    const GAME_SIZE: usize = 40;
    const CATEGORY_SIZE: usize = 20;
    /// Seconds from 1970 to the Amiga's epoch, 1978-01-01.
    const AMIGA_EPOCH: i64 = 252_460_800;

    /// The index of the category `name` under `parent` in `tree`; added at the end when missing,
    /// which keeps parents before children.
    pub fn category(&mut self, tree: CatalogTree, parent: Option<u16>, name: &str) -> u16 {
        let found = self.categories.iter().position(|category| {
            category.tree == tree && category.parent == parent && category.name == name
        });
        found.unwrap_or_else(|| {
            self.categories.push(CatalogCategory {
                parent,
                tree,
                name: name.to_string(),
                games: Vec::new(),
            });
            self.categories.len() - 1
        }) as u16
    }

    /// Lists the game at index `game` under the last category of `path` in `tree`, adding the
    /// categories that are missing; that category's index, none for an empty path.
    pub fn add_to_category(
        &mut self,
        tree: CatalogTree,
        path: impl IntoIterator<Item = impl AsRef<str>>,
        game: u32,
    ) -> Option<u16> {
        let last = path.into_iter().fold(None, |parent, name| {
            Some(self.category(tree, parent, name.as_ref()))
        })?;
        self.categories[usize::from(last)].games.push(game);
        Some(last)
    }

    /// Writes the catalog files into `folder`; covers are written by the caller.
    pub fn write(&self, folder: &Path) -> Result<(), StoreError> {
        // Without a header there is no catalog: it goes first and comes back last, so a pulled
        // stick never pairs a header with the files of another catalog.
        match fs::remove_file(folder.join(Self::HEADER)) {
            Err(error) if error.kind() != ErrorKind::NotFound => return Err(error.into()),
            _ => {}
        }
        let code = |position: Option<usize>| position.expect("every value has a code") as u8;
        let mut strings = Strings::default();
        let mut games = Vec::with_capacity(self.games.len() * Self::GAME_SIZE);
        for game in &self.games {
            let flags = u16::from(game.ntsc)
                | u16::from(game.favourite) << 1
                | u16::from(game.cd32_pad) << 2
                | u16::from(game.mouse) << 3;
            games.extend(game.id.to_be_bytes());
            for text in [
                &game.title,
                &game.sort_title,
                &game.path,
                &game.arguments,
                &game.cover,
            ] {
                games.extend(strings.add(text).to_be_bytes());
            }
            games.extend(game.year.map_or(0, |year| year.0).to_be_bytes());
            games.extend([
                code(KINDS.iter().position(|kind| *kind == game.kind)),
                code(FORMATS.iter().position(|format| *format == game.format)),
                code(CHIPSETS.iter().position(|chipset| *chipset == game.chipset)),
                code(MODELS.iter().position(|model| *model == game.model)),
                game.players,
                game.disks,
            ]);
            games.extend(game.genre.unwrap_or(NONE).to_be_bytes());
            games.extend(flags.to_be_bytes());
            games.extend([0; 4]);
        }
        let mut categories = Vec::with_capacity(self.categories.len() * Self::CATEGORY_SIZE);
        let mut members = Vec::new();
        for category in &self.categories {
            categories.extend(category.parent.unwrap_or(NONE).to_be_bytes());
            categories.extend(
                u16::from(code(TREES.iter().position(|tree| *tree == category.tree))).to_be_bytes(),
            );
            categories.extend(strings.add(&category.name).to_be_bytes());
            categories.extend(((members.len() / 4) as u32).to_be_bytes());
            categories.extend((category.games.len() as u32).to_be_bytes());
            categories.extend([0; 4]);
            members.extend(category.games.iter().flat_map(|game| game.to_be_bytes()));
        }
        SafeFile::save(&folder.join("games.dat"), &games)?;
        SafeFile::save(&folder.join("cats.dat"), &categories)?;
        SafeFile::save(&folder.join("catgames.dat"), &members)?;
        SafeFile::save(&folder.join("strings.dat"), &strings.bytes)?;

        let created = (self.created.0 - Self::AMIGA_EPOCH).clamp(0, u32::MAX.into()) as u32;
        let mut header = Vec::with_capacity(32);
        header.extend(Self::MAGIC);
        header.extend(Self::MAJOR.to_be_bytes());
        header.extend(Self::MINOR.to_be_bytes());
        header.extend((self.games.len() as u32).to_be_bytes());
        header.extend((self.categories.len() as u32).to_be_bytes());
        header.extend((strings.bytes.len() as u32).to_be_bytes());
        header.extend(created.to_be_bytes());
        header.extend((Self::GAME_SIZE as u16).to_be_bytes());
        header.extend((Self::CATEGORY_SIZE as u16).to_be_bytes());
        header.extend([0; 4]);
        SafeFile::save(&folder.join(Self::HEADER), &header)
    }

    /// The reference reader: reads any catalog of major version 1. Fields and files of a later
    /// minor version are skipped; games with an unknown kind or format and categories of an
    /// unknown tree are left out, and so are the references to them.
    pub fn read(folder: &Path) -> Result<StickCatalog, StoreError> {
        let damaged = |what: &str| StoreError::Damaged(format!("stick catalog: {what}"));
        let header = fs::read(folder.join(Self::HEADER))?;
        if header.len() < 32 || !header.starts_with(Self::MAGIC) {
            return Err(damaged("no header"));
        }
        let major = word(&header, 4);
        if major != Self::MAJOR {
            return Err(damaged(&format!("version {major}.{}", word(&header, 6))));
        }
        let game_count = long(&header, 8) as usize;
        let category_count = long(&header, 12) as usize;
        let game_size = usize::from(word(&header, 24));
        let category_size = usize::from(word(&header, 26));
        if game_size < Self::GAME_SIZE || category_size < Self::CATEGORY_SIZE {
            return Err(damaged("records too small"));
        }
        let games = fs::read(folder.join("games.dat"))?;
        let categories = fs::read(folder.join("cats.dat"))?;
        let members = fs::read(folder.join("catgames.dat"))?;
        let strings = fs::read(folder.join("strings.dat"))?;
        let short = |file: &[u8], count: usize, size: usize| {
            count
                .checked_mul(size)
                .is_none_or(|needed| file.len() < needed)
        };
        if short(&games, game_count, game_size) || short(&categories, category_count, category_size)
        {
            return Err(damaged("records missing"));
        }
        let text = |offset: u32| -> Result<String, StoreError> {
            let tail = strings
                .get(offset as usize..)
                .ok_or_else(|| damaged("string offset"))?;
            let end = tail
                .iter()
                .position(|&byte| byte == 0)
                .ok_or_else(|| damaged("string end"))?;
            // ISO-8859-1 is the first 256 code points.
            Ok(tail[..end].iter().map(|&byte| char::from(byte)).collect())
        };

        let mut catalog = StickCatalog {
            created: Timestamp(Self::AMIGA_EPOCH + i64::from(long(&header, 20))),
            games: Vec::new(),
            categories: Vec::new(),
        };
        // Where each stored game and category is in `catalog`, if kept.
        let mut kept_games = Vec::with_capacity(game_count);
        let mut genres = Vec::with_capacity(game_count);
        for record in games.chunks_exact(game_size).take(game_count) {
            let (Some(&kind), Some(&format)) = (
                KINDS.get(usize::from(record[26])),
                FORMATS.get(usize::from(record[27])),
            ) else {
                kept_games.push(None);
                continue;
            };
            let flags = word(record, 34);
            kept_games.push(Some(catalog.games.len() as u32));
            genres.push(word(record, 32));
            catalog.games.push(CatalogGame {
                id: long(record, 0),
                title: text(long(record, 4))?,
                sort_title: text(long(record, 8))?,
                path: text(long(record, 12))?,
                arguments: text(long(record, 16))?,
                cover: text(long(record, 20))?,
                year: Some(Year(word(record, 24))).filter(|year| year.0 != 0),
                kind,
                format,
                // A code from a later version: THEA1200's own machine.
                chipset: CHIPSETS
                    .get(usize::from(record[28]))
                    .copied()
                    .unwrap_or(Chipset::Aga),
                model: MODELS
                    .get(usize::from(record[29]))
                    .copied()
                    .unwrap_or(AmigaModel::A1200),
                players: record[30],
                disks: record[31],
                genre: None,
                ntsc: flags & 1 != 0,
                favourite: flags & 2 != 0,
                cd32_pad: flags & 4 != 0,
                mouse: flags & 8 != 0,
            });
        }
        let mut kept_categories: Vec<Option<u16>> = Vec::with_capacity(category_count);
        for record in categories.chunks_exact(category_size).take(category_count) {
            let parent = word(record, 0);
            let parent = match parent {
                NONE => Some(None),
                parent => kept_categories
                    .get(usize::from(parent))
                    .copied()
                    .flatten()
                    .map(Some),
            };
            let (Some(parent), Some(&tree)) = (parent, TREES.get(usize::from(word(record, 2))))
            else {
                kept_categories.push(None);
                continue;
            };
            let first = long(record, 8) as usize;
            let count = long(record, 12) as usize;
            let listed = first
                .checked_add(count)
                .and_then(|end| end.checked_mul(4))
                .and_then(|end| members.get(first * 4..end))
                .ok_or_else(|| damaged("category entries"))?;
            kept_categories.push(Some(catalog.categories.len() as u16));
            catalog.categories.push(CatalogCategory {
                parent,
                tree,
                name: text(long(record, 4))?,
                games: listed
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .filter_map(|game| {
                        let game = u32::from_be_bytes(*game) as usize;
                        kept_games.get(game).copied().flatten()
                    })
                    .collect(),
            });
        }
        for (game, genre) in catalog.games.iter_mut().zip(genres) {
            game.genre = kept_categories.get(usize::from(genre)).copied().flatten();
        }
        Ok(catalog)
    }
}

/// `strings.dat` being built: each text once, offset 0 is the empty string.
struct Strings {
    bytes: Vec<u8>,
    offsets: HashMap<Vec<u8>, u32>,
}

impl Default for Strings {
    fn default() -> Strings {
        Strings {
            bytes: vec![0],
            offsets: HashMap::new(),
        }
    }
}

impl Strings {
    /// The offset of `text` in ISO-8859-1; letters outside it lose their accents, other
    /// characters become `?`.
    fn add(&mut self, text: &str) -> u32 {
        // The base letters of Latin Extended-A, U+0100 to U+017F.
        const EXTENDED_A: &[u8; 128] = b"AaAaAaCcCcCcCcDdDdEeEeEeEeEeGgGgGgGgHhHhIiIiIiIiIiJjJjKkkLlLlLlLlLlNnNnNnnNnOoOoOoOoRrRrRrSsSsSsSsTtTtTtUuUuUuUuUuUuWwYyYZzZzZzs";
        let mut latin1 = Vec::with_capacity(text.len());
        for c in text.chars() {
            match c {
                ' '..='~' | '\u{A0}'..='\u{FF}' => latin1.push(c as u8),
                'Œ' => latin1.extend(b"OE"),
                'œ' => latin1.extend(b"oe"),
                '\u{100}'..='\u{17F}' => latin1.push(EXTENDED_A[c as usize - 0x100]),
                '‘' | '’' | '‚' | '′' => latin1.push(b'\''),
                '“' | '”' | '„' | '″' => latin1.push(b'"'),
                '‐' | '‑' | '–' | '—' | '−' => latin1.push(b'-'),
                '…' => latin1.extend(b"..."),
                '™' => latin1.extend(b"TM"),
                _ => latin1.push(b'?'),
            }
        }
        if latin1.is_empty() {
            return 0;
        }
        let bytes = &mut self.bytes;
        *self.offsets.entry(latin1).or_insert_with_key(|latin1| {
            let offset = bytes.len() as u32;
            bytes.extend(latin1);
            bytes.push(0);
            offset
        })
    }
}

fn word(bytes: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([bytes[at], bytes[at + 1]])
}

fn long(bytes: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(std::path::PathBuf);

    impl Folder {
        fn new(name: &str) -> Folder {
            let path =
                std::env::temp_dir().join(format!("arl-catalog-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Folder(path)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn game(id: u32, title: &str, format: CatalogFormat) -> CatalogGame {
        CatalogGame {
            id,
            title: title.to_string(),
            sort_title: title.to_lowercase(),
            path: format!("Games/{}/{title}.lha", &title[..1]),
            arguments: String::new(),
            cover: format!("{id}.iff"),
            year: Some(Year(1990 + id as u16)),
            kind: Kind::Game,
            format,
            chipset: Chipset::Ocs,
            model: AmigaModel::A500,
            players: 2,
            disks: 0,
            genre: None,
            ntsc: id.is_multiple_of(2),
            favourite: id == 1,
            cd32_pad: false,
            mouse: true,
        }
    }

    /// Three games, a genre tree with a child, a folder tree and a year.
    fn sample() -> StickCatalog {
        let mut catalog = StickCatalog {
            created: Timestamp(1_765_843_200),
            games: vec![
                game(1, "Agony", CatalogFormat::WhdloadArchive),
                CatalogGame {
                    disks: 2,
                    kind: Kind::Demo,
                    chipset: Chipset::Aga,
                    model: AmigaModel::A1200,
                    path: "Demos/B/Börje.m3u".into(),
                    ..game(2, "Börje", CatalogFormat::FloppyPlaylist)
                },
                CatalogGame {
                    year: None,
                    cover: String::new(),
                    ..game(3, "Zool", CatalogFormat::Floppy)
                },
            ],
            categories: Vec::new(),
        };
        for game in [0, 2] {
            let genre =
                catalog.add_to_category(CatalogTree::Genres, ["Shooter", "Horizontal"], game);
            catalog.games[game as usize].genre = genre;
            catalog.add_to_category(CatalogTree::Folders, ["Games"], game);
        }
        catalog.add_to_category(CatalogTree::Years, ["1991"], 0);
        assert_eq!(
            catalog.add_to_category(CatalogTree::Years, [""; 0], 1),
            None
        );
        catalog
    }

    #[test]
    fn read_back_equal() {
        let folder = Folder::new("round-trip");
        let catalog = sample();
        catalog.write(&folder.0).unwrap();
        assert_eq!(StickCatalog::read(&folder.0).unwrap(), catalog);
        let header = fs::read(folder.0.join("catalog.hdr")).unwrap();
        assert_eq!((header.len(), &header[..4]), (32, &b"ARLC"[..]));
        assert_eq!(fs::read(folder.0.join("games.dat")).unwrap().len(), 3 * 40);
        assert_eq!(fs::read(folder.0.join("cats.dat")).unwrap().len(), 4 * 20);

        // Written again over the old files, smaller.
        let smaller = StickCatalog {
            games: Vec::new(),
            categories: Vec::new(),
            ..catalog
        };
        smaller.write(&folder.0).unwrap();
        assert_eq!(StickCatalog::read(&folder.0).unwrap(), smaller);
    }

    #[test]
    fn category_found_or_added() {
        let mut catalog = sample();
        let count = catalog.categories.len();
        let shooter = catalog.category(CatalogTree::Genres, None, "Shooter");
        assert_eq!((shooter, catalog.categories.len()), (0, count));
        // The same name in another tree is another category.
        catalog.category(CatalogTree::Publishers, None, "Shooter");
        assert_eq!(catalog.categories.len(), count + 1);
    }

    #[test]
    fn strings_in_latin1() {
        let mut strings = Strings::default();
        let titles = ["Börje", "Łódź – “Ša”…", "Œuvre", "日本", ""];
        let offsets: Vec<u32> = titles.iter().map(|title| strings.add(title)).collect();
        assert_eq!(offsets[4], 0);
        assert_eq!(strings.add("Börje"), offsets[0]);
        let text = |offset: u32| {
            let tail = &strings.bytes[offset as usize..];
            tail[..tail.iter().position(|&b| b == 0).unwrap()].to_vec()
        };
        assert_eq!(text(offsets[0]), b"B\xF6rje");
        assert_eq!(text(offsets[1]), b"L\xF3dz - \"Sa\"...");
        assert_eq!(text(offsets[2]), b"OEuvre");
        assert_eq!(text(offsets[3]), b"??");
    }

    /// A reader of version 1.0 reads a catalog of version 1.1: longer records, a longer header,
    /// another file, and codes it does not know.
    #[test]
    fn reads_a_later_minor_version() {
        let folder = Folder::new("minor");
        let catalog = sample();
        catalog.write(&folder.0).unwrap();
        let path = |name: &str| folder.0.join(name);
        let grow = |name: &str, size: usize| {
            let records: Vec<u8> = fs::read(path(name))
                .unwrap()
                .chunks_exact(size)
                .flat_map(|record| [record, &[0xAB; 4]].concat())
                .collect();
            fs::write(path(name), records).unwrap();
        };
        grow("games.dat", 40);
        grow("cats.dat", 20);
        let mut header = fs::read(path("catalog.hdr")).unwrap();
        header[6..8].copy_from_slice(&1u16.to_be_bytes());
        header[24..26].copy_from_slice(&44u16.to_be_bytes());
        header[26..28].copy_from_slice(&24u16.to_be_bytes());
        header.extend([0xCD; 8]);
        fs::write(path("catalog.hdr"), &header).unwrap();
        fs::write(path("ratings.dat"), [1, 2, 3]).unwrap();
        assert_eq!(StickCatalog::read(&folder.0).unwrap(), catalog);

        // A new format code for the second game, a new tree for the first category: both are
        // left out, with the child category and the references to them.
        let mut games = fs::read(path("games.dat")).unwrap();
        games[44 + 27] = 9;
        fs::write(path("games.dat"), games).unwrap();
        let mut categories = fs::read(path("cats.dat")).unwrap();
        categories[2..4].copy_from_slice(&7u16.to_be_bytes());
        fs::write(path("cats.dat"), categories).unwrap();
        let read = StickCatalog::read(&folder.0).unwrap();
        let titles: Vec<&str> = read.games.iter().map(|game| game.title.as_str()).collect();
        assert_eq!(titles, ["Agony", "Zool"]);
        assert_eq!(read.categories.len(), 2);
        assert_eq!(read.categories[0].games, [0, 1]);
        assert_eq!(read.categories[1].games, [0]);
        assert!(read.games.iter().all(|game| game.genre.is_none()));
    }

    #[test]
    fn refuses_another_major_version_and_damage() {
        let folder = Folder::new("refused");
        sample().write(&folder.0).unwrap();
        let header_path = folder.0.join("catalog.hdr");
        let header = fs::read(&header_path).unwrap();

        let mut major = header.clone();
        major[4..6].copy_from_slice(&2u16.to_be_bytes());
        fs::write(&header_path, &major).unwrap();
        assert!(matches!(
            StickCatalog::read(&folder.0),
            Err(StoreError::Damaged(_))
        ));

        let mut games = header.clone();
        games[8..12].copy_from_slice(&4u32.to_be_bytes());
        fs::write(&header_path, &games).unwrap();
        assert!(matches!(
            StickCatalog::read(&folder.0),
            Err(StoreError::Damaged(_))
        ));

        fs::write(&header_path, &header[..20]).unwrap();
        assert!(matches!(
            StickCatalog::read(&folder.0),
            Err(StoreError::Damaged(_))
        ));

        fs::remove_file(&header_path).unwrap();
        assert!(StickCatalog::read(&folder.0).is_err());
    }
}
