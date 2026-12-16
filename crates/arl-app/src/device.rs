use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use arl_core::DeviceProfile;
use serde_json::{Map, Value};

/// `device.json` next to the executable (route A): display backend, emulator and device class of one device.
pub struct DeviceFile {
    path: PathBuf,
}

impl DeviceFile {
    pub fn next_to(program: &Path) -> DeviceFile {
        DeviceFile {
            path: program.with_file_name("device.json"),
        }
    }

    /// The profile. Without the file every key has its default; a key with a value that cannot be read keeps its
    /// default and is logged. Relative paths with a folder count from the file's folder; a bare name is looked
    /// for on the search path.
    pub fn read(&self) -> DeviceProfile {
        let text = match fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(error) if error.kind() == ErrorKind::NotFound => return DeviceProfile::default(),
            Err(error) => {
                log::warn!("{}: {error}", self.path.display());
                return DeviceProfile::default();
            }
        };
        let mut keys = match serde_json::from_str(&text) {
            Ok(Value::Object(keys)) => keys,
            Ok(_) => Map::new(),
            Err(error) => {
                log::warn!("{}: {error}", self.path.display());
                Map::new()
            }
        };
        keys.retain(|key, value| {
            let single = Map::from_iter([(key.clone(), value.clone())]);
            let readable = serde_json::from_value::<DeviceProfile>(Value::Object(single));
            if let Err(error) = &readable {
                log::warn!("{}: {key} left out: {error}", self.path.display());
            }
            readable.is_ok()
        });
        let mut profile: DeviceProfile =
            serde_json::from_value(Value::Object(keys)).unwrap_or_default();
        let folder = self.path.parent().unwrap_or(Path::new("."));
        for path in [&mut profile.sdl_library, &mut profile.emulator_command]
            .into_iter()
            .flatten()
        {
            if path.is_relative() && path.components().count() > 1 {
                *path = folder.join(&*path);
            }
        }
        log::info!("device profile from {}: {profile:?}", self.path.display());
        profile
    }
}

#[cfg(test)]
mod tests {
    use arl_core::{DeviceClass, DisplayBackend, EmulatorKind};

    use super::*;

    fn read(name: &str, text: Option<&str>) -> DeviceProfile {
        let folder = std::env::temp_dir().join(format!("arl-app-{name}-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        if let Some(text) = text {
            fs::write(folder.join("device.json"), text).unwrap();
        }
        let profile = DeviceFile::next_to(&folder.join("arl")).read();
        fs::remove_dir_all(&folder).unwrap();
        profile
    }

    #[test]
    fn the_example_of_the_appendix_is_read() {
        let profile = read(
            "device-example",
            Some(
                r#"{ "format": 1,
                     "display": "sdl2", "sdl_library": "/usr/lib/libSDL2-2.0.so.0",
                     "emulator": "amiberry-lite", "emulator_command": "/mnt/ARL/emulator/amiberry",
                     "device_class": "small", "kiosk": true }"#,
            ),
        );
        assert_eq!(
            profile,
            DeviceProfile {
                format: 1,
                display: Some(DisplayBackend::Sdl2),
                sdl_library: Some("/usr/lib/libSDL2-2.0.so.0".into()),
                emulator: Some(EmulatorKind::AmiberryLite),
                emulator_command: Some("/mnt/ARL/emulator/amiberry".into()),
                device_class: Some(DeviceClass::Small),
                kiosk: true,
            }
        );
    }

    #[test]
    fn without_a_file_everything_is_default() {
        assert_eq!(read("device-none", None), DeviceProfile::default());
        assert_eq!(
            read("device-damaged", Some("{ \"kiosk\": tr")),
            DeviceProfile::default()
        );
        assert_eq!(
            read("device-list", Some("[1, 2]")),
            DeviceProfile::default()
        );
    }

    #[test]
    fn a_wrong_value_costs_only_its_key() {
        let profile = read(
            "device-wrong",
            Some(
                r#"{ "display": "sdl4", "kiosk": "yes", "device_class": "large", "colour": "red" }"#,
            ),
        );
        assert_eq!(profile.display, None);
        assert!(!profile.kiosk);
        assert_eq!(profile.device_class, Some(DeviceClass::Large));
    }

    #[test]
    fn paths_with_a_folder_count_from_the_file() {
        let profile = read(
            "device-paths",
            Some(
                r#"{ "emulator_command": "emulator/amiberry", "sdl_library": "libSDL2-2.0.so.0" }"#,
            ),
        );
        let command = profile.emulator_command.unwrap();
        assert!(command.is_absolute() && command.ends_with("emulator/amiberry"));
        assert_eq!(profile.sdl_library, Some("libSDL2-2.0.so.0".into()));
    }
}
