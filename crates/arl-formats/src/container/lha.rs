//! `LhaContainer`.

use std::io::{self, Read, Seek, SeekFrom};

use arl_model::Timestamp;
use delharc::{LhaDecodeReader, LhaError, LhaHeader};

use super::{
    Container, ContainerEntry, ContainerError, Limits, Members, decode_name, timestamp, unpack,
};
use crate::ByteSource;

/// A decoder of one member, on the archive's source.
type Decoder<'a> = LhaDecodeReader<&'a mut Box<dyn ByteSource>>;

/// An LHA archive (`.lha`, `.lzh`), as WHDLoad packages come. The listing walks from header to
/// header without decoding; a member is decoded from its header on.
pub struct LhaContainer {
    source: Box<dyn ByteSource>,
    /// Offset of each member's header.
    members: Members<u64>,
}

impl LhaContainer {
    pub fn new(
        mut source: Box<dyn ByteSource>,
        limits: &Limits,
    ) -> Result<LhaContainer, ContainerError> {
        let mut members = Members::new(limits);
        let mut at = 0;
        loop {
            source.seek(SeekFrom::Start(at))?;
            let Some(header) = LhaHeader::read(&mut source)? else {
                break;
            };
            // Levels 1 and 2 keep the name and the folders in extended headers: a name (1), and
            // folders separated by 0xFF (2). An Amiga name may end in a 0 byte and the comment.
            let mut name: &[u8] = &header.filename;
            let mut folders: &[u8] = &[];
            for extra in header.iter_extra() {
                match extra {
                    [0x01, data @ ..] => name = data,
                    [0x02, data @ ..] => folders = data,
                    _ => {}
                }
            }
            let name = name.split(|&b| b == 0).next().unwrap_or_default();
            let mut path: Vec<u8> = folders
                .iter()
                .map(|&b| if b == 0xFF { b'/' } else { b })
                .collect();
            if !path.is_empty() {
                path.push(b'/');
            }
            path.extend_from_slice(name);
            let mtime = match header.level {
                0 | 1 => {
                    let (date, time) = (header.last_modified >> 16, header.last_modified & 0xFFFF);
                    let year = 1980 + i64::from(date >> 9);
                    let (hour, minute, second) = (time >> 11, (time >> 5) & 63, (time & 31) * 2);
                    timestamp(year, (date >> 5) & 15, date & 31, hour, minute, second)
                }
                _ => Some(Timestamp(header.last_modified.into())),
            };
            let is_folder = header.is_directory();
            let entry = ContainerEntry {
                name: decode_name(&path),
                size: if is_folder { 0 } else { header.original_size },
                is_folder,
                crc32: None,
                mtime,
            };
            members.add(entry, at)?;
            let data_at = source.stream_position()?;
            at = data_at
                .checked_add(header.compressed_size)
                .ok_or_else(|| ContainerError::Damaged("member beyond the end".into()))?;
        }
        Ok(LhaContainer { source, members })
    }

    /// The size of a member and its decoder, which starts at its header.
    fn decoder(&mut self, entry: &ContainerEntry) -> Result<(u64, Decoder<'_>), ContainerError> {
        let (size, at) = self.members.find(entry)?;
        self.source.seek(SeekFrom::Start(at))?;
        let decoder = LhaDecodeReader::new(&mut self.source).map_err(LhaError::from)?;
        if !decoder.is_decoder_supported() {
            return Err(ContainerError::NotSupported);
        }
        Ok((size, decoder))
    }
}

impl Container for LhaContainer {
    fn entries(&mut self) -> Result<Vec<ContainerEntry>, ContainerError> {
        Ok(self.members.entries.clone())
    }

    fn open(&mut self, entry: &ContainerEntry) -> Result<Box<dyn ByteSource>, ContainerError> {
        let limits = self.members.limits;
        let (size, mut decoder) = self.decoder(entry)?;
        let data = unpack(&mut decoder, size, &limits)?;
        decoder.crc_check()?;
        Ok(data)
    }

    fn read(&mut self, entry: &ContainerEntry, limit: usize) -> Result<Vec<u8>, ContainerError> {
        let (_, decoder) = self.decoder(entry)?;
        let mut data = Vec::new();
        decoder.take(limit as u64).read_to_end(&mut data)?;
        Ok(data)
    }

    fn limits(&self) -> &Limits {
        &self.members.limits
    }
}

impl From<LhaError<io::Error>> for ContainerError {
    fn from(error: LhaError<io::Error>) -> ContainerError {
        match error {
            LhaError::Io(error) => ContainerError::Io(error),
            error => ContainerError::Damaged(error.to_string()),
        }
    }
}
