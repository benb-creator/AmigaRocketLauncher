use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::AppPaths;

/// One mounted volume.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VolumeInfo {
    pub mount: PathBuf,
    /// The file-system label; empty when it has none or the OS does not tell.
    pub label: String,
    pub file_system: String,
    /// The file-system serial, where the OS gives one.
    pub serial: Option<String>,
    pub capacity: u64,
    pub free: u64,
    pub read_only: bool,
    pub removable: bool,
}

impl VolumeInfo {
    /// Whether `other` is this volume, maybe with other free space or write access.
    pub fn is_same_volume(&self, other: &VolumeInfo) -> bool {
        self.mount == other.mount
            && self.serial == other.serial
            && self.label == other.label
            && self.capacity == other.capacity
            && self.file_system == other.file_system
            && self.removable == other.removable
    }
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
    /// The installed memory in MiB; 0 when unknown.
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
    /// The platform of the OS this program was built for.
    pub fn native() -> Arc<dyn Platform> {
        #[cfg(target_os = "linux")]
        let platform = crate::linux::LinuxPlatform::native();
        #[cfg(windows)]
        let platform = crate::windows::WindowsPlatform;
        #[cfg(target_os = "macos")]
        let platform = crate::macos::MacPlatform;
        Arc::new(platform)
    }
}
