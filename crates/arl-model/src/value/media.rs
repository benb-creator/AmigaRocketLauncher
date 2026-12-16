use serde::{Deserialize, Serialize};

use crate::{AmigaModel, FileRef, Format, Hashes};

/// What a variant consists of.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Media {
    Floppies(FloppySet),
    Whdload(WhdloadPackage),
    Cd(CdImage),
    HardFile(HardFile),
}

impl Media {
    pub fn format(&self) -> Format {
        match self {
            Media::Floppies(_) => Format::Floppy,
            Media::Whdload(_) => Format::Whdload,
            Media::Cd(_) => Format::Cd,
            Media::HardFile(_) => Format::HardFile,
        }
    }

    /// The files in order: game disks, then save disks.
    pub fn files(&self) -> Vec<&FileRef> {
        match self {
            Media::Floppies(set) => set
                .disks
                .iter()
                .chain(&set.save_disks)
                .map(|disk| &disk.file)
                .collect(),
            Media::Whdload(package) => vec![&package.file],
            Media::Cd(cd) => vec![&cd.file],
            Media::HardFile(hard_file) => vec![&hard_file.file],
        }
    }

    /// Total size of the files in bytes.
    pub fn size(&self) -> u64 {
        self.files().iter().map(|file| file.size).sum()
    }

    /// The model to start with when nothing else is known (`amiberry.md` 4 and 6).
    pub fn default_model(&self) -> AmigaModel {
        match self {
            Media::Floppies(_) => AmigaModel::A500,
            // WHDBooter takes the A600 only when a Kickstart 2.05 is present, else the A1200.
            Media::Whdload(_) | Media::HardFile(_) => AmigaModel::A1200,
            Media::Cd(cd) => cd.system,
        }
    }

    /// True if Amiberry cannot open the files where they are.
    pub fn needs_extraction(&self) -> bool {
        let files = self.files();
        let named = |file: &FileRef, extensions: &[&str]| {
            let path = file.path.folded();
            extensions.contains(&path.rsplit_once('.').map_or("", |(_, extension)| extension))
        };
        match self {
            // Amiberry reads disk images inside one ZIP, 7z or LHA archive by member path.
            Media::Floppies(_) => files.iter().any(|file| match file.inner.len() {
                0 => false,
                1 => !named(file, &["zip", "7z", "lha", "lzh"]),
                _ => true,
            }),
            // An install at the root of an archive has the archive as its folder, with no member.
            Media::Whdload(package) if package.packed == WhdloadPacking::Folder => {
                !package.file.inner.is_empty()
                    || named(&package.file, &["zip", "rp9", "7z", "lha", "lzh", "iso"])
            }
            _ => files.iter().any(|file| !file.inner.is_empty()),
        }
    }
}

/// Floppy disks of one game, in order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FloppySet {
    pub disks: Vec<Disk>,
    pub save_disks: Vec<Disk>,
    /// The number of disks the names announce ("Disk 1 of 3").
    pub total: Option<u8>,
}

impl FloppySet {
    /// True if no disk is missing: the disks are numbered 0, 1, … up to the announced total.
    pub fn is_complete(&self) -> bool {
        let count = self.total.map_or(self.disks.len(), usize::from);
        !self.disks.is_empty()
            && self.disks.len() == count
            && self
                .disks
                .iter()
                .enumerate()
                .all(|(i, disk)| usize::from(disk.index) == i)
    }

    /// True if all disks fit into the drives at once (DF0–DF3).
    pub fn loaded_together(&self) -> bool {
        self.disks.len() <= 4
    }
}

/// One floppy disk image.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Disk {
    pub file: FileRef,
    pub image: DiskImage,
    /// Position in the set, from 0.
    pub index: u8,
    /// The label from the file name: "Disk 2", "Save".
    pub label: Option<String>,
    /// The AmigaDOS volume name from the root block.
    pub volume_name: Option<String>,
    pub bootable: bool,
    pub hashes: Hashes,
}

