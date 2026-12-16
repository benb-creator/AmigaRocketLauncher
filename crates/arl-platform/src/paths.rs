use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The folders ARL writes to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppPaths {
    /// `settings.json`, `session.json`, the controller user file.
    pub config: PathBuf,
    /// `library.sqlite`, `user-data.json`, `amiberry/`, `roms/`.
    pub data: PathBuf,
    /// `http/`, `thumbs/`, `covers/`, `extract/`, `bulk/`.
    pub cache: PathBuf,
    pub log: PathBuf,
    /// The game folder a kiosk starts with: `~/Amiga games`, in portable mode in the portable folder.
    pub games: PathBuf,
}

impl AppPaths {
    /// The name of a kiosk's game folder in the home folder.
    const GAMES: &str = "Amiga games";

    /// Portable mode: all four folders under one.
    pub fn portable(home: &Path) -> AppPaths {
        AppPaths {
            config: home.join("config"),
            data: home.join("data"),
            cache: home.join("cache"),
            log: home.join("log"),
            games: home.join(Self::GAMES),
        }
    }

    /// The folder of portable mode: `home` (`--home` or `ARL_HOME`) when given, else the folder of
    /// `program` (the executable) when it holds a file `arl.portable`.
    pub fn portable_home(home: Option<&Path>, program: &Path) -> Option<PathBuf> {
        match home {
            Some(home) => Some(home.to_path_buf()),
            None => program
                .parent()
                .filter(|folder| folder.join("arl.portable").is_file())
                .map(Path::to_path_buf),
        }
    }

    /// The XDG base directories; `var` reads an environment variable.
    pub fn linux(home: &Path, var: impl Fn(&str) -> Option<OsString>) -> AppPaths {
        // The XDG specification ignores values that are not absolute paths.
        let base = |name: &str, default: &str| {
            var(name)
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .unwrap_or_else(|| home.join(default))
                .join("amiga-rocket-launcher")
        };
        AppPaths {
            config: base("XDG_CONFIG_HOME", ".config"),
            data: base("XDG_DATA_HOME", ".local/share"),
            cache: base("XDG_CACHE_HOME", ".cache"),
            log: base("XDG_STATE_HOME", ".local/state").join("log"),
            games: home.join(Self::GAMES),
        }
    }

