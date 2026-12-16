//! `ARL_SCRIPT=<file>`: a run without a person, to try the program and take screenshots. One step
//! per line: `size <width> <height>` (the window at the start), `wait <ms>`, `key <name>` (pressed
//! and released: up, down, left, right, return, escape, space, backspace, tab, f1 to f12, or one
//! character), `text <words>` (typed, as a keyboard's text input), `shot <name>` (the next frame as `<name>.png` beside the file), `quit`. `#` starts a
//! comment.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use arl_media::Bitmap;
use arl_ui::{
    Colour, Display, DisplayError, DisplayInfo, DisplaySeed, FolderAnswer, GamepadInfo, InputEvent,
    Key, PixelRect, Quad, Sampling, SoundId, TextureId,
};

/// One step of a script.
enum Step {
    Wait(Duration),
    Key(Key),
    Text(String),
    Shot(PathBuf),
    Quit,
}

/// The steps still to play.
pub struct Script {
    steps: VecDeque<Step>,
    /// When the next step is due.
    due: Instant,
    /// The frame to save next; the steps after it wait for it.
    shot: Option<PathBuf>,
    /// From `size`.
    window: Option<(u32, u32)>,
}

impl Script {
    pub fn read(file: &Path) -> io::Result<Script> {
        let folder = file.parent().unwrap_or(Path::new("."));
        let mut script = Script {
            steps: VecDeque::new(),
            due: Instant::now(),
            shot: None,
            window: None,
        };
        for (index, line) in fs::read_to_string(file)?.lines().enumerate() {
            let line = line.split('#').next().unwrap_or_default().trim();
            let words: Vec<&str> = line.split_whitespace().collect();
            let count = |word: &str| word.parse::<u64>().ok();
            let step = match words.as_slice() {
                [] => continue,
                ["size", width, height] => {
                    script.window = count(width)
                        .zip(count(height))
                        .map(|(width, height)| (width as u32, height as u32));
                    continue;
                }
                ["wait", time] => count(time).map(|time| Step::Wait(Duration::from_millis(time))),
                ["key", name] => Self::key(name).map(Step::Key),
                ["text", words @ ..] if !words.is_empty() => Some(Step::Text(words.join(" "))),
                ["shot", name] => Some(Step::Shot(folder.join(format!("{name}.png")))),
                ["quit"] => Some(Step::Quit),
                _ => None,
            };
            let step = step.ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("{}:{}: {line}", file.display(), index + 1),
                )
            })?;
            script.steps.push_back(step);
        }
        Ok(script)
    }

    /// The window size the script asks for.
    pub fn window(&self) -> Option<(u32, u32)> {
        self.window
    }

    fn key(name: &str) -> Option<Key> {
        let mut chars = name.chars();
        Some(match name.to_ascii_lowercase().as_str() {
            "up" => Key::Up,
            "down" => Key::Down,
            "left" => Key::Left,
            "right" => Key::Right,
            "return" => Key::Return,
            "escape" => Key::Escape,
            "space" => Key::Space,
            "backspace" => Key::Backspace,
            "tab" => Key::Tab,
            function if function.starts_with('f') && function.len() > 1 => {
                Key::Function(function[1..].parse().ok()?)
            }
            _ => match (chars.next(), chars.next()) {
                (Some(char), None) => Key::Char(char.to_ascii_lowercase()),
                _ => return None,
            },
        })
    }

    /// Plays the steps that are due into `events`.
    fn play(&mut self, events: &mut Vec<InputEvent>) {
        let now = Instant::now();
        while now >= self.due && self.shot.is_none() {
            match self.steps.pop_front() {
                None => return,
                Some(Step::Wait(time)) => self.due = now + time,
                Some(Step::Key(key)) => events.extend([true, false].map(|down| InputEvent::Key {
                    key,
                    down,
                    repeat: false,
                })),
                Some(Step::Text(text)) => events.push(InputEvent::Text(text)),
                Some(Step::Shot(file)) => {
                    self.shot = Some(file);
                    // The loop fits the screen again, which draws a frame.
                    events.push(InputEvent::Resized);
                }
                Some(Step::Quit) => events.push(InputEvent::Quit),
            }
        }
    }

    /// A poll waits at most until the next step.
    fn wait(&self, wait: Option<Duration>) -> Option<Duration> {
        if self.steps.is_empty() || self.shot.is_some() {
            return wait;
        }
        let next = self.due.saturating_duration_since(Instant::now());
        Some(wait.map_or(next, |wait| wait.min(next)))
    }

    /// Saves the frame a shot waits for.
    fn take(&mut self, frame: Result<Bitmap, DisplayError>) {
        let Some(file) = self.shot.take() else {
            return;
        };
        let saved = frame
            .map_err(|error| error.to_string())
            .and_then(|frame| fs::write(&file, frame.png()).map_err(|error| error.to_string()));
        match saved {
            Ok(()) => log::info!("screenshot {}", file.display()),
            Err(error) => log::error!("screenshot {}: {error}", file.display()),
        }
    }
}

