//! File names (TOSEC, No-Intro, WHDLoad archive names) into a `ParsedName` and a disk marker,
//! with string functions only (`formats-and-storage.md` 2.1, `metadata.md` 2.3).

use arl_model::{Chipset, Language, ParsedName, VideoStandard, Year};

/// What a file's name says: the game's name and which disk of a set the file is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileName {
    /// The title keeps weak disk markers (`Number`, `Letter`, `Glued`), as single games are named
    /// like that too: "Lotus 3", "Turrican2".
    pub name: ParsedName,
    /// The name without extension, disk marker, media label and save marker: the files of one set
    /// share it, dumps with other flags do not. Empty when the name is only a marker ("Disk1").
    pub stem: String,
    pub disk: Option<DiskMarker>,
    /// The TOSEC media label: "Save Disk", "Program", "Data".
    pub label: Option<String>,
    /// The name marks a save disk: "(Save Disk)", "Game_save".
    pub save: bool,
}

/// Which disk of a set a name says a file is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DiskMarker {
    /// As written, letters counted from 1: "Disk 2", "Side B" and "_b" are 2.
    pub number: u8,
    /// "Disk 1 of 3" says 3.
    pub total: Option<u8>,
    pub kind: MarkerKind,
}

/// How a disk marker is written, strongest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum MarkerKind {
    /// A word and a number or letter: "(Disk 1 of 2)", "(Side A)", " Disk1", "_Disk_2", "[Disk 1]".
    Word,
    /// "_d1", "-D2", " dsk1".
    Short,
    /// A number after a separator: "-1", "_2", " 3".
    Number,
    /// A letter A–H after a separator or glued in CamelCase: "_a", "-b", "GameA".
    Letter,
    /// Digits glued to the name: "Game1"; mostly part of the title ("Turrican2").
    Glued,
}

/// What one `(…)` field or one flag token of a WHDLoad name is.
enum Field {
    /// Taken into the name; the field stays in the stem.
    Name,
    /// A disk marker, media label or save marker; the field leaves the stem.
    Disk,
    Unknown,
}

