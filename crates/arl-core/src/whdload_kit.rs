//! `WhdloadKit`: WHDLoad and the THEA1200's own Kickstarts for ARL's front end on the THEA1200
//! (`thea1200-frontend.md` 3.3 and 4).
//!
//! Nothing of it ships with ARL (`decisions.md`): WHDLoad is the copy ARL fetched from its official
//! source (Amiberry's `--download-whdboot`, into `<data>/amiberry/whdboot`). The Kickstarts are
//! the device's own, which the THEA1200 puts into `THEA1200/Kickstarts/` with their `.RTB` files
//! when RGL's WHDLoad package is on the stick; `ARL/start` adds that folder to `DEVS:`. The user's
//! ROMs never go on the stick: Amiga Forever's licence does not allow them on other devices
//! (Cloanto KB 13-122, `docs/research/thea1200-empty-stick.md`). Game installs are not the kit's.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use arl_formats::rom::RomImage;
use arl_formats::{KickstartImage, Slave};
use arl_store::StoreError;
use arl_store::safe_file::SafeFile;

/// WHDLoad and the Kickstart images a stick has for it.
#[derive(Clone, Debug)]
pub struct WhdloadKit {
    /// The stick's root.
    stick: PathBuf,
    /// WHDLoad as ARL fetched it.
    whdload: PathBuf,
    /// The images of `THEA1200/Kickstarts/` on the stick that have their `.RTB` beside them, by
    /// lower-case name.
    thea: HashMap<String, KitRom>,
    /// `THEA1200/Kickstarts/` has a Kickstart image.
    found: bool,
}

/// A Kickstart file.
#[derive(Clone, Debug, PartialEq, Eq)]
struct KitRom {
    /// Of the file, as the front end checks it.
    size: u32,
    /// Of the decoded image, as a slave asks for it.
    image: RomImage,
}

/// The Kickstart file of a launch record: what the front end finds in `DEVS:Kickstarts/`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct KickstartFile {
    /// "kick34005.A500".
    pub name: String,
    /// The size of the file, for the front end's check before a start.
    pub size: u32,
}

/// Why the Kickstart a slave asks for is not on the stick; for the first image it names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KickstartMissing {
    /// The stick has no `THEA1200/Kickstarts/` with a Kickstart image: RGL's WHDLoad package is not
    /// on it, or the THEA1200 has not filled the folder yet.
    NoKickstarts,
    /// `THEA1200/Kickstarts/` has not that image (by its name, size and CRC16) with its `.RTB`.
    NotFound(KickstartImage),
}

/// Why the kit cannot be written.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum KitError {
    /// WHDLoad was not fetched yet, or its file cannot be read.
    #[error("WHDLoad is not fetched")]
    WhdloadMissing,
    #[error(transparent)]
    Store(#[from] StoreError),
}

impl WhdloadKit {
    /// WHDLoad on the stick, run by the front end (`thea1200-frontend.md` 3.3).
    pub const WHDLOAD: &'static str = "ARL/WHDLoad";
    /// Where earlier preparations put the user's Kickstarts; what ARL wrote there goes.
    pub const KICKSTARTS: &'static str = "ARL/devs/Kickstarts";
    /// The device's own Kickstarts.
    pub const THEA: &'static str = "THEA1200/Kickstarts";
    const KEY: &'static str = "rom.key";

