//! Input: actions, and the input mapper that turns the events of pads, keyboard and mouse into them.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use arl_core::ConfirmButton;
use arl_observable::Value;

use crate::{GamepadInfo, InputEvent, Key, MouseButton, PadAxis, PadButton, PadId};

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
    /// No key gives it (F11 is Amiberry's quit key); Settings › Screen has the switch.
    Fullscreen,
    Quit,
    Text(char),
    /// Deletes the last letter in text entry (Backspace).
    Delete,
    /// A pointer position in scene units.
    Point(f32, f32),
    Click,
    /// Whole notches; positive is away from the user (up).
    Wheel(i32),
}

impl Action {
    /// Actions that repeat while their button, key or stick is held.
    fn repeats(self) -> bool {
        matches!(
            self,
            Action::Up
                | Action::Down
                | Action::Left
                | Action::Right
                | Action::PageUp
                | Action::PageDown
                | Action::Delete
        )
    }
}

/// The kind of input device; the hint bar shows the glyphs of the one used last.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InputDevice {
    /// THEGAMEPAD or THEJOYSTICK: letters A, B, X, Y, L, R, M, H.
    TheGamepad,
    /// Any other pad, mapped by position like an Xbox pad.
    Xbox,
    Keyboard,
    Mouse,
}

impl InputDevice {
    /// The kind of a connected pad: one of Retro Games, or else the Xbox layout.
    fn of(pad: &GamepadInfo) -> InputDevice {
        const RETRO_GAMES: u16 = 0x1c59;
        if pad.vendor == RETRO_GAMES {
            InputDevice::TheGamepad
        } else {
            InputDevice::Xbox
        }
    }
}

/// Hold the confirm button this long for `Back` (`ux.md` 5).
const HOLD: Duration = Duration::from_millis(700);

/// Turns input events into actions: the left stick as D-pad, the repeat timing, the confirm button
/// acting on release and giving `Back` when held, the "Confirm with" setting, the device used last.
///
/// THEGAMEPAD and Xbox-style pads share one mapping: the display reports buttons by their place in
/// SDL's gamepad layout, so the kind of pad only chooses the glyphs.
pub struct InputMapper {
    confirm: ConfirmButton,
    text_entry: bool,
    /// Pixels per scene unit, and the scene's top-left corner in pixels.
    screen: (f32, f32, f32),
    pads: HashMap<PadId, InputDevice>,
    sticks: HashMap<PadId, Stick>,
    /// The action that repeats while its source is held.
    held: Option<Held>,
    /// The confirm button and when it went down, until it is released or the hold gives `Back`.
    accept: Option<(Source, Instant)>,
    /// Wheel movement short of a whole notch.
    wheel: f32,
    device: Value<InputDevice>,
    repeating: Value<bool>,
    pressed: Value<bool>,
}

/// What gave an action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    Key(Key),
    Button(PadId, PadButton),
    Stick(PadId),
}

impl Source {
    fn is_of(self, pad: PadId) -> bool {
        match self {
            Source::Key(_) => false,
            Source::Button(of, _) | Source::Stick(of) => of == pad,
        }
    }
}

struct Held {
    source: Source,
    action: Action,
    next: Instant,
    repeats: u32,
}

/// A left stick and the direction it gives.
#[derive(Default)]
struct Stick {
    x: f32,
    y: f32,
    direction: Option<Action>,
}

impl InputMapper {
    pub fn new() -> InputMapper {
        InputMapper {
            confirm: ConfirmButton::Bottom,
            text_entry: false,
            screen: (1.0, 0.0, 0.0),
            pads: HashMap::new(),
            sticks: HashMap::new(),
            held: None,
            accept: None,
            wheel: 0.0,
            device: Value::new(InputDevice::Keyboard),
            repeating: Value::new(false),
            pressed: Value::new(false),
        }
    }

    /// The setting "Confirm with": which face button accepts; the other one is `Back`.
    pub fn set_confirm(&mut self, confirm: ConfirmButton) {
        self.confirm = confirm;
    }

    /// In text entry Space and Backspace type instead of accepting and going back.
    pub fn set_text_entry(&mut self, on: bool) {
        self.text_entry = on;
    }

    /// Where the scene is: pixels per unit and its top-left corner in pixels, for pointer positions.
    pub fn set_screen(&mut self, scale: f32, left: f32, top: f32) {
        self.screen = (scale, left, top);
    }

    /// The kind of device used last.
    pub fn device(&self) -> &Value<InputDevice> {
        &self.device
    }

    /// True from the first repeat of a held direction or page until it is released.
    pub fn repeating(&self) -> &Value<bool> {
        &self.repeating
    }

