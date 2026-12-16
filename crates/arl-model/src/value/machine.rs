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
    /// The machine of Amiberry's quickstart preset (`amiberry.md` 6): `a500:0`, `a500plus:0`,
    /// `a600:0`, `a1200:0`, `a1200:1:4`, `cd32:0`, `cdtv:0`.
    pub fn machine(self) -> Machine {
        let a500 = Machine {
            model: AmigaModel::A500,
            chipset: Chipset::Ocs,
            kickstart: KickstartVersion::V1_3,
            cpu: Cpu::M68000,
            speed: CpuSpeed::Real,
            jit: false,
            chip_kb: 512,
            slow_kb: 512,
            fast_mb: 0,
            video: VideoStandard::Pal,
            fast_floppy: false,
            port0: PortDevice::Mouse,
            port1: PortDevice::Joystick,
            compatibility: 0,
        };
        let a1200 = Machine {
            model: AmigaModel::A1200,
            chipset: Chipset::Aga,
            kickstart: KickstartVersion::V3_1,
            cpu: Cpu::M68020,
            chip_kb: 2048,
            slow_kb: 0,
            ..a500
        };
        match self {
            MachineProfile::A500 => a500,
            MachineProfile::A500Plus => Machine {
                model: AmigaModel::A500Plus,
                chipset: Chipset::Ecs,
                kickstart: KickstartVersion::V2_04,
                chip_kb: 1024,
                slow_kb: 0,
                ..a500
            },
            MachineProfile::A600 => Machine {
                model: AmigaModel::A600,
                chipset: Chipset::Ecs,
                kickstart: KickstartVersion::V2_05,
                chip_kb: 1024,
                slow_kb: 0,
                ..a500
            },
            MachineProfile::A1200 => a1200,
            // Compatibility 4 is JIT with 32-bit addressing and the CPU as fast as possible.
            MachineProfile::A1200Fast => Machine {
                speed: CpuSpeed::Fastest,
                jit: true,
                fast_mb: 4,
                compatibility: 4,
                ..a1200
            },
            MachineProfile::Cd32 => Machine {
                model: AmigaModel::Cd32,
                port1: PortDevice::Cd32Pad,
                ..a1200
            },
            // The CDTV has the 1 MB ECS Agnus but the OCS Denise: for games an OCS machine.
            MachineProfile::Cdtv => Machine {
                model: AmigaModel::Cdtv,
                chip_kb: 1024,
                slow_kb: 0,
                ..a500
            },
        }
    }

    /// The preset for a model, raised to an A1200 when the model lacks the chipset.
    pub fn of(model: AmigaModel, chipset: Chipset) -> MachineProfile {
        match model {
            AmigaModel::Cd32 => MachineProfile::Cd32,
            AmigaModel::Cdtv => MachineProfile::Cdtv,
            AmigaModel::A1200 => MachineProfile::A1200,
            // No A4000 preset: the fast A1200 comes closest.
            AmigaModel::A4000 => MachineProfile::A1200Fast,
            _ if chipset == Chipset::Aga => MachineProfile::A1200,
            AmigaModel::A600 => MachineProfile::A600,
            AmigaModel::A500Plus => MachineProfile::A500Plus,
            AmigaModel::A500 if chipset == Chipset::Ecs => MachineProfile::A500Plus,
            AmigaModel::A500 => MachineProfile::A500,
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_of_the_research() {
        // amiberry.md 6: A500 KS 1.3, OCS, 68000 7 MHz, 512 KB chip + 512 KB slow.
        let a500 = MachineProfile::A500.machine();
        assert_eq!(
            (
                a500.model,
                a500.kickstart,
                a500.chipset,
                a500.cpu,
                a500.speed
            ),
            (
                AmigaModel::A500,
                KickstartVersion::V1_3,
                Chipset::Ocs,
                Cpu::M68000,
                CpuSpeed::Real
            )
        );
        assert_eq!((a500.chip_kb, a500.slow_kb, a500.fast_mb), (512, 512, 0));

        // A500+ KS 2.04 ECS, A600 KS 2.05 ECS, both 1 MB chip.
        let a500plus = MachineProfile::A500Plus.machine();
        assert_eq!(
            (a500plus.model, a500plus.kickstart, a500plus.chipset),
            (AmigaModel::A500Plus, KickstartVersion::V2_04, Chipset::Ecs)
        );
        let a600 = MachineProfile::A600.machine();
        assert_eq!(
            (a600.model, a600.kickstart, a600.chipset),
            (AmigaModel::A600, KickstartVersion::V2_05, Chipset::Ecs)
        );
        for machine in [a500plus, a600] {
            assert_eq!(
                (
                    machine.cpu,
                    machine.chip_kb,
                    machine.slow_kb,
                    machine.fast_mb
                ),
                (Cpu::M68000, 1024, 0, 0)
            );
        }

        // A1200 KS 3.1, AGA, 68020 14 MHz, 2 MB chip, no fast memory.
        let a1200 = MachineProfile::A1200.machine();
        assert_eq!(
            (
                a1200.model,
                a1200.kickstart,
                a1200.chipset,
                a1200.cpu,
                a1200.speed,
                a1200.jit
            ),
            (
                AmigaModel::A1200,
                KickstartVersion::V3_1,
                Chipset::Aga,
                Cpu::M68020,
                CpuSpeed::Real,
                false
            )
        );
        assert_eq!((a1200.chip_kb, a1200.slow_kb, a1200.fast_mb), (2048, 0, 0));

        // A1200 fast: a1200:1:4, 4 MB fast memory and JIT.
        let fast = MachineProfile::A1200Fast.machine();
        assert_eq!(
            (fast.model, fast.chipset, fast.kickstart),
            (AmigaModel::A1200, Chipset::Aga, KickstartVersion::V3_1)
        );
        assert_eq!(
            (fast.fast_mb, fast.jit, fast.speed, fast.compatibility),
            (4, true, CpuSpeed::Fastest, 4)
        );

        // CD32: an A1200 with the CD32 pad; CDTV: KS 1.3, 68000, 1 MB chip.
        let cd32 = MachineProfile::Cd32.machine();
        assert_eq!(
            (cd32.model, cd32.kickstart, cd32.chipset, cd32.chip_kb),
            (AmigaModel::Cd32, KickstartVersion::V3_1, Chipset::Aga, 2048)
        );
        assert_eq!(cd32.port1, PortDevice::Cd32Pad);
        let cdtv = MachineProfile::Cdtv.machine();
        assert_eq!(
            (
                cdtv.model,
                cdtv.kickstart,
                cdtv.cpu,
                cdtv.chip_kb,
                cdtv.slow_kb
            ),
            (
                AmigaModel::Cdtv,
                KickstartVersion::V1_3,
                Cpu::M68000,
                1024,
                0
            )
        );
    }

    #[test]
    fn presets_share_the_defaults() {
        for profile in [
            MachineProfile::A500,
            MachineProfile::A500Plus,
            MachineProfile::A600,
            MachineProfile::A1200,
            MachineProfile::Cd32,
            MachineProfile::Cdtv,
        ] {
            let machine = profile.machine();
            assert_eq!(
                (
                    machine.video,
                    machine.fast_floppy,
                    machine.jit,
                    machine.compatibility
                ),
                (VideoStandard::Pal, false, false, 0),
                "{profile:?}"
            );
            assert_eq!(machine.port0, PortDevice::Mouse, "{profile:?}");
            assert_eq!(MachineProfile::of(machine.model, machine.chipset), profile);
        }
    }

    #[test]
    fn profile_of_model_and_chipset() {
        assert_eq!(
            MachineProfile::of(AmigaModel::A500, Chipset::Ocs),
            MachineProfile::A500
        );
        assert_eq!(
            MachineProfile::of(AmigaModel::A500, Chipset::Ecs),
            MachineProfile::A500Plus
        );
        assert_eq!(
            MachineProfile::of(AmigaModel::A500, Chipset::Aga),
            MachineProfile::A1200
        );
        assert_eq!(
            MachineProfile::of(AmigaModel::A600, Chipset::Ocs),
            MachineProfile::A600
        );
        assert_eq!(
            MachineProfile::of(AmigaModel::A600, Chipset::Aga),
            MachineProfile::A1200
        );
        assert_eq!(
            MachineProfile::of(AmigaModel::A1200, Chipset::Ocs),
            MachineProfile::A1200
        );
        assert_eq!(
            MachineProfile::of(AmigaModel::A4000, Chipset::Aga),
            MachineProfile::A1200Fast
        );
        assert_eq!(
            MachineProfile::of(AmigaModel::Cd32, Chipset::Aga),
            MachineProfile::Cd32
        );
        assert_eq!(
            MachineProfile::of(AmigaModel::Cdtv, Chipset::Ecs),
            MachineProfile::Cdtv
        );
    }
}
