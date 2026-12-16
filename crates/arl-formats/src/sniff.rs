//! File type detection by magic bytes (`formats-and-storage.md` 1.1, order of 7.2).

use std::io::Read;

use crate::adf::Adf;
use crate::cue::CueSheet;
use crate::rom::RomImage;

/// The type of a file, by its magic bytes; the extension only breaks ties.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FileType {
    Adf,
    ExtendedAdf,
    Adz,
    Dms,
    Ipf,
    OtherFloppy,
    HardFile,
    Lha,
    Lzx,
    Zip,
    Rp9,
    SevenZip,
    Rar,
    Gzip,
    Xz,
    Tar,
    /// An ISO 9660 image, also as raw 2352-byte sectors (the BIN of a cue sheet).
    Iso,
    Cue,
    Chd,
    AmigaProgram,
    Icon,
    Picture,
    Text,
    Playlist,
    Rom,
    Unknown,
}

impl FileType {
    /// Bytes from the start of a file that `detect` looks at for every type but CD images.
    pub const HEAD: usize = 8192;
    /// Bytes that also reach the ISO 9660 descriptor (0x8001) and that of raw CD sectors
    /// (0x9319). A file that is `Unknown` with a shorter head and at least this long may be a CD
    /// image: detect it again with this many bytes.
    pub const CD_HEAD: usize = 0x9320;

    /// The type of a file of `size` bytes that starts with `head` (see `HEAD` and `CD_HEAD`).
    pub fn detect(head: &[u8], name: &str, size: u64) -> FileType {
        let at =
            |offset: usize, magic: &[u8]| head.get(offset..offset + magic.len()) == Some(magic);
        let extension = match name.rsplit_once('.') {
            Some((_, extension)) => extension.to_ascii_lowercase(),
            None => String::new(),
        };
        // Hard disk file systems at the start of a partition image.
        let partition =
            matches!(head, [b'D', b'O', b'S', 0..=7, ..]) || at(0, b"PFS\x01") || at(0, b"SFS\x00");

        if at(0, b"PK\x03\x04") || at(0, b"PK\x05\x06") {
            // An RP9 package is a ZIP with `rp9-manifest.xml`, mostly its first member.
            let manifest = head.windows(16).any(|w| w == b"rp9-manifest.xml");
            return if manifest || extension == "rp9" {
                FileType::Rp9
            } else {
                FileType::Zip
            };
        }
        if at(0, &[0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C]) {
            return FileType::SevenZip;
        }
        if at(0, b"Rar!\x1A\x07\x00") || at(0, b"Rar!\x1A\x07\x01\x00") {
            return FileType::Rar;
        }
        if matches!(head, [_, _, b'-', b'l', b'h' | b'z', _, b'-', ..]) {
            return FileType::Lha;
        }
        if at(0, b"LZX") {
            return FileType::Lzx;
        }
        if at(0, &[0x1F, 0x8B]) {
            return FileType::of_gzip(head, name, &extension);
        }
        if at(0, &[0xFD, b'7', b'z', b'X', b'Z', 0x00]) {
            return FileType::Xz;
        }
        if at(257, b"ustar") {
            return FileType::Tar;
        }
        if at(0, b"DMS!") {
            return FileType::Dms;
        }
        if at(0, b"CAPS") {
            return FileType::Ipf;
        }
        if at(0, b"UAE-1ADF") || at(0, b"UAE--ADF") {
            return FileType::ExtendedAdf;
        }
        if at(0, b"SCP") || at(0, b"Formatted Disk Image file") || at(0, b"PKD") {
            return FileType::OtherFloppy;
        }
        if at(0, b"MComprHD") {
            return FileType::Chd;
        }
        if at(0, RomImage::ENCODED) && RomImage::fits(head, size) {
            return FileType::Rom;
        }
        if at(0x8001, b"CD001") || at(0x9311, b"CD001") || at(0x9319, b"CD001") {
            return FileType::Iso;
        }
        let text = FileType::is_text(head);
        if text && (extension == "cue" || CueSheet::parse(head).is_valid()) {
            return FileType::Cue;
        }
        // A disk with a Rigid Disk Block in one of its first 16 blocks, or a partition larger
        // than any floppy.
        let rdb = (0..16).any(|block| at(block * 512, b"RDSK"));
        if rdb || partition && size > Adf::MAX_SIZE && size.is_multiple_of(512) {
            return FileType::HardFile;
        }
        if Adf::fits(size) {
            return FileType::Adf;
        }
        if RomImage::fits(head, size) {
            return FileType::Rom;
        }
        if at(0, &[0x00, 0x00, 0x03, 0xF3]) {
            return FileType::AmigaProgram;
        }
        if at(0, &[0xE3, 0x10, 0x00, 0x01]) {
            return FileType::Icon;
        }
        let iff_picture = at(0, b"FORM") && (at(8, b"ILBM") || at(8, b"PBM "));
        if at(0, b"\x89PNG\r\n\x1A\n")
            || at(0, &[0xFF, 0xD8, 0xFF])
            || at(0, b"GIF87a")
            || at(0, b"GIF89a")
            || iff_picture
            || at(0, b"RIFF") && at(8, b"WEBP")
        {
            return FileType::Picture;
        }
        if text && (at(0, b"#EXTM3U") || matches!(extension.as_str(), "m3u" | "m3u8")) {
            return FileType::Playlist;
        }
        // Amiga texts often have no extension ("ReadMe"); AmigaGuide files start with "@database".
        const TEXTS: [&str; 11] = [
            "txt", "nfo", "diz", "doc", "guide", "readme", "me", "1st", "asc", "md", "ans",
        ];
        if text
            && (TEXTS.contains(&extension.as_str()) || !name.contains('.') || at(0, b"@database"))
        {
            return FileType::Text;
        }

        // No magic: the extension decides for images without one (unformatted or odd sizes).
        match extension.as_str() {
            "adf" if size > 0 && size.is_multiple_of(512) && size <= Adf::MAX_SIZE => FileType::Adf,
            "hdf" | "hda" if size > 0 && size.is_multiple_of(512) => FileType::HardFile,
            "rom" if RomImage::SIZES.contains(&size) => FileType::Rom,
            _ => FileType::Unknown,
        }
    }

