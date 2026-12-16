// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::path::PathBuf;
use std::sync::Arc;

use arl_model::{Language, MachineProfile, OnlineKey, ProviderId, SourceId, VideoStandard};
use arl_observable::Value;
use arl_platform::AppPaths;

/// One setting: a key, an observable value and the values it allows.
pub struct Setting<T> {
    key: &'static str,
    value: Value<T>,
    /// Empty for settings with an open range of values (folders, sources).
    allowed: Vec<T>,
}

impl<T: Clone + PartialEq + 'static> Setting<T> {
    pub fn new(key: &'static str, value: T, allowed: Vec<T>) -> Setting<T> {
        Setting { key, value: Value::new(value), allowed }
    }

    pub fn key(&self) -> &'static str {
        self.key
    }

    pub fn value(&self) -> &Value<T> {
        &self.value
    }

    pub fn set(&self, value: T) {
        todo!()
    }

    pub fn allowed(&self) -> Vec<T> {
        self.allowed.clone()
    }
}

/// A setting as text, so a UI can list all settings without knowing their types.
pub trait AnySetting {
    fn key(&self) -> &'static str;
    fn get(&self) -> SettingText;
    fn allowed(&self) -> Vec<SettingText>;
    fn set(&self, value: &SettingText);
}

/// The stored form of a setting value: "on", "weekly", "de"; the UI turns it into words.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SettingText(pub Arc<str>);

/// All settings, in the groups of the Settings screen.
pub struct Settings {
    pub library: LibrarySettings,
    pub online: OnlineSettings,
    pub emulation: EmulationSettings,
    pub controllers: ControllerSettings,
    pub screen: ScreenSettings,
    pub system: SystemSettings,
}

impl Settings {
    /// The defaults.
    pub fn new(paths: &AppPaths) -> Settings {
        let on_off = vec![true, false];
        Settings {
            library: LibrarySettings {
                download_target: Setting::new("library.download_target", None, Vec::new()),
                titles_under_covers: Setting::new("library.titles_under_covers", false, on_off.clone()),
                fetch_new: Setting::new("library.fetch_new", true, on_off.clone()),
                device_folders: Setting::new(
                    "library.device_folders",
                    Arc::from([paths.data.join("games")]),
                    Vec::new(),
                ),
            },
            online: OnlineSettings {
                confirmed: Setting::new("online.confirmed", false, on_off.clone()),
                sources_off: Setting::new("online.sources_off", Arc::from([]), Vec::new()),
                providers_off: Setting::new("online.providers_off", Arc::from([]), Vec::new()),
                list_updates: Setting::new(
                    "online.list_updates",
                    ListUpdates::Weekly,
                    vec![ListUpdates::Weekly, ListUpdates::ByHand],
                ),
            },
            emulation: EmulationSettings {
                picture: Setting::new(
                    "emulation.picture",
                    Picture::SharpPixels,
                    vec![Picture::SharpPixels, Picture::FillScreen],
                ),
                machine: Setting::new(
                    "emulation.machine",
                    MachineProfile::A500,
                    vec![
                        MachineProfile::A500,
                        MachineProfile::A500Plus,
                        MachineProfile::A600,
                        MachineProfile::A1200,
                        MachineProfile::A1200Fast,
                    ],
                ),
                video: Setting::new(
                    "emulation.video",
                    VideoStandard::Pal,
                    vec![VideoStandard::Pal, VideoStandard::Ntsc],
                ),
                rom_folder: Setting::new("emulation.rom_folder", None, Vec::new()),
            },
            controllers: ControllerSettings {
                confirm_with: Setting::new(
                    "controllers.confirm_with",
                    ConfirmButton::Bottom,
                    vec![ConfirmButton::Bottom, ConfirmButton::Right],
                ),
            },
            screen: ScreenSettings {
                fullscreen: Setting::new("screen.fullscreen", true, on_off.clone()),
                fit: Setting::new("screen.fit", 0, (0..=5).collect()),
                motion: Setting::new("screen.motion", Motion::Full, vec![Motion::Full, Motion::Reduced]),
                sounds: Setting::new("screen.sounds", true, on_off.clone()),
                hints: Setting::new("screen.hints", true, on_off),
            },
            system: SystemSettings { language: Setting::new("system.language", Language(*b"en"), Vec::new()) },
        }
    }

    pub fn all(&self) -> Vec<&dyn AnySetting> {
        todo!()
    }
}

/// Settings › Library.
pub struct LibrarySettings {
    /// Where downloads go; none: ask when there is more than one writable source.
    pub download_target: Setting<Option<SourceId>>,
    pub titles_under_covers: Setting<bool>,
    /// Fetch game info for new games.
    pub fetch_new: Setting<bool>,
    /// The folders of "This device".
    pub device_folders: Setting<Arc<[PathBuf]>>,
}

/// Settings › Online.
pub struct OnlineSettings {
    /// The user has confirmed the online switch once.
    pub confirmed: Setting<bool>,
    /// Online sources switched off.
    pub sources_off: Setting<Arc<[OnlineKey]>>,
    /// Game-info sources switched off.
    pub providers_off: Setting<Arc<[ProviderId]>>,
    pub list_updates: Setting<ListUpdates>,
}

/// When online lists are fetched again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ListUpdates {
    Weekly,
    ByHand,
}

/// Settings › Emulation.
pub struct EmulationSettings {
    pub picture: Setting<Picture>,
    /// The machine for games without own settings.
    pub machine: Setting<MachineProfile>,
    pub video: Setting<VideoStandard>,
    /// A further folder with ROM files.
    pub rom_folder: Setting<Option<PathBuf>>,
}

/// How the emulator scales the picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Picture {
    SharpPixels,
    FillScreen,
}

/// Settings › Controllers.
pub struct ControllerSettings {
    pub confirm_with: Setting<ConfirmButton>,
}

/// Which face button confirms.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ConfirmButton {
    Bottom,
    Right,
}

/// Settings › Screen and sound.
pub struct ScreenSettings {
    pub fullscreen: Setting<bool>,
    /// Screen fit in percent, 0–5.
    pub fit: Setting<u8>,
    pub motion: Setting<Motion>,
    pub sounds: Setting<bool>,
    /// Button hints on or off.
    pub hints: Setting<bool>,
}

/// Full or reduced motion.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Motion {
    Full,
    Reduced,
}

/// Settings › System.
pub struct SystemSettings {
    pub language: Setting<Language>,
}
