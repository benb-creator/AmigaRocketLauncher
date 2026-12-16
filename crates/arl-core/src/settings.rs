use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use arl_model::{
    Language, MachineProfile, OnlineKey, ProviderId, SourceId, StickId, VideoStandard,
};
use arl_observable::{Subscription, Subscriptions, Turn, Value};
use arl_platform::AppPaths;
use arl_store::files::SettingsFile;

use crate::jobs::file::DeviceFile;
use crate::{Jobs, Notices};

/// One setting: a key, an observable value and the values it allows.
pub struct Setting<T> {
    key: &'static str,
    value: Value<T>,
    /// Empty for settings with an open range of values (folders, sources).
    allowed: Vec<T>,
}

impl<T: Clone + PartialEq + 'static> Setting<T> {
    pub fn new(key: &'static str, value: T, allowed: Vec<T>) -> Setting<T> {
        Setting {
            key,
            value: Value::new(value),
            allowed,
        }
    }

    pub fn key(&self) -> &'static str {
        self.key
    }

    pub fn value(&self) -> &Value<T> {
        &self.value
    }

    /// A value outside `allowed()` is ignored.
    pub fn set(&self, value: T) {
        if !self.allowed.is_empty() && !self.allowed.contains(&value) {
            log::warn!("{} does not allow this value", self.key);
            return;
        }
        self.value.set(value);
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
    /// Text that is no value of the setting, or a value it does not allow, is ignored.
    fn set(&self, value: &SettingText);
    /// Calls `listener` after every change of the value.
    fn subscribe(&self, listener: Box<dyn Fn()>) -> Subscription;
}

impl<T: SettingValue> AnySetting for Setting<T> {
    fn key(&self) -> &'static str {
        self.key
    }

    fn get(&self) -> SettingText {
        self.value.get().text()
    }

    fn allowed(&self) -> Vec<SettingText> {
        self.allowed.iter().map(T::text).collect()
    }

    fn set(&self, value: &SettingText) {
        match T::parse(&value.0) {
            Some(value) => Setting::set(self, value),
            None => log::warn!("{} is no value of {}", value.0, self.key),
        }
    }

    fn subscribe(&self, listener: Box<dyn Fn()>) -> Subscription {
        self.value.changed().subscribe(move |_| listener())
    }
}

/// The stored form of a setting value: "on", "weekly", "de"; the UI turns it into words.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SettingText(pub Arc<str>);

impl From<&str> for SettingText {
    fn from(text: &str) -> SettingText {
        SettingText(Arc::from(text))
    }
}

/// A value a setting holds, with its text form; lists have one item per line.
pub trait SettingValue: Clone + PartialEq + 'static {
    fn text(&self) -> SettingText;
    /// None for text that is no value of this type.
    fn parse(text: &str) -> Option<Self>;
}

impl SettingValue for bool {
    fn text(&self) -> SettingText {
        SettingText::from(if *self { "on" } else { "off" })
    }

    fn parse(text: &str) -> Option<bool> {
        match text {
            "on" => Some(true),
            "off" => Some(false),
            _ => None,
        }
    }
}

impl SettingValue for u8 {
    fn text(&self) -> SettingText {
        SettingText::from(self.to_string().as_str())
    }

    fn parse(text: &str) -> Option<u8> {
        text.parse().ok()
    }
}

impl SettingValue for Language {
    fn text(&self) -> SettingText {
        SettingText::from(self.to_string().as_str())
    }

    fn parse(text: &str) -> Option<Language> {
        Language::parse(text)
    }
}

/// "" for none, "device", "stick:<uuid>", "online:<key>".
impl SettingValue for Option<SourceId> {
    fn text(&self) -> SettingText {
        let text = match self {
            None => String::new(),
            Some(SourceId::Device) => "device".to_string(),
            Some(SourceId::Stick(id)) => format!("stick:{id}"),
            Some(SourceId::Online(key)) => format!("online:{}", key.0),
        };
        SettingText::from(text.as_str())
    }

    fn parse(text: &str) -> Option<Option<SourceId>> {
        match text.split_once(':') {
            _ if text.is_empty() => Some(None),
            _ if text == "device" => Some(Some(SourceId::Device)),
            Some(("stick", id)) => StickId::parse(id).map(|id| Some(SourceId::Stick(id))),
            Some(("online", key)) if !key.is_empty() => {
                Some(Some(SourceId::Online(OnlineKey(Arc::from(key)))))
            }
            _ => None,
        }
    }
}

/// "" for none. A path that is no UTF-8 loses the bytes that are not.
impl SettingValue for Option<PathBuf> {
    fn text(&self) -> SettingText {
        let text = self
            .as_ref()
            .map(|path| path.to_string_lossy())
            .unwrap_or_default();
        SettingText::from(&*text)
    }

