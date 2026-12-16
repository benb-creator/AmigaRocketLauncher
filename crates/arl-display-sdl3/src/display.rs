use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use arl_ui::{
    Bitmap, Colour, Display, DisplayError, DisplayInfo, DisplaySeed, FolderAnswer, GamepadInfo,
    InputEvent, PixelRect, Quad, Sampling, SoundId, TextureId,
};
use sdl3::audio::{AudioSpec, AudioSpecWAV};
use sdl3::dialog::{DialogError, show_open_folder_dialog};
use sdl3::event::{Event, EventSender};
use sdl3::iostream::IOStream;
use sdl3::pixels::{Color, PixelFormat};
use sdl3::rect::Rect;
use sdl3::render::{ClippingRect, FRect, ScaleMode};

use crate::mappings::Mappings;
use crate::session::DisplaySession;

/// The display on SDL3 (see the crate documentation).
///
/// Texture ids become invalid with `release`; sound ids stay valid, the samples are kept.
pub struct Sdl3Display {
    session: DisplaySession,
    seed: Seed,
}

/// How the display starts.
#[derive(Clone, Debug, Default)]
pub struct Sdl3Options {
    /// Window title; also the name sound servers show.
    pub title: String,
    /// Full screen on a desktop at the start (KMSDRM is always full screen).
    pub fullscreen: bool,
    /// Gamepad mapping files in SDL's format, read at `open`: SDL's controller database, then the user's file,
    /// whose entries win. Missing files are skipped.
    pub mappings: Vec<PathBuf>,
    /// The size of a desktop window at the start; 1280×720 when none.
    pub window: Option<(u32, u32)>,
}

impl Sdl3Display {
    /// Starts SDL and shows the display: full screen on KMSDRM, else a window. SDL chooses the video driver
    /// (`SDL_VIDEO_DRIVER` overrides it).
    pub fn open(options: Sdl3Options) -> Result<Sdl3Display, DisplayError> {
        let seed = Seed {
            mappings: Mappings::read(&options.mappings, sdl3::get_platform()),
            options,
            placement: None,
            sounds: HashMap::new(),
            next_id: 1,
            wake: Arc::new(Wake::default()),
        };
        Box::new(seed).show().map_err(|(error, _)| error)
    }
}

impl Display for Sdl3Display {
    fn pixels(&mut self) -> Result<Bitmap, DisplayError> {
        let failed = |error: sdl3::Error| DisplayError::Failed(error.to_string());
        let surface = self.session.canvas.read_pixels(None).map_err(failed)?;
        let surface = surface
            .convert_format(PixelFormat::RGBA32)
            .map_err(failed)?;
        let (width, height, pitch) = (surface.width(), surface.height(), surface.pitch());
        let row = width as usize * 4;
        let pixels = surface.with_lock(|bytes| {
            bytes
                .chunks(pitch as usize)
                .take(height as usize)
                .flat_map(|line| &line[..row])
                .copied()
                .collect()
        });
        Ok(Bitmap {
            width,
            height,
            pixels,
        })
    }

    fn info(&self) -> DisplayInfo {
        let window = self.session.canvas.window();
        let (width, height) = window.size_in_pixels();
        let refresh_hz = window
            .get_display()
            .and_then(|display| display.get_mode())
            .ok()
            .map(|mode| mode.refresh_rate.round() as u32)
            .filter(|hz| *hz > 0);
        DisplayInfo {
            width,
            height,
            refresh_hz,
            windowed: self.session.windowed,
            video_memory_mb: None,
        }
    }

    fn poll(&mut self, wait: Option<Duration>, events: &mut Vec<InputEvent>) {
        let deadline = wait.map(|wait| Instant::now() + wait);
        let first = events.len();
        // Events that mean nothing to the UI (joystick twins of pad events, window exposure) do not end the wait.
        while events.len() == first {
            let pump = &mut self.session.pump;
            let event = match deadline {
                None => pump.wait_event(),
                Some(deadline) => {
                    let left = deadline.saturating_duration_since(Instant::now());
                    // Rounded up, so that a wait below a millisecond does not turn into a busy loop;
                    // SDL takes an i32, where -1 would mean forever.
                    let millis = left.as_micros().div_ceil(1000).min(i32::MAX as u128);
                    match pump.wait_event_timeout_ms(millis as u32) {
                        Some(event) => event,
                        None => break,
                    }
                }
            };
            self.session.add_event(event, events);
            while let Some(event) = self.session.pump.poll_event() {
                self.session.add_event(event, events);
            }
        }
        if events[first..].contains(&InputEvent::Woken) {
            self.seed.wake.pending.store(false, Ordering::SeqCst);
        }
    }

    fn waker(&self) -> Arc<dyn Fn() + Send + Sync> {
        let wake = self.seed.wake.clone();
        Arc::new(move || wake.wake())
    }

