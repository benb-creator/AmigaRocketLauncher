//! `HintBar`: button glyph and word for each action of the focused element, bottom left (`ux.md` 1.7).
//! The glyphs follow the device used last and the "Confirm with" setting. For the mouse a hint is a
//! button: pointed at, glyph and word turn to `text`; a click does what the hint says (`ux.md` 5).

use arl_core::ConfirmButton;
use arl_media::text::{Face, Fit, TextStyle};

use crate::screen::Hint;
use crate::text::{Label, Stage};
use crate::texture::Icon;
use crate::widget::Widget;
use crate::widget::button::{Ring, add_icon, set_position};
use crate::{Action, InputDevice, NodeId, NodeKind, Scene, Ui, theme};

/// The hints of the screen or the top overlay in one line.
pub struct HintBar {
    root: NodeId,
    /// Glyphs and words, in the order shown.
    labels: Vec<Label>,
    hints: Vec<Hint>,
    /// Each hint shown: from and to x in the bar, its action, and the nodes of its glyphs and word.
    spans: Vec<(f32, f32, Action, Vec<NodeId>)>,
    /// The hint under the pointer.
    hover: Option<usize>,
    /// Of the glyphs and words.
    width: f32,
    device: InputDevice,
    confirm: ConfirmButton,
}

