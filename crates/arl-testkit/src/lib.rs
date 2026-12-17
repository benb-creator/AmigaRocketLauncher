//! Generated fixtures for tests (task T03). Only synthetic content; never real games or ROMs.

pub mod adf;
pub mod dms;
pub mod hard_disk;
pub mod iso;
pub mod lha;
pub mod rom;
pub mod seven_zip;
pub mod slave;
pub mod stick;
pub mod zip_archive;

#[cfg(test)]
mod check;
mod util;

pub use adf::AdfBuilder;
pub use dms::DmsBuilder;
pub use hard_disk::{HardDiskBuilder, RdbPart};
pub use iso::IsoBuilder;
pub use lha::{Lh5Sample, LhaBuilder};
pub use rom::{RomBuilder, RomKey};
pub use seven_zip::SevenZipBuilder;
pub use slave::SlaveBuilder;
pub use stick::StickTree;
pub use zip_archive::ZipBuilder;