    /// True while the confirm button is down and has not yet turned into `Back`.
    pub fn pressed(&self) -> &Value<bool> {
        &self.pressed
    }

    /// Appends the actions of `events` and those that are due at `now` (repeats, hold).
    pub fn map(&mut self, events: &[InputEvent], now: Instant, actions: &mut Vec<Action>) {
        for event in events {
            match event {
                // The display's own repeats are ignored: held actions repeat at the mapper's pace.
                InputEvent::Key { repeat: true, .. } => {}
                &InputEvent::Key { key, down, .. } => {
                    self.device.set(InputDevice::Keyboard);
                    let source = Source::Key(key);
                    match self.key_action(key) {
                        Some(action) if down => self.press(source, action, now, actions),
                        _ => self.release(source, actions),
                    }
                }
                InputEvent::Text(text) => {
                    self.device.set(InputDevice::Keyboard);
                    // Outside text entry Space accepts, so its character is not typed.
                    actions.extend(
                        text.chars()
                            .filter(|c| !c.is_control() && (self.text_entry || !c.is_whitespace()))
                            .map(Action::Text),
                    );
                }
                &InputEvent::PadButton { pad, button, down } => {
                    let source = Source::Button(pad, button);
                    match self.button_action(button) {
                        Some(action) if down => {
                            self.device.set(self.pad_kind(pad));
                            self.press(source, action, now, actions);
                        }
                        _ => self.release(source, actions),
                    }
                }
                &InputEvent::PadAxis {
                    pad,
                    axis: axis @ (PadAxis::LeftX | PadAxis::LeftY),
                    value,
                } => self.move_stick(pad, axis, value, now, actions),
                // The display reports the triggers as buttons too; the right stick has no use.
                InputEvent::PadAxis { .. } => {}
                InputEvent::PadAdded(pad) => {
                    self.pads.insert(pad.id, InputDevice::of(pad));
                }
                &InputEvent::PadRemoved(pad) => {
                    self.pads.remove(&pad);
                    self.sticks.remove(&pad);
                    if self
                        .held
                        .as_ref()
                        .is_some_and(|held| held.source.is_of(pad))
                    {
                        self.held = None;
                        self.repeating.set(false);
                    }
                    if self.accept.is_some_and(|(source, _)| source.is_of(pad)) {
                        self.accept = None;
                        self.pressed.set(false);
                    }
                }
                &InputEvent::Pointer { x, y } => {
                    self.device.set(InputDevice::Mouse);
                    let (scale, left, top) = self.screen;
                    actions.push(Action::Point((x - left) / scale, (y - top) / scale));
                }
                &InputEvent::Click { button, down } => {
                    self.device.set(InputDevice::Mouse);
                    match button {
                        MouseButton::Left if !down => actions.push(Action::Click),
                        MouseButton::Right | MouseButton::Back if !down => {
                            actions.push(Action::Back)
                        }
                        _ => {}
                    }
                }
                &InputEvent::Wheel(notches) => {
                    self.device.set(InputDevice::Mouse);
                    self.wheel += notches;
                    let whole = self.wheel.trunc();
                    if whole != 0.0 {
                        actions.push(Action::Wheel(whole as i32));
                        self.wheel -= whole;
                    }
                }
                InputEvent::Quit => actions.push(Action::Quit),
                InputEvent::Resized | InputEvent::Woken => {}
            }
        }
        if self.accept.is_some_and(|(_, since)| now >= since + HOLD) {
            self.accept = None;
            self.pressed.set(false);
            actions.push(Action::Back);
        }
        if let Some(held) = &mut self.held
            && now >= held.next
        {
            // First repeat after 350 ms (see `press`), then every 110 ms, after 10 repeats every
            // 70 ms (`ux.md` 4, row 2). Repeats the loop was too late for are skipped.
            const STEP: Duration = Duration::from_millis(110);
            const FAST: Duration = Duration::from_millis(70);
            actions.push(held.action);
            held.repeats += 1;
            held.next += if held.repeats < 10 { STEP } else { FAST };
            if held.next <= now {
                held.next = now + FAST;
            }
            self.repeating.set(true);
        }
    }

    /// How long the main loop may wait before the next repeat or the end of a hold; none if neither is due.
    pub fn wait(&self, now: Instant) -> Option<Duration> {
        let hold = self.accept.map(|(_, since)| since + HOLD);
        let repeat = self.held.as_ref().map(|held| held.next);
        hold.into_iter()
            .chain(repeat)
            .min()
            .map(|at| at.saturating_duration_since(now))
    }

    fn press(&mut self, source: Source, action: Action, now: Instant, actions: &mut Vec<Action>) {
        const FIRST: Duration = Duration::from_millis(350);
        if action == Action::Accept {
            self.accept = Some((source, now));
            self.pressed.set(true);
            return;
        }
        actions.push(action);
        if action.repeats() {
            self.held = Some(Held {
                source,
                action,
                next: now + FIRST,
                repeats: 0,
            });
            self.repeating.set(false);
        }
    }

