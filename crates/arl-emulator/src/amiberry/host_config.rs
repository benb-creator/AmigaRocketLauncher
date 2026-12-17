//! `HostConfig`: ARL's own `amiberry.conf` and environment.

use std::ffi::OsString;
use std::fmt::Write;
use std::path::{Path, PathBuf};

use crate::{CommandLine, ControllerFiles, GameScreen, LaunchPlan};

/// ARL's Amiberry home (`<data>/amiberry`) with the host configuration and environment of each run, so
/// that the user's own Amiberry setup stays untouched.
///
/// The configuration is written before every run: Amiberry rewrites it on exit, and the ROM and save
/// folders change with each game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostConfig {
    home: PathBuf,
}

impl HostConfig {
    /// Opens Amiberry's menu, which has Quit; the default of Amiberry, set so that the hint stays true.
    pub const MENU_KEY: &'static str = "F12";
    /// Quits Amiberry; it has none by default. The Amiga keyboard has no F11, so no game needs it.
    pub const QUIT_KEY: &'static str = "F11";

    pub fn new(home: PathBuf) -> HostConfig {
        HostConfig { home }
    }

    /// Amiberry's WHDLoad boot folder: WHDLoad itself, `host-quit`, the game database, Kickstart links.
    pub fn whdboot(&self) -> PathBuf {
        self.home.join("whdboot")
    }

    /// Amiberry's controller files (`<pad name>.controller`).
    pub fn controllers(&self) -> PathBuf {
        self.home.join("controllers")
    }

    /// `XDG_CONFIG_HOME` and `XDG_DATA_HOME` of every run. Amiberry keeps `amiberry.ini`, with its
    /// list of the ROMs it found, in `<it>/amiberry` and makes its folders for rips, input
    /// recordings and videos there; without our own, a start would replace the list of the user's
    /// Amiberry and make folders in the user's `~/.local/share/amiberry`.
    fn settings(&self) -> PathBuf {
        self.home.join("settings")
    }

    /// The content of `amiberry.conf` for a game start, or for a run without a game (`plan` is `None`).
    pub fn text(&self, plan: Option<&LaunchPlan>) -> String {
        // 0: a resizable window of Amiberry's default size (720 x 568, twice a PAL low-resolution
        // picture); 2: full screen in the desktop's mode.
        let fullscreen = match plan.map(|plan| plan.screen) {
            Some(GameScreen::Window) => 0,
            _ => 2,
        };
        let mut text = format!(
            "update_check=0\n\
             default_open_gui_key={}\n\
             default_quit_key={}\n\
             default_fullscreen_mode={fullscreen}\n\
             default_whd_quit_on_exit=yes\n\
             default_whd_showsplash=no\n",
            HostConfig::MENU_KEY,
            HostConfig::QUIT_KEY
        );
        let mut paths = vec![
            ("whdboot_path", self.whdboot()),
            ("controllers_path", self.controllers()),
        ];
        if let Some(plan) = plan {
            let saves = &plan.saves;
            paths.extend([
                ("rom_path", plan.rom_folder.clone()),
                ("config_path", saves.configs.clone()),
                ("savestate_dir", saves.states.clone()),
                ("screenshot_dir", saves.screenshots.clone()),
                ("saveimage_dir", saves.disks.clone()),
                // The CD32 and CDTV memory are one file per machine (`cd32.nvr`, `cdtv.nvr`).
                ("nvram_dir", saves.disks.clone()),
            ]);
        }
        for (key, path) in paths {
            let _ = writeln!(text, "{key}={}", path.display());
        }
        text
    }

    /// The environment of every run. `AMIBERRY_DATA_DIR` stays unset: it is Amiberry's own bundled
    /// data (floppy sounds), and a folder of ours would hide it. Amiberry reads the XDG folders only
    /// on Linux; on Windows and macOS its folders are below `AMIBERRY_HOME_DIR`.
    pub fn environment(&self, plan: Option<&LaunchPlan>) -> Vec<(String, OsString)> {
        let mut environment = vec![
            (
                "AMIBERRY_HOME_DIR".to_string(),
                self.home.clone().into_os_string(),
            ),
            (
                "AMIBERRY_CONFIG_DIR".to_string(),
                self.home.join("conf").into_os_string(),
            ),
        ];
        if cfg!(not(any(windows, target_os = "macos"))) {
            for name in ["XDG_CONFIG_HOME", "XDG_DATA_HOME"] {
                environment.push((name.to_string(), self.settings().into_os_string()));
            }
        }
        if let Some(plan) = plan {
            environment.push((
                "WHDBOOT_SAVE_DATA".to_string(),
                plan.saves.whdload.clone().into_os_string(),
            ));
        }
        environment
    }