    /// True for the types `Containers::open` can open.
    pub fn is_container(self) -> bool {
        matches!(
            self,
            FileType::Zip | FileType::Rp9 | FileType::SevenZip | FileType::Lha | FileType::Iso
        )
    }

    /// A gzip file: an ADZ if the name in its header or its own name says ADF, or if the data
    /// it starts with is an ADF's; a gzipped hard file by its name.
    fn of_gzip(head: &[u8], name: &str, extension: &str) -> FileType {
        // Header: flags at 3; FEXTRA (4) adds a field with its length at 10; FNAME (8) a name.
        let flags = head.get(3).copied().unwrap_or(0);
        let mut at = 10;
        if flags & 4 != 0 {
            at += 2 + head
                .get(10..12)
                .map_or(0, |n| usize::from(u16::from_le_bytes([n[0], n[1]])));
        }
        let inner_name = match head.get(at..) {
            Some(rest) if flags & 8 != 0 => {
                let end = rest.iter().position(|&b| b == 0).unwrap_or(rest.len());
                rest[..end].to_ascii_lowercase()
            }
            _ => Vec::new(),
        };
        let mut start = [0u8; 8];
        let mut filled = 0;
        let mut inner = flate2::read::GzDecoder::new(head);
        while filled < start.len() {
            match inner.read(&mut start[filled..]) {
                Ok(0) | Err(_) => break,
                Ok(n) => filled += n,
            }
        }
        let adf_data =
            matches!(start, [b'D', b'O', b'S', 0..=7, ..]) || start.starts_with(b"UAE-1ADF");
        if extension == "adz"
            || name.to_ascii_lowercase().ends_with(".adf.gz")
            || inner_name.ends_with(b".adf")
            || adf_data
        {
            FileType::Adz
        } else if extension == "hdz" {
            FileType::HardFile
        } else {
            FileType::Gzip
        }
    }

