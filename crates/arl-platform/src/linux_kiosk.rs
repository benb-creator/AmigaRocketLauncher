//! Drives and power for `LinuxPlatform`: eject through udisks2 on any Linux; on a kiosk system
//! (Raspberry Pi OS Lite and other systems without a desktop, where nothing mounts sticks) also
//! mounting new partitions of USB drives, shutting down and restarting.

use std::collections::{HashMap, HashSet};
use std::env;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, PoisonError};

use crate::linux::{DiskNames, Mount};
use crate::{Capabilities, PlatformError, PowerAction};

/// Drives and power through udisks2 and systemd.
pub(crate) struct Kiosk {
    /// Whether ARL owns the device (`Kiosk::detect`).
    active: bool,
    /// `/`, or a folder with `sys`, `dev` and `proc` in tests.
    root: PathBuf,
    /// The folder of `udisksctl`, `umount` and `systemctl`; empty to find them on the search path.
    programs: PathBuf,
    /// The partitions present that were seen before. Each is mounted at most once, so that one the
    /// user ejected or unmounted, or one that cannot be mounted, stays so until it is pulled out.
    seen: Mutex<HashSet<String>>,
}

impl Kiosk {
    /// The kiosk support of this system; whether it is a kiosk is decided now.
    pub(crate) fn native() -> Kiosk {
        let input = fs::read_link("/proc/self/fd/0").ok();
        let active = Kiosk::detect(|name| env::var_os(name), input.as_deref());
        Kiosk::new(active, Path::new("/"), Path::new(""))
    }

    fn new(active: bool, root: &Path, programs: &Path) -> Kiosk {
        Kiosk {
            active,
            root: root.to_path_buf(),
            programs: programs.to_path_buf(),
            seen: Mutex::new(HashSet::new()),
        }
    }

    /// Whether ARL owns the device. `ARL_KIOSK` decides when it is set ("0" is no). Otherwise ARL is
    /// a kiosk when its standard input (`input`) is a virtual console, as under `arl-kiosk@.service`
    /// or after a console autologin; a desktop's terminal and SSH give a pseudo terminal.
    fn detect(var: impl Fn(&str) -> Option<OsString>, input: Option<&Path>) -> bool {
        if let Some(value) = var("ARL_KIOSK").filter(|value| !value.is_empty()) {
            return value != "0";
        }
        input
            .and_then(|path| path.as_os_str().as_bytes().strip_prefix(b"/dev/tty"))
            .is_some_and(|number| !number.is_empty() && number.iter().all(u8::is_ascii_digit))
    }

    /// Eject everywhere; power and kiosk only on a kiosk. `LinuxPlatform` adds web addresses.
    pub(crate) fn capabilities(&self) -> Capabilities {
        Capabilities {
            open_web_address: false,
            power: self.active,
            kiosk: self.active,
            eject: true,
        }
    }

    /// On a kiosk, mounts the partitions of removable drives that have a file system and were not
    /// seen before. A drive with a file system of the system on it (a Pi started from a stick) is
    /// left alone.
    pub(crate) fn mount_new_volumes(&self) -> Result<(), PlatformError> {
        if !self.active {
            return Ok(());
        }
        let table = self.mount_table()?;
        let mounted = self.mounted(&table);
        // udev links a partition there once it has found a file system on it.
        let uuids = DiskNames::read(&self.root.join("dev/disk/by-uuid"));
        let class = self.root.join("sys/class/block");
        let names = fs::read_dir(&class).map_err(|error| {
            PlatformError::Failed(format!("cannot list the block devices: {error}"))
        })?;
        let disks = names
            .flatten()
            .filter_map(|entry| Block::open(&class, &entry.file_name()))
            .filter(|block| !block.is_partition() && block.is_removable());
        let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        let mut present = HashSet::new();
        for disk in disks {
            let volumes = disk.volumes();
            if mounted.holds_system(&volumes) {
                continue;
            }
            // The kernel numbers disks as they come (since Linux 5.15): a stick put in again is new.
            let sequence = fs::read_to_string(disk.sys.join("diskseq")).unwrap_or_default();
            for block in volumes {
                let Some(uuid) = uuids.get(&self.root.join("dev").join(&block.name)) else {
                    continue;
                };
                let key = format!(
                    "{}:{}:{uuid}",
                    block.name.to_string_lossy(),
                    sequence.trim()
                );
                if seen.insert(key.clone()) && !mounted.contains(&block) {
                    let device = block.device();
                    match self.udisks("mount", &device) {
                        Ok(()) => log::info!("mounted {}", device.display()),
                        // udisks has not taken up the new partition yet; the next round tries again.
                        Err(PlatformError::Failed(text)) if text.contains("looking up object") => {
                            seen.remove(&key);
                        }
                        Err(PlatformError::NotSupported) => log::warn!(
                            "cannot mount {}: udisksctl is missing (package udisks2)",
                            device.display()
                        ),
                        Err(error) => log::warn!("cannot mount {}: {error}", device.display()),
                    }
                }
                present.insert(key);
            }
        }
        seen.retain(|key| present.contains(key));
        Ok(())
    }

