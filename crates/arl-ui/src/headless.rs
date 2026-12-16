// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

use arl_media::{Bitmap, Colour};

use crate::{
    Display, DisplayError, DisplayInfo, DisplaySeed, GamepadInfo, InputEvent, PixelRect, Quad,
    Sampling, SoundId, TextureId,
};

/// A display for tests: records draw calls and plays scripted input.
pub struct HeadlessDisplay {
    info: DisplayInfo,
    input: VecDeque<InputEvent>,
    drawn: Vec<Quad>,
    next_texture: u32,
}

impl HeadlessDisplay {
    pub fn new(width: u32, height: u32) -> HeadlessDisplay {
        HeadlessDisplay {
            info: DisplayInfo { width, height, refresh_hz: Some(60), windowed: false, video_memory_mb: None },
            input: VecDeque::new(),
            drawn: Vec::new(),
            next_texture: 1,
        }
    }

    /// Queues events for the next `poll()`.
    pub fn add_input(&mut self, events: Vec<InputEvent>) {
        todo!()
    }

    /// The quads of the last frame.
    pub fn drawn(&self) -> &[Quad] {
        &self.drawn
    }
}

impl Display for HeadlessDisplay {
    fn info(&self) -> DisplayInfo {
        self.info
    }

    fn poll(&mut self, wait: Option<Duration>, events: &mut Vec<InputEvent>) {
        todo!()
    }

    fn waker(&self) -> Arc<dyn Fn() + Send + Sync> {
        todo!()
    }

    fn create_texture(&mut self, bitmap: &Bitmap, sampling: Sampling) -> Result<TextureId, DisplayError> {
        todo!()
    }

    fn drop_texture(&mut self, texture: TextureId) {
        todo!()
    }

    fn begin(&mut self, clear: Colour) {
        todo!()
    }

    fn clip(&mut self, area: Option<PixelRect>) {
        todo!()
    }

    fn draw(&mut self, quad: &Quad) {
        todo!()
    }

    fn fill(&mut self, area: PixelRect, colour: Colour) {
        todo!()
    }

    fn present(&mut self) {
        todo!()
    }

    fn set_fullscreen(&mut self, on: bool) {
        todo!()
    }

    fn gamepads(&self) -> Vec<GamepadInfo> {
        todo!()
    }

    fn load_sound(&mut self, wav: &[u8]) -> Result<SoundId, DisplayError> {
        todo!()
    }

    fn play(&mut self, sound: SoundId) {
        todo!()
    }

    fn release(self: Box<Self>) -> Box<dyn DisplaySeed> {
        todo!()
    }
}

/// A released `HeadlessDisplay`.
pub struct HeadlessSeed {
    info: DisplayInfo,
}

impl DisplaySeed for HeadlessSeed {
    fn acquire(self: Box<Self>) -> Result<Box<dyn Display>, (DisplayError, Box<dyn DisplaySeed>)> {
        todo!()
    }
}