    /// True if the bytes look like text in any of the encodings: no control codes but tab, line
    /// ends, form feed and escape.
    fn is_text(head: &[u8]) -> bool {
        !head.is_empty()
            && head.iter().all(|&b| {
                b >= 0x20 && b != 0x7F || matches!(b, b'\t' | b'\n' | b'\r' | 0x0C | 0x1B)
            })
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use arl_testkit::{
        AdfBuilder, DmsBuilder, IsoBuilder, LhaBuilder, RomBuilder, RomKey, SevenZipBuilder,
        SlaveBuilder, ZipBuilder,
    };

    use super::*;

    /// Detects with the head a scanner reads.
    fn detect(file: &[u8], name: &str) -> FileType {
        FileType::detect(
            &file[..file.len().min(FileType::HEAD)],
            name,
            file.len() as u64,
        )
    }

    fn gzip(data: &[u8], inner_name: Option<&str>) -> Vec<u8> {
        let mut builder = flate2::GzBuilder::new();
        if let Some(name) = inner_name {
            builder = builder.filename(name);
        }
        let mut encoder = builder.write(Vec::new(), flate2::Compression::default());
        encoder.write_all(data).unwrap();
        encoder.finish().unwrap()
    }

    fn padded(magic: &[u8], at: usize, size: usize) -> Vec<u8> {
        let mut file = vec![0u8; size];
        file[at..at + magic.len()].copy_from_slice(magic);
        file
    }

    #[test]
    fn floppy_images() {
        let adf = AdfBuilder::new().bootable().build();
        // By size: also trackloader disks, whatever their name.
        assert_eq!(detect(&adf, "Game.adf"), FileType::Adf);
        assert_eq!(
            detect(&AdfBuilder::new().trackloader().build(), "disk.1"),
            FileType::Adf
        );
        assert_eq!(detect(&AdfBuilder::new().hd().build(), "x"), FileType::Adf);
        assert_eq!(
            detect(&padded(b"UAE-1ADF", 0, 5000), "x.adf"),
            FileType::ExtendedAdf
        );
        assert_eq!(
            detect(&padded(b"UAE--ADF", 0, 5000), "x.adf"),
            FileType::ExtendedAdf
        );
        assert_eq!(
            detect(&DmsBuilder::new(&adf).build(), "Game.dms"),
            FileType::Dms
        );
        assert_eq!(detect(&padded(b"CAPS", 0, 5000), "x.ipf"), FileType::Ipf);
        assert_eq!(
            detect(&padded(b"SCP", 0, 5000), "x.scp"),
            FileType::OtherFloppy
        );
        assert_eq!(
            detect(&padded(b"Formatted Disk Image file", 0, 5000), "x.fdi"),
            FileType::OtherFloppy
        );
        assert_eq!(
            detect(&padded(b"PKD", 0, 5000), "x.dsq"),
            FileType::OtherFloppy
        );
        // Without magic, an odd size is an ADF only by its extension.
        assert_eq!(detect(&vec![0u8; 40 * 11_264], "Demo.adf"), FileType::Adf);
        assert_eq!(
            detect(&vec![0u8; 40 * 11_264], "Demo.bin"),
            FileType::Unknown
        );
    }

    #[test]
    fn adz_is_a_gzipped_adf() {
        let adf = AdfBuilder::new().bootable().build();
        // By the name in the gzip header, by the inner data, by the extension.
        assert_eq!(
            detect(&gzip(&adf, Some("game.adf")), "game.gz"),
            FileType::Adz
        );
        assert_eq!(detect(&gzip(&adf, None), "game.gz"), FileType::Adz);
        let trackloader = AdfBuilder::new().trackloader().build();
        assert_eq!(detect(&gzip(&trackloader, None), "game.adz"), FileType::Adz);
        assert_eq!(detect(&gzip(&trackloader, None), "game.gz"), FileType::Gzip);
        assert_eq!(
            detect(&gzip(b"some text", Some("notes.txt")), "notes.txt.gz"),
            FileType::Gzip
        );
    }

    #[test]
    fn hard_files() {
        let rdb = padded(b"RDSK", 3 * 512, 4 * 1024 * 1024);
        assert_eq!(detect(&rdb, "System.hdf"), FileType::HardFile);
        let partition = padded(b"DOS\x03", 0, 4 * 1024 * 1024);
        assert_eq!(detect(&partition, "Work.hdf"), FileType::HardFile);
        assert_eq!(
            detect(&padded(b"PFS\x01", 0, 4 * 1024 * 1024), "x"),
            FileType::HardFile
        );
        assert_eq!(
            detect(&padded(b"SFS\x00", 0, 4 * 1024 * 1024), "x"),
            FileType::HardFile
        );
        // An empty hard file is one by its extension.
        assert_eq!(
            detect(&vec![0u8; 4 * 1024 * 1024], "Empty.hdf"),
            FileType::HardFile
        );
        assert_eq!(
            detect(&vec![0u8; 4 * 1024 * 1024], "Empty.img"),
            FileType::Unknown
        );
    }

    #[test]
    fn archives() {
        let zip = ZipBuilder::new().add_file("Game.adf", b"data").build();
        assert_eq!(detect(&zip, "Game.zip"), FileType::Zip);
        assert_eq!(detect(&zip, "Game.rp9"), FileType::Rp9);
        let rp9 = ZipBuilder::new()
            .add_file("rp9-manifest.xml", b"<rp9/>")
            .add_file("Game.adf", b"data")
            .build();
        assert_eq!(detect(&rp9, "Game.zip"), FileType::Rp9);
        assert_eq!(
            detect(&padded(b"PK\x05\x06", 0, 22), "empty.zip"),
            FileType::Zip
        );
        let seven_zip = SevenZipBuilder::new().add_file("Game.adf", b"data").build();
        assert_eq!(detect(&seven_zip, "Game.7z"), FileType::SevenZip);
        assert_eq!(
            detect(&padded(b"Rar!\x1A\x07\x00", 0, 100), "x.rar"),
            FileType::Rar
        );
        assert_eq!(
            detect(&padded(b"Rar!\x1A\x07\x01\x00", 0, 100), "x.rar"),
            FileType::Rar
        );
        let slave = SlaveBuilder::new().build();
        for level in 0..=2 {
            let lha = LhaBuilder::new()
                .level(level)
                .add_file("Game/Game.slave", &slave)
                .build();
            assert_eq!(
                detect(&lha, "Game_v1.0.lha"),
                FileType::Lha,
                "level {level}"
            );
        }
        assert_eq!(detect(&padded(b"-lz5-", 2, 100), "x.lzh"), FileType::Lha);
        assert_eq!(detect(&padded(b"LZX", 0, 100), "Game.lzx"), FileType::Lzx);
        assert_eq!(detect(&gzip(b"plain", None), "x.gz"), FileType::Gzip);
        assert_eq!(
            detect(&padded(&[0xFD, b'7', b'z', b'X', b'Z', 0], 0, 100), "x.xz"),
            FileType::Xz
        );
        assert_eq!(detect(&padded(b"ustar", 257, 1024), "x.tar"), FileType::Tar);
    }

    #[test]
    fn cd_images() {
        let iso = IsoBuilder::new().cd32().add_file("GAME", b"data").build();
        assert_eq!(
            FileType::detect(&iso, "Game.iso", iso.len() as u64),
            FileType::Iso
        );
        // With the short head a CD image is unknown and asks for the longer one.
        assert!(iso.len() >= FileType::CD_HEAD);
        assert_eq!(detect(&iso, "Game.iso"), FileType::Unknown);
        let iso_head = &iso[..FileType::CD_HEAD];
        assert_eq!(
            FileType::detect(iso_head, "Game.iso", iso.len() as u64),
            FileType::Iso
        );
        // Raw sectors of mode 1 and mode 2.
        for at in [0x9311, 0x9319] {
            let bin = padded(b"CD001", at, FileType::CD_HEAD);
            assert_eq!(
                FileType::detect(&bin, "Game.bin", 50_000_000),
                FileType::Iso
            );
        }
        let cue = b"FILE \"Game.bin\" BINARY\r\n  TRACK 01 MODE1/2352\r\n    INDEX 01 00:00:00\r\n";
        assert_eq!(detect(cue, "Game.cue"), FileType::Cue);
        assert_eq!(detect(cue, "Game.txt"), FileType::Cue);
        assert_eq!(
            detect(&padded(b"MComprHD", 0, 100), "Game.chd"),
            FileType::Chd
        );
    }

    #[test]
    fn programs_icons_pictures_texts() {
        assert_eq!(
            detect(&SlaveBuilder::new().build(), "Game.slave"),
            FileType::AmigaProgram
        );
        assert_eq!(
            detect(&padded(&[0, 0, 3, 0xF3], 0, 100), "Game"),
            FileType::AmigaProgram
        );
        assert_eq!(
            detect(&padded(&[0xE3, 0x10, 0, 1], 0, 900), "Game.info"),
            FileType::Icon
        );
        assert_eq!(
            detect(&padded(b"\x89PNG\r\n\x1A\n", 0, 100), "a.png"),
            FileType::Picture
        );
        assert_eq!(
            detect(&padded(&[0xFF, 0xD8, 0xFF, 0xE0], 0, 100), "a.jpg"),
            FileType::Picture
        );
        assert_eq!(
            detect(&padded(b"GIF89a", 0, 100), "a.gif"),
            FileType::Picture
        );
        let mut ilbm = padded(b"FORM", 0, 100);
        ilbm[8..12].copy_from_slice(b"ILBM");
        assert_eq!(detect(&ilbm, "Cover.iff"), FileType::Picture);
        let mut webp = padded(b"RIFF", 0, 100);
        webp[8..12].copy_from_slice(b"WEBP");
        assert_eq!(detect(&webp, "a.webp"), FileType::Picture);
        assert_eq!(detect(b"#EXTM3U\nGame-1.adf\n", "list"), FileType::Playlist);
        assert_eq!(
            detect(b"Game-1.adf\nGame-2.adf\n", "Game.m3u"),
            FileType::Playlist
        );
        assert_eq!(detect(b"Gr\xFC\xDFe\n", "ReadMe"), FileType::Text);
        assert_eq!(detect(b"Hello\r\n", "file_id.diz"), FileType::Text);
        assert_eq!(detect(b"@database Game.guide\n", "Game.gd"), FileType::Text);
        assert_eq!(detect(b"Hello", "Game.dat"), FileType::Unknown);
        assert_eq!(detect(b"\x00\x01\x02", "Data"), FileType::Unknown);
        assert_eq!(detect(b"", "Empty"), FileType::Unknown);
    }

    #[test]
    fn roms_plain_and_encoded() {
        let rom = RomBuilder::new(40, 68).build();
        assert_eq!(detect(&rom, "kick.rom"), FileType::Rom);
        assert_eq!(detect(&rom, "kick40068.A1200"), FileType::Rom);
        let encoded = RomKey::generated(5).encode(&RomBuilder::new(34, 5).small().build());
        assert_eq!(detect(&encoded, "amiga-os-130.rom"), FileType::Rom);
        // A ROM of another kind is one by its extension.
        assert_eq!(detect(&vec![0xD0; 262_144], "fmv.rom"), FileType::Rom);
        assert_eq!(detect(&vec![0xD0; 262_144], "fmv.bin"), FileType::Unknown);
    }

    #[test]
    fn containers() {
        let all = [
            FileType::Zip,
            FileType::Rp9,
            FileType::SevenZip,
            FileType::Lha,
            FileType::Iso,
        ];
        assert!(all.iter().all(|t| t.is_container()));
        assert!(!FileType::Lzx.is_container());
        assert!(!FileType::Adf.is_container());
        assert!(!FileType::Rar.is_container());
    }
}
