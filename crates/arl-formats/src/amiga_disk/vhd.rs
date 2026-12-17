//! VHD containers (Microsoft, "Virtual Hard Disk Image Format Specification" 1.0, 2006): a fixed
//! disk is its sectors and a 512-byte footer; a dynamic disk is a footer copy, a header, a block
//! allocation table and blocks, each a bitmap of the sectors written followed by the sectors,
//! then the footer.

use std::io::{Read, Seek, SeekFrom, Write};

use super::{DiskError, SECTOR, Sectors, long};

/// A fixed or dynamic VHD, read and written sector by sector. Writing a sector of a dynamic
/// disk's block that is not there yet adds the block at the end.
#[derive(Debug)]
pub struct Vhd<F> {
    file: F,
    footer: [u8; SECTOR],
    sectors: u64,
    /// The block allocation table of a dynamic disk; none for a fixed disk.
    table: Option<Table>,
}

#[derive(Debug)]
struct Table {
    /// Where the table is in the file.
    at: u64,
    /// Per block, the file sector of its bitmap, or `UNUSED`.
    blocks: Vec<u32>,
    /// Sectors per block.
    size: u64,
    /// Sectors of a block's bitmap.
    bitmap: u64,
    /// Where the footer is, and a new block goes.
    end: u64,
}

impl Table {
    const UNUSED: u32 = u32::MAX;

    /// The file offsets of a sector's bitmap byte and of its data, and its bit in that byte; none
    /// when its block is not allocated.
    fn locate(&self, sector: u64) -> Option<(u64, u8, u64)> {
        let block = self.blocks[(sector / self.size) as usize];
        if block == Table::UNUSED {
            return None;
        }
        let index = sector % self.size;
        let start = u64::from(block) * SECTOR as u64;
        Some((
            start + index / 8,
            0x80 >> (index % 8),
            start + (self.bitmap + index) * SECTOR as u64,
        ))
    }
}

impl<F: Read + Write + Seek> Vhd<F> {
    /// Reads the footer and, for a dynamic disk, its header and block table, checking their
    /// checksums and that every block lies inside the file.
    pub fn open(mut file: F) -> Result<Vhd<F>, DiskError> {
        let len = file.seek(SeekFrom::End(0))?;
        if len < SECTOR as u64 {
            return Err(DiskError::NotVhd);
        }
        let end = len - SECTOR as u64;
        let mut footer = [0u8; SECTOR];
        read_at(&mut file, end, &mut footer)?;
        if &footer[..8] != b"conectix" {
            return Err(DiskError::NotVhd);
        }
        if checksum(&footer, 64) != long(&footer, 64) {
            return Err(DiskError::Damaged("the VHD footer's checksum".into()));
        }
        let size = u64::from_be_bytes(footer[48..56].try_into().unwrap());
        if !size.is_multiple_of(SECTOR as u64) {
            return Err(DiskError::Damaged(format!("a VHD disk of {size} bytes")));
        }
        let sectors = size / SECTOR as u64;
        let table = match long(&footer, 60) {
            2 if size <= end => None,
            2 => {
                return Err(DiskError::Damaged(
                    "a fixed VHD shorter than its disk".into(),
                ));
            }
            3 => Some(Vhd::table(&mut file, &footer, size, end)?),
            4 => return Err(DiskError::Unsupported("a differencing VHD".into())),
            kind => return Err(DiskError::Unsupported(format!("VHD disk type {kind}"))),
        };
        Ok(Vhd {
            file,
            footer,
            sectors,
            table,
        })
    }

    fn table(file: &mut F, footer: &[u8], size: u64, end: u64) -> Result<Table, DiskError> {
        let damaged = |what: &str| Err(DiskError::Damaged(format!("the VHD's {what}")));
        let mut copy = [0u8; SECTOR];
        read_at(file, 0, &mut copy)?;
        if copy[..] != footer[..] || !end.is_multiple_of(SECTOR as u64) {
            return damaged("footer copy");
        }
        let at = u64::from_be_bytes(footer[16..24].try_into().unwrap());
        let mut header = [0u8; 1024];
        if at.saturating_add(1024) > end {
            return damaged("header offset");
        }
        read_at(file, at, &mut header)?;
        if &header[..8] != b"cxsparse" || checksum(&header, 36) != long(&header, 36) {
            return damaged("header");
        }
        let table_at = u64::from_be_bytes(header[16..24].try_into().unwrap());
        let (entries, bytes) = (u64::from(long(&header, 28)), u64::from(long(&header, 32)));
        if !bytes.is_power_of_two() || !(4096..=1 << 28).contains(&bytes) {
            return Err(DiskError::Unsupported(format!(
                "VHD blocks of {bytes} bytes"
            )));
        }
        if entries * bytes < size || table_at.saturating_add(entries * 4) > end {
            return damaged("block table");
        }
        let mut raw = vec![0u8; entries as usize * 4];
        read_at(file, table_at, &mut raw)?;
        let size = bytes / SECTOR as u64;
        let bitmap = (size / 8).div_ceil(SECTOR as u64);
        let blocks: Vec<u32> = (0..entries as usize).map(|i| long(&raw, i * 4)).collect();
        // Blocks lie after the header and the table, inside the file, and apart.
        let first = (at + 1024).max(table_at + entries * 4);
        let mut spans: Vec<(u64, u64)> = (blocks.iter())
            .filter(|&&block| block != Table::UNUSED)
            .map(|&block| {
                let start = u64::from(block) * SECTOR as u64;
                (start, start + (bitmap + size) * SECTOR as u64)
            })
            .collect();
        spans.sort_unstable();
        if spans
            .iter()
            .any(|&(start, stop)| start < first || stop > end)
            || spans.windows(2).any(|pair| pair[0].1 > pair[1].0)
        {
            return damaged("blocks");
        }
        Ok(Table {
            at: table_at,
            blocks,
            size,
            bitmap,
            end,
        })
    }

