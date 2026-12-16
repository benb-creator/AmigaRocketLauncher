//! `IsoBuilder`: ISO 9660 images with and without Joliet, with `CD32.TM`.
//!
//! Layout as ECMA-119 (ISO 9660) describes it; Joliet: a supplementary volume descriptor with the
//! escape sequence `%/E` and UCS-2 big-endian names.

const SECTOR: usize = 2048;

/// Builds an ISO 9660 image of 2048-byte sectors. Primary names are upper case with at most 30
/// characters (level 2), file names end in `;1`; with Joliet a second directory tree holds the
/// names as given. Both trees share the file data.
#[derive(Clone, Debug)]
pub struct IsoBuilder {
    volume: String,
    joliet: bool,
    entries: Vec<(String, Option<Vec<u8>>)>,
}

impl IsoBuilder {
    /// Volume "SYNTHETIC", with Joliet.
    pub fn new() -> IsoBuilder {
        IsoBuilder {
            volume: "SYNTHETIC".to_string(),
            joliet: true,
            entries: Vec::new(),
        }
    }

    /// The volume identifier, at most 32 characters (16 in the Joliet descriptor).
    pub fn volume(mut self, name: &str) -> IsoBuilder {
        self.volume = name.to_string();
        self
    }

    pub fn without_joliet(mut self) -> IsoBuilder {
        self.joliet = false;
        self
    }

    /// A CD32 game disc: no Joliet (CD32 discs are plain ISO 9660 level 2), a `CD32.TM` of
    /// generated content in the root and an `S/Startup-Sequence`.
    pub fn cd32(self) -> IsoBuilder {
        self.without_joliet()
            .add_file("CD32.TM", b"Synthetic trademark file for tests\n")
            .add_file("S/Startup-Sequence", b"Game\n")
    }

    /// A file at `path` (with `/`); missing folders are added.
    pub fn add_file(mut self, path: &str, data: &[u8]) -> IsoBuilder {
        self.entries.push((path.to_string(), Some(data.to_vec())));
        self
    }

    pub fn add_folder(mut self, path: &str) -> IsoBuilder {
        self.entries.push((path.to_string(), None));
        self
    }

