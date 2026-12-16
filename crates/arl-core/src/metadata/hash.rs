//! The hash job (pass 3 of a scan): SHA-1, CRC-32 and MD5 of the disk images and of the WHDLoad
//! archives or slaves of local copies, for matching by hash. The first SHA-1 of each file goes into
//! the Pegasus file (`x-arl-sha1`), so a disk a game saves to keeps the hash it had before.

use std::path::PathBuf;
use std::sync::Arc;

use arl_formats::{Checksums, Limits};
use arl_model::{FileRef, Hashes, Media, RelPath, VariantId, WhdloadPacking};
use arl_store::pegasus::PegasusFiles;

use super::pegasus::{CopyBlock, Entries};
use crate::{Task, TaskContext};

/// The files of one copy to hash.
pub(crate) struct HashOrder {
    pub variant: VariantId,
    /// The root of the copy's source.
    pub root: PathBuf,
    /// The stored media, with the hashes known so far.
    pub media: Media,
    /// The copy's Pegasus block, on a writable source.
    pub block: Option<CopyBlock>,
}

/// The hashes of one copy, or its id when its files could not be read.
pub(crate) type Hashed = Result<HashedCopy, VariantId>;

pub(crate) struct HashedCopy {
    pub variant: VariantId,
    /// The media with the hashes in it.
    pub media: Media,
    /// The hashes of files that are not inside an archive, for the source's file table.
    pub files: Vec<(RelPath, Hashes)>,
}

/// Hashes the copies one after the other; the new hashes go into their Pegasus files.
pub(crate) struct HashTask(pub Vec<HashOrder>, pub Arc<PegasusFiles>);

impl Task for HashTask {
    type Update = Hashed;
    type Done = ();

    fn run(self: Box<Self>, ctx: &TaskContext<Hashed>) {
        let HashTask(orders, pegasus) = *self;
        let total = orders.len() as u64;
        for (done, order) in orders.into_iter().enumerate() {
            if ctx.checkpoint().is_err() {
                return;
            }
            ctx.progress(done as u64, Some(total));
            let variant = order.variant;
            match order.hash(ctx, &pegasus) {
                Some(hashed) => ctx.send(Ok(hashed)),
                // Cancelled: the copy is hashed next time.
                None if ctx.checkpoint().is_err() => return,
                None => ctx.send(Err(variant)),
            }
        }
    }
}

impl HashOrder {
    fn hash(self, ctx: &TaskContext<Hashed>, pegasus: &PegasusFiles) -> Option<HashedCopy> {
        let HashOrder {
            variant,
            root,
            mut media,
            block,
        } = self;
        let stored = block
            .as_ref()
            .and_then(CopyBlock::read)
            .map(|group| group.hashes())
            .unwrap_or_default();
        let folder = block.as_ref().map(|block| block.folder.clone());
        let proceed = || ctx.checkpoint().is_ok();
        let limits = Limits::default();
        let (mut files, mut lines) = (Vec::new(), Vec::new());
        // Each file with the hashes to fill and the member to read: a WHDLoad install in a folder
        // is known by its slave.
        let mut targets: Vec<(&FileRef, Option<&str>, &mut Hashes)> = Vec::new();
        match &mut media {
            Media::Floppies(set) => {
                for disk in set.disks.iter_mut().chain(&mut set.save_disks) {
                    targets.push((&disk.file, None, &mut disk.hashes));
                }
            }
            Media::Whdload(package) => {
                let slave = package.slaves.first().map(|slave| slave.name.as_str());
                let slave = match package.packed {
                    WhdloadPacking::Folder if package.file.inner.is_empty() => Some(slave?),
                    WhdloadPacking::Folder => return None,
                    WhdloadPacking::Lha | WhdloadPacking::Lzx => None,
                };
                targets.push((&package.file, slave, &mut package.hashes));
            }
            Media::Cd(_) | Media::HardFile(_) => return None,
        }
        for (file, slave, hashes) in targets {
            let mut path = root.join(file.path.as_str());
            path.extend(slave);
            let computed = Checksums::of_file(&path, &file.inner, &limits, &proceed)
                .inspect_err(|error| log::info!("{} is not hashed: {error}", path.display()))
                .ok()?;
            // The name in `x-arl-sha1`: relative to the Pegasus file, members after the archive.
            let mut name = folder
                .as_ref()
                .and_then(|folder| path.strip_prefix(folder).ok())
                .map_or_else(
                    || file.path.as_str().to_string(),
                    |name| name.to_string_lossy().replace('\\', "/"),
                );
            for member in &file.inner {
                name = format!("{name}/{member}");
            }
            let original = stored
                .iter()
                .find(|(known, _)| known.eq_ignore_ascii_case(&name))
                .map(|(_, sha1)| *sha1);
            *hashes = Hashes {
                sha1: original.or(computed.sha1),
                ..computed
            };
            if file.inner.is_empty() && slave.is_none() {
                files.push((file.path.clone(), computed));
            }
            if let (None, Some(sha1)) = (original, computed.sha1) {
                lines.push((name, sha1));
            }
        }
        if let Some(block) = block.filter(|_| !lines.is_empty()) {
            block.update(pegasus, |group| Entries::add_hashes(group, &lines));
        }
        Some(HashedCopy {
            variant,
            media,
            files,
        })
    }
}
