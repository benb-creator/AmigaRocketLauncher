//! `MacPlatform`: paths, and USB sticks and memory cards among the disks mounted in `/Volumes`,
//! which `diskutil` tells apart, with eject. ROM folders, web addresses, power and memory are not
//! done yet.

#[cfg(target_os = "macos")]
pub use native::MacPlatform;

/// What `diskutil info -plist` tells of a volume and its disk.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Disk {
    /// The volume's name; empty when it has none.
    label: String,
    /// The volume's UUID.
    serial: Option<String>,
    /// A USB stick or a memory card: on USB or SD, or with removable media; never a disk image.
    stick: bool,
}

impl Disk {
    /// The disk described by the output of `diskutil info -plist`, from the keys of its top
    /// dictionary; nested ones, other keys and malformed parts are skipped.
    fn parse(plist: &str) -> Disk {
        let mut disk = Disk::default();
        let (mut protocol, mut removable) = (String::new(), false);
        // The dictionaries and arrays around the current tag; the top dictionary is depth 1.
        let mut depth = 0;
        let mut key = None;
        let mut rest = plist;
        while let Some((tag, after)) = rest
            .split_once('<')
            .and_then(|(_, tag)| tag.split_once('>'))
        {
            let text = after.split_once('<').map_or(after, |(text, _)| text);
            match tag {
                "/dict" | "/array" => depth -= 1,
                "key" if depth == 1 => key = Some(unescape(text)),
                _ if tag.starts_with('/') => {}
                _ => {
                    if depth == 1
                        && let Some(name) = key.take()
                    {
                        match (name.as_str(), tag) {
                            ("BusProtocol", "string") => protocol = unescape(text),
                            ("RemovableMedia", flag) => removable = flag == "true/",
                            ("VolumeName", "string") => disk.label = unescape(text),
                            ("VolumeUUID", "string") => {
                                disk.serial = Some(unescape(text)).filter(|uuid| !uuid.is_empty())
                            }
                            _ => {}
                        }
                    }
                    if tag == "dict" || tag == "array" {
                        depth += 1;
                    }
                }
            }
            rest = after;
        }
        disk.stick = protocol != "Disk Image"
            && (protocol == "USB" || protocol == "Secure Digital" || removable);
        disk
    }
}

/// XML text with its entities replaced (`&amp;`, `&#38;`, `&#x26;` …); an unknown one stays as it is.
fn unescape(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        plain.push_str(&rest[..start]);
        rest = &rest[start..];
        let name = rest[1..].split_once(';').map(|(name, _)| name);
        let character = name.and_then(|name| match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => name
                .strip_prefix("#x")
                .map(|hex| u32::from_str_radix(hex, 16))
                .or_else(|| name.strip_prefix('#').map(str::parse))
                .and_then(Result::ok)
                .and_then(char::from_u32),
        });
        match (name, character) {
            (Some(name), Some(character)) => {
                plain.push(character);
                rest = &rest[name.len() + 2..];
            }
            _ => {
                plain.push('&');
                rest = &rest[1..];
            }
        }
    }
    plain.push_str(rest);
    plain
}

#[cfg(target_os = "macos")]
mod native {
    use std::collections::HashMap;
    use std::env;
    use std::ffi::{CString, OsStr};
    use std::os::unix::ffi::OsStrExt;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::ptr::null_mut;
    use std::sync::{Mutex, PoisonError};

    use super::Disk;
    use crate::{AppPaths, Capabilities, Platform, PlatformError, PowerAction, VolumeInfo};

    /// macOS.
    #[derive(Default)]
    pub struct MacPlatform {
        /// What `diskutil` told of each mounted volume, by mount point, device and size; asked once
        /// while the volume stays mounted.
        disks: Mutex<HashMap<(PathBuf, PathBuf, u64), Disk>>,
    }

    impl MacPlatform {
        /// Runs `diskutil` with `arguments`; gives its output, or its text when it fails.
        fn diskutil(arguments: &[&OsStr]) -> Result<Vec<u8>, PlatformError> {
            let output = Command::new("diskutil")
                .args(arguments)
                .stdin(Stdio::null())
                .output()
                .map_err(|error| PlatformError::Failed(format!("diskutil: {error}")))?;
            match output.status.success() {
                true => Ok(output.stdout),
                false => {
                    let text = [&output.stderr, &output.stdout]
                        .map(|text| String::from_utf8_lossy(text).trim().to_string());
                    Err(PlatformError::Failed(format!(
                        "diskutil: {}",
                        text.join(" ").trim()
                    )))
                }
            }
        }
    }

