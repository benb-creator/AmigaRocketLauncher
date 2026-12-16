//! `WhdloadKit`: WHDLoad and the user's Kickstarts on a stick for ARL's front end on the THEA1200
//! (`thea1200-frontend.md` 3.3 and 4).
//!
//! Nothing of it ships with ARL (`decisions.md`): WHDLoad and the Kickstarts' relocation files
//! (`.RTB`) are those ARL fetched from their official sources (Amiberry's `--download-whdboot`,
//! into `<data>/amiberry/whdboot`), the Kickstarts are the user's own ROM files. Game installs are
//! not the kit's: they come from the user's folders and from whdload.de's weekly bulk archive
//! (`whd_install.rs`, task R08).

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use arl_formats::rom::RomImage;
use arl_formats::{KickstartImage, Slave};
use arl_store::StoreError;
use arl_store::safe_file::SafeFile;

/// WHDLoad and the Kickstart images a stick can get.
#[derive(Clone, Debug)]
pub struct WhdloadKit {
    /// The stick's root.
    stick: PathBuf,
    /// WHDLoad as ARL fetched it.
    whdload: PathBuf,
    /// The relocation files ARL fetched, by lower-case name ("kick34005.a500.rtb").
    relocations: HashMap<String, PathBuf>,
    /// The user's Kickstart images.
    roms: Vec<KitRom>,
    /// The `rom.key` the user's encoded images need.
    key: Option<PathBuf>,
    /// The images of `THEA1200/Kickstarts/` on the stick (RGL's package), by lower-case name.
    /// `ARL/start` puts that folder into `DEVS:` before ARL's own, so WHDLoad finds them first.
    thea: HashMap<String, KitRom>,
}

/// A Kickstart file.
#[derive(Clone, Debug, PartialEq, Eq)]
struct KitRom {
    file: PathBuf,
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
    /// The user's ROM that goes into `ARL/devs/Kickstarts/`; none when the stick has it already.
    rom: Option<PathBuf>,
    /// Encoded: it needs `rom.key` beside it.
    encoded: bool,
}

