//! `Button`, and the rectangles and rings that buttons, rows, switches, dialogs and toasts are made of.
//!
//! Plates and rings have square corners for now: the texture cache makes no shape textures yet, so the
//! radii of `ux.md` 1.3 wait for them.

use arl_media::Colour;
use arl_media::text::{Fit, TextStyle};

use crate::anim::{Animation, Target, Timeline};
use crate::text::{Label, Stage};
use crate::widget::{Handled, Widget};
use crate::{Action, NodeId, NodeKind, Scene, Ui, theme};

/// `theme::TEXT` without cover: a focus fill fades in from it without turning grey on the way.
pub(crate) const CLEAR: Colour = Colour {
    a: 0,
    ..theme::TEXT
};

/// Adds a filled rectangle at `area` (x, y, width, height) in `parent`.
pub(crate) fn add_rect(
    scene: &mut Scene,
    parent: NodeId,
    colour: Colour,
    area: [f32; 4],
) -> NodeId {
    let node = scene.add(parent, NodeKind::Rect(colour));
    set_area(scene, node, area);
    node
}

/// Moves a node.
pub(crate) fn set_position(scene: &mut Scene, node: NodeId, x: f32, y: f32) {
    let node = scene.node(node);
    (node.x, node.y) = (x, y);
}

/// Moves and sizes a node; its scale origin stays the centre.
pub(crate) fn set_area(scene: &mut Scene, node: NodeId, [x, y, width, height]: [f32; 4]) {
    let node = scene.node(node);
    (node.x, node.y, node.width, node.height) = (x, y, width, height);
}

/// Four lines along the inside of a rectangle: focus rings, key caps, empty tick boxes.
pub struct Ring {
    root: NodeId,
    sides: [NodeId; 4],
    line: f32,
}

impl Ring {
    pub fn new(scene: &mut Scene, parent: NodeId, colour: Colour, line: f32) -> Ring {
        let root = scene.add(parent, NodeKind::Group);
        let sides = [(); 4].map(|_| scene.add(root, NodeKind::Rect(colour)));
        Ring { root, sides, line }
    }

    /// The group of the four lines, for fading the ring.
    pub fn root(&self) -> NodeId {
        self.root
    }

    pub fn set_area(&self, scene: &mut Scene, [x, y, width, height]: [f32; 4]) {
        let line = self.line;
        let inner = (height - 2.0 * line).max(0.0);
        let areas = [
            [x, y, width, line],
            [x, y + height - line, width, line],
            [x, y + line, line, inner],
            [x + width - line, y + line, line, inner],
        ];
        for (side, area) in self.sides.into_iter().zip(areas) {
            set_area(scene, side, area);
        }
    }

    pub fn set_colour(&self, scene: &mut Scene, colour: Colour) {
        for side in self.sides {
            scene.node(side).set_colour(colour);
        }
    }
}

/// How a button looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub style: TextStyle,
    pub ink: Colour,
    /// The plate while not focused; a focused button is filled with `theme::TEXT`.
    pub plate: Colour,
    /// Left and right of the content.
    pub padding: f32,
    pub min_width: f32,
    /// The size while focused, times the normal size.
    pub focus_scale: f32,
}

impl Look {
    /// A plate in `surface-hi` that grows a little with the focus (`ux.md` 1.5).
    pub const RAISED: Look = Look {
        style: theme::BUTTON,
        ink: theme::TEXT,
        plate: theme::SURFACE_HI,
        padding: 40.0,
        min_width: 140.0,
        focus_scale: theme::BUTTON_FOCUS_SCALE,
    };

    /// No plate until focused: the items of the top bar.
    pub const FLAT: Look = Look {
        style: theme::LABEL,
        ink: theme::TEXT,
        plate: CLEAR,
        padding: 16.0,
        min_width: 0.0,
        focus_scale: 1.0,
    };
}

/// A button: a label on a plate, inverted while focused (`ux.md` 1.5). Its owner places `root()` and
/// does what the button stands for when `act` reports an accepted press.
pub struct Button {
    root: NodeId,
    plate: NodeId,
    label: Label,
    look: Look,
    /// Room left and right of the label for what the owner draws there (an icon, a count).
    insets: (f32, f32),
    /// The widest the label may be; a longer text ends in an ellipsis.
    max_width: f32,
    width: f32,
    focused: bool,
    enabled: bool,
}

