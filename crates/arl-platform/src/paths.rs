use std::path::{Path, PathBuf};

/// The folders ARL writes to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppPaths {
    /// `settings.json`, `session.json`, the controller user file.
    pub config: PathBuf,
    /// `library.sqlite`, `user-data.json`, `amiberry/`, `roms/`, `games/`.
    pub data: PathBuf,
    /// `http/`, `thumbs/`, `covers/`, `extract/`, `bulk/`.
    pub cache: PathBuf,
    pub log: PathBuf,
}

impl AppPaths {
    /// Portable mode: all four folders under one.
    pub fn portable(home: &Path) -> AppPaths {
        AppPaths {
            config: home.join("config"),
            data: home.join("data"),
            cache: home.join("cache"),
            log: home.join("log"),
        }
    }
}
