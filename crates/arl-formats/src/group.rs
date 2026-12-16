//! Disk grouping: the floppy images of a folder or archive into sets, by disk markers from strong
//! to weak, with playlists first and dump flags kept apart (`formats-and-storage.md` 2.2).

use std::collections::BTreeMap;

use arl_model::{ParsedName, TitleKey};

use crate::recognise::{join, parent};
use crate::{FileName, MarkerKind, Playlist};

/// Groups the floppy images of one folder or archive (each of its folders apart) into the sets
/// that form one game each.
#[derive(Clone, Debug)]
pub struct DiskGrouper {
    root: String,
    images: Vec<Image>,
    playlists: Vec<(String, Playlist)>,
}

/// One image to group.
#[derive(Clone, Debug)]
struct Image {
    path: String,
    folded: String,
    name: FileName,
    bootable: bool,
}

/// One disk of a set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetDisk {
    /// The image, counted in the order of `add_image`.
    pub image: usize,
    /// The position in the set, from 0; a gap is a missing disk.
    pub index: u8,
    /// The TOSEC media label: "Program", "Save Disk".
    pub label: Option<String>,
}

/// Floppy images that form one game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiskSet {
    /// The folder and the stem of the names, case-folded: dumps with other flags have other keys.
    pub key: String,
    pub name: ParsedName,
    pub disks: Vec<SetDisk>,
    pub saves: Vec<SetDisk>,
    /// The number of game disks the names announce.
    pub total: Option<u8>,
    /// The playlist that lists the set, counted in the order of `add_playlist`.
    pub playlist: Option<usize>,
}

impl DiskGrouper {
    /// A grouper for a folder or archive named `root`: a set whose names say only "Disk 1" takes
    /// the name of its folder, at the top this one.
    pub fn new(root: &str) -> DiskGrouper {
        DiskGrouper {
            root: root.to_string(),
            images: Vec::new(),
            playlists: Vec::new(),
        }
    }

    /// Adds a floppy image at `path` ('/'-separated, inside the folder or archive). `bootable`:
    /// its bootblock would boot; disks 2..n of a set normally do not.
    pub fn add_image(&mut self, path: &str, bootable: bool) {
        self.images.push(Image {
            path: path.to_string(),
            folded: path.to_lowercase(),
            name: FileName::parse(path.rsplit('/').next().unwrap_or(path)),
            bootable,
        });
    }

    /// Adds an `.m3u` playlist at `path`: it says which images form a set, in which order.
    pub fn add_playlist(&mut self, path: &str, playlist: Playlist) {
        self.playlists.push((path.to_string(), playlist));
    }

