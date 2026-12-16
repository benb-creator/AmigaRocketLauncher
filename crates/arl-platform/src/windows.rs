//! `WindowsPlatform`: paths only; volumes, eject, ROM folders and the rest follow with task T56.

use std::env;
use std::path::{Path, PathBuf};

use crate::{AppPaths, Capabilities, Platform, PlatformError, PowerAction, VolumeInfo};

/// Windows.
pub struct WindowsPlatform;

impl Platform for WindowsPlatform {
    fn paths(&self, portable_home: Option<&Path>) -> AppPaths {
        match portable_home {
            Some(home) => AppPaths::portable(home),
            None => AppPaths::windows(&env::home_dir().unwrap_or_default(), |name| {
                env::var_os(name)
            }),
        }
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities::default()
    }

    fn volumes(&self) -> Vec<VolumeInfo> {
        Vec::new()
    }

    fn eject(&self, _mount: &Path) -> Result<(), PlatformError> {
        Err(PlatformError::NotSupported)
    }

    fn rom_folders(&self) -> Vec<PathBuf> {
        Vec::new()
    }

    fn open_web_address(&self, _address: &str) -> Result<(), PlatformError> {
        Err(PlatformError::NotSupported)
    }

    fn power(&self, _action: PowerAction) -> Result<(), PlatformError> {
        Err(PlatformError::NotSupported)
    }

    fn memory_mb(&self) -> u32 {
        0
    }
}
