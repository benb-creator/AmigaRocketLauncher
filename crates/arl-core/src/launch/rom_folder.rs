//! `RomFolder`: Amiberry's ROM folder for one start, made of links.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::PathBuf;

/// `<data>/amiberry/ROMs` with links to the ROMs of one start, and `rom.key` for encoded ones.
///
/// Amiberry copies its AROS ROMs and MT-32 files into its ROM folder when they are missing there;
/// in a folder of links they stay on the device instead of the user's ROM folder on the stick.
/// WHDBooter takes the Kickstarts of a WHDLoad start from Amiberry's scan of this folder, so such a
/// start links all it can use. The scan decodes encoded ROMs only with a key it loaded before, which
/// Amiberry reads from its home: `rom.key` is linked beside this folder too.
#[derive(Clone, Debug)]
pub(super) struct RomFolder {
    pub folder: PathBuf,
    pub roms: Vec<PathBuf>,
    /// The folder of the encoded ROMs with their `rom.key`, which Amiberry needs beside them.
    pub keys: Option<PathBuf>,
    /// The folder of the chosen Kickstart, used when links cannot be made.
    pub fallback: PathBuf,
}

impl RomFolder {
    /// Replaces the links of the last start with this start's; returns the folder Amiberry gets.
    pub fn fill(&self) -> PathBuf {
        let home_key = self.folder.with_file_name("rom.key");
        let linked = (|| -> io::Result<()> {
            fs::create_dir_all(&self.folder)?;
            // Files Amiberry put here itself stay, so it does not copy them again.
            for entry in fs::read_dir(&self.folder)? {
                let entry = entry?;
                if entry.file_type()?.is_symlink() {
                    fs::remove_file(entry.path())?;
                }
            }
            if home_key.is_symlink() {
                fs::remove_file(&home_key)?;
            }
            let mut names = HashSet::new();
            for (index, rom) in self.roms.iter().enumerate() {
                let name = rom
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                // Amiberry tells ROMs by their checksum, not by their name.
                let name = if names.insert(name.to_lowercase()) {
                    name
                } else {
                    format!("{index}-{name}")
                };
                super::link(rom, &self.folder.join(name))?;
            }
            // Any case of the name, as the ROM search reads it.
            let key = self
                .keys
                .iter()
                .flat_map(fs::read_dir)
                .flatten()
                .flatten()
                .find(|entry| entry.file_name().eq_ignore_ascii_case("rom.key"));
            if let Some(key) = key {
                super::link(&key.path(), &self.folder.join("rom.key"))?;
                super::link(&key.path(), &home_key)?;
            }
            Ok(())
        })();
        match linked {
            Ok(()) => self.folder.clone(),
            Err(error) => {
                log::warn!(
                    "cannot link the ROMs into {}: {error}; Amiberry gets {}",
                    self.folder.display(),
                    self.fallback.display()
                );
                self.fallback.clone()
            }
        }
    }
}
