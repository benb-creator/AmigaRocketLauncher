// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::rc::Rc;

use arl_core::App;
use arl_media::FontSet;

use crate::anim::Animator;
use crate::input::InputMapper;
use crate::texts::Texts;
use crate::texture::{MediaPool, TextureCache};
use crate::{Display, Scene};

/// The UI: owns the display, the scene and the UI services; runs the main loop.
pub struct Ui {
    app: Rc<App>,
    /// None while a game runs.
    display: Option<Box<dyn Display>>,
    scene: Scene,
    animator: Animator,
    textures: TextureCache,
    media: MediaPool,
    fonts: FontSet,
    input: InputMapper,
    texts: Texts,
}

impl Ui {
    pub fn new(app: Rc<App>, display: Box<dyn Display>) -> Ui {
        todo!()
    }

    /// The main loop; returns when the user quits.
    pub fn run(&mut self) {
        todo!()
    }

    pub fn app(&self) -> &Rc<App> {
        &self.app
    }

    pub fn scene(&mut self) -> &mut Scene {
        &mut self.scene
    }

    pub fn animator(&mut self) -> &mut Animator {
        &mut self.animator
    }

    pub fn textures(&mut self) -> &mut TextureCache {
        &mut self.textures
    }

    pub fn media(&mut self) -> &mut MediaPool {
        &mut self.media
    }

    pub fn fonts(&self) -> &FontSet {
        &self.fonts
    }

    pub fn texts(&self) -> &Texts {
        &self.texts
    }
}
