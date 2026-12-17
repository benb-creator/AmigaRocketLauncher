//! What a stick is prepared for (`ux.md` 2.14): read from the stick, or from the note ARL keeps
//! of each stick it prepared, for sticks it may not read.

use std::fs;
use std::path::{Path, PathBuf};

use arl_model::{StickId, Timestamp};
use arl_store::StoreError;
use arl_store::catalog::StickCatalog;
use arl_store::safe_file::SafeFile;
use arl_store::stick_state::StickState;
use serde::{Deserialize, Serialize};

/// What a stick is prepared for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PreparedFor {
    Nothing,
    /// ARL on the THEA1200: ARL's catalog is on it.
    Arl,
    /// The THEA1200 Carousel: games in its folders and the THEA1200 WHDLoad package.
    Carousel,
    Both,
    /// A preparation was stopped, failed, or the stick was pulled.
    NotFinished,
}

/// What is on a stick for the THEA1200.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct StickContent {
    pub prepared: PreparedFor,
    /// When ARL's catalog was written, or the note.
    pub at: Option<Timestamp>,
    /// The games on it for the THEA1200: in ARL's catalog or the Carousel's folders, whichever has
    /// more.
    pub games: u32,
    /// ARL has run on the THEA1200 from this stick (its log is there).
    pub started: bool,
}

impl StickContent {
    /// Reads the stick at `root`: the header of ARL's catalog, `THEA1200/version.txt`, the names in
    /// the Carousel's folders and ARL's log. Opens no game.
    pub fn read(root: &Path) -> StickContent {
        let catalog = root.join(StickCatalog::FOLDER);
        let arl = StickCatalog::made(&catalog);
        // The device puts its package on every stick it used, so the package alone says nothing.
        let carousel = match root.join("THEA1200/version.txt").is_file() {
            true => ["Games", "Programs", "Demos"]
                .iter()
                .map(|kind| Self::carousel_games(&root.join(kind), 0))
                .sum(),
            false => 0,
        };
        // The catalog's header goes first and comes back last when it is written.
        let prepared = match (arl.is_some(), carousel > 0) {
            (false, _) if catalog.is_dir() => PreparedFor::NotFinished,
            (true, true) => PreparedFor::Both,
            (true, false) => PreparedFor::Arl,
            (false, true) => PreparedFor::Carousel,
            (false, false) => PreparedFor::Nothing,
        };
        StickContent {
            prepared,
            at: arl.map(|(at, _)| at),
            games: arl.map_or(0, |(_, games)| games).max(carousel),
            started: root.join(StickState::FOLDER).join("log.txt").is_file(),
        }
    }

    /// The stick at `root`, unless ARL's note says that its last preparation did not finish.
    pub fn read_noted(root: &Path, data: &Path, id: &StickId) -> StickContent {
        match StickContent::noted(data, id) {
            Some(note) if note.prepared == PreparedFor::NotFinished => note,
            _ => StickContent::read(root),
        }
    }

    /// What ARL noted at its last preparation of the stick `id` on this computer; `data` is ARL's
    /// data folder.
    pub fn noted(data: &Path, id: &StickId) -> Option<StickContent> {
        let bytes = fs::read(Self::note_file(data, id)).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    pub(super) fn note(&self, file: &Path) -> Result<(), StoreError> {
        SafeFile::save_json(file, self)
    }

    pub(super) fn note_file(data: &Path, id: &StickId) -> PathBuf {
        data.join("prepare").join(format!("{id}.json"))
    }

    /// The games the Carousel lists below `folder`: each `.lha`, `.adf`, `.m3u`, `.hdf`, `.vhd`,
    /// `.iso` and `.cue`, not the disks of a playlist (`<Title>/` beside `<Title>.m3u`), not the
    /// tracks beside a cue sheet, not ARL's WHDLoad drawers.
    fn carousel_games(folder: &Path, depth: u32) -> u32 {
        // Kind, group, range, a game's own folder, its disks.
        const DEPTH: u32 = 5;
        const GAMES: [&str; 7] = ["lha", "adf", "m3u", "hdf", "vhd", "iso", "cue"];
        let Ok(entries) = fs::read_dir(folder) else {
            return 0;
        };
        let (mut files, mut folders) = (Vec::new(), Vec::new());
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => folders.push((name, entry.path())),
                Ok(kind) if kind.is_file() => files.push(name),
                _ => {}
            }
        }
        let extensions: Vec<&str> = (files.iter())
            .map(|name| name.rsplit_once('.').map_or("", |(_, extension)| extension))
            .collect();
        if extensions.contains(&"slave") {
            return 0;
        }
        let own = match extensions.contains(&"cue") {
            true => extensions
                .iter()
                .filter(|&&extension| extension == "cue")
                .count(),
            false => (extensions.iter())
                .filter(|extension| GAMES.contains(extension))
                .count(),
        } as u32;
        let below: u32 = match depth < DEPTH {
            true => folders
                .iter()
                .filter(|(name, _)| !files.contains(&format!("{name}.m3u")))
                .map(|(_, path)| Self::carousel_games(path, depth + 1))
                .sum(),
            false => 0,
        };
        own + below
    }
}

