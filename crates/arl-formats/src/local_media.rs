//! Pictures and texts that came with a game in its archive or folder: the cover, other pictures,
//! and texts about the game (`metadata.md` 5.2, 5.3).

use arl_model::{
    CoverKind, DocumentKind, Media, ParsedName, ScannedGame, TitleKey, WhdloadPacking,
};

use crate::recognise::{Claims, Listing, ListingEntry, parent};
use crate::{Encoding, FileName, FileType};

/// The pictures and texts of a listing that no recogniser claimed.
pub struct LocalMedia<'a> {
    listing: &'a Listing,
    /// Entries that are pictures, texts or PDF documents.
    files: Vec<usize>,
}

/// What shows that a text is about a game: its title in any spelling, its publisher, its year.
struct Mention {
    /// The words of the full and of the main title, as `TitleKey` writes them.
    titles: Vec<Vec<String>>,
    compact: String,
    publisher: Vec<String>,
    year: Option<String>,
}

impl<'a> LocalMedia<'a> {
    pub fn new(listing: &'a Listing, claims: &Claims) -> LocalMedia<'a> {
        let files = (0..listing.entries.len())
            .filter(|&i| !claims.is_claimed(i) && LocalMedia::is_media(&listing.entries[i]))
            .collect();
        LocalMedia { listing, files }
    }

    /// True for a picture, a text or a PDF document; not for the launcher's own Pegasus file or
    /// what a Mac adds to archives.
    pub fn is_media(entry: &ListingEntry) -> bool {
        let path = entry
            .file
            .inner
            .last()
            .map_or(entry.file.path.as_str(), String::as_str);
        let path = path.to_lowercase();
        let name = path.rsplit('/').next().unwrap_or(&path);
        let pdf = name.ends_with(".pdf") && entry.head.starts_with(b"%PDF");
        (matches!(entry.file_type, FileType::Picture | FileType::Text) || pdf)
            && name != "metadata.pegasus.txt"
            && !name.starts_with("._")
            && !path.contains("__macosx/")
    }

    /// Gives each game the pictures and texts that came with it: those in its WHDLoad folder,
    /// those next to its files (by name where several games share the folder), or any of a
    /// container that holds only this game.
    pub fn add_to(&self, games: &mut [ScannedGame]) {
        let listing = self.listing;
        // Where each game is: a folder that is all its own, or the folder its files are in.
        let homes: Vec<(String, bool)> = games
            .iter()
            .map(|game| {
                let place = listing.place(game.media.files()[0]);
                match &game.media {
                    _ if place.is_empty() => (String::new(), true),
                    Media::Whdload(p) if p.packed == WhdloadPacking::Folder => {
                        (place.to_string(), true)
                    }
                    _ => (parent(place).to_string(), false),
                }
            })
            .collect();
        let keys: Vec<String> = games
            .iter()
            .map(|game| TitleKey::of(&game.name.title).compact.to_string())
            .collect();

        let mut found: Vec<Vec<usize>> = vec![Vec::new(); games.len()];
        for &i in &self.files {
            let place = listing.place(&listing.entries[i].file);
            let inside = |home: &str| {
                home.is_empty() || place.starts_with(home) && place[home.len()..].starts_with('/')
            };
            let owner = (0..games.len())
                .filter(|&g| homes[g].1 && inside(&homes[g].0))
                .max_by_key(|&g| homes[g].0.len())
                .or_else(|| {
                    let near: Vec<usize> = (0..games.len())
                        .filter(|&g| !homes[g].1 && homes[g].0 == parent(place))
                        .collect();
                    if near.len() < 2 {
                        return near.first().copied();
                    }
                    // A file named like one of the games: "Lemmings.png" next to "Lemmings.adf".
                    let name = FileName::parse(place.rsplit('/').next().unwrap_or(place));
                    let key = TitleKey::of(&name.name.title).compact;
                    near.into_iter()
                        .filter(|&g| !keys[g].is_empty() && key.starts_with(keys[g].as_str()))
                        .max_by_key(|&g| keys[g].len())
                })
                .or_else(|| (listing.container.is_some() && games.len() == 1).then_some(0));
            if let Some(g) = owner {
                found[g].push(i);
            }
        }
        for (game, files) in games.iter_mut().zip(found) {
            self.add(game, &files);
        }
    }

    /// Adds to a game its texts about it, and its pictures with the best cover candidate first
    /// (`metadata.md` 5.3).
    fn add(&self, game: &mut ScannedGame, files: &[usize]) {
        const COVER: [&str; 5] = ["cover", "box", "front", "folder", "scan"];
        // Amiga screens, also doubled: pictures of these sizes are screenshots.
        const SCREENS: [(u32, u32); 10] = [
            (320, 200),
            (320, 256),
            (640, 200),
            (640, 256),
            (640, 400),
            (640, 512),
            (1280, 400),
            (1280, 512),
            (1280, 800),
            (1280, 1024),
        ];
        let mention = Mention::of(&game.name);
        let title = &mention.compact;
        // (entry, kind by name or size, score, pixels); no kind yet for cover candidates.
        let mut pictures: Vec<(usize, Option<CoverKind>, u32, u64)> = Vec::new();
        for &i in files {
            let entry = &self.listing.entries[i];
            let place = self.listing.place(&entry.file);
            let name = place.rsplit('/').next().unwrap_or(place);
            if entry.file_type != FileType::Picture {
                if let Some(kind) = mention.text_kind(name, entry) {
                    game.texts.push((kind, entry.file.clone()));
                }
                continue;
            }
            let size = LocalMedia::picture_size(&entry.head);
            if size.is_some_and(|(width, height)| width.min(height) < 200) {
                continue;
            }
            let (width, height) = size.unwrap_or((0, 0));
            let lower = name.to_lowercase();
            let stem = lower
                .rsplit_once('.')
                .map_or(lower.as_str(), |(stem, _)| stem);
            let has = |words: &[&str]| words.iter().any(|word| stem.contains(word));
            let named = has(&COVER);
            let kind = if has(&["back", "disk", "label", "cart"]) {
                Some(CoverKind::OtherImage)
            } else if has(&["screen", "shot", "snap", "title", "ingame"]) {
                Some(CoverKind::Screenshot)
            } else if named {
                None
            } else if width > height || SCREENS.contains(&(width, height)) {
                Some(CoverKind::Screenshot)
            } else {
                None
            };
            let portrait = width > 0 && height * 10 >= width * 11 && height * 10 <= width * 15;
            let titled = !title.is_empty() && TitleKey::of(stem).compact.contains(title.as_str());
            let common =
                entry.head.starts_with(b"\x89PNG") || entry.head.starts_with(&[0xFF, 0xD8]);
            let score = 8 * u32::from(named)
                + 4 * u32::from(portrait)
                + 2 * u32::from(titled)
                + u32::from(common);
            pictures.push((i, kind, score, u64::from(width) * u64::from(height)));
        }

        let candidates = pictures.iter().filter(|picture| picture.1.is_none());
        let largest = candidates.clone().map(|picture| picture.3).max();
        // Of equal scores the first: `max_by_key` gives the last.
        let cover = candidates
            .rev()
            .max_by_key(|picture| picture.2 + 2 * u32::from(Some(picture.3) == largest))
            .map(|picture| picture.0);
        let file = |i: usize| self.listing.entries[i].file.clone();
        game.images = cover
            .map(|i| (CoverKind::BoxFront, file(i)))
            .into_iter()
            .chain(
                pictures
                    .iter()
                    .filter(|picture| Some(picture.0) != cover)
                    .map(|picture| (picture.1.unwrap_or(CoverKind::OtherImage), file(picture.0))),
            )
            .collect();
    }

    /// Width and height from the start of a PNG, GIF, JPEG or IFF ILBM picture.
    fn picture_size(head: &[u8]) -> Option<(u32, u32)> {
        let be16 = |at: usize| {
            Some(u32::from(u16::from_be_bytes(
                head.get(at..at + 2)?.try_into().ok()?,
            )))
        };
        let be32 = |at: usize| Some(u32::from_be_bytes(head.get(at..at + 4)?.try_into().ok()?));
        let le16 = |at: usize| {
            Some(u32::from(u16::from_le_bytes(
                head.get(at..at + 2)?.try_into().ok()?,
            )))
        };
        if head.starts_with(b"\x89PNG") {
            return Some((be32(16)?, be32(20)?));
        }
        if head.starts_with(b"GIF8") {
            return Some((le16(6)?, le16(8)?));
        }
        if head.starts_with(b"FORM") {
            // Chunks after "FORM", size, "ILBM": id, size, data padded to even length.
            let mut at = 12;
            while let Some(id) = head.get(at..at + 4) {
                if id == b"BMHD" {
                    return Some((be16(at + 8)?, be16(at + 10)?));
                }
                let size = be32(at + 4)? as usize;
                at += 8 + size + (size & 1);
            }
            return None;
        }
        if head.starts_with(&[0xFF, 0xD8]) {
            // Markers FF xx: SOF0–SOF15 (but DHT C4, JPG C8, DAC CC) hold height and width;
            // RST, SOI, EOI and TEM have no length.
            let mut at = 2;
            loop {
                if *head.get(at)? != 0xFF {
                    return None;
                }
                match *head.get(at + 1)? {
                    0xFF => at += 1,
                    0xD0..=0xD9 | 0x01 => at += 2,
                    0xC0..=0xCF if !matches!(head[at + 1], 0xC4 | 0xC8 | 0xCC) => {
                        return Some((be16(at + 7)?, be16(at + 5)?));
                    }
                    _ => at += 2 + be16(at + 2)? as usize,
                }
            }
        }
        None
    }
}

impl Mention {
    fn of(name: &ParsedName) -> Mention {
        let words = |text: &str| -> Vec<String> {
            text.split(' ')
                .filter(|w| !w.is_empty())
                .map(str::to_string)
                .collect()
        };
        let key = TitleKey::of(&name.title);
        let mut titles = vec![words(&key.full)];
        if key.main != key.full {
            titles.push(words(&key.main));
        }
        titles.retain(|title| !title.is_empty());
        Mention {
            titles,
            compact: key.compact.to_string(),
            publisher: name
                .publisher
                .as_deref()
                .map_or(Vec::new(), |publisher| words(&TitleKey::of(publisher).full)),
            year: name.year.map(|year| year.0.to_string()),
        }
    }