    fn release(&mut self, source: Source, actions: &mut Vec<Action>) {
        if self.accept.is_some_and(|(down, _)| down == source) {
            self.accept = None;
            self.pressed.set(false);
            actions.push(Action::Accept);
        }
        if self.held.as_ref().is_some_and(|held| held.source == source) {
            self.held = None;
            self.repeating.set(false);
        }
    }

    /// Moves a left stick: it gives a direction like the D-pad.
    fn move_stick(
        &mut self,
        pad: PadId,
        axis: PadAxis,
        value: f32,
        now: Instant,
        actions: &mut Vec<Action>,
    ) {
        // Pushed beyond PRESS the stick acts; it ends below RELEASE, so a stick near the threshold does not flicker.
        const PRESS: f32 = 0.5;
        const RELEASE: f32 = 0.3;
        let stick = self.sticks.entry(pad).or_default();
        if axis == PadAxis::LeftX {
            stick.x = value;
        } else {
            stick.y = value;
        }
        let (x, y) = (stick.x, stick.y);
        // A direction stays while the stick leans that way; else the stronger axis decides.
        let kept = stick.direction.filter(|direction| {
            let along = match direction {
                Action::Left => -x,
                Action::Right => x,
                Action::Up => -y,
                _ => y,
            };
            along >= RELEASE
        });
        let direction = kept.or_else(|| {
            let (direction, amount) = if x.abs() >= y.abs() {
                (if x < 0.0 { Action::Left } else { Action::Right }, x.abs())
            } else {
                (if y < 0.0 { Action::Up } else { Action::Down }, y.abs())
            };
            (amount > PRESS).then_some(direction)
        });
        if direction == stick.direction {
            return;
        }
        let before = std::mem::replace(&mut stick.direction, direction);
        let source = Source::Stick(pad);
        if before.is_some() {
            self.release(source, actions);
        }
        if let Some(direction) = direction {
            self.device.set(self.pad_kind(pad));
            self.press(source, direction, now, actions);
        }
    }

    /// The kind of a pad; one not announced by `PadAdded` counts as Xbox layout.
    fn pad_kind(&self, pad: PadId) -> InputDevice {
        self.pads.get(&pad).copied().unwrap_or(InputDevice::Xbox)
    }

    /// The action of a pad button (`ux.md` 5): Start is HOME and Back is MENU, as on Xbox pads.
    fn button_action(&self, button: PadButton) -> Option<Action> {
        let (accept, back) = match self.confirm {
            ConfirmButton::Bottom => (PadButton::South, PadButton::East),
            ConfirmButton::Right => (PadButton::East, PadButton::South),
        };
        Some(match button {
            _ if button == accept => Action::Accept,
            _ if button == back => Action::Back,
            PadButton::DpadUp => Action::Up,
            PadButton::DpadDown => Action::Down,
            PadButton::DpadLeft => Action::Left,
            PadButton::DpadRight => Action::Right,
            PadButton::West => Action::View,
            PadButton::North => Action::Search,
            PadButton::LeftShoulder => Action::PreviousSection,
            PadButton::RightShoulder => Action::NextSection,
            PadButton::LeftTrigger => Action::PageUp,
            PadButton::RightTrigger => Action::PageDown,
            PadButton::Start | PadButton::Guide => Action::Home,
            PadButton::Back => Action::Menu,
            PadButton::South
            | PadButton::East
            | PadButton::LeftStick
            | PadButton::RightStick
            | PadButton::Misc => return None,
        })
    }

    /// The action of a key (`ux.md` 5). Typed characters come as `InputEvent::Text`.
    fn key_action(&self, key: Key) -> Option<Action> {
        Some(match key {
            Key::Up => Action::Up,
            Key::Down => Action::Down,
            Key::Left => Action::Left,
            Key::Right => Action::Right,
            Key::Return => Action::Accept,
            Key::Space if !self.text_entry => Action::Accept,
            Key::Escape => Action::Back,
            Key::Backspace | Key::Delete if self.text_entry => Action::Delete,
            Key::Backspace => Action::Back,
            Key::Tab => Action::Home,
            Key::PageUp => Action::PreviousSection,
            Key::PageDown => Action::NextSection,
            Key::Home => Action::First,
            Key::End => Action::Last,
            Key::Function(1) => Action::Help,
            Key::Function(3) => Action::Search,
            Key::Function(4) => Action::View,
            Key::Function(10) => Action::Menu,
            _ => return None,
        })
    }
}

impl Default for InputMapper {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests;
