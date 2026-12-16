// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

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
    pub fn detect(head: &[u8], name: &str, size: u64) -> FileType {
        todo!()
    }

    /// True for the types `Containers::open` can open.
    pub fn is_container(self) -> bool {
        todo!()
    }
}
