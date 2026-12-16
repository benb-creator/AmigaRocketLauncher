//! `ZipContainer`.

use std::io::Read;

use zip::result::ZipError;
use zip::{CompressionMethod, System, ZipArchive};

use super::{
    Container, ContainerEntry, ContainerError, Limits, Members, decode_name, timestamp, unpack,
};
use crate::ByteSource;
use crate::bytes::RangeSource;

/// A ZIP archive (also an RP9 package). Stored members are read in place, deflated ones are
/// inflated into memory.
pub struct ZipContainer {
    zip: ZipArchive<RangeSource>,
    source: RangeSource,
    /// Index of each member in the archive.
    members: Members<usize>,
}

impl ZipContainer {
    pub fn new(
        source: Box<dyn ByteSource>,
        limits: &Limits,
    ) -> Result<ZipContainer, ContainerError> {
        let source = RangeSource::new(source);
        let zip = ZipArchive::new(source.clone())?;
        if zip.len() > limits.entries {
            return Err(ContainerError::TooMany);
        }
        let mut members = Members::new(limits);
        let listing = zip.metadata();
        for index in 0..listing.len() {
            let file = listing.entry(index)?;
            let raw = file.name_raw();
            // Names without the UTF-8 flag are in the code page of the system that wrote them:
            // CP437 on DOS and Windows, ISO-8859-1 on the Amiga and Unix. Bytes 0x80-0x9F are
            // letters in CP437 but control characters in ISO-8859-1.
            let cp437 = matches!(
                file.system(),
                System::Dos | System::Os2 | System::WindowsNTFS | System::VFAT
            ) || raw.iter().any(|b| (0x80..0xA0).contains(b));
            let name = match cp437 {
                true => file.name()?.into_owned(),
                false => decode_name(raw),
            };
            let mtime = file.last_modified().and_then(|t| {
                timestamp(
                    t.year().into(),
                    t.month().into(),
                    t.day().into(),
                    t.hour().into(),
                    t.minute().into(),
                    t.second().into(),
                )
            });
            let entry = ContainerEntry {
                name,
                size: file.size(),
                is_folder: file.is_dir(),
                crc32: (!file.is_dir()).then(|| file.crc32()),
                mtime,
            };
            members.add(entry, index)?;
        }
        Ok(ZipContainer {
            zip,
            source,
            members,
        })
    }
}

impl Container for ZipContainer {
    fn entries(&mut self) -> Result<Vec<ContainerEntry>, ContainerError> {
        Ok(self.members.entries.clone())
    }

    fn open(&mut self, entry: &ContainerEntry) -> Result<Box<dyn ByteSource>, ContainerError> {
        let (size, index) = self.members.find(entry)?;
        let file = self.zip.by_index_raw(index)?;
        if file.encrypted() {
            return Err(ContainerError::NotSupported);
        }
        if file.compression() == CompressionMethod::Stored && file.compressed_size() == size {
            let start = file.data_start().ok_or(ContainerError::NotSupported)?;
            return Ok(Box::new(self.source.range(start, size)));
        }
        drop(file);
        unpack(self.zip.by_index(index)?, size, &self.members.limits)
    }

    fn read(&mut self, entry: &ContainerEntry, limit: usize) -> Result<Vec<u8>, ContainerError> {
        let (_, index) = self.members.find(entry)?;
        let mut data = Vec::new();
        self.zip
            .by_index(index)?
            .take(limit as u64)
            .read_to_end(&mut data)?;
        Ok(data)
    }

    fn limits(&self) -> &Limits {
        &self.members.limits
    }
}

impl From<ZipError> for ContainerError {
    fn from(error: ZipError) -> ContainerError {
        match error {
            ZipError::Io(error) => ContainerError::Io(error),
            ZipError::UnsupportedArchive(_)
            | ZipError::CompressionMethodNotSupported(_)
            | ZipError::InvalidPassword => ContainerError::NotSupported,
            error => ContainerError::Damaged(error.to_string()),
        }
    }
}
