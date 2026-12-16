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
    /// `ws_name`, the program's name (from version 10).
    pub name: Option<String>,
    /// `ws_copy`: years and copyright holders, "1991 Team, 1992 Label" (from version 10).
    pub copy: Option<String>,
    /// `ws_info`, lines separated by `\n` (from version 10).
    pub info: Option<String>,
    /// `ws_kickname` and `ws_kicksize`: the Kickstart image WHDLoad loads, e.g. "34005.A500" of 262,144
    /// bytes, as `Devs:Kickstarts/kick34005.A500` (from version 16).
    pub kickstart: Option<(String, u32)>,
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
        // With ws_kickcrc = 0xFFFF, ws_kickname points to a table of Kickstarts, not to a name.
        let kick_crc = word(48);
        let kick_size = slave
            .get(44..48)
            .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
        let kickstart = (version >= 16 && kick_crc != Some(0xFFFF))
            .then(|| string(42).zip(kick_size))
            .flatten();
        let later = |field| if version >= 10 { string(field) } else { None };
        Some(Slave {
            version,
            flags: word(14)?,
            name: later(36),
            copy: later(38),
            info: later(40),
            kickstart,
        })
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
            .build();
        let slave = Slave::parse(&file).unwrap();
        assert_eq!(slave.version, 19);
        assert!(slave.needs_aga() && slave.needs_68020());
        assert_eq!(slave.name.as_deref(), Some("Großer Test"));
        assert_eq!(slave.year(), Some(Year(1991)));
        assert_eq!(slave.info.as_deref(), Some("installed by\nsomeone"));
        assert_eq!(
            slave.kickstart,
            Some(("40068.A1200".to_string(), 524_288))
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
        assert_eq!(slave.kickstart, None);
        assert_eq!(slave.year(), None);
    }

    #[test]
    fn info_line_breaks_and_kickstart_table() {
        let file = SlaveBuilder::new()
            .info("one\u{FF}two")
            .kickstart("table", 0, 0xFFFF)
            .build();
        let slave = Slave::parse(&file).unwrap();
        assert_eq!(slave.info.as_deref(), Some("one\ntwo"));
        assert_eq!(slave.kickstart, None);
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
            name: None,
            copy: Some(copy.to_string()),
            info: None,
            kickstart: None,
        };
        assert_eq!(slave("(c) 12345 1989 Psygnosis").year(), Some(Year(1989)));
        assert_eq!(slave("Team 17").year(), None);
    }
}