    /// The sets, ordered by the path of their first disk. A save disk without its game is left
    /// out.
    pub fn sets(&self) -> Vec<DiskSet> {
        let mut used = vec![false; self.images.len()];
        let mut sets = Vec::new();

        // Playlists override the names for the images they list.
        for (p, (path, playlist)) in self.playlists.iter().enumerate() {
            let folder = parent(path);
            let file = FileName::parse(path.rsplit('/').next().unwrap_or(path));
            let mut disks = Vec::new();
            let mut saves = Vec::new();
            for entry in &playlist.entries {
                let wanted = join(folder, entry).to_lowercase();
                let found =
                    (0..self.images.len()).find(|&i| !used[i] && self.images[i].folded == wanted);
                if let Some(i) = found {
                    used[i] = true;
                    if self.images[i].name.save {
                        saves.push(i);
                    } else {
                        disks.push((i, disks.len() as u8 + 1));
                    }
                }
            }
            if disks.is_empty() {
                saves.iter().for_each(|&i| used[i] = false);
                continue;
            }
            let mut set = self.set(
                DiskGrouper::key(folder, &file.stem),
                file.name,
                disks,
                saves,
            );
            set.playlist = Some(p);
            sets.push(set);
        }

        // The other images by folder and stem.
        let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (i, image) in self.images.iter().enumerate().filter(|&(i, _)| !used[i]) {
            let key = DiskGrouper::key(parent(&image.path), &image.name.stem);
            groups.entry(key).or_default().push(i);
        }
        for (key, mut members) in groups {
            members.sort_by(|&a, &b| self.images[a].folded.cmp(&self.images[b].folded));
            let marker = |i: usize| self.images[i].name.disk;
            let (mut saves, disks): (Vec<usize>, Vec<usize>) =
                members.into_iter().partition(|&i| self.images[i].name.save);
            let strong = |i: usize| marker(i).is_some_and(|m| m.kind <= MarkerKind::Short);
            let mut group: Vec<(ParsedName, Vec<(usize, u8)>)> = Vec::new();

            // Strong markers always group; a second disk of one number starts another copy.
            let mut by_number: Vec<usize> = disks.iter().copied().filter(|&i| strong(i)).collect();
            by_number.sort_by_key(|&i| marker(i).map(|m| m.number));
            let mut copies: Vec<Vec<(usize, u8)>> = Vec::new();
            for i in by_number {
                let number = marker(i).map_or(1, |m| m.number);
                match copies
                    .iter_mut()
                    .find(|copy| copy.iter().all(|&(_, n)| n != number))
                {
                    Some(copy) => copy.push((i, number)),
                    None => copies.push(vec![(i, number)]),
                }
            }
            group.extend(
                copies
                    .into_iter()
                    .map(|copy| (self.name_of(copy[0].0, false), copy)),
            );

            // Weak markers group only as a sequence 1..n without gaps, of one kind, and with at
            // most one disk that boots: "Lotus1", "Lotus2", "Lotus3" are three games.
            let mut weak: Vec<usize> = disks
                .iter()
                .copied()
                .filter(|&i| marker(i).is_some() && !strong(i))
                .collect();
            weak.sort_by_key(|&i| marker(i).map(|m| m.number));
            let kind = weak.first().and_then(|&i| marker(i)).map(|m| m.kind);
            let sequence = weak.len() >= 2
                && weak.iter().enumerate().all(|(n, &i)| {
                    marker(i)
                        .is_some_and(|m| usize::from(m.number) == n + 1 && Some(m.kind) == kind)
                })
                && weak.iter().filter(|&&i| self.images[i].bootable).count() <= 1;
            if sequence {
                let numbered = weak.iter().map(|&i| (i, marker(i).map_or(1, |m| m.number)));
                group.push((self.name_of(weak[0], true), numbered.collect()));
                weak.clear();
            }

            // Single images, also those of a weak marker that is part of the title ("Lotus 3").
            for &i in disks
                .iter()
                .filter(|&&i| marker(i).is_none() || weak.contains(&i))
            {
                group.push((self.name_of(i, false), vec![(i, 1)]));
            }

            // Save disks belong to the first set of their stem.
            for (name, disks) in group {
                sets.push(self.set(key.clone(), name, disks, std::mem::take(&mut saves)));
            }
        }

        // A save disk named only "Save" belongs to the one other set of its folder.
        let folders: Vec<&str> = sets
            .iter()
            .map(|set| parent(&self.images[set.disks[0].image].folded))
            .collect();
        let bare = |s: usize| {
            let set: &DiskSet = &sets[s];
            set.disks.len() == 1
                && set.saves.is_empty()
                && set.playlist.is_none()
                && self.is_bare_save(set.disks[0].image)
        };
        let moves: Vec<(usize, usize)> = (0..sets.len())
            .filter(|&s| bare(s))
            .filter_map(|s| {
                let mut others = (0..sets.len()).filter(|&o| o != s && folders[o] == folders[s]);
                match (others.next(), others.next()) {
                    (Some(other), None) if !bare(other) => Some((s, other)),
                    _ => None,
                }
            })
            .collect();
        for &(s, other) in &moves {
            let image = sets[s].disks[0].image;
            let saves = &mut sets[other].saves;
            saves.push(SetDisk {
                image,
                index: saves.len() as u8,
                label: self.images[image].name.label.clone(),
            });
        }
        let mut s = 0;
        sets.retain(|_| {
            s += 1;
            !moves.iter().any(|&(moved, _)| moved == s - 1)
        });

        sets.sort_by(|a, b| {
            let first = |set: &DiskSet| &self.images[set.disks[0].image].folded;
            first(a).cmp(first(b))
        });
        sets
    }

