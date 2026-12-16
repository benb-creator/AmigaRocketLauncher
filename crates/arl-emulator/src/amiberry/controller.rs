//! `ControllerFiles`: Amiberry's controller files, so that HOME + MENU quits and HOME + R inserts the next disk on
//! every pad, and the game's pad mapping from its metadata.

use std::fmt::Write;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use arl_model::{ControlDevice, PadButton, PortDevice};

use crate::{LaunchMedia, LaunchPlan};

/// Amiberry's controller folder in ARL's Amiberry home (`HostConfig::controllers`): a file
/// `<pad name>.controller` per pad, and the SDL mappings that give the pads their names there.
///
/// Amiberry has no chords of its own. A pad's file names a hotkey button and the events of the other buttons,
/// pressed alone and while the hotkey is held; the hotkey itself reaches no game. ARL's hotkey is HOME (Start),
/// so HOME + MENU quits and HOME + R inserts the next disk. What Amiberry gives Start by default (the pause key
/// P, or Play on a CD32 pad) moves to MENU.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ControllerFiles {
    folder: PathBuf,
}

impl ControllerFiles {
    /// Quits the game; the launcher's hints show the same buttons.
    pub const QUIT_CHORD: (PadButton, PadButton) = (PadButton::Start, PadButton::Back);
    /// Inserts the next disk of the disk swapper into DF0.
    pub const DISK_CHORD: (PadButton, PadButton) = (PadButton::Start, PadButton::RightShoulder);

    pub fn new(folder: PathBuf) -> ControllerFiles {
        ControllerFiles { folder }
    }

    /// The controller file of each of the plan's pads, to write before the start (`CommandLine::files`). Of the
    /// game's controls, pad buttons with an event of Amiberry are its pad mapping (WHDLoad's database writes
    /// them so).
    pub fn files(&self, plan: &LaunchPlan) -> Vec<(PathBuf, String)> {
        // 0 is the event Amiberry gives a button by default.
        let named = |name| event(name).unwrap_or_default();
        let (home, menu) = Self::QUIT_CHORD;
        let mut none = [0; BUTTONS.len()];
        let mut hotkey = [0; BUTTONS.len()];
        let mut axes = [0; AXES.len()];
        hotkey[index(menu)] = named("Quit emulator");
        if let LaunchMedia::Floppies { drives, swapper } = &plan.media
            && swapper.len() > drives.len()
        {
            hotkey[index(Self::DISK_CHORD.1)] = named("Insert next Disk Swapper slot in DF0:");
        }
        // The game's mapping goes to the layer without hotkey; the hotkey's layer is ARL's. HOME reaches no
        // game, so what the game gives it goes to MENU, unless the game maps MENU too. A game's mapping is one
        // per port in the database; the first one of a button counts.
        let mut moved = 0;
        for line in plan
            .controls
            .iter()
            .filter(|line| line.device == ControlDevice::Joystick)
        {
            let event = named(&line.action);
            let input = line.input.as_str();
            let slot = if input == sdl_name(home) {
                &mut moved
            } else if let Some(button) = BUTTONS.iter().position(|name| *name == input) {
                &mut none[button]
            } else if let Some(axis) = AXES.iter().position(|name| *name == input) {
                &mut axes[axis]
            } else {
                continue;
            };
            if *slot == 0 {
                *slot = event;
            }
        }
        let menu = &mut none[index(menu)];
        if *menu == 0 {
            *menu = match (moved, plan.machine.port1) {
                (0, PortDevice::Cd32Pad) => named("Joy2 CD32 Play"),
                (0, _) => named("P"),
                (moved, _) => moved,
            };
        }

        let numbers = |values: &[i32]| {
            values
                .iter()
                .map(i32::to_string)
                .collect::<Vec<_>>()
                .join(" ")
        };
        let mut text = String::from("# Amiga Rocket Launcher writes this file before each game.\n");
        let _ = write!(
            text,
            "hotkey_button={}\n\
             quit_button=-1\n\
             reset_button=-1\n\
             menu_button=-1\n\
             amiberry_custom_none={}\n\
             amiberry_custom_hotkey={}\n\
             amiberry_custom_axis_none={}\n\
             amiberry_custom_axis_hotkey={}\n",
            index(home),
            numbers(&none),
            numbers(&hotkey),
            numbers(&axes),
            numbers(&[0; AXES.len()]),
        );
        plan.pads
            .iter()
            // Amiberry looks for `<controllers>/<name>.controller`; a name with a separator is no file name there.
            .filter(|pad| !pad.is_empty() && !pad.contains(['/', '\\', '\0']))
            .map(|pad| (self.folder.join(format!("{pad}.controller")), text.clone()))
            .collect()
    }