    /// Unmounts every volume of the drive that holds `mount`, then powers the drive off. Refused
    /// while a file system of the system is on the same drive.
    pub(crate) fn eject(&self, mount: &Path) -> Result<(), PlatformError> {
        let table = self.mount_table()?;
        let source = Mount::list(&table)
            .into_iter()
            .find(|volume| volume.point == mount)
            .ok_or_else(|| {
                PlatformError::Failed(format!("not a mounted volume: {}", mount.display()))
            })?
            .source;
        let disk = Block::open(&self.root.join("sys/class/block"), &self.name(&source))
            .ok_or_else(|| PlatformError::Failed(format!("no block device: {}", source.display())))?
            .disk();
        let drive = disk.device();
        let volumes = disk.volumes();
        let mounted = self.mounted(&table);
        if mounted.holds_system(&volumes) {
            return Err(PlatformError::Busy(format!(
                "the system runs from {}",
                drive.display()
            )));
        }
        for block in volumes.iter().filter(|block| mounted.contains(block)) {
            let device = block.device();
            match self.udisks("unmount", &device) {
                // Without udisks2 only root, or anyone for an fstab entry with `user`, can unmount.
                Err(PlatformError::NotSupported) => self.run("umount", &[device.as_os_str()]),
                result => result,
            }?;
        }
        // The volumes are unmounted, so the drive can be pulled out even when it stays powered.
        if let Err(error) = self.udisks("power-off", &drive) {
            log::warn!("cannot power off {}: {error}", drive.display());
        }
        Ok(())
    }

    pub(crate) fn power(&self, action: PowerAction) -> Result<(), PlatformError> {
        if !self.active {
            return Err(PlatformError::NotSupported);
        }
        let verb = match action {
            PowerAction::ShutDown => "poweroff",
            PowerAction::Restart => "reboot",
        };
        self.run(
            "systemctl",
            &[OsStr::new("--no-ask-password"), OsStr::new(verb)],
        )
    }

    fn mount_table(&self) -> Result<Vec<u8>, PlatformError> {
        fs::read(self.root.join("proc/self/mountinfo"))
            .map_err(|error| PlatformError::Failed(format!("cannot read the mount table: {error}")))
    }

    fn mounted(&self, table: &[u8]) -> Mounted {
        let volumes: HashSet<OsString> = Mount::list(table)
            .iter()
            .map(|volume| self.name(&volume.source))
            .collect();
        let devices = table
            .split(|&byte| byte == b'\n')
            // The source follows the type after " - "; spaces inside fields are escaped (proc(5)).
            .filter_map(|line| {
                let separator = line.windows(3).position(|bytes| bytes == b" - ")?;
                line[separator + 3..].split(|&byte| byte == b' ').nth(1)
            })
            .filter(|source| source.starts_with(b"/dev/"))
            .map(|source| {
                let name = self.name(Path::new(OsStr::from_bytes(source)));
                let volume = volumes.contains(&name);
                (name, volume)
            })
            .collect();
        Mounted(devices)
    }

