use std::time::{Duration, Instant};

use arl_core::ConfirmButton;

use super::*;

const PAD: PadId = PadId(3);

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn button(button: PadButton, down: bool) -> InputEvent {
    InputEvent::PadButton {
        pad: PAD,
        button,
        down,
    }
}

fn axis(axis: PadAxis, value: f32) -> InputEvent {
    InputEvent::PadAxis {
        pad: PAD,
        axis,
        value,
    }
}

fn key(key: Key, down: bool) -> InputEvent {
    InputEvent::Key {
        key,
        down,
        repeat: false,
    }
}

/// A mapper and a clock; `at` maps events at a time after the start.
struct Script {
    mapper: InputMapper,
    start: Instant,
}

impl Script {
    fn new() -> Script {
        Script {
            mapper: InputMapper::new(),
            start: Instant::now(),
        }
    }

    fn at(&mut self, time: u64, events: &[InputEvent]) -> Vec<Action> {
        let mut actions = Vec::new();
        self.mapper.map(events, self.start + ms(time), &mut actions);
        actions
    }

    fn wait(&self, time: u64) -> Option<Duration> {
        self.mapper.wait(self.start + ms(time))
    }
}

#[test]
fn held_direction_repeats_after_350_then_every_110_and_after_10_repeats_every_70() {
    let mut script = Script::new();
    assert_eq!(
        script.at(0, &[button(PadButton::DpadDown, true)]),
        [Action::Down]
    );
    assert_eq!(script.wait(0), Some(ms(350)));
    assert!(script.at(349, &[]).is_empty());
    assert!(!script.mapper.repeating().get());
    assert_eq!(script.at(350, &[]), [Action::Down]);
    assert!(script.mapper.repeating().get());
    let mut times = vec![350];
    let mut time = 350;
    while times.len() < 13 {
        let wait = script.wait(time).unwrap().as_millis() as u64;
        time += wait;
        assert!(script.at(time - 1, &[]).is_empty());
        assert_eq!(script.at(time, &[]), [Action::Down]);
        times.push(time);
    }
    let gaps: Vec<u64> = times.windows(2).map(|pair| pair[1] - pair[0]).collect();
    assert_eq!(gaps[..9], [110; 9]);
    assert_eq!(gaps[9..], [70; 3]);
    assert!(
        script
            .at(time + 10, &[button(PadButton::DpadDown, false)])
            .is_empty()
    );
    assert!(!script.mapper.repeating().get());
    assert_eq!(script.wait(time + 10), None);
    assert!(script.at(time + 500, &[]).is_empty());
}

#[test]
fn a_late_loop_gets_one_repeat_not_a_burst() {
    let mut script = Script::new();
    script.at(0, &[key(Key::Right, true)]);
    assert_eq!(script.at(2000, &[]), [Action::Right]);
    assert!(script.at(2001, &[]).is_empty());
    // The display's own key repeats do not add actions.
    let repeat = InputEvent::Key {
        key: Key::Right,
        down: true,
        repeat: true,
    };
    assert!(script.at(2002, &[repeat]).is_empty());
}

#[test]
fn a_new_direction_takes_over_the_repeat() {
    let mut script = Script::new();
    script.at(0, &[button(PadButton::DpadLeft, true)]);
    assert_eq!(
        script.at(200, &[button(PadButton::DpadUp, true)]),
        [Action::Up]
    );
    assert!(script.at(549, &[]).is_empty());
    assert_eq!(script.at(550, &[]), [Action::Up]);
    // Releasing the older button does not stop the newer one.
    script.at(560, &[button(PadButton::DpadLeft, false)]);
    assert_eq!(script.at(660, &[]), [Action::Up]);
}

#[test]
fn accept_acts_on_release_and_hold_gives_back() {
    let mut script = Script::new();
    assert!(script.at(0, &[button(PadButton::South, true)]).is_empty());
    assert!(script.mapper.pressed().get());
    assert_eq!(
        script.at(120, &[button(PadButton::South, false)]),
        [Action::Accept]
    );
    assert!(!script.mapper.pressed().get());

    assert!(
        script
            .at(1000, &[button(PadButton::South, true)])
            .is_empty()
    );
    assert_eq!(script.wait(1000), Some(ms(700)));
    assert!(script.at(1699, &[]).is_empty());
    assert_eq!(script.at(1700, &[]), [Action::Back]);
    assert!(!script.mapper.pressed().get());
    assert!(
        script
            .at(1900, &[button(PadButton::South, false)])
            .is_empty(),
        "the release after a hold does nothing"
    );
    assert_eq!(script.wait(1900), None);

    // Enter on the keyboard behaves alike.
    script.at(3000, &[key(Key::Return, true)]);
    assert_eq!(
        script.at(3100, &[key(Key::Return, false)]),
        [Action::Accept]
    );
}