    fn create_texture(
        &mut self,
        bitmap: &Bitmap,
        sampling: Sampling,
    ) -> Result<TextureId, DisplayError> {
        let (width, height) = (bitmap.width, bitmap.height);
        let row = width as usize * 4;
        if row == 0 || height == 0 || bitmap.pixels.len() != row * height as usize {
            return Err(DisplayError::Failed(format!(
                "bitmap of {width}×{height} with {} bytes",
                bitmap.pixels.len()
            )));
        }
        let mut texture = self
            .session
            .creator
            .create_texture_static(PixelFormat::RGBA32, width, height)
            .map_err(|e| DisplayError::Failed(e.to_string()))?;
        if let Err(error) = texture.update(None, &bitmap.pixels, row) {
            // SAFETY: the renderer that made the texture is alive, and the texture is not used again.
            unsafe { texture.destroy() };
            return Err(DisplayError::Failed(error.to_string()));
        }
        // Our bitmaps are premultiplied; the sdl3 crate has no name for this blend mode.
        // SAFETY: the texture was just created by the live renderer.
        let premultiplied = unsafe {
            sdl3::sys::render::SDL_SetTextureBlendMode(
                texture.raw(),
                sdl3::sys::blendmode::SDL_BLENDMODE_BLEND_PREMULTIPLIED,
            )
        };
        if !premultiplied {
            log::warn!("no premultiplied blending: {}", sdl3::get_error());
        }
        texture.set_scale_mode(match sampling {
            Sampling::Nearest => ScaleMode::Nearest,
            Sampling::Linear => ScaleMode::Linear,
        });
        let id = TextureId(self.seed.take_id());
        self.session.textures.insert(id, texture);
        Ok(id)
    }

    fn drop_texture(&mut self, texture: TextureId) {
        if let Some(texture) = self.session.textures.remove(&texture) {
            // SAFETY: the renderer that made the texture is alive, and the texture left the map.
            unsafe { texture.destroy() };
        }
    }

    fn begin(&mut self, clear: Colour) {
        let canvas = &mut self.session.canvas;
        canvas.set_clip_rect(None);
        canvas.set_draw_color(Color::RGBA(clear.r, clear.g, clear.b, clear.a));
        canvas.clear();
    }

    fn clip(&mut self, area: Option<PixelRect>) {
        // SDL clips to whole pixels: each edge goes to the nearest pixel border.
        let clip = match area {
            None => ClippingRect::None,
            Some(area) => {
                let (left, top) = (area.x.round(), area.y.round());
                let right = (area.x + area.width).round();
                let bottom = (area.y + area.height).round();
                if right <= left || bottom <= top {
                    ClippingRect::Zero
                } else {
                    let (width, height) = ((right - left) as u32, (bottom - top) as u32);
                    ClippingRect::Some(Rect::new(left as i32, top as i32, width, height))
                }
            }
        };
        self.session.canvas.set_clip_rect(clip);
    }

    fn draw(&mut self, quad: &Quad) {
        let Some(texture) = self.session.textures.get_mut(&quad.texture) else {
            log::debug!("draw: no texture {}", quad.texture.0);
            return;
        };
        // The texture is premultiplied, so the tint's colour is scaled by the same alpha as the texture.
        let tint = quad.tint;
        let alpha = quad.opacity.clamp(0.0, 1.0) * f32::from(tint.a) / 255.0;
        let scale = |channel: u8| (f32::from(channel) * alpha).round() as u8;
        texture.set_color_mod(scale(tint.r), scale(tint.g), scale(tint.b));
        texture.set_alpha_mod((alpha * 255.0).round() as u8);
        let rect = |r: PixelRect| FRect::new(r.x, r.y, r.width, r.height);
        if let Err(error) = self
            .session
            .canvas
            .copy(texture, rect(quad.source), rect(quad.target))
        {
            log::debug!("draw: {error}");
        }
    }

    fn fill(&mut self, area: PixelRect, colour: Colour) {
        let canvas = &mut self.session.canvas;
        canvas.set_draw_color(Color::RGBA(colour.r, colour.g, colour.b, colour.a));
        let rect = FRect::new(area.x, area.y, area.width, area.height);
        if let Err(error) = canvas.fill_rect(rect) {
            log::debug!("fill: {error}");
        }
    }

    fn present(&mut self) {
        self.session.canvas.present();
    }

    fn set_fullscreen(&mut self, on: bool) {
        if !self.session.windowed {
            return;
        }
        if let Err(error) = self.session.canvas.window_mut().set_fullscreen(on) {
            log::warn!("full screen {on}: {error}");
            return;
        }
        self.seed.options.fullscreen = on;
    }

    /// `SDL_ShowOpenFolderDialog`: on Linux through the desktop portal, else zenity; without
    /// either, `then` hears an error.
    fn choose_folders(&mut self, start: Option<&Path>, many: bool, then: FolderAnswer) {
        // SDL panics on a start that is no UTF-8.
        let start = start.filter(|start| start.to_str().is_some());
        let window = self.session.canvas.window();
        show_open_folder_dialog(
            start,
            many,
            window,
            Box::new(move |chosen, _| {
                then(match chosen {
                    Ok(folders) => Ok(folders),
                    Err(DialogError::Canceled) => Ok(Vec::new()),
                    Err(error) => Err(DisplayError::Unavailable(error.to_string())),
                })
            }),
        );
    }

