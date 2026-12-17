//! `LhaWriter`: LHA archives as the THEA1200 Carousel and ARL's front end unpack them.

use std::io::{self, Write};

use arl_model::Timestamp;
use delharc::crc::Crc16;

/// Writes an LHA archive of stored members (`-lh0-`, no compression) with level 2 headers, as
/// Amiga LhA writes them: OS id `A`, names in ISO-8859-1, the AmigaDOS protection bits in the
/// attribute byte and the time of change as Unix time. Members keep the order they are added in;
/// a folder's entry should come before its members.
///
/// Header layout (lha for Unix, `header.c`; libarchive's `archive_read_support_format_lha.c`):
/// a 26-byte base header, then extended headers of type, data and the size of the next one (0
/// ends the list): 0x00 the CRC-16 of the whole header, 0x01 the name, 0x02 the folders with
/// 0xFF between them.
pub struct LhaWriter<'a> {
    out: &'a mut dyn Write,
}

/// What a member keeps besides its name and data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LhaAttributes {
    /// The AmigaDOS protection bits `HSPARWED` as `fib_Protection` holds them: a set `RWED` bit
    /// forbids, so 0 is a plain file that may be read, written, run and deleted.
    pub protect: u8,
    pub mtime: Timestamp,
}

impl<'a> LhaWriter<'a> {
    pub fn new(out: &'a mut dyn Write) -> LhaWriter<'a> {
        LhaWriter { out }
    }

    /// The bytes of an archive of these members: a file with its size, a folder with none.
    pub fn size<'p>(members: impl IntoIterator<Item = (&'p str, Option<u64>)>) -> u64 {
        let attributes = LhaAttributes {
            protect: 0,
            mtime: Timestamp(0),
        };
        let headers: u64 = (members.into_iter())
            .map(|(path, size)| {
                let header = match size {
                    Some(size) => LhaWriter::header(b"-lh0-", path, size as u32, 0, attributes),
                    None => LhaWriter::header(b"-lhd-", &format!("{path}/"), 0, 0, attributes),
                };
                header.map_or(0, |header| header.len() as u64) + size.unwrap_or(0)
            })
            .sum();
        headers + 1
    }

    /// Adds a file at `path` ('/' between folders).
    pub fn add_file(
        &mut self,
        path: &str,
        data: &[u8],
        attributes: LhaAttributes,
    ) -> io::Result<()> {
        let size = u32::try_from(data.len())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "a member of 4 GiB"))?;
        let mut crc = Crc16::default();
        crc.digest(data);
        let header = LhaWriter::header(b"-lh0-", path, size, crc.sum16(), attributes)?;
        self.out.write_all(&header)?;
        self.out.write_all(data)
    }

    /// Adds a folder at `path`.
    pub fn add_folder(&mut self, path: &str, attributes: LhaAttributes) -> io::Result<()> {
        let header = LhaWriter::header(b"-lhd-", &format!("{path}/"), 0, 0, attributes)?;
        self.out.write_all(&header)
    }

    /// Writes the end mark.
    pub fn finish(self) -> io::Result<()> {
        self.out.write_all(&[0])
    }

    /// The header of a member.
    fn header(
        method: &[u8; 5],
        path: &str,
        size: u32,
        crc: u16,
        attributes: LhaAttributes,
    ) -> io::Result<Vec<u8>> {
        let latin1 = |text: &str| -> Vec<u8> {
            text.chars()
                .map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?'))
                .collect()
        };
        let path = path.trim_start_matches('/');
        let (folders, name) = path.rsplit_once('/').unwrap_or(("", path));
        let mut extended: Vec<(u8, Vec<u8>)> = vec![(0x00, vec![0, 0])];
        if !name.is_empty() {
            extended.push((0x01, latin1(name)));
        }
        if !folders.is_empty() {
            let mut field: Vec<u8> = (latin1(folders).into_iter())
                .map(|byte| if byte == b'/' { 0xFF } else { byte })
                .collect();
            field.push(0xFF);
            extended.push((0x02, field));
        }
        let size_of = |data: &Vec<u8>| data.len() + 3;
        let mtime = attributes.mtime.0.clamp(0, u32::MAX.into()) as u32;
        let mut header = Vec::with_capacity(64);
        header.extend_from_slice(&[0, 0]);
        header.extend_from_slice(method);
        header.extend_from_slice(&size.to_le_bytes());
        header.extend_from_slice(&size.to_le_bytes());
        header.extend_from_slice(&mtime.to_le_bytes());
        header.push(attributes.protect);
        header.push(2);
        header.extend_from_slice(&crc.to_le_bytes());
        header.push(b'A');
        header.extend_from_slice(&(size_of(&extended[0].1) as u16).to_le_bytes());
        for (index, (kind, data)) in extended.iter().enumerate() {
            header.push(*kind);
            header.extend_from_slice(data);
            let next = extended.get(index + 1).map_or(0, |(_, data)| size_of(data));
            header.extend_from_slice(&(next as u16).to_le_bytes());
        }
        // A size whose low byte is 0 would read as the end mark: one byte of padding then.
        if header.len() & 0xFF == 0 {
            header.push(0);
        }
        let length = u16::try_from(header.len())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "a name too long"))?;
        header[..2].copy_from_slice(&length.to_le_bytes());
        // The CRC's extended header comes first; its data at 27.
        let mut sum = Crc16::default();
        sum.digest(&header);
        header[27..29].copy_from_slice(&sum.sum16().to_le_bytes());
        Ok(header)
    }
}
