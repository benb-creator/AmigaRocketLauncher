//! Recognisers: from the listing of a folder or container to the games in it
//! (`formats-and-storage.md` 1.3, 1.4, 7.2; the archive rule of `spec.md` and `metadata.md` 5.1).

use std::collections::BTreeMap;
use std::sync::Arc;

use arl_model::{
    AmigaModel, CdFormat, CdImage, Disk, DiskImage, FileRef, FloppySet, HardFile, Hashes, Kind,
    Media, ParsedName, RelPath, ScannedGame, WhdloadPackage, WhdloadPacking,
};

use crate::group::{DiskGrouper, SetDisk};
use crate::local_media::LocalMedia;
use crate::{Adf, Container, ContainerError, CueSheet, FileName, FileType, Playlist, Slave};

/// One folder or container: its files with detected types and heads.
#[derive(Clone, Debug)]
pub struct Listing {
    /// The folder the games are shown in: the folder listed, or the folder of the container.
    pub folder: RelPath,
    /// The container listed, as an entry of the listing it is in; none for a folder.
    pub container: Option<ListingEntry>,
    /// Files, no folders. In a container its members at any depth; in a folder the files below
    /// `folder`, directly in it or also in its subfolders.
    pub entries: Vec<ListingEntry>,
}

/// One file of a listing.
#[derive(Clone, Debug)]
pub struct ListingEntry {
    pub file: FileRef,
    pub file_type: FileType,
    /// The first bytes of the file: `FileType::HEAD`, or `CD_HEAD` where that was needed.
    pub head: Arc<[u8]>,
}

/// Which entries of a listing a recogniser has taken.
#[derive(Clone, Debug, Default)]
pub struct Claims {
    claimed: Vec<bool>,
}

impl Claims {
    pub fn new(entries: usize) -> Claims {
        Claims {
            claimed: vec![false; entries],
        }
    }

    pub fn claim(&mut self, entry: usize) {
        self.claimed[entry] = true;
    }

    pub fn is_claimed(&self, entry: usize) -> bool {
        self.claimed[entry]
    }
}

/// Finds games of one kind in a listing (Chain of Responsibility).
pub trait Recogniser {
    /// Claims entries of the listing and returns the games they form.
    fn recognise(&self, listing: &Listing, claimed: &mut Claims) -> Vec<ScannedGame>;
}

/// The factory of recognisers.
pub struct Recognisers;

impl Recognisers {
    /// System disks, WHDLoad, CD, hard file, floppy: in this order.
    pub fn all() -> Vec<Box<dyn Recogniser>> {
        vec![
            Box::new(SystemDiskRecogniser),
            Box::new(WhdloadRecogniser),
            Box::new(CdRecogniser),
            Box::new(HardFileRecogniser),
            Box::new(FloppyRecogniser),
        ]
    }
}

impl Listing {
    /// Lists an opened container: each member with its type and head. `outer` is the
    /// container's entry in the listing it is in; `folder` the folder its games are shown in.
    /// A member that cannot be read is left out.
    pub fn read(
        container: &mut dyn Container,
        folder: RelPath,
        outer: ListingEntry,
    ) -> Result<Listing, ContainerError> {
        let mut entries = Vec::new();
        for member in container.entries()?.into_iter().filter(|m| !m.is_folder) {
            let mut head = match container.read(&member, FileType::HEAD) {
                Ok(head) => head,
                Err(ContainerError::Damaged(_) | ContainerError::TooLarge) => {
                    let container = outer.file.path.as_str();
                    log::warn!(
                        "left out the unreadable member {} of {container}",
                        member.name
                    );
                    continue;
                }
                Err(error) => return Err(error),
            };
            let mut file_type = FileType::detect(&head, &member.name, member.size);
            // A large file of unknown type may be a CD image, known by bytes further in.
            if file_type == FileType::Unknown
                && member.size >= FileType::CD_HEAD as u64
                && let Ok(longer) = container.read(&member, FileType::CD_HEAD)
            {
                head = longer;
                file_type = FileType::detect(&head, &member.name, member.size);
            }
            let mut inner = outer.file.inner.clone();
            inner.push(member.name.clone());
            entries.push(ListingEntry {
                file_type,
                file: FileRef {
                    source: outer.file.source.clone(),
                    path: outer.file.path.clone(),
                    inner,
                    size: member.size,
                    mtime: member.mtime.unwrap_or(outer.file.mtime),
                },
                head: head.into(),
            });
        }
        Ok(Listing {
            folder,
            container: Some(outer),
            entries,
        })
    }

    /// The games of this listing: the recognisers in turn claim entries, then each game gets
    /// the pictures and texts that came with it. A container with several games is shown as a
    /// folder of them.
    pub fn games(&self) -> Vec<ScannedGame> {
        let mut claims = Claims::new(self.entries.len());
        let mut games: Vec<ScannedGame> = Recognisers::all()
            .iter()
            .flat_map(|recogniser| recogniser.recognise(self, &mut claims))
            .collect();
        if games.len() > 1 && self.container.is_some() {
            for game in &mut games {
                game.folder = self.folder_of(game.media.files()[0]);
            }
        }
        LocalMedia::new(self, &claims).add_to(&mut games);
        games
    }

