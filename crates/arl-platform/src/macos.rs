//! `MacPlatform`: paths only; volumes, eject, ROM folders and the rest follow with task T57.

use std::env;
use std::path::{Path, PathBuf};

use crate::{AppPaths, Capabilities, Platform, PlatformError, PowerAction, VolumeInfo};

/// macOS.
pub struct MacPlatform;

impl Platform for MacPlatform {
    fn paths(&self, portable_home: Option<&Path>) -> AppPaths {
        match portable_home {
            Some(home) => AppPaths::portable(home),
            None => AppPaths::macos(&env::home_dir().unwrap_or_default()),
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
