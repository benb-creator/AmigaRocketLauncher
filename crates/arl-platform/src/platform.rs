// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::AppPaths;

/// One mounted volume.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VolumeInfo {
    pub mount: PathBuf,
    pub label: String,
    pub file_system: String,
    /// The file-system serial, where the OS gives one.
    pub serial: Option<String>,
    pub capacity: u64,
    pub free: u64,
    pub read_only: bool,
    pub removable: bool,
}

/// What this platform can do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Capabilities {
    pub open_web_address: bool,
    pub power: bool,
    pub kiosk: bool,
    pub eject: bool,
}

/// The operating system (Bridge; one implementor per OS and `FakePlatform`).
pub trait Platform: Send + Sync {
    /// The four folders of `architecture.md` 7.3; all under `portable_home` in portable mode.
    fn paths(&self, portable_home: Option<&Path>) -> AppPaths;
    fn capabilities(&self) -> Capabilities;
    fn volumes(&self) -> Vec<VolumeInfo>;
    /// Mounts new partitions on kiosk systems. Default: nothing.
    fn mount_new_volumes(&self) -> Result<(), PlatformError> {
        Ok(())
    }
    fn eject(&self, mount: &Path) -> Result<(), PlatformError>;
    /// Folders where the OS or other programs keep Kickstart ROMs.
    fn rom_folders(&self) -> Vec<PathBuf>;
    fn open_web_address(&self, address: &str) -> Result<(), PlatformError>;
    fn power(&self, action: PowerAction) -> Result<(), PlatformError>;
    fn memory_mb(&self) -> u32;
}

/// A change of the mounted volumes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VolumeEvent {
    Added(VolumeInfo),
    Removed(PathBuf),
    Changed(VolumeInfo),
}

/// Shut down or restart the device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerAction {
    ShutDown,
    Restart,
}

/// Why a platform operation failed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PlatformError {
    #[error("not supported on this platform")]
    NotSupported,
    /// The volume is in use; the technical text travels along.
    #[error("busy: {0}")]
    Busy(String),
    #[error("failed: {0}")]
    Failed(String),
}

/// The factory of platforms.
pub struct Platforms;

impl Platforms {
    pub fn native() -> Arc<dyn Platform> {
        todo!()
    }
}