    impl Platform for MacPlatform {
        fn paths(&self, portable_home: Option<&Path>) -> AppPaths {
            match portable_home {
                Some(home) => AppPaths::portable(home),
                None => AppPaths::macos(&env::home_dir().unwrap_or_default()),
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
            // Without waiting, so that a network share that does not answer can't hold the list up;
            // the numbers of each disk are read again below.
            // SAFETY: a null buffer asks only for the number of mounts.
            let count = unsafe { libc::getfsstat(null_mut(), 0, libc::MNT_NOWAIT) };
            // SAFETY: `statfs` holds only integers and byte arrays, for which zero is a valid value.
            let empty: libc::statfs = unsafe { std::mem::zeroed() };
            // Room for a few mounted meanwhile.
            let mut mounts = vec![empty; count.max(0) as usize + 4];
            let size = (mounts.len() * size_of::<libc::statfs>()) as libc::c_int;
            // SAFETY: `mounts` has room for `size` bytes.
            let count = unsafe { libc::getfsstat(mounts.as_mut_ptr(), size, libc::MNT_NOWAIT) };
            mounts.truncate(count.max(0) as usize);
            let text = |name: &[libc::c_char]| {
                let bytes: Vec<u8> = (name.iter())
                    .take_while(|&&byte| byte != 0)
                    .map(|&byte| byte as u8)
                    .collect();
                PathBuf::from(OsStr::from_bytes(&bytes))
            };
            let mut disks = self.disks.lock().unwrap_or_else(PoisonError::into_inner);
            let mut known = HashMap::new();
            let mut volumes = Vec::new();
            for mount in &mounts {
                let (point, device) = (text(&mount.f_mntonname), text(&mount.f_mntfromname));
                // Disks only, in the folder where macOS mounts all but the system's.
                if !device.as_os_str().as_bytes().starts_with(b"/dev/disk")
                    || !point.starts_with("/Volumes")
                    || point == Path::new("/Volumes")
                {
                    continue;
                }
                let Ok(name) = CString::new(point.as_os_str().as_bytes()) else {
                    continue;
                };
                // SAFETY: as above.
                let mut space: libc::statfs = unsafe { std::mem::zeroed() };
                // SAFETY: `name` is NUL-terminated and `space` writable; a volume that can't be
                // read (pulled out meanwhile) is left out.
                if unsafe { libc::statfs(name.as_ptr(), &mut space) } != 0 {
                    continue;
                }
                let block = u64::from(space.f_bsize);
                let key = (point, device, space.f_blocks * block);
                let disk = match disks.remove(&key) {
                    Some(disk) => disk,
                    None => match MacPlatform::diskutil(&[
                        OsStr::new("info"),
                        OsStr::new("-plist"),
                        key.1.as_os_str(),
                    ]) {
                        Ok(plist) => Disk::parse(&String::from_utf8_lossy(&plist)),
                        // Asked again at the next poll.
                        Err(error) => {
                            log::warn!("cannot read {}: {error}", key.1.display());
                            continue;
                        }
                    },
                };
                if disk.stick {
                    volumes.push(VolumeInfo {
                        mount: key.0.clone(),
                        label: disk.label.clone(),
                        file_system: text(&space.f_fstypename).to_string_lossy().into_owned(),
                        serial: disk.serial.clone(),
                        capacity: key.2,
                        free: space.f_bavail * block,
                        read_only: space.f_flags & libc::MNT_RDONLY as u32 != 0,
                        removable: true,
                    });
                }
                known.insert(key, disk);
            }
            // What was told of volumes no longer mounted is dropped.
            *disks = known;
            volumes
        }

        /// Unmounts every volume of the stick's disk and ejects it; refused while a program has a
        /// file open on it.
        fn eject(&self, mount: &Path) -> Result<(), PlatformError> {
            MacPlatform::diskutil(&[OsStr::new("eject"), mount.as_os_str()]).map(|_| ())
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
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A FAT32 stick as `diskutil info -plist /dev/disk4s1` describes it, shortened. Not recorded on
    /// a Mac: the keys are those of diskutil's plist, the values those its text output shows for a
    /// USB stick, the numbers made up.
    const USB_STICK: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>AESHardware</key>
	<false/>
	<key>Bootable</key>
	<false/>
	<key>BusProtocol</key>
	<string>USB</string>
	<key>DeviceIdentifier</key>
	<string>disk4s1</string>
	<key>DeviceNode</key>
	<string>/dev/disk4s1</string>
	<key>Ejectable</key>
	<true/>
	<key>FilesystemName</key>
	<string>MS-DOS FAT32</string>
	<key>FilesystemType</key>
	<string>msdos</string>
	<key>FilesystemUserVisibleName</key>
	<string>MS-DOS (FAT32)</string>
	<key>FreeSpace</key>
	<integer>7801995264</integer>
	<key>Internal</key>
	<false/>
	<key>MediaName</key>
	<string>DataTraveler 3.0</string>
	<key>MountPoint</key>
	<string>/Volumes/AMIGA</string>
	<key>ParentWholeDisk</key>
	<string>disk4</string>
	<key>Removable</key>
	<true/>
	<key>RemovableMedia</key>
	<true/>
	<key>RemovableMediaOrExternalDevice</key>
	<true/>
	<key>SMARTDeviceSpecificKeysMayVaryNotGuaranteed</key>
	<dict>
		<key>VolumeName</key>
		<string>not the volume's</string>
	</dict>
	<key>TotalSize</key>
	<integer>15724904448</integer>
	<key>VolumeName</key>
	<string>AMIGA</string>
	<key>VolumeUUID</key>
	<string>31866381-059A-30A3-9E48-36366DF9693E</string>
	<key>WritableVolume</key>
	<true/>
</dict>
</plist>
"#;

    /// `USB_STICK` with the value of `key` in the top dictionary replaced.
    fn changed(key: &str, value: &str) -> String {
        let start = USB_STICK.find(&format!("\n\t<key>{key}</key>")).unwrap() + key.len() + 13;
        let end = start + USB_STICK[start..].find("\n\t<key>").unwrap();
        format!("{}\n\t{value}{}", &USB_STICK[..start], &USB_STICK[end..])
    }

    #[test]
    fn usb_stick_is_a_stick_with_its_name_and_uuid() {
        let disk = Disk::parse(USB_STICK);
        assert!(disk.stick);
        assert_eq!(disk.label, "AMIGA");
        assert_eq!(
            disk.serial.as_deref(),
            Some("31866381-059A-30A3-9E48-36366DF9693E")
        );
    }

    #[test]
    fn usb_and_sd_count_but_internal_disks_and_disk_images_do_not() {
        let fixed = |protocol: &str| {
            let plist = changed("BusProtocol", &format!("<string>{protocol}</string>"));
            Disk::parse(&plist.replace(
                "<key>RemovableMedia</key>\n\t<true/>",
                "<key>RemovableMedia</key>\n\t<false/>",
            ))
        };
        // A USB disk with fixed media, such as a portable SSD; an SD card in a reader.
        assert!(fixed("USB").stick);
        assert!(fixed("Secure Digital").stick);
        for protocol in ["PCI-Express", "Apple Fabric", "SATA", "Thunderbolt"] {
            assert!(!fixed(protocol).stick, "{protocol}");
        }
        // Removable media count on any bus, such as a card in a reader inside the Mac.
        let card = changed("BusProtocol", "<string>PCI-Express</string>");
        assert!(Disk::parse(&card).stick);
        let image = changed("BusProtocol", "<string>Disk Image</string>");
        assert!(!Disk::parse(&image).stick);
    }

    #[test]
    fn names_are_unescaped_and_missing_ones_are_empty() {
        let plist = changed(
            "VolumeName",
            "<string>TOM &amp; JERRY &#x263A;&lt;3</string>",
        );
        assert_eq!(Disk::parse(&plist).label, "TOM & JERRY \u{263a}<3");
        let plist = changed("VolumeName", "<string></string>");
        assert_eq!(Disk::parse(&plist).label, "");
        let plist = changed("VolumeUUID", "<string></string>");
        assert_eq!(Disk::parse(&plist).serial, None);
        assert_eq!(
            unescape("a &unknown; & b &#9999999;"),
            "a &unknown; & b &#9999999;"
        );
    }

    #[test]
    fn arrays_and_odd_input_are_skipped() {
        let plist = changed(
            "BusProtocol",
            "<array>\n\t\t<string>USB</string>\n\t</array>",
        );
        let disk = Disk::parse(&plist);
        assert_eq!(disk.label, "AMIGA");
        // The protocol is not a string, so only the removable media make it a stick.
        assert!(disk.stick);
        for odd in [
            "",
            "not a plist",
            "<dict><key>BusProtocol",
            "</dict></dict><key>",
        ] {
            assert_eq!(Disk::parse(odd), Disk::default(), "{odd}");
        }
    }
}
