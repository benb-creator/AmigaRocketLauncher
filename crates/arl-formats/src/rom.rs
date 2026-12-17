//! Kickstart ROM identification (`platforms.md` 6): size and header, `AMIROMTYPE1` decoding,
//! CRC-32 and SHA-1 against the ROM table, else the version in the header.

use arl_model::{AmigaModel, Kickstart, KickstartVersion, RomIdentity, RomRole};
use sha1::{Digest, Sha1};

/// A ROM file's content, decoded, with its checksums.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RomImage {
    /// Bytes of the decoded ROM.
    pub size: usize,
    pub crc32: u32,
    pub sha1: [u8; 20],
    /// WHDLoad's CRC16, by which a slave asks for a Kickstart image (CRC-16/ARC).
    pub crc16: u16,
    /// The file has the `AMIROMTYPE1` header and needs `rom.key`.
    pub encoded: bool,
    /// Exec version and revision from the header of a Kickstart ROM; none for other ROMs:
    /// extended, boot and expansion ROMs, AROS, a file decoded with the wrong key.
    pub kickstart: Option<(u16, u16)>,
}

/// Why a ROM file is no Kickstart ROM to use.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RomError {
    #[error("the ROM is encoded and no rom.key was found")]
    KeyMissing,
    #[error("not a Kickstart ROM")]
    NotKickstart,
    #[error("Kickstart {0}.{1} is a pre-release")]
    PreRelease(u16, u16),
    /// A Kickstart of the A3000, which no machine here is.
    #[error("Kickstart {0}.{1} is the A3000's")]
    A3000(u16, u16),
}

impl RomImage {
    /// The header of Amiga Forever's encoded ROM files.
    pub const ENCODED: &'static [u8] = b"AMIROMTYPE1";
    /// Sizes of Kickstart and extended ROMs: 256 KiB, 512 KiB, 1 MiB.
    pub const SIZES: [u64; 3] = [256 * 1024, 512 * 1024, 1024 * 1024];

    /// True if a file of `size` bytes that starts with `head` is a ROM: `AMIROMTYPE1` and a ROM
    /// size after it, or a ROM size and the start of a Kickstart (`11 11 4E F9` for 256 KiB,
    /// `11 14 4E F9` for larger ones).
    pub fn fits(head: &[u8], size: u64) -> bool {
        match head.strip_prefix(RomImage::ENCODED) {
            Some(_) => size
                .checked_sub(RomImage::ENCODED.len() as u64)
                .is_some_and(|size| RomImage::SIZES.contains(&size)),
            None => {
                RomImage::SIZES.contains(&size)
                    && (head.starts_with(&[0x11, 0x11, 0x4E, 0xF9])
                        || head.starts_with(&[0x11, 0x14, 0x4E, 0xF9]))
            }
        }
    }

    /// The ROM in a file's content; an `AMIROMTYPE1` file is decoded with `key`, the content of
    /// `rom.key` (the ROM bytes XOR the key, repeated). The checksums are those of the decoded
    /// ROM, as ROM tables and WHDLoad take them.
    pub fn new(file: &[u8], key: Option<&[u8]>) -> Result<RomImage, RomError> {
        // CRC-16/ARC ("ANSI" in WHDLoad's autodoc, resload_CRC16): polynomial $8005 reflected,
        // start 0. Checked against slaves' ws_kickcrc for Kickstart 1.3 and 3.1.
        const CRC16: [u16; 256] = {
            let mut table = [0; 256];
            let mut i = 0;
            while i < 256 {
                let mut crc = i as u16;
                let mut bit = 0;
                while bit < 8 {
                    crc = if crc & 1 != 0 {
                        crc >> 1 ^ 0xA001
                    } else {
                        crc >> 1
                    };
                    bit += 1;
                }
                table[i] = crc;
                i += 1;
            }
            table
        };
        let (rom, encoded) = match file.strip_prefix(RomImage::ENCODED) {
            Some(encoded) => {
                let key = key
                    .filter(|key| !key.is_empty())
                    .ok_or(RomError::KeyMissing)?;
                let decoded: Vec<u8> = encoded
                    .iter()
                    .zip(key.iter().cycle())
                    .map(|(byte, k)| byte ^ k)
                    .collect();
                (std::borrow::Cow::Owned(decoded), true)
            }
            None => (std::borrow::Cow::Borrowed(file), false),
        };
        Ok(RomImage {
            size: rom.len(),
            crc32: crc32fast::hash(&rom),
            sha1: Sha1::digest(&rom).into(),
            crc16: (rom.iter()).fold(0, |crc, &byte| {
                crc >> 8 ^ CRC16[usize::from(crc as u8 ^ byte)]
            }),
            encoded,
            kickstart: RomImage::header(&rom),
        })
    }