    fn parse(text: &str) -> Option<Option<PathBuf>> {
        Some((!text.is_empty()).then(|| PathBuf::from(text)))
    }
}

impl SettingValue for Arc<[PathBuf]> {
    fn text(&self) -> SettingText {
        let lines: Vec<_> = self.iter().map(|path| path.to_string_lossy()).collect();
        SettingText::from(lines.join("\n").as_str())
    }

    fn parse(text: &str) -> Option<Arc<[PathBuf]>> {
        Some(
            text.lines()
                .filter(|line| !line.is_empty())
                .map(PathBuf::from)
                .collect(),
        )
    }
}

/// A stick the user chose for games, with its name then, to list it also while it is out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChosenStick {
    pub id: StickId,
    pub name: Arc<str>,
}

/// One stick per line: its id, a space, its name.
impl SettingValue for Arc<[ChosenStick]> {
    fn text(&self) -> SettingText {
        let lines: Vec<String> = (self.iter())
            .map(|stick| format!("{} {}", stick.id, stick.name))
            .collect();
        SettingText::from(lines.join("\n").as_str())
    }

    /// Lines that start with no stick id are left out.
    fn parse(text: &str) -> Option<Arc<[ChosenStick]>> {
        let stick = |line: &str| {
            let (id, name) = line.split_once(' ').unwrap_or((line, ""));
            Some(ChosenStick {
                id: StickId::parse(id)?,
                name: name.into(),
            })
        };
        Some(text.lines().filter_map(stick).collect())
    }
}

impl SettingValue for Arc<[OnlineKey]> {
    fn text(&self) -> SettingText {
        let lines: Vec<&str> = self.iter().map(|key| &*key.0).collect();
        SettingText::from(lines.join("\n").as_str())
    }

    fn parse(text: &str) -> Option<Arc<[OnlineKey]>> {
        Some(
            text.lines()
                .filter(|line| !line.is_empty())
                .map(|key| OnlineKey(Arc::from(key)))
                .collect(),
        )
    }
}

impl SettingValue for Arc<[ProviderId]> {
    fn text(&self) -> SettingText {
        let lines: Vec<&str> = self.iter().map(|id| &*id.0).collect();
        SettingText::from(lines.join("\n").as_str())
    }

    fn parse(text: &str) -> Option<Arc<[ProviderId]>> {
        Some(
            text.lines()
                .filter(|line| !line.is_empty())
                .map(|id| ProviderId(Arc::from(id)))
                .collect(),
        )
    }
}

/// Text forms of enums: one word per value.
macro_rules! setting_words {
    ($($type:ty { $($value:path => $word:literal),* $(,)? })*) => {$(
        impl SettingValue for $type {
            fn text(&self) -> SettingText {
                SettingText::from(match self { $($value => $word),* })
            }

            fn parse(text: &str) -> Option<$type> {
                match text {
                    $($word => Some($value),)*
                    _ => None,
                }
            }
        }
    )*};
}

setting_words! {
    ListUpdates { ListUpdates::Weekly => "weekly", ListUpdates::ByHand => "by-hand" }
    Picture { Picture::SharpPixels => "sharp-pixels", Picture::FillScreen => "fill-screen" }
    ConfirmButton { ConfirmButton::Bottom => "bottom", ConfirmButton::Right => "right" }
    Motion { Motion::Full => "full", Motion::Reduced => "reduced" }
    VideoStandard { VideoStandard::Pal => "pal", VideoStandard::Ntsc => "ntsc" }
    MachineProfile {
        MachineProfile::A500 => "a500",
        MachineProfile::A500Plus => "a500-plus",
        MachineProfile::A600 => "a600",
        MachineProfile::A1200 => "a1200",
        MachineProfile::A1200Fast => "a1200-fast",
        MachineProfile::Cd32 => "cd32",
        MachineProfile::Cdtv => "cdtv",
    }
}

/// All settings, in the groups of the Settings screen.
pub struct Settings {
    pub library: LibrarySettings,
    pub online: OnlineSettings,
    pub emulation: EmulationSettings,
    pub controllers: ControllerSettings,
    pub screen: ScreenSettings,
    pub system: SystemSettings,
    /// `settings.json` with what it holds, when the settings are stored.
    file: Option<(DeviceFile, RefCell<SettingsFile>)>,
    saving: RefCell<Subscriptions>,
}

