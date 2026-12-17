//! The `Scanner`: the games in the folders of a local source, and what changed since the last
//! scan (`architecture.md` 4.3).
//!
//! Pass 1 walks the folders and compares each file with the fingerprints of the last scan; it
//! opens no file. Pass 2 reads only what is new or changed: the loose files of a folder together
//! (disks group into sets, pictures and texts go to the games beside them), each archive alone,
//! each WHDLoad install as a whole.

mod read;
#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::fs;
use std::io::{self, ErrorKind};
use std::mem;
use std::time::UNIX_EPOCH;

use arl_formats::{Listing, RomTable, SystemDiskRecogniser};
use arl_model::{
    Fingerprint, RelPath, RomFound, ScanUpdate, ScannedGame, SourceFailure, Timestamp,
};
use arl_net::Cancelled;
use arl_store::catalog::StickCatalog;
use arl_store::db::FileCheck;
use arl_store::pegasus::PegasusFile;
use arl_store::safe_file::SafeFile;

use crate::sync::{ScanEnd, ScanOrder};
use crate::{Stage, Task, TaskContext};

/// Passes 1 and 2 of the scan of a local source (Command), made from its `ScanOrder`.
pub struct Scanner {
    order: ScanOrder,
    /// Tells the ROM files found.
    roms: RomTable,
}

/// A folder as the walk found it.
struct Folder {
    path: RelPath,
    /// The files directly in it; of a WHDLoad install all files below it.
    files: Vec<Fingerprint>,
    /// For a WHDLoad install (a folder with a slave in it): the install as one file, with the
    /// size of all its files and the latest time, as its package names it.
    install: Option<Fingerprint>,
}

/// What pass 2 reads.
enum Part<'a> {
    /// The files of a folder that are not archives, recognised together.
    Loose(&'a Folder),
    Archive(&'a Folder, &'a Fingerprint),
    Install(&'a Folder),
}

/// Why a scan stops before its end.
enum Halt {
    Cancelled,
    Failed(SourceFailure),
}

impl From<Cancelled> for Halt {
    fn from(_: Cancelled) -> Halt {
        Halt::Cancelled
    }
}

/// Updates on their way to the main thread: found games in batches, each followed by the
/// fingerprints of the files read for them, so a file counts as seen only once its games are in.
struct Batch<'a> {
    ctx: &'a TaskContext<ScanUpdate>,
    found: Vec<ScannedGame>,
    prints: Vec<Fingerprint>,
    roms: Vec<RomFound>,
}

impl Scanner {
    pub fn new(order: ScanOrder) -> Scanner {
        Scanner {
            order,
            roms: RomTable::standard(),
        }
    }

    /// Archives are read alone: their games do not depend on the files beside them.
    fn is_archive(name: &str) -> bool {
        let extension = name.rsplit_once('.').map_or("", |(_, extension)| extension);
        ["zip", "rp9", "7z", "lha", "lzh"]
            .iter()
            .any(|archive| extension.eq_ignore_ascii_case(archive))
    }

