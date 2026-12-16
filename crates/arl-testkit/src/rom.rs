//! ROM-like files with a Kickstart header, plain and `AMIROMTYPE1`-encoded with a generated key.

use crate::util::{Noise, carry_checksum, set_u16, set_u32};

/// Builds a synthetic ROM image laid out like a Kickstart: its first bytes, version, size field,
/// vectors and checksum are real, everything else is generated. It is never a real ROM, so its
/// CRC-32 matches no entry of a real ROM table.
#[derive(Clone, Debug)]
pub struct RomBuilder {
    version: u16,
    revision: u16,
    size: usize,
    seed: u32,
    exec: bool,
    text: &'static [u8],
}

impl RomBuilder {
    /// A 512 KiB image of Kickstart `version.revision`, e.g. 40.68.
    pub fn new(version: u16, revision: u16) -> RomBuilder {
        RomBuilder {
            version,
            revision,
            size: 512 * 1024,
            seed: 0,
            exec: false,
            text: b"Synthetic test ROM, not a Kickstart\0",
        }
    }

    /// A 256 KiB image, the size of Kickstart 1.x.
    pub fn small(mut self) -> RomBuilder {
        self.size = 256 * 1024;
        self
    }

    /// Changes the generated content, so two images of one version differ.
    pub fn seed(mut self, seed: u32) -> RomBuilder {
        self.seed = seed;
        self
    }

    /// With exec.library's resident tag, as Kickstarts have it: then the image passes for a
    /// Kickstart by its header.
    pub fn exec(mut self) -> RomBuilder {
        self.exec = true;
        self
    }

    /// Laid out like AROS's ROM, which tells itself by "AROS" where Kickstarts have their name.
    pub fn aros(mut self) -> RomBuilder {
        self.text = b"AROS ROM\0";
        self
    }

    pub fn build(&self) -> Vec<u8> {
        let size = self.size;
        let small = size == 256 * 1024;
        let mut rom = vec![0u8; size];
        Noise::new(self.seed ^ (u32::from(self.version) << 16) ^ u32::from(self.revision))
            .fill(&mut rom);
        // First bytes, reset address, version and exec version as in Kickstart ROMs.
        set_u32(&mut rom, 0, if small { 0x1111_4EF9 } else { 0x1114_4EF9 });
        set_u32(&mut rom, 4, if small { 0x00FC_00D2 } else { 0x00F8_00D2 });
        set_u32(&mut rom, 8, 0x0000_FFFF);
        for at in [12, 16] {
            set_u16(&mut rom, at, self.version);
            set_u16(&mut rom, at + 2, self.revision);
        }
        set_u32(&mut rom, 20, 0xFFFF_FFFF);
        rom[24..24 + self.text.len()].copy_from_slice(self.text);
        if self.exec {
            // A resident tag at 0x100: 4AFC, its own address, at 14 the address of its name.
            let base = 0x0100_0000 - size as u32;
            set_u16(&mut rom, 0x100, 0x4AFC);
            set_u32(&mut rom, 0x102, base + 0x100);
            set_u32(&mut rom, 0x10E, base + 0x140);
            rom[0x140..0x14D].copy_from_slice(b"exec.library\0");
        }
        // End: checksum, ROM size, the eight autovector numbers 0x18..0x1F.
        set_u32(&mut rom, size - 0x18, 0);
        set_u32(&mut rom, size - 0x14, size as u32);
        for (i, vector) in (0x18..0x20).enumerate() {
            set_u16(&mut rom, size - 0x10 + i * 2, vector);
        }
        let checksum = carry_checksum(&rom);
        set_u32(&mut rom, size - 0x18, checksum);
        rom
    }
}

/// A generated stand-in for Amiga Forever's `rom.key`. Encoded ROM files are `AMIROMTYPE1`
/// followed by the ROM bytes XOR the key, the key repeated from its first byte.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RomKey(Vec<u8>);

impl RomKey {
    pub fn generated(seed: u32) -> RomKey {
        let mut key = vec![0u8; 1024];
        Noise::new(seed).fill(&mut key);
        RomKey(key)
    }

    /// The content of the `rom.key` file.
    pub fn bytes(&self) -> &[u8] {
        &self.0
    }

    /// The content of an encoded ROM file.
    pub fn encode(&self, rom: &[u8]) -> Vec<u8> {
        let key = self.0.iter().cycle();
        b"AMIROMTYPE1"
            .iter()
            .copied()
            .chain(rom.iter().zip(key).map(|(byte, k)| byte ^ k))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::{be32 as long, sum_with_carry};

    #[test]
    fn has_the_kickstart_header_and_a_valid_checksum() {
        let rom = RomBuilder::new(40, 68).build();
        assert_eq!(rom.len(), 524_288);
        assert_eq!(&rom[..4], &[0x11, 0x14, 0x4E, 0xF9]);
        assert_eq!(&rom[12..16], &[0, 40, 0, 68]);
        assert_eq!(long(&rom, rom.len() - 0x14), 524_288);
        assert_eq!(&rom[rom.len() - 2..], &[0, 0x1F]);
        assert_eq!(sum_with_carry(&rom), 0xFFFF_FFFF);
    }

    #[test]
    fn small_image_is_256_kib() {
        let rom = RomBuilder::new(34, 5).small().build();
        assert_eq!(rom.len(), 262_144);
        assert_eq!(&rom[..4], &[0x11, 0x11, 0x4E, 0xF9]);
        assert_eq!(&rom[12..16], &[0, 34, 0, 5]);
        assert_eq!(sum_with_carry(&rom), 0xFFFF_FFFF);
    }

    #[test]
    fn exec_and_aros_keep_the_checksum() {
        let rom = RomBuilder::new(40, 68).exec().aros().build();
        assert_eq!(&rom[0x100..0x102], &[0x4A, 0xFC]);
        assert_eq!(long(&rom, 0x102), 0x00F8_0100);
        assert_eq!(&rom[24..28], b"AROS");
        assert_eq!(sum_with_carry(&rom), 0xFFFF_FFFF);
    }

    #[test]
    fn seeds_and_versions_give_different_images() {
        let a = RomBuilder::new(40, 68).build();
        assert_eq!(a, RomBuilder::new(40, 68).build());
        assert_ne!(a, RomBuilder::new(40, 68).seed(1).build());
        assert_ne!(a[100..], RomBuilder::new(40, 63).build()[100..]);
    }

    #[test]
    fn encoded_file_decodes_with_the_key() {
        let rom = RomBuilder::new(34, 5).small().build();
        let key = RomKey::generated(7);
        let file = key.encode(&rom);
        assert_eq!(&file[..11], b"AMIROMTYPE1");
        assert_eq!(file.len(), rom.len() + 11);
        assert_ne!(&file[11..15], &rom[..4]);
        let decoded: Vec<u8> = file[11..]
            .iter()
            .enumerate()
            .map(|(i, b)| b ^ key.bytes()[i % key.bytes().len()])
            .collect();
        assert_eq!(decoded, rom);
    }
}
