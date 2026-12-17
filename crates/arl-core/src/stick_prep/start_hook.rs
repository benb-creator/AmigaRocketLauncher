//! The start hook in the stick's Workbench: the block that `amiga/scripts/install` adds to
//! `S:User-Startup`, written from the PC into the System disk that the THEA1200 put on the stick,
//! so that nothing needs to be typed on the device.

use std::fs;
use std::io::{Cursor, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use arl_formats::amiga_disk::{DiskError, EntryKind, Rdb, Vhd, Volume};
use arl_store::safe_file::SafeFile;

/// Whether ARL starts with the THEA1200's Workbench without a step typed there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartHook {
    /// This preparation added it to `S:User-Startup` on the stick's System disk.
    Written,
    /// `S:User-Startup` had it already, from an earlier preparation or the typed step.
    Present,
    /// The stick has no System disk: the THEA1200 puts its Workbench on a stick the first time it
    /// starts Workbench mode with it.
    NoSystemDisk,
    /// The System disk was not as expected, so it stays as it was; the reason, for the log.
    Refused(String),
}

impl StartHook {
    /// True when ARL starts with the Workbench once Boot mode is Workbench.
    pub fn in_place(&self) -> bool {
        matches!(self, StartHook::Written | StartHook::Present)
    }
}

/// The THEA1200's Workbench System disk on a stick: a dynamic VHD with a Rigid Disk Block and an
/// FFS partition (`thea1200-route.md` 3, `TODO.md` 1).
pub(super) struct SystemDisk {
    pub(super) path: PathBuf,
    /// The disk as it was before ARL first changed it, kept once.
    backup: PathBuf,
}

impl SystemDisk {
    /// The block of `amiga/scripts/install`, byte for byte as its `Echo` lines append it.
    const HOOK: &'static [u8] =
        b"\n;ARL begin\nIf EXISTS DH2:ARL/start\n  Execute DH2:ARL/start\nEndIf\n;ARL end\n";

    pub(super) fn on(root: &Path) -> SystemDisk {
        SystemDisk {
            path: root.join("thea1200_system.vhd"),
            backup: root.join("ARL/thea1200_system.vhd.pre-arl"),
        }
    }

    /// What `add_hook` would do, without writing: `Written` means that it will write the hook.
    pub(super) fn look(&self) -> StartHook {
        match self.change() {
            Ok(_) => StartHook::Written,
            Err(hook) => hook,
        }
    }

    /// Adds the hook to `S:User-Startup`, keeping the old file as `S:User-Startup.pre-arl` as the
    /// typed step does, unless the hook is there. The disk is changed in memory, checked in full
    /// before and after, read back, and only then replaces the file on the stick; when anything
    /// looks unexpected, nothing is written.
    pub(super) fn add_hook(&self) -> StartHook {
        let (original, hooked) = match self.change() {
            Ok(disks) => disks,
            Err(hook) => return hook,
        };
        let saved = match self.backup.exists() {
            true => Ok(()),
            false => SafeFile::save(&self.backup, &original),
        }
        .and_then(|()| SafeFile::save(&self.path, &hooked));
        match saved {
            Ok(()) => StartHook::Written,
            Err(error) => StartHook::Refused(error.to_string()),
        }
    }