    /// The kernel name of a device node, or of the node a link such as `/dev/disk/by-uuid/…` names.
    fn name(&self, device: &Path) -> OsString {
        let resolved = fs::canonicalize(self.root.join(device.strip_prefix("/").unwrap_or(device)));
        resolved
            .as_deref()
            .unwrap_or(device)
            .file_name()
            .unwrap_or_default()
            .to_owned()
    }

    /// Runs `udisksctl <verb>` on a block device. It must not ask for a password: nobody could type it.
    fn udisks(&self, verb: &str, device: &Path) -> Result<(), PlatformError> {
        self.run(
            "udisksctl",
            &[
                OsStr::new(verb),
                OsStr::new("--block-device"),
                device.as_os_str(),
                OsStr::new("--no-user-interaction"),
            ],
        )
    }

    /// Runs a program of the system and waits for it; `NotSupported` when it is not installed.
    fn run(&self, program: &str, arguments: &[&OsStr]) -> Result<(), PlatformError> {
        let output = match Command::new(self.programs.join(program))
            .args(arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .output()
        {
            Ok(output) => output,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err(PlatformError::NotSupported);
            }
            Err(error) => return Err(PlatformError::Failed(format!("{program}: {error}"))),
        };
        if output.status.success() {
            return Ok(());
        }
        let text = match String::from_utf8_lossy(&output.stderr).trim() {
            "" => format!("{program} ended with {}", output.status),
            text => text.to_string(),
        };
        // udisks reports `DeviceBusy`, umount "target is busy".
        Err(if text.to_ascii_lowercase().contains("busy") {
            PlatformError::Busy(text)
        } else {
            PlatformError::Failed(text)
        })
    }
}

/// The block devices of the mount table by kernel name, each with whether it is mounted as a volume
/// (a stick) rather than as a file system of the system.
struct Mounted(HashMap<OsString, bool>);

impl Mounted {
    fn contains(&self, block: &Block) -> bool {
        self.0.contains_key(&block.name)
    }

    /// Whether a file system of the system is on one of `blocks`, the volumes of a drive.
    fn holds_system(&self, blocks: &[Block]) -> bool {
        blocks
            .iter()
            .any(|block| self.0.get(&block.name) == Some(&false))
    }
}

/// A block device in sysfs: a disk or a partition of one.
#[derive(Clone, Debug)]
pub(crate) struct Block {
    /// The kernel's name, such as `sdb1`.
    name: OsString,
    /// Its folder below `/sys/devices`. The path runs through the bus of the disk; a partition's
    /// folder is inside its disk's.
    sys: PathBuf,
}

impl Block {
    /// The block device `name` of `class` (`/sys/class/block`), if there is one.
    pub(crate) fn open(class: &Path, name: &OsStr) -> Option<Block> {
        let sys = fs::canonicalize(class.join(name)).ok()?;
        Some(Block {
            name: name.to_owned(),
            sys,
        })
    }

    fn is_partition(&self) -> bool {
        self.sys.join("partition").exists()
    }

    /// The disk this is on, which is itself unless it is a partition.
    fn disk(&self) -> Block {
        match self.sys.parent() {
            Some(sys) if self.is_partition() => Block {
                name: sys.file_name().unwrap_or_default().to_owned(),
                sys: sys.to_path_buf(),
            },
            _ => self.clone(),
        }
    }

    /// Whether its disk is on USB or MMC (an SD card), or the kernel marks the disk removable.
    pub(crate) fn is_removable(&self) -> bool {
        self.sys.components().any(|part| {
            let part = part.as_os_str().as_bytes();
            part.starts_with(b"usb") || part.starts_with(b"mmc")
        }) || fs::read(self.disk().sys.join("removable")).is_ok_and(|flag| flag.starts_with(b"1"))
    }

    /// The partitions of a disk in name order; the disk itself when it has none (a stick formatted
    /// without a partition table).
    fn volumes(&self) -> Vec<Block> {
        let mut partitions: Vec<Block> = fs::read_dir(&self.sys)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| Block {
                name: entry.file_name(),
                sys: entry.path(),
            })
            .filter(Block::is_partition)
            .collect();
        if partitions.is_empty() {
            return vec![self.clone()];
        }
        partitions.sort_by(|a, b| a.name.cmp(&b.name));
        partitions
    }

    fn device(&self) -> PathBuf {
        Path::new("/dev").join(&self.name)
    }
}