    /// Gives Amiberry ARL's gamepad mappings, `bundled` (SDL's database and the like, in order) and `user` (the
    /// user's, which wins), so that a pad has the same name in a game as in ARL, which finds its controller file,
    /// and the same buttons. Amiberry reads its `gamecontrollerdb.txt` and then `gamecontrollerdb_user.txt` from
    /// this folder; without a user file ARL leaves an empty one, so Amiberry maps exactly the pads ARL maps.
    pub fn set_mappings(&self, bundled: &[PathBuf], user: &Path) -> io::Result<()> {
        let with_path = |path: &Path, error: io::Error| {
            io::Error::new(error.kind(), format!("{}: {error}", path.display()))
        };
        fs::create_dir_all(&self.folder).map_err(|error| with_path(&self.folder, error))?;
        let mut database = Vec::new();
        for file in bundled {
            database.extend(fs::read(file).map_err(|error| with_path(file, error))?);
            database.push(b'\n');
        }
        let target = self.folder.join("gamecontrollerdb.txt");
        fs::write(&target, database).map_err(|error| with_path(&target, error))?;
        let text = match fs::read(user) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(with_path(user, error)),
        };
        let target = self.folder.join("gamecontrollerdb_user.txt");
        fs::write(&target, text).map_err(|error| with_path(&target, error))
    }
}

/// SDL's gamepad buttons in its order, by the names of its mapping strings; Amiberry's arrays follow it.
const BUTTONS: [&str; 26] = [
    "a",
    "b",
    "x",
    "y",
    "back",
    "guide",
    "start",
    "leftstick",
    "rightstick",
    "leftshoulder",
    "rightshoulder",
    "dpup",
    "dpdown",
    "dpleft",
    "dpright",
    "misc1",
    "paddle1",
    "paddle2",
    "paddle3",
    "paddle4",
    "touchpad",
    "misc2",
    "misc3",
    "misc4",
    "misc5",
    "misc6",
];

/// SDL's gamepad axes in its order.
const AXES: [&str; 6] = [
    "leftx",
    "lefty",
    "rightx",
    "righty",
    "lefttrigger",
    "righttrigger",
];

/// SDL's name of a button; the triggers are axes there.
fn sdl_name(button: PadButton) -> &'static str {
    match button {
        PadButton::South => "a",
        PadButton::East => "b",
        PadButton::West => "x",
        PadButton::North => "y",
        PadButton::Back => "back",
        PadButton::Guide => "guide",
        PadButton::Start => "start",
        PadButton::LeftStick => "leftstick",
        PadButton::RightStick => "rightstick",
        PadButton::LeftShoulder => "leftshoulder",
        PadButton::RightShoulder => "rightshoulder",
        PadButton::LeftTrigger => "lefttrigger",
        PadButton::RightTrigger => "righttrigger",
        PadButton::DpadUp => "dpup",
        PadButton::DpadDown => "dpdown",
        PadButton::DpadLeft => "dpleft",
        PadButton::DpadRight => "dpright",
        PadButton::Misc => "misc1",
    }
}

