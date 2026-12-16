//! `ControlsSheet` (`ux.md` 2.5): how a game is played, one tab per device (joystick or pad, mouse,
//! keyboard), each with the list "input → action"; the game's own words about its controls below. The
//! joystick and pad tabs draw the pad with the buttons the game uses lit.
//! Without data: the default joystick and "No controls known for this game".

use std::sync::Arc;

use arl_media::text::Fit;
use arl_model::{ControlDevice, Details, Game};
use arl_observable::List;

use crate::anim::{Animation, Target};
use crate::screen::controllers::{PadDrawing, Part};
use crate::screen::launch::Player;
use crate::screen::{Hint, Screen, Transition, canvas_width};
use crate::text::Label;
use crate::texts::{Texts, Word};
use crate::widget::back::{BackButton, BackUse};
use crate::widget::button::{Button, Look, add_rect, set_area, set_position};
use crate::{Action, NodeId, NodeKind, theme};

/// The controls of one device.
struct Tab {
    device: ControlDevice,
    /// Input and action.
    lines: Vec<(String, String)>,
}

/// The controls sheet.
pub struct ControlsSheet {
    tabs: Vec<Tab>,
    /// The game's own words about its controls.
    text: Option<Arc<str>>,
    tab: usize,
    nodes: Option<Nodes>,
    words: [&'static str; 2],
}

struct Nodes {
    root: NodeId,
    back: BackButton,
    title: Label,
    buttons: Vec<Button>,
    /// The labels of the tab shown.
    table: NodeId,
    labels: Vec<Label>,
    /// Right of the table on the joystick and pad tabs.
    pad: PadDrawing,
}

impl ControlsSheet {
    const DEVICES: [ControlDevice; 5] = [
        ControlDevice::Joystick,
        ControlDevice::Cd32Pad,
        ControlDevice::Mouse,
        ControlDevice::Keyboard,
        ControlDevice::LightGun,
    ];
    const TITLE_Y: f32 = 96.0;
    const TABS_Y: f32 = 190.0;
    const TABLE_Y: f32 = 300.0;
    const ROW_PITCH: f32 = 48.0;
    /// Where the actions start, right of the inputs.
    const ACTION_X: f32 = 480.0;
    /// The drawn pad's size beside the table.
    const PAD_SCALE: f32 = 0.6;

    /// The controls the game's details name, on `device`'s tab if it has one.
    pub fn new(game: &Game, details: &Details, device: Option<ControlDevice>) -> ControlsSheet {
        let lines = details.controls().snapshot();
        let mut tabs: Vec<Tab> = Self::DEVICES
            .into_iter()
            .filter(|device| {
                game.controls().contains(device) || lines.iter().any(|line| line.device == *device)
            })
            .map(|device| Tab {
                device,
                lines: (lines.iter())
                    .filter(|line| line.device == device)
                    .map(|line| (line.input.clone(), line.action.clone()))
                    .collect(),
            })
            .collect();
        if tabs.is_empty() {
            tabs.push(Tab {
                device: ControlDevice::Joystick,
                lines: Vec::new(),
            });
        }
        let tab = (tabs.iter())
            .position(|tab| Some(tab.device) == device)
            .unwrap_or(0);
        ControlsSheet {
            tabs,
            text: details.control_text(),
            tab,
            nodes: None,
            words: [""; 2],
        }
    }

    /// The device of the tab shown.
    pub fn device(&self) -> ControlDevice {
        self.tabs[self.tab].device
    }

    /// The lines shown, as text.
    #[cfg(test)]
    pub(crate) fn lines(&self) -> Vec<String> {
        (self.nodes.iter())
            .flat_map(|nodes| nodes.labels.iter())
            .map(|label| label.text().to_owned())
            .collect()
    }

    fn device_word(device: ControlDevice) -> Word {
        match device {
            ControlDevice::Joystick => Word::Joystick,
            ControlDevice::Mouse => Word::Mouse,
            ControlDevice::Keyboard => Word::Keyboard,
            ControlDevice::Cd32Pad => Word::Cd32Pad,
            ControlDevice::LightGun => Word::LightGun,
        }
    }

