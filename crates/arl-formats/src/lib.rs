//! File types, inspectors (ADF, WHDLoad slave, ROM), containers, DMS and ADZ decoding, disk grouping,
//! and the recognisers that turn listings into `ScannedGame`s.

pub mod adf;
pub mod adz;
pub mod bytes;
pub mod container;
pub mod cue;
pub mod dms;
pub mod group;
pub mod local_media;
pub mod m3u;
pub mod name;
pub mod recognise;
pub mod rom;
pub mod slave;
pub mod sniff;
pub mod text;

pub use bytes::{ByteSource, FileSource, RangeSource};
pub use container::{
    Container, ContainerEntry, ContainerError, Containers, FolderContainer, Limits,
};
pub use recognise::{Claims, Listing, ListingEntry, Recogniser, Recognisers};
pub use sniff::FileType;
