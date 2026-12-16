use std::fmt;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

/// A game's id, given by the database; stable while the database lives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct GameId(pub u32);

/// A variant's id, given by the database; stable while the database lives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct VariantId(pub u32);

/// A stick's UUID from its marker file; serde and `Display` use the text form
/// "6f1c2a3b-0d4e-4f5a-8b6c-7d8e9fa0b1c2".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct StickId(pub [u8; 16]);

impl StickId {
    /// Reads the text form; hyphens are optional and case does not matter.
    pub fn parse(text: &str) -> Option<StickId> {
        let mut id = [0u8; 16];
        let mut digits = text.trim().chars().filter(|&c| c != '-');
        for byte in &mut id {
            let high = digits.next()?.to_digit(16)?;
            let low = digits.next()?.to_digit(16)?;
            *byte = (high << 4 | low) as u8;
        }
        digits.next().is_none().then_some(StickId(id))
    }
}

impl fmt::Display for StickId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, byte) in self.0.iter().enumerate() {
            if matches!(i, 4 | 6 | 8 | 10) {
                f.write_str("-")?;
            }
            write!(f, "{byte:02x}")?;
        }
        Ok(())
    }
}

impl TryFrom<String> for StickId {
    type Error = &'static str;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        StickId::parse(&text).ok_or("not a UUID")
    }
}

impl From<StickId> for String {
    fn from(id: StickId) -> Self {
        id.to_string()
    }
}

/// The key of an online source: "amigaland", "archive.org", "aminet".
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct OnlineKey(pub Arc<str>);

/// A place games come from.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SourceId {
    Device,
    Stick(StickId),
    Online(OnlineKey),
}

/// A category's stable path text: "genre:shooter/shmup/horizontal".
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CategoryId(pub Arc<str>);

/// An entry of the grid; stable while the entry exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct EntryId(pub u64);

/// A game of the reference index: "hol:1535", "wd:Q2269628", "av:4711".
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct KnownId(pub Arc<str>);

/// A metadata provider: "amigavision", "wikidata", "user".
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ProviderId(pub Arc<str>);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stick_id_text() {
        let id = StickId([
            0x6f, 0x1c, 0x2a, 0x3b, 0x0d, 0x4e, 0x4f, 0x5a, 0x8b, 0x6c, 0x7d, 0x8e, 0x9f, 0xa0,
            0xb1, 0xc2,
        ]);
        assert_eq!(id.to_string(), "6f1c2a3b-0d4e-4f5a-8b6c-7d8e9fa0b1c2");
        assert_eq!(
            StickId::parse("6F1C2A3B-0D4E-4F5A-8B6C-7D8E9FA0B1C2"),
            Some(id)
        );
        assert_eq!(
            StickId::parse(" 6f1c2a3b0d4e4f5a8b6c7d8e9fa0b1c2\n"),
            Some(id)
        );
        assert_eq!(StickId::parse("6f1c2a3b-0d4e-4f5a-8b6c-7d8e9fa0b1c"), None);
        assert_eq!(
            StickId::parse("6f1c2a3b-0d4e-4f5a-8b6c-7d8e9fa0b1c2a"),
            None
        );
        assert_eq!(StickId::parse("6f1c2a3b-0d4e-4f5a-8b6c-7d8e9fa0b1cx"), None);
        assert_eq!(StickId::parse(""), None);
    }
}
