//! The operating system behind one trait: paths, volumes, eject, web addresses, power, ROM folders.

pub mod fake;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "linux")]
pub mod linux_kiosk;
// Also in the tests on every system, for what diskutil says.
#[cfg(any(target_os = "macos", test))]
pub mod macos;
pub mod paths;
pub mod platform;
pub mod watcher;
// Also in the tests on every system, for which drives count as sticks.
#[cfg(any(windows, test))]
pub mod windows;

pub use fake::FakePlatform;
pub use paths::AppPaths;
pub use platform::{
    Capabilities, Platform, PlatformError, Platforms, PowerAction, VolumeEvent, VolumeInfo,
};
pub use watcher::{VolumeList, VolumeWatcher};