/// How a button or key is drawn (`icons/README.md` 3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cap {
    /// A glyph of the atlas.
    Glyph(Icon),
    /// A key name in a key cap.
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
            spans: Vec::new(),
            hover: None,
            width: 0.0,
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

    /// Where the hints end, in canvas units; the left edge when they are hidden.
    pub fn right(&self, scene: &Scene) -> f32 {
        let shown = scene.get(self.root).is_some_and(|root| root.visible);
        theme::SAFE_X + if shown { self.width } else { 0.0 }
    }

    /// The setting "Button hints".
    pub fn set_shown(&self, scene: &mut Scene, shown: bool) {
        scene.node(self.root).visible = shown;
    }

    /// The action of the hint at a point of the canvas, if one is shown there.
    pub fn action_at(&self, scene: &Scene, (x, y): (f32, f32)) -> Option<Action> {
        self.span_at(scene, (x, y)).map(|at| self.spans[at].2)
    }

    /// Lights the hint under the pointer.
    pub fn point(&mut self, scene: &mut Scene, (x, y): (f32, f32)) {
        let hover = self.span_at(scene, (x, y));
        if hover == self.hover {
            return;
        }
        for (at, colour) in [(self.hover, theme::TEXT_DIM), (hover, theme::TEXT)] {
            if let Some((.., nodes)) = at.and_then(|at| self.spans.get(at)) {
                for &node in nodes {
                    scene.node(node).set_colour(colour);
                }
            }
        }
        self.hover = hover;
    }

    fn span_at(&self, scene: &Scene, (x, y): (f32, f32)) -> Option<usize> {
        let shown = scene.get(self.root).is_some_and(|root| root.visible);
        let line = Self::Y..Self::Y + theme::META.line;
        if !shown || !line.contains(&y) {
            return None;
        }
        let x = x - theme::SAFE_X;
        (self.spans.iter()).position(|(from, to, ..)| x >= *from && x < *to)
    }

    /// Shows texts whose textures became ready. True if the scene changed.
    pub fn update(&mut self, stage: &mut impl Stage) -> bool {
        let mut changed = false;
        for label in &mut self.labels {
            changed |= label.update(stage);
        }
        changed
    }

    /// Glyphs and words left to right. Neighbours with the same word share it ("Ⓛ Ⓡ Jump"), a pad's
    /// directions of one word share one D-pad glyph; actions without a button on the device are left out.
    fn lay_out(&mut self, stage: &mut impl Stage) {
        // Key caps: 30 high, at least as wide, the label 8 from the outline; caps 6 apart, glyphs touch.
        const KEY: TextStyle = TextStyle::new(Face::SemiBold, 20.0, 24.0);
        const CAP: f32 = 30.0;
        const KEY_PADDING: f32 = 8.0;
        const CAP_GAP: f32 = 6.0;
        const WORD_GAP: f32 = 8.0;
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
        self.spans.clear();
        self.hover = None;
        let mut x = 0.0;
        let hints = self.hints.clone();
        for group in hints.chunk_by(|a, b| a.label == b.label) {
            let caps = self.caps(group);
            if caps.is_empty() {
                continue;
            }
            let (from, mut nodes) = (x, Vec::new());
            for (n, cap) in caps.into_iter().enumerate() {
                match cap {
                    Cap::Glyph(icon) => {
                        let y = (theme::META.line - theme::ICON_SIZE) / 2.0;
                        nodes.push(add_icon(
                            stage.scene(),
                            self.root,
                            icon,
                            theme::TEXT_DIM,
                            (x, y),
                            theme::ICON_SIZE,
                        ));
                        x += theme::ICON_SIZE;
                    }
                    Cap::Key(text) => {
                        if n > 0 {
                            x += CAP_GAP;
                        }
                        let width = self.add_label(stage, text, KEY, x + KEY_PADDING);
                        nodes.extend(self.labels.last().map(Label::node));
                        let width = (width + 2.0 * KEY_PADDING).max(CAP);
                        let scene = stage.scene();
                        let frame =
                            Ring::new(scene, self.root, theme::TEXT_DIM, 3.0, theme::RADIUS_COVER);
                        frame.set_area(scene, [x, (theme::META.line - CAP) / 2.0, width, CAP]);
                        nodes.push(frame.root());
                        x += width;
                    }
                }
            }
            x += WORD_GAP;
            x += self.add_label(stage, group[0].label, theme::META, x);
            nodes.extend(self.labels.last().map(Label::node));
            self.spans.push((from, x, group[0].action, nodes));
            x += BETWEEN;
        }
        self.width = (x - BETWEEN).max(0.0);
    }

    /// Adds a label in `text-dim` at `x`, centred on the line of the words; its width.
    fn add_label(&mut self, stage: &mut impl Stage, text: &str, style: TextStyle, x: f32) -> f32 {
        let mut label = Label::new(stage.scene(), self.root, style, Fit::default());
        label.set_colour(stage.scene(), theme::TEXT_DIM);
        label.set_text(stage, text, None);
        let (width, height) = label.size();
        let y = (theme::META.line - height) / 2.0;
        set_position(stage.scene(), label.root(), x, y);
        self.labels.push(label);
        width
    }

    /// The glyphs or key caps of a group of hints with one word; on a pad, directions of the group share
    /// one D-pad glyph.
    fn caps(&self, group: &[Hint]) -> Vec<Cap> {
        let mut caps: Vec<Cap> = group
            .iter()
            .filter_map(|hint| self.cap(&hint.action))
            .collect();
        let has = |icon| caps.contains(&Cap::Glyph(icon));
        let shared = match (
            has(Icon::PadDpadLeft) && has(Icon::PadDpadRight),
            has(Icon::PadDpadUp) && has(Icon::PadDpadDown),
        ) {
            (true, true) => Some(Icon::PadDpad),
            (true, false) => Some(Icon::PadDpadH),
            (false, true) => Some(Icon::PadDpadV),
            (false, false) => None,
        };
        if let Some(shared) = shared {
            let directions = [
                Icon::PadDpadLeft,
                Icon::PadDpadRight,
                Icon::PadDpadUp,
                Icon::PadDpadDown,
            ];
            let first = caps
                .iter()
                .position(|cap| matches!(cap, Cap::Glyph(icon) if directions.contains(icon)));
            caps.retain(|cap| !matches!(cap, Cap::Glyph(icon) if directions.contains(icon)));
            caps.insert(first.unwrap_or(0).min(caps.len()), Cap::Glyph(shared));
        }
        caps
    }

    /// How the button or key of `action` looks on the current device. On Xbox-style pads Start acts as
    /// HOME and shows its Menu glyph, Back acts as MENU and shows its View glyph.
    fn cap(&self, action: &Action) -> Option<Cap> {
        use Cap::{Glyph, Key};
        let pad = matches!(self.device, InputDevice::TheGamepad | InputDevice::Xbox);
        let gamepad = self.device == InputDevice::TheGamepad;
        let (accept, back) = match self.confirm {
            ConfirmButton::Bottom => (Icon::PadA, Icon::PadB),
            ConfirmButton::Right => (Icon::PadB, Icon::PadA),
        };
        let cap = match action {
            Action::Up if pad => Glyph(Icon::PadDpadUp),
            Action::Down if pad => Glyph(Icon::PadDpadDown),
            Action::Left if pad => Glyph(Icon::PadDpadLeft),
            Action::Right if pad => Glyph(Icon::PadDpadRight),
            Action::Accept if pad => Glyph(accept),
            Action::Back if pad => Glyph(back),
            Action::View if pad => Glyph(Icon::PadX),
            Action::Search if pad => Glyph(Icon::PadY),
            Action::PreviousSection if gamepad => Glyph(Icon::PadL),
            Action::NextSection if gamepad => Glyph(Icon::PadR),
            Action::Home if gamepad => Glyph(Icon::PadHome),
            Action::Menu if gamepad => Glyph(Icon::PadMenu),
            Action::PreviousSection if pad => Glyph(Icon::PadLb),
            Action::NextSection if pad => Glyph(Icon::PadRb),
            Action::Home if pad => Glyph(Icon::PadMenu),
            Action::Menu if pad => Glyph(Icon::PadView),
            Action::PageUp if pad && !gamepad => Glyph(Icon::PadLt),
            Action::PageDown if pad && !gamepad => Glyph(Icon::PadRt),
            _ if pad => return None,
            Action::Up => Glyph(Icon::KeyUp),
            Action::Down => Glyph(Icon::KeyDown),
            Action::Left => Glyph(Icon::KeyLeft),
            Action::Right => Glyph(Icon::KeyRight),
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

    /// Glyph names and texts, left to right.
    fn texts(kit: &Kit, bar: &HintBar) -> Vec<String> {
        let children = kit.scene.get(bar.root()).unwrap().children().to_vec();
        children
            .iter()
            .filter_map(|&child| match kit.scene.get(child).unwrap().kind {
                NodeKind::Icon(icon) => Some(icon.icon.name().to_string()),
                _ => bar
                    .labels
                    .iter()
                    .find(|label| label.root() == child)
                    .map(|label| label.text().to_string()),
            })
            .collect()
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
            texts(&kit, &bar),
            [
                "pad-a", "Details", "pad-b", "Back", "pad-l", "pad-r", "Jump"
            ],
            "one word for L and R; no trigger on THEGAMEPAD"
        );
        bar.set_device(&mut kit, InputDevice::Xbox, ConfirmButton::Right);
        assert_eq!(
            texts(&kit, &bar),
            [
                "pad-b", "Details", "pad-a", "Back", "pad-lb", "pad-rb", "Jump", "pad-rt", "Page"
            ]
        );
        bar.set_device(&mut kit, InputDevice::Keyboard, ConfirmButton::Right);
        assert!(texts(&kit, &bar).starts_with(&[
            "Enter".to_string(),
            "Details".into(),
            "Esc".into(),
            "Back".into()
        ]));
        // A pad's left and right of one word share a glyph.
        bar.set_device(&mut kit, InputDevice::TheGamepad, ConfirmButton::Bottom);
        let hints = [Action::Left, Action::Right].map(|action| Hint {
            action,
            label: "Flip",
        });
        bar.set_hints(&mut kit, &hints);
        assert_eq!(texts(&kit, &bar), ["pad-dpad-h", "Flip"]);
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
