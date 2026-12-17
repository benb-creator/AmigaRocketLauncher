//! `WindowsPlatform`: paths, and USB sticks and memory cards by drive letter, read anew at each
//! poll, with eject. ROM folders, web addresses, power and memory are not done yet.

use windows_sys::Win32::Storage::FileSystem::{
    BusTypeMmc, BusTypeSd, BusTypeUsb, STORAGE_BUS_TYPE,
};
use windows_sys::Win32::System::WindowsProgramming::{DRIVE_FIXED, DRIVE_REMOVABLE};

#[cfg(windows)]
pub use native::WindowsPlatform;

/// The drive behind a drive letter, as Windows describes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Drive {
    /// The type `GetDriveTypeW` gives.
    kind: u32,
    /// The bus of a fixed drive; not asked for others.
    bus: Option<STORAGE_BUS_TYPE>,
}

impl Drive {
    /// The letters of a `GetLogicalDrives` mask (bit 0 is A:) that can be sticks: not the system's,
    /// and not A: and B:, floppy drives, which seek whenever an empty one is asked for its disk.
    fn letters(mask: u32, system: Option<char>) -> impl Iterator<Item = char> {
        (b'C'..=b'Z')
            .filter(move |letter| mask & 1 << (letter - b'A') != 0)
            .map(char::from)
            .filter(move |letter| Some(*letter) != system)
    }

    /// A stick or a memory card: a removable drive, or a fixed one on USB or SD (USB disks and some
    /// sticks call themselves fixed). Never a fixed disk inside the computer.
    fn is_stick(&self) -> bool {
        match self.kind {
            DRIVE_REMOVABLE => true,
            DRIVE_FIXED => self
                .bus
                .is_some_and(|bus| [BusTypeUsb, BusTypeSd, BusTypeMmc].contains(&bus)),
            _ => false,
        }
    }
}

#[cfg(windows)]
mod native {
    use std::env;
    use std::io;
    use std::mem::offset_of;
    use std::path::{Path, PathBuf};
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::Foundation::{
        CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, GetDiskFreeSpaceExW, GetDriveTypeW,
        GetLogicalDrives, GetVolumeInformationW, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::Diagnostics::Debug::{
        SEM_FAILCRITICALERRORS, SetThreadErrorMode,
    };
    use windows_sys::Win32::System::IO::DeviceIoControl;
    use windows_sys::Win32::System::Ioctl::{
        FSCTL_DISMOUNT_VOLUME, FSCTL_LOCK_VOLUME, IOCTL_STORAGE_EJECT_MEDIA,
        IOCTL_STORAGE_MEDIA_REMOVAL, IOCTL_STORAGE_QUERY_PROPERTY, PREVENT_MEDIA_REMOVAL,
        PropertyStandardQuery, STORAGE_DEVICE_DESCRIPTOR, STORAGE_PROPERTY_QUERY,
        StorageDeviceProperty,
    };
    use windows_sys::Win32::System::SystemServices::FILE_READ_ONLY_VOLUME;
    use windows_sys::Win32::System::WindowsProgramming::DRIVE_FIXED;

    use super::Drive;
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
            Capabilities {
                eject: true,
                sticks: true,
                ..Capabilities::default()
            }
        }