impl Button {
    pub const HEIGHT: f32 = 64.0;

    pub fn new(stage: &mut impl Stage, parent: NodeId, text: &str, look: Look) -> Button {
        let scene = stage.scene();
        let root = scene.add(parent, NodeKind::Group);
        let plate = scene.add(root, NodeKind::Rect(look.plate));
        let fit = Fit {
            lines: 1,
            ..Fit::default()
        };
        let mut label = Label::new(scene, root, look.style, fit);
        label.set_colour(scene, look.ink);
        let mut button = Button {
            root,
            plate,
            label,
            look,
            insets: (0.0, 0.0),
            max_width: f32::INFINITY,
            width: 0.0,
            focused: false,
            enabled: true,
        };
        button.set_text(stage, text);
        button
    }

    pub fn root(&self) -> NodeId {
        self.root
    }

    pub fn width(&self) -> f32 {
        self.width
    }

    pub fn text(&self) -> &str {
        self.label.text()
    }

    pub fn set_text(&mut self, stage: &mut impl Stage, text: &str) {
        self.label.set_text(stage, text, None);
        self.lay_out(stage.scene());
    }

    /// Room for what the owner draws left and right of the label, inside the padding.
    pub fn set_insets(&mut self, scene: &mut Scene, lead: f32, trail: f32) {
        self.insets = (lead, trail);
        self.lay_out(scene);
    }

    /// Cuts the label with an ellipsis beyond `width`.
    pub fn set_max_width(&mut self, stage: &mut impl Stage, width: f32) {
        self.max_width = width;
        let fit = Fit {
            width,
            lines: 1,
            ..Fit::default()
        };
        self.label.set_fit(stage, fit);
        self.lay_out(stage.scene());
    }

    /// The colour of the label, and of icons the owner draws on the button.
    pub fn ink(&self) -> Colour {
        match (self.focused, self.enabled) {
            (false, true) => self.look.ink,
            (true, _) => theme::BG,
            (false, false) => theme::TEXT_FAINT,
        }
    }

    pub fn is_focused(&self) -> bool {
        self.focused
    }

    /// Fill and label cross-fade, a raised button grows (`ux.md` 4, row 17).
    pub fn set_focus(&mut self, stage: &mut impl Stage, focused: bool) {
        if focused == self.focused {
            return;
        }
        self.focused = focused;
        let (plate, scale) = if focused {
            (theme::TEXT, self.look.focus_scale)
        } else {
            (self.look.plate, 1.0)
        };
        stage.animator().play(
            Timeline::new()
                .tween(self.plate, Target::Colour(plate), Animation::ControlFocus)
                .tween(
                    self.label.node(),
                    Target::Colour(self.ink()),
                    Animation::ControlFocus,
                )
                .tween(self.root, Target::Scale(scale), Animation::ControlFocus),
        );
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// A disabled button has a faint label and ignores presses.
    pub fn set_enabled(&mut self, scene: &mut Scene, enabled: bool) {
        if enabled != self.enabled {
            self.enabled = enabled;
            self.label.set_colour(scene, self.ink());
        }
    }

    /// The button dips to 0.97 of its size and comes back (`ux.md` 4, row 14).
    pub fn press(&self, stage: &mut impl Stage) {
        let scale = if self.focused {
            self.look.focus_scale
        } else {
            1.0
        };
        stage.animator().play(
            Timeline::new()
                .tween(
                    self.root,
                    Target::Scale(scale * theme::PRESSED_SCALE),
                    Animation::PressDown,
                )
                .then()
                .tween(self.root, Target::Scale(scale), Animation::PressUp),
        );
    }

    /// Whether a point, in the units of the button's parent, lies on the button.
    pub fn contains(&self, scene: &Scene, (x, y): (f32, f32)) -> bool {
        scene.get(self.root).is_some_and(|root| {
            x >= root.x && x < root.x + self.width && y >= root.y && y < root.y + Self::HEIGHT
        })
    }

    /// Accept presses an enabled button; the owner then does what it stands for.
    pub fn act(&mut self, action: &Action, stage: &mut impl Stage) -> Handled {
        if matches!(action, Action::Accept) && self.enabled {
            self.press(stage);
            Handled::Yes
        } else {
            Handled::No
        }
    }

    /// Shows the label once its texture is ready. True if the scene changed.
    pub fn update(&mut self, stage: &mut impl Stage) -> bool {
        self.label.update(stage)
    }

    fn lay_out(&mut self, scene: &mut Scene) {
        let (lead, trail) = self.insets;
        let content = lead + self.label.size().0.min(self.max_width) + trail;
        self.width = (content + 2.0 * self.look.padding).max(self.look.min_width);
        let label = scene.node(self.label.root());
        label.x = (self.width - content) / 2.0 + lead;
        label.y = (Self::HEIGHT - self.look.style.line) / 2.0;
        set_area(scene, self.plate, [0.0, 0.0, self.width, Self::HEIGHT]);
        let root = scene.node(self.root);
        (root.width, root.height) = (self.width, Self::HEIGHT);
    }
}

impl Widget for Button {
    fn root(&self) -> NodeId {
        self.root
    }

