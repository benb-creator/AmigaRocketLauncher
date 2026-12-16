//! Generic helpers of the builders: checksums, deterministic content, text encoding.

/// CRC-16 as LHA and DMS use it: polynomial 0x8005 reflected (0xA001), start value 0.
pub(crate) fn crc16(data: &[u8]) -> u16 {
    let mut crc = 0u16;
    for &byte in data {
        crc ^= u16::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xA001
            } else {
                crc >> 1
            };
        }
    }
    crc
}

/// The Amiga checksum of bootblocks and Kickstart ROMs: the value that makes the 32-bit sum of all
/// big-endian longwords, with end-around carry, equal to 0xFFFFFFFF. `data` holds 0 where the
/// checksum goes.
pub(crate) fn carry_checksum(data: &[u8]) -> u32 {
    let mut sum = 0u64;
    for long in data.as_chunks::<4>().0 {
        sum += u64::from(u32::from_be_bytes(*long));
        sum = (sum & 0xFFFF_FFFF) + (sum >> 32);
    }
    !(sum as u32)
}

/// The checksum of AmigaDOS blocks (root, bitmap): the negated 32-bit sum of all longwords, so the
/// block sums to 0.
pub(crate) fn block_checksum(block: &[u8]) -> u32 {
    block
        .as_chunks::<4>()
        .0
        .iter()
        .fold(0u32, |sum, long| {
            sum.wrapping_add(u32::from_be_bytes(*long))
        })
        .wrapping_neg()
}

/// Bytes that differ per seed and stay the same between runs (xorshift32).
pub(crate) struct Noise(u32);

impl Noise {
    pub(crate) fn new(seed: u32) -> Noise {
        // xorshift never leaves 0; mixing in a constant keeps seed 0 usable.
        Noise(seed ^ 0x9E37_79B9)
    }

    pub(crate) fn fill(&mut self, buffer: &mut [u8]) {
        for chunk in buffer.chunks_mut(4) {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 17;
            self.0 ^= self.0 << 5;
            chunk.copy_from_slice(&self.0.to_be_bytes()[..chunk.len()]);
        }
    }
}

/// ISO-8859-1, the character set of Amiga file names and strings; other characters become `?`.
pub(crate) fn latin1(text: &str) -> Vec<u8> {
    text.chars()
        .map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?'))
        .collect()
}

/// A stand-in for a Workbench icon (`.info`): the DiskObject magic `E3 10 00 01`, then zeros.
pub(crate) fn icon() -> Vec<u8> {
    let mut icon = vec![0u8; 78];
    icon[..4].copy_from_slice(&[0xE3, 0x10, 0x00, 0x01]);
    icon
}

pub(crate) fn set_u16(buffer: &mut [u8], at: usize, value: u16) {
    buffer[at..at + 2].copy_from_slice(&value.to_be_bytes());
}

pub(crate) fn set_u32(buffer: &mut [u8], at: usize, value: u32) {
    buffer[at..at + 4].copy_from_slice(&value.to_be_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc16_matches_the_arc_check_value() {
        // CRC-16/ARC check value of the catalogue of parametrised CRC algorithms.
        assert_eq!(crc16(b"123456789"), 0xBB3D);
    }

    #[test]
    fn noise_depends_on_the_seed_only() {
        let mut a = [0u8; 10];
        let mut b = [0u8; 10];
        let mut c = [0u8; 10];
        Noise::new(1).fill(&mut a);
        Noise::new(1).fill(&mut b);
        Noise::new(2).fill(&mut c);
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert!(a.iter().any(|&x| x != 0));
    }

    #[test]
    fn latin1_keeps_umlauts_and_replaces_the_rest() {
        assert_eq!(latin1("Lösung €"), b"L\xF6sung ?");
    }
}