    /// Shows the lines of another tab.
    fn set_tab<U: Player>(&mut self, ui: &mut U, tab: usize) {
        let texts = Texts::new(ui.texts().language());
        let Some(nodes) = &mut self.nodes else {
            return;
        };
        if tab >= self.tabs.len() || (tab == self.tab && !nodes.labels.is_empty()) {
            return;
        }
        nodes.buttons[self.tab].set_focus(ui, false);
        nodes.buttons[tab].set_focus(ui, true);
        self.tab = tab;
        for label in nodes.labels.drain(..) {
            ui.scene().remove(label.root());
        }
        let shown = &self.tabs[tab];
        // Amiberry's joystick on the pad: the D-pad moves, A fires.
        let mut rows: Vec<(String, String, bool)> = Vec::new();
        let pad = matches!(
            shown.device,
            ControlDevice::Joystick | ControlDevice::Cd32Pad
        );
        // The table ends before the pad; inputs of the game's pad mapping are SDL's button names.
        let mut width = canvas_width(ui.scene()) - 2.0 * theme::SAFE_X;
        ui.scene().node(nodes.pad.root()).visible = pad;
        if pad {
            width -= Self::PAD_SCALE * PadDrawing::WIDTH + theme::SPACE[4];
            for part in Part::ALL {
                let used = matches!(
                    part,
                    Part::Up | Part::Down | Part::Left | Part::Right | Part::A
                ) || (shown.lines.iter())
                    .any(|(input, _)| input.eq_ignore_ascii_case(part.sdl()));
                let colour = if used {
                    PadDrawing::LIT
                } else {
                    PadDrawing::NEW
                };
                nodes.pad.set_colour(ui.scene(), part, colour);
            }
        }
        if pad {
            rows.push((
                texts.get(Word::ControlsDefault).to_owned(),
                String::new(),
                false,
            ));
        }
        rows.extend(
            (shown.lines.iter()).map(|(input, action)| (input.clone(), action.clone(), true)),
        );
        if shown.lines.is_empty() && self.text.is_none() {
            rows.push((
                texts.get(Word::NoControlsKnown).to_owned(),
                String::new(),
                false,
            ));
        }
        let mut y = Self::TABLE_Y;
        for (input, action, pair) in rows {
            let fit = |width| Fit {
                width,
                lines: 1,
                ..Fit::default()
            };
            let scene = ui.scene();
            let style = if pair { theme::BUTTON } else { theme::BODY };
            let mut first = Label::new(scene, nodes.table, style, fit(width));
            first.set_colour(scene, if pair { theme::TEXT } else { theme::TEXT_DIM });
            first.set_text(ui, &input, None);
            set_position(ui.scene(), first.root(), 0.0, y);
            nodes.labels.push(first);
            if pair {
                let scene = ui.scene();
                let mut second =
                    Label::new(scene, nodes.table, theme::BODY, fit(width - Self::ACTION_X));
                second.set_text(ui, &action, None);
                set_position(ui.scene(), second.root(), Self::ACTION_X, y);
                nodes.labels.push(second);
            }
            y += Self::ROW_PITCH;
        }
        if let Some(text) = &self.text {
            let fit = Fit {
                width: width.min(1400.0),
                lines: 8,
                ..Fit::default()
            };
            let scene = ui.scene();
            let mut label = Label::new(scene, nodes.table, theme::BODY, fit);
            label.set_colour(scene, theme::TEXT_DIM);
            label.set_text(ui, text, None);
            set_position(ui.scene(), label.root(), 0.0, y + theme::SPACE[2]);
            nodes.labels.push(label);
        }
    }
}

impl<U: Player + 'static> Screen<U> for ControlsSheet {
    fn root(&self) -> NodeId {
        self.nodes
            .as_ref()
            .map_or_else(NodeId::default, |nodes| nodes.root)
    }

