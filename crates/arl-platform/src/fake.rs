use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::{AppPaths, Capabilities, Platform, PlatformError, PowerAction, VolumeInfo};

/// A platform for tests: volumes, ROM folders, capabilities and memory are set by the test; calls are recorded.
pub struct FakePlatform {
    home: PathBuf,
    state: Mutex<State>,
}

struct State {
    volumes: Vec<VolumeInfo>,
    rom_folders: Vec<PathBuf>,
    capabilities: Capabilities,
    memory_mb: u32,
    /// The seconds the time zone is ahead of UTC.
    utc_offset: i64,
    ejected: Vec<PathBuf>,
    web_addresses: Vec<String>,
    power_actions: Vec<PowerAction>,
}

impl FakePlatform {
    /// A platform whose paths are all under `home`. It can do everything but kiosk work and has 4 GiB.
    pub fn new(home: &Path) -> FakePlatform {
        FakePlatform {
            home: home.to_path_buf(),
            state: Mutex::new(State {
                volumes: Vec::new(),
                rom_folders: Vec::new(),
                capabilities: Capabilities {
                    open_web_address: true,
                    power: true,
                    kiosk: false,
                    eject: true,
                    sticks: true,
                },
                memory_mb: 4096,
                utc_offset: 0,
                ejected: Vec::new(),
                web_addresses: Vec::new(),
                power_actions: Vec::new(),
            }),
        }
    }

    /// A writable removable FAT32 stick of 8 GB, half full, with a serial derived from the label.
    pub fn stick(mount: &Path, label: &str) -> VolumeInfo {
        // FNV-1a: a stable serial per label, so that sticks with different labels never look cloned.
        let hash = label.bytes().fold(0x811c_9dc5_u32, |hash, byte| {
            (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
        });
        VolumeInfo {
            mount: mount.to_path_buf(),
            label: label.to_string(),
            file_system: "vfat".to_string(),
            serial: Some(format!("{:04X}-{:04X}", hash >> 16, hash & 0xffff)),
            capacity: 8_000_000_000,
            free: 4_000_000_000,
            read_only: false,
            removable: true,
        }
    }

    pub fn set_volumes(&self, volumes: Vec<VolumeInfo>) {
        self.state().volumes = volumes;
    }

    pub fn set_rom_folders(&self, folders: Vec<PathBuf>) {
        self.state().rom_folders = folders;
    }

    pub fn set_capabilities(&self, capabilities: Capabilities) {
        self.state().capabilities = capabilities;
    }

    pub fn set_memory_mb(&self, memory_mb: u32) {
        self.state().memory_mb = memory_mb;
    }

    pub fn set_utc_offset(&self, seconds: i64) {
        self.state().utc_offset = seconds;
    }

    /// The mount points of the volumes ejected so far.
    pub fn ejected(&self) -> Vec<PathBuf> {
        self.state().ejected.clone()
    }

    /// The addresses opened so far.
    pub fn web_addresses(&self) -> Vec<String> {
        self.state().web_addresses.clone()
    }

    pub fn power_actions(&self) -> Vec<PowerAction> {
        self.state().power_actions.clone()
    }

    fn state(&self) -> MutexGuard<'_, State> {
        // A test that panicked while holding the lock leaves usable data behind.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Platform for FakePlatform {
    fn paths(&self, portable_home: Option<&Path>) -> AppPaths {
        AppPaths::portable(portable_home.unwrap_or(&self.home))
    }

    fn capabilities(&self) -> Capabilities {
        self.state().capabilities
    }

    fn utc_offset(&self, _at: i64) -> i64 {
        self.state().utc_offset
    }

    fn volumes(&self) -> Vec<VolumeInfo> {
        self.state().volumes.clone()
    }

    /// Removes the volume from the list, as the OS would.
    fn eject(&self, mount: &Path) -> Result<(), PlatformError> {
        let mut state = self.state();
        if !state.capabilities.eject {
            return Err(PlatformError::NotSupported);
        }
        let count = state.volumes.len();
        state.volumes.retain(|volume| volume.mount != mount);
        if state.volumes.len() == count {
            return Err(PlatformError::Failed(format!(
                "{} is not mounted",
                mount.display()
            )));
        }
        state.ejected.push(mount.to_path_buf());
        Ok(())
    }

    fn rom_folders(&self) -> Vec<PathBuf> {
        self.state().rom_folders.clone()
    }

    fn open_web_address(&self, address: &str) -> Result<(), PlatformError> {
        let mut state = self.state();
        if !state.capabilities.open_web_address {
            return Err(PlatformError::NotSupported);
        }
        state.web_addresses.push(address.to_string());
        Ok(())
    }

    fn power(&self, action: PowerAction) -> Result<(), PlatformError> {
        let mut state = self.state();
        if !state.capabilities.power {
            return Err(PlatformError::NotSupported);
        }
        state.power_actions.push(action);
        Ok(())
    }

    fn memory_mb(&self) -> u32 {
        self.state().memory_mb
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_under_home_or_the_portable_home() {
        let platform = FakePlatform::new(Path::new("/tmp/home"));
        assert_eq!(
            platform.paths(None),
            AppPaths::portable(Path::new("/tmp/home"))
        );
        assert!(
            platform
                .paths(Some(Path::new("/stick/ARL")))
                .data
                .starts_with("/stick/ARL")
        );
    }

    #[test]
    fn eject_removes_the_volume_and_is_recorded() {
        let platform = FakePlatform::new(Path::new("/tmp/home"));
        let (a, b) = (
            FakePlatform::stick(Path::new("/media/a"), "A"),
            FakePlatform::stick(Path::new("/media/b"), "B"),
        );
        platform.set_volumes(vec![a.clone(), b]);

        assert_eq!(platform.eject(&a.mount), Ok(()));
        assert!(
            platform
                .volumes()
                .iter()
                .all(|volume| volume.mount != a.mount)
        );
        assert_eq!(platform.ejected(), vec![a.mount.clone()]);
        assert!(matches!(
            platform.eject(&a.mount),
            Err(PlatformError::Failed(_))
        ));
    }

    #[test]
    fn calls_fail_without_the_capability() {
        let platform = FakePlatform::new(Path::new("/tmp/home"));
        assert_eq!(platform.open_web_address("https://example.org/"), Ok(()));
        assert_eq!(platform.power(PowerAction::Restart), Ok(()));
        platform.set_capabilities(Capabilities::default());
        assert_eq!(
            platform.open_web_address("https://example.org/b"),
            Err(PlatformError::NotSupported)
        );
        assert_eq!(
            platform.power(PowerAction::ShutDown),
            Err(PlatformError::NotSupported)
        );
        assert_eq!(
            platform.web_addresses(),
            vec!["https://example.org/".to_string()]
        );
        assert_eq!(platform.power_actions(), vec![PowerAction::Restart]);
    }

    #[test]
    fn sticks_with_other_labels_have_other_serials() {
        let a = FakePlatform::stick(Path::new("/media/a"), "GAMES");
        let b = FakePlatform::stick(Path::new("/media/a"), "GAMES2");
        assert!(a.serial.is_some());
        assert_ne!(a.serial, b.serial);
    }
}