        fn volumes(&self) -> Vec<VolumeInfo> {
            // No "There is no disk in the drive" box for a card reader without a card.
            let mut mode = 0;
            // SAFETY: `mode` is writable; the mode is this thread's and is set back below.
            unsafe { SetThreadErrorMode(SEM_FAILCRITICALERRORS, &mut mode) };
            let system = env::var("SystemDrive")
                .ok()
                .and_then(|drive| drive.chars().next())
                .map(|letter| letter.to_ascii_uppercase());
            // SAFETY: no arguments.
            let mask = unsafe { GetLogicalDrives() };
            let volumes = Drive::letters(mask, system)
                .filter_map(|letter| {
                    let mount = format!("{letter}:\\");
                    let root: Vec<u16> = mount.encode_utf16().chain([0]).collect();
                    // SAFETY: `root` is NUL-terminated.
                    let kind = unsafe { GetDriveTypeW(root.as_ptr()) };
                    let bus = match kind {
                        DRIVE_FIXED => Device::open(letter, 0).ok().and_then(|device| {
                            let query = STORAGE_PROPERTY_QUERY {
                                PropertyId: StorageDeviceProperty,
                                QueryType: PropertyStandardQuery,
                                ..Default::default()
                            };
                            // With room for the names that follow the descriptor: drivers differ in
                            // what they do with a short buffer.
                            #[repr(C)]
                            struct Answer {
                                descriptor: STORAGE_DEVICE_DESCRIPTOR,
                                _names: [u8; 1024],
                            }
                            let mut answer = Answer {
                                descriptor: STORAGE_DEVICE_DESCRIPTOR::default(),
                                _names: [0; 1024],
                            };
                            let answered = device
                                .control(IOCTL_STORAGE_QUERY_PROPERTY, &query, &mut answer)
                                .ok()?;
                            (answered >= offset_of!(STORAGE_DEVICE_DESCRIPTOR, RawPropertiesLength))
                                .then_some(answer.descriptor.BusType)
                        }),
                        _ => None,
                    };
                    if !(Drive { kind, bus }).is_stick() {
                        return None;
                    }
                    let mut label = [0u16; 261];
                    let mut file_system = [0u16; 261];
                    let (mut serial, mut flags) = (0u32, 0u32);
                    // SAFETY: the buffers are as long as given, the numbers writable; the component
                    // length is optional. Fails for a card reader without a card.
                    let read = unsafe {
                        GetVolumeInformationW(
                            root.as_ptr(),
                            label.as_mut_ptr(),
                            label.len() as u32,
                            &mut serial,
                            null_mut(),
                            &mut flags,
                            file_system.as_mut_ptr(),
                            file_system.len() as u32,
                        )
                    };
                    let (mut free, mut capacity) = (0u64, 0u64);
                    // SAFETY: `root` is NUL-terminated, the sizes writable; the total free is optional.
                    if read == 0
                        || unsafe {
                            GetDiskFreeSpaceExW(root.as_ptr(), &mut free, &mut capacity, null_mut())
                        } == 0
                    {
                        return None;
                    }
                    let text = |buffer: &[u16]| {
                        let end = buffer.iter().position(|&unit| unit == 0);
                        String::from_utf16_lossy(&buffer[..end.unwrap_or(buffer.len())])
                    };
                    Some(VolumeInfo {
                        mount: PathBuf::from(mount),
                        label: text(&label),
                        file_system: text(&file_system),
                        // As `vol` shows it, and as Linux names a FAT or exFAT volume.
                        serial: Some(format!("{:04X}-{:04X}", serial >> 16, serial & 0xffff)),
                        capacity,
                        free,
                        read_only: flags & FILE_READ_ONLY_VOLUME != 0,
                        removable: true,
                    })
                })
                .collect();
            // SAFETY: sets back the mode read above.
            unsafe { SetThreadErrorMode(mode, null_mut()) };
            volumes
        }

