//! `SlaveBuilder`: WHDLoad slaves with header flags, names and Kickstart fields.
//!
//! Layout of the `WHDLoadSlave` structure: http://whdload.de/docs/autodoc.html (section "Slave").

use crate::util::{latin1, set_u16, set_u32};

/// Builds a WHDLoad slave: an AmigaDOS executable with one code hunk that starts with the
/// `WHDLoadSlave` structure. The structure has the size its `ws_Version` asks for; fields of later
/// versions are left out. The slave's code only returns.
#[derive(Clone, Debug)]
pub struct SlaveBuilder {
    version: u16,
    flags: u16,
    name: String,
    copy: String,
    info: String,
    current_dir: String,
    base_memory: u32,
    expansion_memory: i32,
    quit_key: u8,
    /// The size and the names with their CRC16; a table when `table`.
    kickstart: Option<(u32, Vec<(String, u16)>)>,
    table: bool,
}

impl SlaveBuilder {
    /// Flag `WHDLF_Req68020`.
    pub const NEEDS_68020: u16 = 1 << 4;
    /// Flag `WHDLF_ReqAGA`.
    pub const NEEDS_AGA: u16 = 1 << 5;

    /// A version 17 slave named "Synthetic Game".
    pub fn new() -> SlaveBuilder {
        SlaveBuilder {
            version: 17,
            flags: 0,
            name: "Synthetic Game".to_string(),
            copy: "1990 Testkit".to_string(),
            info: "generated for tests".to_string(),
            current_dir: String::new(),
            base_memory: 0x8_0000,
            expansion_memory: 0,
            quit_key: 0x59,
            kickstart: None,
            table: false,
        }
    }

    /// `ws_Version`: below 10 the slave has no name, copyright and info; below 16 no Kickstart.
    pub fn version(mut self, version: u16) -> SlaveBuilder {
        self.version = version;
        self
    }

    /// Adds flag bits to `ws_Flags`.
    pub fn flags(mut self, flags: u16) -> SlaveBuilder {
        self.flags |= flags;
        self
    }

    pub fn needs_68020(self) -> SlaveBuilder {
        self.flags(SlaveBuilder::NEEDS_68020)
    }

    pub fn needs_aga(self) -> SlaveBuilder {
        self.flags(SlaveBuilder::NEEDS_AGA)
    }

    /// `ws_name`, the program's name.
    pub fn name(mut self, name: &str) -> SlaveBuilder {
        self.name = name.to_string();
        self
    }

    /// `ws_copy`: year and copyright holders, e.g. "1991 Team, 1992 Label".
    pub fn copy(mut self, copy: &str) -> SlaveBuilder {
        self.copy = copy.to_string();
        self
    }

    /// `ws_info`: free text; `\n` and `ÿ` (byte 0xFF) break lines.
    pub fn info(mut self, info: &str) -> SlaveBuilder {
        self.info = info.to_string();
        self
    }

    /// `ws_CurrentDir`, the data folder, e.g. "data".
    pub fn current_dir(mut self, folder: &str) -> SlaveBuilder {
        self.current_dir = folder.to_string();
        self
    }

    /// `ws_kickname`, `ws_kicksize`, `ws_kickcrc`, e.g. "34005.A500", 262144, 0xF6A3 (WHDLoad loads
    /// `Devs:Kickstarts/kick` + the name).
    pub fn kickstart(mut self, name: &str, size: u32, crc: u16) -> SlaveBuilder {
        self.kickstart = Some((size, vec![(name.to_string(), crc)]));
        self.table = false;
        self
    }

    /// Several Kickstarts of one size, any of which WHDLoad loads: `ws_kickcrc` is `$FFFF` and
    /// `ws_kickname` points to a table of CRC16 and name pointers, ended by a CRC16 of 0.
    pub fn kickstarts(mut self, size: u32, kickstarts: &[(&str, u16)]) -> SlaveBuilder {
        let names = (kickstarts.iter())
            .map(|(name, crc)| (name.to_string(), *crc))
            .collect();
        self.kickstart = Some((size, names));
        self.table = true;
        self
    }

    /// `ws_keyexit`, a raw key code; F10 (`$59`) by default.
    pub fn quit_key(mut self, code: u8) -> SlaveBuilder {
        self.quit_key = code;
        self
    }

    /// `ws_BaseMemSize` and `ws_ExpMem` (negative: optional); 512 KiB and none by default.
    pub fn memory(mut self, base: u32, expansion: i32) -> SlaveBuilder {
        self.base_memory = base;
        self.expansion_memory = expansion;
        self
    }

