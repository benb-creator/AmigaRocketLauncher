//! The Amiga Fast File System on 512-byte blocks (ADF FAQ sections 4 and 5,
//! http://lclevy.free.fr/adflib/adf_info.html): a root block in the middle of the partition with a
//! hash table of 72 entries, directory and file header blocks in hash chains sorted by block,
//! file extension blocks, data blocks without headers, and a bitmap in which a set bit is a free
//! block. Changed only on `DOS\1` and `DOS\3`: no directory cache, no long names. Read also on
//! the Old File System (`DOS\0`, `DOS\2`, `DOS\4`), whose data blocks start with a header of 24
//! bytes, and with a directory cache, as floppy disks have them.

use std::collections::BTreeSet;
use std::time::{SystemTime, UNIX_EPOCH};

use super::{DiskError, Partition, SECTOR, Sectors, long, set_long};
use crate::text::Encoding;

/// A block of the volume.
type Block = [u8; SECTOR];

/// An FFS volume on a partition, read and changed block by block.
pub struct Volume<'a> {
    disk: &'a mut dyn Sectors,
    /// The disk sector of block 0.
    first: u64,
    blocks: u32,
    reserved: u32,
    root: u32,
    /// International mode: names compare with Latin-1's upper case, not only ASCII's.
    intl: bool,
    /// The Old File System: 488 bytes of data per data block, after a header.
    ofs: bool,
    /// Opened with `open`, not `open_read`.
    writable: bool,
    name: String,
    bitmap: Bitmap,
}

/// The bitmap of free blocks, block `reserved` first; bit 0 of a longword is its lowest block.
struct Bitmap {
    /// The bitmap blocks in order, then the extension blocks that list those past the 25th.
    blocks: Vec<u32>,
    extensions: Vec<u32>,
    /// 127 longwords per bitmap block.
    map: Vec<u32>,
    /// The bitmap blocks changed since the last save.
    changed: BTreeSet<usize>,
}

/// A file, directory or link in a directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Its header block.
    pub block: u32,
    pub name: String,
    pub kind: EntryKind,
    /// Bytes, for a file.
    pub size: u32,
    /// The protection bits; a set `RWED` bit forbids.
    pub protect: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    File,
    Dir,
    /// A hard or soft link.
    Link,
}

/// What a full check of the volume found; damage is an error instead.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Check {
    pub dirs: u32,
    pub files: u32,
    pub links: u32,
    /// Blocks in use by the root, the bitmap, headers, extension and data blocks.
    pub used: u32,
    pub free: u32,
    /// Blocks the bitmap marks as used that nothing uses: lost space, harmless.
    pub lost: u32,
}

/// The blocks a check found in use.
struct Used {
    flags: Vec<bool>,
    reserved: u32,
}

impl Used {
    fn add(&mut self, block: u32) -> Result<(), DiskError> {
        let flag = (block >= self.reserved)
            .then(|| self.flags.get_mut(block as usize))
            .flatten()
            .ok_or_else(|| DiskError::Damaged(format!("a pointer to block {block}")))?;
        if *flag {
            return Err(DiskError::Damaged(format!("block {block} is used twice")));
        }
        *flag = true;
        Ok(())
    }
}

// Block types and the offsets of a header block's fields.
const T_HEADER: u32 = 2;
const T_LIST: u32 = 16;
const ST_ROOT: u32 = 1;
const ST_USERDIR: u32 = 2;
const ST_SOFTLINK: u32 = 3;
const ST_LINKDIR: u32 = 4;
const ST_FILE: u32 = -3i32 as u32;
const ST_LINKFILE: u32 = -4i32 as u32;
const HIGH_SEQ: usize = 8;
const FIRST_DATA: usize = 16;
const TABLE: usize = 24;
const TABLE_SIZE: usize = 72;
const PROTECT: usize = 320;
const BYTE_SIZE: usize = 324;
const DATE: usize = 420;
/// The root's date of the volume's last change; its creation date follows at 484.
const VOLUME_DATE: usize = 472;
const NAME: usize = 432;
const HASH_CHAIN: usize = 496;
const PARENT: usize = 500;
const EXTENSION: usize = 504;
const SEC_TYPE: usize = 508;
/// The header of an OFS data block.
const OFS_DATA: usize = 24;

impl<'a> Volume<'a> {
    /// Opens the volume on `partition`: its boot block, root block and bitmap, with their
    /// checksums. Refuses other file systems than `DOS\1` and `DOS\3`, and a volume whose bitmap
    /// was not validated.
    pub fn open(disk: &'a mut dyn Sectors, partition: &Partition) -> Result<Volume<'a>, DiskError> {
        Volume::mount(disk, partition, true)
    }

    /// Opens the volume on `partition` for reading only: any AmigaDOS file system up to `DOS\5`
    /// by the boot block, also without a valid bitmap. `write_file` and `check` refuse.
    pub fn open_read(
        disk: &'a mut dyn Sectors,
        partition: &Partition,
    ) -> Result<Volume<'a>, DiskError> {
        Volume::mount(disk, partition, false)
    }

