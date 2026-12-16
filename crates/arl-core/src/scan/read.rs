//! Pass 2: listings of what the walk found new or changed, the containers in them, the pictures
//! and texts taken out of archives, the ROM files.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;
use std::time::UNIX_EPOCH;

use arl_formats::{
    Container, ContainerEntry, ContainerError, Containers, CueSheet, FileSource, FileType, Limits,
    Listing, ListingEntry, RomImage,
};
use arl_model::{
    CdFormat, FileRef, Fingerprint, Media, RelPath, RomFound, ScanUpdate, ScannedGame, SourceId,
    Timestamp,
};
use arl_net::WorkContext;
use arl_store::safe_file::SafeFile;

use super::{Batch, Folder, Halt, Scanner};
use crate::TaskContext;

impl Scanner {
    /// The loose files of a folder: disks group into sets, pictures and texts go to the games
    /// beside them, ISO images that no cue sheet names are listed as containers, ROM files are
    /// told.
    pub(super) fn read_loose(
        &self,
        folder: &Folder,
        batch: &mut Batch,
        ctx: &TaskContext<ScanUpdate>,
    ) -> Result<Vec<ScannedGame>, Halt> {
        let mut entries = Vec::new();
        for file in &folder.files {
            if !Scanner::is_archive(file.path.name()) {
                ctx.checkpoint()?;
                entries.extend(self.entry(file, true));
            }
        }
        let listing = Listing {
            folder: folder.path.clone(),
            container: None,
            entries,
        };
        let mut games = listing.games();
        let tracks = Scanner::tracks(&listing, &games);
        for entry in &listing.entries {
            if entry.file_type == FileType::Rom {
                batch.roms.extend(self.rom(folder, entry));
            } else if Scanner::opens(entry)
                && !tracks.contains(&listing.place(&entry.file).to_lowercase())
            {
                games.extend(self.read_container(entry.clone(), &folder.path, batch, ctx)?);
            }
        }
        Ok(games)
    }

    /// A file of the source as an entry of a listing. With `head` its type comes from its first
    /// bytes, and more of them for a large file of unknown type (a CD image); else it is
    /// `Unknown`. None if it cannot be read.
    pub(super) fn entry(&self, file: &Fingerprint, head: bool) -> Option<ListingEntry> {
        let name = file.path.name();
        let mut bytes = Vec::new();
        let mut file_type = FileType::Unknown;
        if head {
            let path = self.order.root.join(file.path.as_str());
            let read = File::open(&path).and_then(|mut opened| {
                (&mut opened)
                    .take(FileType::HEAD as u64)
                    .read_to_end(&mut bytes)?;
                file_type = FileType::detect(&bytes, name, file.size);
                if file_type == FileType::Unknown && file.size >= FileType::CD_HEAD as u64 {
                    let more = FileType::CD_HEAD - bytes.len();
                    opened.take(more as u64).read_to_end(&mut bytes)?;
                    file_type = FileType::detect(&bytes, name, file.size);
                }
                Ok(())
            });
            if let Err(error) = read {
                log::warn!("{} cannot be read: {error}", path.display());
                return None;
            }
        }
        Some(ListingEntry {
            file: FileRef {
                source: self.order.source.clone(),
                path: file.path.clone(),
                inner: Vec::new(),
                size: file.size,
                mtime: file.mtime,
            },
            file_type,
            head: bytes.into(),
        })
    }

    /// The games of an archive or ISO image of the source, with the containers in it. One that
    /// cannot be opened is logged and has none.
    pub(super) fn read_container(
        &self,
        outer: ListingEntry,
        folder: &RelPath,
        batch: &mut Batch,
        ctx: &TaskContext<ScanUpdate>,
    ) -> Result<Vec<ScannedGame>, Halt> {
        let path = self.order.root.join(outer.file.path.as_str());
        let opened = FileSource::open(&path)
            .map_err(ContainerError::from)
            .and_then(|source| {
                let mut container =
                    Containers::open(outer.file_type, Box::new(source), &Limits::default())?;
                let listing = Listing::read(container.as_mut(), folder.clone(), outer)?;
                Ok((container, listing))
            });
        match opened {
            Ok((mut container, listing)) => {
                self.container_games(container.as_mut(), listing, batch, ctx)
            }
            Err(error) => {
                log::warn!("{}: {error}", path.display());
                Ok(Vec::new())
            }
        }
    }