    /// The path of a file inside this listing: of a member inside the container, of a file
    /// below the folder. "" for the container or the folder itself.
    pub fn place<'a>(&self, file: &'a FileRef) -> &'a str {
        match &self.container {
            Some(container) => file
                .inner
                .get(container.file.inner.len())
                .map_or("", String::as_str),
            None => file
                .path
                .as_str()
                .get(self.folder.as_str().len()..)
                .map_or("", |place| place.trim_start_matches('/')),
        }
    }

    /// The folder a file of this listing is shown in, with a container shown as a folder.
    pub fn folder_of(&self, file: &FileRef) -> RelPath {
        match &self.container {
            Some(_) => {
                let container = join(self.folder.as_str(), self.name_at(""));
                RelPath::new(&join(&container, parent(self.place(file))))
            }
            None => file.path.parent(),
        }
    }

    /// The name of the folder or file at a place of this listing; at "" that of the folder or
    /// container listed.
    fn name_at<'a>(&'a self, place: &'a str) -> &'a str {
        let name = match (place, &self.container) {
            ("", Some(container)) => {
                let file = &container.file;
                file.inner.last().map_or(file.path.as_str(), String::as_str)
            }
            ("", None) => self.folder.as_str(),
            _ => place,
        };
        name.rsplit('/').next().unwrap_or(name)
    }

    /// A game of this listing: shown in the listing's folder, or in its files' folder for a
    /// folder listed with its subfolders.
    fn game(&self, media: Media, name: ParsedName) -> ScannedGame {
        let folder = match &self.container {
            Some(_) => self.folder.clone(),
            None => media.files()[0].path.parent(),
        };
        ScannedGame {
            media,
            folder,
            name,
            kind: Kind::Game,
            texts: Vec::new(),
            images: Vec::new(),
            embedded_ids: Vec::new(),
            written: Vec::new(),
        }
    }

    /// A folder of this listing as a file of the given entries' size and latest time.
    fn folder_file(&self, place: &str, members: &[usize]) -> FileRef {
        let first = &self.entries[members[0]].file;
        let (path, inner) = match &self.container {
            Some(container) => {
                let mut inner = container.file.inner.clone();
                inner.extend((!place.is_empty()).then(|| place.to_string()));
                (container.file.path.clone(), inner)
            }
            None => (RelPath::new(&join(self.folder.as_str(), place)), Vec::new()),
        };
        FileRef {
            source: first.source.clone(),
            path,
            inner,
            size: members.iter().map(|&i| self.entries[i].file.size).sum(),
            mtime: members
                .iter()
                .map(|&i| self.entries[i].file.mtime)
                .max()
                .unwrap_or(first.mtime),
        }
    }
}

/// The disks of the Amiga's system software, which are no games: Amiga Forever's OS disks
/// (`amiga-os-310-workbench.adf`, `-extras`, `-fonts`, `-install`, `-locale`, `-storage`,
/// `af-boot.adf`, `aros-20250422-boot.adf`) and Workbench disks (`workbench-311.hdf`,
/// `Workbench1.3.adf`). They are claimed and give no game.
pub struct SystemDiskRecogniser;

impl SystemDiskRecogniser {
    /// True for the file name of a system disk.
    pub fn is_system(name: &str) -> bool {
        const NAMES: [&str; 4] = ["amiga-os-", "af-boot", "aros-", "workbench"];
        const DISKS: [&str; 6] = ["adf", "adz", "dms", "ipf", "hdf", "hda"];
        let name = name.rsplit('/').next().unwrap_or(name).to_ascii_lowercase();
        name.rsplit_once('.').is_some_and(|(stem, extension)| {
            DISKS.contains(&extension) && NAMES.iter().any(|start| stem.starts_with(start))
        })
    }
}

impl Recogniser for SystemDiskRecogniser {
    fn recognise(&self, listing: &Listing, claimed: &mut Claims) -> Vec<ScannedGame> {
        for (i, entry) in listing.entries.iter().enumerate() {
            if SystemDiskRecogniser::is_system(listing.place(&entry.file)) {
                claimed.claim(i);
            }
        }
        Vec::new()
    }
}

/// WHDLoad installs: a folder with one or more slaves (variants), or an LHA archive of one.
pub struct WhdloadRecogniser;