    fn mount(
        disk: &'a mut dyn Sectors,
        partition: &Partition,
        writable: bool,
    ) -> Result<Volume<'a>, DiskError> {
        let ffs = |dos_type: u32| match writable {
            true => matches!(dos_type, 0x444F_5301 | 0x444F_5303),
            false => (0x444F_5300..=0x444F_5305).contains(&dos_type),
        };
        if !ffs(partition.dos_type) {
            return Err(DiskError::DosType(partition.dos_type));
        }
        if partition.block_size != SECTOR as u64 {
            return Err(DiskError::Unsupported(format!(
                "blocks of {} bytes",
                partition.block_size
            )));
        }
        if partition.prealloc != 0 {
            return Err(DiskError::Unsupported(
                "blocks kept at a partition's end".into(),
            ));
        }
        let blocks = u32::try_from(partition.blocks)
            .map_err(|_| DiskError::Unsupported("a partition of over 2 TB".into()))?;
        if partition.reserved == 0 || partition.reserved + 2 > blocks {
            return Err(DiskError::Damaged(format!(
                "the partition {}",
                partition.name
            )));
        }
        let mut volume = Volume {
            disk,
            first: partition.first,
            blocks,
            reserved: partition.reserved,
            root: ((u64::from(partition.reserved) + u64::from(blocks) - 1) / 2) as u32,
            intl: false,
            ofs: false,
            writable,
            name: String::new(),
            bitmap: Bitmap {
                blocks: Vec::new(),
                extensions: Vec::new(),
                map: Vec::new(),
                changed: BTreeSet::new(),
            },
        };
        // The file system takes the volume's type from its boot block.
        let boot = volume.read(0)?;
        let dos_type = long(&boot, 0);
        if !ffs(dos_type) {
            return Err(DiskError::DosType(dos_type));
        }
        // Modes 4 and 5 keep a directory cache and compare names as international ones do.
        volume.intl = dos_type & 2 != 0 || dos_type & 7 >= 4;
        volume.ofs = dos_type & 1 == 0;
        let root = volume.header(volume.root)?;
        if long(&root, SEC_TYPE) != ST_ROOT || long(&root, 12) != TABLE_SIZE as u32 {
            return Err(DiskError::Damaged("the root block".into()));
        }
        volume.name = Volume::name_of(&root);
        if !writable {
            return Ok(volume);
        }
        // Without a directory cache the field is unused; the THEA1200's System disk, made with
        // Cloanto's tools, has the first bitmap block there.
        if !matches!(long(&root, EXTENSION), 0) && long(&root, EXTENSION) != long(&root, 316) {
            return Err(DiskError::Unsupported("a directory cache".into()));
        }
        if long(&root, 312) != u32::MAX {
            return Err(DiskError::Unvalidated);
        }