    /// The games of a listed container and of the containers in it that no game of it takes. A
    /// container with several games, also in containers in it, is a folder of them. Pictures and
    /// texts of its games are copied out of it.
    fn container_games(
        &self,
        container: &mut dyn Container,
        listing: Listing,
        batch: &mut Batch,
        ctx: &TaskContext<ScanUpdate>,
    ) -> Result<Vec<ScannedGame>, Halt> {
        let mut games = listing.games();
        let own = games.len();
        let tracks = Scanner::tracks(&listing, &games);
        let nested: Vec<&ListingEntry> = listing
            .entries
            .iter()
            .filter(|entry| {
                Scanner::opens(entry)
                    && !tracks.contains(&listing.place(&entry.file).to_lowercase())
                    && !games.iter().any(|game| {
                        let files = game.media.files();
                        files.iter().any(|file| Scanner::covers(file, &entry.file))
                    })
            })
            .collect();
        let copies = games.iter().any(|game| {
            let images = game.images.iter().map(|(_, file)| file);
            let texts = game.texts.iter().map(|(_, file)| file);
            images.chain(texts).any(|file| !file.inner.is_empty())
        });
        let mut members = Vec::new();
        if copies || !nested.is_empty() {
            match container.entries() {
                Ok(entries) => members = entries,
                Err(error) => log::warn!("{}: {error}", listing.folder.as_str()),
            }
        }

        for entry in nested {
            ctx.checkpoint()?;
            let Some(member) = members
                .iter()
                .find(|member| entry.file.inner.last() == Some(&member.name))
            else {
                continue;
            };
            let opened = container
                .open_container(member, entry.file_type)
                .and_then(|mut inner| {
                    let folder = listing.folder_of(&entry.file);
                    let listing = Listing::read(inner.as_mut(), folder, entry.clone())?;
                    Ok((inner, listing))
                });
            match opened {
                Ok((mut inner, listing)) => {
                    games.extend(self.container_games(inner.as_mut(), listing, batch, ctx)?)
                }
                Err(error) => {
                    log::warn!("{} in {}: {error}", member.name, entry.file.path.as_str())
                }
            }
        }
        match games.as_mut_slice() {
            // Alone, also from a container inside: shown where the container is.
            [game] => game.folder = listing.folder.clone(),
            [first, _, ..] if own == 1 => first.folder = listing.folder_of(first.media.files()[0]),
            _ => {}
        }

        let cache = ctx.cache_folder();
        for game in &mut games[..own] {
            let mut written = Vec::new();
            let mut copy = |file: &mut FileRef| {
                self.copy(container, &members, file, batch, cache, &mut written)
            };
            game.images.retain_mut(|(_, file)| copy(file));
            game.texts.retain_mut(|(_, file)| copy(file));
            game.written = written;
        }
        Ok(games)
    }

