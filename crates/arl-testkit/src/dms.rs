//! `DmsBuilder`: DMS archives of an ADF with uncompressed and run-length tracks.
//!
//! Format as xDMS 1.3 (public domain) reads it: `pfile.c`, `u_rle.c`, `crc_csum.c`.

use crate::util::{crc16, set_u16, set_u32};

/// Builds a DMS archive of an ADF. Each cylinder (11,264 bytes, 22,528 on HD) is a track; with
/// run-length coding on, a track is stored in mode 1 (SIMPLE) where that is shorter and in mode 0
/// (NOCOMP) otherwise, so an image with empty and full tracks gives both modes.
#[derive(Clone, Debug)]
pub struct DmsBuilder {
    adf: Vec<u8>,
    rle: bool,
    banner: Option<String>,
    file_id: Option<String>,
    password: Option<String>,
}

impl DmsBuilder {
    pub fn new(adf: &[u8]) -> DmsBuilder {
        DmsBuilder {
            adf: adf.to_vec(),
            rle: true,
            banner: None,
            file_id: None,
            password: None,
        }
    }

    /// Every track uncompressed.
    pub fn stored(mut self) -> DmsBuilder {
        self.rle = false;
        self
    }

    /// A banner text, stored as track 0xFFFF before the disk tracks.
    pub fn banner(mut self, text: &str) -> DmsBuilder {
        self.banner = Some(text.to_string());
        self
    }

    /// A FILE_ID.DIZ text, stored as track 80 after the disk tracks.
    pub fn file_id(mut self, text: &str) -> DmsBuilder {
        self.file_id = Some(text.to_string());
        self
    }

    /// Encrypts all tracks but FILE_ID.DIZ as DMS does: each byte XOR a key that starts as the
    /// CRC of the password and runs on through the tracks in file order.
    pub fn password(mut self, password: &str) -> DmsBuilder {
        self.password = Some(password.to_string());
        self
    }

    pub fn build(&self) -> Vec<u8> {
        let adf = &self.adf;
        let hd = adf.len() == 1_802_240;
        let cylinder = if hd { 22_528 } else { 11_264 };
        assert!(
            adf.len().is_multiple_of(cylinder),
            "an ADF holds whole cylinders"
        );
        let mut tracks: Vec<(u16, &[u8])> = Vec::new();
        if let Some(banner) = &self.banner {
            tracks.push((0xFFFF, banner.as_bytes()));
        }
        tracks.extend(adf.chunks(cylinder).enumerate().map(|(n, t)| (n as u16, t)));
        if let Some(text) = &self.file_id {
            tracks.push((80, text.as_bytes()));
        }

        let mut key = self.password.as_ref().map(|p| crc16(p.as_bytes()));
        let mut body = Vec::new();
        let mut any_rle = false;
        for (number, data) in tracks {
            let rle = self
                .rle
                .then(|| run_length(data))
                .filter(|r| r.len() < data.len());
            any_rle |= rle.is_some();
            let mode = u8::from(rle.is_some());
            let mut packed = rle.unwrap_or_else(|| data.to_vec());
            if let Some(key) = key.as_mut().filter(|_| number != 80) {
                for byte in &mut packed {
                    *byte ^= *key as u8;
                    *key = (*key >> 1).wrapping_add(u16::from(*byte));
                }
            }
            let mut header = [0u8; 20];
            header[..2].copy_from_slice(b"TR");
            set_u16(&mut header, 2, number);
            set_u16(&mut header, 6, packed.len() as u16);
            // Length before the run-length stage: with no stage before it, the packed length.
            set_u16(&mut header, 8, packed.len() as u16);
            set_u16(&mut header, 10, data.len() as u16);
            header[13] = mode;
            let sum = data.iter().fold(0u16, |s, &b| s.wrapping_add(u16::from(b)));
            set_u16(&mut header, 14, sum);
            set_u16(&mut header, 16, crc16(&packed));
            let crc = crc16(&header[..18]);
            set_u16(&mut header, 18, crc);
            body.extend_from_slice(&header);
            body.extend_from_slice(&packed);
        }

        let mut file = vec![0u8; 56];
        file[..4].copy_from_slice(b"DMS!");
        let info = if self.password.is_some() { 0x02 } else { 0 }
            | if self.banner.is_some() { 0x08 } else { 0 }
            | if hd { 0x10 } else { 0 };
        set_u16(&mut file, 10, info);
        set_u32(&mut file, 12, 767_793_600); // 1 May 1994, 12:00
        set_u16(&mut file, 18, (adf.len() / cylinder - 1) as u16);
        set_u32(&mut file, 20, body.len() as u32);
        set_u32(&mut file, 24, adf.len() as u32);
        // Disk type: 1 OFS .. 6 FFS with directory cache, from the bootblock's DOS flag.
        let disk_type = match adf[..4] {
            [b'D', b'O', b'S', flag @ 0..=5] => u16::from(flag) + 1,
            _ => 0,
        };
        set_u16(&mut file, 50, disk_type);
        set_u16(&mut file, 52, u16::from(any_rle));
        let crc = crc16(&file[4..54]);
        set_u16(&mut file, 54, crc);
        file.extend_from_slice(&body);
        file
    }
}

