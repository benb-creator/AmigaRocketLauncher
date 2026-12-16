//! Input: actions, the input mapper with its maps per device kind (task T18).

/// What the user wants, independent of the device.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Up,
    Down,
    Left,
    Right,
    Accept,
    Back,
    View,
    Search,
    PreviousSection,
    NextSection,
    Home,
    Menu,
    PageUp,
    PageDown,
    First,
    Last,
    Favourite,
    Help,
    Fullscreen,
    Quit,
    Text(char),
    /// A pointer position in scene units.
    Point(f32, f32),
    Click,
    Wheel(i32),
}

/// Turns input events into actions: stick as D-pad, repeat timing, hold A for Back, the device used last.
pub struct InputMapper {}
