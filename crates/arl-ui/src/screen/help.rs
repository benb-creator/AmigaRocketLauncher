//! Help (`ux.md` 2.8, 5): what each button does, for each kind of input device. It opens on the device
//! used last; Left and Right, or L and R, show another one.

use arl_core::ConfirmButton;
use arl_media::text::Fit;

use super::{Hint, Screen, Transition, canvas_width};
use crate::anim::{Animation, Target};
use crate::text::Label;
use crate::texts::{Texts, Word};
use crate::widget::back::{BackButton, BackUse};
use crate::widget::button::{Button, Look, add_rect, set_position};
use crate::{Action, InputDevice, NodeId, NodeKind, Ui, theme};

/// The button overview.
pub struct HelpScreen {
    texts: Texts,
    confirm: ConfirmButton,
    root: NodeId,
    back: BackButton,
    title: Label,
    /// One per device of `DEVICES`; the one shown has the focus.
    tabs: Vec<Button>,
    tab: usize,
    /// Holds the rows of the device shown.
    table: NodeId,
    /// What, and the button for it.
    rows: Vec<[Label; 2]>,
}

impl HelpScreen {
    const DEVICES: [InputDevice; 4] = [
        InputDevice::TheGamepad,
        InputDevice::Xbox,
        InputDevice::Keyboard,
        InputDevice::Mouse,
    ];
    const TITLE_Y: f32 = 96.0;
    const TABS_Y: f32 = 190.0;
    const TABLE_Y: f32 = 300.0;
    const ROW_PITCH: f32 = 48.0;
    /// Where the buttons start, right of the words.
    const BUTTON_X: f32 = 720.0;

    pub fn new(ui: &mut Ui) -> HelpScreen {
        let texts = Texts::new(ui.texts().language());
        let confirm = ui.app().settings().controllers.confirm_with.value().get();
        let used = ui.input().device().get();
        let scene = ui.scene();
        let parent = scene.root();
        let root = scene.add(parent, NodeKind::Group);
        add_rect(
            scene,
            root,
            theme::BG,
            [0.0, 0.0, theme::MAX_WIDTH, theme::HEIGHT],
        );
        let place = BackButton::beside_title(Self::TITLE_Y, theme::DISPLAY_L);
        let back = BackButton::new(scene, root, place);
        let mut title = Label::new(scene, root, theme::DISPLAY_L, Fit::default());
        title.set_text(ui, texts.get(Word::Help), None);
        set_position(ui.scene(), title.root(), BackButton::TITLE_X, Self::TITLE_Y);
        let mut x = theme::SAFE_X;
        let tabs = Self::DEVICES
            .iter()
            .map(|&device| {
                let word = match device {
                    InputDevice::TheGamepad => Word::TheGamepad,
                    InputDevice::Xbox => Word::XboxPad,
                    InputDevice::Keyboard => Word::Keyboard,
                    InputDevice::Mouse => Word::Mouse,
                };
                let button = Button::new(ui, root, texts.get(word), Look::FLAT);
                set_position(ui.scene(), button.root(), x, Self::TABS_Y);
                x += button.width() + theme::SPACE[2];
                button
            })
            .collect();
        let table = ui.scene().add(root, NodeKind::Group);
        let mut help = HelpScreen {
            texts,
            confirm,
            root,
            back,
            title,
            tabs,
            tab: 0,
            table,
            rows: Vec::new(),
        };
        let tab = Self::DEVICES
            .iter()
            .position(|&device| device == used)
            .unwrap_or(0);
        help.set_tab(ui, tab);
        help
    }

    /// The device shown.
    pub fn device(&self) -> InputDevice {
        Self::DEVICES[self.tab]
    }

    /// Shows the buttons of another device.
    fn set_tab(&mut self, ui: &mut Ui, tab: usize) {
        if tab == self.tab && !self.rows.is_empty() {
            return;
        }
        self.tabs[self.tab].set_focus(ui, false);
        self.tabs[tab].set_focus(ui, true);
        self.tab = tab;
        for row in self.rows.drain(..) {
            for label in row {
                ui.scene().remove(label.root());
            }
        }
        let fit = Fit {
            width: canvas_width(ui.scene()) - 2.0 * theme::SAFE_X - Self::BUTTON_X,
            lines: 1,
            ..Fit::default()
        };
        let mut y = Self::TABLE_Y;
        for (word, keys) in self.lines(self.device()) {
            let row = [
                (self.texts.get(word), theme::BODY, theme::TEXT_DIM, 0.0),
                (keys.as_str(), theme::BUTTON, theme::TEXT, Self::BUTTON_X),
            ]
            .map(|(text, style, colour, x)| {
                let scene = ui.scene();
                let mut label = Label::new(scene, self.table, style, fit.clone());
                label.set_colour(scene, colour);
                label.set_text(ui, text, None);
                set_position(ui.scene(), label.root(), theme::SAFE_X + x, y);
                label
            });
            self.rows.push(row);
            y += Self::ROW_PITCH;
        }
    }

