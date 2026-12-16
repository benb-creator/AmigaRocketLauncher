//! `AdfBuilder`: floppy images, AmigaDOS-formatted or trackloader-style, bootable or not, with a
//! volume name.

use crate::util::{Noise, block_checksum, carry_checksum, latin1, set_u32};

/// Builds an ADF. By default an empty AmigaDOS (OFS) double-density disk named "Empty" whose
/// bootblock is not installed, like disks 2..n of a set.
#[derive(Clone, Debug)]
pub struct AdfBuilder {
    hd: bool,
    filesystem: bool,
    dos_type: u8,
    boot_code: Option<Vec<u8>>,
    bad_checksum: bool,
    volume: String,
    seed: Option<u32>,
}

impl AdfBuilder {
    /// Bytes of one sector; an ADF holds 2 × 80 × 11 of them (22 per track on HD).
    pub const SECTOR: usize = 512;
    pub const DD_SIZE: usize = 901_120;
    pub const HD_SIZE: usize = 1_802_240;

    pub fn new() -> AdfBuilder {
        AdfBuilder {
            hd: false,
            filesystem: true,
            dos_type: 0,
            boot_code: None,
            bad_checksum: false,
            volume: "Empty".to_string(),
            seed: None,
        }
    }

    /// A high-density image (1,760 KB).
    pub fn hd(mut self) -> AdfBuilder {
        self.hd = true;
        self
    }

    /// The flag byte after `DOS`: 0 OFS, 1 FFS, 2/3 international, 4/5 directory cache.
    pub fn dos_type(mut self, flags: u8) -> AdfBuilder {
        self.dos_type = flags;
        self
    }

    /// No AmigaDOS file system: every block holds generated data, as on trackloader game disks.
    /// The bootblock is generated too unless the disk is bootable.
    pub fn trackloader(mut self) -> AdfBuilder {
        self.filesystem = false;
        self
    }

    /// Installs boot code (a loop that cycles the background colour) with a valid checksum.
    pub fn bootable(self) -> AdfBuilder {
        // loop: move.w d0,$dff180 / addq.w #1,d0 / bra.s loop
        self.boot_code(&[0x33, 0xC0, 0x00, 0xDF, 0xF1, 0x80, 0x52, 0x40, 0x60, 0xF6])
    }

    /// Installs the given 68000 code at bootblock offset 12 (at most 1012 bytes), with a valid
    /// checksum.
    pub fn boot_code(mut self, code: &[u8]) -> AdfBuilder {
        assert!(code.len() <= 1012, "boot code is limited to 1012 bytes");
        self.boot_code = Some(code.to_vec());
        self
    }

    /// Stores a wrong bootblock checksum, so the disk looks installed but does not boot.
    pub fn bad_checksum(mut self) -> AdfBuilder {
        self.bad_checksum = true;
        self
    }

    /// The volume name in the root block (at most 30 characters, ISO-8859-1).
    pub fn volume(mut self, name: &str) -> AdfBuilder {
        assert!(
            name.chars().count() <= 30,
            "volume names have at most 30 characters"
        );
        self.volume = name.to_string();
        self
    }

    /// Fills the free blocks with data generated from `seed`, so images with the same settings
    /// still differ in content and checksum.
    pub fn seed(mut self, seed: u32) -> AdfBuilder {
        self.seed = Some(seed);
        self
    }

    pub fn build(&self) -> Vec<u8> {
        const SECTOR: usize = AdfBuilder::SECTOR;
        let blocks = if self.hd { 3520 } else { 1760 };
        let mut image = vec![0u8; blocks * SECTOR];
        if let Some(seed) = self.seed.or((!self.filesystem).then_some(0)) {
            Noise::new(seed).fill(&mut image);
        }
        if self.filesystem {
            // The root block sits in the middle of the disk, the bitmap right after it; both are
            // written over the generated data, the bootblock is cleared below.
            let root = blocks / 2;
            let block = &mut image[root * SECTOR..(root + 2) * SECTOR];
            block.fill(0);
            set_u32(block, 0, 2); // T_HEADER
            set_u32(block, 12, 72); // hash table size
            set_u32(block, 312, 0xFFFF_FFFF); // bitmap valid
            set_u32(block, 316, root as u32 + 1);
            // Dates (days since 1978, minutes, ticks) of root change, volume change and creation:
            // 1 May 1994, 12:00.
            for at in [420, 472, 484] {
                set_u32(block, at, 5964);
                set_u32(block, at + 4, 720);
            }
            let name = latin1(&self.volume);
            block[432] = name.len() as u8;
            block[433..433 + name.len()].copy_from_slice(&name);
            set_u32(block, 508, 1); // ST_ROOT
            let checksum = block_checksum(&block[..SECTOR]);
            set_u32(block, 20, checksum);

            // Bitmap: bit n of the map is block n + 2, set means free.
            let bitmap = &mut block[SECTOR..];
            for n in (0..blocks - 2).filter(|&n| n + 2 != root && n + 2 != root + 1) {
                bitmap[4 + n / 32 * 4 + 3 - n % 32 / 8] |= 1 << (n % 8);
            }
            let checksum = block_checksum(bitmap);
            set_u32(bitmap, 0, checksum);
        }
        if self.filesystem || self.boot_code.is_some() {
            let bootblock = &mut image[..2 * SECTOR];
            bootblock.fill(0);
            bootblock[..4].copy_from_slice(&[b'D', b'O', b'S', self.dos_type]);
            // The root block field holds 880 also on HD disks.
            set_u32(bootblock, 8, 880);
            if let Some(code) = &self.boot_code {
                bootblock[12..12 + code.len()].copy_from_slice(code);
                let checksum = carry_checksum(bootblock) ^ u32::from(self.bad_checksum);
                set_u32(bootblock, 4, checksum);
            }
        } else if image.starts_with(b"DOS") {
            image[0] = 0;
        }
        image
    }
}