#[cfg(test)]
mod tests {
    use arl_testkit::StickTree;

    use super::*;

    /// A header of ARL's catalog that holds `games`, written at the Amiga's epoch plus `created`.
    fn add_catalog(stick: &StickTree, games: u32, created: u32) {
        let mut header = vec![0; 64];
        header[..4].copy_from_slice(b"ARLC");
        header[4..6].copy_from_slice(&2u16.to_be_bytes());
        header[8..12].copy_from_slice(&created.to_be_bytes());
        header[12..16].copy_from_slice(&games.to_be_bytes());
        stick.add_file("ARL/catalog/catalog.hdr", &header);
    }

    fn add_carousel(stick: &StickTree) {
        stick.add_file("THEA1200/version.txt", b"1.1\n");
        stick.add_file("Games/A/Alpha.lha", b"lha");
        stick.add_file("Games/B/Beta.m3u", b"Beta/Beta (Disk 1 of 2).adf\n");
        stick.add_file("Games/B/Beta/Beta (Disk 1 of 2).adf", b"adf");
        stick.add_file("Games/B/Beta/Beta (Disk 2 of 2).adf", b"adf");
        stick.add_file("Games/C/Gamma/Gamma.cue", b"FILE");
        stick.add_file("Games/C/Gamma/Gamma.iso", b"iso");
        stick.add_file("Demos/0-9/1987.adf", b"adf");
        stick.add_file("Games/A/readme.txt", b"text");
    }

    #[test]
    fn an_empty_or_workbench_stick_is_prepared_for_nothing() {
        let stick = StickTree::new();
        let content = StickContent::read(stick.root());
        assert_eq!(content.prepared, PreparedFor::Nothing);
        assert_eq!(
            (content.games, content.at, content.started),
            (0, None, false)
        );

        stick.add_file("THEA1200/version.txt", b"1.1\n");
        stick.add_file("thea1200_system.vhd", b"conectix");
        assert_eq!(
            StickContent::read(stick.root()).prepared,
            PreparedFor::Nothing
        );
    }

    #[test]
    fn the_carousel_needs_its_games_and_the_package() {
        let stick = StickTree::new();
        add_carousel(&stick);
        let content = StickContent::read(stick.root());
        assert_eq!(content.prepared, PreparedFor::Carousel);
        assert_eq!(content.games, 4);

        stick.remove("THEA1200/version.txt");
        assert_eq!(
            StickContent::read(stick.root()).prepared,
            PreparedFor::Nothing
        );
    }

    #[test]
    fn arl_is_its_catalog_and_its_drawers_are_no_carousel_games() {
        let stick = StickTree::new();
        add_catalog(&stick, 212, 1_000);
        stick.add_file("THEA1200/version.txt", b"1.1\n");
        stick.add_file("Games/A/Alpha/Alpha.slave", b"slave");
        stick.add_file("Games/A/Alpha/data/disk.1", b"data");
        let content = StickContent::read(stick.root());
        assert_eq!(content.prepared, PreparedFor::Arl);
        assert_eq!(content.games, 212);
        assert_eq!(content.at, Some(Timestamp(252_460_800 + 1_000)));
        assert!(!content.started);

        stick.add_file("ARL/state/log.txt", b"arl 1.0");
        assert!(StickContent::read(stick.root()).started);
    }

    #[test]
    fn both_on_one_stick() {
        let stick = StickTree::new();
        add_catalog(&stick, 3, 0);
        add_carousel(&stick);
        let content = StickContent::read(stick.root());
        assert_eq!(content.prepared, PreparedFor::Both);
        assert_eq!(content.games, 4);
    }

    #[test]
    fn a_catalog_without_its_header_or_a_note_says_not_finished() {
        let stick = StickTree::new();
        stick.add_file("ARL/catalog/tiles.dat", b"");
        assert_eq!(
            StickContent::read(stick.root()).prepared,
            PreparedFor::NotFinished
        );

        let stick = StickTree::new();
        add_catalog(&stick, 3, 0);
        let data = StickTree::new();
        let id = StickId([5; 16]);
        assert_eq!(StickContent::noted(data.root(), &id), None);
        let note = StickContent {
            prepared: PreparedFor::NotFinished,
            at: Some(Timestamp(1_700_000_000)),
            games: 0,
            started: false,
        };
        note.note(&StickContent::note_file(data.root(), &id))
            .unwrap();
        assert_eq!(StickContent::noted(data.root(), &id), Some(note));
        assert_eq!(
            StickContent::read_noted(stick.root(), data.root(), &id),
            note
        );
        let done = StickContent::read(stick.root());
        done.note(&StickContent::note_file(data.root(), &id))
            .unwrap();
        assert_eq!(
            StickContent::read_noted(stick.root(), data.root(), &id).prepared,
            PreparedFor::Arl
        );
    }
}
