//! `HardDiskBuilder`: Amiga hard disk images as the THEA1200 keeps its Workbench disks: a dynamic
//! (or fixed) VHD holding a Rigid Disk Block and an FFS partition with directories and files.

use std::collections::BTreeMap;

use crate::util::{block_checksum, latin1, set_u32};

const SECTOR: usize = 512;
/// One head of 32 sectors per cylinder, like `thea1200_system.vhd`.
const PER_CYLINDER: u32 = 32;

/// A partition of the Rigid Disk Block, on cylinders `low` to `high`.
#[derive(Clone, Debug)]
pub struct RdbPart {
    pub name: &'static str,
    pub dos_type: u32,
    pub low: u32,
    pub high: u32,
    pub bootable: bool,
    pub priority: i32,
}

/// Builds a VHD. By default a dynamic VHD of 128 cylinders (2 MB) in blocks of 512 KB, with one
/// bootable partition `DH0` (`DOS\3`) from cylinder 2, whose boot block says `DOS\1`, as on the
/// THEA1200, and an empty volume "System".
#[derive(Clone, Debug)]
pub struct HardDiskBuilder {
    fixed: bool,
    cylinders: u32,
    block: u32,
    rdb: bool,
    parts: Vec<RdbPart>,
    boot_type: u32,
    volume: String,
    /// Paths with `/`; a directory has no contents.
    entries: Vec<(String, Option<Vec<u8>>)>,
}

impl HardDiskBuilder {
    pub fn new() -> HardDiskBuilder {
        HardDiskBuilder {
            fixed: false,
            cylinders: 128,
            block: 512 * 1024,
            rdb: true,
            parts: Vec::new(),
            boot_type: 0x444F_5301,
            volume: "System".to_string(),
            entries: Vec::new(),
        }
    }

    /// A fixed VHD: the sectors, then the footer.
    pub fn fixed(mut self) -> HardDiskBuilder {
        self.fixed = true;
        self
    }

    /// The disk's size in cylinders of 32 sectors.
    pub fn cylinders(mut self, cylinders: u32) -> HardDiskBuilder {
        self.cylinders = cylinders;
        self
    }

    /// Bytes per block of a dynamic VHD.
    pub fn vhd_block(mut self, bytes: u32) -> HardDiskBuilder {
        self.block = bytes;
        self
    }

    /// Only zeros: no Rigid Disk Block, no file system.
    pub fn blank(mut self) -> HardDiskBuilder {
        self.rdb = false;
        self
    }

    /// Adds a partition; the first is formatted and gets the files. Without any, the default one.
    pub fn part(mut self, part: RdbPart) -> HardDiskBuilder {
        self.parts.push(part);
        self
    }

    /// The DOS type in the first partition's boot block.
    pub fn boot_type(mut self, dos_type: u32) -> HardDiskBuilder {
        self.boot_type = dos_type;
        self
    }

    /// An empty directory; parents are made as needed.
    pub fn dir(mut self, path: &str) -> HardDiskBuilder {
        self.entries.push((path.to_string(), None));
        self
    }

    /// A file; parents are made as needed.
    pub fn file(mut self, path: &str, bytes: &[u8]) -> HardDiskBuilder {
        self.entries.push((path.to_string(), Some(bytes.to_vec())));
        self
    }

    /// An ADF of a double-density floppy (1,760 blocks, 880 KB) formatted like the partition:
    /// the boot type and volume name, the directories and files. A boot type with bit 0 clear
    /// (`DOS\0`, `DOS\2`) gives the Old File System, whose data blocks have a 24-byte header.
    pub fn adf(&self) -> Vec<u8> {
        const BLOCKS: u32 = 1760;
        let mut image = vec![0u8; BLOCKS as usize * SECTOR];
        for (block, data) in self.format(BLOCKS) {
            image[block as usize * SECTOR..][..SECTOR].copy_from_slice(&data);
        }
        image
    }

