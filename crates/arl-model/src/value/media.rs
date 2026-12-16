// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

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
        todo!()
    }

    pub fn files(&self) -> Vec<&FileRef> {
        todo!()
    }

    /// Total size of the files in bytes.
    pub fn size(&self) -> u64 {
        todo!()
    }

    pub fn default_model(&self) -> AmigaModel {
        todo!()
    }

    /// True if Amiberry cannot open the files where they are.
    pub fn needs_extraction(&self) -> bool {
        todo!()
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
    pub fn is_complete(&self) -> bool {
        todo!()
    }

    /// True if all disks fit into the drives at once.
    pub fn loaded_together(&self) -> bool {
        todo!()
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
