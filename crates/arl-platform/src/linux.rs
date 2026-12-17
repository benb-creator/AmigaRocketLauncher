//! `LinuxPlatform`: volumes from the mount table, `statvfs` and the names in `/dev/disk`.

use std::collections::{HashMap, HashSet};
use std::env;
use std::ffi::{CString, OsString};
use std::fs;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;

use crate::linux_kiosk::{Block, Kiosk};
use crate::{AppPaths, Capabilities, Platform, PlatformError, PowerAction, VolumeInfo};

/// Linux with a desktop or on a console.
pub struct LinuxPlatform {
    kiosk: Kiosk,
}

impl LinuxPlatform {
    /// The platform of this system; whether it is a kiosk is decided now.
    pub fn native() -> LinuxPlatform {
        LinuxPlatform {
            kiosk: Kiosk::native(),
        }
    }

    /// Whether a graphical session runs, in which a browser can open.
    fn has_desktop(&self) -> bool {
        ["WAYLAND_DISPLAY", "DISPLAY"]
            .iter()
            .any(|name| env::var_os(name).is_some_and(|value| !value.is_empty()))
    }
}

impl Platform for LinuxPlatform {
    fn paths(&self, portable_home: Option<&Path>) -> AppPaths {
        match portable_home {
            Some(home) => AppPaths::portable(home),
            None => AppPaths::linux(&env::home_dir().unwrap_or_default(), |name| {
                env::var_os(name)
            }),
        }
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            open_web_address: self.has_desktop(),
            ..self.kiosk.capabilities()
        }
    }

    fn volumes(&self) -> Vec<VolumeInfo> {
        let table = match fs::read("/proc/self/mountinfo") {
            Ok(table) => table,
            Err(error) => {
                log::warn!("cannot read the mount table: {error}");
                return Vec::new();
            }
        };
        let mounts = Mount::list(&table);
        if mounts.is_empty() {
            return Vec::new();
        }
        let serials = DiskNames::read(Path::new("/dev/disk/by-uuid"));
        let labels = DiskNames::read(Path::new("/dev/disk/by-label"));
        mounts
            .into_iter()
            .filter_map(|mount| {
                let point = CString::new(mount.point.as_os_str().as_bytes()).ok()?;
                // SAFETY: `statvfs` holds only integers, for which zero is a valid value.
                let mut space: libc::statvfs = unsafe { std::mem::zeroed() };
                // SAFETY: `point` is NUL-terminated and `space` is writable; a volume that cannot be
                // read (pulled without unmounting) is left out.
                if unsafe { libc::statvfs(point.as_ptr(), &mut space) } != 0 {
                    return None;
                }
                let block = space.f_frsize as u64;
                let device = fs::canonicalize(&mount.source).unwrap_or(mount.source);
                let removable = device
                    .file_name()
                    .and_then(|name| Block::open(Path::new("/sys/class/block"), name))
                    .is_some_and(|block| block.is_removable());
                Some(VolumeInfo {
                    label: labels.get(&device).unwrap_or_default(),
                    serial: serials.get(&device),
                    capacity: space.f_blocks as u64 * block,
                    free: space.f_bavail as u64 * block,
                    read_only: mount.read_only,
                    removable,
                    file_system: mount.file_system,
                    mount: mount.point,
                })
            })
            .collect()
    }

    fn mount_new_volumes(&self) -> Result<(), PlatformError> {
        self.kiosk.mount_new_volumes()
    }

    fn eject(&self, mount: &Path) -> Result<(), PlatformError> {
        self.kiosk.eject(mount)
    }

    /// Amiberry's ROM folders that exist: `rom_path` of its `amiberry.conf`, and `ROMs` (`roms`
    /// before version 8) in its home folder.
    fn rom_folders(&self) -> Vec<PathBuf> {
        let home = env::home_dir().unwrap_or_default();
        let var = |name: &str| {
            env::var_os(name)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
        };
        let amiberry = var("AMIBERRY_HOME_DIR").unwrap_or_else(|| home.join("Amiberry"));
        let config = var("AMIBERRY_CONFIG_DIR").unwrap_or_else(|| {
            var("XDG_CONFIG_HOME")
                .unwrap_or_else(|| home.join(".config"))
                .join("amiberry")
        });
        let configured = fs::read(config.join("amiberry.conf"))
            .ok()
            .and_then(|text| {
                text.split(|&byte| byte == b'\n')
                    .find_map(|line| line.strip_prefix(b"rom_path="))
                    .map(<[u8]>::trim_ascii)
                    .filter(|value| !value.is_empty())
                    .map(|value| amiberry.join(OsString::from_vec(value.to_vec())))
            });
        let mut folders: Vec<PathBuf> = configured
            .into_iter()
            .chain([amiberry.join("ROMs"), amiberry.join("roms")])
            .filter(|folder| folder.is_dir())
            .collect();
        folders.dedup();
        folders
    }

    fn open_web_address(&self, address: &str) -> Result<(), PlatformError> {
        if !self.has_desktop() {
            return Err(PlatformError::NotSupported);
        }
        // xdg-open also opens local files and other schemes.
        if !address.starts_with("https://") && !address.starts_with("http://") {
            return Err(PlatformError::Failed(format!(
                "not a web address: {address}"
            )));
        }
        let mut child = Command::new("xdg-open")
            .arg(address)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| PlatformError::Failed(format!("xdg-open: {error}")))?;
        // xdg-open may wait for the browser to end; its exit is collected aside.
        thread::spawn(move || child.wait());
        Ok(())
    }

    fn power(&self, action: PowerAction) -> Result<(), PlatformError> {
        self.kiosk.power(action)
    }

    fn memory_mb(&self) -> u32 {
        // SAFETY: `sysinfo` holds only integers and padding, for which zero is a valid value.
        let mut info: libc::sysinfo = unsafe { std::mem::zeroed() };
        // SAFETY: `info` is writable.
        if unsafe { libc::sysinfo(&mut info) } != 0 {
            return 0;
        }
        let bytes = info.totalram as u64 * u64::from(info.mem_unit.max(1));
        u32::try_from(bytes >> 20).unwrap_or(u32::MAX)
    }

    #[allow(
        clippy::useless_conversion,
        reason = "tm_gmtoff is 32 bits on 32-bit ARM"
    )]
    fn utc_offset(&self, at: i64) -> i64 {
        let time = at as libc::time_t;
        // SAFETY: `tm` holds only integers and a pointer, for which zero is a valid value.
        let mut local: libc::tm = unsafe { std::mem::zeroed() };
        // SAFETY: localtime_r fills the struct it is given and keeps no pointer.
        match unsafe { libc::localtime_r(&time, &mut local) }.is_null() {
            true => 0,
            false => i64::from(local.tm_gmtoff),
        }
    }
}

