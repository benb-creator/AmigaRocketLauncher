//! `StickTree`: a folder laid out like a stick.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::util::icon;
use crate::{
    AdfBuilder, DmsBuilder, IsoBuilder, LhaBuilder, RomBuilder, SevenZipBuilder, SlaveBuilder,
    ZipBuilder,
};

/// A folder that stands in for a stick: files are added by relative path (with `/`), folders on
/// the way are created. A tree made by `new()` lives in the system's temporary folder (`TMPDIR`)
/// and is deleted when dropped.
#[derive(Debug)]
pub struct StickTree {
    root: PathBuf,
    temporary: bool,
}

impl StickTree {
    /// An empty temporary folder.
    pub fn new() -> StickTree {
        let base = std::env::temp_dir();
        let stamp = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let root = (0..)
            .map(|n| base.join(format!("arl-stick-{}-{stamp}-{n}", std::process::id())))
            .find(|root| match fs::create_dir(root) {
                Ok(()) => true,
                Err(error) if error.kind() == ErrorKind::AlreadyExists => false,
                Err(error) => panic!("cannot create {}: {error}", root.display()),
            })
            .unwrap();
        StickTree {
            root,
            temporary: true,
        }
    }

    /// A tree in an existing or new folder that stays when dropped.
    pub fn at(root: &Path) -> StickTree {
        fs::create_dir_all(root).unwrap();
        StickTree {
            root: root.to_path_buf(),
            temporary: false,
        }
    }

