//! The metadata of a game in the Pegasus file beside each copy: the durable store on the stick, from
//! which a lost database is rebuilt.

use std::path::{Path, PathBuf};

use arl_metadata::PegasusBlock;
use arl_model::{KnownId, MatchMethod, MatchState, Media, RelPath, Timestamp};
use arl_store::db::metadata::MatchChoice;
use arl_store::pegasus::{Group, PegasusFile, PegasusFiles};

use crate::sync::Block;

/// A game block of a Pegasus file as `LocalFiles` reads it.
pub(crate) struct GroupBlock<'a>(pub &'a Group);

impl PegasusBlock for GroupBlock<'_> {
    fn text(&self, key: &str) -> Option<String> {
        self.0.text(key)
    }

    fn list(&self, key: &str) -> Vec<&str> {
        self.0.list(key)
    }
}

/// The block of one copy in the Pegasus file of its folder: the block that lists one of its files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CopyBlock {
    /// The copy's folder on disk.
    pub folder: PathBuf,
    /// The copy's files relative to the folder.
    pub names: Vec<String>,
}

impl CopyBlock {
    pub(crate) fn new(root: &Path, folder: &RelPath, media: &Media) -> CopyBlock {
        CopyBlock {
            folder: root.join(folder.as_str()),
            names: Block::names(folder, media),
        }
    }

    pub(crate) fn read(&self) -> Option<Group> {
        let file = PegasusFile::read(&self.folder.join(PegasusFile::NAME)).ok()?;
        file.games().nth(Block::find(&file, &self.names)?).cloned()
    }

    /// Changes the block and writes the file when it changed; a folder without the block is left
    /// alone (the sync writes blocks of new copies). Failures are logged.
    pub(crate) fn update(&self, pegasus: &PegasusFiles, change: impl FnOnce(&mut Group)) {
        let path = self.folder.join(PegasusFile::NAME);
        let updated = pegasus.update(&path, |file| {
            if let Some(at) = Block::find(file, &self.names) {
                change(file.games_mut().nth(at).expect("the block found"));
            }
        });
        if let Err(error) = updated {
            log::warn!("{} cannot be updated: {error}", path.display());
        }
    }
}

