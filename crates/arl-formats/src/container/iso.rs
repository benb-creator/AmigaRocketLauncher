//! `IsoContainer`.

use std::collections::{HashSet, VecDeque};
use std::io::Read;

use hadris_iso::file::EntryType;
use hadris_iso::read::IsoImage;
use hadris_iso::susp::{SystemUseField, SystemUseIter};

use super::{Container, ContainerEntry, ContainerError, Limits, Members, decode_name};
use crate::ByteSource;
use crate::bytes::RangeSource;

/// An ISO 9660 image with Rock Ridge or Joliet names. Each member is a byte range of the image,
/// read in place.
pub struct IsoContainer {
    source: RangeSource,
    /// Start and length of each member's data; `None` for data in pieces that are not adjacent.
    members: Members<Option<(u64, u64)>>,
}

impl IsoContainer {
    pub fn new(
        source: Box<dyn ByteSource>,
        limits: &Limits,
    ) -> Result<IsoContainer, ContainerError> {
        const SECTOR: u64 = 2048;
        let source = RangeSource::new(source);
        let damaged = |error: hadris_iso::sync::Error| ContainerError::Damaged(error.to_string());
        let image = IsoImage::open(source.clone()).map_err(damaged)?;
        // Rock Ridge names are in the primary tree, which comes first; else Joliet names, which
        // keep case and length, are better than primary ones.
        let roots = image.root_dirs();
        let root = match image.supports_rrip() {
            true => roots.iter().next().copied(),
            false => roots.try_best_choice(),
        };
        let root = root.ok_or_else(|| ContainerError::Damaged("no directory tree".into()))?;
        let joliet = matches!(root.entry_type(), EntryType::Joliet { .. });
        let mut members = Members::new(limits);
        let mut folders = VecDeque::from([(String::new(), root.dir_ref())]);
        // A damaged image can point a folder at one of its parents.
        let mut seen = HashSet::new();
        while let Some((path, folder)) = folders.pop_front() {
            if !seen.insert(folder.extent.0) {
                continue;
            }
            for entry in image.open_dir(folder).entries() {
                let entry = entry.map_err(damaged)?;
                if entry.is_special() {
                    continue;
                }
                let rock_ridge = entry
                    .rrip
                    .as_ref()
                    .and_then(|rr| rr.alternate_name.as_deref());
                let name = match rock_ridge {
                    Some(name) if !name.contains('\u{FFFD}') => name.to_owned(),
                    // The name is not UTF-8: read it again as ISO-8859-1, as Amiga tools wrote it,
                    // unless it continues outside the record.
                    Some(name) => {
                        let raw: Vec<u8> = SystemUseIter::new(entry.system_use(), 0)
                            .filter_map(|field| match field {
                                SystemUseField::AlternateName(part) => Some(part.name),
                                _ => None,
                            })
                            .flatten()
                            .collect();
                        if raw.is_empty() {
                            name.to_owned()
                        } else {
                            decode_name(&raw)
                        }
                    }
                    None => {
                        let raw = entry.name();
                        let name = match joliet {
                            true => {
                                let units = raw
                                    .as_chunks()
                                    .0
                                    .iter()
                                    .map(|&pair| u16::from_be_bytes(pair));
                                char::decode_utf16(units)
                                    .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
                                    .collect()
                            }
                            false => decode_name(raw),
                        };
                        // File names end in a version (";1"), primary ones without extension in '.'.
                        let name = match name.rsplit_once(';') {
                            Some((base, version))
                                if version.bytes().all(|b| b.is_ascii_digit()) =>
                            {
                                base
                            }
                            _ => &name,
                        };
                        name.trim_end_matches('.').to_owned()
                    }
                };
                let name = format!("{path}{name}");
                if entry.is_directory() {
                    let folder = entry.as_dir_ref(&image).map_err(damaged)?;
                    folders.push_back((format!("{name}/"), folder));
                    let entry = ContainerEntry {
                        name,
                        size: 0,
                        is_folder: true,
                        crc32: None,
                        mtime: None,
                    };
                    members.add(entry, None)?;
                    continue;
                }
                let size = entry.total_size();
                let mut extents = entry
                    .extents()
                    .map(|e| (e.sector.0 as u64 * SECTOR, u64::from(e.length)));
                let (start, first) = extents.next().unwrap_or_default();
                let mut end = start + first;
                let adjacent = extents.all(|(at, len)| {
                    let next = at == end;
                    end = at + len;
                    next
                });
                let entry = ContainerEntry {
                    name,
                    size,
                    is_folder: false,
                    crc32: None,
                    mtime: None,
                };
                members.add(entry, adjacent.then_some((start, size)))?;
            }
        }
        Ok(IsoContainer { source, members })
    }

    fn range(&self, entry: &ContainerEntry) -> Result<RangeSource, ContainerError> {
        let (_, place) = self.members.find(entry)?;
        let (start, len) = place.ok_or(ContainerError::NotSupported)?;
        Ok(self.source.range(start, len))
    }
}

impl Container for IsoContainer {
    fn entries(&mut self) -> Result<Vec<ContainerEntry>, ContainerError> {
        Ok(self.members.entries.clone())
    }

    fn open(&mut self, entry: &ContainerEntry) -> Result<Box<dyn ByteSource>, ContainerError> {
        Ok(Box::new(self.range(entry)?))
    }

    fn read(&mut self, entry: &ContainerEntry, limit: usize) -> Result<Vec<u8>, ContainerError> {
        let mut data = Vec::new();
        self.range(entry)?
            .take(limit as u64)
            .read_to_end(&mut data)?;
        Ok(data)
    }

    fn limits(&self) -> &Limits {
        &self.members.limits
    }
}