/// A mounted file system that can be a volume, from the mount table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mount {
    pub point: PathBuf,
    /// The block device, such as `/dev/sdb1`.
    pub source: PathBuf,
    pub file_system: String,
    pub read_only: bool,
}

impl Mount {
    /// The mounts of a table in the format of `/proc/self/mountinfo` (proc(5)) that can be sticks:
    /// file systems on block devices in the folders for removable media. System mounts, loop
    /// devices, bind mounts and malformed lines are left out.
    pub fn list(table: &[u8]) -> Vec<Mount> {
        // udisks2 mounts in `/media/<user>` or `/run/media/<user>`, people by hand in `/mnt`. Other
        // folders hold the system or fixed disks, whose root must not get a stick marker.
        const PLACES: [&str; 3] = ["/media", "/run/media", "/mnt"];
        const VIRTUAL: [&[u8]; 3] = [b"/dev/loop", b"/dev/ram", b"/dev/zram"];
        let mut devices = HashSet::new();
        let mut mounts = Vec::new();
        for line in table.split(|&byte| byte == b'\n') {
            // ID, parent, major:minor, root, mount point, options, optional fields…, "-", type, source, super options
            let fields: Vec<&[u8]> = line.split(|&byte| byte == b' ').collect();
            let Some(separator) = fields
                .iter()
                .skip(6)
                .position(|field| *field == b"-")
                .map(|index| index + 6)
            else {
                continue;
            };
            let Some(&[file_system, source, super_options]) =
                fields.get(separator + 1..separator + 4)
            else {
                continue;
            };
            // A device seen before is mounted again by a bind mount; a root other than "/" is a bind
            // mount of a folder inside the file system.
            if !devices.insert(fields[2]) || fields[3] != b"/" {
                continue;
            }
            let source = unescape(source, b"\\", 3, 8);
            if !source.starts_with(b"/dev/")
                || VIRTUAL.iter().any(|prefix| source.starts_with(prefix))
            {
                continue;
            }
            let point = PathBuf::from(OsString::from_vec(unescape(fields[4], b"\\", 3, 8)));
            if !PLACES.iter().any(|place| point.starts_with(place)) {
                continue;
            }
            let read_only = [fields[5], super_options].iter().any(|options| {
                options
                    .split(|&byte| byte == b',')
                    .any(|option| option == b"ro")
            });
            mounts.push(Mount {
                point,
                source: PathBuf::from(OsString::from_vec(source)),
                file_system: String::from_utf8_lossy(file_system).into_owned(),
                read_only,
            });
        }
        mounts
    }
}