    /// The disk as it is and with the hook added, in memory; else what stands in the way, or
    /// `Present`.
    fn change(&self) -> Result<(Vec<u8>, Vec<u8>), StartHook> {
        let original = match fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Err(StartHook::NoSystemDisk);
            }
            Err(error) => return Err(StartHook::Refused(error.to_string())),
        };
        let hooked = match SystemDisk::hooked(original.clone()) {
            Ok(Some(hooked)) => hooked,
            Ok(None) => return Err(StartHook::Present),
            Err(error) => return Err(StartHook::Refused(error.to_string())),
        };
        // What was written must read as a disk with the hook, through the same checks.
        if !matches!(SystemDisk::hooked(hooked.clone()), Ok(None)) {
            return Err(StartHook::Refused(
                "the changed disk does not read back".into(),
            ));
        }
        Ok((original, hooked))
    }

    /// The disk with the hook added, or none when it has it.
    fn hooked(disk: Vec<u8>) -> Result<Option<Vec<u8>>, DiskError> {
        let has = |bytes: &[u8], text: &str| {
            String::from_utf8_lossy(bytes)
                .to_ascii_lowercase()
                .contains(text)
        };
        let mut vhd = Vhd::open(Cursor::new(disk))?;
        let partition = (Rdb::read(&mut vhd)?.boot().cloned()).ok_or(DiskError::NoBootPartition)?;
        let mut volume = Volume::open(&mut vhd, &partition)?;
        let before = volume.check()?;
        let unexpected = |what: &str| DiskError::Unsupported(what.to_string());
        let sequence = (volume.find("S/Startup-Sequence")?)
            .filter(|entry| entry.kind == EntryKind::File)
            .ok_or_else(|| unexpected("a System disk without S:Startup-Sequence"))?;
        if !has(&volume.read_file(&sequence)?, "execute s:user-startup") {
            return Err(unexpected("an S:Startup-Sequence without S:User-Startup"));
        }
        let s = (volume.find("S")?).ok_or_else(|| unexpected("a System disk without S:"))?;
        let (old, protect) = match volume.find("S/User-Startup")? {
            Some(file) => (volume.read_file(&file)?, file.protect),
            None => (Vec::new(), 0),
        };
        // `Search` in the install script finds the marker in any case.
        if has(&old, ";arl begin") {
            return Ok(None);
        }
        let now = SystemTime::now();
        volume.write_file(&s, "User-Startup.pre-arl", &old, protect, now)?;
        let new = [old.as_slice(), SystemDisk::HOOK].concat();
        let file = volume.write_file(&s, "User-Startup", &new, protect, now)?;
        if volume.check()?.lost != before.lost || volume.read_file(&file)? != new {
            return Err(DiskError::Damaged("the disk after the change".into()));
        }
        drop(volume);
        Ok(Some(vhd.into_inner()?.into_inner()))
    }
}

#[cfg(test)]
mod tests {
    use arl_testkit::{HardDiskBuilder, StickTree};

    use super::*;

    const SEQUENCE: &[u8] = b"If EXISTS S:User-Startup\n  Execute S:User-Startup\nEndIf\nLoadWB\n";

    fn stick(disk: Option<HardDiskBuilder>) -> StickTree {
        let stick = StickTree::new();
        if let Some(disk) = disk {
            stick.add_file("thea1200_system.vhd", &disk.build());
        }
        stick
    }

    fn user_startup(stick: &Path) -> (Vec<u8>, Option<Vec<u8>>) {
        let mut vhd = Vhd::open(Cursor::new(
            fs::read(stick.join("thea1200_system.vhd")).unwrap(),
        ))
        .unwrap();
        let partition = Rdb::read(&mut vhd).unwrap().boot().unwrap().clone();
        let mut volume = Volume::open(&mut vhd, &partition).unwrap();
        assert_eq!(volume.check().unwrap().lost, 0);
        let mut read = |path: &str| {
            let file = volume.find(path).unwrap()?;
            Some(volume.read_file(&file).unwrap())
        };
        (
            read("S/User-Startup").unwrap(),
            read("S/User-Startup.pre-arl"),
        )
    }

