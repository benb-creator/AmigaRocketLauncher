//! ADF inspection: bootblock and root block (`formats-and-storage.md` 1.2, ADF FAQ
//! http://lclevy.free.fr/adflib/adf_info.html).

use std::io::{self, Read, Seek, SeekFrom};

use crate::text::Encoding;

/// What the bootblock and the root block of a plain ADF say.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Adf {
    /// The flag byte after `DOS` (0 OFS, 1 FFS, 2–7 international and directory cache modes);
    /// none on disks without an AmigaDOS bootblock, as trackloader disks often are.
    pub dos_type: Option<u8>,
    /// `DOS` and a valid bootblock checksum. Disks 2..n of a set normally do not boot.
    pub bootable: bool,
    /// The volume name from a valid root block.
    pub volume: Option<String>,
}

impl Adf {
    /// A double-density disk of 80 cylinders.
    pub const DD_SIZE: u64 = 901_120;
    /// A high-density disk of 80 cylinders.
    pub const HD_SIZE: u64 = 1_802_240;
    /// The largest plain ADF: a high-density disk of 84 cylinders.
    pub const MAX_SIZE: u64 = 84 * Adf::HD_SIZE / 80;

    /// True for the sizes of plain ADFs: 80 to 84 cylinders of a DD or HD disk.
    pub fn fits(size: u64) -> bool {
        [Adf::DD_SIZE / 80, Adf::HD_SIZE / 80]
            .iter()
            .any(|cylinder| {
                size.is_multiple_of(*cylinder) && (80..=84).contains(&(size / cylinder))
            })
    }

    /// Inspects an image held in memory.
    pub fn parse(image: &[u8]) -> Adf {
        let root = Adf::root_offset(image.len() as u64) as usize;
        Adf::from_blocks(
            &image[..image.len().min(1024)],
            image.get(root..root + 512).unwrap_or(&[]),
        )
    }

    /// Reads the bootblock and the root block of an image.
    pub fn read<R: Read + Seek + ?Sized>(image: &mut R) -> io::Result<Adf> {
        let size = image.seek(SeekFrom::End(0))?;
        let mut boot = vec![0u8; size.min(1024) as usize];
        image.seek(SeekFrom::Start(0))?;
        image.read_exact(&mut boot)?;
        let root = Adf::root_offset(size);
        let mut block = vec![0u8; size.saturating_sub(root).min(512) as usize];
        image.seek(SeekFrom::Start(root))?;
        image.read_exact(&mut block)?;
        Ok(Adf::from_blocks(&boot, &block))
    }

    /// The root block lies in the middle of the 80 cylinders: block 880 on DD, 1760 on HD.
    fn root_offset(size: u64) -> u64 {
        if size >= Adf::HD_SIZE {
            1760 * 512
        } else {
            880 * 512
        }
    }

    fn from_blocks(boot: &[u8], root: &[u8]) -> Adf {
        let long = |block: &[u8], at: usize| {
            u32::from_be_bytes([block[at], block[at + 1], block[at + 2], block[at + 3]])
        };
        let dos_type = match boot {
            [b'D', b'O', b'S', flags, ..] if *flags <= 7 => Some(*flags),
            _ => None,
        };
        // The sum of the 256 longwords with end-around carry, stored checksum included, is
        // 0xFFFFFFFF for a valid bootblock.
        let bootable = dos_type.is_some()
            && boot.len() == 1024
            && (0..256).fold(0u32, |sum, i| {
                let (sum, carry) = sum.overflowing_add(long(boot, i * 4));
                sum + u32::from(carry)
            }) == 0xFFFF_FFFF;
        // Root block: type T_HEADER (2), secondary type ST_ROOT (1), longwords summing to 0,
        // name length at 432 and the name at 433.
        let volume = (root.len() == 512
            && long(root, 0) == 2
            && long(root, 508) == 1
            && (0..128).fold(0u32, |sum, i| sum.wrapping_add(long(root, i * 4))) == 0
            && (1..=30).contains(&root[432]))
        .then(|| Encoding::Latin1.decode(&root[433..433 + usize::from(root[432])]));
        Adf {
            dos_type,
            bootable,
            volume,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use arl_testkit::AdfBuilder;

    use super::*;

    #[test]
    fn sizes_of_80_to_84_cylinders_fit() {
        assert!(Adf::fits(901_120));
        assert!(Adf::fits(1_802_240));
        assert!(Adf::fits(82 * 11_264));
        assert!(Adf::fits(Adf::MAX_SIZE));
        assert!(!Adf::fits(79 * 11_264));
        assert!(!Adf::fits(901_121));
        assert!(!Adf::fits(0));
    }

    #[test]
    fn bootable_disk_with_volume_name() {
        let image = AdfBuilder::new()
            .bootable()
            .dos_type(1)
            .volume("Großes Spiel 1")
            .build();
        let adf = Adf::parse(&image);
        assert_eq!(adf.dos_type, Some(1));
        assert!(adf.bootable);
        assert_eq!(adf.volume.as_deref(), Some("Großes Spiel 1"));
        assert_eq!(Adf::read(&mut Cursor::new(&image)).unwrap(), adf);
    }

    #[test]
    fn formatted_data_disk_does_not_boot() {
        let adf = Adf::parse(&AdfBuilder::new().volume("Save").seed(4).build());
        assert_eq!(adf.dos_type, Some(0));
        assert!(!adf.bootable);
        assert_eq!(adf.volume.as_deref(), Some("Save"));
    }

    #[test]
    fn bad_checksum_does_not_boot() {
        let adf = Adf::parse(&AdfBuilder::new().bootable().bad_checksum().build());
        assert!(adf.dos_type.is_some());
        assert!(!adf.bootable);
    }

    #[test]
    fn trackloader_disks_have_no_volume() {
        let data = Adf::parse(&AdfBuilder::new().trackloader().seed(2).build());
        assert_eq!(data, Adf::default());
        let boot = Adf::parse(&AdfBuilder::new().trackloader().bootable().build());
        assert!(boot.bootable);
        assert_eq!(boot.volume, None);
    }

    #[test]
    fn hd_disk_has_its_root_block_at_1760() {
        let image = AdfBuilder::new().hd().bootable().volume("Big").build();
        let adf = Adf::read(&mut Cursor::new(image)).unwrap();
        assert!(adf.bootable);
        assert_eq!(adf.volume.as_deref(), Some("Big"));
    }

    #[test]
    fn short_data_gives_nothing() {
        assert_eq!(
            Adf::parse(b"DOS\x01"),
            Adf {
                dos_type: Some(1),
                ..Adf::default()
            }
        );
        assert_eq!(Adf::read(&mut Cursor::new(b"")).unwrap(), Adf::default());
    }
}
