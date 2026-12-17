//! Atomic writes: temporary file, flush, rename.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, BufWriter, ErrorKind, Write};
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::StoreError;

/// A file being written beside the one it replaces, so that a crash or a pulled stick leaves the
/// old content or the new one, never a mix: the data goes to `<name>.arl-tmp`, is flushed to the
/// device, and the temporary file is then renamed over the old one. Dropped without `commit`, it
/// removes the temporary file and leaves the old file as it was.
pub struct SafeFile {
    path: PathBuf,
    temp: PathBuf,
    /// `None` once `commit` has taken it.
    file: Option<BufWriter<File>>,
    renamed: bool,
}

impl SafeFile {
    /// Ends the name of the temporary file. A scan skips such files; the next write replaces one
    /// that a pulled stick left behind.
    pub const TEMP_SUFFIX: &'static str = ".arl-tmp";

    /// Starts writing `path`; creates its folder when it is missing.
    pub fn create(path: &Path) -> Result<SafeFile, StoreError> {
        let mut temp = OsString::from(path.as_os_str());
        temp.push(Self::TEMP_SUFFIX);
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        let file = File::create(&temp)?;
        Ok(SafeFile {
            path: path.to_owned(),
            temp: temp.into(),
            file: Some(BufWriter::new(file)),
            renamed: false,
        })
    }

    /// Makes the system store what was written so far on the device; writing goes on after it.
    pub fn sync(&mut self) -> Result<(), StoreError> {
        let file = self
            .file
            .as_mut()
            .expect("a SafeFile is synced before its commit");
        file.flush()?;
        file.get_ref().sync_data()?;
        Ok(())
    }

    /// Replaces the old file with what was written.
    pub fn commit(mut self) -> Result<(), StoreError> {
        let file = self.file.take().expect("a SafeFile is committed once");
        let file = file.into_inner().map_err(|error| error.into_error())?;
        file.sync_all()?;
        // Windows cannot rename an open file.
        drop(file);
        fs::rename(&self.temp, &self.path)?;
        self.renamed = true;
        // The rename is a change of the folder; without this it may still sit in the cache when
        // the stick is pulled. Windows has no handle for a folder to flush.
        #[cfg(unix)]
        if let Some(folder) = self
            .path
            .parent()
            .filter(|folder| !folder.as_os_str().is_empty())
            && let Err(error) = File::open(folder).and_then(|folder| folder.sync_all())
        {
            log::debug!("flushing {} failed: {error}", folder.display());
        }
        Ok(())
    }

    /// Replaces the file at `path` with `bytes`.
    pub fn save(path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
        let mut file = SafeFile::create(path)?;
        file.write_all(bytes)?;
        file.commit()
    }

    /// Replaces the file at `path` with `value` as indented JSON.
    pub fn save_json(path: &Path, value: &impl Serialize) -> Result<(), StoreError> {
        let mut bytes = serde_json::to_vec_pretty(value)?;
        bytes.push(b'\n');
        SafeFile::save(path, &bytes)
    }
}

impl Write for SafeFile {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.file.as_mut().expect("not committed").write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.as_mut().expect("not committed").flush()
    }
}

impl Drop for SafeFile {
    fn drop(&mut self) {
        // Closed first: Windows cannot remove an open file.
        self.file = None;
        if !self.renamed {
            let _ = fs::remove_file(&self.temp);
        }
    }
}

/// The content of a file; `None` when it does not exist.
pub(crate) fn read_existing(path: &Path) -> Result<Option<Vec<u8>>, StoreError> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// An empty folder under the system's temporary folder, removed when dropped.
#[cfg(test)]
pub(crate) struct TempFolder(PathBuf);

