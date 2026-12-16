//! `Unpack`: puts the files Amiberry cannot open where they lie into the extraction cache.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use arl_emulator::StartFailure;
use arl_formats::{ByteSource, ContainerError, Containers, CueSheet, Limits};

use super::{ExtractionCache, LaunchOutcome};
use crate::{Task, TaskContext};

/// One file of a start that goes into the extraction cache.
#[derive(Clone, Debug)]
pub(super) struct Piece {
    /// The file on the source.
    pub file: PathBuf,
    /// The members to open, outermost first; none for a file that only needs another name.
    pub inner: Vec<String>,
    pub size: u64,
    pub target: PathBuf,
    /// Floppy images are write-protected: what a game writes goes to Amiberry's save images.
    pub read_only: bool,
    /// A cue sheet brings the track files it names.
    pub tracks: bool,
    /// A WHDLoad install: the members below the folder `inner` names, or all members of `file`
    /// for an install at its root, go into the folder `target`.
    pub folder: bool,
}

/// Unpacks the pieces of one start into the cache entry `key`, or finds them there.
pub(super) struct Unpack {
    pub cache: Arc<ExtractionCache>,
    pub key: String,
    pub pieces: Vec<Piece>,
}

/// Why unpacking stopped.
#[derive(Debug)]
pub(super) enum UnpackError {
    /// A container or a member could not be read.
    Read(ContainerError),
    /// The cache could not be written.
    Write(io::Error),
    Cancelled,
}

impl UnpackError {
    pub fn outcome(self) -> LaunchOutcome {
        let (reason, log) = match self {
            UnpackError::Read(error) => (StartFailure::MediaUnreadable, vec![error.to_string()]),
            UnpackError::Write(error) => (StartFailure::NotLaunched(error.to_string()), Vec::new()),
            UnpackError::Cancelled => return LaunchOutcome::Cancelled,
        };
        LaunchOutcome::DidNotStart {
            reason,
            log: Rc::from(log),
        }
    }
}

impl From<ContainerError> for UnpackError {
    fn from(error: ContainerError) -> Self {
        UnpackError::Read(error)
    }
}

/// Bytes copied so far, for the progress.
struct Copied {
    done: u64,
    total: u64,
    percent: u64,
}

impl Task for Unpack {
    /// Progress 0–1.
    type Update = f32;
    type Done = Result<(), UnpackError>;

    fn run(self: Box<Self>, ctx: &TaskContext<f32>) -> Result<(), UnpackError> {
        let cache = &self.cache;
        if cache.contains(&self.key) {
            if let Err(error) = cache.mark_used(&self.key) {
                log::warn!("cannot mark {} as used: {error}", self.key);
            }
            return Ok(());
        }
        let folder = cache.folder(&self.key);
        let mut copied = Copied {
            done: 0,
            total: self
                .pieces
                .iter()
                .filter(|piece| piece.unpacks())
                .map(|piece| piece.size)
                .sum(),
            percent: 0,
        };
        cache.make_room(copied.total);
        // Left by an unpacking that ended with the program.
        let _ = fs::remove_dir_all(&folder);
        // A member larger than the whole cache is not inflated into memory.
        let limits = Limits {
            entry_size: cache.limit(),
            ..Limits::default()
        };
        let unpacked = self
            .pieces
            .iter()
            .try_for_each(|piece| piece.unpack(&limits, ctx, &mut copied))
            .and_then(|()| {
                cache
                    .add(&self.key, copied.done)
                    .map_err(UnpackError::Write)
            });
        if unpacked.is_err() {
            let _ = fs::remove_dir_all(&folder);
        }
        unpacked
    }
}

impl Piece {
    /// A piece without members, and not a folder, is only linked.
    pub fn unpacks(&self) -> bool {
        self.folder || !self.inner.is_empty()
    }

    fn unpack(
        &self,
        limits: &Limits,
        ctx: &TaskContext<f32>,
        copied: &mut Copied,
    ) -> Result<(), UnpackError> {
        let folder = self.target.parent().unwrap_or(&self.target);
        fs::create_dir_all(folder).map_err(UnpackError::Write)?;
        let (outer, last) = match self.inner.split_last() {
            Some((last, outer)) => (outer, Some(last)),
            None => (&[][..], None),
        };
        if self.folder {
            let mut container = Containers::open_path(&self.file, outer, limits)?;
            let prefix = last.map_or(String::new(), |last| format!("{last}/"));
            for entry in container.entries()? {
                let Some(name) = entry.name.strip_prefix(&prefix) else {
                    continue;
                };
                // Member names are safe: none leads out of the folder.
                let target = self.target.join(name);
                if entry.is_folder {
                    fs::create_dir_all(&target).map_err(UnpackError::Write)?;
                    continue;
                }
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent).map_err(UnpackError::Write)?;
                }
                copied.copy(container.open(&entry)?, &target, ctx)?;
            }
            return Ok(());
        }
        let Some(last) = last else {
            return super::link(&self.file, &self.target)
                .or_else(|_| fs::copy(&self.file, &self.target).map(drop))
                .map_err(UnpackError::Write);
        };
        let mut container = Containers::open_path(&self.file, outer, limits)?;
        let entry = container.entry(last)?;
        copied.copy(container.open(&entry)?, &self.target, ctx)?;
        if self.tracks {
            const CUE_LIMIT: usize = 1 << 16;
            // File names in a cue sheet are relative to its folder.
            let parent = last.rsplit_once('/').map_or("", |(parent, _)| parent);
            for file in CueSheet::parse(&container.read(&entry, CUE_LIMIT)?).files {
                let name = file.name.replace('\\', "/");
                let member = match parent {
                    "" => name.clone(),
                    parent => format!("{parent}/{name}"),
                };
                // Only names found in the container are written, so none leads out of the folder.
                let track = container.entry(&member)?;
                copied.total += track.size;
                copied.copy(container.open(&track)?, &folder.join(&name), ctx)?;
            }
        }
        if self.read_only {
            let mut permissions = fs::metadata(&self.target)
                .map_err(UnpackError::Write)?
                .permissions();
            permissions.set_readonly(true);
            fs::set_permissions(&self.target, permissions).map_err(UnpackError::Write)?;
        }
        Ok(())
    }
}

impl Copied {
    /// Copies a member to a file; stops at a cancel.
    fn copy(
        &mut self,
        mut member: Box<dyn ByteSource>,
        target: &Path,
        ctx: &TaskContext<f32>,
    ) -> Result<(), UnpackError> {
        const CHUNK: usize = 1 << 20;
        let mut file = File::create(target).map_err(UnpackError::Write)?;
        let mut buffer = vec![0; CHUNK];
        loop {
            ctx.checkpoint().map_err(|_| UnpackError::Cancelled)?;
            let read = member.read(&mut buffer).map_err(ContainerError::from)?;
            if read == 0 {
                return Ok(());
            }
            file.write_all(&buffer[..read])
                .map_err(UnpackError::Write)?;
            self.done += read as u64;
            // A member may be larger than the scanner recorded.
            let total = self.total.max(self.done).max(1);
            let percent = self.done * 100 / total;
            if percent > self.percent {
                self.percent = percent;
                ctx.send(self.done as f32 / total as f32);
            }
        }
    }
}