    #[test]
    fn the_hook_goes_into_user_startup_once() {
        let old = b"; the user's own lines\nAssign Work: DH1:\n";
        let stick = stick(Some(
            HardDiskBuilder::new()
                .file("S/Startup-Sequence", SEQUENCE)
                .file("S/user-startup", old),
        ));
        let disk = SystemDisk::on(stick.root());
        let original = fs::read(&disk.path).unwrap();
        // The look foresees it and leaves the stick as it was.
        assert_eq!(disk.look(), StartHook::Written);
        assert_eq!(fs::read(&disk.path).unwrap(), original);
        assert!(!disk.backup.exists());
        assert_eq!(disk.add_hook(), StartHook::Written);
        let (new, backup) = user_startup(stick.root());
        assert!(new.starts_with(old));
        assert!(String::from_utf8_lossy(&new).contains(";ARL begin\nIf EXISTS DH2:ARL/start\n"));
        assert_eq!(backup.as_deref(), Some(&old[..]));
        assert_eq!(fs::read(&disk.backup).unwrap(), original);

        let hooked = fs::read(&disk.path).unwrap();
        assert_eq!(disk.look(), StartHook::Present);
        assert_eq!(disk.add_hook(), StartHook::Present);
        assert_eq!(fs::read(&disk.path).unwrap(), hooked);
    }

    #[test]
    fn a_missing_user_startup_is_made_as_the_typed_step_makes_it() {
        let stick = stick(Some(
            HardDiskBuilder::new().file("S/Startup-Sequence", SEQUENCE),
        ));
        assert_eq!(SystemDisk::on(stick.root()).add_hook(), StartHook::Written);
        let (new, backup) = user_startup(stick.root());
        assert_eq!(new, SystemDisk::HOOK);
        assert_eq!(backup, Some(Vec::new()));
    }

    #[test]
    fn the_hook_typed_on_the_device_is_kept() {
        let typed = b"; mine\n\n;arl BEGIN\nIf EXISTS DH2:ARL/start\n  Execute DH2:ARL/start\nEndIf\n;ARL end\n";
        let stick = stick(Some(
            HardDiskBuilder::new()
                .file("S/Startup-Sequence", SEQUENCE)
                .file("S/User-Startup", typed),
        ));
        let disk = SystemDisk::on(stick.root());
        assert_eq!(disk.add_hook(), StartHook::Present);
        assert!(!disk.backup.exists());
    }

    #[test]
    fn without_a_system_disk_the_typed_step_stays() {
        let stick = stick(None);
        assert_eq!(SystemDisk::on(stick.root()).look(), StartHook::NoSystemDisk);
        assert_eq!(
            SystemDisk::on(stick.root()).add_hook(),
            StartHook::NoSystemDisk
        );
        assert!(!StartHook::NoSystemDisk.in_place());
    }

    #[test]
    fn an_unexpected_disk_is_left_as_it_was() {
        let disks = [
            // A Startup-Sequence that does not run S:User-Startup.
            HardDiskBuilder::new().file("S/Startup-Sequence", b"LoadWB\n"),
            HardDiskBuilder::new().file("S/User-Startup", b"; no Startup-Sequence\n"),
            // A directory cache.
            HardDiskBuilder::new()
                .boot_type(0x444F_5305)
                .file("S/Startup-Sequence", SEQUENCE),
        ];
        for disk in disks {
            let stick = stick(Some(disk));
            let system = SystemDisk::on(stick.root());
            let before = fs::read(&system.path).unwrap();
            let hook = system.add_hook();
            assert!(matches!(hook, StartHook::Refused(_)), "{hook:?}");
            assert_eq!(system.look(), hook);
            assert_eq!(fs::read(&system.path).unwrap(), before);
            assert!(!system.backup.exists());
        }
        let stick = stick(None);
        stick.add_file("thea1200_system.vhd", b"not a disk");
        assert!(matches!(
            SystemDisk::on(stick.root()).add_hook(),
            StartHook::Refused(_)
        ));
    }

    #[test]
    fn the_hook_is_the_install_scripts_block() {
        let script = include_str!("../../../../amiga/scripts/install");
        let echoed: String = script
            .lines()
            .filter_map(|line| line.trim().strip_prefix("Echo >>S:User-Startup \""))
            .map(|text| format!("{}\n", text.trim_end_matches('"')))
            .collect();
        assert_eq!(echoed.as_bytes(), SystemDisk::HOOK);
    }
}