#[cfg(test)]
impl TempFolder {
    pub(crate) fn new() -> TempFolder {
        use std::sync::atomic::{AtomicU32, Ordering};
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let path = std::env::temp_dir().join(format!(
            "arl-store-test-{}-{}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        TempFolder(path)
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }

    /// The names in the folder, sorted.
    pub(crate) fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(&self.0)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

#[cfg(test)]
impl Drop for TempFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_replaces_the_file_and_leaves_no_temporary_file() {
        let folder = TempFolder::new();
        let path = folder.path().join("settings.json");
        SafeFile::save(&path, b"old").unwrap();
        SafeFile::save(&path, b"new").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"new");
        assert_eq!(folder.names(), ["settings.json"]);
    }

    #[test]
    fn a_file_stored_in_portions_replaces_the_old_one_only_at_its_commit() {
        let folder = TempFolder::new();
        let path = folder.path().join("game.hdf");
        SafeFile::save(&path, b"old").unwrap();
        let mut file = SafeFile::create(&path).unwrap();
        file.write_all(b"first ").unwrap();
        file.sync().unwrap();
        file.write_all(b"second").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"old");
        file.commit().unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"first second");
    }

    #[test]
    fn missing_folders_are_created() {
        let folder = TempFolder::new();
        let path = folder.path().join(".arl").join("stick.json");
        SafeFile::save_json(&path, &serde_json::json!({ "format": 1 })).unwrap();
        let value: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(value["format"], 1);
    }

    #[test]
    fn a_write_given_up_leaves_the_old_file() {
        let folder = TempFolder::new();
        let path = folder.path().join("metadata.pegasus.txt");
        SafeFile::save(&path, b"game: Old\n").unwrap();

        let mut file = SafeFile::create(&path).unwrap();
        file.write_all(b"game: New\nfile: ha").unwrap();
        file.flush().unwrap();
        assert_eq!(folder.names().len(), 2);
        // The serialiser failed half-way, or the program ended: the file is dropped uncommitted.
        drop(file);

        assert_eq!(fs::read(&path).unwrap(), b"game: Old\n");
        assert_eq!(folder.names(), ["metadata.pegasus.txt"]);
    }

    #[test]
    fn a_failed_rename_leaves_the_old_file() {
        let folder = TempFolder::new();
        // A folder in the place of the file: the rename fails after the data is written.
        let path = folder.path().join("taken");
        fs::create_dir(&path).unwrap();
        fs::write(path.join("inside"), b"old").unwrap();

        assert!(SafeFile::save(&path, b"new").is_err());
        assert_eq!(fs::read(path.join("inside")).unwrap(), b"old");
        assert_eq!(folder.names(), ["taken"]);
    }

    #[test]
    fn a_left_over_temporary_file_is_replaced() {
        let folder = TempFolder::new();
        let path = folder.path().join("user-data.json");
        SafeFile::save(&path, b"old").unwrap();
        // A stick pulled during an earlier write left half a file.
        fs::write(folder.path().join("user-data.json.arl-tmp"), b"half").unwrap();

        assert_eq!(read_existing(&path).unwrap().unwrap(), b"old");
        SafeFile::save(&path, b"new").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"new");
        assert_eq!(folder.names(), ["user-data.json"]);
    }

    #[cfg(unix)]
    #[test]
    fn a_read_only_folder_fails_and_keeps_the_old_file() {
        use std::os::unix::fs::PermissionsExt;
        let folder = TempFolder::new();
        let path = folder.path().join("session.json");
        SafeFile::save(&path, b"old").unwrap();
        fs::set_permissions(folder.path(), fs::Permissions::from_mode(0o555)).unwrap();

        let result = SafeFile::save(&path, b"new");
        fs::set_permissions(folder.path(), fs::Permissions::from_mode(0o755)).unwrap();
        // Root may write anyway; then there is nothing to check.
        if result.is_err() {
            assert_eq!(result, Err(StoreError::ReadOnly));
            assert_eq!(fs::read(&path).unwrap(), b"old");
        }
    }

    #[test]
    fn a_missing_file_reads_as_none() {
        let folder = TempFolder::new();
        assert_eq!(read_existing(&folder.path().join("none")).unwrap(), None);
    }
}
