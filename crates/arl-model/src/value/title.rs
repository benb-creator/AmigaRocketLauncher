use std::fmt;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::{Kind, KnownId, Year};

/// A normalised title (`metadata.md` 2.4) in three strengths; equal and hashed by `full`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TitleKey {
    /// Folded, articles and punctuation removed, numbers unified.
    pub full: Arc<str>,
    /// As `full`, without the subtitle.
    pub main: Arc<str>,
    /// As `full`, without spaces.
    pub compact: Arc<str>,
}

impl TitleKey {
    /// The keys of a title as a person, a database or a file name writes it.
    pub fn of(title: &str) -> TitleKey {
        const ARTICLES: [&str; 9] = ["the", "a", "an", "der", "die", "das", "le", "la", "les"];
        const ROMAN: [&str; 20] = [
            "i", "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x", "xi", "xii", "xiii",
            "xiv", "xv", "xvi", "xvii", "xviii", "xix", "xx",
        ];

        // TOSEC and No-Intro groups: "(1992)(Electronic Arts)(Disk 1 of 3)[cr]".
        let mut text = String::with_capacity(title.len());
        let mut depth = 0u32;
        for c in title.chars() {
            match c {
                '(' | '[' => depth += 1,
                ')' | ']' if depth > 0 => depth -= 1,
                _ if depth == 0 => text.push(c),
                _ => {}
            }
        }
        if !text.chars().any(char::is_alphanumeric) {
            text = title.to_string();
        }

        // A version ends the title: "Agony_v2.1_0960" (WHDLoad), "Deluxe Paint IV v4.5" (TOSEC).
        let version = text
            .match_indices([' ', '_'])
            .map(|(i, _)| i + 1)
            .find(|&i| {
                matches!(text.as_bytes().get(i), Some(b'v' | b'V'))
                    && text.as_bytes().get(i + 1).is_some_and(u8::is_ascii_digit)
            });
        if let Some(i) = version {
            text.truncate(i - 1);
        }
        text.truncate(text.trim_end().len());

        // Disk numbers glued to the name: "Game-1", "Game_d1".
        if let Some(i) = text.rfind(['-', '_']) {
            let tail = &text[i + 1..];
            let number = if text[i..].starts_with('_') {
                tail.strip_prefix(['d', 'D'])
            } else {
                Some(tail).filter(|tail| tail.len() == 1)
            };
            if text[..i].ends_with(char::is_alphanumeric)
                && number.is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
            {
                text.truncate(i);
            }
        }

        // Words per part; the first part is the main title, the others are subtitles.
        let text = text.replace(['–', '—'], "-").replace(" - ", ":");
        let mut words: Vec<String> = Vec::new();
        let mut main_len = 0;
        // Articles are whole words of the text: "The Settlers", "Settlers, The", not "LeChuck".
        let article = |word: &str| ARTICLES.iter().any(|a| word.trim().eq_ignore_ascii_case(a));
        for (n, part) in text.split(':').enumerate() {
            let part = match part.rsplit_once(',') {
                Some((head, tail)) if article(tail) => head,
                _ => part,
            };
            let part = match part.trim_start().split_once(|c: char| !c.is_alphanumeric()) {
                Some((first, rest)) if article(first) && rest.contains(char::is_alphanumeric) => {
                    rest
                }
                _ => part,
            };
            let chars: Vec<char> = part
                .chars()
                .filter(|c| !matches!(c, '\'' | '’' | '`' | '´' | '\u{300}'..='\u{36f}'))
                .collect();
            let mut word = String::new();
            for (i, &c) in chars.iter().enumerate() {
                let prev = if i > 0 { chars[i - 1] } else { ' ' };
                let next = chars.get(i + 1).copied().unwrap_or(' ');
                // Words end at punctuation, letter–digit borders and in CamelCase: "UFOEnemy".
                let border = !c.is_alphanumeric()
                    || prev.is_numeric() != c.is_numeric()
                    || prev.is_lowercase() && c.is_uppercase()
                    || prev.is_uppercase() && c.is_uppercase() && next.is_lowercase();
                if border && !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
                if c == '&' {
                    words.push("and".to_string());
                } else if c.is_alphanumeric() {
                    for lower in c.to_lowercase() {
                        match latin_base(lower) {
                            Some(base) => word.push_str(base),
                            None if ('\u{300}'..='\u{36f}').contains(&lower) => {}
                            None => word.push(lower),
                        }
                    }
                }
            }
            if !word.is_empty() {
                words.push(word);
            }
            if n == 0 {
                main_len = words.len();
            }
        }

        for word in &mut words {
            if let Some(n) = ROMAN.iter().position(|roman| roman == word) {
                *word = (n + 1).to_string();
            }
        }

        // Disk tokens and machine flags at the end, as long as something remains.
        let number = |word: &String| word.bytes().all(|b| b.is_ascii_digit());
        loop {
            let tail = match words.as_slice() {
                [.., disk, n, of, m]
                    if matches!(disk.as_str(), "disk" | "disc")
                        && number(n)
                        && of == "of"
                        && number(m) =>
                {
                    4
                }
                [.., disk, n] if matches!(disk.as_str(), "disk" | "disc") && number(n) => 2,
                [.., side, x] if side == "side" && x.chars().count() == 1 => 2,
                [.., cd, n] if cd == "cd" && n == "32" => 2,
                [.., flag] if matches!(flag.as_str(), "aga" | "ecs" | "ocs" | "ntsc" | "cdtv") => 1,
                _ => 0,
            };
            if tail == 0 || tail >= words.len() {
                break;
            }
            words.truncate(words.len() - tail);
        }

        let full = words.join(" ");
        let main = match main_len.min(words.len()) {
            0 => full.clone(),
            n => words[..n].join(" "),
        };
        TitleKey {
            compact: words.concat().into(),
            main: main.into(),
            full: full.into(),
        }
    }
}