/// DMS run-length coding: 0x90 n b repeats b n times (n 1..254), 0x90 0xFF b hi lo repeats it
/// hi·256+lo times, 0x90 0x00 is a single 0x90.
fn run_length(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut rest = data;
    while let Some(&byte) = rest.first() {
        let run = rest.iter().take(65_535).take_while(|&&b| b == byte).count();
        let literal = if byte == 0x90 { 2 * run } else { run };
        if run >= 255 {
            out.extend_from_slice(&[0x90, 0xFF, byte, (run >> 8) as u8, run as u8]);
        } else if literal > 3 {
            out.extend_from_slice(&[0x90, run as u8, byte]);
        } else if byte == 0x90 {
            (0..run).for_each(|_| out.extend_from_slice(&[0x90, 0x00]));
        } else {
            out.extend_from_slice(&rest[..run]);
        }
        rest = &rest[run..];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adf::AdfBuilder;
    use crate::check;

    /// The content of a DMS archive as an independent reader sees it.
    #[derive(Default)]
    struct Unpacked {
        info: u16,
        disk_type: u16,
        modes: Vec<u8>,
        adf: Vec<u8>,
        banner: Vec<u8>,
        file_id: Vec<u8>,
    }

    fn word(b: &[u8], at: usize) -> u16 {
        u16::from_be_bytes([b[at], b[at + 1]])
    }

    fn unpack(file: &[u8], password: Option<&str>) -> Unpacked {
        assert_eq!(&file[..4], b"DMS!");
        assert_eq!(word(file, 54), check::crc16(&file[4..54]), "header CRC");
        let mut result = Unpacked {
            info: word(file, 10),
            disk_type: word(file, 50),
            ..Unpacked::default()
        };
        let mut key = password.map(|p| check::crc16(p.as_bytes()));
        let mut rest = &file[56..];
        while !rest.is_empty() {
            assert_eq!(&rest[..2], b"TR");
            assert_eq!(
                word(rest, 18),
                check::crc16(&rest[..18]),
                "track header CRC"
            );
            let number = word(rest, 2);
            let packed_len = word(rest, 6) as usize;
            let len = word(rest, 10) as usize;
            let mode = rest[13];
            let mut packed = rest[20..20 + packed_len].to_vec();
            assert_eq!(word(rest, 16), check::crc16(&packed), "track data CRC");
            if let Some(key) = key.as_mut().filter(|_| number != 80) {
                for byte in &mut packed {
                    let cipher = *byte;
                    *byte ^= *key as u8;
                    *key = (*key >> 1).wrapping_add(u16::from(cipher));
                }
            }
            let mut track = Vec::with_capacity(len);
            match mode {
                0 => track.extend_from_slice(&packed[..len]),
                1 => {
                    let mut input = packed.iter().copied();
                    while track.len() < len {
                        let a = input.next().unwrap();
                        match (a, if a == 0x90 { input.next().unwrap() } else { 0 }) {
                            (0x90, 0) => track.push(0x90),
                            (0x90, n) => {
                                let byte = input.next().unwrap();
                                let n = if n == 0xFF {
                                    usize::from(input.next().unwrap()) << 8
                                        | usize::from(input.next().unwrap())
                                } else {
                                    usize::from(n)
                                };
                                track.resize(track.len() + n, byte);
                            }
                            (a, _) => track.push(a),
                        }
                    }
                }
                _ => panic!("mode {mode} is not written"),
            }
            let sum = track.iter().map(|&b| u32::from(b)).sum::<u32>() as u16;
            assert_eq!(word(rest, 14), sum, "track checksum");
            match number {
                0xFFFF => result.banner = track,
                80 => result.file_id = track,
                _ => {
                    assert_eq!(result.adf.len(), number as usize * len);
                    result.modes.push(mode);
                    result.adf.extend_from_slice(&track);
                }
            }
            rest = &rest[20 + packed_len..];
        }
        result
    }

    #[test]
    fn unpacks_to_the_same_adf_with_both_modes() {
        let adf = AdfBuilder::new().bootable().dos_type(1).build();
        let mut noisy = AdfBuilder::new().trackloader().seed(4).build();
        noisy[..11_264 * 40].copy_from_slice(&adf[..11_264 * 40]);
        let unpacked = unpack(&DmsBuilder::new(&noisy).build(), None);
        assert_eq!(unpacked.adf, noisy);
        assert_eq!(unpacked.disk_type, 2);
        assert!(unpacked.modes[..40].iter().all(|&m| m == 1));
        assert!(unpacked.modes[40..].iter().all(|&m| m == 0));
    }

    #[test]
    fn stored_archive_has_only_uncompressed_tracks() {
        let adf = AdfBuilder::new().build();
        let file = DmsBuilder::new(&adf).stored().build();
        assert_eq!(file.len(), 56 + 80 * (20 + 11_264));
        let unpacked = unpack(&file, None);
        assert_eq!(unpacked.adf, adf);
        assert!(unpacked.modes.iter().all(|&m| m == 0));
    }

    #[test]
    fn runs_of_every_length_and_0x90_bytes_survive() {
        let mut adf = AdfBuilder::new().build();
        let mut at = 0;
        for run in [1, 2, 3, 4, 5, 253, 254, 255, 256, 1000, 11_264] {
            for byte in [0x90, 0x41] {
                let end = (at + run).min(adf.len());
                adf[at..end].fill(byte);
                at = end;
            }
        }
        let unpacked = unpack(&DmsBuilder::new(&adf).build(), None);
        assert_eq!(unpacked.adf, adf);
    }

    #[test]
    fn banner_file_id_and_hd_flags() {
        let adf = AdfBuilder::new().hd().build();
        let file = DmsBuilder::new(&adf)
            .banner("Hello")
            .file_id("Synthetic disk")
            .build();
        let unpacked = unpack(&file, None);
        assert_eq!(unpacked.adf, adf);
        assert_eq!(unpacked.modes.len(), 80);
        assert_eq!(unpacked.banner, b"Hello");
        assert_eq!(unpacked.file_id, b"Synthetic disk");
        assert_eq!(unpacked.info & 0x18, 0x18);
    }

    #[test]
    fn encrypted_archive_needs_the_password() {
        let adf = AdfBuilder::new().bootable().volume("Secret").build();
        let file = DmsBuilder::new(&adf)
            .password("amiga")
            .file_id("plain")
            .build();
        let unpacked = unpack(&file, Some("amiga"));
        assert_eq!(unpacked.info & 0x02, 0x02);
        assert_eq!(unpacked.adf, adf);
        assert_eq!(unpacked.file_id, b"plain");
        let plain = DmsBuilder::new(&adf).build();
        assert_ne!(file[56..], plain[56..]);
    }
}