    /// The sets of an archive named `archive`, as one set when it holds one game (`spec.md`,
    /// "Inside the compressed archive"; `metadata.md` 5.1): 1–5 images (up to 8 that say "of
    /// 8") of one stem, maybe with an intro, boot, data, player or save disk, the stem like the
    /// archive's name. A set named like the archive takes the archive's name, with what only
    /// the disks' names say.
    pub fn archive_sets(&self, archive: &str) -> Vec<DiskSet> {
        const EXTRAS: [&str; 5] = ["intro", "boot", "data", "player", "save"];
        let sets = self.sets();
        let extra = |set: &DiskSet| {
            let title = TitleKey::of(&set.name.title).full;
            let single = set.disks.len() + set.saves.len() == 1 && set.playlist.is_none();
            EXTRAS
                .into_iter()
                .find(|extra| single && title.split(' ').any(|word| word == *extra))
        };
        let (extras, mains): (Vec<&DiskSet>, Vec<&DiskSet>) =
            sets.iter().partition(|set| extra(set).is_some());
        let Some(&main) = mains.first() else {
            return sets;
        };
        let archive = FileName::parse(archive).name;
        let similar = {
            let a = TitleKey::of(&archive.title).compact;
            let b = TitleKey::of(&main.name.title).compact;
            let (short, long) = if a.len() <= b.len() { (a, b) } else { (b, a) };
            let common = short
                .bytes()
                .zip(long.bytes())
                .take_while(|(a, b)| a == b)
                .count();
            long.contains(&*short) || common * 10 >= short.len() * 6
        };
        let number = |disk: &SetDisk| self.images[disk.image].name.disk.map_or(1, |m| m.number);
        let numbers: Vec<u8> = mains
            .iter()
            .flat_map(|set| set.disks.iter().map(number))
            .collect();
        let images: usize = sets
            .iter()
            .map(|set| set.disks.len() + set.saves.len())
            .sum();
        let total = mains.iter().filter_map(|set| set.total).max();
        let complete = mains.len() == 1 && total == Some(main.disks.len() as u8);
        let one_game = sets.len() == 1
            || mains
                .iter()
                .all(|set| set.key == main.key && set.playlist.is_none())
                && (1..numbers.len()).all(|n| !numbers[..n].contains(&numbers[n]))
                && (images <= 5
                    || mains.len() == 1 && total.is_some_and(|t| t <= 8) && images <= 8)
                && (similar || complete);
        if !one_game {
            return sets;
        }

        // The disks by number, intro and boot disks before them, data and player disks after.
        let mut set = main.clone();
        if sets.len() > 1 {
            let mut disks: Vec<(u8, SetDisk)> = mains
                .iter()
                .flat_map(|set| set.disks.iter().map(|disk| (number(disk), disk.clone())))
                .collect();
            let mut saves: Vec<SetDisk> = mains.iter().flat_map(|set| set.saves.clone()).collect();
            for &other in &extras {
                let other_disks = other.disks.iter().chain(&other.saves).cloned();
                match extra(other) {
                    Some("save") => saves.extend(other_disks),
                    Some("intro" | "boot") => disks.extend(other_disks.map(|disk| (0, disk))),
                    _ => disks.extend(other_disks.map(|disk| (u8::MAX, disk))),
                }
            }
            disks.sort_by_key(|&(number, _)| number);
            set.total = total.filter(|&total| usize::from(total) == disks.len());
            set.disks = disks
                .into_iter()
                .enumerate()
                .map(|(index, (_, disk))| SetDisk {
                    index: index as u8,
                    ..disk
                })
                .collect();
            set.saves = saves
                .into_iter()
                .enumerate()
                .map(|(index, save)| SetDisk {
                    index: index as u8,
                    ..save
                })
                .collect();
        }
        if similar {
            let disks = std::mem::take(&mut set.name);
            set.name = ParsedName {
                year: archive.year.or(disks.year),
                publisher: archive.publisher.clone().or(disks.publisher),
                languages: match archive.languages.is_empty() {
                    true => disks.languages,
                    false => archive.languages.clone(),
                },
                chipset: archive.chipset.or(disks.chipset),
                video: archive.video.or(disks.video),
                version: archive.version.clone().or(disks.version),
                ..archive
            };
        }
        vec![set]
    }