    /// What each button does on `device`; things the device has no button for are left out.
    fn lines(&self, device: InputDevice) -> Vec<(Word, String)> {
        let texts = &self.texts;
        let word = |word| texts.get(word).to_string();
        let (a, b) = match self.confirm {
            ConfirmButton::Bottom => ("A", "B"),
            ConfirmButton::Right => ("B", "A"),
        };
        let top_bar = |item| texts.fill(Word::InTopBar, &[texts.get(item)]);
        match device {
            InputDevice::TheGamepad | InputDevice::Xbox => {
                let gamepad = device == InputDevice::TheGamepad;
                let (moves, home, menu, l, r) = match gamepad {
                    true => (Word::DPad, "HOME", "MENU", "L", "R"),
                    false => (Word::DPadOrStick, "Start", "Back", "LB", "RB"),
                };
                let mut lines = vec![
                    (Word::Move, word(moves)),
                    (Word::Select, a.to_string()),
                    (Word::Back, texts.fill(Word::OrHold, &[b, a])),
                    (Word::ViewPanel, "X".to_string()),
                    (Word::Search, "Y".to_string()),
                    (Word::PreviousNextSection, format!("{l} / {r}")),
                    (Word::BrowseBy, home.to_string()),
                    (Word::Menu, menu.to_string()),
                ];
                if !gamepad {
                    lines.push((Word::ScreenUpDown, "LT / RT".to_string()));
                }
                lines.push((Word::QuitGame, format!("{home} + {menu}")));
                lines.push((Word::NextDisk, format!("{home} + {r}")));
                lines
            }
            InputDevice::Keyboard => vec![
                (Word::Move, word(Word::ArrowKeys)),
                (Word::Select, word(Word::EnterOrSpace)),
                (Word::Back, word(Word::EscOrBackspace)),
                (Word::ViewPanel, "F4".to_string()),
                (Word::Search, word(Word::SearchKeys)),
                (Word::PreviousNextSection, "Page Up / Page Down".to_string()),
                (Word::BrowseBy, "Tab".to_string()),
                (Word::Menu, "F10".to_string()),
                (Word::FirstLast, "Home / End".to_string()),
                (Word::Help, "F1".to_string()),
                (
                    Word::QuitGame,
                    texts.fill(Word::QuitKeysHelp, &["F11", "F12"]),
                ),
            ],
            InputDevice::Mouse => vec![
                (Word::Move, word(Word::Pointing)),
                (Word::Select, word(Word::LeftButton)),
                (Word::Back, word(Word::MouseBack)),
                (Word::ViewPanel, top_bar(Word::View)),
                (Word::Search, top_bar(Word::Search)),
                (Word::PreviousNextSection, word(Word::Wheel)),
                (Word::BrowseBy, top_bar(Word::BrowseBy)),
                (Word::Menu, top_bar(Word::Menu)),
            ],
        }
    }
}

impl Screen for HelpScreen {
    fn root(&self) -> NodeId {
        self.root
    }

    fn enter(&mut self, ui: &mut Ui) {
        ui.scene().node(self.root).opacity = 0.0;
        ui.animator()
            .animate(self.root, Target::Opacity(1.0), Animation::SearchIn);
    }

    fn leave(&mut self, ui: &mut Ui) {
        ui.animator()
            .animate(self.root, Target::Opacity(0.0), Animation::SwitchOut);
    }

    fn update(&mut self, ui: &mut Ui) {
        self.title.update(ui);
        for tab in &mut self.tabs {
            tab.update(ui);
        }
        for label in self.rows.iter_mut().flatten() {
            label.update(ui);
        }
    }

