//! `PicturePack`: `tiles.dat` or `covers.dat` changed in place.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use super::{Pictures, StickCatalog, word};
use crate::StoreError;
use crate::safe_file::SafeFile;

/// A picture pack being updated: pictures of one size by slot. A slot is written only when its
/// picture is new, and freed slots are used again, so a second preparation writes little. The
/// pictures named first go to the first slots, in that order: the front end reads pictures that
/// follow one another in the pack in one read.
///
/// `<pack>.idx` beside it names what each slot shows, for ARL on the PC only: `ARLP`, width and
/// height (2 bytes each), then an 8-byte key per slot, 0 for a free slot.
pub struct PicturePack {
    file: File,
    index: PathBuf,
    width: u16,
    height: u16,
    /// The key of each slot's picture; 0 for a free slot.
    keys: Vec<u64>,
    slots: HashMap<u64, u32>,
    /// Free slots, the highest first; not those of the front.
    free: Vec<u32>,
    /// The slot of each picture of the front.
    front: HashMap<u64, u32>,
    /// Pictures of the pack that move: read before their slots were freed.
    moving: HashMap<u64, Vec<u8>>,
}

impl PicturePack {
    const MAGIC: &'static [u8; 4] = b"ARLP";

    /// Opens the pack `name` of the catalog in `folder` for pictures of `width`×`height`. Slots
    /// whose key is not in `wanted`, the pictures this catalog shows, become free. The pictures of
    /// `front` get its first slots, in its order: those elsewhere, and others in these slots, move.
    /// Removes the catalog's header first, which `StickCatalog::write` puts back: a pack changes
    /// only while there is no catalog.
    pub fn open(
        folder: &Path,
        name: &str,
        (width, height): (u16, u16),
        wanted: &HashSet<u64>,
        front: &[u64],
    ) -> Result<PicturePack, StoreError> {
        StickCatalog::remove_header(folder)?;
        fs::create_dir_all(folder)?;
        let path = folder.join(name);
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)?;
        let index = path.with_extension("idx");
        let bytes = Self::bytes(width, height);
        let stored = file.metadata()?.len() / bytes;
        let mut keys = Self::index(&index, (width, height));
        keys.truncate(stored as usize);
        let mut front_slots = HashMap::new();
        for &key in front {
            debug_assert!(
                wanted.contains(&key),
                "the front holds pictures of the catalog"
            );
            let slot = front_slots.len() as u32;
            front_slots.entry(key).or_insert(slot);
        }
        let mut slots = HashMap::new();
        let mut moving = HashMap::new();
        for (slot, key) in keys.iter_mut().enumerate() {
            if !wanted.contains(key) || slots.contains_key(key) || moving.contains_key(key) {
                *key = 0;
            } else if front_slots
                .get(key)
                .map_or(slot < front_slots.len(), |&at| at as usize != slot)
            {
                let mut pixels = vec![0; bytes as usize];
                file.seek(SeekFrom::Start(slot as u64 * bytes))?;
                file.read_exact(&mut pixels)?;
                moving.insert(*key, pixels);
                *key = 0;
            } else {
                slots.insert(*key, slot as u32);
            }
        }
        if keys.len() < front_slots.len() {
            keys.resize(front_slots.len(), 0);
        }
        let free = (keys.iter().enumerate().rev())
            .filter(|(slot, key)| **key == 0 && *slot >= front_slots.len())
            .map(|(slot, _)| slot as u32)
            .collect();
        let pack = PicturePack {
            file,
            index,
            width,
            height,
            keys,
            slots,
            free,
            front: front_slots,
            moving,
        };
        // Freed on the stick before any of them is written: a pulled stick leaves no slot whose
        // key names another picture.
        pack.save_index()?;
        Ok(pack)
    }

    /// The keys of the pictures in the pack `name` of the catalog in `folder`, as its index names
    /// them; none for a pack of another size or without an index.
    pub fn keys(folder: &Path, name: &str, (width, height): (u16, u16)) -> HashSet<u64> {
        let keys = Self::index(&folder.join(name).with_extension("idx"), (width, height));
        keys.into_iter().filter(|&key| key != 0).collect()
    }

    /// The key of each slot as the index file names them; an index of another size, or none,
    /// leaves every slot free.
    fn index(file: &Path, (width, height): (u16, u16)) -> Vec<u64> {
        let bytes = fs::read(file).unwrap_or_default();
        match bytes.strip_prefix(Self::MAGIC) {
            Some(rest) if rest.len() >= 4 && (word(rest, 0), word(rest, 2)) == (width, height) => {
                (rest[4..].as_chunks::<8>().0.iter())
                    .map(|key| u64::from_be_bytes(*key))
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    /// The slot of the picture named `key` (not 0): where it is already, else `draw` makes it
    /// (RGB565, big-endian) unless it moves, and it goes into its slot of the front or a free
    /// slot. None when `draw` makes none.
    pub fn place(
        &mut self,
        key: u64,
        draw: impl FnOnce() -> Option<Vec<u8>>,
    ) -> Result<Option<u32>, StoreError> {
        debug_assert_ne!(key, 0, "0 marks a free slot");
        if let Some(&slot) = self.slots.get(&key) {
            return Ok(Some(slot));
        }
        let Some(pixels) = self.moving.remove(&key).or_else(draw) else {
            return Ok(None);
        };
        let bytes = Self::bytes(self.width, self.height);
        assert_eq!(pixels.len() as u64, bytes, "a picture of the pack's size");
        let slot = match self.front.get(&key) {
            Some(&slot) => slot,
            None => self.free.pop().unwrap_or_else(|| {
                self.keys.push(0);
                self.keys.len() as u32 - 1
            }),
        };
        self.file.seek(SeekFrom::Start(u64::from(slot) * bytes))?;
        self.file.write_all(&pixels)?;
        self.keys[slot as usize] = key;
        self.slots.insert(key, slot);
        Ok(Some(slot))
    }

    /// Cuts the free slots off the end and writes the index; the pack for the catalog's header.
    pub fn finish(mut self) -> Result<Pictures, StoreError> {
        while self.keys.last() == Some(&0) {
            self.keys.pop();
        }
        self.file
            .set_len(self.keys.len() as u64 * Self::bytes(self.width, self.height))?;
        self.file.sync_all()?;
        self.save_index()?;
        Ok(Pictures {
            width: self.width,
            height: self.height,
            slots: self.keys.len() as u32,
        })
    }

    fn save_index(&self) -> Result<(), StoreError> {
        let mut bytes = Vec::with_capacity(8 + self.keys.len() * 8);
        bytes.extend(Self::MAGIC);
        bytes.extend(self.width.to_be_bytes());
        bytes.extend(self.height.to_be_bytes());
        bytes.extend(self.keys.iter().flat_map(|key| key.to_be_bytes()));
        SafeFile::save(&self.index, &bytes)
    }

    /// The bytes of one picture.
    fn bytes(width: u16, height: u16) -> u64 {
        u64::from(width) * u64::from(height) * 2
    }
}