    /// The exec version and revision of a Kickstart ROM of 256 or 512 KiB: it starts as one, its
    /// checksum is right, it holds exec.library and it is not AROS. The header has the version at
    /// 12; Kickstart 1.0 and 1.1 have only that of exec, at 16.
    fn header(rom: &[u8]) -> Option<(u16, u16)> {
        let word = |at: usize| u16::from_be_bytes([rom[at], rom[at + 1]]);
        let long = |at: usize| u32::from_be_bytes([rom[at], rom[at + 1], rom[at + 2], rom[at + 3]]);
        let start: u32 = match rom.len() {
            0x40000 => 0x1111_4EF9,
            0x80000 => 0x1114_4EF9,
            _ => return None,
        };
        if long(0) != start || rom[24..].starts_with(b"AROS") {
            return None;
        }
        // The sum of all longwords with end-around carry is 0xFFFFFFFF.
        let sum = rom.as_chunks::<4>().0.iter().fold(0u32, |sum, &bytes| {
            let (sum, carry) = sum.overflowing_add(u32::from_be_bytes(bytes));
            sum + u32::from(carry)
        });
        if sum != 0xFFFF_FFFF {
            return None;
        }
        // A resident tag: 4AFC, its own address, ..., at 14 the address of its name. Extended,
        // boot and expansion ROMs hold no exec.
        let base = 0x0100_0000 - rom.len() as u32;
        let exec = (0..rom.len() - 26).step_by(2).any(|at| {
            word(at) == 0x4AFC
                && long(at + 2) == base + at as u32
                && long(at + 14)
                    .checked_sub(base)
                    .and_then(|name| rom.get(name as usize..)?.get(..13))
                    == Some(b"exec.library\0")
        });
        let at = if word(12) == 0xFFFF { 16 } else { 12 };
        exec.then(|| (word(at), word(at + 2)))
    }
}

/// Known ROMs by checksum.
#[derive(Clone, Debug)]
pub struct RomTable {
    roms: Vec<RomIdentity>,
}

