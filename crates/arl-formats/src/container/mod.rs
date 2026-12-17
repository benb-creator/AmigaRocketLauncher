//! Containers: a folder, an archive and an ISO look the same to the scanner.

mod folder;
mod iso;
mod lha;
mod lha_writer;
mod seven_zip;
mod zip_archive;

use std::collections::HashMap;
use std::io::{self, Cursor, Read, Seek, SeekFrom};
use std::path::Path;

use arl_model::Timestamp;

use crate::{ByteSource, FileSource, FileType};

pub use folder::FolderContainer;
use iso::IsoContainer;
use lha::LhaContainer;
pub use lha_writer::{LhaAttributes, LhaWriter};
use seven_zip::SevenZipContainer;
use zip_archive::ZipContainer;

/// One member of a container.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContainerEntry {
    /// The path inside the container, '/'-separated.
    pub name: String,
    pub size: u64,
    pub is_folder: bool,
    pub crc32: Option<u32>,
    pub mtime: Option<Timestamp>,
}

/// A folder, archive or disc image whose members can be listed and read.
pub trait Container: Send {
    fn entries(&mut self) -> Result<Vec<ContainerEntry>, ContainerError>;
    /// A reader for one member; random access where the format allows it.
    fn open(&mut self, entry: &ContainerEntry) -> Result<Box<dyn ByteSource>, ContainerError>;
    /// The first `limit` bytes of a member.
    fn read(&mut self, entry: &ContainerEntry, limit: usize) -> Result<Vec<u8>, ContainerError>;
    /// The limits this container was opened with.
    fn limits(&self) -> &Limits;

    /// The member of that name, else one whose name differs only in case (a cue sheet may name
    /// its tracks so).
    fn entry(&mut self, name: &str) -> Result<ContainerEntry, ContainerError> {
        let entries = self.entries()?;
        entries
            .iter()
            .find(|entry| entry.name == name)
            .or_else(|| {
                entries
                    .iter()
                    .find(|entry| entry.name.eq_ignore_ascii_case(name))
            })
            .cloned()
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::NotFound, format!("no member {name}")).into()
            })
    }

    /// Opens a member that is itself a container, one level deeper, on a reader of this one.
    fn open_container(
        &mut self,
        entry: &ContainerEntry,
        file_type: FileType,
    ) -> Result<Box<dyn Container>, ContainerError> {
        let limits = self.limits().inner();
        if limits.depth == 0 {
            return Err(ContainerError::TooDeep);
        }
        Containers::open(file_type, self.open(entry)?, &limits)
    }
}

/// The factory of containers.
pub struct Containers;

impl Containers {
    /// Opens an archive or ISO and reads its listing. A folder is a `FolderContainer`.
    pub fn open(
        file_type: FileType,
        source: Box<dyn ByteSource>,
        limits: &Limits,
    ) -> Result<Box<dyn Container>, ContainerError> {
        if limits.depth == 0 {
            return Err(ContainerError::TooDeep);
        }
        Ok(match file_type {
            FileType::Zip | FileType::Rp9 => Box::new(ZipContainer::new(source, limits)?),
            FileType::SevenZip => Box::new(SevenZipContainer::new(source, limits)?),
            FileType::Lha => Box::new(LhaContainer::new(source, limits)?),
            FileType::Iso => Box::new(IsoContainer::new(source, limits)?),
            _ => return Err(ContainerError::NotSupported),
        })
    }

    /// Opens a file on disk as the container its head and name make it, then the containers inside
    /// it named by `inner`, outermost first; gives the innermost. A file's members are found so:
    /// `open_path(file, outer)` and `entry(last)` of a `FileRef`'s `inner`.
    pub fn open_path(
        file: &Path,
        inner: &[String],
        limits: &Limits,
    ) -> Result<Box<dyn Container>, ContainerError> {
        let mut source = FileSource::open(file)?;
        let mut head = Vec::with_capacity(FileType::CD_HEAD);
        (&mut source)
            .take(FileType::CD_HEAD as u64)
            .read_to_end(&mut head)?;
        source.seek(SeekFrom::Start(0))?;
        let file_type = FileType::detect(&head, &file.to_string_lossy(), source.len());
        let mut container = Containers::open(file_type, Box::new(source), limits)?;
        for member in inner {
            let entry = container.entry(member)?;
            let head = container.read(&entry, FileType::CD_HEAD)?;
            container =
                container.open_container(&entry, FileType::detect(&head, member, entry.size))?;
        }
        Ok(container)
    }
}

/// Limits against hostile or broken containers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Containers inside containers, counting the outermost; a folder does not count.
    pub depth: u8,
    pub entries: usize,
    /// The largest member that is unpacked into memory to be opened.
    pub entry_size: u64,
}