    /// The volume's name; "System" by default.
    pub fn volume(mut self, name: &str) -> HardDiskBuilder {
        self.volume = name.to_string();
        self
    }

    pub fn build(&self) -> Vec<u8> {
        let sectors = u64::from(self.cylinders * PER_CYLINDER);
        let mut disk = BTreeMap::new();
        if self.rdb {
            let parts = match self.parts.is_empty() {
                true => vec![RdbPart {
                    name: "DH0",
                    dos_type: 0x444F_5303,
                    low: 2,
                    high: self.cylinders - 1,
                    bootable: true,
                    priority: 0,
                }],
                false => self.parts.clone(),
            };
            self.write_rdb(&mut disk, &parts);
            let first = u64::from(parts[0].low * PER_CYLINDER);
            let blocks = (parts[0].high + 1 - parts[0].low) * PER_CYLINDER;
            for (block, data) in self.format(blocks) {
                disk.insert(first + u64::from(block), data);
            }
        }
        self.vhd(sectors, &disk)
    }

    fn write_rdb(&self, disk: &mut BTreeMap<u64, [u8; SECTOR]>, parts: &[RdbPart]) {
        // `SummedLongs` is 64: the first 256 bytes sum to zero.
        let seal = |block: &mut [u8; SECTOR]| {
            let sum = block_checksum(&block[..256]);
            set_u32(block, 8, sum);
        };
        let mut rdsk = [0u8; SECTOR];
        rdsk[..4].copy_from_slice(b"RDSK");
        set_u32(&mut rdsk, 4, 64);
        set_u32(&mut rdsk, 12, 7);
        set_u32(&mut rdsk, 16, SECTOR as u32);
        for at in [24, 32, 36] {
            set_u32(&mut rdsk, at, u32::MAX);
        }
        set_u32(&mut rdsk, 28, 1);
        set_u32(&mut rdsk, 64, self.cylinders);
        set_u32(&mut rdsk, 68, PER_CYLINDER);
        set_u32(&mut rdsk, 72, 1);
        seal(&mut rdsk);
        disk.insert(0, rdsk);
        for (index, part) in parts.iter().enumerate() {
            let mut block = [0u8; SECTOR];
            block[..4].copy_from_slice(b"PART");
            set_u32(&mut block, 4, 64);
            set_u32(&mut block, 12, 7);
            let next = match index + 1 == parts.len() {
                true => u32::MAX,
                false => index as u32 + 2,
            };
            set_u32(&mut block, 16, next);
            set_u32(&mut block, 20, u32::from(part.bootable));
            block[36] = part.name.len() as u8;
            block[37..37 + part.name.len()].copy_from_slice(part.name.as_bytes());
            let environment = [
                16,
                128,
                0,
                1,
                1,
                PER_CYLINDER,
                2,
                0,
                0,
                part.low,
                part.high,
                30,
                0,
                0x7FFF_FFFF,
                0xFFFF_FFFE,
                part.priority as u32,
                part.dos_type,
            ];
            for (i, value) in environment.into_iter().enumerate() {
                set_u32(&mut block, 128 + i * 4, value);
            }
            seal(&mut block);
            disk.insert(index as u64 + 1, block);
        }
    }