impl Recogniser for WhdloadRecogniser {
    fn recognise(&self, listing: &Listing, claimed: &mut Claims) -> Vec<ScannedGame> {
        let entries = &listing.entries;
        let mut packages: BTreeMap<&str, Vec<(usize, Slave)>> = BTreeMap::new();
        for (i, entry) in entries.iter().enumerate() {
            let place = listing.place(&entry.file);
            if !claimed.is_claimed(i)
                && entry.file_type == FileType::AmigaProgram
                && place.to_ascii_lowercase().ends_with(".slave")
                && let Some(slave) = Slave::parse(&entry.head)
            {
                packages.entry(parent(place)).or_default().push((i, slave));
            }
        }
        // An LHA archive of one install is the package: Amiberry starts it and knows its SHA-1.
        let archive = listing.container.as_ref().filter(|c| {
            packages.len() == 1 && matches!(c.file_type, FileType::Lha | FileType::Lzx)
        });

        let mut games = Vec::new();
        for (folder, slaves) in packages {
            if claimed.is_claimed(slaves[0].0) {
                continue;
            }
            // The install's folder and its drawer icon, or all of the archive; pictures and texts
            // stay for LocalMedia.
            let icon = format!("{folder}.info");
            let members: Vec<usize> = (0..entries.len())
                .filter(|&i| !claimed.is_claimed(i))
                .filter(|&i| {
                    let place = listing.place(&entries[i].file);
                    archive.is_some()
                        || folder.is_empty()
                        || place.starts_with(folder) && place[folder.len()..].starts_with('/')
                        || place.eq_ignore_ascii_case(&icon)
                })
                .collect();
            for &i in &members {
                if !LocalMedia::is_media(&entries[i]) {
                    claimed.claim(i);
                }
            }
            let (file, packed, place) = match archive {
                Some(container) => {
                    let packed = match container.file_type {
                        FileType::Lzx => WhdloadPacking::Lzx,
                        _ => WhdloadPacking::Lha,
                    };
                    (container.file.clone(), packed, "")
                }
                None => (
                    listing.folder_file(folder, &members),
                    WhdloadPacking::Folder,
                    folder,
                ),
            };
            let first = &slaves[0].1;
            let mut name = FileName::parse(listing.name_at(place)).name;
            if name.title.is_empty() {
                name.title = first.name.clone().unwrap_or_default();
            }
            name.year = name.year.or(first.year());
            let slaves = slaves
                .iter()
                .map(|(i, slave)| slave.to_info(listing.name_at(listing.place(&entries[*i].file))))
                .collect();
            let package = WhdloadPackage {
                file,
                packed,
                slaves,
                hashes: Hashes::default(),
            };
            games.push(listing.game(Media::Whdload(package), name));
        }

        // LZX archives cannot be opened: one named like a WHDLoad archive ("Name_v1.2") is one.
        for (i, entry) in entries.iter().enumerate() {
            if entry.file_type != FileType::Lzx || claimed.is_claimed(i) {
                continue;
            }
            let name = FileName::parse(listing.name_at(listing.place(&entry.file))).name;
            if name.version.is_some() {
                claimed.claim(i);
                let package = WhdloadPackage {
                    file: entry.file.clone(),
                    packed: WhdloadPacking::Lzx,
                    slaves: Vec::new(),
                    hashes: Hashes::default(),
                };
                games.push(listing.game(Media::Whdload(package), name));
            }
        }
        games
    }
}

/// CD32 and CDTV games: an ISO with the console's trademark file, cue sheets with their tracks,
/// CHD images.
pub struct CdRecogniser;

impl Recogniser for CdRecogniser {
    fn recognise(&self, listing: &Listing, claimed: &mut Claims) -> Vec<ScannedGame> {
        let entries = &listing.entries;
        // An ISO with CD32.TM or CDTV.TM in its root is a game disc; else it is a container.
        let iso = listing
            .container
            .as_ref()
            .filter(|container| container.file_type == FileType::Iso);
        if let Some(container) = iso {
            let system = entries.iter().find_map(|entry| {
                match listing.place(&entry.file).to_ascii_uppercase().as_str() {
                    "CD32.TM" => Some(AmigaModel::Cd32),
                    "CDTV.TM" => Some(AmigaModel::Cdtv),
                    _ => None,
                }
            });
            if let Some(system) = system {
                (0..entries.len()).for_each(|i| claimed.claim(i));
                let cd = CdImage {
                    file: container.file.clone(),
                    image: CdFormat::Iso,
                    system,
                    audio_tracks: false,
                };
                let name = FileName::parse(listing.name_at("")).name;
                return vec![listing.game(Media::Cd(cd), name)];
            }
        }

        let mut games = Vec::new();
        for (i, entry) in entries.iter().enumerate() {
            if claimed.is_claimed(i) {
                continue;
            }
            let place = listing.place(&entry.file);
            let (image, audio_tracks) = match entry.file_type {
                FileType::Cue => {
                    let sheet = CueSheet::parse(&entry.head);
                    let tracks: Option<Vec<usize>> = sheet
                        .files
                        .iter()
                        .map(|file| {
                            let wanted =
                                join(parent(place), &file.name.replace('\\', "/")).to_lowercase();
                            (0..entries.len()).find(|&t| {
                                !claimed.is_claimed(t)
                                    && listing.place(&entries[t].file).to_lowercase() == wanted
                            })
                        })
                        .collect();
                    let Some(tracks) = tracks.filter(|_| sheet.is_valid()) else {
                        continue;
                    };
                    tracks.into_iter().for_each(|t| claimed.claim(t));
                    (CdFormat::Cue, sheet.has_audio())
                }
                FileType::Chd => (CdFormat::Chd, false),
                _ => continue,
            };
            claimed.claim(i);
            // A cue sheet does not say the system; CDTV games are few and named so.
            let path = format!(
                "{}/{}/{place}",
                listing.folder.as_str(),
                listing.name_at("")
            );
            let system = if path.to_lowercase().contains("cdtv") {
                AmigaModel::Cdtv
            } else {
                AmigaModel::Cd32
            };
            let cd = CdImage {
                file: entry.file.clone(),
                image,
                system,
                audio_tracks,
            };
            let name = FileName::parse(listing.name_at(place)).name;
            games.push(listing.game(Media::Cd(cd), name));
        }
        games
    }
}