    /// `%APPDATA%` and `%LOCALAPPDATA%`; `var` reads an environment variable.
    pub fn windows(home: &Path, var: impl Fn(&str) -> Option<OsString>) -> AppPaths {
        let base = |name: &str, default: &str| {
            var(name)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join("AppData").join(default))
                .join("AmigaRocketLauncher")
        };
        let roaming = base("APPDATA", "Roaming");
        let local = base("LOCALAPPDATA", "Local");
        AppPaths {
            config: roaming.join("config"),
            data: roaming.join("data"),
            cache: local.join("cache"),
            log: local.join("log"),
            games: home.join(Self::GAMES),
        }
    }

    /// The folders of `~/Library`.
    pub fn macos(home: &Path) -> AppPaths {
        let library = home.join("Library");
        let support = library
            .join("Application Support")
            .join("Amiga Rocket Launcher");
        AppPaths {
            config: support.join("config"),
            data: support.join("data"),
            cache: library.join("Caches").join("Amiga Rocket Launcher"),
            log: library.join("Logs").join("Amiga Rocket Launcher"),
            games: home.join(Self::GAMES),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::fs;

    use super::*;

    fn vars(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> {
        let map: HashMap<String, OsString> = pairs
            .iter()
            .map(|(name, value)| (name.to_string(), OsString::from(value)))
            .collect();
        move |name| map.get(name).cloned()
    }

    #[test]
    fn linux_defaults_follow_xdg() {
        let home = Path::new("/home/amy");
        let paths = AppPaths::linux(home, vars(&[]));
        assert_eq!(paths.config, home.join(".config/amiga-rocket-launcher"));
        assert_eq!(paths.data, home.join(".local/share/amiga-rocket-launcher"));
        assert_eq!(paths.cache, home.join(".cache/amiga-rocket-launcher"));
        assert_eq!(
            paths.log,
            home.join(".local/state/amiga-rocket-launcher/log")
        );
    }

    #[test]
    fn linux_uses_absolute_xdg_variables_only() {
        let paths = AppPaths::linux(
            Path::new("/home/amy"),
            vars(&[
                ("XDG_CONFIG_HOME", "/cfg"),
                ("XDG_DATA_HOME", "relative/data"),
                ("XDG_CACHE_HOME", ""),
                ("XDG_STATE_HOME", "/state"),
            ]),
        );
        assert_eq!(paths.config, Path::new("/cfg/amiga-rocket-launcher"));
        assert_eq!(
            paths.data,
            Path::new("/home/amy/.local/share/amiga-rocket-launcher")
        );
        assert_eq!(
            paths.cache,
            Path::new("/home/amy/.cache/amiga-rocket-launcher")
        );
        assert_eq!(paths.log, Path::new("/state/amiga-rocket-launcher/log"));
    }

    #[test]
    fn windows_uses_roaming_and_local_app_data() {
        let paths = AppPaths::windows(
            Path::new("/users/amy"),
            vars(&[
                ("APPDATA", "/users/amy/roam"),
                ("LOCALAPPDATA", "/users/amy/loc"),
            ]),
        );
        let roaming = Path::new("/users/amy/roam/AmigaRocketLauncher");
        let local = Path::new("/users/amy/loc/AmigaRocketLauncher");
        assert_eq!(paths.config, roaming.join("config"));
        assert_eq!(paths.data, roaming.join("data"));
        assert_eq!(paths.cache, local.join("cache"));
        assert_eq!(paths.log, local.join("log"));
    }

    #[test]
    fn windows_without_variables_uses_the_profile() {
        let home = Path::new("/users/amy");
        let paths = AppPaths::windows(home, vars(&[("APPDATA", "")]));
        assert!(
            paths
                .config
                .starts_with(home.join("AppData").join("Roaming"))
        );
        assert!(paths.cache.starts_with(home.join("AppData").join("Local")));
    }

    #[test]
    fn macos_uses_the_library() {
        let home = Path::new("/Users/amy");
        let paths = AppPaths::macos(home);
        let support = home.join("Library/Application Support/Amiga Rocket Launcher");
        assert_eq!(paths.config, support.join("config"));
        assert_eq!(paths.data, support.join("data"));
        assert_eq!(
            paths.cache,
            home.join("Library/Caches/Amiga Rocket Launcher")
        );
        assert_eq!(paths.log, home.join("Library/Logs/Amiga Rocket Launcher"));
    }

    #[test]
    fn portable_puts_four_different_folders_under_home() {
        let home = Path::new("/media/stick/ARL");
        let paths = AppPaths::portable(home);
        let all = [&paths.config, &paths.data, &paths.cache, &paths.log];
        assert!(all.iter().all(|folder| folder.starts_with(home)));
        assert!(
            all.iter()
                .enumerate()
                .all(|(i, a)| all[i + 1..].iter().all(|b| a != b))
        );
    }

    #[test]
    fn portable_home_from_argument_or_marker_file() {
        let folder =
            std::env::temp_dir().join(format!("arl-platform-paths-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let program = folder.join("arl");

        assert_eq!(AppPaths::portable_home(None, &program), None);
        let given = Path::new("/somewhere/else");
        assert_eq!(
            AppPaths::portable_home(Some(given), &program).as_deref(),
            Some(given)
        );

        fs::write(folder.join("arl.portable"), b"").unwrap();
        assert_eq!(
            AppPaths::portable_home(None, &program),
            Some(folder.clone())
        );
        assert_eq!(
            AppPaths::portable_home(Some(given), &program).as_deref(),
            Some(given)
        );
        fs::remove_dir_all(&folder).unwrap();
    }
}