    /// The blocks of an FFS volume of `blocks` with the entries, by block number: root in the
    /// middle, bitmap blocks and their extension blocks after it, then headers and data in order.
    fn format(&self, blocks: u32) -> BTreeMap<u32, [u8; SECTOR]> {
        let reserved = 2;
        let root = (reserved + blocks - 1) / 2;
        let bitmaps = (blocks - reserved).div_ceil(127 * 32);
        let extensions = bitmaps.saturating_sub(25).div_ceil(127);
        let intl = self.boot_type & 2 != 0;
        // OFS keeps 488 bytes per data block after a header of type, file, number, size, next
        // block and checksum.
        let ofs = self.boot_type & 1 == 0;
        let per_block = if ofs { SECTOR - 24 } else { SECTOR };
        let mut volume = BTreeMap::new();
        let mut next = root + 1 + bitmaps + extensions;
        // Directories by upper-case path, with their header blocks; the root is "".
        let mut dirs: BTreeMap<String, u32> = BTreeMap::from([(String::new(), root)]);
        // Header and extension blocks, which get a checksum at the end.
        let mut headers = vec![root];
        let header = |key: u32, parent: u32, name: &str, kind: u32| {
            let mut block = [0u8; SECTOR];
            set_u32(&mut block, 0, 2);
            set_u32(&mut block, 4, key);
            let name = latin1(name);
            block[432] = name.len() as u8;
            block[433..433 + name.len()].copy_from_slice(&name);
            set_u32(&mut block, 420, 17_000);
            set_u32(&mut block, 500, parent);
            set_u32(&mut block, 508, kind);
            block
        };
        let mut root_block = header(root, 0, &self.volume, 1);
        set_u32(&mut root_block, 4, 0);
        set_u32(&mut root_block, 500, 0);
        set_u32(&mut root_block, 12, 72);
        set_u32(&mut root_block, 312, u32::MAX);
        for i in 0..bitmaps.min(25) {
            set_u32(&mut root_block, 316 + i as usize * 4, root + 1 + i);
        }
        if extensions > 0 {
            set_u32(&mut root_block, 416, root + 1 + bitmaps);
        }
        // Dates of the volume's last change and creation.
        set_u32(&mut root_block, 472, 17_000);
        set_u32(&mut root_block, 484, 17_000);
        // As on the THEA1200's System disk: the first bitmap block in the unused extension field.
        set_u32(&mut root_block, 504, root + 1);
        volume.insert(root, root_block);
        // Appends `key` to the hash chain of `name` in `dir`: keys only grow, so chains stay sorted.
        let link = |volume: &mut BTreeMap<u32, [u8; SECTOR]>, dir: u32, key: u32, name: &str| {
            let at = 24 + Self::hash(&latin1(name), intl) * 4;
            let mut tail = (dir, at);
            loop {
                let pointer =
                    u32::from_be_bytes(volume[&tail.0][tail.1..tail.1 + 4].try_into().unwrap());
                if pointer == 0 {
                    break;
                }
                tail = (pointer, 496);
            }
            set_u32(volume.get_mut(&tail.0).unwrap(), tail.1, key);
        };
        for (path, contents) in &self.entries {
            let names: Vec<&str> = path.split('/').collect();
            let mut parent = root;
            for depth in 0..names.len() {
                let upper = names[..=depth].join("/").to_uppercase();
                let last = depth + 1 == names.len();
                if let Some(&dir) = dirs.get(&upper) {
                    parent = dir;
                    continue;
                }
                let key = next;
                next += 1;
                let name = names[depth];
                match (last, contents) {
                    (true, Some(bytes)) => {
                        let mut block = header(key, parent, name, (-3i32) as u32);
                        let count = bytes.len().div_ceil(per_block);
                        let data: Vec<u32> = (next..next + count as u32).collect();
                        next += count as u32;
                        let tables = count.saturating_sub(72).div_ceil(72);
                        let lists: Vec<u32> = (next..next + tables as u32).collect();
                        next += tables as u32;
                        for (index, (chunk, &block)) in
                            bytes.chunks(per_block).zip(&data).enumerate()
                        {
                            let mut sector = [0u8; SECTOR];
                            match ofs {
                                true => {
                                    set_u32(&mut sector, 0, 8);
                                    set_u32(&mut sector, 4, key);
                                    set_u32(&mut sector, 8, index as u32 + 1);
                                    set_u32(&mut sector, 12, chunk.len() as u32);
                                    let following = data.get(index + 1).copied().unwrap_or(0);
                                    set_u32(&mut sector, 16, following);
                                    sector[24..24 + chunk.len()].copy_from_slice(chunk);
                                    let sum = block_checksum(&sector);
                                    set_u32(&mut sector, 20, sum);
                                }
                                false => sector[..chunk.len()].copy_from_slice(chunk),
                            }
                            volume.insert(block, sector);
                        }
                        let fill = |block: &mut [u8; SECTOR], pointers: &[u32]| {
                            for (i, &pointer) in pointers.iter().enumerate() {
                                set_u32(block, 24 + (71 - i) * 4, pointer);
                            }
                            set_u32(block, 8, pointers.len() as u32);
                        };
                        fill(&mut block, &data[..count.min(72)]);
                        set_u32(&mut block, 16, data.first().copied().unwrap_or(0));
                        set_u32(&mut block, 324, bytes.len() as u32);
                        set_u32(&mut block, 504, lists.first().copied().unwrap_or(0));
                        volume.insert(key, block);
                        headers.extend(&lists);
                        for (index, &list) in lists.iter().enumerate() {
                            let mut block = [0u8; SECTOR];
                            set_u32(&mut block, 0, 16);
                            set_u32(&mut block, 4, list);
                            let start = (index + 1) * 72;
                            fill(&mut block, &data[start..count.min(start + 72)]);
                            set_u32(&mut block, 500, key);
                            set_u32(&mut block, 504, lists.get(index + 1).copied().unwrap_or(0));
                            set_u32(&mut block, 508, (-3i32) as u32);
                            volume.insert(list, block);
                        }
                    }
                    _ => {
                        volume.insert(key, header(key, parent, name, 2));
                        dirs.insert(upper, key);
                    }
                }
                link(&mut volume, parent, key, name);
                headers.push(key);
                parent = key;
            }
        }
        for key in headers {
            let block = volume.get_mut(&key).unwrap();
            let sum = block_checksum(block);
            set_u32(block, 20, sum);
        }

        // The bitmap: a set bit is a free block, bit 0 of a longword the lowest.
        // Everything is allocated in order after the root.
        let used = |block: u32| (root..next).contains(&block);
        for index in 0..bitmaps {
            let mut block = [0u8; SECTOR];
            for word in 0..127u32 {
                let bits = (0..32).fold(0u32, |bits, bit| {
                    let at = reserved + (index * 127 + word) * 32 + bit;
                    match at < blocks && !used(at) {
                        true => bits | 1 << bit,
                        false => bits,
                    }
                });
                set_u32(&mut block, 4 + word as usize * 4, bits);
            }
            let sum = block_checksum(&block);
            set_u32(&mut block, 0, sum);
            volume.insert(root + 1 + index, block);
        }
        let pointers: Vec<u32> = (root + 1 + 25.min(bitmaps)..root + 1 + bitmaps).collect();
        for (index, chunk) in pointers.chunks(127).enumerate() {
            let mut block = [0u8; SECTOR];
            for (i, &pointer) in chunk.iter().enumerate() {
                set_u32(&mut block, i * 4, pointer);
            }
            if (index as u32) + 1 < extensions {
                set_u32(&mut block, 508, root + 1 + bitmaps + index as u32 + 1);
            }
            volume.insert(root + 1 + bitmaps + index as u32, block);
        }
        let mut boot = [0u8; SECTOR];
        set_u32(&mut boot, 0, self.boot_type);
        volume.insert(0, boot);
        volume
    }