    /// A set of `disks` (image, number from 1) and `saves`. TOSEC counts a save disk in the
    /// total ("Disk 3 of 3)(Save Disk)"); the game disks are numbered without it.
    fn set(
        &self,
        key: String,
        name: ParsedName,
        disks: Vec<(usize, u8)>,
        saves: Vec<usize>,
    ) -> DiskSet {
        let marker = |i: usize| self.images[i].name.disk;
        let save_numbers: Vec<u8> = saves
            .iter()
            .filter_map(|&i| marker(i).map(|m| m.number))
            .collect();
        let total = disks
            .iter()
            .map(|&(i, _)| i)
            .chain(saves.iter().copied())
            .filter_map(|i| marker(i)?.total)
            .max();
        let label = |i: usize| self.images[i].name.label.clone();
        let saves_up_to = |number: u8| save_numbers.iter().filter(|&&s| s <= number).count() as u8;
        DiskSet {
            key,
            name,
            disks: disks
                .iter()
                .map(|&(image, number)| {
                    let index = number.saturating_sub(1);
                    SetDisk {
                        image,
                        index: index.saturating_sub(saves_up_to(index)),
                        label: label(image),
                    }
                })
                .collect(),
            saves: saves
                .iter()
                .enumerate()
                .map(|(n, &image)| SetDisk {
                    image,
                    index: n as u8,
                    label: label(image),
                })
                .collect(),
            total: total.map(|total| total.saturating_sub(saves_up_to(total))),
            playlist: None,
        }
    }

    /// The name of the set that starts with image `i`: its own (weak markers stay in the title),
    /// without the marker for a sequence of weak markers, the folder's when it says only "Disk 1".
    fn name_of(&self, i: usize, sequence: bool) -> ParsedName {
        let image = &self.images[i];
        let folder = match parent(&image.path) {
            "" => self.root.as_str(),
            folder => folder.rsplit('/').next().unwrap_or(folder),
        };
        if image.name.stem.is_empty() && !folder.is_empty() {
            FileName::parse(folder).name
        } else if sequence {
            FileName::parse(&image.name.stem).name
        } else {
            image.name.name.clone()
        }
    }

    /// True if an image is named only as a save disk: "Save.adf", "Save Disk.adf".
    fn is_bare_save(&self, i: usize) -> bool {
        const WORDS: [&str; 7] = [
            "save",
            "saves",
            "savegame",
            "savegames",
            "disk",
            "game",
            "spielstand",
        ];
        let title = TitleKey::of(&self.images[i].name.name.title);
        let words: Vec<&str> = title.full.split(' ').collect();
        words.iter().all(|w| WORDS.contains(w))
            && words.iter().any(|w| {
                matches!(
                    *w,
                    "save" | "saves" | "savegame" | "savegames" | "spielstand"
                )
            })
    }

    /// The group key of a stem in a folder: case-folded, '_', '-' and '.' as spaces.
    fn key(folder: &str, stem: &str) -> String {
        let stem = stem.to_lowercase().replace(['_', '-', '.'], " ");
        let words: Vec<&str> = stem.split_whitespace().collect();
        format!("{}/{}", folder.to_lowercase(), words.join(" "))
    }
}

#[cfg(test)]
mod tests {
    use arl_model::Year;

    use super::*;

    /// Groups the names, all not bootable, and gives each set as its disk names and save names.
    fn group(names: &[&str]) -> Vec<(Vec<String>, Vec<String>)> {
        let mut grouper = DiskGrouper::new("Root");
        names.iter().for_each(|name| grouper.add_image(name, false));
        sets_of(&grouper, names)
    }

    fn sets_of(grouper: &DiskGrouper, names: &[&str]) -> Vec<(Vec<String>, Vec<String>)> {
        let to_names =
            |disks: &[SetDisk]| disks.iter().map(|d| names[d.image].to_string()).collect();
        grouper
            .sets()
            .iter()
            .map(|set| (to_names(&set.disks), to_names(&set.saves)))
            .collect()
    }

    fn set(disks: &[&str], saves: &[&str]) -> (Vec<String>, Vec<String>) {
        let owned = |names: &[&str]| names.iter().map(|n| n.to_string()).collect();
        (owned(disks), owned(saves))
    }

