use std::sync::Arc;

use serde::{Deserialize, Serialize};

/// What a title is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    Game,
    Application,
    Demo,
    DiskMagazine,
}

/// How a variant is packaged for the emulator.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Format {
    Whdload,
    Floppy,
    Cd,
    HardFile,
}

/// An Amiga model.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AmigaModel {
    A500,
    A500Plus,
    A600,
    A1200,
    A4000,
    Cd32,
    Cdtv,
}

/// The custom chips.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Chipset {
    Ocs,
    Ecs,
    Aga,
}

/// A Kickstart release: version and exact revision.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Kickstart {
    pub version: KickstartVersion,
    /// Exec version and revision, e.g. (40, 68) for 3.1.
    pub revision: (u16, u16),
}

/// A Kickstart version as a user names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum KickstartVersion {
    V1_2,
    V1_3,
    V2_04,
    V2_05,
    V3_0,
    V3_1,
    V3_1_4,
    V3_2,
}

/// PAL or NTSC.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VideoStandard {
    Pal,
    Ntsc,
}

/// A 680x0 processor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Cpu {
    M68000,
    M68020,
    M68030,
    M68040,
}

/// Whether the emulated CPU runs at the real speed or as fast as possible.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CpuSpeed {
    Real,
    Fastest,
}

/// A device a game is played with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ControlDevice {
    Joystick,
    Mouse,
    Keyboard,
    Cd32Pad,
    LightGun,
}

/// How many play and how.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Players {
    One,
    TwoTogether,
    TwoInTurns,
    ThreeOrMore,
}

/// A language as ISO 639-1 code: `*b"de"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Language(pub [u8; 2]);

/// A genre of the genre tree: "shooter/run-and-gun".
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct GenreId(pub Arc<str>);
