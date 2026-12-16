//! `SevenZipContainer`.

use std::io::Read;

use arl_model::Timestamp;
use sevenz_rust2::{Archive, BlockDecoder, Error, Password};

use super::{Container, ContainerEntry, ContainerError, Limits, Members, unpack};
use crate::ByteSource;

/// A 7z archive. A member is decoded from the start of its block, in a solid archive together
/// with the members before it.
pub struct SevenZipContainer {
    source: Box<dyn ByteSource>,
    archive: Archive,
    /// Index of each member in the archive's file list.
    members: Members<usize>,
}

impl SevenZipContainer {
    pub fn new(
        mut source: Box<dyn ByteSource>,
        limits: &Limits,
    ) -> Result<SevenZipContainer, ContainerError> {
        // Seconds from 1601, where the 100 ns steps of 7z times start, to 1970.
        const UNIX_EPOCH: i64 = 11_644_473_600;
        // For the header and for each decoder's dictionary, which the archive chooses.
        const MEMORY_KB: usize = 1 << 20;
        let archive = Archive::read_with_memory_limit(&mut source, &Password::empty(), MEMORY_KB)?;
        if archive.files.len() > limits.entries {
            return Err(ContainerError::TooMany);
        }
        let mut members = Members::new(limits);
        for (index, file) in archive.files.iter().enumerate() {
            if file.is_anti_item {
                continue;
            }
            let mtime = file
                .has_last_modified_date
                .then(|| u64::from(file.last_modified_date) / 10_000_000)
                .and_then(|seconds| i64::try_from(seconds).ok())
                .map(|seconds| Timestamp(seconds - UNIX_EPOCH));
            let entry = ContainerEntry {
                name: file.name.clone(),
                size: file.size,
                is_folder: file.is_directory,
                crc32: file.has_crc.then_some(file.crc as u32),
                mtime,
            };
            members.add(entry, index)?;
        }
        Ok(SevenZipContainer {
            source,
            archive,
            members,
        })
    }

    /// What `consume` makes of the reader of member `index`, after decoding the members before
    /// it in its block.
    fn decode<T>(
        &mut self,
        index: usize,
        consume: impl FnOnce(&mut dyn Read) -> Result<T, ContainerError>,
    ) -> Result<T, ContainerError> {
        let target = &self.archive.files[index];
        let Some(block) = self.archive.stream_map.file_block_index[index] else {
            return consume(&mut [0u8; 0].as_slice());
        };
        let password = Password::empty();
        let mut consume = Some(consume);
        let mut result = None;
        BlockDecoder::new(1, block, &self.archive, &password, &mut self.source).for_each_entries(
            &mut |file, reader| {
                if !std::ptr::eq(file, target) {
                    return Ok(true);
                }
                let consume = consume.take().expect("a member is decoded once");
                result = Some(consume(reader));
                Ok(false)
            },
        )?;
        result.unwrap_or_else(|| Err(ContainerError::Damaged("member not in its block".into())))
    }
}

impl Container for SevenZipContainer {
    fn entries(&mut self) -> Result<Vec<ContainerEntry>, ContainerError> {
        Ok(self.members.entries.clone())
    }

    fn open(&mut self, entry: &ContainerEntry) -> Result<Box<dyn ByteSource>, ContainerError> {
        let (size, index) = self.members.find(entry)?;
        let limits = self.members.limits;
        self.decode(index, |reader| unpack(reader, size, &limits))
    }

    fn read(&mut self, entry: &ContainerEntry, limit: usize) -> Result<Vec<u8>, ContainerError> {
        let (_, index) = self.members.find(entry)?;
        self.decode(index, |reader| {
            let mut data = Vec::new();
            reader.take(limit as u64).read_to_end(&mut data)?;
            Ok(data)
        })
    }

    fn limits(&self) -> &Limits {
        &self.members.limits
    }
}

impl From<Error> for ContainerError {
    fn from(error: Error) -> ContainerError {
        match error {
            Error::Io(error, _) => ContainerError::Io(error),
            Error::PasswordRequired
            | Error::MaybeBadPassword(_)
            | Error::Unsupported(_)
            | Error::UnsupportedCompressionMethod(_)
            | Error::UnsupportedVersion { .. }
            | Error::ExternalUnsupported => ContainerError::NotSupported,
            Error::MaxMemLimited { .. } => ContainerError::TooLarge,
            error => ContainerError::Damaged(error.to_string()),
        }
    }
}
