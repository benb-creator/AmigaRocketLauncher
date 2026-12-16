use std::fmt;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

/// What a title is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    Game,
    Application,
    Demo,
    DiskMagazine,
}

/// How a variant is packaged for the emulator.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Format {
    Whdload,
    Floppy,
    Cd,
    HardFile,
}

/// An Amiga model.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AmigaModel {
    A500,
    A500Plus,
    A600,
    A1200,
    A4000,
    Cd32,
    Cdtv,
}

/// The custom chips.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Chipset {
    Ocs,
    Ecs,
    Aga,
}

/// A Kickstart release: version and exact revision.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Kickstart {
    pub version: KickstartVersion,
    /// Exec version and revision, e.g. (40, 68) for 3.1.
    pub revision: (u16, u16),
}

/// A Kickstart version as a user names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum KickstartVersion {
    V1_0,
    V1_1,
    V1_2,
    V1_3,
    /// The A3000's pre-release of 2.0.
    V1_4,
    V2_04,
    V2_05,
    V3_0,
    V3_1,
    /// Cloanto's 3.X, built on 3.1.
    V3X,
    V3_1_4,
    V3_2,
}

impl KickstartVersion {
    /// The release of a Kickstart with this exec version and revision, as its ROM header gives
    /// them; none for pre-releases such as the Walker's 43.1 (versions:
    /// https://cloanto.com/amiga/roms/help/version.html, WinUAE's `rommgr.cpp`).
    pub fn of((version, revision): (u16, u16)) -> Option<KickstartVersion> {
        use KickstartVersion::*;
        Some(match version {
            30 => V1_0,
            31 | 32 => V1_1,
            33 => V1_2,
            34 => V1_3,
            36 => V1_4,
            37 if revision < 299 => V2_04,
            37 => V2_05,
            39 => V3_0,
            40 => V3_1,
            45 => V3X,
            46 => V3_1_4,
            47 => V3_2,
            _ => return None,
        })
    }
}

/// PAL or NTSC.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VideoStandard {
    Pal,
    Ntsc,
}

/// A 680x0 processor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Cpu {
    M68000,
    M68020,
    M68030,
    M68040,
}

/// Whether the emulated CPU runs at the real speed or as fast as possible.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CpuSpeed {
    Real,
    Fastest,
}

/// A device a game is played with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ControlDevice {
    Joystick,
    Mouse,
    Keyboard,
    Cd32Pad,
    LightGun,
}

/// How many play and how.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Players {
    One,
    TwoTogether,
    TwoInTurns,
    ThreeOrMore,
}

/// A language as ISO 639-1 code: `*b"de"`; serde and `Display` use the code as text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Language(pub [u8; 2]);

impl Language {
    /// Reads a two-letter code in any case: "de", "DE".
    pub fn parse(code: &str) -> Option<Language> {
        match *code.trim().as_bytes() {
            [a, b] if a.is_ascii_alphabetic() && b.is_ascii_alphabetic() => {
                Some(Language([a.to_ascii_lowercase(), b.to_ascii_lowercase()]))
            }
            _ => None,
        }
    }
}

impl fmt::Display for Language {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", char::from(self.0[0]), char::from(self.0[1]))
    }
}

impl TryFrom<String> for Language {
    type Error = &'static str;

    fn try_from(code: String) -> Result<Self, Self::Error> {
        Language::parse(&code).ok_or("not a two-letter language code")
    }
}

impl From<Language> for String {
    fn from(language: Language) -> Self {
        language.to_string()
    }
}

/// A genre of the genre tree: "shooter/run-and-gun".
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct GenreId(pub Arc<str>);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_text() {
        assert_eq!(Language::parse("DE"), Some(Language(*b"de")));
        assert_eq!(Language::parse(" fr "), Some(Language(*b"fr")));
        assert_eq!(Language::parse("deu"), None);
        assert_eq!(Language::parse("d1"), None);
        assert_eq!(Language::parse("ü"), None);
        assert_eq!(Language(*b"it").to_string(), "it");
    }
}