    /// The kind of a text named `name` about the game, or none for a text that is not
    /// (`metadata.md` 5.2). A PDF is taken as the manual.
    fn text_kind(&self, name: &str, entry: &ListingEntry) -> Option<DocumentKind> {
        const SKIPPED: [&str; 7] = [
            "bbs",
            "cracktro",
            "greetings",
            "download",
            "www",
            "licen",
            "copying",
        ];
        const NOISE: [&str; 6] = ["sysop", "node", "call", "courier", "greets", "members"];
        const INSTRUCTIONS: [&str; 5] = ["keys", "controls", "load", "level", "whdload"];
        const MANUAL: [&str; 4] = ["manual", "anleitung", "handbuch", "manuel"];
        let name = name.to_lowercase();
        let size = entry.file.size;
        if name == "file_id.diz" || SKIPPED.iter().any(|skipped| name.contains(skipped)) {
            return None;
        }
        if entry.file_type != FileType::Text {
            return Some(DocumentKind::Manual);
        }
        if !(100..=256 * 1024).contains(&size) {
            return None;
        }

        let text = Encoding::of(&entry.head).decode(&entry.head);
        let words = Mention::words(&text);
        let found = |sequence: &[String]| {
            !sequence.is_empty()
                && words.windows(sequence.len()).any(|window| {
                    window
                        .iter()
                        .zip(sequence)
                        .all(|(a, b)| Mention::close(a, b))
                })
        };
        // Also written in one or split otherwise: "SPEEDBALL2", "SpeedBall 2".
        let title = self.titles.iter().any(|title| found(title))
            || (1..=4).any(|n| {
                words
                    .windows(n)
                    .any(|run| Mention::close(&run.concat(), &self.compact))
            });
        let year = self.year.as_ref().is_some_and(|year| words.contains(year));
        // Scene texts: ASCII art, greetings, boards to call.
        let lines: Vec<&str> = text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect();
        let art = lines
            .iter()
            .filter(|line| {
                let letters = line.chars().filter(|c| c.is_alphanumeric()).count();
                line.chars()
                    .filter(|c| !c.is_alphanumeric() && !c.is_whitespace())
                    .count()
                    > letters
            })
            .count();
        let phrases = ["supplied", "cracked"]
            .iter()
            .filter(|first| {
                words
                    .windows(2)
                    .any(|pair| pair[0] == **first && pair[1] == "by")
            })
            .count();
        let noise = NOISE
            .iter()
            .filter(|noise| words.iter().any(|w| w == *noise))
            .count()
            + phrases
            + usize::from(art * 10 > lines.len() * 3);
        let score = 3 * i32::from(title) + i32::from(found(&self.publisher)) + i32::from(year)
            - noise.min(4) as i32;
        // An NFO is mostly a scene text: it needs more than the title.
        if score < if name.ends_with(".nfo") { 4 } else { 3 } {
            return None;
        }
        Some(if MANUAL.iter().any(|manual| name.contains(manual)) {
            DocumentKind::Manual
        } else if size > 2048
            || INSTRUCTIONS
                .iter()
                .any(|word| words.iter().any(|w| w == word))
        {
            DocumentKind::Instructions
        } else {
            DocumentKind::Readme
        })
    }

