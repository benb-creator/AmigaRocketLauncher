use std::collections::{HashSet, VecDeque};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use arl_media::{Bitmap, Colour};

use crate::{
    Display, DisplayError, DisplayInfo, DisplaySeed, GamepadInfo, InputEvent, PixelRect, Quad,
    Sampling, SoundId, TextureId,
};

/// A display for tests: records draw calls and plays scripted input.
///
/// Like a real display, `poll()` blocks until input arrives, the waker is called or the wait ends.
/// A `HeadlessProbe` adds input and reads the record, also after the display moved into the UI.
pub struct HeadlessDisplay {
    info: DisplayInfo,
    shared: Arc<Shared>,
    pads: Vec<GamepadInfo>,
}

/// One call of the drawing methods.
#[derive(Clone, Debug, PartialEq)]
pub enum DrawCall {
    Quad(Quad),
    Fill(PixelRect, Colour),
    Clip(Option<PixelRect>),
}

impl HeadlessDisplay {
    pub fn new(width: u32, height: u32) -> HeadlessDisplay {
        let info = DisplayInfo {
            width,
            height,
            refresh_hz: Some(60),
            windowed: false,
            video_memory_mb: None,
        };
        let state = State {
            input: VecDeque::new(),
            woken: false,
            wakes: 0,
            polls: 0,
            asleep: false,
            drawn: Vec::new(),
            frames: 0,
            next_id: 1,
            textures: HashSet::new(),
            played: Vec::new(),
            fullscreen: false,
            shown: true,
            available: true,
        };
        let shared = Arc::new(Shared {
            state: Mutex::new(state),
            changed: Condvar::new(),
        });
        HeadlessDisplay {
            info,
            shared,
            pads: Vec::new(),
        }
    }

    pub fn probe(&self) -> HeadlessProbe {
        HeadlessProbe {
            shared: self.shared.clone(),
        }
    }
}

impl Display for HeadlessDisplay {
    fn info(&self) -> DisplayInfo {
        self.info
    }

    fn poll(&mut self, wait: Option<Duration>, events: &mut Vec<InputEvent>) {
        let deadline = wait.map(|wait| Instant::now() + wait);
        let mut state = self.shared.state();
        state.polls += 1;
        state.asleep = deadline.is_none();
        while state.input.is_empty() && !state.woken {
            state = match deadline {
                None => self
                    .shared
                    .changed
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner),
                Some(deadline) => {
                    let left = deadline.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        break;
                    }
                    let waited = self.shared.changed.wait_timeout(state, left);
                    waited.unwrap_or_else(PoisonError::into_inner).0
                }
            };
        }
        state.asleep = false;
        let first = events.len();
        events.extend(state.input.drain(..));
        if std::mem::take(&mut state.woken) {
            events.push(InputEvent::Woken);
        }
        drop(state);
        for event in &events[first..] {
            match event {
                InputEvent::PadAdded(pad) => self.pads.push(pad.clone()),
                InputEvent::PadRemoved(id) => self.pads.retain(|pad| pad.id != *id),
                _ => {}
            }
        }
    }

    fn waker(&self) -> Arc<dyn Fn() + Send + Sync> {
        let shared = self.shared.clone();
        Arc::new(move || {
            let mut state = shared.state();
            state.woken = true;
            state.wakes += 1;
            drop(state);
            shared.changed.notify_all();
        })
    }

    fn create_texture(
        &mut self,
        bitmap: &Bitmap,
        _sampling: Sampling,
    ) -> Result<TextureId, DisplayError> {
        let size = bitmap.width as usize * bitmap.height as usize * 4;
        if size == 0 || bitmap.pixels.len() != size {
            return Err(DisplayError::Failed(format!(
                "bitmap of {}×{} with {} bytes",
                bitmap.width,
                bitmap.height,
                bitmap.pixels.len()
            )));
        }
        let mut state = self.shared.state();
        let texture = TextureId(state.take_id());
        state.textures.insert(texture);
        Ok(texture)
    }

    fn drop_texture(&mut self, texture: TextureId) {
        self.shared.state().textures.remove(&texture);
    }

    fn begin(&mut self, _clear: Colour) {
        self.shared.state().drawn.clear();
    }

    fn clip(&mut self, area: Option<PixelRect>) {
        self.shared.state().drawn.push(DrawCall::Clip(area));
    }

    fn draw(&mut self, quad: &Quad) {
        self.shared.state().drawn.push(DrawCall::Quad(*quad));
    }

    fn fill(&mut self, area: PixelRect, colour: Colour) {
        self.shared.state().drawn.push(DrawCall::Fill(area, colour));
    }

    fn present(&mut self) {
        self.shared.state().frames += 1;
    }

    fn set_fullscreen(&mut self, on: bool) {
        self.shared.state().fullscreen = on;
    }

    fn gamepads(&self) -> Vec<GamepadInfo> {
        self.pads.clone()
    }

    fn load_sound(&mut self, wav: &[u8]) -> Result<SoundId, DisplayError> {
        if !wav.starts_with(b"RIFF") {
            return Err(DisplayError::Failed("not a WAV file".into()));
        }
        Ok(SoundId(self.shared.state().take_id()))
    }

    fn play(&mut self, sound: SoundId) {
        self.shared.state().played.push(sound);
    }

    fn release(self: Box<Self>) -> Box<dyn DisplaySeed> {
        let mut state = self.shared.state();
        state.shown = false;
        state.textures.clear();
        drop(state);
        Box::new(HeadlessSeed {
            info: self.info,
            shared: self.shared,
        })
    }
}

