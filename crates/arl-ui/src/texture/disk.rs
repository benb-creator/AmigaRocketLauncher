//! The disk cache of thumbnails and backdrops: `<cache>/thumbs/<key>`, each the file of
//! `Thumb::to_file`, least recently used out above a total size.

use std::collections::HashMap;
use std::fs::{self, File};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use arl_media::Thumb;

/// Thumbnail files by key; shared by the threads of the media pool.
pub struct DiskCache {
    folder: PathBuf,
    limit: u64,
    index: Mutex<Index>,
}

/// The files of the cache with their sizes and order of use; read from the folder at the first use.
#[derive(Default)]
struct Index {
    loaded: bool,
    files: HashMap<DiskKey, Cached>,
    total: u64,
    /// Counts uses; files found at the start are numbered by their modification time.
    clock: u64,
}

struct Cached {
    size: u64,
    used: u64,
    /// The file's modification time, which keeps the order of use over restarts.
    modified: SystemTime,
}

/// The name of a thumbnail file: a hash of everything the picture depends on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct DiskKey(u64);

impl DiskKey {
    /// FNV-1a over the parts. Unlike the standard hasher it has no random keys, so a key stays the
    /// same over restarts; a new compiler may hash paths differently, which only costs the cache.
    pub(super) fn of(parts: impl Hash) -> DiskKey {
        struct Fnv(u64);
        impl Hasher for Fnv {
            fn write(&mut self, bytes: &[u8]) {
                for &byte in bytes {
                    self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
                }
            }
            fn finish(&self) -> u64 {
                self.0
            }
        }
        let mut hasher = Fnv(0xcbf2_9ce4_8422_2325);
        parts.hash(&mut hasher);
        DiskKey(hasher.finish())
    }

    fn name(self) -> String {
        format!("{:016x}", self.0)
    }
}

impl DiskCache {
    /// The cache in `folder` (`<cache>/thumbs`), at most `limit` bytes; the folder is made when needed.
    pub fn new(folder: PathBuf, limit: u64) -> DiskCache {
        DiskCache {
            folder,
            limit,
            index: Mutex::default(),
        }
    }

    /// The thumbnail of `key`, if it is cached and readable; a damaged file is deleted.
    pub(super) fn read(&self, key: DiskKey) -> Option<Thumb> {
        if !self.index().files.contains_key(&key) {
            return None;
        }
        // Read and decoded without the lock, so that the other worker can go on.
        let path = self.folder.join(key.name());
        let read = fs::read(&path)
            .ok()
            .and_then(|bytes| Thumb::from_file(&bytes).ok());
        let mut guard = self.index();
        let index = &mut *guard;
        let file = index.files.get_mut(&key)?;
        if read.is_none() {
            // Damaged, or of an older format: it is made again.
            let size = file.size;
            index.files.remove(&key);
            index.total -= size;
            let _ = fs::remove_file(&path);
            return None;
        }
        // The time is written at most once a day per file: a write for every read would wear the card.
        const DAY: Duration = Duration::from_secs(24 * 60 * 60);
        let now = SystemTime::now();
        if file.modified + DAY < now {
            file.modified = now;
            let _ = File::options()
                .write(true)
                .open(&path)
                .and_then(|handle| handle.set_modified(now));
        }
        index.clock += 1;
        file.used = index.clock;
        read
    }

    /// Stores a thumbnail file; deletes the least recently used ones above the limit.
    pub(super) fn write(&self, key: DiskKey, contents: &[u8]) {
        let path = self.folder.join(key.name());
        let part = path.with_extension("part");
        let mut guard = self.index();
        let index = &mut *guard;
        let written = fs::create_dir_all(&self.folder)
            .and_then(|()| fs::write(&part, contents))
            .and_then(|()| fs::rename(&part, &path));
        if let Err(error) = written {
            let _ = fs::remove_file(&part);
            log::debug!("thumbnail not cached in {}: {error}", self.folder.display());
            return;
        }
        index.clock += 1;
        let size = contents.len() as u64;
        let file = Cached {
            size,
            used: index.clock,
            modified: SystemTime::now(),
        };
        index.total += size;
        if let Some(old) = index.files.insert(key, file) {
            index.total -= old.size;
        }
        if index.total > self.limit {
            // Down to 90 %, so that the next writes do not each delete a file.
            let mut files: Vec<(u64, DiskKey)> = index
                .files
                .iter()
                .map(|(&key, file)| (file.used, key))
                .collect();
            files.sort_unstable_by_key(|&(used, _)| used);
            for (_, key) in files {
                if index.total <= self.limit / 10 * 9 {
                    break;
                }
                if let Some(file) = index.files.remove(&key) {
                    index.total -= file.size;
                    let _ = fs::remove_file(self.folder.join(key.name()));
                }
            }
        }
    }