impl RomTable {
    /// The table built into the program: the facts of `platforms.md` 6, from WinUAE's
    /// `rommgr.cpp` (https://github.com/tonioni/WinUAE/blob/master/rommgr.cpp).
    pub fn standard() -> RomTable {
        use AmigaModel::{A500, A500Plus, A600, A1200, A4000, Cd32, Cdtv};
        use KickstartVersion::{V1_2, V1_3, V1_4, V2_04, V2_05, V3_0, V3_1, V3_1_4, V3_2, V3X};
        use RomRole::{Extended, Kickstart as Main, KickstartWithExtended};
        const OLD: &[AmigaModel] = &[A500, A500Plus, A600];
        // Version, exec version and revision, models, role, CRC-32, SHA-1.
        type Row = (
            KickstartVersion,
            (u16, u16),
            &'static [AmigaModel],
            RomRole,
            u32,
            &'static str,
        );
        #[rustfmt::skip]
        let roms: [Row; 37] = [
            (V1_2, (33, 180), &[A500], Main, 0xA6CE1636, "11f9e62cf299f72184835b7b2a70a16333fc0d88"),
            (V1_3, (34, 5), &[A500], Main, 0xC4F0F55F, "891e9a547772fe0c6c19b610baf8bc4ea7fcb785"),
            // The CDTV's and A570's extended ROMs, beside Kickstart 1.3.
            (V1_3, (34, 5), &[Cdtv], Extended, 0x42BAA124, "7ba40ffa17e500ed9fed041f3424bd81d9c907be"),
            (V1_3, (34, 5), &[Cdtv], Extended, 0xCEAE68D2, "5bc114bba29f60a614a311745b3e2464bfa06846"),
            (V1_3, (34, 5), &[Cdtv], Extended, 0x30B54232, "ed7e461d1fff3cda321631ae42b80e3cd4fa5ebb"),
            // The A3000's: its SuperKickstart 1.3, 1.4, 2.04 and 3.1.
            (V1_3, (34, 5), &[], Main, 0xE0F37258, "c39bd9094d4e5f4e28c1411f3086950406062e87"),
            (V1_4, (36, 16), &[], Main, 0xBC0EC13F, "f76316bf36dff14b20fa349ed02e4b11dd932b07"),
            (V2_04, (37, 175), &[], Main, 0x234A7233, "d82ebb59afc53540ddf2d7187ecf239b7ea91590"),
            (V3_1, (40, 68), &[], Main, 0xEFB239CC, "f8e210d72b4c4853e0c9b85d223ba20e3d1b36ee"),
            (V2_04, (37, 175), &[A500Plus], Main, 0xC3BDB240, "c5839f5cb98a7a8947065c3ed2f14f5f42e334a1"),
            (V2_05, (37, 299), &[A600], Main, 0x83028FB5, "87508de834dc7eb47359cede72d2e3c8a2e5d8db"),
            (V2_05, (37, 300), &[A600], Main, 0x64466C2A, "f72d89148dac39c696e30b10859ebc859226637b"),
            (V2_05, (37, 350), &[A600], Main, 0x43B0DF7B, "02843c4253bbd29aba535b0aa3bd9a85034ecde4"),
            (V3_0, (39, 106), &[A1200], Main, 0x6C9B07D2, "70033828182fffc7ed106e5373a8b89dda76faa5"),
            // Not in platforms.md; WinUAE's entry, checked against Amiga Forever's
            // amiga-os-300-a4000.rom.
            (V3_0, (39, 106), &[A4000], Main, 0x9E6AC152, "f0b4e9e29e12218c2d5bd7020e4e785297d91fd7"),
            (V3_1, (40, 63), OLD, Main, 0xFC24AE0D, "3b7f1493b27e212830f989f26ca76c02049f09ca"),
            (V3_1, (40, 68), &[A1200], Main, 0x1483A091, "e21545723fe8374e91342617604f1b3d703094f1"),
            (V3_1, (40, 68), &[A4000], Main, 0xD6BAE334, "5fe04842d04a489720f0f4bb0e46948199406f49"),
            (V3_1, (40, 68), &[A4000], Main, 0x43B6DD22, "c3c481160866e60d085e436a24db3617ff60b5f9"),
            // The A4000's later 3.1, and the A4000T's.
            (V3_1, (40, 70), &[A4000], Main, 0x2B4566F1, "81c631dd096bbb31d2af90299c76b774db74076c"),
            (V3_1, (40, 70), &[A4000], Main, 0x75932C3A, "b0ec8b84d6768321e01209f11e6248f2f5281a21"),
            (V3X, (45, 57), &[A4000], Main, 0x3AC99EDC, "3cbfc9e1fe396360157bd161de74fc901abee7ec"),
            (V3_1, (40, 60), &[Cd32], Main, 0x1E62D4A5, "3525be8887f79b5929e017b42380a79edfee542d"),
            (V3_1, (40, 60), &[Cd32], Extended, 0x87746BE2, "5bef3d628ce59cc02a66e6e4ae0da48f60e78f7f"),
            (V3_1, (40, 60), &[Cd32], KickstartWithExtended, 0xF5D4F3C8, "9fa14825c40a2475a2eba5cf325bd483c447e7c1"),
            (V3_1_4, (46, 143), OLD, Main, 0xD52B52FD, "8a2405087ce182225656dd0b93069c45743f9e34"),
            (V3_1_4, (46, 143), &[A1200], Main, 0xF17FA97F, "6355a9ed5dc840422f9b73308a91be0d0bb506bd"),
            (V3_1_4, (46, 143), OLD, Main, 0x568F8786, "d81cd6f131040895843d9dfa95a45bc95edd9704"),
            (V3_1_4, (46, 143), &[A1200], Main, 0xB87506A7, "ef36c4638ee45de6bb93701761216c958cd0d57b"),
            (V3_2, (47, 96), &[A500, A500Plus, A600, Cdtv], Main, 0x8173D7B6, "b88e364daf23c9c9920e548b0d3d944e65b1031d"),
            (V3_2, (47, 96), &[A1200], Main, 0xBD1FF75E, "5b2982876fec2166673be447643881262c84090e"),
            (V3_2, (47, 102), OLD, Main, 0x4F078456, "8f64ada68a7f128ba782e8dc9fa583344171590a"),
            (V3_2, (47, 102), &[A1200], Main, 0x2B653371, "0984fc0df07dc0585db0923d580629f70fca420d"),
            (V3_2, (47, 111), OLD, Main, 0xE4458462, "7d5ebe686b69d59a863cc77a36b2cd60359a9ed2"),
            (V3_2, (47, 111), &[A1200], Main, 0x5C40328A, "d9622547d84741b52c5472607f9aca75565cbba3"),
            (V3_2, (47, 115), OLD, Main, 0xE1F50B0B, "a9d51491d4b1356673621b61f789aed979bd01be"),
            (V3_2, (47, 115), &[A1200], Main, 0xB18D3B67, "3f48ef0eca607855d7872796ba886d7889451fad"),
        ];
        RomTable::new(
            roms.iter()
                .map(
                    |&(version, revision, models, role, crc32, sha1)| RomIdentity {
                        kickstart: Kickstart { version, revision },
                        models: models.to_vec(),
                        role,
                        crc32,
                        sha1: std::array::from_fn(|i| {
                            u8::from_str_radix(&sha1[i * 2..i * 2 + 2], 16).expect("hex digits")
                        }),
                    },
                )
                .collect(),
        )
    }

