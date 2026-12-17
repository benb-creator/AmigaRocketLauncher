//! The Rigid Disk Block (`devices/hardblocks.h`): `RDSK` in one of the first 16 sectors, and its
//! list of `PART` blocks, each with the partition's name and DOS environment.

use super::{DiskError, SECTOR, Sectors, long};

/// The partitions of a hard disk, as its Rigid Disk Block lists them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rdb {
    pub partitions: Vec<Partition>,
}

/// A partition of a Rigid Disk Block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Partition {
    /// The device name, such as `DH0`.
    pub name: String,
    /// The disk sector of its first block.
    pub first: u64,
    /// Its file system blocks.
    pub blocks: u64,
    /// Bytes per file system block.
    pub block_size: u64,
    /// Blocks at the start that the file system keeps for the boot block.
    pub reserved: u32,
    /// Blocks at the end that the file system does not use.
    pub prealloc: u32,
    /// Such as `0x444F5303`, `DOS\3`.
    pub dos_type: u32,
    pub bootable: bool,
    /// Mounted at boot; a partition with `PBFF_NOMOUNT` is not.
    pub mounted: bool,
    pub boot_priority: i32,
}

impl Partition {
    /// A floppy disk of `sectors` as the partition of its volume: two blocks for the boot block,
    /// the type from the boot block (`DOS\0` …).
    pub fn floppy(sectors: u64, dos_type: u32) -> Partition {
        Partition {
            name: "DF0".to_string(),
            first: 0,
            blocks: sectors,
            block_size: SECTOR as u64,
            reserved: 2,
            prealloc: 0,
            dos_type,
            bootable: true,
            mounted: true,
            boot_priority: 0,
        }
    }
}

impl Rdb {
    /// Finds the `RDSK` block and reads its partitions, checking every checksum.
    pub fn read(disk: &mut dyn Sectors) -> Result<Rdb, DiskError> {
        let mut block = [0u8; SECTOR];
        let mut found = false;
        for sector in 0..16.min(disk.sectors()) {
            disk.read(sector, &mut block)?;
            if &block[..4] == b"RDSK" && Rdb::valid(&block) {
                found = true;
                break;
            }
        }
        if !found {
            return Err(DiskError::NoRdb);
        }
        if long(&block, 16) != SECTOR as u32 {
            return Err(DiskError::Unsupported(format!(
                "an RDB with {}-byte blocks",
                long(&block, 16)
            )));
        }
        let mut partitions = Vec::new();
        let mut next = long(&block, 28);
        while next != u32::MAX {
            if partitions.len() == 64 || u64::from(next) >= disk.sectors() {
                return Err(DiskError::Damaged("the RDB's partition list".into()));
            }
            disk.read(next.into(), &mut block)?;
            if &block[..4] != b"PART" || !Rdb::valid(&block) {
                return Err(DiskError::Damaged(format!("the partition block {next}")));
            }
            let partition = Partition::parse(&block);
            let end = partition.first + partition.blocks * partition.block_size / SECTOR as u64;
            if partition.block_size == 0
                || !partition.block_size.is_multiple_of(SECTOR as u64)
                || end > disk.sectors()
            {
                return Err(DiskError::Damaged(format!(
                    "the partition {}",
                    partition.name
                )));
            }
            partitions.push(partition);
            next = long(&block, 16);
        }
        Ok(Rdb { partitions })
    }

    /// The partition the Amiga boots from: the bootable one with the highest boot priority, the
    /// first of equals.
    pub fn boot(&self) -> Option<&Partition> {
        (self.partitions.iter())
            .filter(|partition| partition.bootable && partition.mounted)
            .fold(None, |best: Option<&Partition>, partition| match best {
                Some(best) if best.boot_priority >= partition.boot_priority => Some(best),
                _ => Some(partition),
            })
    }

    /// The longwords that the block's `SummedLongs` counts add up to zero.
    fn valid(block: &[u8]) -> bool {
        let summed = long(block, 4) as usize;
        (64..=SECTOR / 4).contains(&summed)
            && (0..summed).fold(0u32, |sum, i| sum.wrapping_add(long(block, i * 4))) == 0
    }
}

