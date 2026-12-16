use std::collections::HashMap;
use std::sync::Arc;

use arl_ui::{
    DisplayError, GamepadInfo, InputEvent, Key, MouseButton, PadAxis, PadButton, PadId, SoundId,
    TextureId,
};
use sdl3::audio::{AudioDevice, AudioSpec, AudioStreamOwner};
use sdl3::event::{Event, WindowEvent};
use sdl3::gamepad::{Axis, Button, Gamepad};
use sdl3::iostream::IOStream;
use sdl3::keyboard::Keycode;
use sdl3::mouse::MouseWheelDirection;
use sdl3::render::{BlendMode, Canvas, Texture, TextureCreator};
use sdl3::surface::Surface;
use sdl3::video::{Window, WindowContext};
use sdl3::{AudioSubsystem, EventPump, GamepadSubsystem, Sdl, mouse};

use crate::display::{Seed, Wake};

/// Everything SDL holds while the display is shown. Dropping it quits SDL, which closes the window,
/// the DRM device, the input devices and the audio device.
pub(crate) struct DisplaySession {
    // Fields drop in this order: what lives in the renderer, the audio device or a subsystem goes first.
    /// Freed with the renderer (with `unsafe_textures` a texture has no destructor).
    pub textures: HashMap<TextureId, Texture>,
    pub pads: Vec<Pad>,
    /// One stream per sound that was played, bound to the audio device.
    pub streams: HashMap<SoundId, AudioStreamOwner>,
    /// None when no sound device could be opened; the display works silently then.
    pub audio: Option<Audio>,
    pub creator: TextureCreator<WindowContext>,
    pub canvas: Canvas<Window>,
    /// A desktop window; false: full screen only (KMSDRM).
    pub windowed: bool,
    pub pump: EventPump,
    gamepad: GamepadSubsystem,
    wake: Arc<Wake>,
    _sdl: Sdl,
}

/// An open gamepad.
pub(crate) struct Pad {
    pub info: GamepadInfo,
    /// Whether the left and right trigger count as pressed.
    triggers: [bool; 2],
    _gamepad: Gamepad,
}

pub(crate) struct Audio {
    pub device: AudioDevice,
    pub subsystem: AudioSubsystem,
}

impl DisplaySession {
    /// Starts SDL with video, gamepads and (if possible) sound, and opens the window and renderer.
    pub fn open(seed: &Seed) -> Result<DisplaySession, DisplayError> {
        const WINDOW: (u32, u32) = (1280, 720);
        const SMALLEST: (u32, u32) = (960, 540);

        // SDL_Quit forgets all hints, so every session sets them again.
        sdl3::hint::set("SDL_APP_NAME", &seed.options.title);
        sdl3::hint::set("SDL_GAMECONTROLLERCONFIG", seed.mappings.as_str());
        let sdl = sdl3::init().map_err(|e| DisplayError::Failed(e.to_string()))?;
        let video = sdl
            .video()
            .map_err(|e| DisplayError::Unavailable(e.to_string()))?;
        let driver = video.current_video_driver();
        let windowed = driver != "kmsdrm";
        let title = &seed.options.title;
        let window = if windowed {
            // A first window fits on the screen, beside its task bar or dock; a size asked for
            // (screenshots) is kept.
            let window = seed.options.window.unwrap_or_else(|| {
                let usable = video
                    .get_primary_display()
                    .and_then(|display| display.get_usable_bounds())
                    .map_or(WINDOW, |area| (area.width(), area.height()));
                (WINDOW.0.min(usable.0), WINDOW.1.min(usable.1))
            });
            let (width, height) = seed.placement.map_or(window, |p| (p.width, p.height));
            let mut builder = video.window(title, width, height);
            builder.resizable().high_pixel_density();
            match seed.placement {
                Some(placement) => builder.position(placement.x, placement.y),
                None => builder.position_centered(),
            };
            if seed.options.fullscreen {
                builder.fullscreen();
            }
            let mut window = builder
                .build()
                .map_err(|e| DisplayError::Unavailable(e.to_string()))?;
            if let Err(error) = window.set_minimum_size(SMALLEST.0, SMALLEST.1) {
                log::debug!("minimum window size: {error}");
            }
            // The app icon in the title bar, task bar and dock (made by tools/app_icon.py).
            const ICON: &[u8] = include_bytes!("../../../packaging/icons/app-icon-64.png");
            match IOStream::from_bytes(ICON).and_then(|mut file| Surface::load_png_io(&mut file)) {
                Ok(icon) if window.set_icon(&icon) => {}
                // Drivers without window icons say so.
                Ok(_) => log::debug!("window icon: {}", sdl3::get_error()),
                Err(error) => log::warn!("window icon: {error}"),
            }
            window
        } else {
            let mode = video
                .get_primary_display()
                .and_then(|display| display.get_mode())
                .map_err(|e| DisplayError::Unavailable(e.to_string()))?;
            video
                .window(title, mode.w as u32, mode.h as u32)
                .fullscreen()
                .build()
                .map_err(|e| DisplayError::Unavailable(e.to_string()))?
        };
        let mut canvas = sdl3::render::create_renderer(window, None)
            .map_err(|e| DisplayError::Unavailable(e.to_string()))?;
        // SAFETY: the renderer is alive; SDL only stores the setting.
        if !unsafe { sdl3::sys::render::SDL_SetRenderVSync(canvas.raw(), 1) } {
            log::debug!("no vsync: {}", sdl3::get_error());
        }
        canvas.set_blend_mode(BlendMode::Blend);
        video.text_input().start(canvas.window());
        let creator = canvas.texture_creator();
        let gamepad = sdl
            .gamepad()
            .map_err(|e| DisplayError::Failed(e.to_string()))?;
        let audio = sdl
            .audio()
            .and_then(|subsystem| {
                let device = subsystem.open_playback_device(&AudioSpec::default())?;
                Ok(Audio { device, subsystem })
            })
            .inspect_err(|error| log::warn!("no sound: {error}"))
            .ok();
        let pump = sdl
            .event_pump()
            .map_err(|e| DisplayError::Failed(e.to_string()))?;
        let events = sdl
            .event()
            .map_err(|e| DisplayError::Failed(e.to_string()))?;
        seed.wake.start(events.event_sender());
        let (width, height) = canvas.window().size_in_pixels();
        log::info!(
            "display: SDL {driver}, renderer {}, {width}×{height}, sound {}",
            canvas.renderer_name,
            audio
                .as_ref()
                .map_or("none", |audio| audio.subsystem.current_audio_driver())
        );
        Ok(DisplaySession {
            textures: HashMap::new(),
            pads: Vec::new(),
            streams: HashMap::new(),
            audio,
            creator,
            canvas,
            windowed,
            pump,
            gamepad,
            wake: seed.wake.clone(),
            _sdl: sdl,
        })
    }