impl FileName {
    /// Parses a file name with its extension, or a folder name.
    pub fn parse(file_name: &str) -> FileName {
        let base = FileName::without_extension(file_name);
        let mut parsed = FileName::default();
        let mut country = Vec::new();

        // The title part, then the fields "(…)" and "[…]", maybe with spaces between them.
        let title_end = base.find(['(', '[']).unwrap_or(base.len());
        let mut fields = Vec::new();
        let mut at = title_end;
        while let Some(open) = base[at..].find(['(', '[']).map(|i| at + i) {
            let mut depth = 0;
            let close = base[open..]
                .char_indices()
                .find(|&(_, c)| {
                    depth += match c {
                        '(' | '[' => 1,
                        ')' | ']' => -1,
                        _ => 0,
                    };
                    depth == 0
                })
                .map_or(base.len(), |(i, _)| open + i);
            let end = (close + 1).min(base.len());
            fields.push((open..end, base[open + 1..close].trim()));
            at = end;
        }

        // TOSEC: the first "(…)" after an optional "(demo)" is the date, the next the publisher.
        let parens: Vec<usize> = (0..fields.len())
            .filter(|&i| base[fields[i].0.start..].starts_with('('))
            .collect();
        let demo_first = parens
            .first()
            .is_some_and(|&i| fields[i].1.to_ascii_lowercase().starts_with("demo"));
        let date = parens
            .get(usize::from(demo_first))
            .copied()
            .filter(|&i| FileName::is_date(fields[i].1));
        let publisher = date.and_then(|date| parens.iter().copied().find(|&i| i > date));

        let mut dropped = Vec::new();
        for (i, (range, content)) in fields.iter().enumerate() {
            let content = *content;
            let lower = content.to_ascii_lowercase();
            if Some(i) == date {
                parsed.name.year = content.get(..4).and_then(|y| y.parse().ok()).map(Year);
            } else if Some(i) == publisher {
                parsed.name.publisher = Some(content.to_string()).filter(|p| p != "-");
            } else if base[range.start..].starts_with('[') {
                // Dump flags as written: "[cr PDX]", "[a2]", "[!]"; "[tr de]" is a translation.
                match DiskMarker::field(&lower).filter(|_| parsed.disk.is_none()) {
                    Some(marker) => {
                        parsed.disk = Some(marker);
                        dropped.push(range.clone());
                    }
                    None => {
                        let translation = lower.strip_prefix("tr ").and_then(|l| l.get(..2));
                        let language = translation.and_then(Language::parse);
                        FileName::add_language(&mut parsed.name.languages, language);
                        parsed.name.flags.push(content.to_string());
                    }
                }
            } else {
                match parsed.add_field(content, &mut country) {
                    Field::Name => {}
                    Field::Disk => dropped.push(range.clone()),
                    // TOSEC: the media label is the last "(…)" field.
                    Field::Unknown if parens.last() == Some(&i) => {
                        parsed.label = Some(content.to_string());
                        dropped.push(range.clone());
                    }
                    Field::Unknown => parsed.name.flags.push(content.to_string()),
                }
            }
        }

        // The title part: WHDLoad names carry a version and flags ("Agony_v2.1_0960"), TOSEC
        // titles a version ("Deluxe Paint IV v4.5"), plain names a save or disk marker.
        let head = base[..title_end].trim();
        let version = head.char_indices().find(|&(i, c)| {
            i > 0
                && matches!(c, 'v' | 'V')
                && matches!(head.as_bytes()[i - 1], b' ' | b'_')
                && head.as_bytes().get(i + 1).is_some_and(u8::is_ascii_digit)
        });
        let mut title = head;
        let mut stem_head = head;
        if let Some((i, _)) = version {
            title = &head[..i - 1];
            let mut tokens = head[i + 1..].split(['_', ' ']).filter(|t| !t.is_empty());
            parsed.name.version = tokens.next().map(str::to_string);
            for token in tokens {
                if let Field::Unknown = parsed.add_field(token, &mut country) {
                    parsed.name.flags.push(token.to_string());
                }
            }
        } else if parens.is_empty() && parsed.disk.is_none() {
            let lower = head.to_ascii_lowercase();
            let save = [
                "savedisk",
                "save disk",
                "save_disk",
                "save-disk",
                "saves",
                "save",
            ]
            .iter()
            .find_map(|word| lower.strip_suffix(word))
            .filter(|before| {
                let camel = head.as_bytes()[before.len()].is_ascii_uppercase()
                    && head[..before.len()].ends_with(|c: char| c.is_ascii_lowercase());
                camel || before.ends_with([' ', '_', '-'])
            })
            .map(|before| head[..before.len()].trim_end_matches([' ', '_', '-']))
            .filter(|before| before.contains(char::is_alphanumeric));
            if let Some(before) = save {
                parsed.save = true;
                title = before;
                stem_head = before;
            } else if let Some((marker, end)) = DiskMarker::suffix(head) {
                parsed.disk = Some(marker);
                stem_head = &head[..end];
                if marker.kind <= MarkerKind::Short {
                    title = stem_head;
                }
            }
        }
        if parsed.name.languages.is_empty() {
            parsed.name.languages = country;
        }

        // The stem: the name without what was taken out, spaces collapsed.
        let mut stem = stem_head.trim_end_matches([' ', '_', '-']).to_string() + " ";
        let mut from = title_end;
        for range in &dropped {
            stem.push_str(&base[from..range.start]);
            from = range.end;
        }
        stem.push_str(&base[from..]);
        parsed.stem = stem.split_whitespace().collect::<Vec<_>>().join(" ");

        // The title as people write it: "Turrican2" → "Turrican 2", "Kyrandia, The" → "The …".
        let title = title.trim_end_matches([' ', '_', '-']);
        let words: Vec<String> = if fields.is_empty() && !head.contains(' ') {
            title.split('_').map(FileName::spaced).collect()
        } else {
            title.split(['_', ' ']).map(str::to_string).collect()
        };
        let words: Vec<&str> = words
            .iter()
            .map(String::as_str)
            .filter(|w| !w.is_empty())
            .collect();
        let title = words.join(" ");
        parsed.name.title = if title.is_empty() {
            base.trim().to_string()
        } else {
            FileName::article_first(&title).unwrap_or(title)
        };
        parsed
    }

