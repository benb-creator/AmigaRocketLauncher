// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::{AppPaths, Capabilities, Platform, PlatformError, PowerAction, VolumeInfo};

/// A platform for tests: volumes and ROM folders are set by the test; calls are recorded.
pub struct FakePlatform {
    home: PathBuf,
    volumes: Mutex<Vec<VolumeInfo>>,
    rom_folders: Mutex<Vec<PathBuf>>,
    ejected: Mutex<Vec<PathBuf>>,
}

impl FakePlatform {
    /// A platform whose paths are all under `home`.
    pub fn new(home: &Path) -> FakePlatform {
        FakePlatform {
            home: home.to_path_buf(),
            volumes: Mutex::new(Vec::new()),
            rom_folders: Mutex::new(Vec::new()),
            ejected: Mutex::new(Vec::new()),
        }
    }

    pub fn set_volumes(&self, volumes: Vec<VolumeInfo>) {
        todo!()
    }

    pub fn set_rom_folders(&self, folders: Vec<PathBuf>) {
        todo!()
    }
}

impl Platform for FakePlatform {
    fn paths(&self, portable_home: Option<&Path>) -> AppPaths {
        todo!()
    }

    fn capabilities(&self) -> Capabilities {
        todo!()
    }

    fn volumes(&self) -> Vec<VolumeInfo> {
        todo!()
    }

    fn eject(&self, mount: &Path) -> Result<(), PlatformError> {
        todo!()
    }

    fn rom_folders(&self) -> Vec<PathBuf> {
        todo!()
    }

    fn open_web_address(&self, address: &str) -> Result<(), PlatformError> {
        todo!()
    }

    fn power(&self, action: PowerAction) -> Result<(), PlatformError> {
        todo!()
    }

    fn memory_mb(&self) -> u32 {
        todo!()
    }
}
