//! Widgets: structs that own scene nodes and subscriptions.

use crate::{Action, NodeId, Ui};

pub mod activity;
pub mod back;
pub mod backdrop;
pub mod badge;
pub mod button;
pub mod dialog;
pub mod download_button;
pub mod folder_picker;
pub mod grid;
pub mod hintbar;
pub mod index_bar;
pub mod keyboard;
pub mod location;
pub mod marquee;
pub mod notice_view;
pub mod panel;
pub mod progress;
pub mod progress_ring;
pub mod rom_dialog;
pub mod row;
pub mod states;
pub mod switch;
pub mod tile;
pub mod toast;
pub mod topbar;

/// A part of a screen that owns nodes, reacts to actions and moves the focus.
pub trait Widget {
    fn root(&self) -> NodeId;
    /// Applies what the widget's observers recorded to the scene.
    fn update(&mut self, _ui: &mut Ui) {}
    fn act(&mut self, _action: &Action, _ui: &mut Ui) -> Handled {
        Handled::No
    }
    /// Moves the focus inside the widget, or reports that it is at the edge.
    fn focus(&mut self, _direction: Direction, _ui: &mut Ui) -> FocusMove {
        FocusMove::Edge
    }
}

/// Whether a widget used an action.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Handled {
    Yes,
    No,
}

/// A direction of focus movement.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

/// The result of a focus move.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FocusMove {
    Moved,
    /// The focus is at the edge in that direction; the parent decides.
    Edge,
}
