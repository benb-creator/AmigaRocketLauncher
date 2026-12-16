//! Settings, session and user-data files: JSON with a format number, written with `SafeFile`.
//! A missing file reads as an empty one; what cannot be read of a file is left out with a warning.

use std::collections::BTreeMap;
use std::path::Path;

use arl_model::{BrowserState, EntryId, GameKey, SettingKey, SettingValue, Timestamp, TitleKey};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::StoreError;
use crate::safe_file::{SafeFile, read_existing};

/// The settings as text per key (`<config>/settings.json`); keys that this version does not
/// know are kept.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SettingsFile {
    values: BTreeMap<String, String>,
}

impl SettingsFile {
    pub const NAME: &'static str = "settings.json";

    pub fn read(path: &Path) -> Result<SettingsFile, StoreError> {
        let mut values = BTreeMap::new();
        if let Some(Value::Object(settings)) = read_object(path)?.remove("settings") {
            for (key, value) in settings {
                match value {
                    Value::String(text) => {
                        values.insert(key, text);
                    }
                    other => log::warn!("setting {key} is not text: {other}"),
                }
            }
        }
        Ok(SettingsFile { values })
    }

    pub fn write(&self, path: &Path) -> Result<(), StoreError> {
        SafeFile::save_json(path, &json!({ "format": 1, "settings": self.values }))
    }

    /// The stored text of a setting; `None` when it has its default.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(String::as_str)
    }

    pub fn set(&mut self, key: &str, text: &str) {
        self.values.insert(key.to_owned(), text.to_owned());
    }

    pub fn remove(&mut self, key: &str) {
        self.values.remove(key);
    }
}

/// The stored session (`<config>/session.json`): the browser state, the focused entry, and the
/// part the UI owns.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SessionFile {
    pub browser: BrowserState,
    /// The title key finds the entry again when ids changed.
    pub focused: Option<(EntryId, TitleKey)>,
    /// The UI's own part; stored as it is.
    pub ui: Value,
}

impl SessionFile {
    pub const NAME: &'static str = "session.json";

    pub fn read(path: &Path) -> Result<SessionFile, StoreError> {
        let mut object = read_object(path)?;
        let mut part = |name: &str| object.remove(name).unwrap_or_default();
        let browser = serde_json::from_value(part("browser")).unwrap_or_else(|error| {
            log::warn!("session: browser state not readable: {error}");
            BrowserState::default()
        });
        Ok(SessionFile {
            browser,
            focused: serde_json::from_value(part("focused")).unwrap_or_default(),
            ui: part("ui"),
        })
    }

    pub fn write(&self, path: &Path) -> Result<(), StoreError> {
        let file = json!({
            "format": 1,
            "browser": self.browser,
            "focused": self.focused,
            "ui": self.ui,
        });
        SafeFile::save_json(path, &file)
    }
}

/// What the user did with a game: favourite and play data, the chosen variant. Stored in the
/// game's Pegasus file, or in the user-data file for games that are on no stick.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UserData {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub favourite: bool,
    #[serde(skip_serializing_if = "is_zero")]
    pub play_count: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_played: Option<Timestamp>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub added: Option<Timestamp>,
    /// The chosen variant, in the caller's text form.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chosen: Option<String>,
    /// The user's emulator settings of each copy that has some, by the copy in the form of `chosen`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub settings: Vec<(String, Vec<(SettingKey, SettingValue)>)>,
}

impl UserData {
    /// Whether there is nothing to store.
    pub fn is_empty(&self) -> bool {
        *self == UserData::default()
    }
}

fn is_zero(value: &u32) -> bool {
    *value == 0
}

/// Favourites and play data of games that are on no stick (`<data>/user-data.json`), by the
/// text form of the game's key.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UserDataFile {
    games: BTreeMap<String, UserData>,
}

impl UserDataFile {
    pub const NAME: &'static str = "user-data.json";

    pub fn read(path: &Path) -> Result<UserDataFile, StoreError> {
        let mut games = BTreeMap::new();
        if let Some(Value::Object(stored)) = read_object(path)?.remove("games") {
            for (key, value) in stored {
                match serde_json::from_value::<UserData>(value) {
                    Ok(data) if !data.is_empty() => {
                        games.insert(key, data);
                    }
                    Ok(_) => {}
                    Err(error) => log::warn!("user data of {key} not readable: {error}"),
                }
            }
        }
        Ok(UserDataFile { games })
    }

    pub fn write(&self, path: &Path) -> Result<(), StoreError> {
        SafeFile::save_json(path, &json!({ "format": 1, "games": self.games }))
    }

    /// The user data of a game; empty when none is stored.
    pub fn get(&self, game: &GameKey) -> UserData {
        self.games
            .get(&game.to_string())
            .cloned()
            .unwrap_or_default()
    }

    /// Replaces the user data of a game; empty data removes it.
    pub fn set(&mut self, game: &GameKey, data: UserData) {
        let key = game.to_string();
        if data.is_empty() {
            self.games.remove(&key);
        } else {
            self.games.insert(key, data);
        }
    }

    pub fn len(&self) -> usize {
        self.games.len()
    }

    pub fn is_empty(&self) -> bool {
        self.games.is_empty()
    }
}

