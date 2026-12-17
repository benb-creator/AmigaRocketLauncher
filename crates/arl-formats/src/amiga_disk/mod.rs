//! Amiga hard disks: the VHD container, the Rigid Disk Block and the Fast File System, read and
//! changed in place. The THEA1200 keeps its Workbench System disk as `thea1200_system.vhd`: a
//! dynamic VHD with an RDB and one FFS partition.

mod ffs;
mod rdb;
mod vhd;

use std::io;

pub use ffs::{Check, Entry, EntryKind, Volume};
pub use rdb::{Partition, Rdb};
pub use vhd::Vhd;

/// The size of a sector, and of every block these readers handle.
pub const SECTOR: usize = 512;

/// A disk of 512-byte sectors.
pub trait Sectors {
    fn sectors(&self) -> u64;
    fn read(&mut self, sector: u64, data: &mut [u8; SECTOR]) -> Result<(), DiskError>;
    fn write(&mut self, sector: u64, data: &[u8; SECTOR]) -> Result<(), DiskError>;
}

/// A disk image held in memory, such as an ADF.
impl Sectors for Vec<u8> {
    fn sectors(&self) -> u64 {
        (self.len() / SECTOR) as u64
    }

    fn read(&mut self, sector: u64, data: &mut [u8; SECTOR]) -> Result<(), DiskError> {
        let at = usize::try_from(sector)
            .unwrap_or(usize::MAX)
            .saturating_mul(SECTOR);
        let found = self
            .get(at..at.saturating_add(SECTOR))
            .ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, "a sector past the end"))?;
        data.copy_from_slice(found);
        Ok(())
    }

    fn write(&mut self, sector: u64, data: &[u8; SECTOR]) -> Result<(), DiskError> {
        let at = usize::try_from(sector)
            .unwrap_or(usize::MAX)
            .saturating_mul(SECTOR);
        let found = self
            .get_mut(at..at.saturating_add(SECTOR))
            .ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, "a sector past the end"))?;
        found.copy_from_slice(data);
        Ok(())
    }
}

/// Why a disk cannot be read or changed. A change that fails may leave the disk half written, so
/// callers change a copy and keep it only on success.
#[derive(Debug, thiserror::Error)]
pub enum DiskError {
    #[error("{0}")]
    Io(#[from] io::Error),
    #[error("not a VHD")]
    NotVhd,
    #[error("no Rigid Disk Block")]
    NoRdb,
    #[error("no bootable partition")]
    NoBootPartition,
    /// A file system other than FFS without directory cache (`DOS\1`, `DOS\3`).
    #[error("file system {0:#010x} is not supported")]
    DosType(u32),
    /// Something these readers do not handle, such as a differencing VHD or 1 KB blocks.
    #[error("{0} is not supported")]
    Unsupported(String),
    /// A checksum, type or pointer that is wrong.
    #[error("damaged: {0}")]
    Damaged(String),
    /// The volume was not validated after its last write; its bitmap may be wrong.
    #[error("the volume's bitmap is not valid")]
    Unvalidated,
    #[error("the volume is full")]
    Full,
    #[error("{0} is not a file")]
    NotAFile(String),
}

/// A big-endian longword of a block.
fn long(block: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([block[at], block[at + 1], block[at + 2], block[at + 3]])
}

fn set_long(block: &mut [u8], at: usize, value: u32) {
    block[at..at + 4].copy_from_slice(&value.to_be_bytes());
}