        // 25 bitmap blocks in the root, the others in a chain of extension blocks of 127 each.
        let count = (blocks - partition.reserved).div_ceil(127 * 32) as usize;
        let mut pointers: Vec<u32> = (0..count.min(25))
            .map(|i| long(&root, 316 + i * 4))
            .collect();
        let mut next = long(&root, 416);
        while pointers.len() < count {
            if next < partition.reserved || volume.bitmap.extensions.len() * 127 > count {
                return Err(DiskError::Damaged("the bitmap's extension blocks".into()));
            }
            let extension = volume.read(next)?;
            volume.bitmap.extensions.push(next);
            let more = (count - pointers.len()).min(127);
            pointers.extend((0..more).map(|i| long(&extension, i * 4)));
            next = long(&extension, 508);
        }
        for &pointer in &pointers {
            let block = volume.read(pointer)?;
            if pointer < partition.reserved || Volume::sum(&block) != 0 {
                return Err(DiskError::Damaged(format!("the bitmap block {pointer}")));
            }
            volume
                .bitmap
                .map
                .extend((1..128).map(|i| long(&block, i * 4)));
        }
        volume.bitmap.blocks = pointers;
        Ok(volume)
    }

    /// The volume's name, such as `System`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The root directory.
    pub fn root(&self) -> Entry {
        Entry {
            block: self.root,
            name: self.name.clone(),
            kind: EntryKind::Dir,
            size: 0,
            protect: 0,
        }
    }

    /// The entries of a directory, in hash table order.
    pub fn list(&mut self, dir: &Entry) -> Result<Vec<Entry>, DiskError> {
        let table = self.header(dir.block)?;
        let mut entries = Vec::new();
        for slot in 0..TABLE_SIZE {
            let mut next = long(&table, TABLE + slot * 4);
            while next != 0 {
                let header = self.header(next)?;
                entries.push(Volume::entry(next, &header)?);
                if entries.len() > self.blocks as usize {
                    return Err(DiskError::Damaged("a hash chain".into()));
                }
                next = long(&header, HASH_CHAIN);
            }
        }
        Ok(entries)
    }

    /// The entry at a path such as `S/User-Startup`, names compared without case.
    pub fn find(&mut self, path: &str) -> Result<Option<Entry>, DiskError> {
        let mut entry = self.root();
        for name in path.split('/').filter(|name| !name.is_empty()) {
            let Some(name) = latin1(name) else {
                return Ok(None);
            };
            match self.lookup(entry.block, &name)? {
                Some((block, header)) => entry = Volume::entry(block, &header)?,
                None => return Ok(None),
            }
        }
        Ok(Some(entry))
    }

    /// A file's contents.
    pub fn read_file(&mut self, file: &Entry) -> Result<Vec<u8>, DiskError> {
        let header = self.header(file.block)?;
        if long(&header, SEC_TYPE) != ST_FILE {
            return Err(DiskError::NotAFile(file.name.clone()));
        }
        let (data, _) = self.file_blocks(file.block, &header)?;
        let size = long(&header, BYTE_SIZE) as usize;
        let mut bytes = Vec::with_capacity(size);
        for block in data {
            let block = self.read(block)?;
            match self.ofs {
                // Type 8, then the file's header block; the size of the data at 12.
                true if long(&block, 0) == 8 && long(&block, 4) == file.block => {
                    let used = (long(&block, 12) as usize).min(SECTOR - OFS_DATA);
                    bytes.extend_from_slice(&block[OFS_DATA..OFS_DATA + used]);
                }
                true => return Err(DiskError::Damaged(format!("the file {}", file.name))),
                false => bytes.extend_from_slice(&block),
            }
        }
        if bytes.len() < size {
            return Err(DiskError::Damaged(format!("the file {}", file.name)));
        }
        bytes.truncate(size);
        Ok(bytes)
    }

    /// Replaces the contents of the file `name` in `dir`, or creates it. The file gets `protect`
    /// without the archive bit, as a write gives, and the date `when`; a new file goes into its
    /// hash chain by block number and dates the directory. The blocks of the old contents are used
    /// again, more are taken from the bitmap after them, and those left over are freed. The
    /// volume's date of change is set.
    pub fn write_file(
        &mut self,
        dir: &Entry,
        name: &str,
        bytes: &[u8],
        protect: u32,
        when: SystemTime,
    ) -> Result<Entry, DiskError> {
        if !self.writable {
            return Err(DiskError::Unsupported(
                "writing to a volume opened for reading".into(),
            ));
        }
        let invalid = || DiskError::Unsupported(format!("the file name {name}"));
        let encoded = latin1(name).ok_or_else(invalid)?;
        if encoded.is_empty()
            || encoded.len() > 30
            || encoded.contains(&b':')
            || encoded.contains(&b'/')
        {
            return Err(invalid());
        }
        if dir.kind != EntryKind::Dir {
            return Err(DiskError::Damaged(format!(
                "{} is not a directory",
                dir.name
            )));
        }
        if u32::try_from(bytes.len()).is_err() {
            return Err(DiskError::Full);
        }
        let stamp = Volume::stamp(when);
        let (key, mut header, mut data, mut extensions) = match self.lookup(dir.block, &encoded)? {
            Some((key, header)) if long(&header, SEC_TYPE) == ST_FILE => {
                let (data, extensions) = self.file_blocks(key, &header)?;
                (key, header, data, extensions)
            }
            Some(_) => return Err(DiskError::NotAFile(name.into())),
            None => {
                let (key, header) = self.add_header(dir.block, &encoded, ST_FILE, stamp)?;
                (key, header, Vec::new(), Vec::new())
            }
        };

        let count = bytes.len().div_ceil(SECTOR);
        let extension_count = count.saturating_sub(TABLE_SIZE).div_ceil(TABLE_SIZE);
        for block in data.split_off(count.min(data.len())) {
            self.release(block);
        }
        for block in extensions.split_off(extension_count.min(extensions.len())) {
            self.release(block);
        }
        while data.len() < count {
            let near = data.last().copied().unwrap_or(key);
            data.push(self.allocate(near)?);
        }
        while extensions.len() < extension_count {
            let near = extensions.last().copied().unwrap_or(data[TABLE_SIZE - 1]);
            extensions.push(self.allocate(near)?);
        }

        for (chunk, &block) in bytes.chunks(SECTOR).zip(&data) {
            let mut sector = [0u8; SECTOR];
            sector[..chunk.len()].copy_from_slice(chunk);
            self.write(block, &sector)?;
        }
        Volume::set_table(&mut header, &data[..count.min(TABLE_SIZE)]);
        set_long(&mut header, FIRST_DATA, data.first().copied().unwrap_or(0));
        set_long(&mut header, PROTECT, protect & !0x10);
        set_long(&mut header, BYTE_SIZE, bytes.len() as u32);
        Volume::set_date(&mut header, DATE, stamp);
        set_long(
            &mut header,
            EXTENSION,
            extensions.first().copied().unwrap_or(0),
        );
        self.write_header(key, &mut header)?;
        for (index, &block) in extensions.iter().enumerate() {
            let start = (index + 1) * TABLE_SIZE;
            let mut extension = [0u8; SECTOR];
            set_long(&mut extension, 0, T_LIST);
            set_long(&mut extension, 4, block);
            Volume::set_table(&mut extension, &data[start..count.min(start + TABLE_SIZE)]);
            set_long(&mut extension, PARENT, key);
            set_long(
                &mut extension,
                EXTENSION,
                extensions.get(index + 1).copied().unwrap_or(0),
            );
            set_long(&mut extension, SEC_TYPE, ST_FILE);
            self.write_header(block, &mut extension)?;
        }

        let mut root = self.header(self.root)?;
        Volume::set_date(&mut root, VOLUME_DATE, stamp);
        self.write_header(self.root, &mut root)?;
        self.save_bitmap()?;
        Volume::entry(key, &header)
    }

    /// Walks every directory from the root and checks each block's checksum, type and pointers,
    /// that every name sits in its hash chain, that no block is used twice, that each file has the
    /// blocks its size needs, and that the bitmap marks every block in use as used.
    pub fn check(&mut self) -> Result<Check, DiskError> {
        if !self.writable {
            return Err(DiskError::Unsupported(
                "checking a volume opened for reading".into(),
            ));
        }
        let mut used = Used {
            flags: vec![false; self.blocks as usize],
            reserved: self.reserved,
        };
        let mut check = Check::default();
        used.add(self.root)?;
        for &block in self.bitmap.blocks.iter().chain(&self.bitmap.extensions) {
            used.add(block)?;
        }
        let mut dirs = vec![self.root];
        while let Some(dir) = dirs.pop() {
            let table = self.header(dir)?;
            if dir != self.root && long(&table, EXTENSION) != 0 {
                return Err(DiskError::Unsupported("a directory cache".into()));
            }
            for slot in 0..TABLE_SIZE {
                let mut next = long(&table, TABLE + slot * 4);
                while next != 0 {
                    // A block seen before ends here, so a loop in a chain is found too.
                    used.add(next)?;
                    let header = self.header(next)?;
                    let name = &header[NAME + 1..NAME + 1 + usize::from(header[NAME]).min(30)];
                    if long(&header, PARENT) != dir || self.hash(name) != slot {
                        return Err(DiskError::Damaged(format!("the entry at block {next}")));
                    }
                    match long(&header, SEC_TYPE) {
                        ST_USERDIR => {
                            check.dirs += 1;
                            dirs.push(next);
                        }
                        ST_FILE => {
                            check.files += 1;
                            let (data, extensions) = self.file_blocks(next, &header)?;
                            for block in data.into_iter().chain(extensions) {
                                used.add(block)?;
                            }
                        }
                        ST_SOFTLINK | ST_LINKDIR | ST_LINKFILE => check.links += 1,
                        _ => return Err(DiskError::Damaged(format!("the entry at block {next}"))),
                    }
                    next = long(&header, HASH_CHAIN);
                }
            }
        }
        for block in self.reserved..self.blocks {
            let index = block - self.reserved;
            let free = self.bitmap.map[(index / 32) as usize] & (1 << (index % 32)) != 0;
            match (used.flags[block as usize], free) {
                (true, true) => {
                    return Err(DiskError::Damaged(format!(
                        "block {block} is in use but marked free"
                    )));
                }
                (true, false) => check.used += 1,
                (false, true) => check.free += 1,
                (false, false) => check.lost += 1,
            }
        }
        Ok(check)
    }

    /// Finds `name` in the directory's hash chain.
    fn lookup(&mut self, dir: u32, name: &[u8]) -> Result<Option<(u32, Block)>, DiskError> {
        let table = self.header(dir)?;
        let kind = long(&table, SEC_TYPE);
        if kind != ST_ROOT && kind != ST_USERDIR {
            return Ok(None);
        }
        let mut next = long(&table, TABLE + self.hash(name) * 4);
        let mut steps = 0;
        while next != 0 {
            let header = self.header(next)?;
            let other = &header[NAME + 1..NAME + 1 + usize::from(header[NAME]).min(30)];
            if other.len() == name.len()
                && (other.iter().zip(name)).all(|(&a, &b)| self.upper(a) == self.upper(b))
            {
                return Ok(Some((next, header)));
            }
            steps += 1;
            if steps > self.blocks {
                return Err(DiskError::Damaged("a hash chain".into()));
            }
            next = long(&header, HASH_CHAIN);
        }
        Ok(None)
    }

    /// A new header block in `dir`, linked into its hash chain and dating the directory; written
    /// by the caller once its other fields are set.
    fn add_header(
        &mut self,
        dir: u32,
        name: &[u8],
        kind: u32,
        stamp: [u32; 3],
    ) -> Result<(u32, Block), DiskError> {
        let key = self.allocate(dir)?;
        let mut header = [0u8; SECTOR];
        set_long(&mut header, 0, T_HEADER);
        set_long(&mut header, 4, key);
        header[NAME] = name.len() as u8;
        header[NAME + 1..NAME + 1 + name.len()].copy_from_slice(name);
        Volume::set_date(&mut header, DATE, stamp);
        set_long(&mut header, PARENT, dir);
        set_long(&mut header, SEC_TYPE, kind);
        self.link(dir, key, name, &mut header)?;
        let mut table = self.header(dir)?;
        Volume::set_date(&mut table, DATE, stamp);
        self.write_header(dir, &mut table)?;
        Ok((key, header))
    }

    /// Puts a new header into its directory's hash chain, which FFS keeps sorted by block.
    fn link(
        &mut self,
        dir: u32,
        key: u32,
        name: &[u8],
        header: &mut Block,
    ) -> Result<(), DiskError> {
        let slot = TABLE + self.hash(name) * 4;
        let mut table = self.header(dir)?;
        let head = long(&table, slot);
        if head == 0 || key < head {
            set_long(header, HASH_CHAIN, head);
            set_long(&mut table, slot, key);
            return self.write_header(dir, &mut table);
        }
        let mut previous = head;
        loop {
            let mut entry = self.header(previous)?;
            let next = long(&entry, HASH_CHAIN);
            if next == 0 || next > key {
                set_long(header, HASH_CHAIN, next);
                set_long(&mut entry, HASH_CHAIN, key);
                return self.write_header(previous, &mut entry);
            }
            previous = next;
        }
    }

    /// The data blocks of a file in order, and its extension blocks, checked.
    fn file_blocks(&mut self, key: u32, header: &Block) -> Result<(Vec<u32>, Vec<u32>), DiskError> {
        let damaged = || DiskError::Damaged(format!("the file at block {key}"));
        let (mut data, mut extensions) = (Vec::new(), Vec::new());
        let mut table = *header;
        loop {
            let high = long(&table, HIGH_SEQ) as usize;
            if high > TABLE_SIZE {
                return Err(damaged());
            }
            data.extend((0..high).map(|i| long(&table, TABLE + (TABLE_SIZE - 1 - i) * 4)));
            let next = long(&table, EXTENSION);
            if next == 0 {
                break;
            }
            if high != TABLE_SIZE || extensions.len() > self.blocks as usize {
                return Err(damaged());
            }
            table = self.read(next)?;
            if Volume::sum(&table) != 0
                || long(&table, 0) != T_LIST
                || long(&table, 4) != next
                || long(&table, PARENT) != key
                || long(&table, SEC_TYPE) != ST_FILE
            {
                return Err(damaged());
            }
            extensions.push(next);
        }
        let per_block = if self.ofs { SECTOR - OFS_DATA } else { SECTOR };
        if data.len() != (long(header, BYTE_SIZE) as usize).div_ceil(per_block) {
            return Err(damaged());
        }
        Ok((data, extensions))
    }

    /// The bitmap's first free block from `near` on, wrapping round; marked as used.
    fn allocate(&mut self, near: u32) -> Result<u32, DiskError> {
        let count = self.blocks - self.reserved;
        let start = near.saturating_sub(self.reserved).min(count - 1);
        let map = &mut self.bitmap.map;
        let index = (start..count)
            .chain(0..start)
            .find(|&index| map[(index / 32) as usize] & (1 << (index % 32)) != 0)
            .ok_or(DiskError::Full)?;
        map[(index / 32) as usize] &= !(1 << (index % 32));
        self.bitmap.changed.insert((index / 32 / 127) as usize);
        Ok(index + self.reserved)
    }

    /// Marks a block as free.
    fn release(&mut self, block: u32) {
        let index = block - self.reserved;
        self.bitmap.map[(index / 32) as usize] |= 1 << (index % 32);
        self.bitmap.changed.insert((index / 32 / 127) as usize);
    }

    fn save_bitmap(&mut self) -> Result<(), DiskError> {
        for index in std::mem::take(&mut self.bitmap.changed) {
            let mut block = [0u8; SECTOR];
            for (i, &word) in self.bitmap.map[index * 127..(index + 1) * 127]
                .iter()
                .enumerate()
            {
                set_long(&mut block, 4 + i * 4, word);
            }
            // Its checksum is the first longword.
            let sum = Volume::sum(&block).wrapping_neg();
            set_long(&mut block, 0, sum);
            self.write(self.bitmap.blocks[index], &block)?;
        }
        Ok(())
    }

    /// A header block (root, directory, file or link), checked: checksum, type and own number.
    fn header(&mut self, key: u32) -> Result<Block, DiskError> {
        let block = self.read(key)?;
        let own = long(&block, 4) == key || (key == self.root && long(&block, 4) == 0);
        if Volume::sum(&block) != 0 || long(&block, 0) != T_HEADER || !own {
            return Err(DiskError::Damaged(format!("the header block {key}")));
        }
        Ok(block)
    }

    /// Sets the checksum of a header or extension block and writes it.
    fn write_header(&mut self, key: u32, block: &mut Block) -> Result<(), DiskError> {
        set_long(block, 20, 0);
        let sum = Volume::sum(block).wrapping_neg();
        set_long(block, 20, sum);
        self.write(key, block)
    }

    fn read(&mut self, key: u32) -> Result<Block, DiskError> {
        if key >= self.blocks {
            return Err(DiskError::Damaged(format!("a pointer to block {key}")));
        }
        let mut block = [0u8; SECTOR];
        self.disk.read(self.first + u64::from(key), &mut block)?;
        Ok(block)
    }

    fn write(&mut self, key: u32, block: &Block) -> Result<(), DiskError> {
        if key < self.reserved || key >= self.blocks {
            return Err(DiskError::Damaged(format!("a pointer to block {key}")));
        }
        self.disk.write(self.first + u64::from(key), block)
    }

    /// The table of block pointers of a header or extension block: the first at the end.
    fn set_table(block: &mut Block, pointers: &[u32]) {
        block[TABLE..TABLE + TABLE_SIZE * 4].fill(0);
        for (i, &pointer) in pointers.iter().enumerate() {
            set_long(block, TABLE + (TABLE_SIZE - 1 - i) * 4, pointer);
        }
        set_long(block, HIGH_SEQ, pointers.len() as u32);
    }

    /// The sum of a block's longwords; zero for a block with a valid checksum.
    fn sum(block: &Block) -> u32 {
        (0..SECTOR / 4).fold(0u32, |sum, i| sum.wrapping_add(long(block, i * 4)))
    }

    /// The slot of a name in a hash table.
    fn hash(&self, name: &[u8]) -> usize {
        let hash = name.iter().fold(name.len() as u32, |hash, &c| {
            (hash * 13 + u32::from(self.upper(c))) & 0x7ff
        });
        hash as usize % TABLE_SIZE
    }

    fn upper(&self, c: u8) -> u8 {
        match c {
            b'a'..=b'z' => c - 32,
            224..=254 if self.intl && c != 247 => c - 32,
            _ => c,
        }
    }

    fn entry(block: u32, header: &Block) -> Result<Entry, DiskError> {
        let kind = match long(header, SEC_TYPE) {
            ST_FILE => EntryKind::File,
            ST_USERDIR => EntryKind::Dir,
            ST_SOFTLINK | ST_LINKDIR | ST_LINKFILE => EntryKind::Link,
            _ => return Err(DiskError::Damaged(format!("the entry at block {block}"))),
        };
        Ok(Entry {
            block,
            name: Volume::name_of(header),
            kind,
            size: long(header, BYTE_SIZE),
            protect: long(header, PROTECT),
        })
    }

    fn name_of(header: &Block) -> String {
        let len = usize::from(header[NAME]).min(30);
        Encoding::Latin1.decode(&header[NAME + 1..NAME + 1 + len])
    }

    /// An AmigaDOS date: days since 1978-01-01, minutes since midnight, ticks of 1/50 s.
    fn stamp(when: SystemTime) -> [u32; 3] {
        let since = when.duration_since(UNIX_EPOCH).unwrap_or_default();
        // 1978-01-01 is 2,922 days after 1970-01-01.
        let seconds = since.as_secs().saturating_sub(2922 * 86_400);
        [
            (seconds / 86_400) as u32,
            (seconds % 86_400 / 60) as u32,
            (seconds % 60 * 50) as u32 + since.subsec_millis() / 20,
        ]
    }

    fn set_date(block: &mut Block, at: usize, [days, minutes, ticks]: [u32; 3]) {
        set_long(block, at, days);
        set_long(block, at + 4, minutes);
        set_long(block, at + 8, ticks);
    }
}