    /// The file, with all writes done.
    pub fn into_inner(mut self) -> Result<F, DiskError> {
        self.file.flush()?;
        Ok(self.file)
    }

    fn check(&self, sector: u64) -> Result<(), DiskError> {
        match sector < self.sectors {
            true => Ok(()),
            false => Err(DiskError::Damaged(format!(
                "sector {sector} past the disk's end"
            ))),
        }
    }
}

impl<F: Read + Write + Seek> Sectors for Vhd<F> {
    fn sectors(&self) -> u64 {
        self.sectors
    }

    fn read(&mut self, sector: u64, data: &mut [u8; SECTOR]) -> Result<(), DiskError> {
        self.check(sector)?;
        let Some(table) = &self.table else {
            return read_at(&mut self.file, sector * SECTOR as u64, data);
        };
        // A sector not written in a dynamic disk reads as zeros.
        let Some((bits, bit, at)) = table.locate(sector) else {
            data.fill(0);
            return Ok(());
        };
        let mut byte = [0u8];
        read_at(&mut self.file, bits, &mut byte)?;
        if byte[0] & bit == 0 {
            data.fill(0);
            return Ok(());
        }
        read_at(&mut self.file, at, data)
    }

    fn write(&mut self, sector: u64, data: &[u8; SECTOR]) -> Result<(), DiskError> {
        self.check(sector)?;
        let Some(table) = &mut self.table else {
            return write_at(&mut self.file, sector * SECTOR as u64, data);
        };
        let index = (sector / table.size) as usize;
        if table.blocks[index] == Table::UNUSED {
            // The new block, zeros with an empty bitmap, takes the footer's place; the footer
            // follows it, and its copy at the start stays the same.
            let start = table.end;
            let block = u32::try_from(start / SECTOR as u64)
                .ok()
                .filter(|&block| block != Table::UNUSED)
                .ok_or_else(|| DiskError::Unsupported("a VHD file over 2 TB".into()))?;
            let bytes = (table.bitmap + table.size) * SECTOR as u64;
            write_at(&mut self.file, start, &vec![0u8; bytes as usize])?;
            table.end = start + bytes;
            write_at(&mut self.file, table.end, &self.footer)?;
            write_at(&mut self.file, 0, &self.footer)?;
            table.blocks[index] = block;
            write_at(
                &mut self.file,
                table.at + index as u64 * 4,
                &block.to_be_bytes(),
            )?;
        }
        let (bits, bit, at) = table.locate(sector).expect("the block is allocated");
        let mut byte = [0u8];
        read_at(&mut self.file, bits, &mut byte)?;
        if byte[0] & bit == 0 {
            write_at(&mut self.file, bits, &[byte[0] | bit])?;
        }
        write_at(&mut self.file, at, data)
    }
}

/// The one's complement of the sum of all bytes but the checksum's own four at `at`.
pub(super) fn checksum(bytes: &[u8], at: usize) -> u32 {
    let sum = (bytes.iter().enumerate())
        .filter(|(index, _)| !(at..at + 4).contains(index))
        .fold(0u32, |sum, (_, &byte)| sum.wrapping_add(u32::from(byte)));
    !sum
}

/// Sets the checksum of a footer (at 64) or header (at 36).
#[cfg(test)]
pub(super) fn seal(bytes: &mut [u8], at: usize) {
    let sum = checksum(bytes, at);
    super::set_long(bytes, at, sum);
}

fn read_at<F: Read + Seek>(file: &mut F, at: u64, data: &mut [u8]) -> Result<(), DiskError> {
    file.seek(SeekFrom::Start(at))?;
    Ok(file.read_exact(data)?)
}