/// Why the Kickstart a slave asks for cannot be on the stick; for the first image it names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KickstartMissing {
    /// None of the user's ROMs is that image (by its size and CRC16).
    NotFound(KickstartImage),
    /// `THEA1200/Kickstarts/` on the stick has another image of that name, which WHDLoad finds
    /// first.
    Shadowed(KickstartImage),
    /// ARL's fetch of WHDLoad's files has no relocation file for it.
    NoRelocation(KickstartImage),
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
    /// ARL's Kickstarts; `ARL/start` adds `ARL/devs` to `DEVS:`.
    pub const KICKSTARTS: &'static str = "ARL/devs/Kickstarts";
    const THEA: &'static str = "THEA1200/Kickstarts";
    const KEY: &'static str = "rom.key";

    /// The kit for the stick at `stick`, from ARL's fetch of WHDLoad's files in `whdboot` and the
    /// user's ROM files `roms`. Files that are no Kickstart image, or cannot be read, are left out;
    /// so are encoded ones whose `rom.key` differs from the first, or from the one in
    /// `THEA1200/Kickstarts/`, which WHDLoad would find first.
    pub fn new(whdboot: &Path, roms: &[PathBuf], stick: &Path) -> WhdloadKit {
        // A file's key: any case of the name, in its folder, as Amiberry and WHDLoad look for it.
        let key_of = |folder: &Path| {
            (fs::read_dir(folder).into_iter().flatten().flatten())
                .find(|entry| entry.file_name().eq_ignore_ascii_case(Self::KEY))
                .map(|entry| entry.path())
        };
        let read = |file: &Path, key: Option<&[u8]>| -> Option<KitRom> {
            let bytes = fs::read(file).ok()?;
            let image = RomImage::new(&bytes, key)
                .inspect_err(|error| log::debug!("{}: {error}", file.display()))
                .ok()
                .filter(|image| image.kickstart.is_some())?;
            Some(KitRom {
                file: file.to_path_buf(),
                size: bytes.len() as u32,
                image,
            })
        };
        let thea_folder = stick.join(Self::THEA);
        let thea_key = key_of(&thea_folder).and_then(|key| fs::read(key).ok());
        let thea = (fs::read_dir(&thea_folder).into_iter().flatten().flatten())
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().to_lowercase();
                let kit = (name.starts_with("kick") && !name.ends_with(".rtb"))
                    .then(|| read(&entry.path(), thea_key.as_deref()))??;
                Some((name, kit))
            })
            .collect();
        let mut key: Option<(PathBuf, Vec<u8>)> = None;
        let mut kept = Vec::new();
        for file in roms {
            let Some(found) = file.parent().and_then(key_of) else {
                kept.extend(read(file, None));
                continue;
            };
            let Ok(bytes) = fs::read(&found) else {
                continue;
            };
            let other = |known: &[u8]| known != bytes.as_slice();
            if key.as_ref().is_some_and(|(_, known)| other(known))
                || thea_key.as_deref().is_some_and(other)
            {
                log::info!("{}: its rom.key is another one", file.display());
                continue;
            }
            if let Some(rom) = read(file, Some(&bytes)) {
                key.get_or_insert((found, bytes));
                kept.push(rom);
            }
        }
        let relocations = (fs::read_dir(whdboot.join("save-data/Kickstarts")).into_iter())
            .flatten()
            .flatten()
            .map(|entry| {
                (
                    entry.file_name().to_string_lossy().to_lowercase(),
                    entry.path(),
                )
            })
            .collect();
        WhdloadKit {
            stick: stick.to_path_buf(),
            whdload: whdboot.join("WHDLoad"),
            relocations,
            roms: kept,
            key: key.map(|(path, _)| path),
            thea,
        }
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
    /// the stick can have; none for a slave without one.
    pub fn kickstart(&self, slave: &Slave) -> Result<Option<KickstartFile>, KickstartMissing> {
        let mut missing = None;
        for image in &slave.kickstarts {
            let matches = |rom: &KitRom| {
                rom.image.size as u32 == image.size && rom.image.crc16 == image.crc16
            };
            let name = format!("kick{}", image.name);
            let lower = name.to_lowercase();
            let found = match self.thea.get(&lower) {
                Some(rom) if matches(rom) => Ok((rom, false)),
                Some(_) => Err(KickstartMissing::Shadowed(image.clone())),
                None => match self.roms.iter().find(|rom| matches(rom)) {
                    None => Err(KickstartMissing::NotFound(image.clone())),
                    Some(_) if !self.relocations.contains_key(&format!("{lower}.rtb")) => {
                        Err(KickstartMissing::NoRelocation(image.clone()))
                    }
                    Some(rom) => Ok((rom, true)),
                },
            };
            match found {
                Ok((rom, copied)) => {
                    return Ok(Some(KickstartFile {
                        name,
                        size: rom.size,
                        rom: copied.then(|| rom.file.clone()),
                        encoded: rom.image.encoded,
                    }));
                }
                Err(reason) => {
                    missing.get_or_insert(reason);
                }
            }
        }
        missing.map_or(Ok(None), Err)
    }

    /// Writes WHDLoad and the Kickstart files the launch records name into the stick: a file that
    /// is there already is not written again, files of an earlier preparation that none names go. Without any
    /// file of its own `ARL/devs` goes, and `ARL/start` assigns nothing.
    pub fn write(&self, kickstarts: &[KickstartFile]) -> Result<(), KitError> {
        let whdload = fs::read(&self.whdload).map_err(|_| KitError::WhdloadMissing)?;
        let target = self.stick.join(Self::WHDLOAD);
        if fs::read(&target).ok().as_deref() != Some(whdload.as_slice()) {
            SafeFile::save(&target, &whdload)?;
        }
        // By lower-case name, as FAT and AmigaDOS compare them: the name and the file to copy.
        let mut files: HashMap<String, (String, &Path)> = HashMap::new();
        for file in kickstarts {
            let Some(rom) = &file.rom else {
                continue;
            };
            let relocation = format!("{}.RTB", file.name);
            let Some(source) = self.relocations.get(&relocation.to_lowercase()) else {
                continue;
            };
            files.insert(file.name.to_lowercase(), (file.name.clone(), rom));
            files.insert(relocation.to_lowercase(), (relocation, source));
            if let (true, Some(key)) = (file.encoded, &self.key) {
                files.insert(Self::KEY.to_string(), (Self::KEY.to_string(), key));
            }
        }
        let folder = self.stick.join(Self::KICKSTARTS);
        for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if !files.contains_key(&name) {
                fs::remove_file(entry.path()).map_err(StoreError::from)?;
            }
        }
        if files.is_empty() {
            for empty in [folder.as_path(), folder.parent().expect("ARL/devs")] {
                let _ = fs::remove_dir(empty);
            }
            return Ok(());
        }
        for (name, source) in files.values() {
            let bytes = fs::read(source).map_err(StoreError::from)?;
            let target = folder.join(name);
            if fs::read(&target).ok().as_deref() != Some(bytes.as_slice()) {
                SafeFile::save(&target, &bytes)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
