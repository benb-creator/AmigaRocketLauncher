//! `AmiberryCommand`: the builder that keeps Amiberry's order of options.

use std::ffi::OsString;
use std::path::Path;

use arl_model::{AmigaModel, Chipset, Cpu, CpuSpeed, MachineProfile, PortDevice, VideoStandard};

use crate::{GameScreen, LaunchMedia, LaunchPlan};

/// Amiberry's arguments for one game start (Builder).
///
/// Amiberry reads its options left to right, and `--autoload` and `--apply-preset` rebuild the whole
/// machine, so the arguments are collected in groups that `arguments` puts in this order: machine,
/// ROMs, media, `-s` settings, `-G`. This is the only place that knows Amiberry's options for a game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AmiberryCommand {
    /// `--autoload <file>` or `--apply-preset <model:config:compatibility>`.
    machine: Vec<OsString>,
    roms: Vec<OsString>,
    media: Vec<OsString>,
    settings: Vec<OsString>,
}

impl AmiberryCommand {
    pub fn new(plan: &LaunchPlan) -> AmiberryCommand {
        let machine = plan.machine;
        let profile = MachineProfile::of(machine.model, machine.chipset);
        let mut command = AmiberryCommand {
            machine: Vec::new(),
            roms: Vec::new(),
            media: Vec::new(),
            settings: Vec::new(),
        };
        let (name, config, highest) = match profile {
            MachineProfile::A500 => ("a500", 0, 3),
            MachineProfile::A500Plus => ("a500plus", 0, 3),
            MachineProfile::A600 => ("a600", 0, 3),
            MachineProfile::A1200 => ("a1200", 0, 4),
            MachineProfile::A1200Fast => ("a1200", 1, 4),
            MachineProfile::Cd32 => ("cd32", 0, 4),
            MachineProfile::Cdtv => ("cdtv", 0, 3),
        };
        // Amiberry refuses a preset whose compatibility is out of range; 4 (JIT) needs a 68020.
        let preset = [
            OsString::from("--apply-preset"),
            format!("{name}:{config}:{}", machine.compatibility.min(highest)).into(),
        ];
        let autoload = |file: &Path| vec![OsString::from("--autoload"), file.into()];
        let whdload = matches!(plan.media, LaunchMedia::Whdload(_));
        match &plan.media {
            // WHDBooter builds the machine from its database and the ROM list of `rom_path`.
            LaunchMedia::Whdload(file) => command.machine = autoload(file),
            // Amiberry recognises a CDTV disc only by "CDTV" in its name.
            LaunchMedia::Cd {
                image,
                system: AmigaModel::Cdtv,
            } => {
                command.machine = preset.to_vec();
                // Amiberry adds ",image" itself only to a path without a comma.
                let mut image = image.clone().into_os_string();
                if image.to_string_lossy().contains(',') {
                    image.push(",image");
                }
                command.media = vec!["--cdimage".into(), image];
            }
            LaunchMedia::Cd { image, .. } => command.machine = autoload(image),
            LaunchMedia::Floppies { drives, swapper } => {
                command.machine = preset.to_vec();
                for (drive, disk) in drives.iter().take(4).enumerate() {
                    command
                        .media
                        .extend([format!("-{drive}").into(), disk.into()]);
                    // The presets enable only DF0.
                    if drive > 0 {
                        command.add_setting(&format!("floppy{drive}type"), "0");
                    }
                }
                if !swapper.is_empty() {
                    let mut list = OsString::from("-diskswapper=");
                    for (index, disk) in swapper.iter().enumerate() {
                        if index > 0 {
                            list.push(",");
                        }
                        // Quotes keep a comma inside a path.
                        if disk.to_string_lossy().contains(',') {
                            list.push("\"");
                            list.push(disk);
                            list.push("\"");
                        } else {
                            list.push(disk);
                        }
                    }
                    command.media.push(list);
                }
            }
            LaunchMedia::HardFile(file) => {
                command.machine = preset.to_vec();
                let mut device = OsString::from("DH0:");
                device.push(file);
                command.media = vec!["-W".into(), device];
            }
        }
        // WHDBooter builds an A1200 (an A600 when it finds Kickstart 2.05) with the first Kickstart of
        // Amiberry's list, 3.0 before 3.1; `-r` after `--autoload` replaces it. A CD32 or CDTV ROM
        // does not run on those machines.
        if !whdload || !matches!(machine.model, AmigaModel::Cd32 | AmigaModel::Cdtv) {
            for (option, rom) in ["-r", "-K"].into_iter().zip(&plan.roms) {
                command.roms.extend([option.into(), rom.into()]);
            }
        }
        if !whdload {
            // Not bootable (priority -128), so the game's own disk or hard file still boots; `-M`
            // would mount it bootable.
            if let Some(drawer) = &plan.amiga_drawer {
                let mut mount = OsString::from("filesystem2=ro,ARL:ARL:");
                mount.push(drawer);
                mount.push(",-128");
                command.settings.extend(["-s".into(), mount]);
            }
        }

        // The machine as settings where it differs from the preset.
        let base = profile.machine();
        if machine.chipset != base.chipset {
            let chipset = match machine.chipset {
                Chipset::Ocs => "ocs",
                Chipset::Ecs => "ecs",
                Chipset::Aga => "aga",
            };
            command.add_setting("chipset", chipset);
        }
        if machine.cpu != base.cpu {
            let cpu = match machine.cpu {
                Cpu::M68000 => "68000",
                Cpu::M68020 => "68020",
                Cpu::M68030 => "68030",
                Cpu::M68040 => "68040",
            };
            command.add_setting("cpu_model", cpu);
        }
        if machine.speed != base.speed {
            command.add_setting(
                "cpu_speed",
                if machine.speed == CpuSpeed::Fastest {
                    "max"
                } else {
                    "real"
                },
            );
        }
        if machine.jit != base.jit {
            command.add_setting("cachesize", if machine.jit { "16384" } else { "0" });
        }
        // Chip memory counts in 512 KB, slow memory in 256 KB.
        if machine.chip_kb != base.chip_kb {
            command.add_setting("chipmem_size", &(machine.chip_kb / 512).to_string());
        }
        if machine.slow_kb != base.slow_kb {
            command.add_setting("bogomem_size", &(machine.slow_kb / 256).to_string());
        }
        if machine.fast_mb != base.fast_mb {
            command.add_setting("fastmem_size", &machine.fast_mb.to_string());
        }
        if machine.video != base.video {
            command.add_setting(
                "ntsc",
                if machine.video == VideoStandard::Ntsc {
                    "true"
                } else {
                    "false"
                },
            );
        }
        if machine.fast_floppy != base.fast_floppy {
            command.add_setting(
                "floppy_speed",
                if machine.fast_floppy { "0" } else { "100" },
            );
        }
        // The presets leave port 1 empty when no pad is connected at that moment, so the ports are
        // always set; for WHDLoad only where they differ, as WHDBooter sets them from its database.
        // The first pad plays in port 1, the usual joystick port.
        for (port, device, preset_device) in [
            (0, machine.port0, base.port0),
            (1, machine.port1, base.port1),
        ] {
            if whdload && device == preset_device {
                continue;
            }
            let pad = if port == 1 { "joy0" } else { "joy1" };
            let name = match device {
                PortDevice::Mouse => "mouse",
                PortDevice::Joystick | PortDevice::Cd32Pad => pad,
                PortDevice::Keyboard => "kbd1",
                PortDevice::Nothing => "none",
            };
            command.add_setting(&format!("joyport{port}"), name);
            if device == PortDevice::Cd32Pad {
                command.add_setting(&format!("joyport{port}mode"), "cd32joy");
            }
        }
        // Amiberry grabs the keyboard with the mouse unless this is set; on Wayland that grab inhibits
        // the desktop's shortcuts (Alt+Tab, Alt+F4) and asks the user first.
        if plan.screen != GameScreen::Kiosk {
            command.add_setting("amiberry.alt_tab_release", "true");
        }
        for (key, value) in &plan.overrides {
            command.add_setting(key, value);
        }
        command
    }

