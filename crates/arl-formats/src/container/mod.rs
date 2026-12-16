// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

//! Containers: a folder, an archive and an ISO look the same to the scanner.

use arl_model::Timestamp;

use crate::{ByteSource, FileType};

/// One member of a container.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContainerEntry {
    /// The path inside the container, '/'-separated.
    pub name: String,
    pub size: u64,
    pub is_folder: bool,
    pub crc32: Option<u32>,
    pub mtime: Option<Timestamp>,
}

/// A folder, archive or disc image whose members can be listed and read.
pub trait Container: Send {
    fn entries(&mut self) -> Result<Vec<ContainerEntry>, ContainerError>;
    /// A reader for one member; random access where the format allows it.
    fn open(&mut self, entry: &ContainerEntry) -> Result<Box<dyn ByteSource>, ContainerError>;
    /// The first `limit` bytes of a member.
    fn read(&mut self, entry: &ContainerEntry, limit: usize) -> Result<Vec<u8>, ContainerError>;
}

/// The factory of containers.
pub struct Containers;

impl Containers {
    pub fn open(
        file_type: FileType,
        source: Box<dyn ByteSource>,
        limits: &Limits,
    ) -> Result<Box<dyn Container>, ContainerError> {
        todo!()
    }
}

/// Limits against hostile or broken containers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Containers inside containers, counting the outermost.
    pub depth: u8,
    pub entries: usize,
    pub entry_size: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Limits { depth: 3, entries: 100_000, entry_size: 4 << 30 }
    }
}

/// Why a container could not be read.
#[derive(Debug, thiserror::Error)]
pub enum ContainerError {
    #[error("format not supported")]
    NotSupported,
    #[error("damaged: {0}")]
    Damaged(String),
    #[error("member too large")]
    TooLarge,
    #[error("nested too deep")]
    TooDeep,
    #[error("unsafe member name: {0}")]
    UnsafeName(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}