    /// A temporary tree with `add_sample()`.
    pub fn sample() -> StickTree {
        let stick = StickTree::new();
        stick.add_sample();
        stick
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The full path of `path`.
    pub fn path(&self, path: &str) -> PathBuf {
        self.root.join(path)
    }

    /// Writes a file, replacing one that is there; returns its full path.
    pub fn add_file(&self, path: &str, data: &[u8]) -> PathBuf {
        let full = self.path(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(&full, data).unwrap();
        full
    }

    pub fn add_folder(&self, path: &str) -> PathBuf {
        let full = self.path(path);
        fs::create_dir_all(&full).unwrap();
        full
    }

    /// Removes a file or a folder with its content.
    pub fn remove(&self, path: &str) {
        let full = self.path(path);
        if full.is_dir() {
            fs::remove_dir_all(full).unwrap();
        } else {
            fs::remove_file(full).unwrap();
        }
    }

    /// Sets the modification time of a file to `seconds` after 1970.
    pub fn set_modified(&self, path: &str, seconds: u64) {
        let time = SystemTime::UNIX_EPOCH + Duration::from_secs(seconds);
        fs::File::options()
            .write(true)
            .open(self.path(path))
            .unwrap()
            .set_modified(time)
            .unwrap();
    }

    /// The folders and files that Windows, macOS and Linux leave on sticks, which a scan skips.
    pub fn add_system_files(&self) {
        self.add_file("System Volume Information/IndexerVolumeGuid", b"{0}");
        self.add_file(".Spotlight-V100/Store-V2/store.db", b"db");
        self.add_file(".fseventsd/fseventsd-uuid", b"uuid");
        self.add_folder(".Trashes/501");
        self.add_file(".Trash-1000/files/Deleted.adf", &AdfBuilder::new().build());
        self.add_file("Games/._Alpha.lha", b"\x00\x05\x16\x07AppleDouble");
    }

    /// A stick with one game of each kind, all synthetic, plus ROM-like files and system files:
    ///
    /// | Path | Content |
    /// |---|---|
    /// | `Games/Alpha.lha` | WHDLoad package `Alpha/Alpha.slave` (header level 1) |
    /// | `Games/Beta_v2.0_AGA.lha` | WHDLoad package `Beta/Beta.slave` for AGA and 68020 (level 2) |
    /// | `Games/Gamma/Gamma.slave` | unpacked WHDLoad game, with `Games/Gamma.info` |
    /// | `Games/Delta (1990)(Synthetic)(Disk 1 of 2).adf`, `(Disk 2 of 2)` | two-disk set, disk 1 bootable |
    /// | `Games/Epsilon (1991)(Synthetic).adf` | single bootable disk |
    /// | `Games/Zeta (1989)(Synthetic).dms` | DMS of a bootable disk |
    /// | `Games/Eta (1992)(Synthetic).zip` | ZIP with `Eta (1992)(Synthetic).adf` |
    /// | `Games/Theta (1993)(Synthetic).7z` | 7z with `Theta (1993)(Synthetic).adf` |
    /// | `Games/Iota (1994)(Synthetic).iso` | CD32 disc |
    /// | `Kickstarts/kick34005.A500`, `kick40068.A1200` | ROM-like files 34.5 and 40.68 |
    ///
    /// and the system files of `add_system_files()`.
    pub fn add_sample(&self) {
        let slave = |name: &str| SlaveBuilder::new().name(name).copy("1990 Synthetic");
        let icon = icon();
        let disk = |volume: &str, seed: u32| AdfBuilder::new().bootable().volume(volume).seed(seed);

        let alpha = LhaBuilder::new()
            .add_file("Alpha.info", &icon)
            .add_folder("Alpha")
            .add_file("Alpha/Alpha.slave", &slave("Alpha").build())
            .add_file("Alpha/Alpha.info", &icon)
            .build();
        self.add_file("Games/Alpha.lha", &alpha);
        let beta = LhaBuilder::new()
            .level(2)
            .add_file("Beta.info", &icon)
            .add_file(
                "Beta/Beta.slave",
                &slave("Beta").needs_aga().needs_68020().build(),
            )
            .add_file("Beta/Beta.info", &icon)
            .build();
        self.add_file("Games/Beta_v2.0_AGA.lha", &beta);
        self.add_file("Games/Gamma.info", &icon);
        self.add_file("Games/Gamma/Gamma.slave", &slave("Gamma").build());
        self.add_file("Games/Gamma/Gamma.info", &icon);

        self.add_file(
            "Games/Delta (1990)(Synthetic)(Disk 1 of 2).adf",
            &disk("Delta 1", 1).build(),
        );
        self.add_file(
            "Games/Delta (1990)(Synthetic)(Disk 2 of 2).adf",
            &AdfBuilder::new().volume("Delta 2").seed(2).build(),
        );
        self.add_file(
            "Games/Epsilon (1991)(Synthetic).adf",
            &disk("Epsilon", 3).build(),
        );
        let zeta = DmsBuilder::new(&disk("Zeta", 0).build()).build();
        self.add_file("Games/Zeta (1989)(Synthetic).dms", &zeta);
        let eta = ZipBuilder::new()
            .add_file("Eta (1992)(Synthetic).adf", &disk("Eta", 0).build())
            .build();
        self.add_file("Games/Eta (1992)(Synthetic).zip", &eta);
        let theta = SevenZipBuilder::new()
            .add_file("Theta (1993)(Synthetic).adf", &disk("Theta", 0).build())
            .build();
        self.add_file("Games/Theta (1993)(Synthetic).7z", &theta);
        let iota = IsoBuilder::new()
            .cd32()
            .volume("IOTA")
            .add_file("Iota", b"exe")
            .build();
        self.add_file("Games/Iota (1994)(Synthetic).iso", &iota);

        self.add_file(
            "Kickstarts/kick34005.A500",
            &RomBuilder::new(34, 5).small().build(),
        );
        self.add_file(
            "Kickstarts/kick40068.A1200",
            &RomBuilder::new(40, 68).build(),
        );
        self.add_system_files();
    }
}

impl Default for StickTree {
    fn default() -> StickTree {
        StickTree::new()
    }
}

impl Drop for StickTree {
    fn drop(&mut self) {
        if self.temporary {
            // A failed clean-up must not turn a passing test into a panic.
            let _ = fs::remove_dir_all(&self.root);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_and_folders_are_created_and_removed() {
        let stick = StickTree::new();
        let file = stick.add_file("A/B/c.adf", b"disk");
        assert_eq!(fs::read(&file).unwrap(), b"disk");
        assert!(stick.add_folder("Empty").is_dir());
        stick.add_file("A/B/c.adf", b"new");
        assert_eq!(fs::read(&file).unwrap(), b"new");
        stick.remove("A");
        assert!(!stick.path("A").exists());
        assert!(stick.path("Empty").exists());
    }

    #[test]
    fn modification_time_is_set() {
        let stick = StickTree::new();
        stick.add_file("game.adf", b"x");
        stick.set_modified("game.adf", 1_000_000_000);
        let modified = fs::metadata(stick.path("game.adf"))
            .unwrap()
            .modified()
            .unwrap();
        assert_eq!(
            modified,
            SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000)
        );
    }

    #[test]
    fn temporary_trees_are_separate_and_deleted_on_drop() {
        let a = StickTree::new();
        let b = StickTree::new();
        assert_ne!(a.root(), b.root());
        let root = a.root().to_path_buf();
        drop(a);
        assert!(!root.exists());
        assert!(b.root().exists());
    }

    #[test]
    fn sample_holds_the_listed_files() {
        let stick = StickTree::sample();
        for path in [
            "Games/Alpha.lha",
            "Games/Beta_v2.0_AGA.lha",
            "Games/Gamma/Gamma.slave",
            "Games/Delta (1990)(Synthetic)(Disk 2 of 2).adf",
            "Games/Zeta (1989)(Synthetic).dms",
            "Games/Iota (1994)(Synthetic).iso",
            "Kickstarts/kick40068.A1200",
            "System Volume Information/IndexerVolumeGuid",
            ".Trashes/501",
        ] {
            assert!(stick.path(path).exists(), "{path}");
        }
        let delta = fs::read(stick.path("Games/Delta (1990)(Synthetic)(Disk 1 of 2).adf"));
        assert_eq!(delta.unwrap().len(), AdfBuilder::DD_SIZE);
    }
}
