//! ARL's generic slave on the THEA1200 (`thea1200-frontend.md` 3.2, way 2; `amiga/slave/README`):
//! a floppy game starts in ARL's front end from an `.lha` below `ARL/floppies/`, a drawer with the
//! slave and the game's disk images as `Disk.1`, `Disk.2`, …, unpacked to `RAM:` at Play like a
//! WHDLoad install (method 2). It comes after a WHDLoad install filled with the disks (R08); the
//! Carousel keeps the game's own files.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use arl_formats::{Adf, LhaAttributes, LhaWriter, Slave};
use arl_model::{Chipset, DiskImage, FloppySet, KickstartVersion, Timestamp};
use arl_store::StoreError;
use arl_store::catalog::CatalogLaunch;
use arl_store::safe_file::SafeFile;

use super::arl_target::{Install, StartObstacle};
use super::{Candidate, Content, Piece, PrepObstacle, Stop, Written};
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
    a500: Option<Variant>,
    a1200: Option<Variant>,
    floppies: PrepFloppies,
}

/// One build of the slave.
#[derive(Clone, Debug)]
struct Variant {
    name: String,
    bytes: Arc<[u8]>,
    header: Slave,
}

/// A floppy game's drawer for the generic slave: the slave and the game disks.
#[derive(Clone, Debug)]
pub(super) struct GenericDrawer {
    slave: Variant,
    disks: Vec<(Content, u64)>,
}

impl GenericSlave {
    /// The slaves among the front end's files (`ArlPart::front_end`).
    pub(super) fn new(front_end: &[(String, PathBuf)], floppies: PrepFloppies) -> GenericSlave {
        let variant = |name: &str| {
            let (_, path) = front_end.iter().find(|(file, _)| file == name)?;
            let bytes = fs::read(path).ok()?;
            Some(Variant {
                header: Slave::parse(&bytes)?,
                name: name.to_string(),
                bytes: bytes.into(),
            })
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
        let variant = (if a1200 { &self.a1200 } else { &self.a500 })
            .as_ref()
            .ok_or(FloppiesWithoutInstall)?;
        let unpacked = variant.bytes.len() as u64 + disks.iter().map(|(_, size)| size).sum::<u64>();
        let count = disks.len().min(usize::from(u8::MAX)) as u8;
        let drawer = GenericDrawer {
            slave: variant.clone(),
            disks,
        };
        Install::generic(drawer, variant.name.clone(), unpacked, count)
            .with_slave(&variant.header, kit)
    }
}

impl GenericDrawer {
    /// Below the stick root: the archives for the generic slave, in the folders of the games.
    const FOLDER: &'static str = "ARL/floppies";

    /// `launch` with the slave's disk key and the number of disks as `Custom1`, which the key
    /// needs (`amiga/slave/ARLDisk.asm`); a single disk has neither.
    pub(super) fn launch(&self, launch: CatalogLaunch) -> CatalogLaunch {
        match launch.disks {
            0 | 1 => launch,
            disks => CatalogLaunch {
                options: format!("{} Custom1={disks}", launch.options),
                disk_key: "F9".to_string(),
                ..launch
            },
        }
    }

    /// Its archive in the game's `folder` on the stick, with the drawer `name`.
    pub(super) fn piece(&self, folder: &str, name: &str) -> Piece {
        let members = self.members(name);
        Piece {
            target: format!("{}/{folder}/{name}.lha", GenericDrawer::FOLDER),
            size: LhaWriter::size(members.iter().map(|(path, size)| (path.as_str(), *size))),
            content: Content::Floppies(name.to_string(), self.clone()),
        }
    }

    /// The members of its archive with `folder` as the drawer: the drawer, the slave, the disks.
    fn members(&self, folder: &str) -> Vec<(String, Option<u64>)> {
        let disks = (self.disks.iter().enumerate())
            .map(|(index, (_, size))| (format!("{folder}/Disk.{}", index + 1), Some(*size)));
        [
            (folder.to_string(), None),
            (
                format!("{folder}/{}", self.slave.name),
                Some(self.slave.bytes.len() as u64),
            ),
        ]
        .into_iter()
        .chain(disks)
        .collect()
    }

    /// Writes its archive with `folder` as the drawer into `file`; gives the bytes of its disks,
    /// which `written` counted.
    pub(super) fn write(
        &self,
        folder: &str,
        file: &mut SafeFile,
        written: &mut Written,
    ) -> Result<u64, Stop> {
        let unreadable = |_| Stop::Game(PrepObstacle::Unreadable);
        let attributes = LhaAttributes {
            protect: 0,
            mtime: Timestamp(0),
        };
        let mut writer = LhaWriter::new(file);
        writer
            .add_folder(folder, attributes)
            .map_err(StoreError::from)?;
        let slave = format!("{folder}/{}", self.slave.name);
        (writer.add_file(&slave, &self.slave.bytes, attributes)).map_err(StoreError::from)?;
        let mut data = 0;
        for (index, (content, size)) in self.disks.iter().enumerate() {
            written.check()?;
            let bytes = match content {
                Content::Copy(origin) => origin.read(*size).map_err(unreadable)?,
                Content::Adf(origin, image) => origin.adf(*image).map_err(Stop::Game)?,
                _ => return Err(Stop::Game(PrepObstacle::Unreadable)),
            };
            let disk = format!("{folder}/Disk.{}", index + 1);
            writer
                .add_file(&disk, &bytes, attributes)
                .map_err(StoreError::from)?;
            written.add(*size);
            data += size;
        }
        writer.finish().map_err(StoreError::from)?;
        Ok(data)
    }
}