fn write_at<F: Write + Seek>(file: &mut F, at: u64, data: &[u8]) -> Result<(), DiskError> {
    file.seek(SeekFrom::Start(at))?;
    Ok(file.write_all(data)?)
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use arl_testkit::HardDiskBuilder;

    use super::super::set_long;
    use super::*;

    fn sector(fill: u8) -> [u8; SECTOR] {
        [fill; SECTOR]
    }

    /// An empty dynamic VHD of 64 sectors in blocks of 8.
    fn image() -> Vec<u8> {
        HardDiskBuilder::new()
            .blank()
            .cylinders(2)
            .vhd_block(4096)
            .build()
    }

    #[test]
    fn dynamic_disk_reads_zeros_until_written() {
        let image = image();
        let mut vhd = Vhd::open(Cursor::new(image)).unwrap();
        assert_eq!(vhd.sectors(), 64);
        let mut data = sector(1);
        vhd.read(9, &mut data).unwrap();
        assert_eq!(data, sector(0));
    }

    #[test]
    fn dynamic_disk_grows_by_a_block_and_keeps_its_footers() {
        let image = image();
        let before = image.len();
        let mut vhd = Vhd::open(Cursor::new(image)).unwrap();
        vhd.write(9, &sector(7)).unwrap();
        vhd.write(10, &sector(8)).unwrap();
        let image = vhd.into_inner().unwrap().into_inner();
        // One block of 8 sectors and its bitmap sector.
        assert_eq!(image.len(), before + 9 * SECTOR);
        assert_eq!(&image[image.len() - SECTOR..][..8], b"conectix");
        assert_eq!(image[..SECTOR], image[image.len() - SECTOR..]);

        let mut vhd = Vhd::open(Cursor::new(image)).unwrap();
        let mut data = sector(0);
        vhd.read(9, &mut data).unwrap();
        assert_eq!(data, sector(7));
        vhd.read(10, &mut data).unwrap();
        assert_eq!(data, sector(8));
        // Same block, not written: still zeros by the bitmap.
        vhd.read(11, &mut data).unwrap();
        assert_eq!(data, sector(0));
        vhd.read(17, &mut data).unwrap();
        assert_eq!(data, sector(0));
    }

    #[test]
    fn writes_into_an_allocated_block_do_not_grow_the_file() {
        let mut vhd = Vhd::open(Cursor::new(image())).unwrap();
        vhd.write(0, &sector(1)).unwrap();
        let len = vhd.file.get_ref().len();
        vhd.write(7, &sector(2)).unwrap();
        assert_eq!(vhd.file.get_ref().len(), len);
    }

    #[test]
    fn fixed_disk_is_its_sectors() {
        let image = HardDiskBuilder::new().blank().cylinders(1).fixed().build();
        let mut vhd = Vhd::open(Cursor::new(image)).unwrap();
        vhd.write(3, &sector(5)).unwrap();
        let image = vhd.into_inner().unwrap().into_inner();
        assert_eq!(image.len(), 33 * SECTOR);
        assert_eq!(image[3 * SECTOR..4 * SECTOR], sector(5));
        assert!(Vhd::open(Cursor::new(image)).is_ok());
    }

    #[test]
    fn sectors_past_the_end_are_refused() {
        let mut vhd = Vhd::open(Cursor::new(image())).unwrap();
        assert!(matches!(
            vhd.write(64, &sector(1)),
            Err(DiskError::Damaged(_))
        ));
    }

    #[test]
    fn damage_is_found() {
        let image = image();
        let footer = image.len() - SECTOR;

        let mut bad = image.clone();
        bad[footer + 40] ^= 1;
        assert!(matches!(
            Vhd::open(Cursor::new(bad)),
            Err(DiskError::Damaged(_))
        ));

        // A header byte.
        let mut bad = image.clone();
        bad[SECTOR + 40] ^= 1;
        assert!(matches!(
            Vhd::open(Cursor::new(bad)),
            Err(DiskError::Damaged(_))
        ));

        // The footer copy differs.
        let mut bad = image.clone();
        bad[100] ^= 1;
        assert!(matches!(
            Vhd::open(Cursor::new(bad)),
            Err(DiskError::Damaged(_))
        ));

        // A block past the end of the file.
        let mut bad = image.clone();
        let table = 3 * SECTOR;
        bad[table..table + 4].copy_from_slice(&1000u32.to_be_bytes());
        assert!(matches!(
            Vhd::open(Cursor::new(bad)),
            Err(DiskError::Damaged(_))
        ));

        assert!(matches!(
            Vhd::open(Cursor::new(vec![0u8; 4096])),
            Err(DiskError::NotVhd)
        ));
    }

    #[test]
    fn differencing_disks_are_not_supported() {
        let mut image = image();
        let footer = image.len() - SECTOR;
        for at in [0, footer] {
            set_long(&mut image[at..], 60, 4);
            seal(&mut image[at..at + SECTOR], 64);
        }
        assert!(matches!(
            Vhd::open(Cursor::new(image)),
            Err(DiskError::Unsupported(_))
        ));
    }
}