/// What the metadata service writes into the block of a copy.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Entries {
    /// Keys with one text; an empty text removes the key.
    pub texts: Vec<(&'static str, String)>,
    pub ids: Vec<KnownId>,
    /// Pictures by Pegasus asset key, relative to the folder of the copy beside them.
    pub assets: Vec<(&'static str, Vec<String>)>,
    /// `x-arl-fetched`, for a game that is done; true: only for a block that has none.
    pub fetched: Option<(Timestamp, bool)>,
    /// The pictures ARL fetched or copied beside the copy, relative to its folder.
    pub written: Vec<String>,
}

impl Entries {
    /// `x-arl-match`: how the game was matched ("whdload-name 0.95 hol:1535"), or the user's choice
    /// ("user hol:1535", "user none").
    pub(crate) fn matched(state: &MatchState, choice: Option<&MatchChoice>) -> String {
        match (state, choice) {
            (_, Some(MatchChoice::NoneOfThese)) => "user none".into(),
            (MatchState::Sure { known, method, .. }, _) if *method == MatchMethod::User => {
                format!("user {}", known.0)
            }
            (
                MatchState::Sure {
                    known,
                    method,
                    score,
                },
                _,
            ) => {
                let method = match method {
                    MatchMethod::EmbeddedId => "embedded-id",
                    MatchMethod::Hash => "hash",
                    MatchMethod::WhdloadName => "whdload-name",
                    MatchMethod::Title => "title",
                    MatchMethod::Fuzzy => "fuzzy",
                    MatchMethod::User => "user",
                };
                format!("{method} {score:.2} {}", known.0)
            }
            (MatchState::Unsure | MatchState::Unknown, _) => String::new(),
        }
    }

    /// The user's choice in `x-arl-match`.
    pub(crate) fn choice(group: &Group) -> Option<MatchChoice> {
        let text = group.text("x-arl-match")?;
        match text.trim().strip_prefix("user ")?.trim() {
            "none" => Some(MatchChoice::NoneOfThese),
            id if id.contains(':') => Some(MatchChoice::Game(KnownId(id.into()))),
            _ => None,
        }
    }

    /// Sets the entries; keys the service has nothing for keep what the file says. The pictures
    /// only go into the block beside them.
    pub(crate) fn apply(&self, group: &mut Group, with_assets: bool) {
        for (key, text) in &self.texts {
            group.set_text(key, text);
        }
        if !self.ids.is_empty() {
            group.set_known_ids(&self.ids);
        }
        if with_assets {
            for (key, paths) in &self.assets {
                group.set_list(key, paths);
            }
            group.add_written(&self.written);
        }
        match self.fetched {
            Some((_, true)) if group.fetched().is_some() => {}
            Some((time, _)) => group.set_fetched(time),
            None => {}
        }
    }

    /// Adds `x-arl-sha1` lines for files that have none: the first hashes stay, taken before a
    /// game could change its disks.
    pub(crate) fn add_hashes(group: &mut Group, hashes: &[(String, [u8; 20])]) {
        let mut lines = group.hashes();
        let before = lines.len();
        for (name, sha1) in hashes {
            if !lines
                .iter()
                .any(|(known, _)| known.eq_ignore_ascii_case(name))
            {
                lines.push((name.clone(), *sha1));
            }
        }
        if lines.len() > before {
            group.set_hashes(&lines);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::context::TestHome;

    #[test]
    fn writers_on_other_threads_lose_no_change() {
        let home = TestHome::new("pegasus-turns");
        let names: Vec<String> = (0..6).map(|game| format!("Game{game}.adf")).collect();
        let mut text = String::from("collection: Amiga\n");
        for name in &names {
            text += &format!("\ngame: {name}\nfile: {name}\n");
        }
        fs::write(home.path().join(PegasusFile::NAME), text).unwrap();
        let pegasus = PegasusFiles::default();
        std::thread::scope(|scope| {
            for name in &names {
                let (pegasus, block) = (
                    &pegasus,
                    CopyBlock {
                        folder: home.path().to_path_buf(),
                        names: vec![name.clone()],
                    },
                );
                let hashed = block.clone();
                // The metadata service writes a developer while the hash job notes a hash.
                scope.spawn(move || {
                    block.update(pegasus, |group| group.set_text("developer", name))
                });
                scope.spawn(move || {
                    let hash = [(name.clone(), [7; 20])];
                    hashed.update(pegasus, |group| Entries::add_hashes(group, &hash));
                });
            }
        });
        let file = PegasusFile::read(&home.path().join(PegasusFile::NAME)).unwrap();
        for (group, name) in file.games().zip(&names) {
            assert_eq!(group.text("developer").as_deref(), Some(name.as_str()));
            assert_eq!(group.hashes().len(), 1, "{name}");
        }
    }

    #[test]
    fn match_lines_round_trip_the_users_choice() {
        let mut file = PegasusFile::parse("game: Delta\nfile: Delta.adf\n");
        let group = file.games_mut().next().unwrap();
        let known = KnownId("hol:1535".into());
        let sure = |method| MatchState::Sure {
            known: known.clone(),
            method,
            score: 0.954,
        };
        assert_eq!(
            Entries::matched(&sure(MatchMethod::WhdloadName), None),
            "whdload-name 0.95 hol:1535"
        );
        group.set_text(
            "x-arl-match",
            &Entries::matched(&sure(MatchMethod::Hash), None),
        );
        assert_eq!(Entries::choice(group), None);
        group.set_text(
            "x-arl-match",
            &Entries::matched(&sure(MatchMethod::User), None),
        );
        assert_eq!(Entries::choice(group), Some(MatchChoice::Game(known)));
        let none = Entries::matched(&MatchState::Unknown, Some(&MatchChoice::NoneOfThese));
        group.set_text("x-arl-match", &none);
        assert_eq!(Entries::choice(group), Some(MatchChoice::NoneOfThese));
        assert_eq!(Entries::matched(&MatchState::Unsure, None), "");
    }

    #[test]
    fn pictures_arl_wrote_go_into_the_block_beside_them() {
        let mut file = PegasusFile::parse("game: Delta\nfile: Delta.adf\n");
        let group = file.games_mut().next().unwrap();
        let entries = Entries {
            assets: vec![("assets.box_front", vec!["media/Delta/boxFront.png".into()])],
            written: vec!["media/Delta/boxFront.png".into()],
            ..Entries::default()
        };
        entries.apply(group, false);
        assert!(group.written().is_empty());
        entries.apply(group, true);
        entries.apply(group, true);
        assert_eq!(group.written(), ["media/Delta/boxFront.png"]);
    }

    #[test]
    fn first_hashes_stay() {
        let mut file = PegasusFile::parse("game: Delta\nfile: Delta.adf\n");
        let group = file.games_mut().next().unwrap();
        Entries::add_hashes(group, &[("Delta.adf".into(), [1; 20])]);
        Entries::add_hashes(
            group,
            &[("DELTA.ADF".into(), [2; 20]), ("Save.adf".into(), [3; 20])],
        );
        assert_eq!(
            group.hashes(),
            [
                ("Delta.adf".to_string(), [1; 20]),
                ("Save.adf".to_string(), [3; 20])
            ]
        );
    }
}