    pub fn build(&self) -> Vec<u8> {
        let version = self.version;
        let header = match version {
            0..=3 => 30,
            4..=7 => 32,
            8..=9 => 36,
            10..=15 => 42,
            16 => 50,
            17..=19 => 52,
            _ => 54,
        };
        let mut code = vec![0u8; header];
        code[..12].copy_from_slice(b"\x70\xFF\x4E\x75WHDLOADS"); // moveq #-1,d0 / rts / id
        set_u16(&mut code, 12, version);
        set_u16(&mut code, 14, self.flags);
        set_u32(&mut code, 16, self.base_memory);
        // ws_GameLoader: an rts right after the structure.
        set_u16(&mut code, 24, header as u16);
        code.extend_from_slice(&[0x4E, 0x75]);
        if version >= 4 {
            code[31] = self.quit_key;
        }
        if version >= 8 {
            set_u32(&mut code, 32, self.expansion_memory as u32);
        }

        // Relative pointers (offsets from the structure's start) to 0-terminated strings.
        let mut strings = vec![(26, self.current_dir.as_str())];
        if version >= 10 {
            strings.extend([
                (36, self.name.as_str()),
                (38, self.copy.as_str()),
                (40, self.info.as_str()),
            ]);
        }
        let kickstart = self.kickstart.as_ref().filter(|_| version >= 16);
        if let Some((size, names)) = kickstart {
            set_u32(&mut code, 44, *size);
            if !self.table {
                strings.push((42, names[0].0.as_str()));
                set_u16(&mut code, 48, names[0].1);
            }
        }
        for (field, text) in strings.into_iter().filter(|(_, text)| !text.is_empty()) {
            let at = code.len() as u16;
            set_u16(&mut code, field, at);
            code.extend_from_slice(&latin1(text));
            code.push(0);
        }
        if let Some((_, names)) = kickstart.filter(|_| self.table) {
            let mut entries = Vec::new();
            for (name, crc) in names {
                entries.push((*crc, code.len() as u16));
                code.extend_from_slice(&latin1(name));
                code.push(0);
            }
            // Words are read at even addresses.
            code.resize(code.len().next_multiple_of(2), 0);
            let table = code.len() as u16;
            set_u16(&mut code, 42, table);
            set_u16(&mut code, 48, 0xFFFF);
            for (crc, name) in entries {
                code.extend_from_slice(&crc.to_be_bytes());
                code.extend_from_slice(&name.to_be_bytes());
            }
            code.extend_from_slice(&[0, 0]);
        }
        code.resize(code.len().next_multiple_of(4), 0);

        // HUNK_HEADER (no names, one hunk), HUNK_CODE, HUNK_END; the code starts at offset 0x20.
        let longs = (code.len() / 4) as u32;
        let mut file = Vec::with_capacity(code.len() + 36);
        for long in [0x3F3, 0, 1, 0, 0, longs, 0x3E9, longs] {
            file.extend_from_slice(&u32::to_be_bytes(long));
        }
        file.extend_from_slice(&code);
        file.extend_from_slice(&u32::to_be_bytes(0x3F2));
        file
    }
}

impl Default for SlaveBuilder {
    fn default() -> SlaveBuilder {
        SlaveBuilder::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::be32 as long;

    fn word(data: &[u8], at: usize) -> u16 {
        u16::from_be_bytes([data[at], data[at + 1]])
    }

    /// The structure as Amiberry finds it: `WHDLOADS` within the first 256 bytes.
    fn structure(file: &[u8]) -> &[u8] {
        let id = file[..256.min(file.len())]
            .windows(8)
            .position(|w| w == b"WHDLOADS")
            .unwrap();
        &file[id - 4..]
    }

    fn string(slave: &[u8], field: usize) -> &[u8] {
        let at = word(slave, field) as usize;
        let len = slave[at..].iter().position(|&b| b == 0).unwrap();
        &slave[at..at + len]
    }

    #[test]
    fn is_a_one_hunk_executable_with_the_structure_at_0x20() {
        let file = SlaveBuilder::new().build();
        assert_eq!(long(&file, 0), 0x3F3);
        assert_eq!(long(&file, 8), 1);
        assert_eq!(long(&file, 24), 0x3E9);
        let longs = long(&file, 28) as usize;
        assert_eq!(long(&file, 20), longs as u32);
        assert_eq!(file.len(), 32 + longs * 4 + 4);
        assert_eq!(long(&file, file.len() - 4), 0x3F2);
        assert_eq!(&file[0x20..0x24], &[0x70, 0xFF, 0x4E, 0x75]);
        assert_eq!(&file[0x24..0x2C], b"WHDLOADS");
    }

    #[test]
    fn flags_and_version_follow_the_id() {
        let file = SlaveBuilder::new()
            .version(19)
            .needs_aga()
            .needs_68020()
            .build();
        let slave = structure(&file);
        assert_eq!(word(slave, 12), 19);
        assert_eq!(word(slave, 14), 0x30);
        let loader = word(slave, 24) as usize;
        assert_eq!(&slave[loader..loader + 2], &[0x4E, 0x75]);
    }

    #[test]
    fn strings_are_reached_by_relative_pointers() {
        let file = SlaveBuilder::new()
            .name("Großer Test")
            .copy("1991 Someone")
            .info("line 1\nline 2")
            .current_dir("data")
            .kickstart("34005.A500", 262_144, 0xF6A3)
            .build();
        let slave = structure(&file);
        assert_eq!(string(slave, 36), b"Gro\xDFer Test");
        assert_eq!(string(slave, 38), b"1991 Someone");
        assert_eq!(string(slave, 40), b"line 1\nline 2");
        assert_eq!(string(slave, 26), b"data");
        assert_eq!(string(slave, 42), b"34005.A500");
        assert_eq!(long(slave, 44), 262_144);
        assert_eq!(word(slave, 48), 0xF6A3);
    }

    #[test]
    fn old_versions_have_a_short_structure_without_names() {
        let file = SlaveBuilder::new()
            .version(8)
            .kickstart("kick", 1, 2)
            .build();
        let slave = structure(&file);
        // Structure of 36 bytes, then the rts at the game loader pointer.
        assert_eq!(word(slave, 24), 36);
        let text = String::from_utf8_lossy(slave);
        assert!(!text.contains("Synthetic"));
        assert!(!text.contains("kick"));
    }
}