impl PartialEq for TitleKey {
    fn eq(&self, other: &Self) -> bool {
        self.full == other.full
    }
}

impl Eq for TitleKey {}

impl Hash for TitleKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.full.hash(state)
    }
}

/// The base letters of a lower-case Latin letter with diacritics, as Unicode NFKD gives them
/// (plus the usual spellings of ß, æ, œ, ø, ł, þ); `None` for any other character.
fn latin_base(c: char) -> Option<&'static str> {
    Some(match c {
        'à'..='å' | 'ā' | 'ă' | 'ą' => "a",
        'æ' => "ae",
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => "c",
        'ð' | 'ď' | 'đ' => "d",
        'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => "e",
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => "g",
        'ĥ' | 'ħ' => "h",
        'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => "i",
        'ĳ' => "ij",
        'ĵ' => "j",
        'ķ' => "k",
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => "l",
        'ñ' | 'ń' | 'ņ' | 'ň' | 'ŉ' => "n",
        'ò'..='ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => "o",
        'œ' => "oe",
        'ŕ' | 'ŗ' | 'ř' => "r",
        'ś' | 'ŝ' | 'ş' | 'š' | 'ſ' => "s",
        'ß' => "ss",
        'ţ' | 'ť' | 'ŧ' => "t",
        'þ' => "th",
        'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => "u",
        'ŵ' => "w",
        'ý' | 'ÿ' | 'ŷ' => "y",
        'ź' | 'ż' | 'ž' => "z",
        _ => return None,
    })
}

/// What makes two copies the same game: one `Game` per key.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GameKey {
    /// Matched to the reference index.
    Known(KnownId),
    /// Not matched: the normalised title with year and kind.
    Title {
        key: TitleKey,
        year: Option<Year>,
        kind: Kind,
    },
}