    /// The kit for the stick at `stick`, with ARL's fetch of WHDLoad's files in `whdboot`.
    /// Files of `THEA1200/Kickstarts/` that are no Kickstart image, or cannot be read, are left out.
    pub fn new(whdboot: &Path, stick: &Path) -> WhdloadKit {
        let folder = stick.join(Self::THEA);
        let files: Vec<(String, PathBuf)> = (fs::read_dir(&folder).into_iter().flatten().flatten())
            .map(|entry| {
                (
                    entry.file_name().to_string_lossy().to_lowercase(),
                    entry.path(),
                )
            })
            .collect();
        // The device writes them plain; a `rom.key` there would be the device's own.
        let key = (files.iter())
            .find(|(name, _)| name == Self::KEY)
            .and_then(|(_, path)| fs::read(path).ok());
        let relocations: HashSet<&str> = (files.iter())
            .filter(|(name, _)| name.ends_with(".rtb"))
            .map(|(name, _)| name.as_str())
            .collect();
        let images: Vec<(String, KitRom)> = (files.iter())
            .filter(|(name, _)| name.starts_with("kick") && !name.ends_with(".rtb"))
            .filter_map(|(name, path)| {
                let bytes = fs::read(path).ok()?;
                let image = RomImage::new(&bytes, key.as_deref())
                    .inspect_err(|error| log::debug!("{}: {error}", path.display()))
                    .ok()
                    .filter(|image| image.kickstart.is_some())?;
                let size = bytes.len() as u32;
                Some((name.clone(), KitRom { size, image }))
            })
            .collect();
        WhdloadKit {
            stick: stick.to_path_buf(),
            whdload: whdboot.join("WHDLoad"),
            found: !images.is_empty(),
            thea: (images.into_iter())
                .filter(|(name, _)| relocations.contains(format!("{name}.rtb").as_str()))
                .collect(),
        }
    }

    /// True when the stick has the THEA1200's own Kickstarts.
    pub fn has_kickstarts(&self) -> bool {
        self.found
    }

    /// The version of the fetched WHDLoad, from its `$VER` string ("WHDLoad 20.1"); none when
    /// WHDLoad is not fetched. A slave needs at least its `ws_Version` as major version.
    pub fn version(&self) -> Option<(u16, u16)> {
        const MARK: &[u8] = b"$VER: WHDLoad ";
        let bytes = fs::read(&self.whdload).ok()?;
        let at = bytes
            .windows(MARK.len())
            .position(|window| window == MARK)?
            + MARK.len();
        let text: String = (bytes[at..].iter())
            .take_while(|byte| byte.is_ascii_digit() || **byte == b'.')
            .map(|&byte| char::from(byte))
            .collect();
        let (major, minor) = text.split_once('.')?;
        Some((major.parse().ok()?, minor.parse().ok()?))
    }

    /// The Kickstart file for a launch record of `slave`: the first of the images it names that
    /// `THEA1200/Kickstarts/` has; none for a slave without one.
    pub fn kickstart(&self, slave: &Slave) -> Result<Option<KickstartFile>, KickstartMissing> {
        let Some(first) = slave.kickstarts.first() else {
            return Ok(None);
        };
        if !self.found {
            return Err(KickstartMissing::NoKickstarts);
        }
        (slave.kickstarts.iter())
            .find_map(|image| {
                let name = format!("kick{}", image.name);
                let rom = self.thea.get(&name.to_lowercase())?;
                (rom.image.size as u32 == image.size && rom.image.crc16 == image.crc16).then_some(
                    KickstartFile {
                        name,
                        size: rom.size,
                    },
                )
            })
            .map(Some)
            .ok_or_else(|| KickstartMissing::NotFound(first.clone()))
    }

    /// Writes WHDLoad into the stick, unless it is there already, and takes out what earlier
    /// preparations put into `ARL/devs/Kickstarts/`: the user's Kickstarts, their `.RTB` files and
    /// `rom.key`. Other files there stay, and so do the folders then.
    pub fn write(&self) -> Result<(), KitError> {
        let folder = self.stick.join(Self::KICKSTARTS);
        for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if (name.starts_with("kick") || name == Self::KEY) && entry.path().is_file() {
                fs::remove_file(entry.path()).map_err(StoreError::from)?;
            }
        }
        for empty in [folder.as_path(), folder.parent().expect("ARL/devs")] {
            let _ = fs::remove_dir(empty);
        }
        let whdload = fs::read(&self.whdload).map_err(|_| KitError::WhdloadMissing)?;
        let target = self.stick.join(Self::WHDLOAD);
        if fs::read(&target).ok().as_deref() != Some(whdload.as_slice()) {
            SafeFile::save(&target, &whdload)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