    /// The slot of a name in a hash table of 72 (ADF FAQ 4.2.1).
    fn hash(name: &[u8], intl: bool) -> usize {
        let upper = |c: u8| match c {
            b'a'..=b'z' => c - 32,
            224..=254 if intl && c != 247 => c - 32,
            _ => c,
        };
        let hash = (name.iter()).fold(name.len() as u32, |hash, &c| {
            (hash * 13 + u32::from(upper(c))) & 0x7FF
        });
        hash as usize % 72
    }

    /// The VHD of a disk given by its written sectors.
    fn vhd(&self, sectors: u64, disk: &BTreeMap<u64, [u8; SECTOR]>) -> Vec<u8> {
        let size = sectors * SECTOR as u64;
        let mut footer = [0u8; SECTOR];
        footer[..8].copy_from_slice(b"conectix");
        set_u32(&mut footer, 8, 2);
        set_u32(&mut footer, 12, 0x0001_0000);
        let offset = if self.fixed { u64::MAX } else { 512 };
        footer[16..24].copy_from_slice(&offset.to_be_bytes());
        footer[28..32].copy_from_slice(b"test");
        footer[36..40].copy_from_slice(b"Wi2k");
        footer[40..48].copy_from_slice(&size.to_be_bytes());
        footer[48..56].copy_from_slice(&size.to_be_bytes());
        footer[56..58].copy_from_slice(&(self.cylinders as u16).to_be_bytes());
        (footer[58], footer[59]) = (1, PER_CYLINDER as u8);
        set_u32(&mut footer, 60, if self.fixed { 2 } else { 3 });
        footer[68..84].copy_from_slice(&[7; 16]);
        let sum = Self::checksum(&footer);
        set_u32(&mut footer, 64, sum);
        if self.fixed {
            let mut image = vec![0u8; size as usize];
            for (&sector, data) in disk {
                image[sector as usize * SECTOR..][..SECTOR].copy_from_slice(data);
            }
            image.extend_from_slice(&footer);
            return image;
        }
        let per_block = u64::from(self.block) / SECTOR as u64;
        let entries = sectors.div_ceil(per_block) as usize;
        let mut header = [0u8; 1024];
        header[..8].copy_from_slice(b"cxsparse");
        header[8..16].copy_from_slice(&u64::MAX.to_be_bytes());
        header[16..24].copy_from_slice(&1536u64.to_be_bytes());
        set_u32(&mut header, 24, 0x0001_0000);
        set_u32(&mut header, 28, entries as u32);
        set_u32(&mut header, 32, self.block);
        let sum = Self::checksum(&header);
        set_u32(&mut header, 36, sum);
        let mut table = vec![0u8; (entries * 4).next_multiple_of(SECTOR)];
        let bitmap = (per_block as usize / 8).next_multiple_of(SECTOR);
        let mut blocks = Vec::new();
        let mut at = (SECTOR + 1024 + table.len()) / SECTOR;
        for index in 0..entries {
            let start = index as u64 * per_block;
            let written: Vec<(&u64, &[u8; SECTOR])> =
                disk.range(start..start + per_block).collect();
            if written.is_empty() {
                set_u32(&mut table, index * 4, u32::MAX);
                continue;
            }
            set_u32(&mut table, index * 4, at as u32);
            let mut block = vec![0u8; bitmap + per_block as usize * SECTOR];
            for (&sector, data) in written {
                let offset = (sector - start) as usize;
                block[offset / 8] |= 0x80 >> (offset % 8);
                block[bitmap + offset * SECTOR..][..SECTOR].copy_from_slice(data);
            }
            at += block.len() / SECTOR;
            blocks.push(block);
        }
        let mut image = footer.to_vec();
        image.extend_from_slice(&header);
        image.extend_from_slice(&table);
        for block in blocks {
            image.extend_from_slice(&block);
        }
        image.extend_from_slice(&footer);
        image
    }

    /// The VHD checksum: the one's complement of the byte sum, the field itself 0.
    fn checksum(bytes: &[u8]) -> u32 {
        !bytes
            .iter()
            .fold(0u32, |sum, &byte| sum.wrapping_add(u32::from(byte)))
    }
}

impl Default for HardDiskBuilder {
    fn default() -> HardDiskBuilder {
        HardDiskBuilder::new()
    }
}