    fn enter(&mut self, ui: &mut U) {
        if self.nodes.is_none() {
            let texts = ui.texts();
            self.words = [texts.get(Word::Device), texts.get(Word::Close)];
            let title_word = texts.get(Word::Controls);
            let names: Vec<&str> = (self.tabs.iter())
                .map(|tab| texts.get(Self::device_word(tab.device)))
                .collect();
            let scene = ui.scene();
            let width = canvas_width(scene);
            let parent = scene.root();
            let root = scene.add(parent, NodeKind::Group);
            set_area(scene, root, [0.0, 0.0, width, theme::HEIGHT]);
            add_rect(scene, root, theme::BG, [0.0, 0.0, width, theme::HEIGHT]);
            let place = BackButton::beside_title(Self::TITLE_Y, theme::DISPLAY_L);
            let back = BackButton::new(scene, root, place);
            let mut title = Label::new(scene, root, theme::DISPLAY_L, Fit::default());
            title.set_text(ui, title_word, None);
            set_position(ui.scene(), title.root(), BackButton::TITLE_X, Self::TITLE_Y);
            let mut x = theme::SAFE_X;
            let buttons = names
                .into_iter()
                .map(|name| {
                    let button = Button::new(ui, root, name, Look::FLAT);
                    set_position(ui.scene(), button.root(), x, Self::TABS_Y);
                    x += button.width() + theme::SPACE[2];
                    button
                })
                .collect();
            let table = ui.scene().add(root, NodeKind::Group);
            set_position(ui.scene(), table, theme::SAFE_X, 0.0);
            let x = width - theme::SAFE_X - Self::PAD_SCALE * PadDrawing::WIDTH;
            let pad = PadDrawing::new(ui, root, (x, Self::TABLE_Y), false);
            ui.scene().node(pad.root()).scale = Self::PAD_SCALE;
            self.nodes = Some(Nodes {
                root,
                back,
                title,
                buttons,
                table,
                labels: Vec::new(),
                pad,
            });
            self.set_tab(ui, self.tab);
        }
        let root = Screen::<U>::root(self);
        ui.scene().node(root).opacity = 0.0;
        ui.animator()
            .animate(root, Target::Opacity(1.0), Animation::SearchIn);
    }

    fn leave(&mut self, ui: &mut U) {
        let root = Screen::<U>::root(self);
        ui.animator()
            .animate(root, Target::Opacity(0.0), Animation::SwitchOut);
    }

    fn update(&mut self, ui: &mut U) {
        let Some(nodes) = &mut self.nodes else {
            return;
        };
        nodes.title.update(ui);
        for button in &mut nodes.buttons {
            button.update(ui);
        }
        for label in &mut nodes.labels {
            label.update(ui);
        }
        nodes.pad.update(ui);
    }

    fn act(&mut self, action: &Action, ui: &mut U) -> Transition<U> {
        // Nothing is above the tabs: Up reaches the Back button; the tab shown looks focused again
        // when the button lets the focus go.
        if let Some(nodes) = &mut self.nodes {
            let used = nodes.back.act(action, ui, true);
            let on_back = nodes.back.is_focused();
            if let Some(tab) = nodes.buttons.get_mut(self.tab)
                && on_back == tab.is_focused()
            {
                tab.set_focus(ui, !on_back);
            }
            match used {
                BackUse::Back => return Transition::Pop,
                BackUse::Used => return Transition::Stay,
                BackUse::Pass => {}
            }
        }
        match action {
            Action::Left | Action::PreviousSection => self.set_tab(ui, self.tab.saturating_sub(1)),
            Action::Right | Action::NextSection => self.set_tab(ui, self.tab + 1),
            Action::Point(x, y) => {
                let hit = self.nodes.as_ref().and_then(|nodes| {
                    let scene = ui.scene();
                    let point = (*x, *y);
                    (nodes.buttons.iter()).position(|button| button.contains(scene, point))
                });
                if let Some(tab) = hit {
                    self.set_tab(ui, tab);
                }
            }
            Action::Back => return Transition::Pop,
            Action::Fullscreen | Action::Quit | Action::Help => return Transition::Pass,
            _ => {}
        }
        Transition::Stay
    }