impl Settings {
    /// The defaults; a kiosk (`ARL_KIOSK`) starts full screen with `~/Amiga games` and scans every
    /// stick, a desktop starts in a window without game folders (the first start asks for them).
    pub fn new(paths: &AppPaths, kiosk: bool) -> Settings {
        let on_off = vec![true, false];
        Settings {
            library: LibrarySettings {
                download_target: Setting::new("library.download_target", None, Vec::new()),
                titles_under_covers: Setting::new(
                    "library.titles_under_covers",
                    false,
                    on_off.clone(),
                ),
                fetch_new: Setting::new("library.fetch_new", true, on_off.clone()),
                device_folders: Setting::new(
                    "library.device_folders",
                    match kiosk {
                        true => Arc::from([paths.games.clone()]),
                        false => Arc::from([]),
                    },
                    Vec::new(),
                ),
                all_sticks: Setting::new("library.all_sticks", kiosk, on_off.clone()),
                chosen_sticks: Setting::new("library.chosen_sticks", Arc::from([]), Vec::new()),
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
                fullscreen: Setting::new("screen.fullscreen", kiosk, on_off.clone()),
                fit: Setting::new("screen.fit", 0, (0..=5).collect()),
                motion: Setting::new(
                    "screen.motion",
                    Motion::Full,
                    vec![Motion::Full, Motion::Reduced],
                ),
                sounds: Setting::new("screen.sounds", true, on_off.clone()),
                hints: Setting::new("screen.hints", true, on_off),
            },
            system: SystemSettings {
                language: Setting::new("system.language", Language(*b"en"), Vec::new()),
            },
            file: None,
            saving: RefCell::new(Subscriptions::default()),
        }
    }

    /// The settings of `<config>/settings.json` over the defaults; each change is saved at the end
    /// of its turn. Values that are not allowed are skipped; unknown keys are kept in the file.
    pub fn open(
        paths: &AppPaths,
        kiosk: bool,
        turn: &Rc<Turn>,
        jobs: &Rc<Jobs>,
        notices: &Rc<Notices>,
    ) -> Rc<Settings> {
        let file = DeviceFile::new(paths.config.join(SettingsFile::NAME), turn, jobs, notices);
        let stored = SettingsFile::read(file.path()).unwrap_or_else(|error| {
            log::warn!("{}: {error}; using the defaults", file.path().display());
            SettingsFile::default()
        });
        let settings = Settings::new(paths, kiosk);
        let defaults: Rc<[SettingText]> =
            settings.all().iter().map(|setting| setting.get()).collect();
        for setting in settings.all() {
            if let Some(text) = stored.get(setting.key()) {
                setting.set(&SettingText::from(text));
            }
        }
        let settings = Rc::new(Settings {
            file: Some((file, RefCell::new(stored))),
            ..settings
        });
        let this = Rc::downgrade(&settings);
        for setting in settings.all() {
            let (this, defaults) = (this.clone(), defaults.clone());
            settings
                .saving
                .borrow_mut()
                .add(setting.subscribe(Box::new(move || {
                    if let Some(settings) = this.upgrade() {
                        settings.save(&defaults);
                    }
                })));
        }
        settings
    }

    pub fn all(&self) -> Vec<&dyn AnySetting> {
        let Settings {
            library,
            online,
            emulation,
            controllers,
            screen,
            system,
            ..
        } = self;
        vec![
            &library.download_target,
            &library.titles_under_covers,
            &library.fetch_new,
            &library.device_folders,
            &library.all_sticks,
            &library.chosen_sticks,
            &online.confirmed,
            &online.sources_off,
            &online.providers_off,
            &online.list_updates,
            &emulation.picture,
            &emulation.machine,
            &emulation.video,
            &emulation.rom_folder,
            &controllers.confirm_with,
            &screen.fullscreen,
            &screen.fit,
            &screen.motion,
            &screen.sounds,
            &screen.hints,
            &system.language,
        ]
    }

    /// Stores the settings that differ from `defaults` (in the order of `all()`), so a changed
    /// default reaches the user.
    fn save(&self, defaults: &[SettingText]) {
        let Some((file, stored)) = &self.file else {
            return;
        };
        let mut stored = stored.borrow_mut();
        for (setting, default) in self.all().into_iter().zip(defaults) {
            let text = setting.get();
            if text == *default {
                stored.remove(setting.key());
            } else {
                stored.set(setting.key(), &text.0);
            }
        }
        let content = stored.clone();
        file.save(move |path| content.write(path));
    }
}

/// Settings › Library.
pub struct LibrarySettings {
    /// Where downloads go; none: ask when there is more than one writable source.
    pub download_target: Setting<Option<SourceId>>,
    pub titles_under_covers: Setting<bool>,
    /// Fetch game info for new games.
    pub fetch_new: Setting<bool>,
    /// The user's game folders: the device source (`SourceId::Device`); downloads go into the first.
    pub device_folders: Setting<Arc<[PathBuf]>>,
    /// Every USB stick is scanned; off (on a desktop), only the chosen ones.
    pub all_sticks: Setting<bool>,
    /// The sticks the user chose for games.
    pub chosen_sticks: Setting<Arc<[ChosenStick]>>,
}