    /// Appends what `event` means to the UI; most SDL events mean nothing to it.
    pub fn add_event(&mut self, event: Event, events: &mut Vec<InputEvent>) {
        match event {
            Event::KeyDown {
                keycode: Some(keycode),
                repeat,
                ..
            } => events.push(InputEvent::Key {
                key: key(keycode),
                down: true,
                repeat,
            }),
            Event::KeyUp {
                keycode: Some(keycode),
                repeat,
                ..
            } => events.push(InputEvent::Key {
                key: key(keycode),
                down: false,
                repeat,
            }),
            Event::TextInput { text, .. } => events.push(InputEvent::Text(text)),
            Event::GamepadButtonDown { which, button, .. } => {
                if let Some(button) = pad_button(button) {
                    events.push(InputEvent::PadButton {
                        pad: PadId(which.raw()),
                        button,
                        down: true,
                    });
                }
            }
            Event::GamepadButtonUp { which, button, .. } => {
                if let Some(button) = pad_button(button) {
                    events.push(InputEvent::PadButton {
                        pad: PadId(which.raw()),
                        button,
                        down: false,
                    });
                }
            }
            Event::GamepadAxisMotion {
                which, axis, value, ..
            } => self.add_axis(PadId(which.raw()), axis, value, events),
            Event::MouseMotion { x, y, .. } => {
                let density = self.canvas.window().pixel_density();
                events.push(InputEvent::Pointer {
                    x: x * density,
                    y: y * density,
                });
            }
            Event::MouseButtonDown { mouse_btn, .. } | Event::MouseButtonUp { mouse_btn, .. } => {
                let button = match mouse_btn {
                    mouse::MouseButton::Left => MouseButton::Left,
                    mouse::MouseButton::Right => MouseButton::Right,
                    mouse::MouseButton::Middle => MouseButton::Middle,
                    mouse::MouseButton::X1 => MouseButton::Back,
                    _ => return,
                };
                let down = matches!(event, Event::MouseButtonDown { .. });
                events.push(InputEvent::Click { button, down });
            }
            Event::MouseWheel { y, direction, .. } => events.push(InputEvent::Wheel(
                if direction == MouseWheelDirection::Flipped {
                    -y
                } else {
                    y
                },
            )),
            Event::GamepadAdded { which, .. } => {
                let id = PadId(which.raw());
                if self.pads.iter().any(|pad| pad.info.id == id) {
                    return;
                }
                match self.gamepad.open(which) {
                    Ok(gamepad) => {
                        let info = GamepadInfo {
                            id,
                            name: gamepad.name().unwrap_or_default(),
                            vendor: gamepad.vendor_id().unwrap_or(0),
                            product: gamepad.product_id().unwrap_or(0),
                        };
                        log::info!("gamepad {}: {}", id.0, info.name);
                        events.push(InputEvent::PadAdded(info.clone()));
                        self.pads.push(Pad {
                            info,
                            triggers: [false; 2],
                            _gamepad: gamepad,
                        });
                    }
                    Err(error) => log::warn!("gamepad {}: {error}", id.0),
                }
            }
            Event::GamepadRemoved { which, .. } => {
                let id = PadId(which.raw());
                if let Some(index) = self.pads.iter().position(|pad| pad.info.id == id) {
                    self.pads.remove(index);
                    events.push(InputEvent::PadRemoved(id));
                }
            }
            Event::Window {
                win_event: WindowEvent::PixelSizeChanged(..),
                ..
            } => events.push(InputEvent::Resized),
            Event::User { type_, .. } if type_ == Wake::EVENT => events.push(InputEvent::Woken),
            Event::Quit { .. } => events.push(InputEvent::Quit),
            _ => {}
        }
    }