    fn act(&mut self, action: &Action, ui: &mut Ui) -> Transition {
        let last = Self::DEVICES.len() - 1;
        // Nothing is above the tabs: Up reaches the Back button; the tab shown looks focused again
        // when the button lets the focus go.
        let used = self.back.act(action, ui, true);
        let on_back = self.back.is_focused();
        if on_back == self.tabs[self.tab].is_focused() {
            self.tabs[self.tab].set_focus(ui, !on_back);
        }
        match used {
            BackUse::Back => return Transition::Pop,
            BackUse::Used => return Transition::Stay,
            BackUse::Pass => {}
        }
        match action {
            Action::Left | Action::PreviousSection => self.set_tab(ui, self.tab.saturating_sub(1)),
            Action::Right | Action::NextSection => self.set_tab(ui, (self.tab + 1).min(last)),
            Action::Point(x, y) => {
                if let Some(tab) =
                    (self.tabs.iter()).position(|tab| tab.contains(ui.scene(), (*x, *y)))
                {
                    self.set_tab(ui, tab);
                }
            }
            Action::Back => return Transition::Pop,
            Action::Fullscreen => return Transition::Pass,
            _ => {}
        }
        Transition::Stay
    }

    fn hints(&self) -> Vec<Hint> {
        let hints = match self.back.is_focused() {
            true => vec![(Action::Accept, Word::Close), (Action::Back, Word::Close)],
            false => vec![
                (Action::Left, Word::Device),
                (Action::Right, Word::Device),
                (Action::Back, Word::Close),
            ],
        };
        hints
            .into_iter()
            .map(|(action, word)| Hint {
                action,
                label: self.texts.get(word),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::settings::tests::Bench;

    #[test]
    fn help_shows_the_buttons_of_each_device() {
        let mut bench = Bench::new("help");
        let mut help = HelpScreen::new(&mut bench.ui);
        help.enter(&mut bench.ui);
        let texts = |help: &HelpScreen| -> Vec<String> {
            help.rows
                .iter()
                .map(|[what, keys]| format!("{}: {}", what.text(), keys.text()))
                .collect()
        };
        // It opens on the device used last; Left goes to the first.
        assert_eq!(help.device(), bench.ui.input().device().get());
        for _ in 0..4 {
            help.act(&Action::Left, &mut bench.ui);
        }
        assert_eq!(help.device(), InputDevice::TheGamepad, "stays at the first");
        let pad = texts(&help);
        assert!(pad.iter().any(|line| line.contains("Back: B, or hold A")));
        assert!(pad.iter().any(|line| line.contains("HOME + MENU")));
        assert!(!pad.iter().any(|line| line.contains("LT")), "no triggers");

        help.act(&Action::Right, &mut bench.ui);
        assert_eq!(help.device(), InputDevice::Xbox);
        assert!(texts(&help).iter().any(|line| line.contains("LT / RT")));
        help.act(&Action::NextSection, &mut bench.ui);
        help.act(&Action::Right, &mut bench.ui);
        help.act(&Action::Right, &mut bench.ui);
        assert_eq!(help.device(), InputDevice::Mouse, "stays at the last");
        let mouse = texts(&help);
        assert!(mouse.iter().any(|line| line.contains("in the top bar")));
        assert!(mouse.iter().any(|line| line.contains("back button")));
        help.act(&Action::Left, &mut bench.ui);
        assert_eq!(help.device(), InputDevice::Keyboard);
        assert!(texts(&help).iter().any(|line| line.contains("F1")));

        // "Confirm with" the right button swaps A and B.
        let settings = bench.ui.app().settings().clone();
        settings.controllers.confirm_with.set(ConfirmButton::Right);
        let mut help = HelpScreen::new(&mut bench.ui);
        for _ in 0..4 {
            help.act(&Action::Left, &mut bench.ui);
        }
        assert!(
            texts(&help)
                .iter()
                .any(|line| line.contains("Back: A, or hold B"))
        );
    }

    #[test]
    fn b_closes_help_and_help_does_not_open_again() {
        let mut bench = Bench::new("help-close");
        let mut help = HelpScreen::new(&mut bench.ui);
        assert!(matches!(
            help.act(&Action::Help, &mut bench.ui),
            Transition::Stay
        ));
        assert!(matches!(
            help.act(&Action::Menu, &mut bench.ui),
            Transition::Stay
        ));
        assert!(matches!(
            help.act(&Action::Fullscreen, &mut bench.ui),
            Transition::Pass
        ));
        assert!(matches!(
            help.act(&Action::Back, &mut bench.ui),
            Transition::Pop
        ));
        // The Back button: Up takes the focus from the tab, Down gives it back, A goes back.
        help.act(&Action::Up, &mut bench.ui);
        assert!(help.back.is_focused() && !help.tabs[help.tab].is_focused());
        help.act(&Action::Down, &mut bench.ui);
        assert!(!help.back.is_focused() && help.tabs[help.tab].is_focused());
        help.act(&Action::Up, &mut bench.ui);
        assert!(matches!(
            help.act(&Action::Accept, &mut bench.ui),
            Transition::Pop
        ));
    }
}