/// A released `HeadlessDisplay`.
pub struct HeadlessSeed {
    info: DisplayInfo,
    shared: Arc<Shared>,
}

impl DisplaySeed for HeadlessSeed {
    fn acquire(self: Box<Self>) -> Result<Box<dyn Display>, (DisplayError, Box<dyn DisplaySeed>)> {
        let mut state = self.shared.state();
        if !state.available {
            drop(state);
            return Err((
                DisplayError::Unavailable("held by another program".into()),
                self,
            ));
        }
        state.shown = true;
        drop(state);
        Ok(Box::new(HeadlessDisplay {
            info: self.info,
            shared: self.shared,
            pads: Vec::new(),
        }))
    }
}

/// Scripts and reads a `HeadlessDisplay` from anywhere, also from other threads.
#[derive(Clone)]
pub struct HeadlessProbe {
    shared: Arc<Shared>,
}

impl HeadlessProbe {
    /// Queues events for `poll()` and ends a waiting one.
    pub fn add_input(&self, events: impl IntoIterator<Item = InputEvent>) {
        self.shared.state().input.extend(events);
        self.shared.changed.notify_all();
    }

    /// The draw calls since the last `begin()`.
    pub fn drawn(&self) -> Vec<DrawCall> {
        self.shared.state().drawn.clone()
    }

    /// The quads among `drawn()`.
    pub fn quads(&self) -> Vec<Quad> {
        let state = self.shared.state();
        state
            .drawn
            .iter()
            .filter_map(|call| match call {
                DrawCall::Quad(quad) => Some(*quad),
                _ => None,
            })
            .collect()
    }

    /// Frames presented so far.
    pub fn frames(&self) -> u32 {
        self.shared.state().frames
    }

    /// Calls of `poll()` so far.
    pub fn polls(&self) -> u32 {
        self.shared.state().polls
    }

    /// Whether `poll()` waits without a deadline now: only input or the waker end it.
    pub fn is_asleep(&self) -> bool {
        self.shared.state().asleep
    }

    /// Calls of the waker so far.
    pub fn wakes(&self) -> u32 {
        self.shared.state().wakes
    }

    /// Textures that exist now.
    pub fn textures(&self) -> usize {
        self.shared.state().textures.len()
    }

    /// Sounds played so far, in order.
    pub fn played(&self) -> Vec<SoundId> {
        self.shared.state().played.clone()
    }

    pub fn fullscreen(&self) -> bool {
        self.shared.state().fullscreen
    }

    /// False between `release()` and `acquire()`.
    pub fn shown(&self) -> bool {
        self.shared.state().shown
    }

    /// While false, `acquire()` fails as if another program held the screen.
    pub fn set_available(&self, available: bool) {
        self.shared.state().available = available;
    }
}

/// What the display shares with its waker, probes and seed.
struct Shared {
    state: Mutex<State>,
    /// Input arrived or the waker was called.
    changed: Condvar,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

struct State {
    input: VecDeque<InputEvent>,
    woken: bool,
    wakes: u32,
    polls: u32,
    /// `poll()` waits without a deadline.
    asleep: bool,
    drawn: Vec<DrawCall>,
    frames: u32,
    /// Texture and sound ids; unique also across `release()` and `acquire()`.
    next_id: u32,
    textures: HashSet<TextureId>,
    played: Vec<SoundId>,
    fullscreen: bool,
    shown: bool,
    available: bool,
}

impl State {
    fn take_id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id - 1
    }
}

#[cfg(test)]
mod tests {
    use std::thread;

    use super::*;
    use crate::{Key, PadId};

    fn key(key: Key) -> InputEvent {
        InputEvent::Key {
            key,
            down: true,
            repeat: false,
        }
    }