    /// Takes in one "(…)" field of a TOSEC or No-Intro name, or one flag token of a WHDLoad name,
    /// and says what it was.
    fn add_field(&mut self, content: &str, country: &mut Vec<Language>) -> Field {
        const COPYRIGHT: [&str; 8] = ["PD", "SW", "SW-R", "FW", "GW", "CW", "CW-R", "LW"];
        const STATUS: [&str; 5] = ["alpha", "beta", "preview", "pre-release", "proto"];
        let lower = content.to_ascii_lowercase();
        let parts: Vec<&str> = content.split(['-', ',']).map(str::trim).collect();
        let letters = parts
            .iter()
            .all(|part| part.len() == 2 && part.bytes().all(|b| b.is_ascii_alphabetic()));
        let countries: Option<Vec<&Country>> = parts
            .iter()
            .map(|part| {
                Country::ALL
                    .iter()
                    .find(|c| c.code == *part || c.name == *part)
            })
            .collect();
        let chipsets: Option<Vec<Option<Chipset>>> =
            parts.iter().map(|part| FileName::chipset(part)).collect();
        let name = &mut self.name;

        if let Some(marker) = DiskMarker::field(&lower).filter(|_| self.disk.is_none()) {
            self.disk = Some(marker);
            return Field::Disk;
        }
        if lower.contains("save") {
            self.save = true;
            self.label = Some(content.to_string());
            return Field::Disk;
        }
        if lower == "demo" || lower.starts_with("demo-") || lower.starts_with("demo ") {
            name.demo = true;
        } else if let Some(version) = content
            .strip_prefix(['v', 'V'])
            .filter(|v| v.starts_with(|c: char| c.is_ascii_digit()))
            .or_else(|| content.starts_with("Rev ").then_some(content))
        {
            name.version = Some(version.to_string());
        } else if let Some(chipsets) = chipsets {
            name.chipset = name.chipset.or(chipsets[0]);
            // A CD32 or CDTV release or slave is a variant of its own.
            if matches!(content, "CD32" | "CDTV") {
                name.flags.push(content.to_string());
            }
        } else if parts
            .iter()
            .all(|part| matches!(*part, "PAL" | "NTSC" | "PAL60"))
        {
            name.video = match content {
                "PAL" => Some(VideoStandard::Pal),
                "NTSC" => Some(VideoStandard::Ntsc),
                _ => None,
            };
        } else if COPYRIGHT.contains(&content) || STATUS.iter().any(|s| lower.starts_with(s)) {
            name.flags.push(content.to_string());
        } else if let Some(countries) =
            countries.filter(|_| !letters || content == content.to_ascii_uppercase())
        {
            // TOSEC countries "(DE)", "(DE-FR)", No-Intro regions "(Germany)", "(USA, Europe)":
            // their language counts unless a language is given.
            for found in countries {
                FileName::add_language(country, found.language.and_then(Language::parse));
            }
        } else if letters && content != content.to_ascii_uppercase() {
            // TOSEC "(en-de)", No-Intro "(En,Fr,De)", WHDLoad "De"; WHDLoad also writes some
            // countries for their language: "Dk", "Cz", "Se".
            for part in parts {
                let found = Country::ALL
                    .iter()
                    .find(|c| c.code.eq_ignore_ascii_case(part));
                let language = match found.and_then(|c| c.language) {
                    Some(language) if part.starts_with(|c: char| c.is_ascii_uppercase()) => {
                        language
                    }
                    _ => part,
                };
                FileName::add_language(&mut name.languages, Language::parse(language));
            }
        } else if lower.len() == 2 && lower.starts_with('m') && lower.as_bytes()[1].is_ascii_digit()
        {
            // TOSEC "(M3)": three languages, not named.
        } else {
            return Field::Unknown;
        }
        Field::Name
    }

    fn add_language(languages: &mut Vec<Language>, language: Option<Language>) {
        if let Some(language) = language.filter(|l| !languages.contains(l)) {
            languages.push(language);
        }
    }

    /// The chipset of an Amiga model or chipset name; `Some(None)` for a model without one.
    fn chipset(part: &str) -> Option<Option<Chipset>> {
        Some(match part {
            "OCS" | "A500" | "A1000" | "A2000" | "A2500" | "CDTV" => Some(Chipset::Ocs),
            "ECS" | "A500+" | "A600" | "A600HD" | "A3000" | "A3000UX" => Some(Chipset::Ecs),
            "AGA" | "A1200" | "A4000" | "A4000T" | "CD32" => Some(Chipset::Aga),
            "A570" | "A2024" => None,
            _ => return None,
        })
    }