impl Default for AdfBuilder {
    fn default() -> AdfBuilder {
        AdfBuilder::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::{be32 as long, sum_with_carry};

    /// The bootblock rule of the ADF FAQ: `DOS`, and the sum of the 256 longwords with end-around
    /// carry is 0xFFFFFFFF.
    fn boots(image: &[u8]) -> bool {
        image.starts_with(b"DOS") && sum_with_carry(&image[..1024]) == 0xFFFF_FFFF
    }

    fn block_sums_to_zero(block: &[u8]) -> bool {
        (0..128).fold(0u32, |sum, i| sum.wrapping_add(long(block, i * 4))) == 0
    }

    fn volume(image: &[u8], root: usize) -> &[u8] {
        let block = &image[root * 512..];
        &block[433..433 + block[432] as usize]
    }

    #[test]
    fn default_disk_is_formatted_but_does_not_boot() {
        let image = AdfBuilder::new().build();
        assert_eq!(image.len(), 901_120);
        assert_eq!(&image[..4], b"DOS\0");
        assert!(!boots(&image));
        assert_eq!(volume(&image, 880), b"Empty");
    }

    #[test]
    fn bootable_disk_has_a_valid_checksum_and_its_volume_name() {
        let image = AdfBuilder::new()
            .bootable()
            .dos_type(1)
            .volume("Spiel Disk 1")
            .build();
        assert!(boots(&image));
        assert_eq!(image[3], 1);
        assert_eq!(long(&image, 8), 880);
        assert_eq!(volume(&image, 880), b"Spiel Disk 1");
    }

    #[test]
    fn root_and_bitmap_blocks_are_valid() {
        let image = AdfBuilder::new().seed(3).build();
        let root = &image[880 * 512..881 * 512];
        assert_eq!(long(root, 0), 2);
        assert_eq!(long(root, 508), 1);
        assert_eq!(long(root, 312), 0xFFFF_FFFF);
        assert_eq!(long(root, 316), 881);
        assert!(block_sums_to_zero(root));
        let bitmap = &image[881 * 512..882 * 512];
        assert!(block_sums_to_zero(bitmap));
        // 1758 blocks are mapped; all but the root and the bitmap block are free.
        let free: u32 = (1..128).map(|i| long(bitmap, i * 4).count_ones()).sum();
        assert_eq!(free, 1756);
        // Block 880 is bit 14 and block 881 bit 15 of map longword 27 (ADF FAQ table).
        assert_eq!(long(bitmap, 4 + 27 * 4) & 0xC000, 0);
    }

    #[test]
    fn bad_checksum_does_not_boot() {
        let image = AdfBuilder::new().bootable().bad_checksum().build();
        assert!(image.starts_with(b"DOS"));
        assert!(!boots(&image));
    }

    #[test]
    fn hd_disk_has_its_root_block_in_the_middle() {
        let image = AdfBuilder::new().hd().bootable().volume("Big").build();
        assert_eq!(image.len(), 1_802_240);
        assert!(boots(&image));
        assert_eq!(volume(&image, 1760), b"Big");
    }

    #[test]
    fn trackloader_disks_have_no_file_system() {
        let data_disk = AdfBuilder::new().trackloader().seed(9).build();
        assert_eq!(data_disk.len(), 901_120);
        assert!(!data_disk.starts_with(b"DOS"));
        assert_ne!(long(&data_disk, 880 * 512), 2);

        let boot_disk = AdfBuilder::new().trackloader().bootable().build();
        assert!(boots(&boot_disk));
        assert_ne!(long(&boot_disk, 880 * 512), 2);
    }

    #[test]
    fn seeds_change_the_content_but_not_the_file_system() {
        let a = AdfBuilder::new().seed(1).build();
        let b = AdfBuilder::new().seed(2).build();
        assert_ne!(a, b);
        assert_eq!(a[880 * 512..882 * 512], b[880 * 512..882 * 512]);
        assert_eq!(a[..1024], b[..1024]);
    }
}
