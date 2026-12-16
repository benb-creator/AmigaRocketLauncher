//! `LhaBuilder`: LHA archives of stored files (`-lh0-`) with header level 0, 1 or 2;
//! `Lh5Sample`: three checked-in `-lh5-` archives of generated content.
//!
//! Header layouts: the comments in libarchive's `archive_read_support_format_lha.c`.

use crate::adf::AdfBuilder;
use crate::slave::SlaveBuilder;
use crate::util::{crc16, icon, latin1};

/// Builds an LHA archive as Amiga tools write it: names in ISO-8859-1, OS id `A`, files stored
/// (`-lh0-`), folders as `-lhd-` entries. Entries keep the order they were added in.
#[derive(Clone, Debug)]
pub struct LhaBuilder {
    level: u8,
    entries: Vec<(String, Option<Vec<u8>>)>,
}

impl LhaBuilder {
    /// Header level 1.
    pub fn new() -> LhaBuilder {
        LhaBuilder {
            level: 1,
            entries: Vec::new(),
        }
    }

    /// Header level 0 (path in the name field, `/` between folders), 1 or 2 (folders in an
    /// extended header).
    pub fn level(mut self, level: u8) -> LhaBuilder {
        assert!(level <= 2, "header levels 0, 1 and 2 are supported");
        self.level = level;
        self
    }

    /// A file at `path` (with `/`).
    pub fn add_file(mut self, path: &str, data: &[u8]) -> LhaBuilder {
        self.entries.push((path.to_string(), Some(data.to_vec())));
        self
    }

    pub fn add_folder(mut self, path: &str) -> LhaBuilder {
        self.entries.push((path.to_string(), None));
        self
    }

    pub fn build(&self) -> Vec<u8> {
        // 1 May 1994, 12:00: MS-DOS date and time for levels 0 and 1, Unix time for level 2.
        const DOS_TIME: u32 = 0x1CA1_6000;
        const UNIX_TIME: u32 = 767_793_600;
        let level = self.level;
        let mut archive = Vec::new();
        for (path, data) in &self.entries {
            let folder = data.is_none();
            let data = data.as_deref().unwrap_or_default();
            let method: &[u8] = if folder { b"-lhd-" } else { b"-lh0-" };
            let (folders, name) = match (folder, path.rsplit_once('/')) {
                (true, _) => (path.as_str(), ""),
                (false, Some((folders, name))) => (folders, name),
                (false, None) => ("", path.as_str()),
            };
            // Extended headers of levels 1 and 2: type, data; the size field is added below.
            let mut extended: Vec<(u8, Vec<u8>)> = Vec::new();
            if level == 2 {
                extended.push((0x00, vec![0, 0])); // header CRC, filled in at the end
                if !name.is_empty() {
                    extended.push((0x01, latin1(name)));
                }
            }
            if level > 0 && !folders.is_empty() {
                let mut field = latin1(folders);
                field
                    .iter_mut()
                    .filter(|b| **b == b'/')
                    .for_each(|b| *b = 0xFF);
                field.push(0xFF);
                extended.push((0x02, field));
            }
            // Each extended header is type, data and the size of the next one (0 ends the list).
            let extended_len: usize = extended.iter().map(|(_, d)| d.len() + 3).sum();
            let first_size = extended.first().map_or(0, |(_, d)| d.len() + 3) as u16;

            // Header size (and for levels 0 and 1 the checksum), filled in at the end.
            let mut header = vec![0, 0];
            header.extend_from_slice(method);
            let packed = if level == 1 {
                extended_len + data.len()
            } else {
                data.len()
            };
            header.extend_from_slice(&(packed as u32).to_le_bytes());
            header.extend_from_slice(&(data.len() as u32).to_le_bytes());
            header.extend_from_slice(&if level == 2 { UNIX_TIME } else { DOS_TIME }.to_le_bytes());
            header.push(if folder && level == 0 { 0x10 } else { 0x20 });
            header.push(level);
            if level < 2 {
                let field = match level {
                    0 if folder => latin1(&format!("{path}/")),
                    0 => latin1(path),
                    _ => latin1(name),
                };
                header.push(field.len() as u8);
                header.extend_from_slice(&field);
            }
            header.extend_from_slice(&crc16(data).to_le_bytes());
            if level > 0 {
                header.push(b'A');
                header.extend_from_slice(&first_size.to_le_bytes());
            }
            for (i, (kind, data)) in extended.iter().enumerate() {
                header.push(*kind);
                header.extend_from_slice(data);
                let next = extended.get(i + 1).map_or(0, |(_, d)| d.len() + 3) as u16;
                header.extend_from_slice(&next.to_le_bytes());
            }
            if level == 2 {
                // A level 2 header whose size has a low byte of 0 would read as the end mark.
                if header.len() & 0xFF == 0 {
                    header.push(0);
                }
                let size = header.len() as u16;
                header[..2].copy_from_slice(&size.to_le_bytes());
                // The CRC extended header comes first, its data at offset 27.
                let crc = crc16(&header);
                header[27..29].copy_from_slice(&crc.to_le_bytes());
            } else {
                // Size and checksum of a level 0 or 1 header cover the bytes from offset 2 up to
                // the extended headers.
                let base = if level == 0 {
                    header.len()
                } else {
                    header.len() - extended_len
                };
                header[0] = (base - 2) as u8;
                header[1] = header[2..base]
                    .iter()
                    .fold(0u8, |sum, b| sum.wrapping_add(*b));
            }
            archive.extend_from_slice(&header);
            archive.extend_from_slice(data);
        }
        archive.push(0);
        archive
    }
}