/// A floppy image format.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DiskImage {
    Adf,
    ExtendedAdf,
    Adz,
    Dms,
    Ipf,
    Scp,
    Fdi,
}

/// A WHDLoad install: an archive or a folder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WhdloadPackage {
    pub file: FileRef,
    pub packed: WhdloadPacking,
    pub slaves: Vec<SlaveInfo>,
    pub hashes: Hashes,
}

/// How a WHDLoad install is stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WhdloadPacking {
    Lha,
    Lzx,
    Folder,
}

/// What the header of a WHDLoad slave says.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlaveInfo {
    pub name: String,
    pub needs_aga: bool,
    pub needs_68020: bool,
    pub title: Option<String>,
}

/// A CD image for CD32 or CDTV.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CdImage {
    pub file: FileRef,
    pub image: CdFormat,
    /// Cd32 or Cdtv.
    pub system: AmigaModel,
    pub audio_tracks: bool,
}

/// A CD image format.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CdFormat {
    Cue,
    Iso,
    Chd,
}

/// A hard disk image.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HardFile {
    pub file: FileRef,
    /// True for a whole disk with a partition table (RDB), false for one partition.
    pub partitioned: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::sample::{cd, disk, file, floppies, hard_file, whdload};

    fn set(media: Media) -> FloppySet {
        match media {
            Media::Floppies(set) => set,
            _ => unreachable!(),
        }
    }

    #[test]
    fn format_files_and_size() {
        let mut floppy_set = set(floppies(2));
        floppy_set
            .save_disks
            .push(disk(file("Games/Black Crypt/Save.adf", 1000), 0));
        let floppies = Media::Floppies(floppy_set);
        assert_eq!(floppies.format(), Format::Floppy);
        let names: Vec<&str> = floppies
            .files()
            .iter()
            .map(|file| file.path.name())
            .collect();
        assert_eq!(
            names,
            [
                "Black Crypt (Disk 1 of 2).adf",
                "Black Crypt (Disk 2 of 2).adf",
                "Save.adf"
            ]
        );
        assert_eq!(floppies.size(), 2 * 901_120 + 1000);

        let whdload = whdload("Games/Agony.lha");
        assert_eq!(
            (whdload.format(), whdload.files().len(), whdload.size()),
            (Format::Whdload, 1, 524_288)
        );
        let cd = cd("CD32/Fire Force.cue", AmigaModel::Cd32);
        assert_eq!(
            (cd.format(), cd.files().len(), cd.size()),
            (Format::Cd, 1, 650_000_000)
        );
        let hard_file = hard_file("Apps/Workbench.hdf");
        assert_eq!(
            (
                hard_file.format(),
                hard_file.files().len(),
                hard_file.size()
            ),
            (Format::HardFile, 1, 104_857_600)
        );
    }

    #[test]
    fn default_model() {
        assert_eq!(floppies(1).default_model(), AmigaModel::A500);
        assert_eq!(
            whdload("Games/Agony.lha").default_model(),
            AmigaModel::A1200
        );
        assert_eq!(
            cd("CD32/Fire Force.cue", AmigaModel::Cd32).default_model(),
            AmigaModel::Cd32
        );
        assert_eq!(
            cd("CDTV/Xenon 2.iso", AmigaModel::Cdtv).default_model(),
            AmigaModel::Cdtv
        );
        assert_eq!(
            hard_file("Apps/Workbench.hdf").default_model(),
            AmigaModel::A1200
        );
    }

    #[test]
    fn extraction_of_floppies() {
        let inside = |container: &str, members: &[&str]| {
            let inner = members.iter().map(|member| member.to_string()).collect();
            let disks = (0..2)
                .map(|i| {
                    disk(
                        FileRef {
                            inner: Vec::clone(&inner),
                            ..file(container, 900)
                        },
                        i,
                    )
                })
                .collect();
            Media::Floppies(FloppySet {
                disks,
                save_disks: Vec::new(),
                total: None,
            })
        };
        assert!(!floppies(3).needs_extraction());
        assert!(!inside("Games/Black Crypt.zip", &["Disk1.adf"]).needs_extraction());
        assert!(!inside("Games/Black Crypt.7Z", &["Disk1.adf"]).needs_extraction());
        assert!(!inside("Games/Black Crypt.LHA", &["Disk1.adf"]).needs_extraction());
        assert!(!inside("Games/Black Crypt.lzh", &["Disk1.adf"]).needs_extraction());
        assert!(inside("Games/Black Crypt.rar", &["Disk1.adf"]).needs_extraction());
        assert!(inside("Collections/Psygnosis.iso", &["Disk1.adf"]).needs_extraction());
        assert!(
            inside("Collections/All.zip", &["Black Crypt.zip", "Disk1.adf"]).needs_extraction()
        );

        let mut save_inside = set(floppies(2));
        let save = FileRef {
            inner: vec!["Saves.zip".into(), "Save.adf".into()],
            ..file("Games/Saves.zip", 900)
        };
        save_inside.save_disks.push(disk(save, 0));
        assert!(Media::Floppies(save_inside).needs_extraction());
    }

    #[test]
    fn extraction_of_single_files() {
        let packed = |media: Media| {
            let mut media = media;
            let file = match &mut media {
                Media::Whdload(package) => &mut package.file,
                Media::Cd(cd) => &mut cd.file,
                Media::HardFile(hard_file) => &mut hard_file.file,
                Media::Floppies(_) => unreachable!(),
            };
            file.inner.push("Inner".into());
            media
        };
        let loose = [
            whdload("Games/Agony.lha"),
            cd("CD32/Fire Force.cue", AmigaModel::Cd32),
            hard_file("Apps/Workbench.hdf"),
        ];
        for media in loose {
            assert!(!media.needs_extraction(), "{media:?}");
            assert!(packed(media).needs_extraction());
        }
    }

    #[test]
    fn extraction_of_whdload_folders() {
        let folder = |path: &str, inner: &[&str]| {
            let Media::Whdload(mut package) = whdload(path) else {
                unreachable!()
            };
            package.packed = WhdloadPacking::Folder;
            package.file.inner = inner.iter().map(|member| member.to_string()).collect();
            Media::Whdload(package)
        };
        assert!(!folder("Games/Agony", &[]).needs_extraction());
        assert!(!folder("Games/Agony_v1.1", &[]).needs_extraction());
        assert!(folder("Games/WHDLoad.zip", &["Agony"]).needs_extraction());
        for root in ["Games/Agony.zip", "Games/Agony.7z", "Discs/Agony.ISO"] {
            assert!(folder(root, &[]).needs_extraction(), "{root}");
        }
    }

    #[test]
    fn complete_sets() {
        let numbered = |indexes: &[u8], total: Option<u8>| FloppySet {
            disks: indexes
                .iter()
                .map(|&i| disk(file(&format!("Games/Game-{i}.adf"), 900), i))
                .collect(),
            save_disks: Vec::new(),
            total,
        };
        assert!(numbered(&[0, 1, 2], Some(3)).is_complete());
        assert!(numbered(&[0, 1, 2], None).is_complete());
        assert!(numbered(&[0], None).is_complete());
        assert!(!numbered(&[0, 1], Some(3)).is_complete());
        assert!(!numbered(&[0, 2], Some(3)).is_complete());
        assert!(!numbered(&[0, 2], None).is_complete());
        assert!(!numbered(&[1, 2], None).is_complete());
        assert!(!numbered(&[0, 0], None).is_complete());
        assert!(!numbered(&[], None).is_complete());
    }

    #[test]
    fn disks_in_the_drives() {
        assert!(set(floppies(1)).loaded_together());
        assert!(set(floppies(4)).loaded_together());
        assert!(!set(floppies(5)).loaded_together());
    }
}