    #[test]
    fn strong_markers_group() {
        let tosec = [
            "Lemmings (1991)(Psygnosis)(Disk 2 of 2).adf",
            "Lemmings (1991)(Psygnosis)(Disk 1 of 2).adf",
        ];
        assert_eq!(group(&tosec), [set(&[tosec[1], tosec[0]], &[])]);
        let mut grouper = DiskGrouper::new("Root");
        tosec.iter().for_each(|name| grouper.add_image(name, false));
        let sets = grouper.sets();
        assert_eq!(sets[0].name.title, "Lemmings");
        assert_eq!(sets[0].total, Some(2));
        assert_eq!(
            sets[0].disks.iter().map(|d| d.index).collect::<Vec<_>>(),
            [0, 1]
        );

        for names in [
            ["Game Disk1.adf", "Game Disk2.adf"],
            ["Game_Disk_1.adf", "Game-disk2.adf"],
            ["Game [Disk 1].adf", "Game (Disk 2).adf"],
            ["Game_d1.adf", "Game-D2.adf"],
            ["Game (Side A).adf", "Game (Side B).adf"],
        ] {
            assert_eq!(group(&names), [set(&names, &[])], "{names:?}");
        }
        // Strong markers group even when more than one disk boots.
        let mut grouper = DiskGrouper::new("Root");
        grouper.add_image("Game Disk1.adf", true);
        grouper.add_image("Game Disk2.adf", true);
        assert_eq!(grouper.sets().len(), 1);
    }

    #[test]
    fn weak_markers_group_only_as_a_sequence() {
        for names in [
            ["Game-1.adf", "Game-2.adf"],
            ["Game_a.adf", "Game_b.adf"],
            ["Game1.adf", "Game2.adf"],
        ] {
            assert_eq!(group(&names), [set(&names, &[])], "{names:?}");
        }
        let mut grouper = DiskGrouper::new("Root");
        grouper.add_image("Monkey1.adf", true);
        grouper.add_image("Monkey2.adf", false);
        assert_eq!(grouper.sets()[0].name.title, "Monkey");

        // Alone, with a gap, of mixed kinds, or several booting: single games.
        let singles = |names: &[&str]| names.iter().map(|n| set(&[n], &[])).collect::<Vec<_>>();
        assert_eq!(group(&["Turrican2.adf"]), singles(&["Turrican2.adf"]));
        assert_eq!(
            group(&["Game-1.adf", "Game-3.adf"]),
            singles(&["Game-1.adf", "Game-3.adf"])
        );
        assert_eq!(
            group(&["Game-1.adf", "Game_b.adf"]),
            singles(&["Game-1.adf", "Game_b.adf"])
        );
        let mut grouper = DiskGrouper::new("Root");
        let lotus = ["Lotus1.adf", "Lotus2.adf", "Lotus3.adf"];
        lotus.iter().for_each(|name| grouper.add_image(name, true));
        assert_eq!(sets_of(&grouper, &lotus), singles(&lotus));
        let titles: Vec<String> = grouper.sets().into_iter().map(|s| s.name.title).collect();
        assert_eq!(titles, ["Lotus 1", "Lotus 2", "Lotus 3"]);
    }

    #[test]
    fn names_without_markers_are_single_games() {
        let names = ["Elite.adf", "Lemmings.adf", "Lemmings2.adf", "Xenon 2.adf"];
        let sets = group(&names);
        assert_eq!(sets.len(), 4);
        assert!(
            sets.iter()
                .all(|(disks, saves)| disks.len() == 1 && saves.is_empty())
        );
    }

    #[test]
    fn save_disks_are_attached_not_numbered() {
        let tosec = [
            "Game (1990)(Pub)(Disk 1 of 3).adf",
            "Game (1990)(Pub)(Disk 2 of 3).adf",
            "Game (1990)(Pub)(Disk 3 of 3)(Save Disk).adf",
        ];
        assert_eq!(group(&tosec), [set(&tosec[..2], &tosec[2..])]);
        let mut grouper = DiskGrouper::new("Root");
        tosec.iter().for_each(|name| grouper.add_image(name, false));
        let sets = grouper.sets();
        assert_eq!(sets[0].total, Some(2), "the save disk does not count");
        assert_eq!(sets[0].saves[0].label.as_deref(), Some("Save Disk"));

        assert_eq!(
            group(&["Game.adf", "Game_save.adf"]),
            [set(&["Game.adf"], &["Game_save.adf"])]
        );
        assert_eq!(
            group(&["Game1.adf", "Game2.adf", "GameSave.adf"]),
            [set(&["Game1.adf", "Game2.adf"], &["GameSave.adf"])]
        );
        let crypt = [
            "Black Crypt/Black Crypt (Disk 1 of 2).adf",
            "Black Crypt/Black Crypt (Disk 2 of 2).adf",
            "Black Crypt/Save.adf",
        ];
        assert_eq!(group(&crypt), [set(&crypt[..2], &crypt[2..])]);
        // "Save" is a game of its own where the folder holds more than one other set.
        assert_eq!(group(&["Elite.adf", "Xenon.adf", "Save.adf"]).len(), 3);
        // A save disk without its game forms no set.
        assert!(group(&["Other_save.adf"]).is_empty());
    }