    /// Makes a picture or text inside the container a plain file: copied beside the archive into
    /// `media/<archive name>/` on a writable source (added to `written`), else into the cache, by
    /// its place in the archive. False if it is too large or cannot be copied; a copy of the same
    /// size is kept.
    fn copy(
        &self,
        container: &mut dyn Container,
        members: &[ContainerEntry],
        file: &mut FileRef,
        batch: &mut Batch,
        cache: &Path,
        written: &mut Vec<RelPath>,
    ) -> bool {
        const LARGEST: u64 = 16 << 20;
        let Some(name) = file.inner.last() else {
            return true;
        };
        let Some(member) = members
            .iter()
            .find(|member| member.name == *name && member.size <= LARGEST)
        else {
            return false;
        };
        let archive = file.path.name();
        let stem = archive.rsplit_once('.').map_or(archive, |(stem, _)| stem);
        let inner = file.inner.join("/");
        let beside = RelPath::new(&format!(
            "{}/media/{stem}/{inner}",
            file.path.parent().as_str()
        ));
        let source = match &self.order.source {
            SourceId::Stick(id) => id.to_string(),
            _ => "device".to_string(),
        };
        let cached = cache
            .join("media")
            .join(source)
            .join(file.path.as_str())
            .join(&inner);
        let mut targets = Vec::new();
        if self.order.writable {
            targets.push((self.order.root.join(beside.as_str()), Some(beside)));
        }
        targets.push((cached, None));

        let mut data = None;
        for (target, below_root) in targets {
            let made = match fs::metadata(&target) {
                Ok(metadata) if metadata.len() == member.size => Ok(metadata),
                _ => {
                    if data.is_none() {
                        let mut read = Vec::new();
                        let opened = container
                            .open(member)
                            .and_then(|mut reader| Ok(reader.read_to_end(&mut read)?));
                        if let Err(error) = opened {
                            log::warn!("{inner} in {}: {error}", file.path.as_str());
                            return false;
                        }
                        data = Some(read);
                    }
                    SafeFile::save(&target, data.as_deref().unwrap_or_default())
                        .and_then(|()| Ok(fs::metadata(&target)?))
                }
            };
            let metadata = match made {
                Ok(metadata) => metadata,
                Err(error) => {
                    log::warn!("{}: {error}", target.display());
                    continue;
                }
            };
            let mtime = metadata
                .modified()
                .ok()
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |since| since.as_secs() as i64);
            // A copy on the source is seen by the next scan as it was made; one in the cache is
            // a file of this device.
            let (source, path) = match below_root {
                Some(path) => {
                    batch.prints.push(Fingerprint {
                        path: path.clone(),
                        size: metadata.len(),
                        mtime: Timestamp(mtime),
                    });
                    written.push(path.clone());
                    (self.order.source.clone(), path)
                }
                None => (
                    SourceId::Device,
                    RelPath::new(&target.to_string_lossy().replace('\\', "/")),
                ),
            };
            *file = FileRef {
                source,
                path,
                inner: Vec::new(),
                size: metadata.len(),
                mtime: Timestamp(mtime),
            };
            return true;
        }
        false
    }

    /// The Kickstart ROM in a file of the source, known by the table or its header; an encoded one
    /// is decoded with the `rom.key` of its folder.
    fn rom(&self, folder: &Folder, entry: &ListingEntry) -> Option<RomFound> {
        let path = self.order.root.join(entry.file.path.as_str());
        let content = fs::read(&path)
            .inspect_err(|error| log::warn!("{} cannot be read: {error}", path.display()))
            .ok()?;
        // Amiga Forever's key lies beside the files it encoded.
        let key = folder
            .files
            .iter()
            .find(|file| file.path.name().eq_ignore_ascii_case("rom.key"))
            .filter(|_| content.starts_with(RomImage::ENCODED))
            .and_then(|file| fs::read(self.order.root.join(file.path.as_str())).ok());
        let image = RomImage::new(&content, key.as_deref());
        match image.and_then(|image| Ok((self.roms.identify(&image)?, image.encoded))) {
            Ok((identity, encoded)) => Some(RomFound {
                path,
                identity,
                encoded,
            }),
            Err(error) => {
                log::info!("{}: {error}", path.display());
                None
            }
        }
    }

    /// Whether an entry is listed as a container: an archive, or an ISO image by its name (a
    /// cue sheet's raw track looks like one).
    fn opens(entry: &ListingEntry) -> bool {
        let file = &entry.file;
        let name = file.inner.last().map_or(file.path.name(), |member| {
            member.rsplit('/').next().unwrap_or(member)
        });
        entry.file_type.is_container()
            && (Scanner::is_archive(name) || name.to_lowercase().ends_with(".iso"))
    }

    /// The places in a listing, in lower case, of the files the cue sheets of its games name.
    fn tracks(listing: &Listing, games: &[ScannedGame]) -> HashSet<String> {
        let cues = games.iter().filter_map(|game| match &game.media {
            Media::Cd(cd) if cd.image == CdFormat::Cue => Some(&cd.file),
            _ => None,
        });
        let mut tracks = HashSet::new();
        for cue in cues {
            let Some(entry) = listing.entries.iter().find(|entry| entry.file == *cue) else {
                continue;
            };
            let place = listing.place(cue);
            let folder = place.rsplit_once('/').map_or("", |(folder, _)| folder);
            for file in CueSheet::parse(&entry.head).files {
                let name = file.name.replace('\\', "/");
                let track = match folder {
                    "" => name,
                    folder => format!("{folder}/{name}"),
                };
                tracks.insert(track.to_lowercase());
            }
        }
        tracks
    }

    /// Whether a member of a container belongs to a game's file of the same listing: the file is
    /// the container itself, the member, or the WHDLoad folder the member is in.
    fn covers(file: &FileRef, member: &FileRef) -> bool {
        let Some((place, container)) = member.inner.split_last() else {
            return false;
        };
        file.path == member.path
            && match file.inner.split_last() {
                _ if file.inner == container => true,
                Some((own, outer)) if outer == container => {
                    place == own
                        || place
                            .strip_prefix(own.as_str())
                            .is_some_and(|rest| rest.starts_with('/'))
                }
                _ => false,
            }
    }
}