impl Default for LhaBuilder {
    fn default() -> LhaBuilder {
        LhaBuilder::new()
    }
}

/// Three tiny `-lh5-` archives, one per header level, made by LHa for UNIX 1.14i
/// (github.com/jca02266/lha, tag release-20211125) from the files `files()` lists. To make them
/// again: `cargo run -p arl-testkit --example lh5_sources -- <folder>`, then in each
/// `<folder>/level<n>` run `lha a -o5 -<n> level<n>.lha <its top-level entries>` and copy the
/// result to `crates/arl-testkit/fixtures/lh5/`. Files that do not get smaller are stored
/// (`-lh0-`). LHa for UNIX writes OS id `U` and Unix extended headers; the level 0 sample has no
/// folders, since that tool separates them with 0xFF there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lh5Sample {
    /// A single-game archive: a disk image and a text.
    Level0,
    /// A WHDLoad package "Lambda" with a data folder.
    Level1,
    /// A WHDLoad package "Mu" for AGA machines with a disk image.
    Level2,
}

impl Lh5Sample {
    pub const ALL: [Lh5Sample; 3] = [Lh5Sample::Level0, Lh5Sample::Level1, Lh5Sample::Level2];

    pub fn level(self) -> u8 {
        self as u8
    }

    /// The archive file.
    pub fn bytes(self) -> &'static [u8] {
        match self {
            Lh5Sample::Level0 => include_bytes!("../fixtures/lh5/level0.lha"),
            Lh5Sample::Level1 => include_bytes!("../fixtures/lh5/level1.lha"),
            Lh5Sample::Level2 => include_bytes!("../fixtures/lh5/level2.lha"),
        }
    }

    /// The files inside the archive, path (with `/`) and content; folders are not listed.
    pub fn files(self) -> Vec<(&'static str, Vec<u8>)> {
        let text = |title: &str| format!("{title}\n\nA synthetic game for tests.\n").into_bytes();
        match self {
            Lh5Sample::Level0 => vec![
                (
                    "Kappa (1990)(Synthetic).adf",
                    AdfBuilder::new().bootable().volume("Kappa").build(),
                ),
                ("Kappa (1990)(Synthetic).txt", text("Kappa")),
            ],
            Lh5Sample::Level1 => vec![
                ("Lambda.info", icon()),
                (
                    "Lambda/Lambda.slave",
                    SlaveBuilder::new()
                        .name("Lambda")
                        .copy("1991 Synthetic")
                        .current_dir("data")
                        .build(),
                ),
                ("Lambda/Lambda.info", icon()),
                ("Lambda/ReadMe", text("Lambda")),
                (
                    "Lambda/data/level.dat",
                    (0..8192u32).flat_map(|i| (i / 64).to_be_bytes()).collect(),
                ),
            ],
            Lh5Sample::Level2 => vec![
                ("Mu.info", icon()),
                (
                    "Mu/Mu.slave",
                    SlaveBuilder::new()
                        .name("Mu")
                        .copy("1994 Synthetic")
                        .needs_aga()
                        .needs_68020()
                        .kickstart("kick40068.A1200", 524_288, 0x1234)
                        .build(),
                ),
                ("Mu/Mu.info", icon()),
                ("Mu/ReadMe", text("Mu")),
                ("Mu/disk.1", AdfBuilder::new().volume("Mu").build()),
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check;

    /// One member as an independent reader sees it.
    #[derive(Debug)]
    struct Member {
        level: u8,
        method: String,
        path: String,
        size: usize,
        crc: u16,
        data: Vec<u8>,
    }

    fn le16(b: &[u8], at: usize) -> usize {
        u16::from_le_bytes([b[at], b[at + 1]]) as usize
    }

    fn le32(b: &[u8], at: usize) -> usize {
        u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) as usize
    }

    /// Reads the headers of levels 0 to 2, checks their checksum or CRC, and takes the data.
    fn members(archive: &[u8]) -> Vec<Member> {
        let mut members = Vec::new();
        let mut at = 0;
        while archive[at] != 0 {
            let h = &archive[at..];
            let level = h[20];
            let method = String::from_utf8(h[2..7].to_vec()).unwrap();
            let mut packed = le32(h, 7);
            let size = le32(h, 11);
            let mut name = Vec::new();
            let mut folders = Vec::new();
            let crc;
            let mut next;
            let mut pos;
            if level < 2 {
                let base = h[0] as usize + 2;
                let sum = h[2..base].iter().fold(0u8, |s, b| s.wrapping_add(*b));
                assert_eq!(sum, h[1], "header checksum");
                let len = h[21] as usize;
                name = h[22..22 + len].to_vec();
                crc = le16(h, 22 + len) as u16;
                next = if level == 1 { le16(h, base - 2) } else { 0 };
                pos = base;
            } else {
                crc = le16(h, 21) as u16;
                next = le16(h, 24);
                pos = 26;
            }
            let mut crc_at = None;
            while next != 0 {
                let ext = &h[pos..pos + next];
                match ext[0] {
                    0x00 => crc_at = Some(pos + 1),
                    0x01 => name = ext[1..next - 2].to_vec(),
                    0x02 => folders = ext[1..next - 2].to_vec(),
                    _ => {}
                }
                pos += next;
                next = le16(h, pos - 2);
            }
            if level == 1 {
                packed -= pos - (h[0] as usize + 2);
            }
            if level == 2 {
                let header_len = le16(h, 0);
                let crc_at = crc_at.expect("level 2 headers have a CRC");
                let mut header = h[..header_len].to_vec();
                header[crc_at..crc_at + 2].fill(0);
                assert_eq!(check::crc16(&header), le16(h, crc_at) as u16, "header CRC");
                pos = header_len;
            }
            let path = [folders, name]
                .concat()
                .iter()
                .map(|&b| {
                    if b == 0xFF || b == b'\\' {
                        '/'
                    } else {
                        char::from(b)
                    }
                })
                .collect::<String>();
            members.push(Member {
                level,
                method,
                path,
                size,
                crc,
                data: h[pos..pos + packed].to_vec(),
            });
            at += pos + packed;
        }
        assert_eq!(at, archive.len() - 1, "end mark is the last byte");
        members
    }

    #[test]
    fn stored_members_read_back_at_each_level() {
        for level in 0..=2 {
            let archive = LhaBuilder::new()
                .level(level)
                .add_folder("Spiel")
                .add_file("Spiel/Spiel.slave", b"slave bytes")
                .add_file("Spiel/data/Über", &[0x90; 3000])
                .add_file("Spiel.info", b"\xE3\x10\x00\x01")
                .build();
            assert_eq!(&archive[2..7], b"-lhd-");
            let members = members(&archive);
            let paths: Vec<&str> = members.iter().map(|m| m.path.as_str()).collect();
            assert_eq!(
                paths,
                [
                    "Spiel/",
                    "Spiel/Spiel.slave",
                    "Spiel/data/\u{DC}ber",
                    "Spiel.info"
                ],
                "level {level}"
            );
            assert_eq!(members[0].method, "-lhd-");
            for member in &members[1..] {
                assert_eq!(member.level, level);
                assert_eq!(member.method, "-lh0-");
                assert_eq!(member.data.len(), member.size);
                assert_eq!(check::crc16(&member.data), member.crc);
            }
            assert_eq!(members[2].data, [0x90; 3000]);
        }
    }

    #[test]
    fn level_2_header_never_starts_with_a_zero_byte() {
        // Name lengths around 256 bytes of header hit the padding rule.
        for len in 200..260 {
            let name = "n".repeat(len);
            let archive = LhaBuilder::new().level(2).add_file(&name, b"x").build();
            assert_ne!(archive[0], 0);
            assert_eq!(members(&archive)[0].path, name);
        }
    }

    #[test]
    fn lh5_samples_match_their_files() {
        for sample in Lh5Sample::ALL {
            let members = members(sample.bytes());
            let files = sample.files();
            for (path, content) in &files {
                let member = members.iter().find(|m| m.path == *path).unwrap();
                assert_eq!(member.level, sample.level());
                assert_eq!(member.size, content.len(), "{path}");
                assert_eq!(member.crc, check::crc16(content), "{path}");
            }
            let files_in_archive = members.iter().filter(|m| m.method != "-lhd-").count();
            assert_eq!(files_in_archive, files.len());
            assert!(members.iter().any(|m| m.method == "-lh5-"));
            let methods = ["-lh5-", "-lh0-", "-lhd-"];
            assert!(members.iter().all(|m| methods.contains(&m.method.as_str())));
        }
    }
}