/// Hard disk images: a partition, or a whole disk with a Rigid Disk Block.
pub struct HardFileRecogniser;

impl Recogniser for HardFileRecogniser {
    fn recognise(&self, listing: &Listing, claimed: &mut Claims) -> Vec<ScannedGame> {
        let mut games = Vec::new();
        for (i, entry) in listing.entries.iter().enumerate() {
            if entry.file_type != FileType::HardFile || claimed.is_claimed(i) {
                continue;
            }
            claimed.claim(i);
            let partitioned =
                (0..16).any(|block| entry.head.get(block * 512..block * 512 + 4) == Some(b"RDSK"));
            let hard_file = HardFile {
                file: entry.file.clone(),
                partitioned,
            };
            let name = FileName::parse(listing.name_at(listing.place(&entry.file))).name;
            games.push(listing.game(Media::HardFile(hard_file), name));
        }
        games
    }
}

/// Floppy sets: grouped by names and playlists; a container of 1–5 images named like itself is
/// one game (`spec.md`, "Inside the compressed archive").
pub struct FloppyRecogniser;

impl Recogniser for FloppyRecogniser {
    fn recognise(&self, listing: &Listing, claimed: &mut Claims) -> Vec<ScannedGame> {
        let entries = &listing.entries;
        let mut grouper = DiskGrouper::new(listing.name_at(""));
        let mut images = Vec::new();
        let mut playlists = Vec::new();
        for (i, entry) in entries.iter().enumerate() {
            if claimed.is_claimed(i) {
                continue;
            }
            let place = listing.place(&entry.file);
            let image = match entry.file_type {
                FileType::Adf => Some(DiskImage::Adf),
                FileType::ExtendedAdf => Some(DiskImage::ExtendedAdf),
                FileType::Adz => Some(DiskImage::Adz),
                FileType::Dms => Some(DiskImage::Dms),
                FileType::Ipf => Some(DiskImage::Ipf),
                FileType::OtherFloppy if entry.head.starts_with(b"SCP") => Some(DiskImage::Scp),
                FileType::OtherFloppy if entry.head.starts_with(b"Formatted") => {
                    Some(DiskImage::Fdi)
                }
                _ => None,
            };
            if let Some(image) = image {
                let bootable = entry.file_type == FileType::Adf && Adf::parse(&entry.head).bootable;
                grouper.add_image(place, bootable);
                images.push((i, image, bootable));
            } else if entry.file_type == FileType::Playlist {
                grouper.add_playlist(place, Playlist::parse(&entry.head));
                playlists.push(i);
            }
        }
        let sets = match listing.container {
            Some(_) => grouper.archive_sets(listing.name_at("")),
            None => grouper.sets(),
        };

        let disk = |set_disk: &SetDisk| {
            let (i, image, bootable) = images[set_disk.image];
            Disk {
                file: entries[i].file.clone(),
                image,
                index: set_disk.index,
                label: set_disk.label.clone(),
                volume_name: None,
                bootable,
                hashes: Hashes::default(),
            }
        };
        let mut games = Vec::new();
        for set in sets {
            for set_disk in set.disks.iter().chain(&set.saves) {
                claimed.claim(images[set_disk.image].0);
            }
            let floppies = FloppySet {
                disks: set.disks.iter().map(disk).collect(),
                save_disks: set.saves.iter().map(disk).collect(),
                total: set.total,
            };
            if let Some(p) = set.playlist {
                claimed.claim(playlists[p]);
            }
            games.push(listing.game(Media::Floppies(floppies), set.name));
        }
        games
    }
}

/// The folder part of a '/'-separated path; "" at the top.
pub(crate) fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(parent, _)| parent)
}

