//! WHDLoad slave inspection: the `WHDLoadSlave` structure (http://whdload.de/docs/autodoc.html,
//! `formats-and-storage.md` 1.3).

use arl_model::{SlaveInfo, Year};

use crate::text::Encoding;

/// What the header of a WHDLoad slave says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slave {
    /// `ws_Version`: the WHDLoad version the slave needs.
    pub version: u16,
    /// `ws_Flags`.
    pub flags: u16,
    /// `ws_BaseMemSize`: the chip memory the program gets.
    pub base_memory: u32,
    /// `ws_ExpMem` (from version 8): expansion memory; negative when the slave takes it only if
    /// there is enough.
    pub expansion_memory: i32,
    /// `ws_keyexit` (from version 4): the raw key code that quits, `$59` for F10.
    pub quit_key: Option<u8>,
    /// `ws_CurrentDir`: the folder below the slave's that WHDLoad reads the game's files from.
    pub current_dir: Option<String>,
    /// `ws_name`, the program's name (from version 10).
    pub name: Option<String>,
    /// `ws_copy`: years and copyright holders, "1991 Team, 1992 Label" (from version 10).
    pub copy: Option<String>,
    /// `ws_info`, lines separated by `\n` (from version 10).
    pub info: Option<String>,
    /// The Kickstart images WHDLoad loads, any one of them (from version 16): `ws_kickname`, or the
    /// names of the table it points to when `ws_kickcrc` is `$FFFF`. Empty for none.
    pub kickstarts: Vec<KickstartImage>,
}

/// A Kickstart image a slave has WHDLoad load: `Devs:Kickstarts/kick` + `name`, with its `.RTB`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct KickstartImage {
    /// "34005.A500": exec version and revision, and the model.
    pub name: String,
    /// The size of the image in bytes.
    pub size: u32,
    /// WHDLoad's CRC16 of the image (CRC-16/ARC), decoded if it is Amiga Forever's.
    pub crc16: u16,
}

impl KickstartImage {
    /// Exec version and revision from the name: (34, 5) for "34005.A500".
    pub fn revision(&self) -> Option<(u16, u16)> {
        let digits =
            (self.name.get(..5)).filter(|digits| digits.bytes().all(|b| b.is_ascii_digit()))?;
        Some((digits[..2].parse().ok()?, digits[2..].parse().ok()?))
    }
}

impl Slave {
    /// `WHDLF_Req68020`.
    pub const NEEDS_68020: u16 = 1 << 4;
    /// `WHDLF_ReqAGA`.
    pub const NEEDS_AGA: u16 = 1 << 5;

    /// Reads the header of a slave file, or of its first bytes (strings beyond them are left
    /// out). `None` if the first 256 bytes hold no `WHDLOADS` id, as Amiberry checks it.
    pub fn parse(file: &[u8]) -> Option<Slave> {
        // The structure starts 4 bytes before the id (with `moveq #-1,d0; rts`); its pointers
        // are offsets from its start. In a usual one-hunk slave it starts at file offset 0x20.
        let id = file[..file.len().min(256)]
            .windows(8)
            .position(|bytes| bytes == b"WHDLOADS")?;
        let slave = &file[id.checked_sub(4)?..];
        let word = |at: usize| {
            slave
                .get(at..at + 2)
                .map(|b| u16::from_be_bytes([b[0], b[1]]))
        };
        let version = word(12)?;
        let string = |field: usize| {
            let at = usize::from(word(field).filter(|&at| at != 0)?);
            let length = slave.get(at..)?.iter().position(|&b| b == 0)?;
            let bytes: Vec<u8> = slave[at..at + length]
                .iter()
                .map(|&b| if b == 0xFF { b'\n' } else { b })
                .collect();
            Some(Encoding::Latin1.decode(&bytes)).filter(|text| !text.trim().is_empty())
        };
        let long = |at: usize| {
            slave
                .get(at..at + 4)
                .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
        };
        let text = |at: usize| {
            let length = slave.get(at..)?.iter().position(|&b| b == 0)?;
            Some(Encoding::Latin1.decode(&slave[at..at + length]))
        };
        // With ws_kickcrc = $FFFF, ws_kickname points to pairs of a CRC16 and a pointer to a name,
        // ended by a CRC16 of 0.
        let kickstarts = match (version >= 16, word(42), long(44), word(48)) {
            (true, Some(at), Some(size), Some(0xFFFF)) if at != 0 => (usize::from(at)..)
                .step_by(4)
                .map_while(|entry| Some((word(entry).filter(|&crc| crc != 0)?, word(entry + 2)?)))
                .filter_map(|(crc16, name)| {
                    Some(KickstartImage {
                        name: text(usize::from(name))?,
                        size,
                        crc16,
                    })
                })
                .collect(),
            (true, Some(at), Some(size), Some(crc16)) if at != 0 => text(usize::from(at))
                .map(|name| KickstartImage { name, size, crc16 })
                .into_iter()
                .collect(),
            _ => Vec::new(),
        };
        let later = |field| if version >= 10 { string(field) } else { None };
        Some(Slave {
            version,
            flags: word(14)?,
            base_memory: long(16).unwrap_or(0),
            expansion_memory: long(32).filter(|_| version >= 8).unwrap_or(0) as i32,
            quit_key: slave.get(31).copied().filter(|_| version >= 4),
            current_dir: string(26),
            name: later(36),
            copy: later(38),
            info: later(40),
            kickstarts,
        })
    }

