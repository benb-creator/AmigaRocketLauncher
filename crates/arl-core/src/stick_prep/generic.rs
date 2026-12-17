//! ARL's generic slave on the THEA1200 (`thea1200-frontend.md` 3.2, way 2; `amiga/slave/README`):
//! a floppy game without a WHDLoad install filled with its disks (R08) starts in ARL's front end
//! from the slave in `ARL/`, which reads the THEA1200 Carousel's own `.adf` or `.m3u` of the game
//! where it is (launch method 3), so the disks are on the stick once.

use std::fs;
use std::path::{Path, PathBuf};

use arl_formats::{Adf, Slave};
use arl_model::{Chipset, DiskImage, FloppySet, KickstartVersion};

use super::arl_target::{Install, StartObstacle};
use super::{Candidate, Content};
use crate::whdload_kit::WhdloadKit;

/// Which floppy games ARL's front end starts with its generic slave, until a check on the PC
/// tells which start and come back (`decisions.md`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PrepFloppies {
    /// Games whose first disk holds an AmigaDOS file system: in the research they came back with
    /// the quit key more often than disks with a loader of their own, which none did.
    #[default]
    DosDisks,
    /// Every game on plain disk images: more start, but more keep the keyboard to themselves.
    All,
}

/// ARL's generic slave for Kickstart 1.3 and for 3.1 as the front end's files bring it, and the
/// floppy games it takes.
pub(super) struct GenericSlave {
    a500: Option<(String, Slave)>,
    a1200: Option<(String, Slave)>,
    floppies: PrepFloppies,
}

impl GenericSlave {
    /// Below the stick root: where R09's first version put archives of the slave with a game's
    /// disks, a second copy of them.
    const OLD_ARCHIVES: &'static str = "ARL/floppies";

    /// The slaves among the front end's files (`ArlPart::front_end`), by name and header.
    pub(super) fn new(front_end: &[(String, PathBuf)], floppies: PrepFloppies) -> GenericSlave {
        let variant = |name: &str| {
            let (_, path) = front_end.iter().find(|(file, _)| file == name)?;
            Some((name.to_string(), Slave::parse(&fs::read(path).ok()?)?))
        };
        GenericSlave {
            a500: variant("ARLDisk13.slave"),
            a1200: variant("ARLDisk31.slave"),
            floppies,
        }
    }

    /// How the game disks of `candidate` start under the slave, or why they cannot: the 3.1
    /// variant for a machine with Kickstart 2 or later, AGA, or a first disk that Kickstart 1.3
    /// can't boot (FFS and later).
    pub(super) fn install(
        &self,
        candidate: &Candidate,
        set: &FloppySet,
        kit: &WhdloadKit,
    ) -> Result<Install, StartObstacle> {
        // The emulation's trackdisk.device reads double-density images: 11 sectors on 2 sides.
        const CYLINDER: u64 = 11 * 2 * 512;
        use StartObstacle::*;
        let images = (set.disks.iter())
            .all(|disk| matches!(disk.image, DiskImage::Adf | DiskImage::Dms | DiskImage::Adz));
        if set.disks.is_empty() || !images {
            return Err(FloppiesWithoutInstall);
        }
        let disks = (set.disks.iter())
            .map(|disk| candidate.disk(disk))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| Unreadable)?;
        let sizes = (disks.iter())
            .all(|(_, size)| size % CYLINDER == 0 && (80..=84).contains(&(size / CYLINDER)));
        if !sizes {
            return Err(FloppiesWithoutInstall);
        }
        let first = match &disks[0].0 {
            Content::Copy(origin) => {
                (origin.open().ok()).and_then(|mut file| Adf::read(&mut file).ok())
            }
            Content::Adf(origin, image) => origin.adf(*image).ok().map(|bytes| Adf::parse(&bytes)),
            _ => None,
        }
        .ok_or(Unreadable)?;
        if self.floppies == PrepFloppies::DosDisks && !(first.bootable && first.volume.is_some()) {
            return Err(FloppiesWithoutInstall);
        }
        let machine = &candidate.machine;
        let a1200 = machine.kickstart >= KickstartVersion::V2_04
            || machine.chipset == Chipset::Aga
            || first.dos_type.is_some_and(|flags| flags > 0);
        let (name, header) = (if a1200 { &self.a1200 } else { &self.a500 })
            .as_ref()
            .ok_or(FloppiesWithoutInstall)?;
        let count = disks.len().min(usize::from(u8::MAX)) as u8;
        Install::generic(name.clone(), count).with_slave(header, kit)
    }

    /// Removes the archives of the slave with a game's disks that R09's first version wrote below
    /// `ARL/floppies/`, and the folders they leave empty; other files there stay.
    pub(super) fn remove_old_archives(root: &Path) {
        fn clean(folder: &Path) {
            for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
                let path = entry.path();
                match entry.file_type() {
                    Ok(kind) if kind.is_dir() => clean(&path),
                    Ok(_) if path.extension().is_some_and(|found| found == "lha") => {
                        if let Err(error) = fs::remove_file(&path) {
                            log::warn!("{} cannot be removed: {error}", path.display());
                        }
                    }
                    _ => {}
                }
            }
            // Only an empty folder goes.
            let _ = fs::remove_dir(folder);
        }
        clean(&root.join(Self::OLD_ARCHIVES));
    }
}