/// The names udev gives block devices in a folder of `/dev/disk` (`by-uuid`, `by-label`), by device path.
pub(crate) struct DiskNames(HashMap<PathBuf, String>);

impl DiskNames {
    pub(crate) fn read(folder: &Path) -> DiskNames {
        let names = fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let device = fs::canonicalize(entry.path()).ok()?;
                // udev writes bytes outside its safe set as `\x` and two hex digits ("MY\x20STICK").
                let name = unescape(entry.file_name().as_bytes(), b"\\x", 2, 16);
                Some((device, String::from_utf8_lossy(&name).into_owned()))
            })
            .collect();
        DiskNames(names)
    }

    pub(crate) fn get(&self, device: &Path) -> Option<String> {
        self.0.get(device).cloned()
    }
}

/// Replaces each `marker` that is followed by `digits` digits in `radix` with the byte they give.
fn unescape(text: &[u8], marker: &[u8], digits: usize, radix: u32) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text;
    while let Some((&first, tail)) = rest.split_first() {
        let escaped = rest
            .strip_prefix(marker)
            .and_then(|after| after.get(..digits))
            .filter(|number| {
                number
                    .iter()
                    .all(|&digit| char::from(digit).is_digit(radix))
            })
            .and_then(|number| u8::from_str_radix(std::str::from_utf8(number).ok()?, radix).ok());
        match escaped {
            Some(byte) => {
                bytes.push(byte);
                rest = &rest[marker.len() + digits..];
            }
            None => {
                bytes.push(first);
                rest = tail;
            }
        }
    }
    bytes
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    fn points(table: &str) -> Vec<PathBuf> {
        Mount::list(table.as_bytes())
            .into_iter()
            .map(|mount| mount.point)
            .collect()
    }

    #[test]
    fn desktop_table_keeps_sticks_and_skips_system_mounts() {
        let table = "\
22 28 0:21 / /sys rw,nosuid,nodev,noexec,relatime shared:7 - sysfs sysfs rw
23 28 0:22 / /proc rw,nosuid,nodev,noexec,relatime shared:13 - proc proc rw
24 28 0:5 / /dev rw,nosuid,relatime shared:2 - devtmpfs udev rw,size=8031688k,nr_inodes=2007922,mode=755,inode64
26 28 0:24 / /run rw,nosuid,nodev,noexec,relatime shared:5 - tmpfs tmpfs rw,size=1612040k,mode=755,inode64
28 1 259:2 / / rw,relatime shared:1 - ext4 /dev/nvme0n1p2 rw,errors=remount-ro
35 22 0:30 / /sys/fs/cgroup rw,nosuid,nodev,noexec,relatime shared:9 - cgroup2 cgroup2 rw,nsdelegate
60 28 7:0 / /snap/core22/1380 ro,nodev,relatime shared:31 - squashfs /dev/loop0 ro,errors=continue
95 28 259:1 / /boot/efi rw,relatime shared:61 - vfat /dev/nvme0n1p1 rw,fmask=0077,dmask=0077,codepage=437
96 28 259:3 / /home rw,relatime shared:62 - ext4 /dev/nvme0n1p3 rw
512 26 0:52 / /run/user/1000 rw,nosuid,nodev,relatime shared:398 - tmpfs tmpfs rw,size=1612036k,mode=700
530 512 0:54 / /run/user/1000/gvfs rw,nosuid,nodev,relatime shared:409 - fuse.gvfsd-fuse gvfsd-fuse rw,user_id=1000
540 28 0:70 / /mnt/nas rw,relatime shared:460 - nfs4 nas:/export/games rw,vers=4.2
545 28 8:1 / /data rw,relatime shared:465 - ext4 /dev/sda1 rw
546 28 8:3 / /srv/games rw,relatime shared:466 - xfs /dev/sda3 rw
550 28 7:3 / /media/amy/Image rw,relatime shared:470 - iso9660 /dev/loop3 ro
601 28 8:17 / /media/amy/AMIGA\\040GAMES rw,nosuid,nodev,relatime shared:430 - vfat /dev/sdb1 rw,uid=1000,utf8,flush
610 28 0:60 / /media/amy/Data rw,nosuid,nodev,relatime shared:440 - fuseblk /dev/sdc1 rw,user_id=0,allow_other
620 28 11:0 / /media/amy/CD32 ro,nosuid,nodev,relatime shared:450 - iso9660 /dev/sr0 ro,nojoliet
";
        let mounts = Mount::list(table.as_bytes());
        assert_eq!(
            mounts
                .iter()
                .map(|mount| mount.point.as_path())
                .collect::<Vec<_>>(),
            vec![
                Path::new("/media/amy/AMIGA GAMES"),
                Path::new("/media/amy/Data"),
                Path::new("/media/amy/CD32")
            ]
        );
        assert_eq!(mounts[0].source, Path::new("/dev/sdb1"));
        assert_eq!(mounts[0].file_system, "vfat");
        assert!(!mounts[0].read_only);
        assert_eq!(mounts[1].file_system, "fuseblk");
        assert!(mounts[2].read_only);
    }

    #[test]
    fn raspberry_pi_table_skips_its_own_card() {
        let table = "\
20 1 179:2 / / rw,noatime shared:1 - ext4 /dev/mmcblk0p2 rw
29 20 179:1 / /boot/firmware rw,relatime shared:12 - vfat /dev/mmcblk0p1 rw,fmask=0022,dmask=0022
200 20 8:1 / /media/pi/STICK rw,nosuid,nodev,relatime shared:150 - exfat /dev/sda1 rw,uid=1000
201 20 8:2 / /media/arl/1234-ABCD rw,relatime shared:151 - vfat /dev/sda2 rw
";
        assert_eq!(
            points(table),
            vec![
                PathBuf::from("/media/pi/STICK"),
                PathBuf::from("/media/arl/1234-ABCD")
            ]
        );
    }

    #[test]
    fn run_media_counts_but_other_run_folders_do_not() {
        let table = "\
60 1 0:31 /root / rw,relatime shared:1 - btrfs /dev/nvme0n1p3 rw,compress=zstd:1,subvol=/root
70 60 0:31 /home /home rw,relatime shared:30 - btrfs /dev/nvme0n1p3 rw,subvol=/home
80 60 8:65 / /run/initramfs/live ro,relatime shared:40 - vfat /dev/sde1 ro
900 25 8:49 / /run/media/amy/USB rw,nosuid,nodev,relatime shared:500 - vfat /dev/sdd1 rw
";
        assert_eq!(points(table), vec![PathBuf::from("/run/media/amy/USB")]);
    }

    #[test]
    fn bind_mounts_are_skipped() {
        let table = "\
28 1 8:2 / / rw,relatime shared:1 - ext4 /dev/sda2 rw
601 28 8:17 / /media/amy/STICK rw,nosuid,nodev,relatime shared:430 - vfat /dev/sdb1 rw
602 28 8:17 / /mnt/games rw,relatime shared:430 - vfat /dev/sdb1 rw
603 28 8:17 /Games /mnt/only-games rw,relatime shared:430 - vfat /dev/sdb1 rw
604 28 8:2 / /mnt/root rw,relatime shared:1 - ext4 /dev/sda2 rw
605 28 8:2 /home/amy/games /mnt/home-games rw,relatime shared:1 - ext4 /dev/sda2 rw
";
        assert_eq!(points(table), vec![PathBuf::from("/media/amy/STICK")]);
    }

    #[test]
    fn escapes_optional_fields_and_read_only() {
        let mut table = b"\
700 28 8:81 / /mnt/a\\134b\\011c rw,relatime shared:5 master:3 propagate_from:2 - vfat /dev/sdf1 ro,utf8
701 28 8:97 / /mnt/Spiele\\040f\xfcr\\040Amiga ro,relatime - vfat /dev/sdg1 rw
702 28 8:113 / /mnt/no-optional rw - ext4 /dev/sdh1 rw
"
        .to_vec();
        table.extend_from_slice(b"garbage\n\n703 28 8:129 / /mnt/cut rw shared:1 - vfat\n");
        let mounts = Mount::list(&table);
        assert_eq!(mounts.len(), 3);
        assert_eq!(mounts[0].point, Path::new("/mnt/a\\b\tc"));
        assert!(mounts[0].read_only, "super options say ro");
        assert_eq!(
            mounts[1].point.as_os_str().as_bytes(),
            b"/mnt/Spiele f\xfcr Amiga"
        );
        assert!(mounts[1].read_only, "mount options say ro");
        assert!(!mounts[2].read_only);
    }

    #[test]
    fn disk_names_decode_udev_escapes_and_follow_links() {
        let root = env::temp_dir().join(format!("arl-platform-disk-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for folder in ["dev", "by-uuid", "by-label"] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        fs::write(root.join("dev/sdb1"), b"").unwrap();
        fs::write(root.join("dev/sdc1"), b"").unwrap();
        symlink("../dev/sdb1", root.join("by-uuid/1234-ABCD")).unwrap();
        symlink("../dev/sdc1", root.join("by-uuid/0123456789ABCDEF")).unwrap();
        symlink("../dev/sdb1", root.join("by-label/AMIGA\\x20GAMES")).unwrap();

        let serials = DiskNames::read(&root.join("by-uuid"));
        let labels = DiskNames::read(&root.join("by-label"));
        let (b, c) = (
            fs::canonicalize(root.join("dev/sdb1")).unwrap(),
            fs::canonicalize(root.join("dev/sdc1")).unwrap(),
        );
        assert_eq!(serials.get(&b).as_deref(), Some("1234-ABCD"));
        assert_eq!(serials.get(&c).as_deref(), Some("0123456789ABCDEF"));
        assert_eq!(labels.get(&b).as_deref(), Some("AMIGA GAMES"));
        assert_eq!(labels.get(&c), None);
        assert!(DiskNames::read(&root.join("missing")).0.is_empty());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn unescape_keeps_incomplete_escapes() {
        assert_eq!(unescape(b"a\\04", b"\\", 3, 8), b"a\\04");
        assert_eq!(unescape(b"\\777\\040", b"\\", 3, 8), b"\\777 ");
        assert_eq!(unescape(b"x\\x2", b"\\x", 2, 16), b"x\\x2");
        assert_eq!(unescape(b"\\xc3\\xa4", b"\\x", 2, 16), "ä".as_bytes());
    }

    #[test]
    fn this_machine_answers() {
        let platform = LinuxPlatform::native();
        for volume in platform.volumes() {
            assert!(volume.capacity >= volume.free);
        }
        assert!(platform.memory_mb() > 0);
        assert_eq!(
            platform.paths(Some(Path::new("/stick/ARL"))),
            AppPaths::portable(Path::new("/stick/ARL"))
        );
        assert!(platform.paths(None).data.ends_with("amiga-rocket-launcher"));
        assert!(platform.open_web_address("file:///etc/passwd").is_err());
        assert!(platform.rom_folders().iter().all(|folder| folder.is_dir()));
    }
}