    pub fn new(roms: Vec<RomIdentity>) -> RomTable {
        RomTable { roms }
    }

    pub fn roms(&self) -> &[RomIdentity] {
        &self.roms
    }

    /// The known ROM with the image's CRC-32 and SHA-1, else a Kickstart by the version in its
    /// header, for no model in particular: the header names none.
    pub fn identify(&self, rom: &RomImage) -> Result<RomIdentity, RomError> {
        let known =
            (self.roms.iter()).find(|known| known.crc32 == rom.crc32 && known.sha1 == rom.sha1);
        match known {
            Some(known) if known.models.is_empty() => {
                let (version, revision) = known.kickstart.revision;
                return Err(RomError::A3000(version, revision));
            }
            Some(known) => return Ok(known.clone()),
            None => {}
        }
        let revision = rom.kickstart.ok_or(RomError::NotKickstart)?;
        Ok(RomIdentity {
            kickstart: Kickstart {
                version: KickstartVersion::of(revision)
                    .ok_or(RomError::PreRelease(revision.0, revision.1))?,
                revision,
            },
            models: Vec::new(),
            role: RomRole::Kickstart,
            crc32: rom.crc32,
            sha1: rom.sha1,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use arl_testkit::{RomBuilder, RomKey};

    use super::*;

    #[test]
    fn crc16_is_whdloads() {
        // CRC-16/ARC's check value.
        let rom = RomImage::new(b"123456789", None).unwrap();
        assert_eq!(rom.crc16, 0xBB3D);
        let encoded = RomKey::generated(3);
        let file = encoded.encode(b"123456789");
        assert_eq!(
            RomImage::new(&file, Some(encoded.bytes())).unwrap().crc16,
            0xBB3D
        );
    }

    #[test]
    fn encoded_rom_is_decoded_with_a_generated_key() {
        let rom = RomBuilder::new(40, 68).build();
        let key = RomKey::generated(7);
        let file = key.encode(&rom);
        assert!(RomImage::fits(&file[..64], file.len() as u64));

        let plain = RomImage::new(&rom, None).unwrap();
        let decoded = RomImage::new(&file, Some(key.bytes())).unwrap();
        assert!(decoded.encoded && !plain.encoded);
        assert_eq!(decoded.size, 524_288);
        assert_eq!(decoded.crc32, crc32fast::hash(&rom));
        assert_eq!((decoded.crc32, decoded.sha1), (plain.crc32, plain.sha1));

        let wrong = RomImage::new(&file, Some(RomKey::generated(8).bytes())).unwrap();
        assert_ne!(wrong.crc32, plain.crc32);
        assert_eq!(RomImage::new(&file, None), Err(RomError::KeyMissing));
        assert_eq!(RomImage::new(&file, Some(&[])), Err(RomError::KeyMissing));
    }

    #[test]
    fn size_and_header_tell_roms() {
        let small = RomBuilder::new(34, 5).small().build();
        assert!(RomImage::fits(&small[..64], small.len() as u64));
        let large = RomBuilder::new(40, 63).build();
        assert!(RomImage::fits(&large[..64], large.len() as u64));
        assert!(!RomImage::fits(&large[..64], 600_000));
        assert!(!RomImage::fits(&[0u8; 64], 524_288));
        let encoded = RomKey::generated(1).encode(&small);
        assert!(!RomImage::fits(&encoded[..64], 262_144));
    }

    #[test]
    fn a_table_identifies_by_crc_and_sha1() {
        let rom = RomImage::new(&RomBuilder::new(40, 68).seed(3).build(), None).unwrap();
        let identity = RomIdentity {
            kickstart: Kickstart {
                version: KickstartVersion::V3_1,
                revision: (40, 68),
            },
            models: vec![AmigaModel::A1200],
            role: RomRole::Kickstart,
            crc32: rom.crc32,
            sha1: rom.sha1,
        };
        let table = RomTable::new(vec![identity.clone()]);
        assert_eq!(table.identify(&rom), Ok(identity));
        let other = RomImage {
            sha1: [0; 20],
            ..rom.clone()
        };
        assert_eq!(table.identify(&other), Err(RomError::NotKickstart));
        // A synthetic ROM is never a real one.
        assert!(RomTable::standard().identify(&rom).is_err());
    }

    #[test]
    fn a_kickstart_missing_from_the_table_is_known_by_its_header() {
        let table = RomTable::standard();
        let file = RomBuilder::new(40, 70).exec().build();
        let rom = RomImage::new(&file, None).unwrap();
        assert_eq!(rom.kickstart, Some((40, 70)));
        let identity = table.identify(&rom).unwrap();
        assert_eq!(identity.kickstart.version, KickstartVersion::V3_1);
        assert_eq!(identity.kickstart.revision, (40, 70));
        assert_eq!(identity.role, RomRole::Kickstart);
        assert!(identity.models.is_empty());

        // Also encoded, and 256 KiB.
        let key = RomKey::generated(2);
        let small = key.encode(&RomBuilder::new(34, 5).small().seed(1).exec().build());
        let rom = RomImage::new(&small, Some(key.bytes())).unwrap();
        let version = table.identify(&rom).map(|rom| rom.kickstart.version);
        assert_eq!(version, Ok(KickstartVersion::V1_3));
        // Decoded with the wrong key, it is none.
        let wrong = RomImage::new(&small, Some(RomKey::generated(3).bytes())).unwrap();
        assert_eq!(table.identify(&wrong), Err(RomError::NotKickstart));

        // Cloanto's 3.X; the Walker's pre-release.
        let x = RomImage::new(&RomBuilder::new(45, 57).exec().build(), None).unwrap();
        let version = table.identify(&x).map(|rom| rom.kickstart.version);
        assert_eq!(version, Ok(KickstartVersion::V3X));
        let walker = RomImage::new(&RomBuilder::new(43, 1).exec().build(), None).unwrap();
        assert_eq!(table.identify(&walker), Err(RomError::PreRelease(43, 1)));
    }

    #[test]
    fn other_roms_are_no_kickstarts() {
        let table = RomTable::standard();
        let identify = |file: &[u8]| table.identify(&RomImage::new(file, None).unwrap());
        // Without exec: an extended ROM, a boot or expansion ROM.
        assert_eq!(
            identify(&RomBuilder::new(40, 60).build()),
            Err(RomError::NotKickstart)
        );
        assert_eq!(
            identify(&RomBuilder::new(46, 12).exec().aros().build()),
            Err(RomError::NotKickstart)
        );
        // A wrong checksum, odd sizes, no header.
        let mut broken = RomBuilder::new(40, 68).exec().build();
        broken[1000] ^= 1;
        assert_eq!(identify(&broken), Err(RomError::NotKickstart));
        let boot = &RomBuilder::new(40, 68).exec().build()[..8192];
        assert_eq!(identify(boot), Err(RomError::NotKickstart));
        assert_eq!(identify(&[0u8; 262_144]), Err(RomError::NotKickstart));
    }

    #[test]
    fn standard_table_has_one_entry_per_checksum() {
        let table = RomTable::standard();
        let roms = table.roms();
        assert!(roms.len() >= 25);
        for (i, rom) in roms.iter().enumerate() {
            assert!(roms[i + 1..].iter().all(|other| other.crc32 != rom.crc32));
        }
        let a3000 = roms.iter().filter(|rom| rom.models.is_empty()).count();
        assert_eq!(a3000, 4);
        let a1200 = roms.iter().find(|rom| rom.crc32 == 0x1483A091).unwrap();
        assert_eq!(a1200.kickstart.revision, (40, 68));
        assert_eq!(a1200.sha1[..4], [0xe2, 0x15, 0x45, 0x72]);
    }

    #[test]
    fn a_kickstart_known_by_its_header_serves_its_version_after_the_models_own() {
        use std::rc::Rc;

        use arl_model::{KickstartRom, MachineProfile, RomSet, SourceId};

        let rom = |identity: RomIdentity, name: &str| {
            Rc::new(KickstartRom {
                identity,
                source: SourceId::Device,
                path: PathBuf::from(name).into(),
                encoded: false,
                from_thea1200: false,
            })
        };
        let a500 = MachineProfile::A500.machine();
        let header = RomImage::new(&RomBuilder::new(34, 5).small().exec().build(), None).unwrap();
        let own = RomImage::new(&RomBuilder::new(34, 5).small().seed(1).build(), None).unwrap();
        let sk = RomImage::new(&RomBuilder::new(34, 5).small().seed(2).build(), None).unwrap();
        let known = |image: &RomImage, models: &[AmigaModel]| RomIdentity {
            kickstart: Kickstart {
                version: KickstartVersion::V1_3,
                revision: (34, 5),
            },
            models: models.to_vec(),
            role: RomRole::Kickstart,
            crc32: image.crc32,
            sha1: image.sha1,
        };
        // As the standard table has them: the A500's 1.3 and, without models, the A3000's.
        let table = RomTable::new(vec![known(&own, &[AmigaModel::A500]), known(&sk, &[])]);

        // A 1.3 by its header alone, for no model, serves "1.3 (A500)".
        let unknown = rom(table.identify(&header).unwrap(), "amiga-os-130.rom");
        assert!(unknown.identity.models.is_empty());
        let set = RomSet::new();
        set.list().push(unknown.clone());
        assert_eq!(set.best_for(&a500), Some(unknown.clone()));
        // Not a Kickstart 1.3 on an A1200, nor a 3.1.
        assert_eq!(set.best_for(&MachineProfile::A1200.machine()), None);

        // The A3000's 1.3 is no Kickstart here, so it serves no A500.
        assert_eq!(table.identify(&sk), Err(RomError::A3000(34, 5)));

        // With the A500's own 1.3, that one, whatever the order.
        let a500_rom = rom(table.identify(&own).unwrap(), "kick34005.A500");
        set.list().push(a500_rom.clone());
        assert_eq!(set.best_for(&a500), Some(a500_rom.clone()));
        let set = RomSet::new();
        set.list().push(a500_rom.clone());
        set.list().push(unknown);
        assert_eq!(set.best_for(&a500), Some(a500_rom));
    }

    /// The user's own Amiga Forever ROMs, read in place when the folder exists (set `ARL_ROMS`
    /// to use another folder); skipped elsewhere.
    #[test]
    fn real_encoded_roms_when_present() {
        let folder = std::env::var_os("ARL_ROMS")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/workspace/arl-roms"));
        let Ok(key) = std::fs::read(folder.join("rom.key")) else {
            return;
        };
        let table = RomTable::standard();
        use AmigaModel::{A500, A600, A1200, A4000, Cd32};
        use KickstartVersion::{V1_1, V1_3, V3_0, V3_1};
        // A model from the table; ROMs missing from it by their header, for no model.
        let expected = [
            ("amiga-os-130.rom", Some((V1_3, Some(A500)))),
            ("amiga-os-300-a1200.rom", Some((V3_0, Some(A1200)))),
            ("amiga-os-300-a4000.rom", Some((V3_0, Some(A4000)))),
            ("amiga-os-310-a600.rom", Some((V3_1, Some(A600)))),
            ("amiga-os-310-a1200.rom", Some((V3_1, Some(A1200)))),
            ("amiga-os-310-a4000.rom", Some((V3_1, Some(A4000)))),
            ("amiga-os-310-cd32.rom", Some((V3_1, Some(Cd32)))),
            ("amiga-os-110-pal.rom", Some((V1_1, None))),
            ("amiga-os-110-ntsc.rom", Some((V1_1, None))),
            ("amiga-crt-310-cd32-fmv.rom", None),
        ];
        for (name, known) in expected {
            let Ok(file) = std::fs::read(folder.join(name)) else {
                continue;
            };
            assert!(RomImage::fits(&file[..64], file.len() as u64), "{name}");
            let rom = RomImage::new(&file, Some(&key)).unwrap();
            let found = table.identify(&rom);
            match (known, found) {
                (Some((version, model)), Ok(found)) => {
                    assert_eq!(found.kickstart.version, version, "{name}");
                    let models = &found.models;
                    assert!(model.map_or(models.is_empty(), |model| models.contains(&model)));
                }
                (None, found) => assert!(found.is_err(), "{name}"),
                (Some(_), Err(error)) => panic!("{name}: {error}"),
            }
        }
    }
}