    pub fn build(&self) -> Vec<u8> {
        let sectors = |len: usize| len.div_ceil(SECTOR);

        // Tree of names (name, is a folder) with the children per name; name 0 is the root.
        let mut names = vec![(String::new(), true)];
        let mut children: Vec<Vec<Child>> = vec![Vec::new()];
        for (entry, (path, data)) in self.entries.iter().enumerate() {
            let mut parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
            let file = data.is_some().then(|| parts.pop().unwrap());
            let mut folder = 0;
            for part in parts {
                let existing = children[folder].iter().find_map(|child| match *child {
                    Child::Folder(f) if names[f].0 == part => Some(f),
                    _ => None,
                });
                folder = existing.unwrap_or_else(|| {
                    names.push((part.to_string(), true));
                    children.push(Vec::new());
                    children[folder].push(Child::Folder(names.len() - 1));
                    names.len() - 1
                });
            }
            if let Some(name) = file {
                names.push((name.to_string(), false));
                children.push(Vec::new());
                children[folder].push(Child::File(names.len() - 1, entry));
            }
        }

        let mut trees: Vec<Tree> = [false, true][..1 + usize::from(self.joliet)]
            .iter()
            .map(|&joliet| Tree::new(joliet, &names, &children))
            .collect();
        // Sector use: system area, descriptors, terminator, path tables, folders, files.
        let no_files = vec![(0, 0); self.entries.len()];
        let mut sector = 16 + trees.len() + 1;
        for tree in &mut trees {
            tree.table_at = sector;
            sector += 2 * sectors(tree.path_table(false).len());
        }
        for tree in &mut trees {
            // Record lengths depend on the identifiers only, so locations may still be 0 here.
            tree.size = (0..names.len())
                .map(|f| tree.directory(f, &no_files).len())
                .collect();
            for &folder in &tree.order {
                tree.location[folder] = sector;
                sector += sectors(tree.size[folder]);
            }
        }
        let files: Vec<(usize, usize)> = self
            .entries
            .iter()
            .map(|(_, data)| {
                let (location, len) = (sector, data.as_ref().map_or(0, Vec::len));
                sector += sectors(len);
                (location, len)
            })
            .collect();

        let mut image = vec![0u8; sector * SECTOR];
        for (n, tree) in trees.iter().enumerate() {
            for &folder in &tree.order {
                let bytes = tree.directory(folder, &files);
                let at = tree.location[folder] * SECTOR;
                image[at..at + bytes.len()].copy_from_slice(&bytes);
            }
            let little = tree.path_table(false);
            let big_at = tree.table_at + sectors(little.len());
            let at = tree.table_at * SECTOR;
            image[at..at + little.len()].copy_from_slice(&little);
            image[big_at * SECTOR..big_at * SECTOR + little.len()]
                .copy_from_slice(&tree.path_table(true));

            // Volume descriptor: primary (type 1) or Joliet supplementary (type 2).
            let joliet = tree.joliet;
            let d = &mut image[(16 + n) * SECTOR..(17 + n) * SECTOR];
            d[0] = if joliet { 2 } else { 1 };
            d[1..7].copy_from_slice(b"CD001\x01");
            let text = |field: &mut [u8], value: &str| {
                if joliet {
                    // The 37-byte file name fields keep their odd last byte 0.
                    let units = value.encode_utf16().chain(std::iter::repeat(0x20));
                    for (pair, unit) in field.as_chunks_mut::<2>().0.iter_mut().zip(units) {
                        *pair = unit.to_be_bytes();
                    }
                } else {
                    let bytes = value.bytes().map(|b| b.to_ascii_uppercase());
                    let padded = bytes.chain(std::iter::repeat(b' '));
                    field.iter_mut().zip(padded).for_each(|(f, b)| *f = b);
                }
            };
            text(&mut d[8..40], "");
            text(&mut d[40..72], &self.volume);
            d[80..88].copy_from_slice(&both32(sector));
            if joliet {
                d[88..91].copy_from_slice(b"%/E");
            }
            d[120..124].copy_from_slice(&both16(1));
            d[124..128].copy_from_slice(&both16(1));
            d[128..132].copy_from_slice(&both16(SECTOR));
            d[132..140].copy_from_slice(&both32(little.len()));
            d[140..144].copy_from_slice(&(tree.table_at as u32).to_le_bytes());
            d[148..152].copy_from_slice(&(big_at as u32).to_be_bytes());
            let root = Tree::record(&[0], tree.location[0], tree.size[0], true);
            d[156..190].copy_from_slice(&root);
            // Volume set, publisher, preparer, application, copyright, abstract, bibliography.
            for (from, to) in [
                (190, 318),
                (318, 446),
                (446, 574),
                (702, 739),
                (739, 776),
                (776, 813),
            ] {
                text(&mut d[from..to], "");
            }
            text(&mut d[574..702], "ARL testkit");
            // Creation and modification date; expiration and effective date unset.
            d[813..829].copy_from_slice(b"1994050112000000");
            d[830..846].copy_from_slice(b"1994050112000000");
            d[847..863].fill(b'0');
            d[864..880].fill(b'0');
            d[881] = 1;
        }
        let terminator = (16 + trees.len()) * SECTOR;
        image[terminator..terminator + 7].copy_from_slice(b"\xFFCD001\x01");
        for ((_, data), (location, len)) in self.entries.iter().zip(&files) {
            if let Some(data) = data {
                image[location * SECTOR..location * SECTOR + len].copy_from_slice(data);
            }
        }
        image
    }
}

impl Default for IsoBuilder {
    fn default() -> IsoBuilder {
        IsoBuilder::new()
    }
}

/// A child of a folder: a folder, or a file (its name and its entry in the builder).
#[derive(Clone, Copy)]
enum Child {
    Folder(usize),
    File(usize, usize),
}

/// One directory tree of the image (primary or Joliet) and where its parts lie.
struct Tree {
    joliet: bool,
    /// Identifier per name of the builder's folder tree; the root's is a 0 byte.
    ids: Vec<Vec<u8>>,
    /// Children per folder, sorted by identifier.
    children: Vec<Vec<Child>>,
    /// Folders in path table order: by level, then parent, then identifier.
    order: Vec<usize>,
    parent: Vec<usize>,
    location: Vec<usize>,
    size: Vec<usize>,
    table_at: usize,
}