    /// A TOSEC date: "1991", "1991-05-12", "199x", "19xx".
    fn is_date(content: &str) -> bool {
        let date = content.as_bytes();
        date.len() >= 4
            && (date.starts_with(b"19") || date.starts_with(b"20"))
            && date[2..4]
                .iter()
                .all(|b| b.is_ascii_digit() || matches!(b, b'x' | b'X'))
            && date.get(4).is_none_or(|&b| b == b'-')
    }

    /// The name without its extension: "Game.adf" → "Game", "Game.adf.gz" → "Game". An
    /// extension has 1–4 letters or digits, at least one letter, all in one case ("Mr.Heli"
    /// has none).
    fn without_extension(name: &str) -> &str {
        fn split(name: &str) -> Option<(&str, &str)> {
            name.rsplit_once('.').filter(|(base, ext)| {
                !base.is_empty()
                    && (1..=4).contains(&ext.len())
                    && ext.bytes().all(|b| b.is_ascii_alphanumeric())
                    && ext.bytes().any(|b| b.is_ascii_alphabetic())
                    && (*ext == ext.to_ascii_lowercase() || *ext == ext.to_ascii_uppercase())
            })
        }
        match split(name) {
            Some((base, ext))
                if ext.eq_ignore_ascii_case("gz") || ext.eq_ignore_ascii_case("xz") =>
            {
                split(base).map_or(base, |(base, _)| base)
            }
            Some((base, _)) => base,
            None => name,
        }
    }

    /// A word written without spaces, with spaces between its parts: "BubbleBobble" →
    /// "Bubble Bobble", "Turrican2" → "Turrican 2", "3DPool" → "3D Pool", "ZakMcKracken" →
    /// "Zak McKracken"; "SWIV" and "F15" stay.
    fn spaced(word: &str) -> String {
        let chars: Vec<char> = word.chars().collect();
        let mut spaced = String::with_capacity(word.len() + 4);
        for (i, &c) in chars.iter().enumerate() {
            let before = if i > 0 { chars[i - 1] } else { ' ' };
            let next_lower = chars.get(i + 1).is_some_and(|c| c.is_lowercase());
            let mc = spaced == "Mc" || spaced.ends_with(" Mc");
            let border = before.is_lowercase() && c.is_uppercase() && !mc
                || before.is_uppercase() && c.is_uppercase() && next_lower
                || before.is_lowercase() && c.is_ascii_digit()
                || before.is_ascii_digit() && c.is_uppercase() && next_lower;
            if border {
                spaced.push(' ');
            }
            spaced.push(c);
        }
        spaced
    }

    /// "Legend of Kyrandia, The" → "The Legend of Kyrandia" (also before a " - " subtitle).
    fn article_first(title: &str) -> Option<String> {
        const ARTICLES: [&str; 9] = ["The", "A", "An", "Der", "Die", "Das", "Le", "La", "Les"];
        let main = title.split(" - ").next().unwrap_or(title);
        let (words, article) = main.rsplit_once(", ")?;
        let article = ARTICLES.iter().find(|a| a.eq_ignore_ascii_case(article))?;
        Some(format!("{article} {words}{}", &title[main.len()..]))
    }
}

impl DiskMarker {
    /// A media field of TOSEC or No-Intro, lower case: "disk 1 of 2", "disk b", "side a".
    fn field(lower: &str) -> Option<DiskMarker> {
        ["disk", "disc", "side"].iter().find_map(|word| {
            let (number, total) = DiskMarker::position(lower.strip_prefix(word)?)?;
            Some(DiskMarker {
                number,
                total,
                kind: MarkerKind::Word,
            })
        })
    }

    /// The number or letter after a marker word, and the total: " 1 of 3", "_2", "B".
    fn position(rest: &str) -> Option<(u8, Option<u8>)> {
        const SEPARATORS: [char; 3] = [' ', '_', '-'];
        let rest = rest.trim_start_matches(SEPARATORS);
        let (position, total) = match rest.split_once("of") {
            Some((position, total)) => (
                position.trim_end_matches(SEPARATORS),
                Some(total.trim_start_matches(SEPARATORS)),
            ),
            None => (rest, None),
        };
        let number = match position.as_bytes() {
            [letter] if letter.is_ascii_alphabetic() => letter.to_ascii_lowercase() - b'a' + 1,
            [b'0'..=b'9'] | [b'0'..=b'9', b'0'..=b'9'] => position.parse().ok()?,
            _ => return None,
        };
        let total = match total {
            Some(total) if (1..=2).contains(&total.len()) => Some(total.parse().ok()?),
            Some(_) => return None,
            None => None,
        };
        Some((number, total))
    }