    fn hints(&self) -> Vec<Hint> {
        let [device, close] = self.words;
        let mut hints = Vec::new();
        if self
            .nodes
            .as_ref()
            .is_some_and(|nodes| nodes.back.is_focused())
        {
            hints.push(Hint {
                action: Action::Accept,
                label: close,
            });
        } else if self.tabs.len() > 1 {
            hints.push(Hint {
                action: Action::Left,
                label: device,
            });
            hints.push(Hint {
                action: Action::Right,
                label: device,
            });
        }
        hints.push(Hint {
            action: Action::Back,
            label: close,
        });
        hints
    }
}

#[cfg(test)]
mod tests {
    use arl_model::ControlLine;

    use super::*;
    use crate::Ui;
    use crate::screen::settings::tests::Bench;
    use crate::widget::download_button::tests::{copy_row, game_row};

    #[test]
    fn a_tab_per_device_and_the_default_without_data() {
        let mut bench = Bench::new("t52-controls");
        let app = bench.app();
        let (game, _) = app.library().add(
            copy_row(970, arl_model::SourceId::Device, "Games/a.hdf"),
            game_row(),
        );
        let details = Details::new(*game.id());
        let mut sheet = ControlsSheet::new(&game, &details, None);
        let ui = &mut bench.ui;
        Screen::<Ui>::enter(&mut sheet, ui);
        assert_eq!(sheet.device(), ControlDevice::Joystick);
        // Up reaches the Back button above the tabs; A on it closes the sheet.
        Screen::<Ui>::act(&mut sheet, &Action::Up, ui);
        assert_eq!(Screen::<Ui>::hints(&sheet)[0].action, Action::Accept);
        assert!(matches!(
            Screen::<Ui>::act(&mut sheet, &Action::Accept, ui),
            Transition::Pop
        ));
        let lines = sheet.lines();
        assert!(lines.iter().any(|line| line.contains("D-pad moves")));
        assert!(
            lines
                .iter()
                .any(|line| line == "No controls known for this game")
        );

        for (device, input, action) in [
            (ControlDevice::Joystick, "Fire", "Shoot"),
            (ControlDevice::Joystick, "b", "Jump"),
            (ControlDevice::Keyboard, "Space", "Smart bomb"),
        ] {
            details.controls().push(ControlLine {
                device,
                input: input.into(),
                action: action.into(),
            });
        }
        let mut sheet = ControlsSheet::new(&game, &details, Some(ControlDevice::Keyboard));
        Screen::<Ui>::enter(&mut sheet, ui);
        assert_eq!(sheet.device(), ControlDevice::Keyboard);
        assert!(sheet.lines().iter().any(|line| line == "Smart bomb"));
        let pad = &sheet.nodes.as_ref().unwrap().pad;
        assert!(!ui.scene().get(pad.root()).unwrap().visible);
        Screen::<Ui>::act(&mut sheet, &Action::Left, ui);
        assert_eq!(sheet.device(), ControlDevice::Joystick);
        assert!(sheet.lines().iter().any(|line| line == "Shoot"));
        // The pad shows the buttons the game uses: the default joystick's and its mapping's.
        let pad = &sheet.nodes.as_ref().unwrap().pad;
        let scene = ui.scene();
        assert!(scene.get(pad.root()).unwrap().visible);
        let colour = |part| pad.colour(scene, part);
        assert_eq!(colour(Part::A), Some(PadDrawing::LIT));
        assert_eq!(colour(Part::B), Some(PadDrawing::LIT));
        assert_eq!(colour(Part::Y), Some(PadDrawing::NEW));
        assert!(
            !sheet
                .lines()
                .iter()
                .any(|line| line.contains("No controls"))
        );
    }
}