    /// Adds `-s key=value`.
    pub fn add_setting(&mut self, key: &str, value: &str) {
        self.settings
            .extend(["-s".into(), format!("{key}={value}").into()]);
    }

    /// The arguments in Amiberry's order, `-G` (start without the menu) last.
    pub fn arguments(self) -> Vec<OsString> {
        [
            self.machine,
            self.roms,
            self.media,
            self.settings,
            vec!["-G".into()],
        ]
        .concat()
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use arl_model::{Machine, MachineProfile};

    use super::*;
    use crate::{Amiberry, Emulator, LaunchPlan};

    fn plan(machine: Machine, media: LaunchMedia) -> LaunchPlan {
        crate::sample::plan(machine, media)
    }

    fn floppies(drives: &[&str], swapper: &[&str]) -> LaunchMedia {
        LaunchMedia::Floppies {
            drives: drives.iter().map(PathBuf::from).collect(),
            swapper: swapper.iter().map(PathBuf::from).collect(),
        }
    }

    fn arguments(plan: &LaunchPlan) -> Vec<String> {
        AmiberryCommand::new(plan)
            .arguments()
            .into_iter()
            .map(|argument| argument.into_string().unwrap())
            .collect()
    }

    const ROM: &str = "/stick/Kickstarts/kick.rom";

    #[test]
    fn whdload_archive_is_autoloaded_with_its_kickstart_and_without_drawer() {
        let mut plan = plan(
            MachineProfile::A1200.machine(),
            LaunchMedia::Whdload(PathBuf::from("/stick/Games/Turrican2_v1.1_AGA.lha")),
        );
        plan.amiga_drawer = Some(PathBuf::from("/opt/arl/amiga/ARL"));
        // After `--autoload`, which builds the machine with the first Kickstart of Amiberry's list.
        assert_eq!(
            arguments(&plan),
            [
                "--autoload",
                "/stick/Games/Turrican2_v1.1_AGA.lha",
                "-r",
                ROM,
                "-G"
            ]
        );
    }

    #[test]
    fn whdload_inside_a_container_uses_the_extracted_archive() {
        let plan = plan(
            MachineProfile::A1200.machine(),
            LaunchMedia::Whdload(PathBuf::from("/data/cache/extract/42/Turrican2.lha")),
        );
        assert_eq!(
            arguments(&plan)[..2],
            ["--autoload", "/data/cache/extract/42/Turrican2.lha"]
        );
    }

    #[test]
    fn whdload_on_a_cd32_leaves_the_kickstart_to_whdbooter() {
        let mut plan = plan(
            MachineProfile::Cd32.machine(),
            LaunchMedia::Whdload(PathBuf::from("/g/Game_CD32.lha")),
        );
        plan.roms.push(PathBuf::from("/stick/Kickstarts/ext.rom"));
        let arguments = arguments(&plan);
        assert_eq!(arguments[..2], ["--autoload", "/g/Game_CD32.lha"]);
        assert!(!arguments.contains(&"-r".to_string()) && !arguments.contains(&"-K".to_string()));
    }

    #[test]
    fn loose_floppies_use_preset_first_drive_and_swapper() {
        let mut plan = plan(
            MachineProfile::A500.machine(),
            floppies(
                &["/stick/Games/Lotus/Disk1.adf"],
                &[
                    "/stick/Games/Lotus/Disk1.adf",
                    "/stick/Games/Lotus/Disk2.adf",
                ],
            ),
        );
        plan.amiga_drawer = Some(PathBuf::from("/opt/arl/amiga/ARL"));
        assert_eq!(
            arguments(&plan),
            [
                "--apply-preset",
                "a500:0:0",
                "-r",
                ROM,
                "-0",
                "/stick/Games/Lotus/Disk1.adf",
                "-diskswapper=/stick/Games/Lotus/Disk1.adf,/stick/Games/Lotus/Disk2.adf",
                "-s",
                "filesystem2=ro,ARL:ARL:/opt/arl/amiga/ARL,-128",
                "-s",
                "joyport0=mouse",
                "-s",
                "joyport1=joy0",
                "-G",
            ]
        );
    }

    #[test]
    fn further_drives_are_enabled_when_the_plan_uses_them() {
        let plan = plan(
            MachineProfile::A500.machine(),
            floppies(&["/g/Disk1.adf", "/g/Disk2.adf", "/g/Disk3.adf"], &[]),
        );
        assert_eq!(
            arguments(&plan),
            [
                "--apply-preset",
                "a500:0:0",
                "-r",
                ROM,
                "-0",
                "/g/Disk1.adf",
                "-1",
                "/g/Disk2.adf",
                "-2",
                "/g/Disk3.adf",
                "-s",
                "floppy1type=0",
                "-s",
                "floppy2type=0",
                "-s",
                "joyport0=mouse",
                "-s",
                "joyport1=joy0",
                "-G",
            ]
        );
    }

    #[test]
    fn floppies_inside_one_archive_keep_member_paths() {
        let plan = plan(
            MachineProfile::A500.machine(),
            floppies(
                &["/stick/Games/Speedball 2.zip/Disk1.adf"],
                &[
                    "/stick/Games/Speedball 2.zip/Disk1.adf",
                    "/stick/Games/Speedball 2.zip/Disk2.adf",
                ],
            ),
        );
        let arguments = arguments(&plan);
        assert_eq!(
            arguments[4..6],
            ["-0", "/stick/Games/Speedball 2.zip/Disk1.adf"]
        );
        assert_eq!(
            arguments[6],
            "-diskswapper=/stick/Games/Speedball 2.zip/Disk1.adf,/stick/Games/Speedball 2.zip/Disk2.adf"
        );
    }

    #[test]
    fn extracted_floppies_are_given_like_loose_ones_and_commas_are_quoted() {
        let plan = plan(
            MachineProfile::A500.machine(),
            floppies(
                &["/data/cache/extract/7/Disk1.adf"],
                &[
                    "/data/cache/extract/7/Disk1.adf",
                    "/data/cache/extract/7/Disk 2, Save.adf",
                ],
            ),
        );
        let arguments = arguments(&plan);
        assert_eq!(
            arguments[..6],
            [
                "--apply-preset",
                "a500:0:0",
                "-r",
                ROM,
                "-0",
                "/data/cache/extract/7/Disk1.adf"
            ]
        );
        assert_eq!(
            arguments[6],
            "-diskswapper=/data/cache/extract/7/Disk1.adf,\"/data/cache/extract/7/Disk 2, Save.adf\""
        );
    }

    #[test]
    fn cd32_disc_is_autoloaded_with_both_roms_and_the_pad() {
        let mut plan = plan(
            MachineProfile::Cd32.machine(),
            LaunchMedia::Cd {
                image: PathBuf::from("/stick/CD32/Banshee.cue"),
                system: AmigaModel::Cd32,
            },
        );
        plan.roms.push(PathBuf::from("/stick/Kickstarts/ext.rom"));
        assert_eq!(
            arguments(&plan),
            [
                "--autoload",
                "/stick/CD32/Banshee.cue",
                "-r",
                ROM,
                "-K",
                "/stick/Kickstarts/ext.rom",
                "-s",
                "joyport0=mouse",
                "-s",
                "joyport1=joy0",
                "-s",
                "joyport1mode=cd32joy",
                "-G",
            ]
        );
    }

    #[test]
    fn cdtv_disc_uses_the_cdtv_preset_and_cd_image() {
        let mut plan = plan(
            MachineProfile::Cdtv.machine(),
            LaunchMedia::Cd {
                image: PathBuf::from("/data/cache/extract/9/Psycho Killer.iso"),
                system: AmigaModel::Cdtv,
            },
        );
        plan.roms
            .push(PathBuf::from("/stick/Kickstarts/cdtv-ext.rom"));
        assert_eq!(
            arguments(&plan)[..8],
            [
                "--apply-preset",
                "cdtv:0:0",
                "-r",
                ROM,
                "-K",
                "/stick/Kickstarts/cdtv-ext.rom",
                "--cdimage",
                "/data/cache/extract/9/Psycho Killer.iso",
            ]
        );
    }

    #[test]
    fn cd_path_with_a_comma_names_its_type() {
        let plan = plan(
            MachineProfile::Cdtv.machine(),
            LaunchMedia::Cd {
                image: PathBuf::from("/stick/CDTV/Fred, the Fish.iso"),
                system: AmigaModel::Cdtv,
            },
        );
        assert!(arguments(&plan).contains(&"/stick/CDTV/Fred, the Fish.iso,image".to_string()));
    }

    #[test]
    fn hard_file_uses_preset_and_dh0() {
        let mut plan = plan(
            MachineProfile::A1200.machine(),
            LaunchMedia::HardFile(PathBuf::from("/stick/HD/Workbench.hdf")),
        );
        plan.amiga_drawer = Some(PathBuf::from("/opt/arl/amiga/ARL"));
        assert_eq!(
            arguments(&plan),
            [
                "--apply-preset",
                "a1200:0:0",
                "-r",
                ROM,
                "-W",
                "DH0:/stick/HD/Workbench.hdf",
                "-s",
                "filesystem2=ro,ARL:ARL:/opt/arl/amiga/ARL,-128",
                "-s",
                "joyport0=mouse",
                "-s",
                "joyport1=joy0",
                "-G",
            ]
        );
    }

    #[test]
    fn machine_differences_and_overrides_follow_the_media_and_precede_g() {
        let machine = Machine {
            cpu: Cpu::M68020,
            speed: CpuSpeed::Fastest,
            jit: true,
            chip_kb: 1024,
            slow_kb: 0,
            fast_mb: 8,
            video: VideoStandard::Ntsc,
            fast_floppy: true,
            port0: PortDevice::Joystick,
            port1: PortDevice::Cd32Pad,
            compatibility: 1,
            ..MachineProfile::A500.machine()
        };
        let mut plan = plan(machine, floppies(&["/g/Disk1.adf"], &[]));
        plan.overrides = vec![
            ("sound_filter".to_string(), "emulated".to_string()),
            ("ntsc".to_string(), "false".to_string()),
        ];
        let mut command = AmiberryCommand::new(&plan);
        command.add_setting("amiberry.gfx_auto_crop", "true");
        let arguments: Vec<String> = command
            .arguments()
            .into_iter()
            .map(|argument| argument.into_string().unwrap())
            .collect();
        assert_eq!(
            arguments[..6],
            [
                "--apply-preset",
                "a500:0:1",
                "-r",
                ROM,
                "-0",
                "/g/Disk1.adf"
            ]
        );
        let settings: Vec<&str> = arguments[6..arguments.len() - 1]
            .chunks(2)
            .map(|pair| {
                assert_eq!(pair[0], "-s");
                pair[1].as_str()
            })
            .collect();
        assert_eq!(
            settings,
            [
                "cpu_model=68020",
                "cpu_speed=max",
                "cachesize=16384",
                "chipmem_size=2",
                "bogomem_size=0",
                "fastmem_size=8",
                "ntsc=true",
                "floppy_speed=0",
                "joyport0=joy1",
                "joyport1=joy0",
                "joyport1mode=cd32joy",
                // The plan's overrides come after the machine, so they win.
                "sound_filter=emulated",
                "ntsc=false",
                "amiberry.gfx_auto_crop=true",
            ]
        );
        assert_eq!(arguments.last().unwrap(), "-G");
    }

    #[test]
    fn whdload_gets_only_what_differs_from_its_machine() {
        let machine = Machine {
            video: VideoStandard::Ntsc,
            port0: PortDevice::Joystick,
            ..MachineProfile::A1200.machine()
        };
        let plan = plan(machine, LaunchMedia::Whdload(PathBuf::from("/g/Game.lha")));
        assert_eq!(
            arguments(&plan),
            [
                "--autoload",
                "/g/Game.lha",
                "-r",
                ROM,
                "-s",
                "ntsc=true",
                "-s",
                "joyport0=joy1",
                "-G"
            ]
        );
    }

    #[test]
    fn preset_follows_the_profile_and_its_compatibility_range() {
        // An A1200 is always the A1200 preset; a faster one is that preset with its differences.
        let fast = plan(
            MachineProfile::A1200Fast.machine(),
            LaunchMedia::HardFile(PathBuf::from("/g/a.hdf")),
        );
        let arguments_fast = arguments(&fast);
        assert_eq!(arguments_fast[..2], ["--apply-preset", "a1200:0:4"]);
        for setting in ["cpu_speed=max", "cachesize=16384", "fastmem_size=4"] {
            assert!(arguments_fast.contains(&setting.to_string()), "{setting}");
        }
        // An A4000 is the fast A1200 preset.
        let a4000 = Machine {
            model: AmigaModel::A4000,
            ..MachineProfile::A1200Fast.machine()
        };
        let a4000 = plan(a4000, LaunchMedia::HardFile(PathBuf::from("/g/a.hdf")));
        let arguments_a4000 = arguments(&a4000);
        assert_eq!(arguments_a4000[..2], ["--apply-preset", "a1200:1:4"]);
        assert!(!arguments_a4000.contains(&"cachesize=16384".to_string()));
        let too_high = Machine {
            compatibility: 4,
            ..MachineProfile::A600.machine()
        };
        let a600 = plan(too_high, LaunchMedia::HardFile(PathBuf::from("/g/a.hdf")));
        assert_eq!(arguments(&a600)[..2], ["--apply-preset", "a600:0:3"]);
        // ECS on an A500 is the A500+ preset; its other values are the preset's.
        let ecs = Machine {
            chipset: Chipset::Ecs,
            ..MachineProfile::A500.machine()
        };
        let a500plus = plan(ecs, floppies(&["/g/d.adf"], &[]));
        let arguments = arguments(&a500plus);
        assert_eq!(arguments[..2], ["--apply-preset", "a500plus:0:0"]);
        assert!(arguments.contains(&"chipmem_size=1".to_string()));
    }

    #[test]
    fn desktop_keeps_its_shortcuts_and_a_kiosk_grabs_the_keyboard() {
        let mut plan = plan(
            MachineProfile::A1200.machine(),
            LaunchMedia::Whdload(PathBuf::from("/g/Game.lha")),
        );
        plan.overrides = vec![("amiberry.alt_tab_release".to_string(), "false".to_string())];
        for screen in [GameScreen::Window, GameScreen::FullScreen] {
            plan.screen = screen;
            let arguments = arguments(&plan);
            let position = |text: &str| arguments.iter().position(|argument| argument == text);
            let release = position("amiberry.alt_tab_release=true").expect("desktop");
            // Before the overrides, so the user's own setting wins.
            assert!(release < position("amiberry.alt_tab_release=false").unwrap());
        }
        plan.screen = GameScreen::Kiosk;
        assert!(!arguments(&plan).contains(&"amiberry.alt_tab_release=true".to_string()));
    }

    #[test]
    fn amiberry_command_starts_with_its_configuration() {
        let amiberry = Amiberry::new(
            PathBuf::from("/usr/bin/amiberry"),
            PathBuf::from("/data/amiberry"),
        );
        let plan = plan(
            MachineProfile::A500.machine(),
            floppies(&["/g/Disk1.adf"], &[]),
        );
        let command = amiberry.command(&plan);
        assert_eq!(command.program, PathBuf::from("/usr/bin/amiberry"));
        let expected: Vec<OsString> = [
            "-o",
            "amiberry_config=/data/amiberry/amiberry.conf",
            "--log",
            "--rescan-roms",
        ]
        .into_iter()
        .map(OsString::from)
        .chain(AmiberryCommand::new(&plan).arguments())
        .collect();
        assert_eq!(command.arguments, expected);
    }
}