impl Tree {
    fn new(joliet: bool, names: &[(String, bool)], children: &[Vec<Child>]) -> Tree {
        let ids: Vec<Vec<u8>> = names
            .iter()
            .enumerate()
            .map(|(n, (name, folder))| match n {
                0 => vec![0],
                _ => Tree::identifier(name, *folder, joliet),
            })
            .collect();
        let id = |child: &Child| match *child {
            Child::Folder(n) | Child::File(n, _) => ids[n].clone(),
        };
        let children: Vec<Vec<Child>> = children
            .iter()
            .map(|list| {
                let mut list = list.clone();
                list.sort_by_key(id);
                list
            })
            .collect();
        let mut order = vec![0];
        let mut parent = vec![0; names.len()];
        let mut next = 0;
        while let Some(&folder) = order.get(next) {
            for child in &children[folder] {
                if let Child::Folder(f) = *child {
                    parent[f] = folder;
                    order.push(f);
                }
            }
            next += 1;
        }
        Tree {
            joliet,
            ids,
            children,
            order,
            parent,
            location: vec![0; names.len()],
            size: vec![0; names.len()],
            table_at: 0,
        }
    }

    /// Joliet keeps the name (UCS-2 BE, at most 64 characters); the primary tree allows
    /// `A-Z 0-9 _`, one dot in file names and 30 characters (31 for folders). Files end in `;1`.
    fn identifier(name: &str, folder: bool, joliet: bool) -> Vec<u8> {
        let version = if folder { "" } else { ";1" };
        if joliet {
            let units = name.encode_utf16().take(64).chain(version.encode_utf16());
            return units.flat_map(u16::to_be_bytes).collect();
        }
        let clean = |text: &str, max: usize| -> String {
            let upper = text.chars().map(|c| c.to_ascii_uppercase());
            upper
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                .take(max)
                .collect()
        };
        if folder {
            return clean(name, 31).into_bytes();
        }
        let (base, extension) = name.rsplit_once('.').unwrap_or((name, ""));
        let extension = clean(extension, 29);
        format!("{}.{extension}{version}", clean(base, 29 - extension.len())).into_bytes()
    }

    /// A directory record: 33 bytes, the identifier, a pad byte to an even length.
    fn record(id: &[u8], location: usize, len: usize, folder: bool) -> Vec<u8> {
        let mut record = vec![0u8; 33];
        record[0] = (33 + id.len()).next_multiple_of(2) as u8;
        record[2..10].copy_from_slice(&both32(location));
        record[10..18].copy_from_slice(&both32(len));
        record[18..25].copy_from_slice(&[94, 5, 1, 12, 0, 0, 0]); // 1 May 1994, 12:00 UTC
        record[25] = if folder { 2 } else { 0 };
        record[28..32].copy_from_slice(&both16(1));
        record[32] = id.len() as u8;
        record.extend_from_slice(id);
        record.resize(record[0] as usize, 0);
        record
    }

    /// The extent of a folder: `.`, `..`, the children; records do not cross sector ends.
    /// `files` holds location and length per builder entry.
    fn directory(&self, folder: usize, files: &[(usize, usize)]) -> Vec<u8> {
        let parent = self.parent[folder];
        let mut records = vec![
            Tree::record(&[0], self.location[folder], self.size[folder], true),
            Tree::record(&[1], self.location[parent], self.size[parent], true),
        ];
        records.extend(self.children[folder].iter().map(|child| match *child {
            Child::Folder(f) => Tree::record(&self.ids[f], self.location[f], self.size[f], true),
            Child::File(n, entry) => {
                Tree::record(&self.ids[n], files[entry].0, files[entry].1, false)
            }
        }));
        let mut bytes = Vec::new();
        for record in records {
            if bytes.len() % SECTOR + record.len() > SECTOR {
                bytes.resize(bytes.len().next_multiple_of(SECTOR), 0);
            }
            bytes.extend_from_slice(&record);
        }
        bytes.resize(bytes.len().next_multiple_of(SECTOR), 0);
        bytes
    }

    /// The path table in little-endian (type L) or big-endian (type M) order.
    fn path_table(&self, big_endian: bool) -> Vec<u8> {
        let mut table = Vec::new();
        for &folder in &self.order {
            let id = &self.ids[folder];
            let number = self
                .order
                .iter()
                .position(|&f| f == self.parent[folder])
                .unwrap()
                + 1;
            let (location, number) = (self.location[folder] as u32, number as u16);
            table.extend_from_slice(&[id.len() as u8, 0]);
            if big_endian {
                table.extend_from_slice(&location.to_be_bytes());
                table.extend_from_slice(&number.to_be_bytes());
            } else {
                table.extend_from_slice(&location.to_le_bytes());
                table.extend_from_slice(&number.to_le_bytes());
            }
            table.extend_from_slice(id);
            table.resize(table.len().next_multiple_of(2), 0);
        }
        table
    }
}