    /// The memory WHDLoad must find for the program: base and required expansion memory.
    pub fn memory(&self) -> u32 {
        self.base_memory
            .saturating_add(self.expansion_memory.max(0) as u32)
    }

    /// The name of the quit key as the Amiga's keyboard labels it: "F10", "Del", "Num *"; else
    /// its raw code, "$4B". None for a slave without one.
    pub fn quit_key_name(&self) -> Option<String> {
        let code = self.quit_key?;
        // Raw key codes of the Amiga keyboard (Amiga Hardware Reference Manual, keyboard).
        let name = match code {
            0x50..=0x59 => return Some(format!("F{}", code - 0x4F)),
            0x45 => "Esc",
            0x46 => "Del",
            0x5F => "Help",
            0x0F => "Num 0",
            0x1D..=0x1F => return Some(format!("Num {}", code - 0x1C)),
            0x2D..=0x2F => return Some(format!("Num {}", code - 0x29)),
            0x3D..=0x3F => return Some(format!("Num {}", code - 0x36)),
            0x3C => "Num .",
            0x43 => "Num Enter",
            0x4A => "Num -",
            0x5A => "Num (",
            0x5B => "Num )",
            0x5C => "Num /",
            0x5D => "Num *",
            0x5E => "Num +",
            code => return Some(format!("${code:02X}")),
        };
        Some(name.to_string())
    }

    pub fn needs_aga(&self) -> bool {
        self.flags & Slave::NEEDS_AGA != 0
    }

    pub fn needs_68020(&self) -> bool {
        self.flags & Slave::NEEDS_68020 != 0
    }

    /// The first year in `copy`: 1991 for "1991 Team, 1992 Label".
    pub fn year(&self) -> Option<Year> {
        let copy = self.copy.as_deref()?.as_bytes();
        copy.windows(4)
            .enumerate()
            .filter(|&(i, digits)| {
                digits.iter().all(u8::is_ascii_digit)
                    && (i == 0 || !copy[i - 1].is_ascii_digit())
                    && copy.get(i + 4).is_none_or(|b| !b.is_ascii_digit())
            })
            .filter_map(|(_, digits)| std::str::from_utf8(digits).ok()?.parse().ok())
            .find(|year| (1980..=2099).contains(year))
            .map(Year)
    }