    fn scan(&self, ctx: &TaskContext<ScanUpdate>) -> Result<(), Halt> {
        let folders = self.walk(ctx)?;
        let known = &self.order.known;
        let mut seen = HashSet::new();
        for folder in &folders {
            match &folder.install {
                Some(install) => {
                    seen.insert(&install.path);
                }
                None => seen.extend(folder.files.iter().map(|file| &file.path)),
            }
        }
        let gone: Vec<RelPath> = known
            .paths()
            .filter(|path| !seen.contains(path))
            .cloned()
            .collect();
        // A vanished disk changes the set it belonged to.
        let thinned: HashSet<RelPath> = gone
            .iter()
            .filter(|path| !Scanner::is_archive(path.name()))
            .map(RelPath::parent)
            .collect();

        let mut parts = Vec::new();
        for folder in &folders {
            if let Some(install) = &folder.install {
                if known.check(install) != FileCheck::Unchanged {
                    parts.push((Part::Install(folder), vec![install.clone()]));
                }
                continue;
            }
            // A file whose time moved by a time zone is read again: no hash here tells it.
            let (archives, loose): (Vec<&Fingerprint>, Vec<&Fingerprint>) = folder
                .files
                .iter()
                .filter(|file| known.check(file) != FileCheck::Unchanged)
                .partition(|file| Scanner::is_archive(file.path.name()));
            if !loose.is_empty() || thinned.contains(&folder.path) {
                parts.push((Part::Loose(folder), loose.into_iter().cloned().collect()));
            }
            parts.extend(
                archives
                    .into_iter()
                    .map(|file| (Part::Archive(folder, file), vec![file.clone()])),
            );
        }

        log::debug!(
            "scan of {:?}: {} folders, {} parts to read, {} files gone",
            self.order.source,
            folders.len(),
            parts.len(),
            gone.len()
        );
        // Before the games found again, so a set that lost a disk is not taken for the new one.
        if !gone.is_empty() {
            ctx.send(ScanUpdate::Gone(gone));
        }
        // Progress counts the files read; a folder read again for a vanished disk counts as one.
        let files = |prints: &[Fingerprint]| prints.len().max(1) as u64;
        let total: u64 = parts.iter().map(|(_, prints)| files(prints)).sum();
        let mut batch = Batch {
            ctx,
            found: Vec::new(),
            prints: Vec::new(),
            roms: Vec::new(),
        };
        let mut done = 0;
        for (part, prints) in parts {
            ctx.checkpoint()?;
            ctx.set_stage(Stage::Reading {
                done: done as u32 + 1,
                total: total as u32,
            });
            ctx.progress(done, Some(total));
            done += files(&prints);
            let games = match part {
                Part::Loose(folder) => self.read_loose(folder, &mut batch, ctx)?,
                Part::Archive(folder, file) => match self.entry(file, true) {
                    Some(entry) if entry.file_type.is_container() => {
                        self.read_container(entry, &folder.path, &mut batch, ctx)?
                    }
                    _ => Vec::new(),
                },
                // The files below an install are its data: only those directly in it are read.
                Part::Install(folder) => {
                    let entries = folder
                        .files
                        .iter()
                        .filter_map(|file| self.entry(file, file.path.parent() == folder.path))
                        .collect();
                    let listing = Listing {
                        folder: folder.path.clone(),
                        container: None,
                        entries,
                    };
                    listing.games()
                }
            };
            batch.add(games);
            batch.prints.extend(prints);
        }
        batch.flush();
        ctx.progress(total, Some(total));
        Ok(())
    }

    /// Pass 1: the folders below the order's folders, with their files; no file is opened. A
    /// missing folder is empty; one that cannot be read fails the scan.
    fn walk(&self, ctx: &TaskContext<ScanUpdate>) -> Result<Vec<Folder>, Halt> {
        let root = &self.order.root;
        let mut folders = Vec::new();
        let mut visited = HashSet::new();
        let mut listed = 0;
        for start in &self.order.folders {
            let names: Option<Vec<&str>> = match start.strip_prefix(root) {
                Ok(below) => below
                    .components()
                    .map(|part| part.as_os_str().to_str())
                    .collect(),
                Err(_) => None,
            };
            let Some(names) = names else {
                log::warn!("{} is not a folder of {}", start.display(), root.display());
                continue;
            };
            let mut stack = vec![RelPath::new(&names.join("/"))];
            while let Some(path) = stack.pop() {
                ctx.checkpoint()?;
                if !visited.insert(path.clone()) {
                    continue;
                }
                let (mut files, mut below) = self.children(&path)?;
                listed += files.len() as u32;
                ctx.set_stage(Stage::Listing { files: listed });
                let slave = |file: &Fingerprint| {
                    let name = file.path.name();
                    name.rsplit_once('.')
                        .is_some_and(|(_, extension)| extension.eq_ignore_ascii_case("slave"))
                };
                if !files.iter().any(slave) {
                    // Reversed, so the stack gives them in name order.
                    stack.extend(below.into_iter().rev());
                    folders.push(Folder {
                        path,
                        files,
                        install: None,
                    });
                    continue;
                }
                // A WHDLoad install is read as one: its subfolders hold its data.
                while let Some(folder) = below.pop() {
                    ctx.checkpoint()?;
                    let (more, deeper) = self.children(&folder)?;
                    listed += more.len() as u32;
                    visited.insert(folder);
                    files.extend(more);
                    below.extend(deeper);
                }
                let install = Fingerprint {
                    path: path.clone(),
                    size: files.iter().map(|file| file.size).sum(),
                    mtime: files
                        .iter()
                        .map(|file| file.mtime)
                        .max()
                        .unwrap_or(Timestamp(0)),
                };
                folders.push(Folder {
                    path,
                    files,
                    install: Some(install),
                });
            }
        }
        Ok(folders)
    }

