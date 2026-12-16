use serde::{Deserialize, Serialize};

/// A button of a game controller, named by its place (SDL's gamepad layout).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PadButton {
    /// A on THEGAMEPAD and Xbox pads.
    South,
    /// B on THEGAMEPAD and Xbox pads.
    East,
    West,
    North,
    Back,
    /// HOME.
    Guide,
    /// MENU.
    Start,
    LeftStick,
    RightStick,
    LeftShoulder,
    RightShoulder,
    LeftTrigger,
    RightTrigger,
    DpadUp,
    DpadDown,
    DpadLeft,
    DpadRight,
    Misc,
}
