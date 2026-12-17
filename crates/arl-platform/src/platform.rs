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
    /// It notices USB sticks that come and go.
    pub sticks: bool,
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
    /// The seconds the local time zone is ahead of UTC at `at` (seconds since 1970). Default: 0.
    fn utc_offset(&self, _at: i64) -> i64 {
        0
    }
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
    /// The platform of the OS this program was built for. `ARL_VOLUMES=<folder>` (development) makes
    /// each folder in that folder a mounted stick.
    pub fn native() -> Arc<dyn Platform> {
        #[cfg(target_os = "linux")]
        let platform = crate::linux::LinuxPlatform::native();
        #[cfg(windows)]
        let platform = crate::windows::WindowsPlatform;
        #[cfg(target_os = "macos")]
        let platform = crate::macos::MacPlatform::default();
        match std::env::var_os("ARL_VOLUMES") {
            Some(folder) => Arc::new(FolderVolumes {
                platform,
                folder: folder.into(),
            }),
            None => Arc::new(platform),
        }
    }
}

/// The OS's platform whose volumes are the folders in `folder`, named after them: sticks without
/// sticks, to try the program and take screenshots. A folder made or removed is a stick put in or
/// pulled out.
struct FolderVolumes<P> {
    platform: P,
    folder: PathBuf,
}

impl<P: Platform> Platform for FolderVolumes<P> {
    fn paths(&self, portable_home: Option<&Path>) -> AppPaths {
        self.platform.paths(portable_home)
    }

    fn capabilities(&self) -> Capabilities {
        self.platform.capabilities()
    }

    fn volumes(&self) -> Vec<VolumeInfo> {
        let Ok(entries) = std::fs::read_dir(&self.folder) else {
            return Vec::new();
        };
        let mut volumes: Vec<VolumeInfo> = (entries.flatten())
            .filter(|entry| entry.path().is_dir())
            .map(|entry| {
                crate::FakePlatform::stick(&entry.path(), &entry.file_name().to_string_lossy())
            })
            .collect();
        volumes.sort_by(|a, b| a.mount.cmp(&b.mount));
        volumes
    }

    fn eject(&self, _mount: &Path) -> Result<(), PlatformError> {
        Ok(())
    }

    fn rom_folders(&self) -> Vec<PathBuf> {
        self.platform.rom_folders()
    }

    fn open_web_address(&self, address: &str) -> Result<(), PlatformError> {
        self.platform.open_web_address(address)
    }

    fn power(&self, action: PowerAction) -> Result<(), PlatformError> {
        self.platform.power(action)
    }

    fn memory_mb(&self) -> u32 {
        self.platform.memory_mb()
    }

    fn utc_offset(&self, at: i64) -> i64 {
        self.platform.utc_offset(at)
    }
}