/// A display that plays a script into the UI: its keys as input, its shots from the frames.
pub struct Scripted {
    display: Box<dyn Display>,
    script: Rc<RefCell<Script>>,
}

impl Scripted {
    pub fn new(display: Box<dyn Display>, script: Script) -> Scripted {
        Scripted {
            display,
            script: Rc::new(RefCell::new(script)),
        }
    }
}

impl Display for Scripted {
    fn info(&self) -> DisplayInfo {
        self.display.info()
    }

    fn poll(&mut self, wait: Option<Duration>, events: &mut Vec<InputEvent>) {
        let wait = self.script.borrow().wait(wait);
        self.display.poll(wait, events);
        self.script.borrow_mut().play(events);
    }

    fn waker(&self) -> Arc<dyn Fn() + Send + Sync> {
        self.display.waker()
    }

    fn create_texture(
        &mut self,
        bitmap: &Bitmap,
        sampling: Sampling,
    ) -> Result<TextureId, DisplayError> {
        self.display.create_texture(bitmap, sampling)
    }

    fn drop_texture(&mut self, texture: TextureId) {
        self.display.drop_texture(texture)
    }

    fn begin(&mut self, clear: Colour) {
        self.display.begin(clear)
    }

    fn clip(&mut self, area: Option<PixelRect>) {
        self.display.clip(area)
    }

    fn draw(&mut self, quad: &Quad) {
        self.display.draw(quad)
    }

    fn fill(&mut self, area: PixelRect, colour: Colour) {
        self.display.fill(area, colour)
    }

    /// The frame is read before it is shown: afterwards the renderer's buffer is undefined.
    fn present(&mut self) {
        let mut script = self.script.borrow_mut();
        if script.shot.is_some() {
            script.take(self.display.pixels());
        }
        self.display.present()
    }

    fn set_fullscreen(&mut self, on: bool) {
        self.display.set_fullscreen(on)
    }

    fn choose_folders(&mut self, start: Option<&Path>, many: bool, then: FolderAnswer) {
        self.display.choose_folders(start, many, then)
    }

    fn gamepads(&self) -> Vec<GamepadInfo> {
        self.display.gamepads()
    }

    fn load_sound(&mut self, wav: &[u8]) -> Result<SoundId, DisplayError> {
        self.display.load_sound(wav)
    }

    fn play(&mut self, sound: SoundId) {
        self.display.play(sound)
    }

    fn release(self: Box<Self>) -> Box<dyn DisplaySeed> {
        let Scripted { display, script } = *self;
        Box::new(Released {
            seed: display.release(),
            script,
        })
    }

    fn pixels(&mut self) -> Result<Bitmap, DisplayError> {
        self.display.pixels()
    }
}

/// A released scripted display; the script goes on when it is acquired again.
struct Released {
    seed: Box<dyn DisplaySeed>,
    script: Rc<RefCell<Script>>,
}

impl DisplaySeed for Released {
    fn acquire(self: Box<Self>) -> Result<Box<dyn Display>, (DisplayError, Box<dyn DisplaySeed>)> {
        let Released { seed, script } = *self;
        match seed.acquire() {
            Ok(display) => Ok(Box::new(Scripted { display, script })),
            Err((error, seed)) => Err((error, Box::new(Released { seed, script }))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_become_input_and_a_shot_waits_for_its_frame() {
        let folder = std::env::temp_dir().join(format!("arl-script-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let file = folder.join("run.txt");
        fs::write(
            &file,
            "size 1920 1080\n# the library\nkey Right\nshot library\nkey f10\ntext Games/Amiga x\nquit\n",
        )
        .unwrap();
        let mut script = Script::read(&file).unwrap();
        assert_eq!(script.window(), Some((1920, 1080)));
        let mut events = Vec::new();
        script.play(&mut events);
        let right = |down| InputEvent::Key {
            key: Key::Right,
            down,
            repeat: false,
        };
        assert_eq!(events, [right(true), right(false), InputEvent::Resized]);
        // Nothing more until the frame is saved.
        script.play(&mut events);
        assert_eq!(events.len(), 3);
        script.take(Ok(Bitmap::new(2, 2)));
        assert!(folder.join("library.png").is_file());
        events.clear();
        script.play(&mut events);
        assert_eq!(events.len(), 4);
        assert_eq!(events[2], InputEvent::Text("Games/Amiga x".into()));
        assert_eq!(events[3], InputEvent::Quit);

        fs::write(&file, "jump 3\n").unwrap();
        assert!(Script::read(&file).is_err());
        let _ = fs::remove_dir_all(&folder);
    }
}