/// A name in Latin-1, as AmigaDOS stores it; none if it has other characters.
fn latin1(name: &str) -> Option<Vec<u8>> {
    name.chars()
        .map(|c| u8::try_from(u32::from(c)).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;
    use std::time::Duration;

    use arl_testkit::{HardDiskBuilder, RdbPart};

    use super::super::{Rdb, Vhd};
    use super::*;

    type Disk = Vhd<Cursor<Vec<u8>>>;

    fn open(builder: HardDiskBuilder) -> (Disk, Partition) {
        let mut vhd = Vhd::open(Cursor::new(builder.build())).unwrap();
        let partition = Rdb::read(&mut vhd).unwrap().boot().unwrap().clone();
        (vhd, partition)
    }

    fn when() -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(1_797_000_000)
    }

    fn text(len: usize) -> Vec<u8> {
        (0..len).map(|i| (i % 251) as u8).collect()
    }

    #[test]
    fn a_volume_lists_and_reads_its_files() {
        let (mut vhd, partition) = open(
            HardDiskBuilder::new()
                .file("S/Startup-Sequence", b"Execute S:User-Startup\n")
                .file("S/user-startup", b"; empty\n")
                .file("C/Big", &text(100 * 512 + 7))
                .dir("Prefs/Env-Archive"),
        );
        let mut volume = Volume::open(&mut vhd, &partition).unwrap();
        assert_eq!(volume.name(), "System");
        let root = volume.root();
        let mut names: Vec<String> = (volume.list(&root).unwrap().into_iter())
            .map(|entry| entry.name)
            .collect();
        names.sort();
        assert_eq!(names, ["C", "Prefs", "S"]);
        let startup = volume.find("s/USER-STARTUP").unwrap().unwrap();
        assert_eq!(startup.kind, EntryKind::File);
        assert_eq!(volume.read_file(&startup).unwrap(), b"; empty\n");
        let big = volume.find("C/Big").unwrap().unwrap();
        assert_eq!(volume.read_file(&big).unwrap(), text(100 * 512 + 7));
        assert!(volume.find("S/Missing").unwrap().is_none());
        assert!(volume.find("S/Startup-Sequence/More").unwrap().is_none());
        let check = volume.check().unwrap();
        assert_eq!((check.dirs, check.files, check.lost), (4, 3, 0));
    }

    #[test]
    fn a_replaced_file_keeps_its_header_and_the_disk_stays_whole() {
        for builder in [HardDiskBuilder::new(), HardDiskBuilder::new().fixed()] {
            let (mut vhd, partition) = open(builder.file("S/User-Startup", b"; old\n"));
            let mut volume = Volume::open(&mut vhd, &partition).unwrap();
            let before = volume.find("S/User-Startup").unwrap().unwrap();
            let used = volume.check().unwrap().used;
            let s = volume.find("S").unwrap().unwrap();
            let after = (volume.write_file(&s, "user-startup", &text(1100), 0, when())).unwrap();
            assert_eq!(after.block, before.block);
            assert_eq!(after.name, "User-Startup");
            assert_eq!(volume.check().unwrap().used, used + 2);

            let image = vhd.into_inner().unwrap().into_inner();
            let mut vhd = Vhd::open(Cursor::new(image)).unwrap();
            let mut volume = Volume::open(&mut vhd, &partition).unwrap();
            let file = volume.find("S/User-Startup").unwrap().unwrap();
            assert_eq!(volume.read_file(&file).unwrap(), text(1100));
            assert_eq!(volume.check().unwrap().lost, 0);
        }
    }

    #[test]
    fn a_file_grows_past_its_header_and_shrinks_again() {
        let (mut vhd, partition) = open(HardDiskBuilder::new().file("S/User-Startup", b"x"));
        let mut volume = Volume::open(&mut vhd, &partition).unwrap();
        let free = volume.check().unwrap().free as usize;
        let s = volume.find("S").unwrap().unwrap();
        for (blocks, len) in [
            (200usize, 200 * 512),
            (73, 72 * 512 + 1),
            (1, 3),
            (0, 0),
            (145, 145 * 512),
        ] {
            let bytes = text(len);
            volume
                .write_file(&s, "User-Startup", &bytes, 0, when())
                .unwrap();
            let file = volume.find("S/User-Startup").unwrap().unwrap();
            assert_eq!(volume.read_file(&file).unwrap(), bytes);
            let check = volume.check().unwrap();
            let extensions = blocks.saturating_sub(72).div_ceil(72);
            assert_eq!(
                check.free as usize,
                free + 1 - blocks - extensions,
                "{blocks} blocks"
            );
            assert_eq!(check.lost, 0);
        }
    }

    #[test]
    fn new_files_go_into_hash_chains_sorted_by_block() {
        let (mut vhd, partition) = open(HardDiskBuilder::new().dir("S"));
        let mut volume = Volume::open(&mut vhd, &partition).unwrap();
        let s = volume.find("S").unwrap().unwrap();
        // The same slot (ADF FAQ 4.2.1).
        let slot = volume.hash(b"file_1a");
        assert_eq!(volume.hash(b"file_24"), slot);
        assert_eq!(volume.hash(b"file_5u"), slot);
        // The filler's blocks, freed, come before file_1a's header: file_24 goes in at the head,
        // file_5u between the two.
        volume
            .write_file(&s, "filler", &text(4 * 512), 0, when())
            .unwrap();
        volume.write_file(&s, "file_1a", b"1", 0, when()).unwrap();
        volume.write_file(&s, "filler", b"", 0, when()).unwrap();
        volume.write_file(&s, "file_24", b"2", 0, when()).unwrap();
        volume.write_file(&s, "file_5u", b"3", 0, when()).unwrap();
        let mut keys = Vec::new();
        let mut next = long(&volume.header(s.block).unwrap(), TABLE + slot * 4);
        while next != 0 {
            keys.push(next);
            next = long(&volume.header(next).unwrap(), HASH_CHAIN);
        }
        let first_1a = volume.find("S/FILE_1A").unwrap().unwrap().block;
        assert_eq!(keys.len(), 3);
        assert!(keys.is_sorted());
        assert_eq!(keys[2], first_1a);
        for (name, bytes) in [("FILE_1A", b"1"), ("File_24", b"2"), ("file_5U", b"3")] {
            let file = volume.find(&format!("S/{name}")).unwrap().unwrap();
            assert_eq!(volume.read_file(&file).unwrap(), bytes);
        }
        let check = volume.check().unwrap();
        assert_eq!((check.files, check.lost), (4, 0));
    }

    #[test]
    fn a_write_dates_the_file_the_directory_and_the_volume() {
        let (mut vhd, partition) = open(HardDiskBuilder::new().file("S/User-Startup", b"x"));
        let mut volume = Volume::open(&mut vhd, &partition).unwrap();
        let s = volume.find("S").unwrap().unwrap();
        let file = volume
            .write_file(&s, "User-Startup", b"y", 0x52, when())
            .unwrap();
        assert_eq!(file.protect, 0x42);
        let [days, minutes, ticks] = Volume::stamp(when());
        let header = volume.header(file.block).unwrap();
        assert_eq!(
            [
                long(&header, DATE),
                long(&header, DATE + 4),
                long(&header, DATE + 8)
            ],
            [days, minutes, ticks]
        );
        let root = volume.header(volume.root).unwrap();
        assert_eq!(long(&root, VOLUME_DATE), days);
        assert_eq!(long(&root, 484), 17_000, "the creation date stays");
        // A changed file leaves its directory's date; a new one changes it.
        assert_eq!(long(&volume.header(s.block).unwrap(), DATE), 17_000);
        volume
            .write_file(&s, "User-Startup.pre-arl", b"x", 0, when())
            .unwrap();
        assert_eq!(long(&volume.header(s.block).unwrap(), DATE), days);
    }

    #[test]
    fn dates_count_from_1978() {
        let when = UNIX_EPOCH + Duration::from_millis((2923 * 86_400 + 60) * 1000 + 500);
        assert_eq!(Volume::stamp(when), [1, 1, 25]);
    }

    #[test]
    fn international_names_compare_by_the_volume_type() {
        let (mut vhd, partition) = open(
            HardDiskBuilder::new()
                .boot_type(0x444F_5303)
                .file("Ärger", b"1"),
        );
        let mut volume = Volume::open(&mut vhd, &partition).unwrap();
        assert!(volume.find("ärger").unwrap().is_some());
        volume.check().unwrap();

        let (mut vhd, partition) = open(HardDiskBuilder::new().file("Ärger", b"1"));
        let mut volume = Volume::open(&mut vhd, &partition).unwrap();
        assert!(volume.find("ärger").unwrap().is_none());
        assert!(volume.find("ÄRGER").unwrap().is_some());
        volume.check().unwrap();
    }

    #[test]
    fn a_large_volume_has_bitmap_extension_blocks() {
        // 105,536 blocks need 26 bitmap blocks, one past the root's 25.
        let (mut vhd, partition) = open(HardDiskBuilder::new().cylinders(3300).file("S/A", b"a"));
        let mut volume = Volume::open(&mut vhd, &partition).unwrap();
        assert_eq!(
            (volume.bitmap.blocks.len(), volume.bitmap.extensions.len()),
            (26, 1)
        );
        let check = volume.check().unwrap();
        assert_eq!(check.used + check.free, 105_536 - 2);
        // A block past the 25th bitmap block, marked used through the extension.
        volume.allocate(105_000).unwrap();
        volume.save_bitmap().unwrap();
        drop(volume);
        let mut volume = Volume::open(&mut vhd, &partition).unwrap();
        assert_eq!(volume.check().unwrap().lost, 1);
    }

    #[test]
    fn other_file_systems_are_refused() {
        let cache = RdbPart {
            name: "DH0",
            dos_type: 0x444F_5305,
            low: 2,
            high: 127,
            bootable: true,
            priority: 0,
        };
        let (mut vhd, partition) = open(HardDiskBuilder::new().part(cache));
        assert!(matches!(
            Volume::open(&mut vhd, &partition),
            Err(DiskError::DosType(0x444F_5305))
        ));
        for boot in [0x444F_5300, 0x444F_5305, 0x444F_5307] {
            let (mut vhd, partition) = open(HardDiskBuilder::new().boot_type(boot));
            assert!(matches!(
                Volume::open(&mut vhd, &partition),
                Err(DiskError::DosType(_))
            ));
        }
        // A root pointing to a directory cache block.
        let (mut vhd, partition) = open(HardDiskBuilder::new());
        let mut volume = Volume::open(&mut vhd, &partition).unwrap();
        let root = volume.root;
        let mut block = volume.header(root).unwrap();
        set_long(&mut block, EXTENSION, root + 100);
        volume.write_header(root, &mut block).unwrap();
        drop(volume);
        assert!(matches!(
            Volume::open(&mut vhd, &partition),
            Err(DiskError::Unsupported(_))
        ));
    }

    #[test]
    fn a_volume_opened_for_reading_takes_ofs_and_refuses_changes() {
        let mut adf = HardDiskBuilder::new()
            .boot_type(0x444F_5300)
            .file("c/Run", &text(1000))
            .adf();
        let partition = Partition::floppy(1760, 0x444F_5300);
        assert!(matches!(
            Volume::open(&mut adf, &partition),
            Err(DiskError::DosType(0x444F_5300))
        ));
        let mut volume = Volume::open_read(&mut adf, &partition).unwrap();
        let run = volume.find("C/run").unwrap().unwrap();
        assert_eq!(volume.read_file(&run).unwrap(), text(1000));
        let root = volume.root();
        assert!(matches!(
            volume.write_file(&root, "x", b"", 0, when()),
            Err(DiskError::Unsupported(_))
        ));
        assert!(matches!(volume.check(), Err(DiskError::Unsupported(_))));
    }

    #[test]
    fn a_volume_not_validated_is_refused() {
        let (mut vhd, partition) = open(HardDiskBuilder::new());
        let mut volume = Volume::open(&mut vhd, &partition).unwrap();
        let root = volume.root;
        let mut block = volume.header(root).unwrap();
        set_long(&mut block, 312, 0);
        volume.write_header(root, &mut block).unwrap();
        drop(volume);
        assert!(matches!(
            Volume::open(&mut vhd, &partition),
            Err(DiskError::Unvalidated)
        ));
    }

    #[test]
    fn damage_is_found() {
        let builder = HardDiskBuilder::new().file("S/User-Startup", b"x");

        let (mut vhd, partition) = open(builder.clone());
        let mut volume = Volume::open(&mut vhd, &partition).unwrap();
        let file = volume.find("S/User-Startup").unwrap().unwrap();
        let mut block = volume.read(file.block).unwrap();
        block[300] ^= 1;
        volume.write(file.block, &block).unwrap();
        assert!(matches!(volume.check(), Err(DiskError::Damaged(_))));
        assert!(matches!(
            volume.read_file(&file),
            Err(DiskError::Damaged(_))
        ));

        // A block in use that the bitmap marks free.
        let (mut vhd, partition) = open(builder.clone());
        let mut volume = Volume::open(&mut vhd, &partition).unwrap();
        let file = volume.find("S/User-Startup").unwrap().unwrap();
        let data = long(&volume.header(file.block).unwrap(), TABLE + 71 * 4);
        volume.release(data);
        volume.save_bitmap().unwrap();
        assert!(matches!(volume.check(), Err(DiskError::Damaged(_))));

        // A file whose size needs more blocks than it has.
        let (mut vhd, partition) = open(builder.clone());
        let mut volume = Volume::open(&mut vhd, &partition).unwrap();
        let mut header = volume.header(file.block).unwrap();
        set_long(&mut header, BYTE_SIZE, 513);
        volume.write_header(file.block, &mut header).unwrap();
        assert!(matches!(volume.check(), Err(DiskError::Damaged(_))));

        // A block marked used that nothing uses is lost space, not damage.
        let (mut vhd, partition) = open(builder);
        let mut volume = Volume::open(&mut vhd, &partition).unwrap();
        volume.allocate(volume.root).unwrap();
        volume.save_bitmap().unwrap();
        assert_eq!(volume.check().unwrap().lost, 1);
    }

    #[test]
    fn a_full_volume_is_refused() {
        // 6 cylinders: 192 blocks.
        let builder = HardDiskBuilder::new()
            .cylinders(8)
            .file("S/User-Startup", b"x");
        let (mut vhd, partition) = open(builder);
        let mut volume = Volume::open(&mut vhd, &partition).unwrap();
        let s = volume.find("S").unwrap().unwrap();
        assert!(matches!(
            volume.write_file(&s, "User-Startup", &text(200 * 512), 0, when()),
            Err(DiskError::Full)
        ));
    }

    #[test]
    fn a_directory_is_not_replaced_by_a_file() {
        let (mut vhd, partition) = open(HardDiskBuilder::new().dir("S/User-Startup"));
        let mut volume = Volume::open(&mut vhd, &partition).unwrap();
        let s = volume.find("S").unwrap().unwrap();
        assert!(matches!(
            volume.write_file(&s, "User-Startup", b"x", 0, when()),
            Err(DiskError::NotAFile(_))
        ));
    }
}