    /// A marker at the end of a plain name, and where the stem before it ends: "Game_Disk_2",
    /// "Game_d1", "Game-1", "Game_a", "GameA", "Game1".
    fn suffix(text: &str) -> Option<(DiskMarker, usize)> {
        let bytes = text.as_bytes();
        let lower = text.to_ascii_lowercase();
        let separator = |at: usize| at > 0 && matches!(bytes[at - 1], b' ' | b'_' | b'-');
        let camel = |at: usize| {
            at > 0 && bytes[at].is_ascii_uppercase() && bytes[at - 1].is_ascii_lowercase()
        };
        let found = |number, kind, end: usize| {
            let marker = DiskMarker {
                number,
                total: None,
                kind,
            };
            text[..end]
                .contains(char::is_alphanumeric)
                .then_some((marker, end))
        };

        // A word marker may be the whole name ("Disk1"): the folder names that set.
        for word in ["disk", "disc", "side"] {
            for (at, _) in lower.rmatch_indices(word) {
                if !(at == 0 || separator(at) || camel(at)) {
                    continue;
                }
                if let Some((number, total)) = DiskMarker::position(&lower[at + word.len()..]) {
                    let kind = MarkerKind::Word;
                    let end = if separator(at) { at - 1 } else { at };
                    return Some((
                        DiskMarker {
                            number,
                            total,
                            kind,
                        },
                        end,
                    ));
                }
            }
        }

        let digits = bytes
            .iter()
            .rev()
            .take_while(|b| b.is_ascii_digit())
            .count();
        let at = bytes.len() - digits;
        if (1..=2).contains(&digits) {
            let number = text[at..].parse().ok()?;
            let short = ["dsk", "d"].iter().find(|s| lower[..at].ends_with(*s));
            return match short.map(|s| at - s.len()) {
                Some(start) if separator(start) => found(number, MarkerKind::Short, start - 1),
                _ if separator(at) => found(number, MarkerKind::Number, at - 1),
                _ if at > 0 && bytes[at - 1].is_ascii_alphabetic() => {
                    found(number, MarkerKind::Glued, at)
                }
                _ => None,
            };
        }
        let last = bytes.len().checked_sub(1)?;
        let letter = lower.as_bytes()[last];
        match letter {
            b'a'..=b'h' if digits == 0 && separator(last) => {
                found(letter - b'a' + 1, MarkerKind::Letter, last - 1)
            }
            b'a'..=b'h' if digits == 0 && camel(last) => {
                found(letter - b'a' + 1, MarkerKind::Letter, last)
            }
            _ => None,
        }
    }
}

/// A country of TOSEC names (ISO 3166 code) and No-Intro names (English name), with its main
/// language.
struct Country {
    code: &'static str,
    name: &'static str,
    language: Option<&'static str>,
}

impl Country {
    const ALL: [Country; 31] = [
        Country::new("AT", "Austria", Some("de")),
        Country::new("AU", "Australia", Some("en")),
        Country::new("BE", "Belgium", None),
        Country::new("BR", "Brazil", Some("pt")),
        Country::new("CH", "Switzerland", None),
        Country::new("CZ", "Czech", Some("cs")),
        Country::new("DE", "Germany", Some("de")),
        Country::new("DK", "Denmark", Some("da")),
        Country::new("ES", "Spain", Some("es")),
        Country::new("EU", "Europe", None),
        Country::new("FI", "Finland", Some("fi")),
        Country::new("FR", "France", Some("fr")),
        Country::new("GB", "UK", Some("en")),
        Country::new("GR", "Greece", Some("el")),
        Country::new("HR", "Croatia", Some("hr")),
        Country::new("HU", "Hungary", Some("hu")),
        Country::new("IT", "Italy", Some("it")),
        Country::new("JP", "Japan", Some("ja")),
        Country::new("KR", "Korea", Some("ko")),
        Country::new("NL", "Netherlands", Some("nl")),
        Country::new("NO", "Norway", Some("no")),
        Country::new("PL", "Poland", Some("pl")),
        Country::new("PT", "Portugal", Some("pt")),
        Country::new("RU", "Russia", Some("ru")),
        Country::new("SE", "Sweden", Some("sv")),
        Country::new("SI", "Slovenia", Some("sl")),
        Country::new("SK", "Slovakia", Some("sk")),
        Country::new("TR", "Turkey", Some("tr")),
        Country::new("US", "USA", Some("en")),
        // No-Intro regions without a country code.
        Country::new("", "World", None),
        Country::new("", "Asia", None),
    ];