impl Limits {
    /// The limits for a container inside one opened with these.
    pub fn inner(&self) -> Limits {
        Limits {
            depth: self.depth.saturating_sub(1),
            ..*self
        }
    }
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            depth: 3,
            entries: 100_000,
            entry_size: 4 << 30,
        }
    }
}

/// Why a container could not be read.
#[derive(Debug, thiserror::Error)]
pub enum ContainerError {
    #[error("format not supported")]
    NotSupported,
    #[error("damaged: {0}")]
    Damaged(String),
    #[error("member too large")]
    TooLarge,
    #[error("too many members")]
    TooMany,
    #[error("nested too deep")]
    TooDeep,
    #[error("unsafe member name: {0}")]
    UnsafeName(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

/// The listing of an archive with the place of each member in it, checked against the limits.
struct Members<P> {
    limits: Limits,
    entries: Vec<ContainerEntry>,
    places: Vec<P>,
    index: HashMap<String, usize>,
}

impl<P: Copy> Members<P> {
    fn new(limits: &Limits) -> Members<P> {
        Members {
            limits: *limits,
            entries: Vec::new(),
            places: Vec::new(),
            index: HashMap::new(),
        }
    }

    /// Adds a member under its safe name; a later member of the same name replaces the earlier.
    fn add(&mut self, mut entry: ContainerEntry, place: P) -> Result<(), ContainerError> {
        entry.name = safe_name(&entry.name)?;
        if entry.name.is_empty() {
            return Ok(());
        }
        if let Some(&at) = self.index.get(&entry.name) {
            self.entries[at] = entry;
            self.places[at] = place;
            return Ok(());
        }
        if self.entries.len() == self.limits.entries {
            return Err(ContainerError::TooMany);
        }
        self.index.insert(entry.name.clone(), self.entries.len());
        self.entries.push(entry);
        self.places.push(place);
        Ok(())
    }

    /// The size and place of the listed member of that name, which must be a file.
    fn find(&self, entry: &ContainerEntry) -> Result<(u64, P), ContainerError> {
        let at = *self
            .index
            .get(&entry.name)
            .ok_or(io::Error::from(io::ErrorKind::NotFound))?;
        let found = &self.entries[at];
        if found.is_folder {
            return Err(io::Error::from(io::ErrorKind::IsADirectory).into());
        }
        Ok((found.size, self.places[at]))
    }
}

/// The name with '/' between its parts, without empty and "." parts; an error for an absolute
/// name, a ".." part, a device or drive (':') or a 0 byte.
fn safe_name(name: &str) -> Result<String, ContainerError> {
    let name = name.replace('\\', "/");
    let unsafe_name = name.starts_with('/')
        || name.contains([':', '\0'])
        || name.split('/').any(|part| part == "..");
    if unsafe_name {
        return Err(ContainerError::UnsafeName(name));
    }
    let parts: Vec<&str> = name
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    Ok(parts.join("/"))
}

/// A whole member of `size` bytes from its decoder; more or fewer bytes mean a damaged member.
/// Reading one byte past the end lets the decoder check its CRC.
fn unpack(
    reader: impl Read,
    size: u64,
    limits: &Limits,
) -> Result<Box<dyn ByteSource>, ContainerError> {
    if size > limits.entry_size {
        return Err(ContainerError::TooLarge);
    }
    // A preset capacity bounded, since the size comes from the archive.
    let mut data = Vec::with_capacity(size.min(16 << 20) as usize);
    reader.take(size.saturating_add(1)).read_to_end(&mut data)?;
    if data.len() as u64 != size {
        return Err(ContainerError::Damaged(format!(
            "member has {} bytes instead of {size}",
            data.len()
        )));
    }
    Ok(Box::new(Cursor::new(data)))
}

/// Text of a name: UTF-8 when valid, else ISO-8859-1, as Amiga tools wrote it.
fn decode_name(raw: &[u8]) -> String {
    crate::text::Encoding::of_name(raw).decode(raw)
}

/// Seconds since 1970 of a date and time taken as UTC; `None` for an impossible date.
fn timestamp(
    year: i64,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    second: u32,
) -> Option<Timestamp> {
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return None;
    }
    // Days since 1970-01-01 of a proleptic Gregorian date, with years starting in March.
    let (month, day) = (i64::from(month), i64::from(day));
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * 146_097 + day_of_era - 719_468;
    Some(Timestamp(
        days * 86_400 + i64::from(hour * 3600 + minute * 60 + second),
    ))
}

#[cfg(test)]
mod tests;