#[test]
fn confirm_with_the_right_button_swaps_accept_and_back() {
    let mut script = Script::new();
    script.mapper.set_confirm(ConfirmButton::Right);
    assert_eq!(
        script.at(0, &[button(PadButton::South, true)]),
        [Action::Back]
    );
    script.at(10, &[button(PadButton::South, false)]);
    assert!(script.at(20, &[button(PadButton::East, true)]).is_empty());
    assert_eq!(
        script.at(30, &[button(PadButton::East, false)]),
        [Action::Accept]
    );
}

#[test]
fn left_stick_acts_as_d_pad() {
    let mut script = Script::new();
    assert!(script.at(0, &[axis(PadAxis::LeftX, -0.4)]).is_empty());
    assert_eq!(script.at(10, &[axis(PadAxis::LeftX, -0.8)]), [Action::Left]);
    // Easing off a little keeps the direction (no flicker), with its repeat.
    assert!(script.at(20, &[axis(PadAxis::LeftX, -0.4)]).is_empty());
    assert_eq!(script.at(360, &[]), [Action::Left]);
    // Back to the middle releases it.
    assert!(script.at(400, &[axis(PadAxis::LeftX, 0.1)]).is_empty());
    assert!(script.at(900, &[]).is_empty());
    // Up is negative y; a diagonal keeps the direction it started with until that axis lets go.
    assert_eq!(script.at(1000, &[axis(PadAxis::LeftY, -1.0)]), [Action::Up]);
    assert!(script.at(1010, &[axis(PadAxis::LeftX, 1.0)]).is_empty());
    assert_eq!(
        script.at(1020, &[axis(PadAxis::LeftY, 0.0)]),
        [Action::Right]
    );
    assert_eq!(
        script.at(
            1030,
            &[axis(PadAxis::LeftX, 0.0), axis(PadAxis::LeftY, 0.9)]
        ),
        [Action::Down]
    );
    // The right stick does nothing; a removed pad stops its repeat.
    assert!(script.at(1040, &[axis(PadAxis::RightX, 1.0)]).is_empty());
    assert!(script.at(1050, &[InputEvent::PadRemoved(PAD)]).is_empty());
    assert!(script.at(2000, &[]).is_empty());
    assert_eq!(script.wait(2000), None);
}

#[test]
fn triggers_page_and_shoulders_change_sections() {
    let mut script = Script::new();
    // The display reports a trigger as an axis and as a button; it acts once.
    assert_eq!(
        script.at(
            0,
            &[
                axis(PadAxis::RightTrigger, 0.9),
                button(PadButton::RightTrigger, true)
            ]
        ),
        [Action::PageDown]
    );
    assert_eq!(script.at(350, &[]), [Action::PageDown]);
    assert!(
        script
            .at(360, &[button(PadButton::RightTrigger, false)])
            .is_empty()
    );
    assert!(script.at(900, &[]).is_empty());
    assert_eq!(
        script.at(1000, &[button(PadButton::LeftShoulder, true)]),
        [Action::PreviousSection]
    );
    assert!(script.at(1400, &[]).is_empty(), "sections do not repeat");
    assert_eq!(
        script.at(1500, &[button(PadButton::Start, true)]),
        [Action::Home]
    );
    assert_eq!(
        script.at(1510, &[button(PadButton::Back, true)]),
        [Action::Menu]
    );
}