    fn index(&self) -> MutexGuard<'_, Index> {
        let mut index = self.index.lock().unwrap_or_else(PoisonError::into_inner);
        if !index.loaded {
            *index = Index::read(&self.folder);
        }
        index
    }
}

impl Index {
    /// The thumbnail files in `folder`; files left half written by an earlier run are deleted.
    fn read(folder: &Path) -> Index {
        let mut found = Vec::new();
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.ends_with(".part") {
                let _ = fs::remove_file(entry.path());
                continue;
            }
            let Some(key) = (name.len() == 16)
                .then(|| u64::from_str_radix(&name, 16).ok())
                .flatten()
            else {
                continue;
            };
            if let Ok(meta) = entry.metadata()
                && meta.is_file()
            {
                let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                found.push((modified, DiskKey(key), meta.len()));
            }
        }
        found.sort_unstable_by_key(|&(modified, key, _)| (modified, key.0));
        let mut index = Index {
            loaded: true,
            ..Index::default()
        };
        for (modified, key, size) in found {
            index.clock += 1;
            index.total += size;
            let used = index.clock;
            index.files.insert(
                key,
                Cached {
                    size,
                    used,
                    modified,
                },
            );
        }
        index
    }
}

#[cfg(test)]
mod tests {
    use arl_media::{Bitmap, Colour};

    use super::*;

    fn folder(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("arl-ui-disk-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        folder
    }

    fn thumb(red: u8) -> Vec<u8> {
        Thumb {
            bitmap: Bitmap::filled(40, 50, Colour::rgb(red, 20, 20)),
            ambient: Colour::rgb(red, 20, 20),
        }
        .to_file()
    }

    #[test]
    fn keys_are_stable_and_differ_by_every_part() {
        let key = DiskKey::of(("/a/b.png", 10u64, 5u128));
        assert_eq!(key, DiskKey::of(("/a/b.png", 10u64, 5u128)));
        assert_ne!(key, DiskKey::of(("/a/b.png", 11u64, 5u128)));
        assert_ne!(key, DiskKey::of(("/a/c.png", 10u64, 5u128)));
        assert_eq!(key.name().len(), 16);
    }

    #[test]
    fn round_trip_and_damaged_files() {
        let folder = folder("round");
        let cache = DiskCache::new(folder.clone(), 1 << 20);
        let key = DiskKey::of("one");
        assert!(cache.read(key).is_none());
        cache.write(key, &thumb(200));
        let read = cache.read(key).unwrap();
        assert_eq!(read.ambient, Colour::rgb(200, 20, 20));
        assert_eq!((read.bitmap.width, read.bitmap.height), (40, 50));
        // A damaged file reads as missing and is gone afterwards.
        fs::write(folder.join(key.name()), b"ARLT\x01broken").unwrap();
        assert!(cache.read(key).is_none());
        assert!(!folder.join(key.name()).exists());
        assert!(cache.read(key).is_none());
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn least_recently_used_files_go_above_the_limit() {
        let folder = folder("limit");
        let size = thumb(1).len() as u64;
        let cache = DiskCache::new(folder.clone(), size * 3);
        let keys: Vec<DiskKey> = (0..3).map(|n| DiskKey::of(("k", n))).collect();
        for (n, &key) in keys.iter().enumerate() {
            cache.write(key, &thumb(n as u8));
        }
        // Reading the first makes the second the least recently used.
        assert!(cache.read(keys[0]).is_some());
        let fourth = DiskKey::of("fourth");
        cache.write(fourth, &thumb(9));
        assert!(cache.read(keys[1]).is_none());
        assert!(!folder.join(keys[1].name()).exists());
        assert!(cache.read(keys[0]).is_some() && cache.read(fourth).is_some());
        // A new cache over the folder finds the files and deletes leftovers of a write.
        fs::write(folder.join("0000000000000001.part"), b"half").unwrap();
        let again = DiskCache::new(folder.clone(), size * 3);
        assert!(again.read(fourth).is_some());
        assert!(!folder.join("0000000000000001.part").exists());
        assert!(again.index().total <= size * 3);
        fs::remove_dir_all(&folder).unwrap();
    }
}