        /// Locks and dismounts the volume, which writes what is cached, then ejects the medium.
        /// Refused while a program has a file open on it.
        fn eject(&self, mount: &Path) -> Result<(), PlatformError> {
            let path = mount.to_string_lossy();
            let letter = match path.as_bytes() {
                [letter, b':', ..] if letter.is_ascii_alphabetic() => char::from(*letter),
                _ => return Err(PlatformError::Failed(format!("not a drive: {path}"))),
            };
            let failed = |step: &str, error: io::Error| {
                PlatformError::Failed(format!("{step} {path}: {error}"))
            };
            let volume = Device::open(letter, GENERIC_READ | GENERIC_WRITE)
                .map_err(|error| failed("cannot open", error))?;
            volume
                .control(FSCTL_LOCK_VOLUME, &(), &mut ())
                .map_err(|error| PlatformError::Busy(format!("{path}: {error}")))?;
            volume
                .control(FSCTL_DISMOUNT_VOLUME, &(), &mut ())
                .map_err(|error| failed("cannot dismount", error))?;
            let allow = PREVENT_MEDIA_REMOVAL {
                PreventMediaRemoval: 0,
            };
            volume
                .control(IOCTL_STORAGE_MEDIA_REMOVAL, &allow, &mut ())
                .and_then(|_| volume.control(IOCTL_STORAGE_EJECT_MEDIA, &(), &mut ()))
                .map(|_| ())
                .map_err(|error| failed("cannot eject", error))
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

    /// An open volume (`\\.\E:`), closed when dropped.
    struct Device(HANDLE);

    impl Device {
        /// Opens the volume of a drive letter; `access` 0 is enough to ask the storage driver.
        fn open(letter: char, access: u32) -> io::Result<Device> {
            let path: Vec<u16> = format!("\\\\.\\{letter}:")
                .encode_utf16()
                .chain([0])
                .collect();
            // SAFETY: `path` is NUL-terminated; no security attributes and no template.
            let handle = unsafe {
                CreateFileW(
                    path.as_ptr(),
                    access,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    null(),
                    OPEN_EXISTING,
                    0,
                    null_mut(),
                )
            };
            match handle == INVALID_HANDLE_VALUE {
                true => Err(io::Error::last_os_error()),
                false => Ok(Device(handle)),
            }
        }

        /// Sends a control code with `input` and takes the answer into `output` (`()` for none);
        /// gives the bytes answered.
        fn control<I, O>(&self, code: u32, input: &I, output: &mut O) -> io::Result<usize> {
            let (input_size, output_size) = (size_of::<I>() as u32, size_of::<O>() as u32);
            let input = match input_size {
                0 => null(),
                _ => (input as *const I).cast(),
            };
            let output = match output_size {
                0 => null_mut(),
                _ => (output as *mut O).cast(),
            };
            let mut answered = 0;
            // SAFETY: the buffers are null or as large as given; without OVERLAPPED the call is
            // synchronous.
            let done = unsafe {
                DeviceIoControl(
                    self.0,
                    code,
                    input,
                    input_size,
                    output,
                    output_size,
                    &mut answered,
                    null_mut(),
                )
            };
            match done {
                0 => Err(io::Error::last_os_error()),
                _ => Ok(answered as usize),
            }
        }
    }

    impl Drop for Device {
        fn drop(&mut self) {
            // SAFETY: the handle is open and owned by this value.
            unsafe { CloseHandle(self.0) };
        }
    }
}

#[cfg(test)]
mod tests {
    use windows_sys::Win32::Storage::FileSystem::{
        BusTypeFileBackedVirtual, BusTypeNvme, BusTypeRAID, BusTypeSata, BusTypeSpaces,
    };
    use windows_sys::Win32::System::WindowsProgramming::{
        DRIVE_CDROM, DRIVE_NO_ROOT_DIR, DRIVE_RAMDISK, DRIVE_REMOTE, DRIVE_UNKNOWN,
    };

    use super::*;

    #[test]
    fn removable_drives_and_fixed_ones_on_usb_or_sd_are_sticks() {
        let drive = |kind, bus| Drive { kind, bus };
        assert!(drive(DRIVE_REMOVABLE, None).is_stick());
        for bus in [BusTypeUsb, BusTypeSd, BusTypeMmc] {
            assert!(drive(DRIVE_FIXED, Some(bus)).is_stick(), "bus {bus}");
        }
        for bus in [
            BusTypeSata,
            BusTypeNvme,
            BusTypeRAID,
            BusTypeSpaces,
            BusTypeFileBackedVirtual,
        ] {
            assert!(!drive(DRIVE_FIXED, Some(bus)).is_stick(), "bus {bus}");
        }
        assert!(!drive(DRIVE_FIXED, None).is_stick(), "bus not told");
        for kind in [
            DRIVE_CDROM,
            DRIVE_REMOTE,
            DRIVE_RAMDISK,
            DRIVE_NO_ROOT_DIR,
            DRIVE_UNKNOWN,
        ] {
            assert!(!drive(kind, Some(BusTypeUsb)).is_stick(), "type {kind}");
        }
    }

    #[test]
    fn letters_leave_out_floppy_drives_and_the_system() {
        // A:, C:, D:, E: and Z:.
        let mask = 1 | 1 << 2 | 1 << 3 | 1 << 4 | 1 << 25;
        assert_eq!(Drive::letters(mask, Some('C')).collect::<String>(), "DEZ");
        assert_eq!(Drive::letters(mask, None).collect::<String>(), "CDEZ");
        assert_eq!(Drive::letters(0b11, None).count(), 0);
        assert_eq!(Drive::letters(u32::MAX, Some('C')).count(), 23);
    }
}