    #[test]
    fn different_dumps_are_kept_apart() {
        let names = [
            "Game (1990)(Pub)(Disk 1 of 2)[cr X].adf",
            "Game (1990)(Pub)(Disk 2 of 2)[cr X].adf",
            "Game (1990)(Pub)(Disk 1 of 2)[cr Y].adf",
            "Game (1990)(Pub)(Disk 2 of 2)[cr Y].adf",
            "Game (1990)(Pub)(Disk 1 of 2)[a].adf",
        ];
        assert_eq!(
            group(&names),
            [
                set(&names[4..], &[]),
                set(&names[..2], &[]),
                set(&names[2..4], &[]),
            ]
        );
        // Two copies of one disk under one name make two sets.
        let copies = ["Game Disk1.adf", "Game Disk1.dms", "Game Disk2.adf"];
        assert_eq!(
            group(&copies),
            [
                set(&["Game Disk1.adf", "Game Disk2.adf"], &[]),
                set(&["Game Disk1.dms"], &[])
            ]
        );
    }

    #[test]
    fn missing_disks_leave_a_gap() {
        let mut grouper = DiskGrouper::new("Root");
        grouper.add_image("Game (Disk 1 of 3).adf", false);
        grouper.add_image("Game (Disk 3 of 3).adf", false);
        let sets = grouper.sets();
        assert_eq!(sets.len(), 1);
        assert_eq!(
            sets[0].disks.iter().map(|d| d.index).collect::<Vec<_>>(),
            [0, 2]
        );
        assert_eq!(sets[0].total, Some(3));
    }

    #[test]
    fn folders_are_grouped_apart_and_name_their_sets() {
        let names = [
            "Speedball 2/Disk1.adf",
            "Speedball 2/Disk2.adf",
            "Other/Disk1.adf",
            "Disk1.adf",
            "Disk2.adf",
        ];
        let mut grouper = DiskGrouper::new("Xenon 2.zip");
        names.iter().for_each(|name| grouper.add_image(name, false));
        let sets = grouper.sets();
        let titles: Vec<&str> = sets.iter().map(|s| s.name.title.as_str()).collect();
        assert_eq!(titles, ["Xenon 2", "Other", "Speedball 2"]);
        assert_eq!(
            sets.iter().map(|s| s.disks.len()).collect::<Vec<_>>(),
            [2, 1, 2]
        );
    }

    #[test]
    fn playlists_override_names() {
        let names = [
            "Monkey Island/intro.adf",
            "Monkey Island/game.adf",
            "Monkey Island/data.adf",
            "Monkey Island/Elite.adf",
        ];
        let mut grouper = DiskGrouper::new("Root");
        names.iter().for_each(|name| grouper.add_image(name, false));
        grouper.add_playlist(
            "Monkey Island/Monkey Island.m3u",
            Playlist::parse(b"GAME.adf\nmissing.adf\ndata.adf\nintro.adf\n"),
        );
        let sets = grouper.sets();
        assert_eq!(
            sets_of(&grouper, &names),
            [
                set(&[names[3]], &[]),
                set(&[names[1], names[2], names[0]], &[]),
            ]
        );
        let playlist = sets.iter().find(|s| s.playlist == Some(0)).unwrap();
        assert_eq!(playlist.name.title, "Monkey Island");
        assert_eq!(
            playlist.disks.iter().map(|d| d.index).collect::<Vec<_>>(),
            [0, 1, 2]
        );

        // A playlist that lists no image is ignored; one in a folder lists from there.
        let mut grouper = DiskGrouper::new("Root");
        grouper.add_image("Game/disks/a.adf", false);
        grouper.add_image("Game/disks/b.adf", false);
        grouper.add_playlist(
            "Game/Game.m3u",
            Playlist::parse(b"disks/b.adf\ndisks/a.adf\n"),
        );
        grouper.add_playlist("Other.m3u", Playlist::parse(b"nothing.adf\n"));
        let sets = grouper.sets();
        assert_eq!(sets.len(), 1);
        assert_eq!(
            sets[0].disks.iter().map(|d| d.image).collect::<Vec<_>>(),
            [1, 0]
        );
    }