    const fn new(
        code: &'static str,
        name: &'static str,
        language: Option<&'static str>,
    ) -> Country {
        Country {
            code,
            name,
            language,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marker(name: &str) -> Option<(u8, Option<u8>, MarkerKind)> {
        FileName::parse(name)
            .disk
            .map(|d| (d.number, d.total, d.kind))
    }

    fn language(code: &str) -> Language {
        Language::parse(code).unwrap()
    }

    #[test]
    fn tosec_media_fields() {
        let lemmings = FileName::parse("Lemmings (1991)(Psygnosis)(Disk 1 of 2).adf");
        assert_eq!(lemmings.name.title, "Lemmings");
        assert_eq!(lemmings.name.year, Some(Year(1991)));
        assert_eq!(lemmings.name.publisher.as_deref(), Some("Psygnosis"));
        assert_eq!(
            marker("Lemmings (1991)(Psygnosis)(Disk 1 of 2).adf"),
            Some((1, Some(2), MarkerKind::Word))
        );
        assert_eq!(lemmings.stem, "Lemmings (1991)(Psygnosis)");
        assert_eq!(
            marker("Game (1990)(Pub)(Disk 06 of 13).adf"),
            Some((6, Some(13), MarkerKind::Word))
        );
        assert_eq!(
            marker("Game (1990)(Pub)(Side A).adf"),
            Some((1, None, MarkerKind::Word))
        );
        // Disks of one set share the stem.
        let second = FileName::parse("Lemmings (1991)(Psygnosis)(Disk 2 of 2).adf");
        assert_eq!(second.stem, lemmings.stem);
    }

    #[test]
    fn tosec_media_labels() {
        let save = FileName::parse("Game (1990)(Pub)(Disk 2 of 2)(Save Disk).adf");
        assert_eq!(save.disk.map(|d| d.number), Some(2));
        assert_eq!(save.label.as_deref(), Some("Save Disk"));
        assert!(save.save);
        assert_eq!(save.stem, "Game (1990)(Pub)");
        assert!(FileName::parse("Game (1990)(Pub)(Save).adf").save);
        for label in ["Program", "Data", "Disk B"] {
            let parsed = FileName::parse(&format!("Game (1990)(Pub)(Disk 1 of 2)({label}).adf"));
            assert_eq!(parsed.label.as_deref(), Some(label));
            assert_eq!(parsed.disk.map(|d| d.number), Some(1));
            assert!(!parsed.save);
            assert_eq!(parsed.stem, "Game (1990)(Pub)");
        }
    }

    #[test]
    fn tosec_dumps_are_kept_apart() {
        let a = FileName::parse("Game (1990)(Pub)(Disk 1 of 2)[cr X].adf");
        let b = FileName::parse("Game (1990)(Pub)(Disk 2 of 2)[cr Y].adf");
        let alternative = FileName::parse("Game (1990)(Pub)(Disk 1 of 2)[a2].adf");
        assert_eq!(a.name.flags, ["cr X"]);
        assert_eq!(alternative.name.flags, ["a2"]);
        assert_ne!(a.stem, b.stem);
        assert_ne!(a.stem, alternative.stem);
        assert_eq!(a.stem, "Game (1990)(Pub)[cr X]");
    }

    #[test]
    fn tosec_example_of_metadata() {
        let crypt =
            FileName::parse("Black Crypt (1992)(Electronic Arts)(Disk 1 of 3)[cp manual code].adf");
        assert_eq!(crypt.name.title, "Black Crypt");
        assert_eq!(crypt.name.year, Some(Year(1992)));
        assert_eq!(crypt.name.publisher.as_deref(), Some("Electronic Arts"));
        assert_eq!(crypt.name.flags, ["cp manual code"]);
        assert_eq!(crypt.disk.map(|d| (d.number, d.total)), Some((1, Some(3))));
    }

    #[test]
    fn tosec_other_fields() {
        let parsed = FileName::parse(
            "Deluxe Paint IV v4.5 (demo) (1991-05)(Electronic Arts)(AGA)(PAL)(DE)(PD)(beta)[!][tr fr].adf",
        );
        assert_eq!(parsed.name.title, "Deluxe Paint IV");
        assert_eq!(parsed.name.version.as_deref(), Some("4.5"));
        assert!(parsed.name.demo);
        assert_eq!(parsed.name.year, Some(Year(1991)));
        assert_eq!(parsed.name.chipset, Some(Chipset::Aga));
        assert_eq!(parsed.name.video, Some(VideoStandard::Pal));
        assert_eq!(parsed.name.flags, ["PD", "beta", "!", "tr fr"]);
        // A translation names the language; the country counts only without one.
        assert_eq!(parsed.name.languages, [language("fr")]);
        let country = FileName::parse("Spiel (19xx)(-)(DE-FR).adf");
        assert_eq!(country.name.year, None);
        assert_eq!(country.name.publisher, None);
        assert_eq!(country.name.languages, [language("de"), language("fr")]);
        let both = FileName::parse("Spiel (1990)(Pub)(DE)(en).adf");
        assert_eq!(both.name.languages, [language("en")]);
        let models = FileName::parse("Spiel (1990)(Pub)(A500-A1200)(NTSC).adf");
        assert_eq!(models.name.chipset, Some(Chipset::Ocs));
        assert_eq!(models.name.video, Some(VideoStandard::Ntsc));
        let article = FileName::parse("Legend of Kyrandia, The - Book One (1992)(Westwood).adf");
        assert_eq!(article.name.title, "The Legend of Kyrandia - Book One");
    }

    #[test]
    fn no_intro_example_of_metadata() {
        let parsed = FileName::parse("Turrican II - The Final Fight (Europe) (AGA) (Disk 2).ipf");
        assert_eq!(parsed.name.title, "Turrican II - The Final Fight");
        assert_eq!(parsed.name.chipset, Some(Chipset::Aga));
        assert_eq!(parsed.name.year, None);
        assert_eq!(
            parsed.disk.map(|d| (d.number, d.kind)),
            Some((2, MarkerKind::Word))
        );
        assert_eq!(parsed.stem, "Turrican II - The Final Fight (Europe) (AGA)");
        let languages = FileName::parse("Game (Europe) (En,Fr,De) (Rev 1).adf");
        assert_eq!(
            languages.name.languages,
            [language("en"), language("fr"), language("de")]
        );
        assert_eq!(languages.name.version.as_deref(), Some("Rev 1"));
        let region = FileName::parse("Game (Germany).adf");
        assert_eq!(region.name.languages, [language("de")]);
        assert_eq!(region.label, None);
    }

    #[test]
    fn whdload_examples_of_metadata() {
        let agony = FileName::parse("Agony_v2.1_0960.lha");
        assert_eq!(agony.name.title, "Agony");
        assert_eq!(agony.name.version.as_deref(), Some("2.1"));
        assert_eq!(agony.name.flags, ["0960"]);
        assert_eq!(agony.disk, None);
        let apprentice = FileName::parse("Apprentice_v1.3_2288.lha");
        assert_eq!(apprentice.name.title, "Apprentice");
        assert_eq!(apprentice.name.flags, ["2288"]);
        let turrican = FileName::parse("Turrican2_v1.3_0001.lha");
        assert_eq!(turrican.name.title, "Turrican 2");
        assert_eq!(turrican.name.version.as_deref(), Some("1.3"));
        let flags = FileName::parse("PinballFantasies_v1.3_AGA_De_NTSC_Files_Demo.lha");
        assert_eq!(flags.name.title, "Pinball Fantasies");
        assert_eq!(flags.name.chipset, Some(Chipset::Aga));
        assert_eq!(flags.name.languages, [language("de")]);
        assert_eq!(flags.name.video, Some(VideoStandard::Ntsc));
        assert!(flags.name.demo);
        assert_eq!(flags.name.flags, ["Files"]);
        let cd32 = FileName::parse("Zool_v1.1_CD32_Dk.lha");
        assert_eq!(cd32.name.flags, ["CD32"]);
        assert_eq!(cd32.name.languages, [language("da")]);
        // A whdload.de install package: the page name.
        assert_eq!(FileName::parse("Turrican2.lha").name.title, "Turrican 2");
        assert_eq!(
            FileName::parse("SierraSoccer_v1.0.lha").name.title,
            "Sierra Soccer"
        );
        assert_eq!(FileName::parse("Turrican2_v1.3").name.title, "Turrican 2");
    }

    #[test]
    fn plain_markers_by_strength() {
        use MarkerKind::*;
        let cases = [
            ("Game Disk1.adf", 1, Word),
            ("Game_Disk_2.adf", 2, Word),
            ("Game-disk3.adf", 3, Word),
            ("Game (Disk 1).adf", 1, Word),
            ("Game [Disk 1].adf", 1, Word),
            ("Game_d1.adf", 1, Short),
            ("Game-D2.adf", 2, Short),
            ("Game dsk1.adf", 1, Short),
            ("Game-1.adf", 1, Number),
            ("Game_2.adf", 2, Number),
            ("Game 3.adf", 3, Number),
            ("Game_a.adf", 1, Letter),
            ("Game-b.adf", 2, Letter),
            ("GameA.adf", 1, Letter),
            ("Game1.adf", 1, Glued),
            ("Game2.adf", 2, Glued),
        ];
        for (name, number, kind) in cases {
            let parsed = FileName::parse(name);
            assert_eq!(marker(name), Some((number, None, kind)), "{name}");
            assert_eq!(parsed.stem, "Game", "{name}");
        }
        // Strong markers leave the title, weak ones stay in it.
        assert_eq!(FileName::parse("Game_Disk_2.adf").name.title, "Game");
        assert_eq!(FileName::parse("Game_d1.adf").name.title, "Game");
        assert_eq!(FileName::parse("Lotus 3.adf").name.title, "Lotus 3");
        assert_eq!(FileName::parse("Turrican2.adf").name.title, "Turrican 2");
        assert_eq!(FileName::parse("Lemmings2.adf").stem, "Lemmings");
        assert_eq!(marker("Game Disk 1 of 3.adf"), Some((1, Some(3), Word)));
    }

    #[test]
    fn names_without_markers() {
        for name in [
            "Elite.adf",
            "SWIV.adf",
            "Elite 2000.adf",
            "disk.1",
            "R-Type.adf",
        ] {
            assert_eq!(FileName::parse(name).disk, None, "{name}");
        }
        assert_eq!(FileName::parse("disk.1").name.title, "disk.1");
        // A name that is only a marker.
        let only = FileName::parse("Disk2.adf");
        assert_eq!(
            only.disk.map(|d| (d.number, d.kind)),
            Some((2, MarkerKind::Word))
        );
        assert_eq!(only.stem, "");
        assert_eq!(only.name.title, "Disk2");
    }

    #[test]
    fn save_disks() {
        for name in [
            "Game_save.adf",
            "Game-SaveDisk.adf",
            "Game Save Disk.adf",
            "GameSave.adf",
        ] {
            let parsed = FileName::parse(name);
            assert!(parsed.save, "{name}");
            assert_eq!(parsed.stem, "Game", "{name}");
            assert_eq!(parsed.name.title, "Game", "{name}");
        }
        assert!(!FileName::parse("Enclave.adf").save);
        assert!(!FileName::parse("GAMESAVE.adf").save);
        assert!(!FileName::parse("Save.adf").save);
    }

    #[test]
    fn titles_of_names_without_spaces() {
        assert_eq!(
            FileName::parse("BubbleBobble.zip").name.title,
            "Bubble Bobble"
        );
        assert_eq!(
            FileName::parse("ZakMcKracken.adf").name.title,
            "Zak McKracken"
        );
        assert_eq!(FileName::parse("3DPool.adf").name.title, "3D Pool");
        assert_eq!(
            FileName::parse("F15StrikeEagle.adf").name.title,
            "F15 Strike Eagle"
        );
        assert_eq!(
            FileName::parse("Pinball_Fantasies.adf").name.title,
            "Pinball Fantasies"
        );
        // Written titles stay as they are.
        assert_eq!(
            FileName::parse("SimCity (1989)(Maxis).adf").name.title,
            "SimCity"
        );
    }

    #[test]
    fn extensions() {
        assert_eq!(FileName::parse("Game.adf.gz").name.title, "Game");
        assert_eq!(FileName::parse("Mr.Heli.ADF").name.title, "Mr.Heli");
        assert_eq!(FileName::parse("Mr.Heli").name.title, "Mr.Heli");
        assert_eq!(FileName::parse("(1991)").name.title, "(1991)");
        assert_eq!(FileName::parse("").name.title, "");
    }
}
