use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use arl_media::{Bitmap, Colour};
use arl_model::PadButton;

/// A window or screen to draw on, with its input devices (Bridge: SDL3, SDL2, headless).
pub trait Display {
    fn info(&self) -> DisplayInfo;
    /// Waits for input at most `wait` (none: until input or the waker) and appends the events.
    fn poll(&mut self, wait: Option<Duration>, events: &mut Vec<InputEvent>);
    /// Ends a waiting `poll()` from any thread.
    fn waker(&self) -> Arc<dyn Fn() + Send + Sync>;
    fn create_texture(
        &mut self,
        bitmap: &Bitmap,
        sampling: Sampling,
    ) -> Result<TextureId, DisplayError>;
    fn drop_texture(&mut self, texture: TextureId);
    fn begin(&mut self, clear: Colour);
    fn clip(&mut self, area: Option<PixelRect>);
    fn draw(&mut self, quad: &Quad);
    fn fill(&mut self, area: PixelRect, colour: Colour);
    fn present(&mut self);
    fn set_fullscreen(&mut self, on: bool);
    fn gamepads(&self) -> Vec<GamepadInfo>;
    fn load_sound(&mut self, wav: &[u8]) -> Result<SoundId, DisplayError>;
    fn play(&mut self, sound: SoundId);
    /// Gives up window, renderer, textures, input devices and audio, so that another program can take the screen.
    fn release(self: Box<Self>) -> Box<dyn DisplaySeed>;

    /// Asks for folders in the system's own dialog, starting at `start`; several with `many`. `then`
    /// gets the chosen ones (none when the dialog was cancelled), maybe from another thread, or an
    /// error when there is no such dialog. Default: there is none.
    fn choose_folders(&mut self, start: Option<&Path>, many: bool, then: FolderAnswer) {
        let _ = (start, many);
        then(Err(DisplayError::Unavailable("no folder dialog".into())));
    }

    /// The pixels drawn since `begin`, RGBA, for tests and screenshots.
    fn pixels(&mut self) -> Result<Bitmap, DisplayError> {
        Err(DisplayError::Unavailable(
            "this display cannot read its pixels".into(),
        ))
    }
}

/// Receives the folders of `Display::choose_folders`.
pub type FolderAnswer = Box<dyn FnOnce(Result<Vec<PathBuf>, DisplayError>) + Send>;

/// What remains of a released display; acquiring it again gives a new display.
pub trait DisplaySeed {
    fn acquire(self: Box<Self>) -> Result<Box<dyn Display>, (DisplayError, Box<dyn DisplaySeed>)>;
}

/// What a display offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DisplayInfo {
    pub width: u32,
    pub height: u32,
    pub refresh_hz: Option<u32>,
    /// A desktop with windows; false: full screen only (KMSDRM).
    pub windowed: bool,
    /// Video memory where the backend knows it, for the device class.
    pub video_memory_mb: Option<u32>,
}

/// Why the display failed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum DisplayError {
    /// No display device, or another program holds it.
    #[error("display unavailable: {0}")]
    Unavailable(String),
    #[error("display failed: {0}")]
    Failed(String),
}

/// A texture of the display.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextureId(pub u32);

/// A loaded sound of the display.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SoundId(pub u32);

/// A rectangle in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PixelRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl PixelRect {
    /// The part that lies in both; empty if they do not overlap.
    pub fn intersect(&self, other: &PixelRect) -> PixelRect {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        PixelRect {
            x,
            y,
            width: ((self.x + self.width).min(other.x + other.width) - x).max(0.0),
            height: ((self.y + self.height).min(other.y + other.height) - y).max(0.0),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.width <= 0.0 || self.height <= 0.0
    }
}

/// One textured rectangle to draw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quad {
    pub texture: TextureId,
    /// In texture pixels.
    pub source: PixelRect,
    /// In screen pixels.
    pub target: PixelRect,
    pub opacity: f32,
    pub tint: Colour,
}

/// How a texture is scaled.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sampling {
    Nearest,
    Linear,
}

/// Input as the display backend reports it.
#[derive(Clone, Debug, PartialEq)]
pub enum InputEvent {
    Key {
        key: Key,
        down: bool,
        repeat: bool,
    },
    Text(String),
    PadButton {
        pad: PadId,
        button: PadButton,
        down: bool,
    },
    /// -1 to 1; triggers 0 to 1.
    PadAxis {
        pad: PadId,
        axis: PadAxis,
        value: f32,
    },
    PadAdded(GamepadInfo),
    PadRemoved(PadId),
    Pointer {
        x: f32,
        y: f32,
    },
    Click {
        button: MouseButton,
        down: bool,
    },
    Wheel(f32),
    Resized,
    /// The waker was called.
    Woken,
    Quit,
}

/// A key of the keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Return,
    Escape,
    Backspace,
    Tab,
    Space,
    PageUp,
    PageDown,
    Home,
    End,
    Delete,
    /// F1 to F12.
    Function(u8),
    /// A key that types this character (lower case).
    Char(char),
    Other,
}

/// A connected game controller, while it stays connected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PadId(pub u32);

/// An axis of a game controller.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PadAxis {
    LeftX,
    LeftY,
    RightX,
    RightY,
    LeftTrigger,
    RightTrigger,
}

/// A connected game controller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GamepadInfo {
    pub id: PadId,
    pub name: String,
    /// USB vendor and product id, where known.
    pub vendor: u16,
    pub product: u16,
}

/// A mouse button.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    /// The back side button (SDL's X1).
    Back,
}