/// The top-level object of a JSON file; empty when the file does not exist.
fn read_object(path: &Path) -> Result<serde_json::Map<String, Value>, StoreError> {
    let Some(bytes) = read_existing(path)? else {
        return Ok(serde_json::Map::new());
    };
    match serde_json::from_slice(&bytes)? {
        Value::Object(object) => Ok(object),
        _ => Err(StoreError::Damaged(format!(
            "{}: not a JSON object",
            path.display()
        ))),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use arl_model::{CategoryId, KnownId, SortOrder, TreeId};

    use super::*;
    use crate::safe_file::TempFolder;

    #[test]
    fn settings_round_trip_and_keep_unknown_keys() {
        let folder = TempFolder::new();
        let path = folder.path().join(SettingsFile::NAME);
        assert_eq!(SettingsFile::read(&path).unwrap(), SettingsFile::default());

        let text = r#"{ "format": 1, "settings": { "screen.motion": "reduced", "future.key": "x", "bad": 3 } }"#;
        fs::write(&path, text).unwrap();
        let mut settings = SettingsFile::read(&path).unwrap();
        assert_eq!(settings.get("screen.motion"), Some("reduced"));
        assert_eq!(settings.get("bad"), None);
        settings.set("library.fetch_new", "off");
        settings.remove("screen.motion");
        settings.write(&path).unwrap();

        let again = SettingsFile::read(&path).unwrap();
        assert_eq!(again, settings);
        assert_eq!(again.get("future.key"), Some("x"));
        assert_eq!(again.get("library.fetch_new"), Some("off"));
        assert_eq!(again.get("screen.motion"), None);
    }

    #[test]
    fn a_damaged_file_reports_damaged() {
        let folder = TempFolder::new();
        let path = folder.path().join(SettingsFile::NAME);
        fs::write(&path, "{ \"settings\": ").unwrap();
        assert!(matches!(
            SettingsFile::read(&path),
            Err(StoreError::Damaged(_))
        ));
        fs::write(&path, "[1, 2]").unwrap();
        assert!(matches!(
            SessionFile::read(&path),
            Err(StoreError::Damaged(_))
        ));
    }

    #[test]
    fn session_round_trip() {
        let folder = TempFolder::new();
        let path = folder.path().join(SessionFile::NAME);
        assert_eq!(SessionFile::read(&path).unwrap(), SessionFile::default());

        let session = SessionFile {
            browser: BrowserState {
                tree: TreeId::Genres,
                path: vec![CategoryId("genre:shooter".into())],
                show_online: true,
                filters: Vec::new(),
                sorts: vec![(TreeId::Genres, SortOrder::YearNewest)],
            },
            focused: Some((EntryId(42), TitleKey::of("Turrican II: The Final Fight"))),
            ui: json!({ "details": { "tab": 2 } }),
        };
        session.write(&path).unwrap();
        assert_eq!(SessionFile::read(&path).unwrap(), session);
    }

    #[test]
    fn a_session_part_that_cannot_be_read_falls_back_alone() {
        let folder = TempFolder::new();
        let path = folder.path().join(SessionFile::NAME);
        let text =
            r#"{ "format": 9, "browser": { "tree": "NoSuchTree" }, "focused": "x", "ui": [1] }"#;
        fs::write(&path, text).unwrap();
        let session = SessionFile::read(&path).unwrap();
        assert_eq!(session.browser, BrowserState::default());
        assert_eq!(session.focused, None);
        assert_eq!(session.ui, json!([1]));
    }

    #[test]
    fn user_data_round_trip() {
        let folder = TempFolder::new();
        let path = folder.path().join(UserDataFile::NAME);
        let turrican = GameKey::Known(KnownId("hol:1535".into()));
        let agony = GameKey::Known(KnownId("hol:4".into()));
        let mut file = UserDataFile::read(&path).unwrap();
        assert!(file.is_empty());

        let data = UserData {
            favourite: true,
            play_count: 3,
            last_played: Some(Timestamp(1_765_843_200)),
            added: Some(Timestamp(1_700_000_000)),
            chosen: Some("Amiga/Turrican II (1991)".into()),
            settings: vec![(
                "Amiga/Turrican II (1991)".into(),
                vec![(SettingKey::FastFloppy, SettingValue::Flag(true))],
            )],
        };
        file.set(&turrican, data.clone());
        file.set(
            &agony,
            UserData {
                play_count: 1,
                ..UserData::default()
            },
        );
        file.write(&path).unwrap();

        let mut again = UserDataFile::read(&path).unwrap();
        assert_eq!(again, file);
        assert_eq!(again.get(&turrican), data);
        assert_eq!(again.get(&agony).play_count, 1);

        again.set(&agony, UserData::default());
        assert_eq!(again.len(), 1);
        assert!(again.get(&agony).is_empty());
    }

    #[test]
    fn unreadable_user_data_of_one_game_is_left_out() {
        let folder = TempFolder::new();
        let path = folder.path().join(UserDataFile::NAME);
        let text = r#"{ "games": { "known:hol:1": { "play_count": -1 }, "known:hol:2": { "favourite": true, "rating": 5 } } }"#;
        fs::write(&path, text).unwrap();
        let file = UserDataFile::read(&path).unwrap();
        assert_eq!(file.len(), 1);
        assert!(file.get(&GameKey::Known(KnownId("hol:2".into()))).favourite);
    }
}