    fn update(&mut self, ui: &mut Ui) {
        Button::update(self, ui);
    }

    fn act(&mut self, action: &Action, ui: &mut Ui) -> Handled {
        Button::act(self, action, ui)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::tests::finish;
    use crate::texture::tests::Kit;

    #[test]
    fn a_focused_button_is_inverted_and_grows() {
        let mut kit = Kit::new("t26-button", 1 << 20);
        let root = kit.scene.root();
        let mut button = Button::new(&mut kit, root, "Try again", Look::RAISED);
        assert!(button.width() > 140.0, "the label and its padding");
        let mut close = Button::new(&mut kit, root, "OK", Look::RAISED);
        assert_eq!(close.width(), 140.0, "at least the smallest width");

        button.set_focus(&mut kit, true);
        finish(&mut kit);
        assert_eq!(
            kit.scene.get(button.plate).unwrap().colour(),
            Some(theme::TEXT)
        );
        assert_eq!(
            kit.scene.get(button.label.node()).unwrap().colour(),
            Some(theme::BG)
        );
        assert_eq!(
            kit.scene.get(button.root).unwrap().scale,
            theme::BUTTON_FOCUS_SCALE
        );
        button.set_focus(&mut kit, false);
        finish(&mut kit);
        assert_eq!(
            kit.scene.get(button.plate).unwrap().colour(),
            Some(theme::SURFACE_HI)
        );
        assert_eq!(kit.scene.get(button.root).unwrap().scale, 1.0);

        // Only an enabled button takes a press; a flat one does not grow.
        assert_eq!(close.act(&Action::Accept, &mut kit), Handled::Yes);
        assert_eq!(close.act(&Action::Back, &mut kit), Handled::No);
        close.set_enabled(&mut kit.scene, false);
        assert_eq!(close.act(&Action::Accept, &mut kit), Handled::No);
        let mut flat = Button::new(&mut kit, root, "View", Look::FLAT);
        flat.set_focus(&mut kit, true);
        finish(&mut kit);
        assert_eq!(kit.scene.get(flat.root).unwrap().scale, 1.0);
    }

    #[test]
    fn contains_follows_the_place_and_the_size() {
        let mut kit = Kit::new("t26-button-contains", 1 << 20);
        let root = kit.scene.root();
        let mut button = Button::new(&mut kit, root, "Emulator settings", Look::RAISED);
        set_position(&mut kit.scene, button.root, 100.0, 200.0);
        assert!(button.contains(&kit.scene, (101.0, 201.0)));
        assert!(!button.contains(&kit.scene, (99.0, 201.0)));
        assert!(!button.contains(&kit.scene, (101.0, 200.0 + Button::HEIGHT)));
        // Room for an icon widens it; the end of the button moves with it.
        let narrow = button.width();
        button.set_insets(&mut kit.scene, 48.0, 0.0);
        assert_eq!(button.width(), narrow + 48.0);
        assert!(button.contains(&kit.scene, (100.0 + narrow + 40.0, 201.0)));
    }
}
