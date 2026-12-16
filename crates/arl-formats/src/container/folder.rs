//! `FolderContainer`.

use std::collections::VecDeque;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use arl_model::Timestamp;

use super::{Container, ContainerEntry, ContainerError, Containers, Limits, safe_name};
use crate::bytes::FileSource;
use crate::{ByteSource, FileType};

/// A folder on a stick, listed with its subfolders like an archive. Symbolic links are left out,
/// so the listing stays inside the folder.
pub struct FolderContainer {
    root: PathBuf,
    limits: Limits,
}

impl FolderContainer {
    pub fn new(root: &Path, limits: &Limits) -> FolderContainer {
        FolderContainer {
            root: root.to_path_buf(),
            limits: *limits,
        }
    }

    /// The file of an entry, which must not leave the folder.
    fn path(&self, entry: &ContainerEntry) -> Result<PathBuf, ContainerError> {
        Ok(self.root.join(safe_name(&entry.name)?))
    }
}

impl Container for FolderContainer {
    fn entries(&mut self) -> Result<Vec<ContainerEntry>, ContainerError> {
        let mut entries = Vec::new();
        let mut folders = VecDeque::from([String::new()]);
        while let Some(folder) = folders.pop_front() {
            let mut children: Vec<fs::DirEntry> =
                fs::read_dir(self.root.join(&folder))?.collect::<Result<_, _>>()?;
            children.sort_by_key(|child| child.file_name());
            for child in children {
                let file_type = child.file_type()?;
                if file_type.is_symlink() {
                    continue;
                }
                let Some(name) = child
                    .file_name()
                    .to_str()
                    .map(|name| format!("{folder}{name}"))
                else {
                    log::warn!(
                        "skipped a name that is not UTF-8 in {}",
                        self.root.display()
                    );
                    continue;
                };
                if entries.len() == self.limits.entries {
                    return Err(ContainerError::TooMany);
                }
                let metadata = child.metadata()?;
                let mtime =
                    metadata
                        .modified()
                        .ok()
                        .map(|time| match time.duration_since(UNIX_EPOCH) {
                            Ok(after) => Timestamp(after.as_secs() as i64),
                            Err(before) => Timestamp(-(before.duration().as_secs() as i64)),
                        });
                let is_folder = file_type.is_dir();
                if is_folder {
                    folders.push_back(format!("{name}/"));
                }
                entries.push(ContainerEntry {
                    name,
                    size: if is_folder { 0 } else { metadata.len() },
                    is_folder,
                    crc32: None,
                    mtime,
                });
            }
        }
        Ok(entries)
    }

    fn open(&mut self, entry: &ContainerEntry) -> Result<Box<dyn ByteSource>, ContainerError> {
        Ok(Box::new(FileSource::open(&self.path(entry)?)?))
    }

    fn read(&mut self, entry: &ContainerEntry, limit: usize) -> Result<Vec<u8>, ContainerError> {
        let mut data = Vec::new();
        FileSource::open(&self.path(entry)?)?
            .take(limit as u64)
            .read_to_end(&mut data)?;
        Ok(data)
    }

    fn limits(&self) -> &Limits {
        &self.limits
    }

    /// A container in a folder is the outermost one.
    fn open_container(
        &mut self,
        entry: &ContainerEntry,
        file_type: FileType,
    ) -> Result<Box<dyn Container>, ContainerError> {
        Containers::open(file_type, self.open(entry)?, &self.limits)
    }
}
