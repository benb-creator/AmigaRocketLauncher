//! `ExtractionCache`: files unpacked for the emulator, kept on the device.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;

use arl_model::FileRef;

/// `<cache>/extract/<key>/`: what Amiberry cannot open where it lies, unpacked once per start and
/// kept for the next. Above the limit the least recently used entries go, never one a launch holds.
///
/// Shared by the main thread and the tasks of a launch; the file work runs on the tasks.
pub struct ExtractionCache {
    root: PathBuf,
    limit: u64,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    /// Complete entries and their sizes, least recently used first.
    entries: Vec<(String, u64)>,
    /// Keys a launch holds: being unpacked, or in use by the emulator.
    held: HashSet<String>,
}

impl ExtractionCache {
    /// Written when an entry is complete; its modification time is the entry's last use.
    const MARKER: &'static str = "complete";

    pub fn new(root: PathBuf, limit: u64) -> ExtractionCache {
        ExtractionCache {
            root,
            limit,
            state: Mutex::new(State::default()),
        }
    }

    /// The folder of all entries.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The bytes the entries may take together.
    pub fn limit(&self) -> u64 {
        self.limit
    }

    /// The bytes the complete entries take.
    pub fn size(&self) -> u64 {
        self.state().entries.iter().map(|(_, size)| size).sum()
    }