impl Partition {
    fn parse(block: &[u8]) -> Partition {
        let name_len = usize::from(block[36]).min(31);
        let name = String::from_utf8_lossy(&block[37..37 + name_len]).into_owned();
        // The DOS environment: a table of longwords whose first says how many follow; entries past
        // it take their defaults.
        let size = long(block, 128) as usize;
        let env = |index: usize| (index <= size).then(|| long(block, 128 + index * 4));
        let (size_block, surfaces, per_block, per_track) = (
            u64::from(env(1).unwrap_or(128)),
            u64::from(env(3).unwrap_or(0)),
            u64::from(env(4).unwrap_or(1).max(1)),
            u64::from(env(5).unwrap_or(0)),
        );
        let (low, high) = (
            u64::from(env(9).unwrap_or(0)),
            u64::from(env(10).unwrap_or(0)),
        );
        let sectors_per_cylinder = surfaces * per_track;
        let flags = long(block, 20);
        Partition {
            name,
            first: low * sectors_per_cylinder * size_block * 4 / SECTOR as u64,
            blocks: (high + 1).saturating_sub(low) * sectors_per_cylinder / per_block,
            block_size: size_block * 4 * per_block,
            reserved: env(6).unwrap_or(2),
            prealloc: env(7).unwrap_or(0),
            dos_type: env(16).unwrap_or(0x444F_5300),
            bootable: flags & 1 != 0,
            mounted: flags & 2 == 0,
            boot_priority: env(15).unwrap_or(0) as i32,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use arl_testkit::{HardDiskBuilder, RdbPart};

    use super::super::Vhd;
    use super::*;

    fn part(name: &'static str, low: u32, high: u32, bootable: bool, priority: i32) -> RdbPart {
        RdbPart {
            name,
            dos_type: 0x444F_5303,
            low,
            high,
            bootable,
            priority,
        }
    }

    fn disk(builder: HardDiskBuilder) -> Vhd<Cursor<Vec<u8>>> {
        Vhd::open(Cursor::new(builder.build())).unwrap()
    }

    #[test]
    fn partitions_and_the_boot_partition() {
        let mut vhd = disk(
            HardDiskBuilder::new()
                .part(part("DH1", 10, 39, false, 0))
                .part(part("DH0", 40, 127, true, 0))
                .part(part("DH2", 2, 9, true, -5)),
        );
        let rdb = Rdb::read(&mut vhd).unwrap();
        assert_eq!(rdb.partitions.len(), 3);
        let boot = rdb.boot().unwrap();
        assert_eq!(boot.name, "DH0");
        assert_eq!(boot.dos_type, 0x444F_5303);
        assert_eq!(boot.first, 40 * 32);
        assert_eq!(boot.blocks, 88 * 32);
        assert_eq!(boot.block_size, 512);
        assert_eq!(boot.reserved, 2);
        assert!(boot.mounted);
    }

    #[test]
    fn the_device_layout_has_one_boot_partition() {
        let mut vhd = disk(HardDiskBuilder::new());
        let rdb = Rdb::read(&mut vhd).unwrap();
        assert_eq!(rdb.partitions.len(), 1);
        assert_eq!(rdb.boot().unwrap().name, "DH0");
    }

    #[test]
    fn without_a_bootable_partition_there_is_no_boot_partition() {
        let mut vhd = disk(HardDiskBuilder::new().part(part("DH1", 2, 127, false, 0)));
        assert!(Rdb::read(&mut vhd).unwrap().boot().is_none());
    }

    #[test]
    fn a_damaged_partition_block_is_found() {
        let mut vhd = disk(HardDiskBuilder::new());
        let mut block = [0u8; SECTOR];
        vhd.read(1, &mut block).unwrap();
        block[200] ^= 1;
        vhd.write(1, &block).unwrap();
        assert!(matches!(Rdb::read(&mut vhd), Err(DiskError::Damaged(_))));
    }

    #[test]
    fn a_disk_without_rdsk_has_no_rdb() {
        let mut vhd = disk(HardDiskBuilder::new().blank());
        assert!(matches!(Rdb::read(&mut vhd), Err(DiskError::NoRdb)));
    }
}