    /// `program -o amiberry_config=<ours> --log <arguments>` with the environment, and the folders and
    /// the files to create before the start: the configuration, and for a game the controller files of the
    /// plan's pads. A game start and a run without a game use different configuration files, so a WHDLoad
    /// fetch that ends during a game start cannot replace the game's.
    ///
    /// A game start adds `--rescan-roms`: Amiberry scans `rom_path` only when its ROM list is missing,
    /// and the ROM folder changes with each start. WHDBooter takes the machine's Kickstart and the
    /// ones it links for WHDLoad from that list.
    pub fn command(
        &self,
        program: &Path,
        plan: Option<&LaunchPlan>,
        arguments: Vec<OsString>,
    ) -> CommandLine {
        let file = self.home.join(if plan.is_some() {
            "amiberry.conf"
        } else {
            "whdboot.conf"
        });
        let mut config = OsString::from("amiberry_config=");
        config.push(&file);
        let mut folders = vec![self.whdboot(), self.settings()];
        if let Some(plan) = plan {
            let saves = &plan.saves;
            // WHDBooter mounts the save folder only if it exists; WHDLoad saves to `Savegames` in it.
            folders.extend([
                saves.whdload.join("Savegames"),
                saves.states.clone(),
                saves.screenshots.clone(),
                saves.configs.clone(),
                saves.disks.clone(),
            ]);
        }
        let rescan = plan.map(|_| OsString::from("--rescan-roms"));
        let controllers = plan.map(|plan| ControllerFiles::new(self.controllers()).files(plan));
        CommandLine {
            program: program.to_path_buf(),
            arguments: [OsString::from("-o"), config, OsString::from("--log")]
                .into_iter()
                .chain(rescan)
                .chain(arguments)
                .collect(),
            environment: self.environment(plan),
            folders,
            files: [(file, self.text(plan))]
                .into_iter()
                .chain(controllers.into_iter().flatten())
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use arl_model::MachineProfile;

    use super::*;
    use crate::LaunchMedia;

    fn plan() -> LaunchPlan {
        crate::sample::plan(
            MachineProfile::A1200.machine(),
            LaunchMedia::Whdload(PathBuf::from("/stick/Games/Turrican.lha")),
        )
    }

    fn lines(text: &str) -> Vec<&str> {
        text.lines().collect()
    }

    #[test]
    fn game_configuration_sets_quit_keys_and_the_game_folders() {
        let host = HostConfig::new(PathBuf::from("/data/amiberry"));
        let plan = plan();
        let text = host.text(Some(&plan));
        let lines = lines(&text);
        for line in [
            "update_check=0",
            "default_open_gui_key=F12",
            "default_quit_key=F11",
            "default_fullscreen_mode=2",
            "default_whd_quit_on_exit=yes",
            "default_whd_showsplash=no",
            "whdboot_path=/data/amiberry/whdboot",
            "controllers_path=/data/amiberry/controllers",
            "rom_path=/stick/Kickstarts",
            "config_path=/stick/.arl/emulator/conf",
            "savestate_dir=/stick/.arl/saves/states",
            "screenshot_dir=/stick/.arl/saves/screenshots",
            "saveimage_dir=/stick/.arl/saves/disks",
            "nvram_dir=/stick/.arl/saves/disks",
        ] {
            assert!(lines.contains(&line), "missing {line}");
        }
        let environment = host.environment(Some(&plan));
        assert!(environment.contains(&(
            "WHDBOOT_SAVE_DATA".to_string(),
            "/stick/.arl/saves/whdload".into()
        )));
        // Amiberry's own folders stay in ARL's.
        #[cfg(target_os = "linux")]
        for name in ["XDG_CONFIG_HOME", "XDG_DATA_HOME"] {
            assert!(environment.contains(&(name.to_string(), "/data/amiberry/settings".into())));
        }
    }

    #[test]
    fn desktop_window_starts_the_game_in_a_window() {
        let host = HostConfig::new(PathBuf::from("/data/amiberry"));
        let mut plan = plan();
        for (screen, line) in [
            (GameScreen::Window, "default_fullscreen_mode=0"),
            (GameScreen::FullScreen, "default_fullscreen_mode=2"),
            (GameScreen::Kiosk, "default_fullscreen_mode=2"),
        ] {
            plan.screen = screen;
            assert!(lines(&host.text(Some(&plan))).contains(&line), "{screen:?}");
        }
    }

    #[test]
    fn run_without_game_has_no_game_folders() {
        let host = HostConfig::new(PathBuf::from("/data/amiberry"));
        let text = host.text(None);
        assert!(lines(&text).contains(&"whdboot_path=/data/amiberry/whdboot"));
        assert!(!text.contains("rom_path") && !text.contains("savestate_dir"));
        let environment = host.environment(None);
        assert!(environment.contains(&("AMIBERRY_HOME_DIR".to_string(), "/data/amiberry".into())));
        assert!(
            environment
                .iter()
                .all(|(name, _)| name != "WHDBOOT_SAVE_DATA")
        );
    }

    #[test]
    fn command_names_its_own_configuration_first() {
        let host = HostConfig::new(PathBuf::from("/data/amiberry"));
        let plan = plan();
        let game = host.command(
            Path::new("/usr/bin/amiberry"),
            Some(&plan),
            vec!["-G".into()],
        );
        assert_eq!(
            game.arguments,
            [
                "-o",
                "amiberry_config=/data/amiberry/amiberry.conf",
                "--log",
                "--rescan-roms",
                "-G"
            ]
            .map(OsString::from)
            .to_vec()
        );
        assert_eq!(
            game.files[0],
            (
                PathBuf::from("/data/amiberry/amiberry.conf"),
                host.text(Some(&plan))
            )
        );
        assert_eq!(
            game.files[1..],
            ControllerFiles::new(host.controllers()).files(&plan)
        );
        assert_eq!(game.files.len(), 2);
        assert!(
            game.folders
                .contains(&PathBuf::from("/stick/.arl/saves/whdload/Savegames"))
        );

        let fetch = host.command(
            Path::new("/usr/bin/amiberry"),
            None,
            vec!["--download-whdboot".into()],
        );
        assert_eq!(
            fetch.arguments,
            [
                "-o",
                "amiberry_config=/data/amiberry/whdboot.conf",
                "--log",
                "--download-whdboot"
            ]
            .map(OsString::from)
            .to_vec()
        );
        assert_eq!(
            fetch.folders,
            ["/data/amiberry/whdboot", "/data/amiberry/settings"].map(PathBuf::from)
        );
        assert_eq!(fetch.files.len(), 1);
    }
}
