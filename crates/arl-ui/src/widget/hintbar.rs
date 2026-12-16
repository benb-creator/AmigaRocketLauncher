//! `HintBar`: button glyph and word for each action of the focused element, bottom left (`ux.md` 1.7).
//! The glyphs follow the device used last and the "Confirm with" setting.

use arl_core::ConfirmButton;
use arl_media::text::{Face, Fit, TextStyle};

use crate::screen::Hint;
use crate::text::{Label, Stage};
use crate::widget::Widget;
use crate::widget::button::{Ring, set_position};
use crate::{Action, InputDevice, NodeId, NodeKind, Scene, Ui, theme};

/// The hints of the screen or the top overlay in one line.
pub struct HintBar {
    root: NodeId,
    /// Glyphs and words, in the order shown.
    labels: Vec<Label>,
    hints: Vec<Hint>,
    device: InputDevice,
    confirm: ConfirmButton,
}

/// How a button or key is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cap {
    /// A letter in a circle or an arrow: one character of the font.
    Sign(&'static str),
    /// A key or button name in a frame.
    Key(&'static str),
}

impl HintBar {
    /// The top of the line.
    pub const Y: f32 = 1002.0;

    pub fn new(scene: &mut Scene, parent: NodeId) -> HintBar {
        let root = scene.add(parent, NodeKind::Group);
        set_position(scene, root, theme::SAFE_X, Self::Y);
        HintBar {
            root,
            labels: Vec::new(),
            hints: Vec::new(),
            device: InputDevice::TheGamepad,
            confirm: ConfirmButton::Bottom,
        }
    }

    pub fn root(&self) -> NodeId {
        self.root
    }

    pub fn hints(&self) -> &[Hint] {
        &self.hints
    }

    pub fn set_hints(&mut self, stage: &mut impl Stage, hints: &[Hint]) {
        if hints != self.hints {
            self.hints = hints.to_vec();
            self.lay_out(stage);
        }
    }

    /// Glyphs of `device`, with the confirm button `confirm`.
    pub fn set_device(
        &mut self,
        stage: &mut impl Stage,
        device: InputDevice,
        confirm: ConfirmButton,
    ) {
        if (device, confirm) != (self.device, self.confirm) {
            (self.device, self.confirm) = (device, confirm);
            self.lay_out(stage);
        }
    }

    /// The setting "Button hints".
    pub fn set_shown(&self, scene: &mut Scene, shown: bool) {
        scene.node(self.root).visible = shown;
    }

    /// Shows texts whose textures became ready. True if the scene changed.
    pub fn update(&mut self, stage: &mut impl Stage) -> bool {
        let mut changed = false;
        for label in &mut self.labels {
            changed |= label.update(stage);
        }
        changed
    }

    /// Glyphs and words left to right. Neighbours with the same word share it ("Ⓛ Ⓡ Jump"); actions
    /// without a button on the device are left out.
    fn lay_out(&mut self, stage: &mut impl Stage) {
        // Circled letters and arrows a little larger than the words; key names in a frame.
        const SIGN: TextStyle = TextStyle::new(Face::SemiBold, 30.0, 32.0);
        const KEY: TextStyle = TextStyle::new(Face::SemiBold, 24.0, 32.0);
        const KEY_PADDING: f32 = 8.0;
        const GAP: f32 = 8.0;
        const BETWEEN: f32 = 48.0;
        let scene = stage.scene();
        for child in scene
            .get(self.root)
            .map(|root| root.children().to_vec())
            .unwrap_or_default()
        {
            scene.remove(child);
        }
        self.labels.clear();
        let mut x = 0.0;
        let hints = self.hints.clone();
        for group in hints.chunk_by(|a, b| a.label == b.label) {
            let caps: Vec<Cap> = group
                .iter()
                .filter_map(|hint| self.cap(&hint.action))
                .collect();
            if caps.is_empty() {
                continue;
            }
            for cap in caps {
                let (text, style, padding) = match cap {
                    Cap::Sign(text) => (text, SIGN, 0.0),
                    Cap::Key(text) => (text, KEY, KEY_PADDING),
                };
                let width = self.add_label(stage, text, style, x + padding) + 2.0 * padding;
                if padding > 0.0 {
                    let scene = stage.scene();
                    let frame = Ring::new(scene, self.root, theme::TEXT_DIM, 2.0);
                    frame.set_area(scene, [x, 0.0, width, theme::META.line]);
                }
                x += width + GAP;
            }
            x += self.add_label(stage, group[0].label, theme::META, x) + BETWEEN;
        }
    }

    /// Adds a label in `text-dim` at `x`; its width.
    fn add_label(&mut self, stage: &mut impl Stage, text: &str, style: TextStyle, x: f32) -> f32 {
        let mut label = Label::new(stage.scene(), self.root, style, Fit::default());
        label.set_colour(stage.scene(), theme::TEXT_DIM);
        label.set_text(stage, text, None);
        let (width, height) = label.size();
        // Centred on the line of the words.
        let y = (theme::META.line - height) / 2.0;
        set_position(stage.scene(), label.root(), x, y);
        self.labels.push(label);
        width
    }

    /// How the button or key of `action` looks on the current device.
    fn cap(&self, action: &Action) -> Option<Cap> {
        use Cap::{Key, Sign};
        let pad = matches!(self.device, InputDevice::TheGamepad | InputDevice::Xbox);
        let gamepad = self.device == InputDevice::TheGamepad;
        let (accept, back) = match self.confirm {
            ConfirmButton::Bottom => ("Ⓐ", "Ⓑ"),
            ConfirmButton::Right => ("Ⓑ", "Ⓐ"),
        };
        let cap = match action {
            Action::Up => Sign("↑"),
            Action::Down => Sign("↓"),
            Action::Left => Sign("←"),
            Action::Right => Sign("→"),
            Action::Accept if pad => Sign(accept),
            Action::Back if pad => Sign(back),
            Action::View if pad => Sign("Ⓧ"),
            Action::Search if pad => Sign("Ⓨ"),
            Action::PreviousSection if gamepad => Sign("Ⓛ"),
            Action::NextSection if gamepad => Sign("Ⓡ"),
            Action::Home if gamepad => Sign("Ⓗ"),
            Action::Menu if gamepad => Sign("Ⓜ"),
            Action::PreviousSection if pad => Key("LB"),
            Action::NextSection if pad => Key("RB"),
            Action::Home if pad => Key("Start"),
            Action::Menu if pad => Key("Back"),
            Action::PageUp if pad && !gamepad => Key("LT"),
            Action::PageDown if pad && !gamepad => Key("RT"),
            _ if pad => return None,
            Action::Accept => Key("Enter"),
            Action::Back => Key("Esc"),
            Action::View => Key("F4"),
            Action::Search => Key("F3"),
            Action::PreviousSection => Key("PgUp"),
            Action::NextSection => Key("PgDn"),
            Action::Home => Key("Tab"),
            Action::Menu => Key("F10"),
            Action::First => Key("Home"),
            Action::Last => Key("End"),
            Action::Help => Key("F1"),
            Action::Fullscreen => Key("F11"),
            Action::Delete => Key("⌫"),
            _ => return None,
        };
        Some(cap)
    }
}

impl Widget for HintBar {
    fn root(&self) -> NodeId {
        self.root
    }

    fn update(&mut self, ui: &mut Ui) {
        HintBar::update(self, ui);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texture::tests::Kit;

    fn texts(bar: &HintBar) -> Vec<&str> {
        bar.labels.iter().map(Label::text).collect()
    }

    #[test]
    fn glyphs_follow_the_device_and_the_confirm_button() {
        let mut kit = Kit::new("t26-hints", 1 << 20);
        let root = kit.scene.root();
        let mut bar = HintBar::new(&mut kit.scene, root);
        let hints = [
            Hint {
                action: Action::Accept,
                label: "Details",
            },
            Hint {
                action: Action::Back,
                label: "Back",
            },
            Hint {
                action: Action::PreviousSection,
                label: "Jump",
            },
            Hint {
                action: Action::NextSection,
                label: "Jump",
            },
            Hint {
                action: Action::PageDown,
                label: "Page",
            },
        ];
        bar.set_hints(&mut kit, &hints);
        assert_eq!(
            texts(&bar),
            ["Ⓐ", "Details", "Ⓑ", "Back", "Ⓛ", "Ⓡ", "Jump"],
            "one word for L and R; no trigger on THEGAMEPAD"
        );
        bar.set_device(&mut kit, InputDevice::Xbox, ConfirmButton::Right);
        assert_eq!(
            texts(&bar),
            [
                "Ⓑ", "Details", "Ⓐ", "Back", "LB", "RB", "Jump", "RT", "Page"
            ]
        );
        bar.set_device(&mut kit, InputDevice::Keyboard, ConfirmButton::Right);
        assert!(texts(&bar).starts_with(&["Enter", "Details", "Esc", "Back"]));
        // Left to right without overlap.
        let xs: Vec<f32> = bar
            .labels
            .iter()
            .map(|label| kit.scene.get(label.root()).unwrap().x)
            .collect();
        assert!(xs.windows(2).all(|pair| pair[0] < pair[1]), "{xs:?}");
        bar.set_shown(&mut kit.scene, false);
        assert!(!kit.scene.get(bar.root()).unwrap().visible);
    }
}