/// The text form for database keys: equal keys give equal text. "known:hol:1535",
/// "title:game:1991:turrican 2 final fight", "title:demo::state of the art".
impl fmt::Display for GameKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GameKey::Known(id) => write!(f, "known:{}", id.0),
            GameKey::Title { key, year, kind } => {
                let kind = match kind {
                    Kind::Game => "game",
                    Kind::Application => "application",
                    Kind::Demo => "demo",
                    Kind::DiskMagazine => "magazine",
                };
                let year = year.map(|year| year.0.to_string()).unwrap_or_default();
                write!(f, "title:{kind}:{year}:{}", key.full)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(title: &str) -> (String, String, String) {
        let key = TitleKey::of(title);
        (
            key.full.to_string(),
            key.main.to_string(),
            key.compact.to_string(),
        )
    }

    fn full(title: &str) -> String {
        TitleKey::of(title).full.to_string()
    }

    #[test]
    fn examples_of_the_research() {
        assert_eq!(
            keys("Turrican II - The Final Fight"),
            (
                "turrican 2 final fight".into(),
                "turrican 2".into(),
                "turrican2finalfight".into()
            )
        );
        assert_eq!(full("Turrican2"), "turrican 2");
        assert_eq!(full("SWIV"), "swiv");
        assert_eq!(full("Turrican II"), "turrican 2");
        assert_eq!(full("Lotus III"), "lotus 3");
    }

    #[test]
    fn folding() {
        assert_eq!(full("Über Rennen"), "uber rennen");
        assert_eq!(full("Ça Bouge Æon Straße"), "ca bouge aeon strasse");
        assert_eq!(full("Zaz\u{301}o"), "zazo");
        assert_eq!(full("Asterix & Obelix"), "asterix and obelix");
        assert_eq!(full("Bard's Tale"), "bards tale");
        assert_eq!(full("Bard’s Tale"), "bards tale");
    }

    #[test]
    fn camel_case_and_digits() {
        assert_eq!(full("SierraSoccer"), full("Sierra Soccer"));
        assert_eq!(full("UFOEnemyUnknown"), "ufo enemy unknown");
        assert_eq!(full("TurricanII"), "turrican 2");
        assert_eq!(full("Lotus3"), full("Lotus III"));
        assert_ne!(full("Turrican 2"), full("Turrican 3"));
    }

    #[test]
    fn articles() {
        assert_eq!(full("The Settlers"), "settlers");
        assert_eq!(full("Settlers, The"), "settlers");
        assert_eq!(full("Der Patrizier"), "patrizier");
        assert_eq!(full("Les Voyageurs du Temps"), "voyageurs du temps");
        assert_eq!(full("The"), "the");
        assert_eq!(full("A-Train"), "train");
        assert_eq!(
            full("Monkey Island 2 - LeChuck's Revenge"),
            "monkey island 2 le chucks revenge"
        );
        assert_eq!(full("Lesbos"), "lesbos");
        assert_eq!(keys("Lemmings 2: The Tribes").1, "lemmings 2");
        assert_eq!(full("Lemmings 2: The Tribes"), "lemmings 2 tribes");
    }

    #[test]
    fn subtitle_separators() {
        let main = TitleKey::of("Turrican II - The Final Fight");
        assert_eq!(TitleKey::of("Turrican II: The Final Fight"), main);
        assert_eq!(
            TitleKey::of("Turrican II – The Final Fight").main,
            main.main
        );
        assert_eq!(keys("R-Type").1, "r type");
        assert_eq!(keys("Turrican").1, "turrican");
    }

    #[test]
    fn name_conventions() {
        let crypt = full("Black Crypt");
        assert_eq!(
            full("Black Crypt (1992)(Electronic Arts)(Disk 1 of 3)[cp manual code]"),
            crypt
        );
        assert_eq!(
            full("Turrican II - The Final Fight (Europe) (AGA) (Disk 2)"),
            "turrican 2 final fight"
        );
        assert_eq!(full("Agony_v2.1_0960"), "agony");
        assert_eq!(full("Apprentice_v1.3_2288"), "apprentice");
        assert_eq!(full("Turrican2_v1.1_AGA"), "turrican 2");
        assert_eq!(full("Deluxe Paint IV v4.5"), "deluxe paint 4");
        assert_eq!(full("Monkey_Island_2"), "monkey island 2");
        assert_eq!(full("PinballFantasiesAGA"), "pinball fantasies");
        assert_eq!(full("Fire Force CD32"), "fire force");
    }

    #[test]
    fn disk_tokens() {
        let crypt = full("Black Crypt");
        for name in [
            "Black Crypt Disk1",
            "Black Crypt disk 1 of 3",
            "Black Crypt - Disk 2",
            "Black Crypt Side A",
            "Black Crypt-1",
            "Black Crypt_d1",
            "Black Crypt (Disk 1 of 3) Disk 1",
        ] {
            assert_eq!(full(name), crypt, "{name}");
        }
        assert!(full("MiG-29").ends_with("29"));
        assert_eq!(full("Disk 1"), "disk 1");
    }

    #[test]
    fn nothing_but_groups_or_nothing_at_all() {
        assert_eq!(full("(Demo)"), "demo");
        assert_eq!(keys(""), (String::new(), String::new(), String::new()));
    }

    #[test]
    fn game_key_text() {
        let key = GameKey::Title {
            key: TitleKey::of("Turrican II - Final Fight"),
            year: Some(Year(1991)),
            kind: Kind::Game,
        };
        let same = GameKey::Title {
            key: TitleKey::of("Turrican II: Final Fight"),
            year: Some(Year(1991)),
            kind: Kind::Game,
        };
        assert_eq!(key.to_string(), "title:game:1991:turrican 2 final fight");
        assert_eq!(key.to_string(), same.to_string());
        let demo = GameKey::Title {
            key: TitleKey::of("State of the Art"),
            year: None,
            kind: Kind::Demo,
        };
        assert_eq!(demo.to_string(), "title:demo::state of the art");
        assert_eq!(
            GameKey::Known(KnownId("hol:1535".into())).to_string(),
            "known:hol:1535"
        );
    }

    #[test]
    fn equal_by_full() {
        let a = TitleKey::of("Turrican II - Final Fight");
        let b = TitleKey::of("Turrican II Final Fight");
        assert_ne!(a.main, b.main);
        assert_eq!(a, b);
        let set: std::collections::HashSet<TitleKey> = [a, b].into_iter().collect();
        assert_eq!(set.len(), 1);
    }
}