    #[test]
    fn archive_of_one_game_is_one_set() {
        // Both disks boot, so their names make two games; the archive's name makes them one.
        let mut grouper = DiskGrouper::new("Lotus.zip");
        grouper.add_image("Lotus1.adf", true);
        grouper.add_image("Lotus2.adf", true);
        assert_eq!(grouper.sets().len(), 2);
        let sets = grouper.archive_sets("Lotus.zip");
        assert_eq!(sets.len(), 1);
        let disks: Vec<(usize, u8)> = sets[0].disks.iter().map(|d| (d.image, d.index)).collect();
        assert_eq!(disks, [(0, 0), (1, 1)]);

        // Intro, data and save disks join the set: the intro first, data last.
        let names = [
            "data.adf",
            "Monkey Island Disk2.adf",
            "intro.adf",
            "Monkey Island Disk1.adf",
            "save.adf",
        ];
        let archive = "Monkey Island (1990)(Lucasfilm).zip";
        let mut grouper = DiskGrouper::new(archive);
        names.iter().for_each(|name| grouper.add_image(name, false));
        let sets = grouper.archive_sets(archive);
        assert_eq!(sets.len(), 1);
        let order: Vec<&str> = sets[0].disks.iter().map(|d| names[d.image]).collect();
        assert_eq!(order, [names[2], names[3], names[1], names[0]]);
        assert_eq!(
            sets[0].disks.iter().map(|d| d.index).collect::<Vec<_>>(),
            [0, 1, 2, 3]
        );
        assert_eq!(
            sets[0]
                .saves
                .iter()
                .map(|d| names[d.image])
                .collect::<Vec<_>>(),
            [names[4]]
        );
        // The archive's name, with what the disks' names add.
        assert_eq!(sets[0].name.title, "Monkey Island");
        assert_eq!(sets[0].name.year, Some(Year(1990)));
        let mut grouper = DiskGrouper::new("lemmings.zip");
        grouper.add_image("Lemmings (1991)(Psygnosis)(Disk 1 of 2).adf", true);
        grouper.add_image("Lemmings (1991)(Psygnosis)(Disk 2 of 2).adf", false);
        let sets = grouper.archive_sets("lemmings.zip");
        assert_eq!(
            (sets[0].name.title.as_str(), sets[0].name.year),
            ("lemmings", Some(Year(1991)))
        );
        assert_eq!(sets[0].total, Some(2));
        // A download name is not the game's.
        let sets = grouper.archive_sets("download_1234.zip");
        assert_eq!(sets[0].name.title, "Lemmings");
    }

    #[test]
    fn archive_of_several_games_keeps_its_sets() {
        let collection = ["Elite.adf", "Lemmings.adf", "Xenon 2.adf"];
        let mut grouper = DiskGrouper::new("Collection.zip");
        collection
            .iter()
            .for_each(|name| grouper.add_image(name, true));
        assert_eq!(grouper.archive_sets("Collection.zip").len(), 3);
        // More than five images of one stem.
        let mut grouper = DiskGrouper::new("Game.zip");
        (1..=6).for_each(|n| grouper.add_image(&format!("Game{n}.adf"), true));
        assert_eq!(grouper.archive_sets("Game.zip").len(), 6);
        // Two dumps of one game.
        let mut grouper = DiskGrouper::new("Game.zip");
        for dump in ["cr X", "cr Y"] {
            grouper.add_image(&format!("Game (Disk 1 of 2)[{dump}].adf"), true);
            grouper.add_image(&format!("Game (Disk 2 of 2)[{dump}].adf"), false);
        }
        assert_eq!(grouper.archive_sets("Game.zip").len(), 2);
    }
}