/// A 32-bit number in both byte orders, little endian first.
fn both32(value: usize) -> [u8; 8] {
    let value = value as u32;
    let mut both = [0u8; 8];
    both[..4].copy_from_slice(&value.to_le_bytes());
    both[4..].copy_from_slice(&value.to_be_bytes());
    both
}

/// A 16-bit number in both byte orders, little endian first.
fn both16(value: usize) -> [u8; 4] {
    let value = value as u16;
    let mut both = [0u8; 4];
    both[..2].copy_from_slice(&value.to_le_bytes());
    both[2..].copy_from_slice(&value.to_be_bytes());
    both
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adf::AdfBuilder;

    /// A directory record as an independent reader sees it.
    #[derive(Debug)]
    struct Entry {
        id: Vec<u8>,
        location: usize,
        len: usize,
        folder: bool,
    }

    fn le32(b: &[u8], at: usize) -> usize {
        u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) as usize
    }

    fn be32(b: &[u8], at: usize) -> usize {
        u32::from_be_bytes(b[at..at + 4].try_into().unwrap()) as usize
    }

    /// Reads a record and checks that both byte orders agree.
    fn entry(r: &[u8]) -> Entry {
        assert_eq!(le32(r, 2), be32(r, 6));
        assert_eq!(le32(r, 10), be32(r, 14));
        Entry {
            id: r[33..33 + r[32] as usize].to_vec(),
            location: le32(r, 2),
            len: le32(r, 10),
            folder: r[25] & 2 != 0,
        }
    }

    /// Volume descriptors from sector 16 up to the terminator.
    fn descriptors(image: &[u8]) -> Vec<&[u8]> {
        let mut found = Vec::new();
        for sector in image.chunks(2048).skip(16) {
            assert_eq!(&sector[1..7], b"CD001\x01");
            if sector[0] == 255 {
                return found;
            }
            found.push(sector);
        }
        panic!("no terminator");
    }

    fn list(image: &[u8], folder: &Entry) -> Vec<Entry> {
        let extent = &image[folder.location * 2048..folder.location * 2048 + folder.len];
        let mut entries = Vec::new();
        let mut at = 0;
        while at < extent.len() {
            match extent[at] as usize {
                0 => at = (at / 2048 + 1) * 2048,
                len => {
                    entries.push(entry(&extent[at..at + len]));
                    at += len;
                }
            }
        }
        assert_eq!(entries[0].id, [0]);
        assert_eq!(entries[1].id, [1]);
        entries.drain(2..).collect()
    }

    fn find(image: &[u8], descriptor: &[u8], path: &[&[u8]]) -> Entry {
        let mut current = entry(&descriptor[156..190]);
        for name in path {
            current = list(image, &current)
                .into_iter()
                .find(|e| e.id == *name)
                .unwrap_or_else(|| panic!("{} not found", String::from_utf8_lossy(name)));
        }
        current
    }

    fn content<'a>(image: &'a [u8], file: &Entry) -> &'a [u8] {
        assert!(!file.folder);
        &image[file.location * 2048..file.location * 2048 + file.len]
    }

    fn ucs2(text: &str) -> Vec<u8> {
        text.encode_utf16().flat_map(u16::to_be_bytes).collect()
    }

    #[test]
    fn primary_descriptor_and_files_read_back() {
        let adf = AdfBuilder::new().bootable().volume("Alpha").build();
        let image = IsoBuilder::new()
            .without_joliet()
            .volume("Games")
            .add_file("Games/A/Alpha.adf", &adf)
            .add_file("readme.txt", b"Read me")
            .add_folder("Empty")
            .build();
        assert_eq!(&image[0x8001..0x8006], b"CD001");
        let descriptors = descriptors(&image);
        assert_eq!(descriptors.len(), 1);
        let pvd = descriptors[0];
        assert_eq!(pvd[0], 1);
        assert_eq!(&pvd[40..72], format!("{:32}", "GAMES").as_bytes());
        assert_eq!(le32(pvd, 80) * 2048, image.len());
        assert_eq!(&pvd[128..132], &[0, 8, 8, 0]);
        let file = find(&image, pvd, &[b"GAMES", b"A", b"ALPHA.ADF;1"]);
        assert_eq!(content(&image, &file), adf);
        let readme = find(&image, pvd, &[b"README.TXT;1"]);
        assert_eq!(content(&image, &readme), b"Read me");
        assert!(find(&image, pvd, &[b"EMPTY"]).folder);
    }

    #[test]
    fn path_tables_list_every_folder_in_both_byte_orders() {
        let image = IsoBuilder::new()
            .without_joliet()
            .add_file("B/x.adf", b"1")
            .add_file("A/C/y.adf", b"2")
            .add_folder("A/D")
            .build();
        let pvd = descriptors(&image)[0];
        let len = le32(pvd, 132);
        let little = &image[le32(pvd, 140) * 2048..][..len];
        let big = &image[be32(pvd, 148) * 2048..][..len];
        let mut at = 0;
        let mut folders = Vec::new();
        while at < len {
            let id_len = little[at] as usize;
            let location = le32(little, at + 2);
            assert_eq!(location, be32(big, at + 2));
            let parent = u16::from_le_bytes([little[at + 6], little[at + 7]]);
            assert_eq!(parent, u16::from_be_bytes([big[at + 6], big[at + 7]]));
            folders.push((little[at + 8..at + 8 + id_len].to_vec(), location, parent));
            at += 8 + id_len + id_len % 2;
        }
        let ids: Vec<&[u8]> = folders.iter().map(|f| f.0.as_slice()).collect();
        assert_eq!(ids, [&b"\0"[..], b"A", b"B", b"C", b"D"]);
        let parents: Vec<u16> = folders.iter().map(|f| f.2).collect();
        assert_eq!(parents, [1, 1, 1, 2, 2]);
        assert_eq!(folders[3].1, find(&image, pvd, &[b"A", b"C"]).location);
    }

    #[test]
    fn joliet_tree_keeps_the_names_and_shares_the_data() {
        let image = IsoBuilder::new()
            .add_file("Spiele/Turrican II (1991)(Rainbow Arts).adf", b"disk")
            .build();
        let descriptors = descriptors(&image);
        assert_eq!(descriptors.len(), 2);
        let (pvd, svd) = (descriptors[0], descriptors[1]);
        assert_eq!(svd[0], 2);
        assert_eq!(&svd[88..91], b"%/E");
        assert_eq!(&svd[40..58], ucs2("SYNTHETIC").as_slice());
        let long_name = ucs2("Turrican II (1991)(Rainbow Arts).adf;1");
        let joliet = find(&image, svd, &[&ucs2("Spiele"), &long_name]);
        let primary = find(
            &image,
            pvd,
            &[b"SPIELE", b"TURRICAN_II__1991__RAINBOW.ADF;1"],
        );
        assert_eq!(joliet.location, primary.location);
        assert_eq!(content(&image, &joliet), b"disk");
    }

    #[test]
    fn cd32_disc_has_the_trademark_file_in_its_root() {
        let image = IsoBuilder::new().cd32().add_file("Game", b"exe").build();
        let descriptors = descriptors(&image);
        assert_eq!(descriptors.len(), 1);
        let pvd = descriptors[0];
        assert!(!content(&image, &find(&image, pvd, &[b"CD32.TM;1"])).is_empty());
        let startup = find(&image, pvd, &[b"S", b"STARTUP_SEQUENCE.;1"]);
        assert_eq!(content(&image, &startup), b"Game\n");
        assert!(find(&image, pvd, &[b"GAME.;1"]).len == 3);
    }

    #[test]
    fn large_folders_span_several_sectors() {
        let image = (0..100)
            .fold(IsoBuilder::new(), |iso, n| {
                iso.add_file(&format!("Games/Game number {n:03}.adf"), &[n as u8; 10])
            })
            .build();
        let descriptors = descriptors(&image);
        for descriptor in descriptors {
            let games = list(&image, &entry(&descriptor[156..190])).remove(0);
            assert!(games.len > 2048);
            let files = list(&image, &games);
            assert_eq!(files.len(), 100);
            for (n, file) in files.iter().enumerate() {
                assert_eq!(content(&image, file), [n as u8; 10]);
            }
        }
    }
}