impl LibrarySettings {
    /// Adds game folders that are not there yet, after the others.
    pub fn add_folders(&self, folders: impl IntoIterator<Item = PathBuf>) {
        let mut all = self.device_folders.value().get().to_vec();
        let count = all.len();
        for folder in folders {
            if !all.contains(&folder) {
                all.push(folder);
            }
        }
        if all.len() > count {
            self.device_folders.set(all.into());
        }
    }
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

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::fs;
    use std::path::Path;

    use super::*;
    use crate::context::TestHome;
    use crate::{Environment, Jobs};

    #[test]
    fn every_setting_has_its_own_key_and_its_values_survive_their_text() {
        let settings = Settings::new(&AppPaths::portable(Path::new("/home/arl")), false);
        let all = settings.all();
        let keys: HashSet<_> = all.iter().map(|setting| setting.key()).collect();
        assert_eq!(keys.len(), all.len());
        for setting in all {
            let default = setting.get();
            for value in setting.allowed() {
                setting.set(&value);
                assert_eq!(setting.get(), value, "{}", setting.key());
            }
            setting.set(&default);
            assert_eq!(setting.get(), default, "{}", setting.key());
        }
    }

    #[test]
    fn open_values_survive_their_text() {
        let stick = Some(SourceId::Stick(StickId([0x6f; 16])));
        let online = Some(SourceId::Online(OnlineKey("archive.org".into())));
        for value in [None, Some(SourceId::Device), stick, online] {
            assert_eq!(<Option<SourceId>>::parse(&value.text().0), Some(value));
        }
        let folders: Arc<[PathBuf]> = Arc::from([PathBuf::from("/a b/games"), PathBuf::from("/c")]);
        assert_eq!(<Arc<[PathBuf]>>::parse(&folders.text().0), Some(folders));
        let none: Arc<[OnlineKey]> = Arc::from([]);
        assert_eq!(<Arc<[OnlineKey]>>::parse(&none.text().0), Some(none));
        assert_eq!(<Option<PathBuf>>::parse(""), Some(None));
        assert_eq!(<Option<SourceId>>::parse("stick:nonsense"), None);
        assert_eq!(<Option<SourceId>>::parse("online:"), None);
        assert_eq!(bool::parse("yes"), None);
        assert_eq!(
            MachineProfile::parse("a1200-fast"),
            Some(MachineProfile::A1200Fast)
        );
    }

    #[test]
    fn text_that_is_no_value_or_a_value_not_allowed_is_ignored() {
        let settings = Settings::new(&AppPaths::portable(Path::new("/home/arl")), false);
        let fit: &dyn AnySetting = &settings.screen.fit;
        fit.set(&SettingText::from("3"));
        fit.set(&SettingText::from("9"));
        fit.set(&SettingText::from("three"));
        assert_eq!(settings.screen.fit.value().get(), 3);
        settings.screen.fit.set(6);
        assert_eq!(settings.screen.fit.value().get(), 3);
        settings.system.language.set(Language(*b"de"));
        assert_eq!(settings.system.language.value().get(), Language(*b"de"));
    }

    #[test]
    fn only_changed_settings_are_stored_bad_ones_skipped_unknown_ones_kept() {
        let home = TestHome::new("settings");
        let environment = Environment::for_tests(home.path());
        let file = environment.paths.config.join("settings.json");
        fs::create_dir_all(&environment.paths.config).unwrap();
        fs::write(
            &file,
            r#"{"format": 1, "settings": {"screen.motion": "reduced", "screen.fit": "9", "library.fetch_new": 42, "later.key": "x"}}"#,
        )
        .unwrap();
        let (turn, jobs) = (Turn::new(), Jobs::new(&environment));
        let settings = Settings::open(&environment.paths, false, &turn, &jobs, &Notices::new());
        assert_eq!(settings.screen.motion.value().get(), Motion::Reduced);
        assert_eq!(settings.screen.fit.value().get(), 0);
        assert!(settings.library.fetch_new.value().get());

        settings.screen.sounds.set(false);
        settings.screen.sounds.set(true);
        settings.screen.sounds.set(false);
        turn.flush();
        jobs.shutdown();
        let stored: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        let expected = serde_json::json!({"format": 1, "settings": {
            "later.key": "x", "screen.motion": "reduced", "screen.sounds": "off"
        }});
        assert_eq!(stored, expected);
    }
}