    fn gamepads(&self) -> Vec<GamepadInfo> {
        self.session
            .pads
            .iter()
            .map(|pad| pad.info.clone())
            .collect()
    }

    fn load_sound(&mut self, wav: &[u8]) -> Result<SoundId, DisplayError> {
        let failed = |error: sdl3::Error| DisplayError::Failed(error.to_string());
        let mut stream = IOStream::from_bytes(wav).map_err(failed)?;
        let wav = AudioSpecWAV::load_wav_rw(&mut stream).map_err(failed)?;
        let id = SoundId(self.seed.take_id());
        let spec = AudioSpec::new(
            Some(wav.freq),
            Some(i32::from(wav.channels)),
            Some(wav.format),
        );
        let samples = wav.buffer().to_vec();
        self.seed.sounds.insert(id, Sound { spec, samples });
        Ok(id)
    }

    fn play(&mut self, sound: SoundId) {
        let (Some(audio), Some(sound_data)) = (&self.session.audio, self.seed.sounds.get(&sound))
        else {
            return;
        };
        let stream = match self.session.streams.entry(sound) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                let stream = audio
                    .subsystem
                    .new_stream(Some(&sound_data.spec), None)
                    .and_then(|stream| audio.device.bind_stream(&stream).map(|()| stream));
                match stream {
                    Ok(stream) => entry.insert(stream),
                    Err(error) => {
                        log::warn!("sound {}: {error}", sound.0);
                        return;
                    }
                }
            }
        };
        // Starts the sound again if it still plays.
        let played = stream
            .clear()
            .and_then(|()| stream.put_data(&sound_data.samples))
            .and_then(|()| stream.flush());
        if let Err(error) = played {
            log::warn!("sound {}: {error}", sound.0);
        }
    }

    fn release(self: Box<Self>) -> Box<dyn DisplaySeed> {
        let Sdl3Display { session, mut seed } = *self;
        if session.windowed && !seed.options.fullscreen {
            let window = session.canvas.window();
            let ((x, y), (width, height)) = (window.position(), window.size());
            seed.placement = Some(Placement {
                x,
                y,
                width,
                height,
            });
        }
        // Quits SDL: no window, DRM device, input device or sound device stays open.
        drop(session);
        Box::new(seed)
    }
}

/// What remains of a released `Sdl3Display`, and what it needs to show itself again.
pub(crate) struct Seed {
    pub options: Sdl3Options,
    pub mappings: Mappings,
    /// The desktop window's place and size when it was released, outside full screen.
    pub placement: Option<Placement>,
    sounds: HashMap<SoundId, Sound>,
    /// Texture and sound ids; unique also across `release` and `acquire`.
    next_id: u32,
    pub wake: Arc<Wake>,
}

impl Seed {
    fn show(self: Box<Self>) -> Result<Sdl3Display, (DisplayError, Box<Seed>)> {
        match DisplaySession::open(&self) {
            Ok(session) => Ok(Sdl3Display {
                session,
                seed: *self,
            }),
            Err(error) => Err((error, self)),
        }
    }

    fn take_id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id - 1
    }
}

impl DisplaySeed for Seed {
    fn acquire(self: Box<Self>) -> Result<Box<dyn Display>, (DisplayError, Box<dyn DisplaySeed>)> {
        match self.show() {
            Ok(display) => Ok(Box::new(display)),
            Err((error, seed)) => Err((error, seed)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Placement {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// A loaded sound: SDL converts the samples to the device's format while playing.
struct Sound {
    spec: AudioSpec,
    samples: Vec<u8>,
}

/// Ends a waiting `poll` from any thread by queueing an SDL user event; works across `release` and `acquire`.
#[derive(Default)]
pub(crate) struct Wake {
    /// Set while SDL runs. The lock keeps SDL from quitting while an event is pushed.
    sender: Mutex<Option<EventSender>>,
    /// A wake event is queued, or due at the next start.
    pending: AtomicBool,
}

impl Wake {
    /// The SDL event type of the wake event (the first user event type; nothing else in the process registers one).
    pub const EVENT: u32 = sdl3::sys::events::SDL_EVENT_USER.0;

    pub fn wake(&self) {
        if self.pending.swap(true, Ordering::SeqCst) {
            return;
        }
        if let Some(sender) = self
            .sender
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
        {
            self.push(sender);
        }
    }

    /// SDL runs from now on; queues a wake event that came while it did not.
    pub fn start(&self, sender: EventSender) {
        let mut slot = self.sender.lock().unwrap_or_else(PoisonError::into_inner);
        if self.pending.load(Ordering::SeqCst) {
            self.push(&sender);
        }
        *slot = Some(sender);
    }

    pub fn stop(&self) {
        *self.sender.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    fn push(&self, sender: &EventSender) {
        let event = Event::User {
            timestamp: 0,
            window_id: 0,
            type_: Wake::EVENT,
            code: 0,
            data1: ptr::null_mut(),
            data2: ptr::null_mut(),
        };
        if let Err(error) = sender.push_event(event) {
            log::warn!("wake: {error}");
            self.pending.store(false, Ordering::SeqCst);
        }
    }
}