    #[test]
    fn poll_gives_scripted_input_in_order() {
        let mut display = HeadlessDisplay::new(1920, 1080);
        display
            .probe()
            .add_input([key(Key::Down), key(Key::Return)]);
        let mut events = Vec::new();
        display.poll(None, &mut events);
        assert_eq!(events, vec![key(Key::Down), key(Key::Return)]);
    }

    #[test]
    fn waker_ends_a_waiting_poll() {
        let mut display = HeadlessDisplay::new(1920, 1080);
        let (waker, probe) = (display.waker(), display.probe());
        let thread = thread::spawn(move || {
            while !probe.is_asleep() {
                thread::yield_now();
            }
            waker();
            probe
        });
        let mut events = Vec::new();
        display.poll(None, &mut events);
        let probe = thread.join().unwrap();
        assert_eq!(events, vec![InputEvent::Woken]);
        assert_eq!((probe.is_asleep(), probe.wakes()), (false, 1));
    }

    #[test]
    fn input_from_another_thread_ends_a_waiting_poll() {
        let mut display = HeadlessDisplay::new(1920, 1080);
        let probe = display.probe();
        let thread = thread::spawn(move || {
            thread::sleep(Duration::from_millis(20));
            probe.add_input([InputEvent::Quit]);
        });
        let mut events = Vec::new();
        display.poll(None, &mut events);
        thread.join().unwrap();
        assert_eq!(events, vec![InputEvent::Quit]);
    }

    #[test]
    fn poll_returns_after_the_wait() {
        let mut display = HeadlessDisplay::new(1920, 1080);
        let start = Instant::now();
        let mut events = Vec::new();
        display.poll(Some(Duration::from_millis(10)), &mut events);
        assert!(events.is_empty());
        assert!(start.elapsed() >= Duration::from_millis(10));
        assert_eq!(display.probe().polls(), 1);
    }

    #[test]
    fn pads_follow_the_events() {
        let mut display = HeadlessDisplay::new(1920, 1080);
        let pad = |id| GamepadInfo {
            id: PadId(id),
            name: "pad".into(),
            vendor: 0,
            product: 0,
        };
        display.probe().add_input([
            InputEvent::PadAdded(pad(1)),
            InputEvent::PadAdded(pad(2)),
            InputEvent::PadRemoved(PadId(1)),
        ]);
        display.poll(None, &mut Vec::new());
        assert_eq!(display.gamepads(), vec![pad(2)]);
    }

    #[test]
    fn records_one_frame() {
        let mut display = HeadlessDisplay::new(1920, 1080);
        let probe = display.probe();
        let area = PixelRect {
            x: 0.0,
            y: 0.0,
            width: 10.0,
            height: 10.0,
        };
        display.begin(Colour::BLACK);
        display.fill(area, Colour::WHITE);
        display.present();
        display.begin(Colour::BLACK);
        display.clip(Some(area));
        display.present();
        assert_eq!(probe.drawn(), vec![DrawCall::Clip(Some(area))]);
        assert_eq!(probe.frames(), 2);
    }

    #[test]
    fn textures_are_gone_after_release_and_acquire_can_fail() {
        let mut display = Box::new(HeadlessDisplay::new(1920, 1080));
        let probe = display.probe();
        let first = display
            .create_texture(&Bitmap::new(2, 2), Sampling::Linear)
            .unwrap();
        let second = display
            .create_texture(&Bitmap::new(2, 2), Sampling::Nearest)
            .unwrap();
        assert_ne!(first, second);
        display.drop_texture(first);
        assert_eq!(probe.textures(), 1);
        assert!(
            display
                .create_texture(&Bitmap::new(0, 0), Sampling::Linear)
                .is_err()
        );

        let seed = display.release();
        assert!(!probe.shown());
        assert_eq!(probe.textures(), 0);
        probe.set_available(false);
        let (error, seed) = seed.acquire().err().unwrap();
        assert!(matches!(error, DisplayError::Unavailable(_)));
        probe.set_available(true);
        let mut display = seed.acquire().ok().unwrap();
        assert!(probe.shown());
        let third = display
            .create_texture(&Bitmap::new(2, 2), Sampling::Linear)
            .unwrap();
        assert!(third != first && third != second);
    }

    #[test]
    fn sounds_need_a_wav() {
        let mut display = HeadlessDisplay::new(1920, 1080);
        assert!(display.load_sound(b"not a sound").is_err());
        let sound = display.load_sound(b"RIFF....WAVE").unwrap();
        display.play(sound);
        assert_eq!(display.probe().played(), vec![sound]);
    }
}