    /// Adds the axis value from -1 to 1 (triggers 0 to 1); a trigger also gives button presses.
    fn add_axis(&mut self, pad: PadId, axis: Axis, value: i16, events: &mut Vec<InputEvent>) {
        // Hysteresis, so a trigger resting near one value does not flicker between pressed and released.
        const PRESS: f32 = 0.5;
        const RELEASE: f32 = 0.3;
        let value = (f32::from(value) / 32767.0).clamp(-1.0, 1.0);
        let (axis, trigger) = match axis {
            Axis::LeftX => (PadAxis::LeftX, None),
            Axis::LeftY => (PadAxis::LeftY, None),
            Axis::RightX => (PadAxis::RightX, None),
            Axis::RightY => (PadAxis::RightY, None),
            Axis::TriggerLeft => (PadAxis::LeftTrigger, Some((0, PadButton::LeftTrigger))),
            Axis::TriggerRight => (PadAxis::RightTrigger, Some((1, PadButton::RightTrigger))),
        };
        events.push(InputEvent::PadAxis { pad, axis, value });
        let Some((index, button)) = trigger else {
            return;
        };
        let Some(state) = self.pads.iter_mut().find(|p| p.info.id == pad) else {
            return;
        };
        let pressed = &mut state.triggers[index];
        let now = if *pressed {
            value > RELEASE
        } else {
            value > PRESS
        };
        if now != *pressed {
            *pressed = now;
            events.push(InputEvent::PadButton {
                pad,
                button,
                down: now,
            });
        }
    }
}

impl Drop for DisplaySession {
    fn drop(&mut self) {
        // Before the fields drop and SDL quits: from now on the waker leaves SDL alone.
        self.wake.stop();
    }
}

/// Our key for an SDL key code (which is the character a key types on the current layout, or a named key).
fn key(keycode: Keycode) -> Key {
    match keycode {
        Keycode::Up => Key::Up,
        Keycode::Down => Key::Down,
        Keycode::Left => Key::Left,
        Keycode::Right => Key::Right,
        Keycode::Return | Keycode::KpEnter => Key::Return,
        Keycode::Escape => Key::Escape,
        Keycode::Backspace => Key::Backspace,
        Keycode::Tab => Key::Tab,
        Keycode::Space => Key::Space,
        Keycode::PageUp => Key::PageUp,
        Keycode::PageDown => Key::PageDown,
        Keycode::Home => Key::Home,
        Keycode::End => Key::End,
        Keycode::Delete => Key::Delete,
        Keycode::F1 => Key::Function(1),
        Keycode::F2 => Key::Function(2),
        Keycode::F3 => Key::Function(3),
        Keycode::F4 => Key::Function(4),
        Keycode::F5 => Key::Function(5),
        Keycode::F6 => Key::Function(6),
        Keycode::F7 => Key::Function(7),
        Keycode::F8 => Key::Function(8),
        Keycode::F9 => Key::Function(9),
        Keycode::F10 => Key::Function(10),
        Keycode::F11 => Key::Function(11),
        Keycode::F12 => Key::Function(12),
        // Named keys carry SDL's scan code flag and are no characters.
        _ => char::from_u32(keycode as u32)
            .filter(|c| !c.is_control())
            .map_or(Key::Other, Key::Char),
    }
}

fn pad_button(button: Button) -> Option<PadButton> {
    Some(match button {
        Button::South => PadButton::South,
        Button::East => PadButton::East,
        Button::West => PadButton::West,
        Button::North => PadButton::North,
        Button::Back => PadButton::Back,
        Button::Guide => PadButton::Guide,
        Button::Start => PadButton::Start,
        Button::LeftStick => PadButton::LeftStick,
        Button::RightStick => PadButton::RightStick,
        Button::LeftShoulder => PadButton::LeftShoulder,
        Button::RightShoulder => PadButton::RightShoulder,
        Button::DPadUp => PadButton::DpadUp,
        Button::DPadDown => PadButton::DpadDown,
        Button::DPadLeft => PadButton::DpadLeft,
        Button::DPadRight => PadButton::DpadRight,
        Button::Misc1 => PadButton::Misc,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys() {
        assert_eq!(key(Keycode::A), Key::Char('a'));
        assert_eq!(key(Keycode::_1), Key::Char('1'));
        assert_eq!(key(Keycode::KpEnter), Key::Return);
        assert_eq!(key(Keycode::F11), Key::Function(11));
        assert_eq!(key(Keycode::LCtrl), Key::Other);
        assert_eq!(key(Keycode::Space), Key::Space);
    }
}