    /// The words of a text as `TitleKey` writes them: folded, numbers as digits, CamelCase and
    /// letters and digits apart.
    fn words(text: &str) -> Vec<String> {
        text.split(|c: char| !c.is_alphanumeric() && !matches!(c, '\'' | '’'))
            .filter(|word| word.chars().any(char::is_alphanumeric))
            .flat_map(|word| {
                let key = TitleKey::of(word).full;
                key.split(' ')
                    .filter(|w| !w.is_empty())
                    .map(str::to_string)
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    /// Equal, or one edit apart for words of 5 letters or more.
    fn close(a: &str, b: &str) -> bool {
        if a == b {
            return true;
        }
        let a: Vec<char> = a.chars().collect();
        let b: Vec<char> = b.chars().collect();
        let (short, long) = (a.len().min(b.len()), a.len().max(b.len()));
        if short < 5 || long - short > 1 {
            return false;
        }
        let prefix = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
        let suffix = a
            .iter()
            .rev()
            .zip(b.iter().rev())
            .take_while(|(x, y)| x == y)
            .count();
        long - (prefix + suffix).min(short) <= 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recognise::tests::{SPEEDBALL, entry, folder, jpeg, png};

    fn speedball() -> Mention {
        Mention::of(&FileName::parse("Speedball 2 (1990)(Image Works).adf").name)
    }

    fn kind(mention: &Mention, name: &str, text: &str) -> Option<DocumentKind> {
        mention.text_kind(name, &entry(name, text.as_bytes()))
    }

    #[test]
    fn texts_about_the_game_are_kept() {
        let mention = speedball();
        assert_eq!(
            kind(&mention, "readme.txt", SPEEDBALL),
            Some(DocumentKind::Readme)
        );
        // Any spelling of the title: numbers, case, one letter off, CamelCase, no spaces.
        for title in ["SPEEDBALL II", "Speedbal 2", "SpeedBall2", "speedball-2"] {
            let text = format!(
                "{title}\n\nThe future sport classic: lead your team from the bottom of the \
                 league to the top of it.\n"
            );
            assert_eq!(
                kind(&mention, "Info", &text),
                Some(DocumentKind::Readme),
                "{title}"
            );
        }
        // A main title alone names the game too.
        let turrican = Mention::of(&FileName::parse("Turrican II - The Final Fight.adf").name);
        let text = "Turrican 2 is a run and gun game for the Amiga, with five large worlds full \
            of enemies to fight through.";
        assert_eq!(
            kind(&turrican, "about.txt", text),
            Some(DocumentKind::Readme)
        );
        // Long texts and texts about keys are instructions; manuals by their name.
        let long = format!("{SPEEDBALL}{}", "Pass the ball and score. ".repeat(100));
        assert_eq!(
            kind(&mention, "readme.txt", &long),
            Some(DocumentKind::Instructions)
        );
        let keys = format!("{SPEEDBALL}Keys: P pauses the game.\n");
        assert_eq!(
            kind(&mention, "readme.txt", &keys),
            Some(DocumentKind::Instructions)
        );
        assert_eq!(
            kind(&mention, "Manual.txt", SPEEDBALL),
            Some(DocumentKind::Manual)
        );
        let pdf = entry("Speedball 2 Manual.pdf", b"%PDF-1.4\n");
        assert_eq!(
            mention.text_kind("Speedball 2 Manual.pdf", &pdf),
            Some(DocumentKind::Manual)
        );
    }

    #[test]
    fn texts_not_about_the_game_are_skipped() {
        let mention = speedball();
        let lemmings = "Lemmings\n\nGuide the lemmings past traps and cliffs to the exit. Give \
            each one a job: digger, builder or climber.\n";
        assert_eq!(kind(&mention, "other.txt", lemmings), None, "another game");
        assert_eq!(
            kind(&mention, "file_id.diz", SPEEDBALL),
            None,
            "generic name"
        );
        for name in [
            "BBS.txt",
            "Download more.txt",
            "www.example.txt",
            "LICENSE.txt",
        ] {
            assert_eq!(kind(&mention, name, SPEEDBALL), None, "{name}");
        }
        assert_eq!(
            kind(&mention, "short.txt", "Speedball 2"),
            None,
            "too short"
        );
        // A scene text names the game but is about the group.
        let scene = "PARADOX PRESENTS: SPEEDBALL 2 (1990)\n\ncracked by Snoopy, supplied by Mr. X\n\
            greets to all members, call our board, node 2, sysop Hacker\n";
        assert_eq!(kind(&mention, "readme.txt", scene), None);
        // An NFO needs more than the title; with year and publisher and no scene words it counts.
        let nfo = "Speedball 2 - Brutal Deluxe\n\nThe future sport classic: lead your team from \
            the bottom of the league to the top.\n";
        assert_eq!(kind(&mention, "game.nfo", nfo), None);
        let strong = format!("{nfo}Image Works, 1990.\n");
        assert_eq!(
            kind(&mention, "game.nfo", &strong),
            Some(DocumentKind::Readme)
        );
        // Mostly ASCII art with greetings.
        let art = "/\\/\\/\\/\\/\\/\\\n|##| SPEEDBALL 2 |##|\n\\/\\/\\/\\/\\/\\/\n#=#=#=#=#=#=#=#\n\
            ~~~~~~~~~~~~~~~\n greets to everybody who knows us \n";
        assert_eq!(kind(&mention, "intro.txt", art), None);
    }

    #[test]
    fn words_and_close_spellings() {
        assert_eq!(
            Mention::words("Turrican II, TURRICAN2 & Zak McKracken"),
            ["turrican", "2", "turrican", "2", "zak", "mc", "kracken"]
        );
        assert!(Mention::close("lemmings", "lemings"));
        assert!(Mention::close("lemmings", "lemnings"));
        assert!(!Mention::close("lemmings", "lemmigns"));
        assert!(
            !Mention::close("lotus", "lots"),
            "short words must be equal"
        );
        assert!(Mention::close("elite", "elites"));
        assert!(
            !Mention::close("elite", "elitess"),
            "lengths differ by one letter at most"
        );
        let year = Mention::of(&FileName::parse("Elite (1988)(Firebird).adf").name);
        assert_eq!(year.year.as_deref(), Some("1988"));
        assert_eq!(year.publisher, ["firebird"]);
    }

    #[test]
    fn picture_sizes_from_headers() {
        assert_eq!(LocalMedia::picture_size(&png(640, 512)), Some((640, 512)));
        assert_eq!(LocalMedia::picture_size(&jpeg(300, 400)), Some((300, 400)));
        let mut gif = b"GIF89a".to_vec();
        gif.extend([0x40, 0x01, 0xC8, 0x00, 0, 0, 0]);
        assert_eq!(LocalMedia::picture_size(&gif), Some((320, 200)));
        let mut iff = b"FORM\0\0\0\x40ILBMANNO\0\0\0\x03abc\0BMHD\0\0\0\x14".to_vec();
        iff.extend([0x01, 0x40, 0x01, 0x00]);
        assert_eq!(LocalMedia::picture_size(&iff), Some((320, 256)));
        // A JPEG whose frame header lies beyond the head has no known size.
        let mut exif = vec![0xFF, 0xD8, 0xFF, 0xE1, 0x7F, 0xFF];
        exif.resize(4000, 0);
        assert_eq!(LocalMedia::picture_size(&exif), None);
        assert_eq!(LocalMedia::picture_size(b"RIFF\0\0\0\0WEBP"), None);
    }

    #[test]
    fn cover_is_chosen_by_name_shape_and_size() {
        let images = |files: &[(&str, Vec<u8>)]| {
            let mut all: Vec<(&str, &[u8])> = vec![("Game.adf", &[0; 901_120])];
            all.extend(files.iter().map(|(name, data)| (*name, &data[..])));
            let games = folder("Game", &all).games();
            games[0]
                .images
                .iter()
                .map(|(kind, file)| (*kind, file.path.name().to_string()))
                .collect::<Vec<_>>()
        };
        use CoverKind::*;
        let named = images(&[
            ("a.png", png(300, 420)),
            ("Back.jpg", jpeg(300, 420)),
            ("Front.jpg", jpeg(300, 420)),
            ("Disk label.png", png(400, 300)),
            ("Title screen.png", png(400, 300)),
        ]);
        assert_eq!(named[0], (BoxFront, "Front.jpg".into()));
        assert!(named.contains(&(OtherImage, "a.png".into())));
        assert!(named.contains(&(OtherImage, "Back.jpg".into())));
        assert!(named.contains(&(OtherImage, "Disk label.png".into())));
        assert!(named.contains(&(Screenshot, "Title screen.png".into())));
        // Without names: a portrait picture, not an Amiga screen; small pictures are left out.
        let unnamed = images(&[
            ("1.png", png(640, 512)),
            ("2.png", png(600, 600)),
            ("3.png", png(400, 520)),
            ("4.png", png(100, 150)),
        ]);
        assert_eq!(
            unnamed,
            [
                (BoxFront, "3.png".into()),
                (Screenshot, "1.png".into()),
                (OtherImage, "2.png".into()),
            ]
        );
        // One landscape picture is a screenshot, not a cover.
        assert_eq!(
            images(&[("pic.png", png(800, 600))]),
            [(Screenshot, "pic.png".into())]
        );
    }
}