#[test]
fn keyboard_outside_and_inside_text_entry() {
    let mut script = Script::new();
    let text = |s: &str| InputEvent::Text(s.into());
    assert_eq!(script.at(0, &[key(Key::Escape, true)]), [Action::Back]);
    assert_eq!(script.at(10, &[key(Key::Backspace, true)]), [Action::Back]);
    assert_eq!(
        script.at(20, &[key(Key::Function(3), true)]),
        [Action::Search]
    );
    assert_eq!(script.at(30, &[key(Key::Tab, true)]), [Action::Home]);
    assert_eq!(script.at(40, &[key(Key::End, true)]), [Action::Last]);
    // Space accepts on release and types nothing; letters typed anywhere arrive as text.
    assert!(
        script
            .at(50, &[key(Key::Space, true), text(" ")])
            .is_empty()
    );
    assert_eq!(script.at(60, &[key(Key::Space, false)]), [Action::Accept]);
    assert_eq!(
        script.at(70, &[key(Key::Char('t'), true), text("t")]),
        [Action::Text('t')]
    );

    script.mapper.set_text_entry(true);
    assert_eq!(
        script.at(100, &[key(Key::Space, true), text(" ")]),
        [Action::Text(' ')]
    );
    assert!(script.at(110, &[key(Key::Space, false)]).is_empty());
    assert_eq!(
        script.at(120, &[key(Key::Backspace, true)]),
        [Action::Delete]
    );
    assert_eq!(
        script.at(470, &[]),
        [Action::Delete],
        "held Backspace repeats"
    );
    script.at(480, &[key(Key::Backspace, false)]);
    assert_eq!(script.at(490, &[key(Key::Escape, true)]), [Action::Back]);
}

#[test]
fn device_used_last_and_pads_of_retro_games() {
    let mut script = Script::new();
    let device = |script: &Script| script.mapper.device().get();
    let pad = |id, vendor| GamepadInfo {
        id: PadId(id),
        name: "pad".into(),
        vendor,
        product: 0x0026,
    };
    script.at(
        0,
        &[
            InputEvent::PadAdded(pad(1, 0x1c59)),
            InputEvent::PadAdded(pad(2, 0x045e)),
        ],
    );
    assert_eq!(device(&script), InputDevice::Keyboard);
    script.at(
        10,
        &[InputEvent::PadButton {
            pad: PadId(1),
            button: PadButton::North,
            down: true,
        }],
    );
    assert_eq!(device(&script), InputDevice::TheGamepad);
    script.at(
        20,
        &[InputEvent::PadButton {
            pad: PadId(2),
            button: PadButton::North,
            down: true,
        }],
    );
    assert_eq!(device(&script), InputDevice::Xbox);
    // A stick resting near the middle does not count as use.
    script.at(
        30,
        &[InputEvent::PadAxis {
            pad: PadId(1),
            axis: PadAxis::LeftX,
            value: 0.2,
        }],
    );
    assert_eq!(device(&script), InputDevice::Xbox);
    script.at(40, &[key(Key::Up, true)]);
    assert_eq!(device(&script), InputDevice::Keyboard);
    script.at(50, &[InputEvent::Wheel(1.0)]);
    assert_eq!(device(&script), InputDevice::Mouse);
}

#[test]
fn mouse_points_in_scene_units_clicks_on_release_and_counts_notches() {
    let mut script = Script::new();
    script.mapper.set_screen(0.5, 100.0, 0.0);
    assert_eq!(
        script.at(0, &[InputEvent::Pointer { x: 200.0, y: 540.0 }]),
        [Action::Point(200.0, 1080.0)]
    );
    let click = |button, down| InputEvent::Click { button, down };
    assert!(script.at(10, &[click(MouseButton::Left, true)]).is_empty());
    assert_eq!(
        script.at(20, &[click(MouseButton::Left, false)]),
        [Action::Click]
    );
    assert_eq!(
        script.at(30, &[click(MouseButton::Right, false)]),
        [Action::Back]
    );
    // The back side button is B as well.
    assert_eq!(
        script.at(35, &[click(MouseButton::Back, false)]),
        [Action::Back]
    );
    assert!(script.at(40, &[InputEvent::Wheel(0.6)]).is_empty());
    assert_eq!(script.at(50, &[InputEvent::Wheel(0.6)]), [Action::Wheel(1)]);
    assert_eq!(
        script.at(60, &[InputEvent::Wheel(-2.0)]),
        [Action::Wheel(-1)]
    );
    assert_eq!(script.at(70, &[InputEvent::Quit]), [Action::Quit]);
}