    /// The key of the files of one start: 16 hex digits of FNV-1a over source, path, members, size
    /// and time of each, so that a changed file is unpacked again.
    pub fn key(files: &[&FileRef]) -> String {
        let text = serde_json::to_vec(files).unwrap_or_default();
        let hash = text.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, &byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
        });
        format!("{hash:016x}")
    }

    /// The folder of an entry.
    pub fn folder(&self, key: &str) -> PathBuf {
        self.root.join(key)
    }

    /// True if the entry is complete.
    pub fn contains(&self, key: &str) -> bool {
        self.state().entries.iter().any(|(other, _)| other == key)
    }

    /// Keeps the entry from being removed until `release`, and counts it as used now.
    pub fn hold(&self, key: &str) {
        let mut state = self.state();
        state.held.insert(key.to_string());
        if let Some(at) = state.entries.iter().position(|(other, _)| other == key) {
            let entry = state.entries.remove(at);
            state.entries.push(entry);
        }
    }

    pub fn release(&self, key: &str) {
        self.state().held.remove(key);
    }

    /// The entry's files are all there: `size` bytes.
    pub fn add(&self, key: &str, size: u64) -> io::Result<()> {
        self.mark_used(key)?;
        let mut state = self.state();
        state.entries.retain(|(other, _)| other != key);
        state.entries.push((key.to_string(), size));
        Ok(())
    }

    /// Records the use of a complete entry for the order after a restart.
    pub fn mark_used(&self, key: &str) -> io::Result<()> {
        File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.folder(key).join(Self::MARKER))?
            .set_modified(SystemTime::now())
    }

    /// Reads the entries on disk in the order of their last use, removes what an unpacking left
    /// unfinished, then cleans down to the limit. Runs once at the start.
    pub fn load(&self) {
        let Ok(folders) = fs::read_dir(&self.root) else {
            return;
        };
        let mut found = Vec::new();
        let mut state = self.state();
        for folder in folders.flatten() {
            let key = folder.file_name().to_string_lossy().into_owned();
            if state.held.contains(&key) || state.entries.iter().any(|(other, _)| *other == key) {
                continue;
            }
            let path = folder.path();
            match fs::metadata(path.join(Self::MARKER)).and_then(|marker| marker.modified()) {
                Ok(used) => found.push((used, key, Self::size_of(&path))),
                // The program ended while unpacking.
                Err(_) => {
                    if let Err(error) =
                        fs::remove_dir_all(&path).or_else(|_| fs::remove_file(&path))
                    {
                        log::warn!("cannot remove {}: {error}", path.display());
                    }
                }
            }
        }
        found.sort();
        // Entries a launch added before this ran were used later.
        state
            .entries
            .splice(0..0, found.into_iter().map(|(_, key, size)| (key, size)));
        drop(state);
        self.make_room(0);
    }

    /// Removes the least recently used entries that no launch holds, until `needed` more bytes
    /// fit in the limit (or nothing more can go).
    pub fn make_room(&self, needed: u64) {
        let mut state = self.state();
        let State { entries, held } = &mut *state;
        let mut size: u64 = entries.iter().map(|(_, size)| size).sum();
        let mut at = 0;
        while size + needed > self.limit && at < entries.len() {
            if held.contains(&entries[at].0) {
                at += 1;
                continue;
            }
            let (key, bytes) = entries.remove(at);
            size -= bytes;
            let folder = self.folder(&key);
            if let Err(error) = fs::remove_dir_all(&folder) {
                log::warn!("cannot remove {}: {error}", folder.display());
            }
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The bytes of the files below a folder; links count as themselves.
    fn size_of(folder: &Path) -> u64 {
        fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| match entry.file_type() {
                Ok(kind) if kind.is_dir() => Self::size_of(&entry.path()),
                _ => entry.metadata().map_or(0, |metadata| metadata.len()),
            })
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use arl_model::{RelPath, SourceId, StickId, Timestamp};

    use super::*;
    use crate::context::TestHome;

    fn entry(cache: &ExtractionCache, key: &str, size: usize) {
        let folder = cache.folder(key).join("0");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("file"), vec![0; size]).unwrap();
        cache.add(key, size as u64).unwrap();
    }

    fn keys(cache: &ExtractionCache) -> Vec<String> {
        cache
            .state()
            .entries
            .iter()
            .map(|(key, _)| key.clone())
            .collect()
    }

    #[test]
    fn least_recently_used_go_first_and_held_ones_stay() {
        let home = TestHome::new("launch-cache-limit");
        let cache = ExtractionCache::new(home.path().join("extract"), 1000);
        entry(&cache, "a", 400);
        entry(&cache, "b", 400);
        entry(&cache, "c", 100);
        assert_eq!(cache.size(), 900);
        cache.make_room(0);
        assert_eq!(keys(&cache), ["a", "b", "c"]);

        // Used again: the oldest is now b.
        cache.hold("a");
        cache.release("a");
        cache.make_room(300);
        assert_eq!(keys(&cache), ["c", "a"]);
        assert!(!cache.folder("b").exists());

        // A held entry stays even when the cache is over its limit.
        cache.hold("c");
        entry(&cache, "d", 950);
        cache.make_room(0);
        assert_eq!(keys(&cache), ["c"]);
        assert!(cache.folder("c").exists() && !cache.folder("d").exists());
        cache.release("c");
        cache.make_room(1000);
        assert_eq!(cache.size(), 0);
    }

    #[test]
    fn the_order_survives_a_restart_and_unfinished_entries_go() {
        let home = TestHome::new("launch-cache-load");
        let root = home.path().join("extract");
        let cache = ExtractionCache::new(root.clone(), 1000);
        for (key, age) in [("old", 300), ("new", 100), ("mid", 200)] {
            entry(&cache, key, 300);
            let marker = File::options()
                .write(true)
                .open(cache.folder(key).join(ExtractionCache::MARKER))
                .unwrap();
            marker
                .set_modified(SystemTime::now() - Duration::from_secs(age))
                .unwrap();
        }
        fs::create_dir_all(root.join("unfinished/0")).unwrap();
        fs::write(root.join("unfinished/0/file"), b"partial").unwrap();

        let restarted = ExtractionCache::new(root.clone(), 700);
        restarted.load();
        assert_eq!(keys(&restarted), ["mid", "new"]);
        assert_eq!(restarted.size(), 600);
        assert!(!root.join("unfinished").exists() && !root.join("old").exists());
    }

    #[test]
    fn key_follows_the_files() {
        let file = FileRef {
            source: SourceId::Stick(StickId([7; 16])),
            path: RelPath::new("Games/Agony.zip"),
            inner: vec!["Agony.lha".to_string()],
            size: 100,
            mtime: Timestamp(1),
        };
        let key = ExtractionCache::key(&[&file]);
        assert_eq!(key.len(), 16);
        assert_eq!(key, ExtractionCache::key(&[&file.clone()]));
        let changed = FileRef {
            mtime: Timestamp(2),
            ..file.clone()
        };
        assert_ne!(key, ExtractionCache::key(&[&changed]));
    }
}