/// Two '/'-separated paths as one.
pub(crate) fn join(folder: &str, path: &str) -> String {
    match (folder, path) {
        ("", path) => path.to_string(),
        (folder, "") => folder.to_string(),
        (folder, path) => format!("{folder}/{path}"),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::io::Cursor;

    use arl_model::{CoverKind, DocumentKind, Format, SourceId, Timestamp, Year};
    use arl_testkit::{AdfBuilder, IsoBuilder, LhaBuilder, RomBuilder, SlaveBuilder, ZipBuilder};

    use super::*;
    use crate::{Containers, Limits};

    pub(crate) const SPEEDBALL: &str = "Speedball 2 - Brutal Deluxe\n\nThe Bitmap Brothers' future \
        sport classic: lead Brutal Deluxe from the bottom of the league to the top. Released by \
        Image Works in 1990.\n";
    const LEMMINGS: &str = "Lemmings\n\nGuide the lemmings past traps and cliffs to the exit. \
        Give each one a job: digger, builder, blocker or climber. Psygnosis, 1991.\n";
    const ELITE: &str = "Elite\n\nTrade and fight your way across eight galaxies in the space \
        trading classic, first released by Acornsoft in 1984.\n";
    const INSTALL: &str = "Turrican 2 HD install 1.3\n\nThis install requires WHDLoad 16 or \
        better and 1 MB of memory. The quit key is F10.\n";

    /// A file at `path` with the type and head a scanner gives it.
    pub(crate) fn entry(path: &str, data: &[u8]) -> ListingEntry {
        let name = path.rsplit('/').next().unwrap_or(path);
        let size = data.len() as u64;
        let mut head = &data[..data.len().min(FileType::HEAD)];
        if FileType::detect(head, name, size) == FileType::Unknown {
            head = &data[..data.len().min(FileType::CD_HEAD)];
        }
        ListingEntry {
            file: FileRef {
                source: SourceId::Device,
                path: RelPath::new(path),
                inner: Vec::new(),
                size,
                mtime: Timestamp(1000),
            },
            file_type: FileType::detect(head, name, size),
            head: head.into(),
        }
    }

    /// The listing of a folder with its files, given by their paths below it.
    pub(crate) fn folder(folder: &str, files: &[(&str, &[u8])]) -> Listing {
        Listing {
            folder: RelPath::new(folder),
            container: None,
            entries: files
                .iter()
                .map(|(path, data)| entry(&join(folder, path), data))
                .collect(),
        }
    }

    /// The listing of an archive or ISO at `path`.
    pub(crate) fn container(path: &str, data: Vec<u8>) -> Listing {
        let outer = entry(path, &data);
        let source = Box::new(Cursor::new(data));
        let mut opened = Containers::open(outer.file_type, source, &Limits::default()).unwrap();
        Listing::read(opened.as_mut(), RelPath::new(parent(path)), outer).unwrap()
    }

    pub(crate) fn png(width: u32, height: u32) -> Vec<u8> {
        let mut data = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        data.extend(width.to_be_bytes());
        data.extend(height.to_be_bytes());
        data.extend([8, 6, 0, 0, 0, 0, 0, 0, 0]);
        data
    }

    pub(crate) fn jpeg(width: u16, height: u16) -> Vec<u8> {
        let mut data = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10];
        data.extend(b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0");
        data.extend([0xFF, 0xC0, 0x00, 0x11, 0x08]);
        data.extend(height.to_be_bytes());
        data.extend(width.to_be_bytes());
        data.extend([3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1, 0xFF, 0xD9]);
        data
    }

    fn icon() -> Vec<u8> {
        let mut data = vec![0xE3, 0x10, 0x00, 0x01];
        data.resize(78, 0);
        data
    }

    fn boot() -> Vec<u8> {
        AdfBuilder::new().bootable().build()
    }

    fn data() -> Vec<u8> {
        AdfBuilder::new().build()
    }

    fn whdload(game: &ScannedGame) -> &WhdloadPackage {
        match &game.media {
            Media::Whdload(package) => package,
            other => panic!("not WHDLoad: {other:?}"),
        }
    }

    fn floppies(game: &ScannedGame) -> &FloppySet {
        match &game.media {
            Media::Floppies(set) => set,
            other => panic!("not floppies: {other:?}"),
        }
    }

    fn names<T>(files: &[(T, FileRef)]) -> Vec<&str> {
        files
            .iter()
            .map(|(_, file)| file.inner.last().map_or(file.path.name(), |n| n.as_str()))
            .collect()
    }

    #[test]
    fn whdload_folder_is_one_game_with_its_variants() {
        let slave = SlaveBuilder::new()
            .name("Turrican II")
            .copy("1991 Factor 5")
            .build();
        let aga = SlaveBuilder::new().name("Turrican II").needs_aga().build();
        let listing = folder(
            "Games",
            &[
                ("Turrican2.info", &icon()),
                ("Turrican2/Turrican2.slave", &slave),
                ("Turrican2/Turrican2AGA.slave", &aga),
                ("Turrican2/ReadMe", INSTALL.as_bytes()),
                ("Turrican2/data/disk.1", &boot()),
                ("Elite.adf", &boot()),
            ],
        );
        let games = listing.games();
        assert_eq!(games.len(), 2, "{games:#?}");
        let package = whdload(&games[0]);
        assert_eq!(package.packed, WhdloadPacking::Folder);
        assert_eq!(package.file.path.as_str(), "Games/Turrican2");
        assert!(package.file.inner.is_empty());
        let slaves: Vec<(&str, bool)> = package
            .slaves
            .iter()
            .map(|slave| (slave.name.as_str(), slave.needs_aga))
            .collect();
        assert_eq!(
            slaves,
            [("Turrican2.slave", false), ("Turrican2AGA.slave", true)]
        );
        assert_eq!(games[0].folder.as_str(), "Games");
        assert_eq!(games[0].name.title, "Turrican 2");
        assert_eq!(games[0].name.year, Some(Year(1991)), "from the slave");
        assert_eq!(games[0].texts[0].0, DocumentKind::Instructions);
        assert_eq!(names(&games[0].texts), ["ReadMe"]);
        assert_eq!(games[1].media.format(), Format::Floppy);
        assert_eq!(games[1].folder.as_str(), "Games");

        // The install's folder listed alone gives the same package.
        let alone = folder(
            "Games/Turrican2",
            &[("Turrican2.slave", &slave), ("ReadMe", INSTALL.as_bytes())],
        );
        let games = alone.games();
        assert_eq!(games.len(), 1);
        assert_eq!(whdload(&games[0]).file.path.as_str(), "Games/Turrican2");
        assert_eq!(games[0].folder.as_str(), "Games");
        assert_eq!(games[0].name.title, "Turrican 2");
        assert_eq!(games[0].texts.len(), 1);
    }

    #[test]
    fn whdload_archive_is_the_package() {
        let slave = SlaveBuilder::new().name("Turrican II").build();
        let lha = LhaBuilder::new()
            .add_file("Turrican2.info", &icon())
            .add_file("Turrican2/Turrican2.slave", &slave)
            .add_file("Turrican2/ReadMe", INSTALL.as_bytes())
            .add_file("Extras/Intro.adf", &boot())
            .build();
        let listing = container("Games/Turrican2_v1.3_0001.lha", lha);
        let games = listing.games();
        assert_eq!(games.len(), 1);
        let package = whdload(&games[0]);
        assert_eq!(package.packed, WhdloadPacking::Lha);
        assert_eq!(package.file, listing.container.as_ref().unwrap().file);
        assert_eq!(package.slaves[0].name, "Turrican2.slave");
        assert_eq!(games[0].name.title, "Turrican 2");
        assert_eq!(games[0].name.version.as_deref(), Some("1.3"));
        assert_eq!(games[0].folder.as_str(), "Games");
        assert_eq!(names(&games[0].texts), ["Turrican2/ReadMe"]);

        // A ZIP of two installs: two packages, each a folder inside it.
        let agony = SlaveBuilder::new().name("Agony").build();
        let zip = ZipBuilder::new()
            .add_file("Turrican2/Turrican2.slave", &slave)
            .add_file("Agony.info", &icon())
            .add_file("Agony/Agony.slave", &agony)
            .build();
        let listing = container("Games/WHDLoad.zip", zip);
        let games = listing.games();
        let inner: Vec<&[String]> = games.iter().map(|g| &whdload(g).file.inner[..]).collect();
        assert_eq!(inner, [["Agony"], ["Turrican2"]]);
        assert!(
            games
                .iter()
                .all(|g| whdload(g).packed == WhdloadPacking::Folder)
        );
        assert!(
            games
                .iter()
                .all(|g| g.folder.as_str() == "Games/WHDLoad.zip")
        );
        assert!(games.iter().all(|g| g.media.needs_extraction()));
    }

    #[test]
    fn cd32_iso_is_a_game_and_other_isos_are_containers() {
        let cd = IsoBuilder::new()
            .cd32()
            .add_file("GAME/DISK.ADF", &boot())
            .add_file("COVER.PNG", &png(300, 400))
            .build();
        let listing = container("CD32/Game (1994)(Pub).iso", cd);
        let games = listing.games();
        assert_eq!(games.len(), 1);
        let Media::Cd(cd) = &games[0].media else {
            panic!("not a CD: {games:?}");
        };
        assert_eq!((cd.image, cd.system), (CdFormat::Iso, AmigaModel::Cd32));
        assert_eq!(cd.file, listing.container.as_ref().unwrap().file);
        assert_eq!(games[0].name.title, "Game");
        assert_eq!(games[0].name.year, Some(Year(1994)));
        assert!(
            games[0].images.is_empty(),
            "the CD's own files are not its cover"
        );

        let iso = IsoBuilder::new()
            .add_file("Games/Lemmings (1991)(Psygnosis)(Disk 1 of 2).adf", &boot())
            .add_file("Games/Lemmings (1991)(Psygnosis)(Disk 2 of 2).adf", &data())
            .add_file("Games/Elite.adf", &boot())
            .build();
        let listing = container("Discs/Amiga Games.iso", iso);
        let games = listing.games();
        let titles: Vec<&str> = games.iter().map(|g| g.name.title.as_str()).collect();
        assert_eq!(titles, ["Elite", "Lemmings"]);
        assert!(
            games
                .iter()
                .all(|g| g.folder.as_str() == "Discs/Amiga Games.iso/Games")
        );
        let lemmings = floppies(&games[1]);
        assert!(lemmings.is_complete());
        assert_eq!(
            lemmings.disks[0].file.inner,
            ["Games/Lemmings (1991)(Psygnosis)(Disk 1 of 2).adf"]
        );
        assert!(
            games[1].media.needs_extraction(),
            "Amiberry does not read inside an ISO"
        );
    }

    #[test]
    fn cue_sheets_chd_images_and_hard_files() {
        let cue = "FILE \"Game (Track 1).bin\" BINARY\n  TRACK 01 MODE1/2352\n\
            INDEX 01 00:00:00\nFILE \"GAME (TRACK 2).BIN\" BINARY\n  TRACK 02 AUDIO\n";
        let mut rdb = vec![0u8; 4096];
        rdb[..4].copy_from_slice(b"RDSK");
        let listing = folder(
            "",
            &[
                ("CD32/Game.cue", cue.as_bytes()),
                ("CD32/Game (Track 1).bin", &[1; 2352]),
                ("CD32/Game (Track 2).bin", &[0; 2352]),
                (
                    "CD32/Broken.cue",
                    b"FILE \"Missing.bin\" BINARY\n  TRACK 01 MODE1/2352\n",
                ),
                ("CDTV/Other.chd", b"MComprHD\0\0\0\x7c\0\0\0\x05"),
                ("Work.hdf", &rdb),
                ("System.hdf", &[0; 1024]),
            ],
        );
        let games = listing.games();
        let cds: Vec<(&str, CdFormat, AmigaModel, bool)> = games
            .iter()
            .filter_map(|game| match &game.media {
                Media::Cd(cd) => {
                    Some((cd.file.path.as_str(), cd.image, cd.system, cd.audio_tracks))
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            cds,
            [
                ("CD32/Game.cue", CdFormat::Cue, AmigaModel::Cd32, true),
                ("CDTV/Other.chd", CdFormat::Chd, AmigaModel::Cdtv, false),
            ]
        );
        assert_eq!(games[0].folder.as_str(), "CD32");
        let hard_files: Vec<(&str, bool)> = games
            .iter()
            .filter_map(|game| match &game.media {
                Media::HardFile(hard) => Some((game.name.title.as_str(), hard.partitioned)),
                _ => None,
            })
            .collect();
        assert_eq!(hard_files, [("Work", true), ("System", false)]);
        assert_eq!(
            games.len(),
            4,
            "the tracks and the broken cue sheet are no games"
        );
    }

    #[test]
    fn amiga_forevers_os_disks_are_no_games() {
        let rom = RomBuilder::new(46, 12).exec().aros().build();
        let listing = folder(
            "Amiga Forever",
            &[
                ("adf/amiga-os-130-workbench.adf", &boot()),
                ("adf/amiga-os-310-extras.adf", &data()),
                ("adf/amiga-os-310-storage.adf", &data()),
                ("adf/af-boot.adf", &boot()),
                ("adf/aros-20250422-boot.adf", &boot()),
                ("adf/aros-rom.bin", &rom),
                ("adf/mt32-roms/dir.txt", b"Put your Roland MT-32 ROMs here"),
                ("adf/Lemmings.adf", &boot()),
                ("hdf/workbench-311.hdf", &[0; 4096]),
                ("hdf/ReadMe.txt", b"Hard files with Workbench\n"),
                ("Workbench1.3.adf", &boot()),
            ],
        );
        let games = listing.games();
        let titles: Vec<&str> = games.iter().map(|game| game.name.title.as_str()).collect();
        assert_eq!(titles, ["Lemmings"]);

        let zip = ZipBuilder::new()
            .add_file("Workbench3.1.adf", &boot())
            .add_file("amiga-os-310-fonts.adf", &data())
            .build();
        assert!(container("Disks.zip", zip).games().is_empty());
        assert!(!SystemDiskRecogniser::is_system("Aros-Ghost.png"));
        assert!(SystemDiskRecogniser::is_system(
            "Extras/AMIGA-OS-310-LOCALE.ADF"
        ));
    }

    #[test]
    fn multi_game_archive_is_a_folder_of_games() {
        let zip = ZipBuilder::new()
            .add_file("Lemmings (1991)(Psygnosis)(Disk 1 of 2).adf", &boot())
            .add_file("Lemmings (1991)(Psygnosis)(Disk 2 of 2).adf", &data())
            .add_file("Elite.adf", &boot())
            .add_file("Xenon 2.adf", &boot())
            .add_file("Lemmings.png", &png(300, 400))
            .add_file("Elite.txt", ELITE.as_bytes())
            .build();
        let listing = container("Games/Collection.zip", zip);
        let games = listing.games();
        let titles: Vec<&str> = games.iter().map(|g| g.name.title.as_str()).collect();
        assert_eq!(titles, ["Elite", "Lemmings", "Xenon 2"]);
        assert!(
            games
                .iter()
                .all(|g| g.folder.as_str() == "Games/Collection.zip")
        );
        assert_eq!(floppies(&games[1]).disks.len(), 2);
        // Pictures and texts go to the game they are named after.
        assert_eq!(names(&games[0].texts), ["Elite.txt"]);
        assert!(games[0].images.is_empty());
        assert_eq!(games[1].images[0].0, CoverKind::BoxFront);
        assert_eq!(names(&games[1].images), ["Lemmings.png"]);
        assert!(games[2].texts.is_empty() && games[2].images.is_empty());
    }

    #[test]
    fn single_game_archive_takes_cover_and_description() {
        let nfo = " ____  ____\n|  _ \\|  _ \\\n| |_) | |_) |\n|  __/|  __/\n|_|   |_|\n\n\
            PARADOX PRESENTS: SPEEDBALL 2\ncracked by Snoopy, supplied by Mr. X\n\
            greets to all members, call our board, node 2\n";
        let zip = ZipBuilder::new()
            .add_file("Disk1.adf", &boot())
            .add_file("Disk2.adf", &data())
            .add_file("cover.jpg", &jpeg(300, 400))
            .add_file("screen.png", &png(320, 256))
            .add_file("icon.png", &png(64, 64))
            .add_file("readme.txt", SPEEDBALL.as_bytes())
            .add_file("file_id.diz", SPEEDBALL.as_bytes())
            .add_file("PARADOX.NFO", nfo.as_bytes())
            .add_file("other.txt", LEMMINGS.as_bytes())
            .build();
        let listing = container("Games/Speedball2.zip", zip);
        let games = listing.games();
        assert_eq!(games.len(), 1);
        let game = &games[0];
        assert_eq!(game.name.title, "Speedball 2");
        assert_eq!(game.folder.as_str(), "Games");
        let set = floppies(game);
        assert!(set.is_complete());
        assert_eq!(set.disks[1].file.inner, ["Disk2.adf"]);
        assert!(set.disks[0].bootable && !set.disks[1].bootable);
        assert!(
            !game.media.needs_extraction(),
            "Amiberry reads disks inside one ZIP"
        );
        assert_eq!(
            game.images
                .iter()
                .map(|(kind, _)| *kind)
                .collect::<Vec<_>>(),
            [CoverKind::BoxFront, CoverKind::Screenshot]
        );
        assert_eq!(names(&game.images), ["cover.jpg", "screen.png"]);
        assert_eq!(game.texts.len(), 1, "{:?}", names(&game.texts));
        assert_eq!(game.texts[0].0, DocumentKind::Readme);
        assert_eq!(names(&game.texts), ["readme.txt"]);
    }

    #[test]
    fn games_in_a_folder_share_its_pictures_by_name() {
        let listing = folder(
            "Games",
            &[
                ("Lemmings.adf", &boot()),
                ("Lemmings 2.adf", &boot()),
                ("Lemmings 2 (Box).jpg", &jpeg(300, 400)),
                ("Lemmings.png", &png(300, 400)),
                ("Unrelated.png", &png(300, 400)),
            ],
        );
        let games = listing.games();
        assert_eq!(games.len(), 2);
        assert_eq!(names(&games[0].images), ["Lemmings 2 (Box).jpg"]);
        assert_eq!(names(&games[1].images), ["Lemmings.png"]);

        // One game in a folder takes them all.
        let alone = folder(
            "Games/Elite",
            &[("Elite.adf", &boot()), ("box.png", &png(300, 400))],
        );
        assert_eq!(names(&alone.games()[0].images), ["box.png"]);
    }

    #[test]
    fn playlist_and_save_disk_in_a_folder() {
        let listing = folder(
            "Games/Monkey Island",
            &[
                ("Monkey Island.m3u", b"mi1.adf\nmi2.adf\nmi3.adf\n"),
                ("mi1.adf", &boot()),
                ("mi3.adf", &data()),
                ("mi2.adf", &data()),
                ("Save.adf", &data()),
            ],
        );
        let games = listing.games();
        assert_eq!(games.len(), 1);
        let set = floppies(&games[0]);
        let disks: Vec<&str> = set.disks.iter().map(|d| d.file.path.name()).collect();
        assert_eq!(disks, ["mi1.adf", "mi2.adf", "mi3.adf"]);
        assert_eq!(set.save_disks[0].file.path.name(), "Save.adf");
        assert_eq!(games[0].name.title, "Monkey Island");
    }
}