#[cfg(test)]
mod tests {
    use std::fs::OpenOptions;
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, symlink};
    use std::sync::OnceLock;

    use super::*;

    /// A system in a folder: sysfs, device nodes, the mount table, and stand-ins for `udisksctl`,
    /// `umount` and `systemctl`.
    struct World {
        root: PathBuf,
        mounts: Vec<(String, String)>,
    }

    const STICK: &str = "platform/scb/fd500000.pcie/pci0000:00/0000:00:00.0/0000:01:00.0/usb2/2-1/2-1:1.0/host0/target0:0:0/0:0:0:0";
    const SD_CARD: &str = "platform/emmc2bus/fe340000.mmc/mmc_host/mmc0/mmc0:aaaa";
    const SATA: &str = "pci0000:00/0000:00:17.0/ata1/host0/target0:0:0/0:0:0:0";

    impl World {
        fn new(name: &str) -> World {
            let root = env::temp_dir().join(format!("arl-kiosk-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            for folder in ["sys/class/block", "dev/disk/by-uuid", "proc/self", "bin"] {
                fs::create_dir_all(root.join(folder)).unwrap();
            }
            // Device nodes and links of the tests resolve to canonical paths.
            let root = fs::canonicalize(root).unwrap();
            for program in ["udisksctl", "umount", "systemctl"] {
                symlink(World::stand_in(), root.join("bin").join(program)).unwrap();
            }
            let world = World {
                root,
                mounts: Vec::new(),
            };
            world.write_mounts();
            world
        }

        /// The stand-in program. It is written once, before any test runs a program: a child forked
        /// while the script is open for writing keeps it open, and running it fails with ETXTBSY.
        fn stand_in() -> &'static Path {
            static SCRIPT: OnceLock<PathBuf> = OnceLock::new();
            SCRIPT.get_or_init(|| {
                let path = env::temp_dir().join("arl-kiosk-stand-in");
                // Another test run may be using the file; it keeps the old one.
                let new = path.with_extension(std::process::id().to_string());
                let mut file = OpenOptions::new()
                    .write(true)
                    .create(true)
                    .truncate(true)
                    .mode(0o755)
                    .open(&new)
                    .unwrap();
                // Writes its command line to `calls` beside it; fails with the text that a line
                // "<command line><tab><text>" of `answers` gives.
                file.write_all(
                    b"#!/bin/sh\n\
                      line=\"$(basename \"$0\") $*\"\n\
                      dir=$(dirname \"$0\")\n\
                      echo \"$line\" >> \"$dir/calls\"\n\
                      answer=$(grep -F \"$line\t\" \"$dir/answers\" 2>/dev/null | cut -f2)\n\
                      [ -z \"$answer\" ] && exit 0\n\
                      echo \"$answer\" >&2\n\
                      exit 1\n",
                )
                .unwrap();
                drop(file);
                fs::rename(new, &path).unwrap();
                path
            })
        }

        fn kiosk(&self, active: bool) -> Kiosk {
            Kiosk::new(active, &self.root, &self.root.join("bin"))
        }

        /// A disk on `bus` with its partitions; `sequence` is the kernel's disk number.
        fn add_disk(&self, bus: &str, disk: &str, sequence: u32, partitions: &[&str]) {
            let sys = self
                .root
                .join("sys/devices")
                .join(bus)
                .join("block")
                .join(disk);
            fs::create_dir_all(&sys).unwrap();
            fs::write(sys.join("removable"), "0\n").unwrap();
            fs::write(sys.join("diskseq"), format!("{sequence}\n")).unwrap();
            symlink(&sys, self.root.join("sys/class/block").join(disk)).unwrap();
            fs::write(self.root.join("dev").join(disk), b"").unwrap();
            for (number, partition) in partitions.iter().enumerate() {
                fs::create_dir_all(sys.join(partition)).unwrap();
                fs::write(
                    sys.join(partition).join("partition"),
                    format!("{}\n", number + 1),
                )
                .unwrap();
                symlink(
                    sys.join(partition),
                    self.root.join("sys/class/block").join(partition),
                )
                .unwrap();
                fs::write(self.root.join("dev").join(partition), b"").unwrap();
            }
        }

        fn remove_disk(&self, disk: &str) {
            let class = self.root.join("sys/class/block");
            let sys = fs::canonicalize(class.join(disk)).unwrap();
            for entry in fs::read_dir(&class).unwrap().flatten() {
                if fs::canonicalize(entry.path()).is_ok_and(|target| target.starts_with(&sys)) {
                    let name = entry.file_name();
                    fs::remove_file(entry.path()).unwrap();
                    fs::remove_file(self.root.join("dev").join(name)).unwrap();
                }
            }
            fs::remove_dir_all(sys).unwrap();
            // udev removes the links with the device; dangling ones are skipped all the same.
            for entry in fs::read_dir(self.root.join("dev/disk/by-uuid"))
                .unwrap()
                .flatten()
            {
                if fs::canonicalize(entry.path()).is_err() {
                    fs::remove_file(entry.path()).unwrap();
                }
            }
        }

        fn set_removable_flag(&self, disk: &str) {
            let sys = fs::canonicalize(self.root.join("sys/class/block").join(disk)).unwrap();
            fs::write(sys.join("removable"), "1\n").unwrap();
        }

        /// The link udev makes for a device with a file system.
        fn add_uuid(&self, device: &str, uuid: &str) {
            symlink(
                format!("../../{device}"),
                self.root.join("dev/disk/by-uuid").join(uuid),
            )
            .unwrap();
        }

        fn mount(&mut self, device: &str, point: &str) {
            self.mounts.push((device.to_string(), point.to_string()));
            self.write_mounts();
        }

        fn unmount(&mut self, device: &str) {
            self.mounts.retain(|(mounted, _)| mounted != device);
            self.write_mounts();
        }

        /// The mount table with a few system mounts and those of `mounts` (points escaped as there).
        fn write_mounts(&self) {
            let mut table = String::from(
                "22 28 0:21 / /sys rw,nosuid,nodev,noexec,relatime shared:7 - sysfs sysfs rw\n\
                 26 28 0:24 / /run rw,nosuid,nodev,noexec,relatime shared:5 - tmpfs tmpfs rw,mode=755\n",
            );
            for (index, (device, point)) in self.mounts.iter().enumerate() {
                table.push_str(&format!(
                    "{} 28 8:{index} / {point} rw,relatime shared:{index} - vfat {device} rw\n",
                    100 + index
                ));
            }
            fs::write(self.root.join("proc/self/mountinfo"), table).unwrap();
        }

        /// Makes the stand-in fail for this command line with this text on standard error.
        fn fail(&self, command: &str, text: &str) {
            let mut answers = OpenOptions::new()
                .append(true)
                .create(true)
                .open(self.root.join("bin/answers"))
                .unwrap();
            writeln!(answers, "{command}\t{text}").unwrap();
        }

        /// The command lines run since the last call.
        fn calls(&self) -> Vec<String> {
            let path = self.root.join("bin/calls");
            let calls = fs::read_to_string(&path).unwrap_or_default();
            let _ = fs::remove_file(path);
            calls.lines().map(str::to_string).collect()
        }
    }

    impl Drop for World {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn mount(device: &str) -> String {
        format!("udisksctl mount --block-device {device} --no-user-interaction")
    }

    fn unmount(device: &str) -> String {
        format!("udisksctl unmount --block-device {device} --no-user-interaction")
    }

    fn power_off(device: &str) -> String {
        format!("udisksctl power-off --block-device {device} --no-user-interaction")
    }

    #[test]
    fn kiosk_on_a_virtual_console_or_when_told() {
        let none = |_: &str| None::<OsString>;
        let told =
            |value: &'static str| move |name: &str| (name == "ARL_KIOSK").then(|| value.into());
        assert!(Kiosk::detect(none, Some(Path::new("/dev/tty1"))));
        assert!(Kiosk::detect(none, Some(Path::new("/dev/tty12"))));
        assert!(!Kiosk::detect(none, Some(Path::new("/dev/pts/0"))));
        assert!(!Kiosk::detect(none, Some(Path::new("/dev/ttyS0"))));
        assert!(!Kiosk::detect(none, Some(Path::new("/dev/tty"))));
        assert!(!Kiosk::detect(none, Some(Path::new("/dev/null"))));
        assert!(!Kiosk::detect(none, None));
        assert!(Kiosk::detect(told("1"), Some(Path::new("/dev/pts/3"))));
        assert!(Kiosk::detect(told("yes"), None));
        assert!(!Kiosk::detect(told("0"), Some(Path::new("/dev/tty1"))));
        assert!(Kiosk::detect(told(""), Some(Path::new("/dev/tty1"))));
    }

    #[test]
    fn power_only_on_a_kiosk() {
        let world = World::new("power");
        let desktop = world.kiosk(false);
        assert_eq!(
            desktop.capabilities(),
            Capabilities {
                eject: true,
                ..Capabilities::default()
            }
        );
        assert_eq!(
            desktop.power(PowerAction::ShutDown),
            Err(PlatformError::NotSupported)
        );
        assert!(world.calls().is_empty());

        let kiosk = world.kiosk(true);
        let capabilities = kiosk.capabilities();
        assert!(capabilities.power && capabilities.kiosk && capabilities.eject);
        assert_eq!(kiosk.power(PowerAction::ShutDown), Ok(()));
        assert_eq!(kiosk.power(PowerAction::Restart), Ok(()));
        assert_eq!(
            world.calls(),
            [
                "systemctl --no-ask-password poweroff",
                "systemctl --no-ask-password reboot"
            ]
        );
        world.fail(
            "systemctl --no-ask-password reboot",
            "Call to Reboot failed: Access denied",
        );
        assert!(
            matches!(kiosk.power(PowerAction::Restart), Err(PlatformError::Failed(text)) if text.contains("Access denied"))
        );
    }

    #[test]
    fn new_partitions_of_removable_drives_are_mounted_once() {
        let mut world = World::new("mount");
        // The Pi's own card with a spare partition, a fixed disk, a stick with a second partition
        // that has no file system yet, a stick without a partition table, a stick mounted before,
        // and a card reader on SATA that the kernel marks removable.
        world.add_disk(
            SD_CARD,
            "mmcblk0",
            1,
            &["mmcblk0p1", "mmcblk0p2", "mmcblk0p3"],
        );
        world.add_disk(SATA, "sda", 2, &["sda1"]);
        world.add_disk(STICK, "sdb", 3, &["sdb1", "sdb2"]);
        world.add_disk(&STICK.replace("2-1", "2-2"), "sdc", 4, &[]);
        world.add_disk(&STICK.replace("2-1", "2-3"), "sdd", 5, &["sdd1"]);
        world.add_disk(&SATA.replace("ata1", "ata2"), "sde", 6, &["sde1"]);
        world.set_removable_flag("sde");
        for (device, uuid) in [
            ("mmcblk0p1", "4AD7-B4D9"),
            ("mmcblk0p2", "fc7a1f9e-4580-4e1e-b72f-0cde6ad64e1b"),
            ("mmcblk0p3", "1111-2222"),
            ("sda1", "C0FFEE00"),
            ("sdb1", "1234-ABCD"),
            ("sdc", "5678-EF01"),
            ("sdd1", "9ABC-DEF0"),
            ("sde1", "2468-ACE0"),
        ] {
            world.add_uuid(device, uuid);
        }
        world.mount("/dev/mmcblk0p2", "/");
        world.mount("/dev/mmcblk0p1", "/boot/firmware");
        world.mount("/dev/sdd1", "/media/pi/BEFORE");

        let desktop = world.kiosk(false);
        assert_eq!(desktop.mount_new_volumes(), Ok(()));
        assert!(world.calls().is_empty(), "a desktop mounts by itself");

        let kiosk = world.kiosk(true);
        assert_eq!(kiosk.mount_new_volumes(), Ok(()));
        let mut calls = world.calls();
        calls.sort();
        assert_eq!(
            calls,
            [mount("/dev/sdb1"), mount("/dev/sdc"), mount("/dev/sde1")]
        );

        // Mounted, then unmounted by the user or another program: it stays unmounted.
        world.mount("/dev/sdb1", "/media/pi/STICK");
        kiosk.mount_new_volumes().unwrap();
        world.unmount("/dev/sdb1");
        world.unmount("/dev/sdd1");
        kiosk.mount_new_volumes().unwrap();
        assert!(world.calls().is_empty());

        // A file system that udev finds later.
        world.add_uuid("sdb2", "AAAA-BBBB");
        kiosk.mount_new_volumes().unwrap();
        assert_eq!(world.calls(), [mount("/dev/sdb2")]);

        // Pulled out and put in again, seen in between or not.
        world.remove_disk("sdb");
        kiosk.mount_new_volumes().unwrap();
        world.add_disk(STICK, "sdb", 3, &["sdb1"]);
        world.add_uuid("sdb1", "1234-ABCD");
        kiosk.mount_new_volumes().unwrap();
        world.remove_disk("sdb");
        world.add_disk(STICK, "sdb", 7, &["sdb1"]);
        world.add_uuid("sdb1", "1234-ABCD");
        kiosk.mount_new_volumes().unwrap();
        assert_eq!(world.calls(), [mount("/dev/sdb1"), mount("/dev/sdb1")]);
    }

    #[test]
    fn a_failed_mount_is_tried_again_only_when_udisks_did_not_know_the_partition() {
        let world = World::new("mount-fails");
        world.add_disk(STICK, "sdb", 1, &["sdb1"]);
        world.add_disk(&STICK.replace("2-1", "2-2"), "sdc", 2, &["sdc1"]);
        world.add_uuid("sdb1", "1234-ABCD");
        world.add_uuid("sdc1", "5678-EF01");
        world.fail(
            &mount("/dev/sdb1"),
            "Error mounting /dev/sdb1: GDBus.Error:org.freedesktop.UDisks2.Error.NotAuthorizedCanObtain: Not authorized to perform operation",
        );
        world.fail(
            &mount("/dev/sdc1"),
            "Error looking up object for device /dev/sdc1",
        );
        let kiosk = world.kiosk(true);
        kiosk.mount_new_volumes().unwrap();
        kiosk.mount_new_volumes().unwrap();
        let mut calls = world.calls();
        calls.sort();
        assert_eq!(
            calls,
            [mount("/dev/sdb1"), mount("/dev/sdc1"), mount("/dev/sdc1")]
        );

        // Without udisks2 nothing can be mounted, which is no reason to stop.
        fs::remove_file(world.root.join("bin/udisksctl")).unwrap();
        world.add_disk(&STICK.replace("2-1", "2-3"), "sdd", 3, &["sdd1"]);
        world.add_uuid("sdd1", "9ABC-DEF0");
        assert_eq!(kiosk.mount_new_volumes(), Ok(()));
        assert!(world.calls().is_empty());
    }

    #[test]
    fn eject_unmounts_every_volume_of_the_drive_and_powers_it_off() {
        let mut world = World::new("eject");
        world.add_disk(STICK, "sdb", 1, &["sdb1", "sdb2"]);
        world.add_disk(&STICK.replace("2-1", "2-2"), "sdc", 2, &["sdc1"]);
        world.add_uuid("sdc1", "5678-EF01");
        world.mount("/dev/sdb2", "/media/pi/MORE\\040GAMES");
        world.mount("/dev/sdb1", "/media/pi/GAMES");
        world.mount("/dev/disk/by-uuid/5678-EF01", "/media/pi/OTHER");
        // Eject works on a desktop too.
        let kiosk = world.kiosk(false);
        assert_eq!(kiosk.eject(Path::new("/media/pi/MORE GAMES")), Ok(()));
        assert_eq!(
            world.calls(),
            [
                unmount("/dev/sdb1"),
                unmount("/dev/sdb2"),
                power_off("/dev/sdb")
            ]
        );
        assert_eq!(kiosk.eject(Path::new("/media/pi/OTHER")), Ok(()));
        assert_eq!(world.calls(), [unmount("/dev/sdc1"), power_off("/dev/sdc")]);
        assert!(matches!(
            kiosk.eject(Path::new("/media/pi/NOTHING")),
            Err(PlatformError::Failed(_))
        ));
        assert!(world.calls().is_empty());
    }

    #[test]
    fn a_busy_volume_is_not_ejected() {
        let mut world = World::new("eject-busy");
        world.add_disk(STICK, "sdb", 1, &["sdb1"]);
        world.mount("/dev/sdb1", "/media/pi/GAMES");
        world.fail(
            &unmount("/dev/sdb1"),
            "Error unmounting /dev/sdb1: GDBus.Error:org.freedesktop.UDisks2.Error.DeviceBusy: Error unmounting /dev/sdb1: target is busy",
        );
        let kiosk = world.kiosk(true);
        assert!(matches!(
            kiosk.eject(Path::new("/media/pi/GAMES")),
            Err(PlatformError::Busy(text)) if text.contains("target is busy")
        ));
        assert_eq!(world.calls(), [unmount("/dev/sdb1")]);
    }

    #[test]
    fn an_ejected_stick_that_stays_powered_is_not_mounted_again() {
        let mut world = World::new("eject-powered");
        world.add_disk(STICK, "sdb", 1, &[]);
        world.add_uuid("sdb", "1234-ABCD");
        world.mount("/dev/sdb", "/media/pi/STICK");
        world.fail(
            &power_off("/dev/sdb"),
            "Error powering off drive: The drive in use: Device /dev/sdb is mounted",
        );
        let kiosk = world.kiosk(true);
        kiosk.mount_new_volumes().unwrap();
        assert_eq!(kiosk.eject(Path::new("/media/pi/STICK")), Ok(()));
        world.unmount("/dev/sdb");
        kiosk.mount_new_volumes().unwrap();
        assert_eq!(world.calls(), [unmount("/dev/sdb"), power_off("/dev/sdb")]);
    }

    #[test]
    fn without_udisks_eject_unmounts_with_umount() {
        let mut world = World::new("eject-umount");
        fs::remove_file(world.root.join("bin/udisksctl")).unwrap();
        world.add_disk(STICK, "sdb", 1, &["sdb1"]);
        world.mount("/dev/sdb1", "/media/pi/GAMES");
        let kiosk = world.kiosk(true);
        assert_eq!(kiosk.eject(Path::new("/media/pi/GAMES")), Ok(()));
        assert_eq!(world.calls(), ["umount /dev/sdb1"]);
        world.fail(
            "umount /dev/sdb1",
            "umount: /media/pi/GAMES: must be superuser to unmount.",
        );
        assert!(matches!(
            kiosk.eject(Path::new("/media/pi/GAMES")),
            Err(PlatformError::Failed(text)) if text.contains("superuser")
        ));
    }

    #[test]
    fn the_drive_the_system_runs_from_is_left_alone() {
        let mut world = World::new("system-drive");
        // A Pi started from a stick that also has a games partition and a spare one.
        world.add_disk(STICK, "sda", 1, &["sda1", "sda2", "sda3", "sda4"]);
        for (device, uuid) in [
            ("sda1", "4AD7-B4D9"),
            ("sda2", "fc7a1f9e-4580-4e1e-b72f-0cde6ad64e1b"),
            ("sda3", "1234-ABCD"),
            ("sda4", "5678-EF01"),
        ] {
            world.add_uuid(device, uuid);
        }
        world.mount("/dev/sda2", "/");
        world.mount("/dev/sda1", "/boot/firmware");
        world.mount("/dev/sda3", "/media/arl/GAMES");
        let kiosk = world.kiosk(true);
        kiosk.mount_new_volumes().unwrap();
        assert!(matches!(
            kiosk.eject(Path::new("/media/arl/GAMES")),
            Err(PlatformError::Busy(_))
        ));
        assert!(world.calls().is_empty());
    }
}