    /// What a game variant keeps of the slave file `file` ("Turrican2.slave").
    pub fn to_info(&self, file: &str) -> SlaveInfo {
        SlaveInfo {
            name: file.to_string(),
            needs_aga: self.needs_aga(),
            needs_68020: self.needs_68020(),
            title: self.name.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use arl_testkit::SlaveBuilder;

    use super::*;

    #[test]
    fn flags_and_strings_of_a_current_slave() {
        let file = SlaveBuilder::new()
            .version(19)
            .needs_aga()
            .needs_68020()
            .name("Großer Test")
            .copy("1991 Team, 1992 Label")
            .info("installed by\nsomeone")
            .kickstart("40068.A1200", 524_288, 0x9FF5)
            .current_dir("data")
            .build();
        let slave = Slave::parse(&file).unwrap();
        assert_eq!(slave.version, 19);
        assert_eq!(slave.current_dir.as_deref(), Some("data"));
        assert!(slave.needs_aga() && slave.needs_68020());
        assert_eq!(slave.name.as_deref(), Some("Großer Test"));
        assert_eq!(slave.year(), Some(Year(1991)));
        assert_eq!(slave.info.as_deref(), Some("installed by\nsomeone"));
        assert_eq!(
            slave.kickstarts,
            [KickstartImage {
                name: "40068.A1200".to_string(),
                size: 524_288,
                crc16: 0x9FF5
            }]
        );
        let info = slave.to_info("Test.slave");
        assert_eq!(info.name, "Test.slave");
        assert!(info.needs_aga);
        assert_eq!(info.title.as_deref(), Some("Großer Test"));
    }

    #[test]
    fn old_slave_has_flags_but_no_strings() {
        let slave = Slave::parse(&SlaveBuilder::new().version(8).build()).unwrap();
        assert_eq!(slave.version, 8);
        assert!(!slave.needs_aga());
        assert_eq!(slave.name, None);
        assert!(slave.kickstarts.is_empty());
        assert_eq!(slave.year(), None);
    }

    #[test]
    fn info_line_breaks_and_kickstart_table() {
        let file = SlaveBuilder::new()
            .version(17)
            .info("one\u{FF}two")
            .kickstarts(524_288, &[("40068.A1200", 0x9FF5), ("40068.A4000", 0x75D3)])
            .build();
        let slave = Slave::parse(&file).unwrap();
        assert_eq!(slave.info.as_deref(), Some("one\ntwo"));
        let names: Vec<(&str, u32, u16)> = (slave.kickstarts.iter())
            .map(|kick| (kick.name.as_str(), kick.size, kick.crc16))
            .collect();
        assert_eq!(
            names,
            [
                ("40068.A1200", 524_288, 0x9FF5),
                ("40068.A4000", 524_288, 0x75D3)
            ]
        );
        assert_eq!(slave.kickstarts[0].revision(), Some((40, 68)));
        let odd = KickstartImage {
            name: "kick.A500".to_string(),
            ..slave.kickstarts[0].clone()
        };
        assert_eq!(odd.revision(), None);
    }

    #[test]
    fn quit_key_and_memory() {
        let file = SlaveBuilder::new()
            .quit_key(0x5D)
            .memory(0x8_0000, 0x10_0000)
            .build();
        let slave = Slave::parse(&file).unwrap();
        assert_eq!(slave.quit_key, Some(0x5D));
        assert_eq!(slave.quit_key_name().as_deref(), Some("Num *"));
        assert_eq!(slave.memory(), 0x18_0000);
        // Optional expansion memory is not needed; F10 is the usual key.
        let optional = SlaveBuilder::new().memory(0x8_0000, -0x8_0000).build();
        let slave = Slave::parse(&optional).unwrap();
        assert_eq!(
            (slave.memory(), slave.expansion_memory),
            (0x8_0000, -0x8_0000)
        );
        assert_eq!(slave.quit_key_name().as_deref(), Some("F10"));
        let names: Vec<String> = [0x46, 0x50, 0x1D, 0x2F, 0x3F, 0x4B]
            .map(|code| {
                Slave {
                    quit_key: Some(code),
                    ..slave.clone()
                }
                .quit_key_name()
                .unwrap()
            })
            .into();
        assert_eq!(names, ["Del", "F1", "Num 1", "Num 6", "Num 9", "$4B"]);
        // Before version 4 there is no key; before version 8 no expansion memory.
        let old = Slave::parse(&SlaveBuilder::new().version(3).build()).unwrap();
        assert_eq!((old.quit_key, old.expansion_memory), (None, 0));
    }

    #[test]
    fn head_alone_gives_flags() {
        let file = SlaveBuilder::new().needs_aga().name("Long Name").build();
        let slave = Slave::parse(&file[..0x20 + 16]).unwrap();
        assert!(slave.needs_aga());
        assert_eq!(slave.name, None);
    }

    #[test]
    fn other_programs_are_no_slaves() {
        let mut program = SlaveBuilder::new().build();
        program[0x24..0x2C].copy_from_slice(b"NOTASLAV");
        assert_eq!(Slave::parse(&program), None);
        assert_eq!(Slave::parse(b"WHDLOADS"), None);
        // The id after the first 256 bytes does not count.
        let mut late = vec![0u8; 300];
        late[260..268].copy_from_slice(b"WHDLOADS");
        assert_eq!(Slave::parse(&late), None);
    }

    #[test]
    fn year_is_a_whole_number() {
        let slave = |copy: &str| Slave {
            version: 10,
            flags: 0,
            base_memory: 0,
            expansion_memory: 0,
            quit_key: None,
            current_dir: None,
            name: None,
            copy: Some(copy.to_string()),
            info: None,
            kickstarts: Vec::new(),
        };
        assert_eq!(slave("(c) 12345 1989 Psygnosis").year(), Some(Year(1989)));
        assert_eq!(slave("Team 17").year(), None);
    }
}
