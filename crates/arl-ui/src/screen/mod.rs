//! Screens and overlays (State); the `Navigator` routes actions overlay → screen → global (task T26).

use crate::{Action, Ui};

pub mod chooser;
pub mod controllers;
pub mod controls;
pub mod details;
pub mod details_sections;
pub mod emulator_settings;
pub mod first_start;
pub mod help;
pub mod launch;
pub mod library;
pub mod link_card;
pub mod panels;
pub mod reader;
pub mod search;
pub mod settings;
pub mod splash;
pub mod versions;
pub mod viewer;

/// A full screen of the UI.
pub trait Screen {
    fn enter(&mut self, ui: &mut Ui);
    fn leave(&mut self, ui: &mut Ui);
    fn update(&mut self, ui: &mut Ui);
    fn act(&mut self, action: &Action, ui: &mut Ui) -> Transition;
    fn hints(&self) -> Vec<Hint>;
}

/// A panel, dialog or list over a screen.
pub trait Overlay {
    fn enter(&mut self, ui: &mut Ui);
    fn leave(&mut self, ui: &mut Ui);
    fn update(&mut self, ui: &mut Ui);
    fn act(&mut self, action: &Action, ui: &mut Ui) -> Transition;
    fn hints(&self) -> Vec<Hint>;
}

/// What the navigator does after an action.
pub enum Transition {
    Stay,
    Push(Box<dyn Screen>),
    Pop,
    Replace(Box<dyn Screen>),
    Open(Box<dyn Overlay>),
    /// Closes the top overlay.
    Close,
}

/// One entry of the hint bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hint {
    pub action: Action,
    /// The words, from the text table.
    pub label: &'static str,
}
