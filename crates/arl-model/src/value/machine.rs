// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use serde::{Deserialize, Serialize};

use crate::{AmigaModel, Chipset, Cpu, CpuSpeed, KickstartVersion, ProviderId, VideoStandard};

/// A complete machine for the emulator.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Machine {
    pub model: AmigaModel,
    pub chipset: Chipset,
    pub kickstart: KickstartVersion,
    pub cpu: Cpu,
    pub speed: CpuSpeed,
    pub jit: bool,
    pub chip_kb: u32,
    pub slow_kb: u32,
    pub fast_mb: u32,
    pub video: VideoStandard,
    pub fast_floppy: bool,
    pub port0: PortDevice,
    pub port1: PortDevice,
    /// Amiberry's compatibility level of the preset (0 = most compatible).
    pub compatibility: u8,
}

/// What is plugged into a game port.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PortDevice {
    Mouse,
    Joystick,
    Cd32Pad,
    Keyboard,
    Nothing,
}

/// A named machine preset.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MachineProfile {
    A500,
    A500Plus,
    A600,
    A1200,
    A1200Fast,
    Cd32,
    Cdtv,
}

impl MachineProfile {
    pub fn machine(self) -> Machine {
        todo!()
    }

    pub fn of(model: AmigaModel, chipset: Chipset) -> MachineProfile {
        todo!()
    }
}

/// One emulator setting of a variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SettingKey {
    Model,
    Chipset,
    Kickstart,
    Cpu,
    Speed,
    Jit,
    ChipMemory,
    SlowMemory,
    FastMemory,
    Video,
    FastFloppy,
    HardDriveUse,
    Port0,
    Port1,
}

/// The value of one emulator setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SettingValue {
    Model(AmigaModel),
    Chipset(Chipset),
    Kickstart(KickstartVersion),
    Cpu(Cpu),
    Speed(CpuSpeed),
    Flag(bool),
    Kilobytes(u32),
    Megabytes(u32),
    Video(VideoStandard),
    Port(PortDevice),
    HardDriveUse(HardDriveUse),
}

/// How a hard file or WHDLoad install is used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HardDriveUse {
    Whdload,
    Installable,
    No,
}

/// Where the value of a setting comes from; also the layers of `EmulatorSettings`, highest first.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SettingOrigin {
    User,
    GameDatabase(ProviderId),
    Guessed,
    Default,
}