    /// The files and the subfolders of a folder by name, without what a scan passes by: hidden
    /// names (`.arl/`, `._*` files, the folders macOS and Linux leave), the system folders of
    /// Windows, the launcher's temporary and Pegasus files and its stick catalog, system disks
    /// (which so leave a library that listed them), symbolic links.
    fn children(&self, folder: &RelPath) -> Result<(Vec<Fingerprint>, Vec<RelPath>), Halt> {
        const SYSTEM: [&str; 4] = [
            "System Volume Information",
            "$RECYCLE.BIN",
            "RECYCLER",
            "lost+found",
        ];
        let place = self.order.root.join(folder.as_str());
        let unreadable = |error: io::Error| {
            let text = format!("{}: {error}", place.display());
            Halt::Failed(SourceFailure::Unreadable(text.into()))
        };
        let entries = match fs::read_dir(&place) {
            Ok(entries) => entries,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Default::default()),
            Err(error) => return Err(unreadable(error)),
        };
        let mut children = Vec::new();
        for entry in entries {
            let entry = entry.map_err(unreadable)?;
            let Ok(name) = entry.file_name().into_string() else {
                log::warn!("skipped a name that is not UTF-8 in {}", place.display());
                continue;
            };
            if name.starts_with('.')
                || name.ends_with(SafeFile::TEMP_SUFFIX)
                || name.eq_ignore_ascii_case(PegasusFile::NAME)
                || SystemDiskRecogniser::is_system(&name)
                || SYSTEM
                    .iter()
                    .any(|system| name.eq_ignore_ascii_case(system))
            {
                continue;
            }
            // Not through links: a link is neither a file nor a folder here.
            match entry.metadata() {
                Ok(metadata) => children.push((name, metadata)),
                // Deleted since the folder was read.
                Err(error) if error.kind() == ErrorKind::NotFound => {}
                Err(error) => return Err(unreadable(error)),
            }
        }
        children.sort_by(|a, b| a.0.cmp(&b.0));
        let catalog = RelPath::new(StickCatalog::FOLDER);
        let (mut files, mut folders) = (Vec::new(), Vec::new());
        for (name, metadata) in children {
            let path = RelPath::new(&format!("{}/{name}", folder.as_str()));
            if metadata.is_dir() {
                if path != catalog {
                    folders.push(path);
                }
            } else if metadata.is_file() {
                let mtime = metadata
                    .modified()
                    .ok()
                    .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                    .map_or(0, |since| since.as_secs() as i64);
                files.push(Fingerprint {
                    path,
                    size: metadata.len(),
                    mtime: Timestamp(mtime),
                });
            }
        }
        Ok((files, folders))
    }
}

impl Task for Scanner {
    type Update = ScanUpdate;
    type Done = ScanEnd;

    fn run(self: Box<Self>, ctx: &TaskContext<ScanUpdate>) -> ScanEnd {
        match self.scan(ctx) {
            Ok(()) | Err(Halt::Cancelled) => Ok(()),
            Err(Halt::Failed(failure)) => Err(failure),
        }
    }
}

impl Batch<'_> {
    const SIZE: usize = 50;

    fn add(&mut self, games: Vec<ScannedGame>) {
        self.found.extend(games);
        if self.found.len() >= Batch::SIZE {
            self.flush();
        }
    }

    fn flush(&mut self) {
        let mut found = mem::take(&mut self.found);
        while !found.is_empty() {
            let rest = found.split_off(found.len().min(Batch::SIZE));
            self.ctx
                .send(ScanUpdate::Found(mem::replace(&mut found, rest)));
        }
        if !self.prints.is_empty() {
            self.ctx
                .send(ScanUpdate::Fingerprints(mem::take(&mut self.prints)));
        }
        if !self.roms.is_empty() {
            self.ctx.send(ScanUpdate::Roms(mem::take(&mut self.roms)));
        }
    }
}