/// The place of a chord's button in Amiberry's button arrays.
fn index(button: PadButton) -> usize {
    let name = sdl_name(button);
    BUTTONS
        .iter()
        .position(|candidate| *candidate == name)
        .expect("chords use buttons, not triggers")
}

/// The number of an event by its name, as WHDLoad's database writes it ("Joy2 Up", "Space", "P"). Amiberry
/// compares names with case; the database also has "Esc" for "ESC".
fn event(name: &str) -> Option<i32> {
    let name = name.trim();
    EVENTS.lines().find_map(|line| {
        let (number, event) = line.split_once(' ')?;
        event
            .eq_ignore_ascii_case(name)
            .then(|| number.parse().ok())
            .flatten()
    })
}

/// The input events a custom control of Amiberry can give (`remap_event_list` in `amiberry_input.cpp`): the
/// number a controller file holds, and the name. The numbers are the places in `inputevents.def`, the same in
/// Amiberry 8.3 to 8.5 and its main line since (new events are added at the end).
const EVENTS: &str = "\
62 Joy2 Up
63 Joy2 Down
60 Joy2 Left
61 Joy2 Right
54 Joy2 Horizontal
55 Joy2 Vertical
56 Joy2 Horizontal (Analog)
57 Joy2 Vertical (Analog)
386 Joy2 Autofire/Mouse2 Left Button
68 Joy2 Fire/Mouse2 Left Button
69 Joy2 2nd Button/Mouse2 Right Button
70 Joy2 3rd Button/Mouse2 Middle Button
76 Joy2 CD32 Red
77 Joy2 CD32 Blue
74 Joy2 CD32 Green
75 Joy2 CD32 Yellow
72 Joy2 CD32 RWD
73 Joy2 CD32 FFW
71 Joy2 CD32 Play
49 Mouse2 Up
50 Mouse2 Down
51 Mouse2 Left
52 Mouse2 Right
45 Mouse2 Horizontal
46 Mouse2 Vertical
27 Joy1 Up
28 Joy1 Down
25 Joy1 Left
26 Joy1 Right
19 Joy1 Horizontal
20 Joy1 Vertical
21 Joy1 Horizontal (Analog)
22 Joy1 Vertical (Analog)
385 Joy1 Autofire/Mouse1 Left Button
33 Joy1 Fire/Mouse1 Left Button
34 Joy1 2nd Button/Mouse1 Right Button
35 Joy1 3rd Button/Mouse1 Middle Button
41 Joy1 CD32 Red
42 Joy1 CD32 Blue
39 Joy1 CD32 Green
40 Joy1 CD32 Yellow
37 Joy1 CD32 RWD
38 Joy1 CD32 FFW
36 Joy1 CD32 Play
7 Mouse1 Up
8 Mouse1 Down
9 Mouse1 Left
10 Mouse1 Right
3 Mouse1 Horizontal
4 Mouse1 Vertical
102 Parallel Joy1 Up
103 Parallel Joy1 Down
100 Parallel Joy1 Left
101 Parallel Joy1 Right
98 Parallel Joy1 Horizontal
99 Parallel Joy1 Vertical
387 Parallel Joy1 Autofire Button
108 Parallel Joy1 Fire Button
109 Parallel Joy1 Spare/2nd Button
115 Parallel Joy2 Up
116 Parallel Joy2 Down
113 Parallel Joy2 Left
114 Parallel Joy2 Right
111 Parallel Joy2 Horizontal
112 Parallel Joy2 Vertical
388 Parallel Joy2 Autofire Button
121 Parallel Joy2 Fire Button
122 Parallel Joy2 Spare/2nd Button
133 Qualifier Special (END)
140 F1
141 F2
142 F3
143 F4
144 F5
145 F6
146 F7
147 F8
148 F9
149 F10
150 ESC
151 Tab
152 CTRL
153 Caps Lock
154 Left Shift
155 Left Alt
156 Left Amiga
157 Right Amiga
158 Right Alt
159 Right Shift
161 Cursor Up
162 Cursor Down
163 Cursor Left
164 Cursor Right
160 Space
165 Help
166 Del
167 Backspace
168 Return
169 A
170 B
171 C
172 D
173 E
174 F
175 G
176 H
177 I
178 J
179 K
180 L
181 M
182 N
183 O
184 P
185 Q
186 R
187 S
188 T
189 U
190 V
191 W
192 X
193 Y
194 Z
195 Numpad Enter
196 Numpad 0
197 Numpad 1
198 Numpad 2
199 Numpad 3
200 Numpad 4
201 Numpad 5
202 Numpad 6
203 Numpad 7
204 Numpad 8
205 Numpad 9
206 Numpad Period
207 Numpad Plus
208 Numpad Minus
209 Numpad Multiply
210 Numpad Divide
211 Numpad Left Parenthesis
212 Numpad Right Parenthesis
213 Back Quote
214 1
215 2
216 3
217 4
218 5
219 6
220 7
221 8
222 9
223 0
224 Minus
225 Equals
226 Backslash
228 Left Bracket
229 Right Bracket
230 Semicolon
231 Single Quote
232 Comma
233 Period
234 Slash
235 Mouse Wheel Down
236 Mouse Wheel Up
273 Enter GUI
303 Quit emulator
289 Pause emulation
304 Reset emulation
305 Hard reset emulation
278 Activate Cartridge
308 Quick save state
309 Quick restore state
310 Save state
311 Restore state
300 Decrease master volume level
301 Increase master volume level
302 Mute/unmute master volume
314 Toggle window/full-window
316 Toggle between mouse grabbed and un-grabbed
317 Decrease emulation speed
318 Increase emulation speed
320 Swap joystick ports
321 Paste from host clipboard
274 Screenshot (file)
394 Insert next Disk Swapper slot in DF0:
395 Insert previous Disk Swapper slot in DF0:
322 Next slot in Disk Swapper
323 Previous slot in Disk Swapper
324 Insert disk in current Disk Swapper slot in DF0:
325 Insert disk in current Disk Swapper slot in DF1:
326 Insert disk in current Disk Swapper slot in DF2:
327 Insert disk in current Disk Swapper slot in DF3:
378 Mouse Toggle P0 (First Axis)
379 Mouse Toggle P0 (Second Axis)
380 Mouse Toggle P1 (First Axis)
381 Mouse Toggle P1 (Second Axis)
383 Mouse Speed Down
382 Mouse Speed Up
390 Shutdown System
291 Warp mode
391 Toggle JIT
392 Toggle JIT FPU
393 Auto Crop
377 On-screen keyboard
";

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use arl_model::{ControlLine, MachineProfile};

    use super::*;

    fn floppies(disks: usize, drives: usize) -> LaunchMedia {
        let disk = |n| PathBuf::from(format!("/stick/Game/Disk{n}.adf"));
        LaunchMedia::Floppies {
            drives: (1..=drives).map(disk).collect(),
            swapper: (1..=disks).map(disk).collect(),
        }
    }

    fn plan(media: LaunchMedia) -> LaunchPlan {
        crate::sample::plan(MachineProfile::A500.machine(), media)
    }

    fn line(input: &str, action: &str) -> ControlLine {
        ControlLine {
            device: ControlDevice::Joystick,
            input: input.to_string(),
            action: action.to_string(),
        }
    }

    /// The file of the plan's pad as Amiberry reads it: key, then the numbers.
    fn read(plan: &LaunchPlan, controls: &[ControlLine]) -> HashMap<String, Vec<i32>> {
        let plan = LaunchPlan {
            controls: controls.to_vec(),
            ..plan.clone()
        };
        let files = ControllerFiles::new(PathBuf::from("/data/amiberry/controllers")).files(&plan);
        assert_eq!(files.len(), 1);
        files[0]
            .1
            .lines()
            .filter_map(|line| line.split_once('='))
            .map(|(key, values)| {
                let numbers = values.split_whitespace().map(|n| n.parse().unwrap());
                (key.to_string(), numbers.collect())
            })
            .collect()
    }

    #[test]
    fn sample_pad_quits_with_home_and_menu_and_swaps_disks_with_home_and_r() {
        let files = ControllerFiles::new(PathBuf::from("/data/amiberry/controllers"))
            .files(&plan(floppies(3, 1)));
        assert_eq!(
            files[0].0,
            PathBuf::from("/data/amiberry/controllers/THEGamepad.controller")
        );
        let file = read(&plan(floppies(3, 1)), &[]);
        // SDL's Start, Back and right shoulder; Amiberry 8.5's events "Quit emulator", "Insert next Disk
        // Swapper slot in DF0:" and the key P.
        assert_eq!(file["hotkey_button"], [6]);
        assert_eq!(file["quit_button"], [-1]);
        let hotkey = &file["amiberry_custom_hotkey"];
        assert_eq!(hotkey.len(), 26);
        assert_eq!((hotkey[4], hotkey[10]), (303, 394));
        assert_eq!(hotkey.iter().filter(|event| **event != 0).count(), 2);
        let none = &file["amiberry_custom_none"];
        assert_eq!(none[4], 184);
        assert_eq!(none.iter().filter(|event| **event != 0).count(), 1);
        assert_eq!(file["amiberry_custom_axis_none"], [0; 6]);
        assert_eq!(file["amiberry_custom_axis_hotkey"], [0; 6]);
    }

    #[test]
    fn disk_chord_only_with_more_disks_than_drives() {
        for media in [
            floppies(2, 2),
            floppies(1, 1),
            LaunchMedia::Whdload(PathBuf::from("/stick/Game.lha")),
        ] {
            let file = read(&plan(media), &[]);
            assert_eq!(file["amiberry_custom_hotkey"][10], 0);
            assert_eq!(file["amiberry_custom_hotkey"][4], 303);
        }
    }

    #[test]
    fn menu_plays_on_a_cd32_pad() {
        let mut plan = plan(LaunchMedia::Cd {
            image: PathBuf::from("/stick/Game.cue"),
            system: arl_model::AmigaModel::Cd32,
        });
        plan.machine.port1 = PortDevice::Cd32Pad;
        assert_eq!(read(&plan, &[])["amiberry_custom_none"][4], 71);
    }

    #[test]
    fn game_mapping_from_metadata() {
        let controls = [
            line("b", "Joy2 Up"),
            line("b", "Space"),
            line("x", "Help"),
            line("start", "ESC"),
            line("lefttrigger", "Return"),
            line("hotkey+y", "Space"),
            line("y", "Teleport"),
            ControlLine {
                device: ControlDevice::Keyboard,
                input: "a".to_string(),
                action: "Space".to_string(),
            },
        ];
        let file = read(&plan(floppies(1, 1)), &controls);
        let none = &file["amiberry_custom_none"];
        assert_eq!(none[1], 62, "the first mapping of a button counts");
        assert_eq!(none[2], event("Help").unwrap());
        assert_eq!(none[4], 150, "Start's mapping goes to MENU");
        assert_eq!((none[0], none[3], none[6]), (0, 0, 0));
        assert_eq!(
            file["amiberry_custom_axis_none"][4],
            event("Return").unwrap()
        );
        assert_eq!(file["amiberry_custom_hotkey"][3], 0);

        // A game that maps MENU keeps it.
        let file = read(
            &plan(floppies(1, 1)),
            &[line("start", "ESC"), line("back", "F1")],
        );
        assert_eq!(file["amiberry_custom_none"][4], event("F1").unwrap());
    }

    #[test]
    fn names_that_are_no_file_names_get_no_file() {
        let plan = LaunchPlan {
            pads: ["", "Pad/2", "Xbox Series X Controller"]
                .map(String::from)
                .to_vec(),
            ..plan(floppies(1, 1))
        };
        let files = ControllerFiles::new(PathBuf::from("/c")).files(&plan);
        let paths: Vec<_> = files.into_iter().map(|(path, _)| path).collect();
        assert_eq!(
            paths,
            [PathBuf::from("/c/Xbox Series X Controller.controller")]
        );
    }

    #[test]
    fn chords_are_buttons_and_events_have_one_name() {
        let (home, menu) = ControllerFiles::QUIT_CHORD;
        assert_eq!(home, ControllerFiles::DISK_CHORD.0);
        assert_eq!(
            (
                index(home),
                index(menu),
                index(ControllerFiles::DISK_CHORD.1)
            ),
            (6, 4, 10)
        );
        assert_eq!(event(" esc "), Some(150));
        assert_eq!(event("Joy1 Fire/Mouse1 Left Button"), Some(33));
        let mut names: Vec<String> = EVENTS
            .lines()
            .map(|line| {
                let (number, name) = line.split_once(' ').unwrap();
                assert!(number.parse::<i32>().unwrap() > 0);
                name.to_ascii_lowercase()
            })
            .collect();
        let count = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), count);
    }

    #[test]
    fn mappings_are_arls_and_the_users() {
        let folder = std::env::temp_dir().join(format!("arl-controllers-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let bundled = [folder.join("gamecontrollerdb.txt"), folder.join("more.txt")];
        let user = folder.join("user.txt");
        fs::write(&bundled[0], "0300,Pad,a:b0,platform:Linux,").unwrap();
        fs::write(&bundled[1], "0301,Stick,a:b0,platform:Linux,\n").unwrap();
        let files = ControllerFiles::new(folder.join("controllers"));
        files.set_mappings(&bundled, &user).unwrap();
        let read = |name: &str| fs::read_to_string(folder.join("controllers").join(name)).unwrap();
        let database = read("gamecontrollerdb.txt");
        assert_eq!(
            database
                .lines()
                .filter(|line| line.contains(",platform:"))
                .count(),
            2
        );
        assert_eq!(read("gamecontrollerdb_user.txt"), "");

        fs::write(&user, "0300,My pad,a:b1,platform:Linux,\n").unwrap();
        files.set_mappings(&bundled, &user).unwrap();
        assert!(read("gamecontrollerdb_user.txt").contains("My pad"));
        assert!(
            files
                .set_mappings(&[folder.join("missing")], &user)
                .is_err()
        );
        fs::remove_dir_all(&folder).unwrap();
    }

    /// The drawer that `AmiberryCommand` mounts as `ARL:`: its icon runs `host-quit` through IconX.
    #[test]
    fn workbench_drawer_has_the_icon_and_host_quit() {
        let drawer = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/amiga");
        let read = |name: &str| fs::read(drawer.join(name)).unwrap();
        // An AmigaDOS executable (hunk header), and the script the icon runs.
        assert!(read("C/host-quit").starts_with(&[0, 0, 3, 0xf3]));
        assert!(
            String::from_utf8(read("Back to launcher"))
                .unwrap()
                .contains("ARL:C/host-quit")
        );
        // DiskObject: magic, version, type at 48 (disk 1, project 4); a project's default tool after it.
        let icon = read("Back to launcher.info");
        assert_eq!((&icon[..4], icon[48]), (&[0xe3, 0x10, 0, 1][..], 4));
        assert!(icon.ends_with(b"\0\0\0\x08C:IconX\0"));
        let volume = read("Disk.info");
        assert_eq!((&volume[..4], volume[48]), (&[0xe3, 0x10, 0, 1][..], 1));
        assert!(
            String::from_utf8(read("COPYING"))
                .unwrap()
                .contains("GNU GENERAL PUBLIC LICENSE")
        );
        assert!(
            String::from_utf8(read("README"))
                .unwrap()
                .contains("BlitterStudio/host-tools")
        );
    }
}
