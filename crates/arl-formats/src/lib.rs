//! File types, inspectors (ADF, WHDLoad slave, ROM), containers, DMS and ADZ decoding, disk grouping,
//! and the recognisers that turn listings into `ScannedGame`s.

pub mod adf;
pub mod adz;
pub mod amiga_disk;
pub mod bytes;
pub mod container;
pub mod cue;
pub mod dms;
pub mod group;
pub mod hash;
pub mod local_media;
pub mod m3u;
pub mod name;
pub mod recognise;
pub mod rom;
pub mod slave;
pub mod sniff;
pub mod text;

pub use adf::{Adf, DiskFile};
pub use bytes::{ByteSource, FileSource, RangeSource};
pub use container::{
    Container, ContainerEntry, ContainerError, Containers, FolderContainer, LhaAttributes,
    LhaWriter, Limits,
};
pub use cue::{CueFile, CueSheet, CueTrack, TrackMode};
pub use group::{DiskGrouper, DiskSet, SetDisk};
pub use hash::Checksums;
pub use local_media::LocalMedia;
pub use m3u::Playlist;
pub use name::{DiskMarker, FileName, MarkerKind};
pub use recognise::{
    CdRecogniser, Claims, FloppyRecogniser, HardFileRecogniser, Listing, ListingEntry, Recogniser,
    Recognisers, SystemDiskRecogniser, WhdloadRecogniser,
};
pub use rom::{RomError, RomImage, RomTable};
pub use slave::{KickstartImage, Slave};
pub use sniff::FileType;
pub use text::Encoding;
