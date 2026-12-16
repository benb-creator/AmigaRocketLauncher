//! `BackButton`: the visible way back, a disc with an arrow (`ux.md` 2.2, 2.13): on the Library's
//! location line, at the top left of every full screen with a parent, and in the side panels. A or a
//! click does what B does; its owner decides what that is.

use arl_media::text::TextStyle;

use crate::anim::{Animation, Target, Timeline};
use crate::text::Stage;
use crate::texture::Icon;
use crate::widget::button::{add_icon, add_plate, set_position};
use crate::{Action, NodeId, NodeKind, Scene, ShapeNode, theme};

/// A disc 44 in `surface-hi` with `arrow-left`; inverted while focused.
pub struct BackButton {
    root: NodeId,
    plate: NodeId,
    icon: NodeId,
    focused: bool,
    /// The last pointer position, in the units of the button's parent.
    pointer: (f32, f32),
}

/// What a screen's Back button made of an action.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BackUse {
    /// Go back, as B does.
    Back,
    /// The button used the action: it took or kept the focus.
    Used,
    /// The action is the screen's; the button gave the focus back if it had it.
    Pass,
}

impl BackButton {
    pub const SIZE: f32 = 44.0;
    /// Where a full screen without a title at the top puts it: at the left safe margin, centred on
    /// the line of the Library's top bar, above what the screen shows.
    pub const PLACE: (f32, f32) = (theme::SAFE_X, 64.0);
    /// A title beside the button starts here, as the Library's path does after it.
    pub const TITLE_X: f32 = theme::SAFE_X + Self::SIZE + 24.0;

    /// The place left of a screen's title in `style` whose top is at `title_y`; the title moves to
    /// `TITLE_X`.
    pub fn beside_title(title_y: f32, style: TextStyle) -> (f32, f32) {
        (theme::SAFE_X, title_y + (style.line - Self::SIZE) / 2.0)
    }

    /// A Back button in `parent` with its top-left corner at (x, y).
    pub fn new(scene: &mut Scene, parent: NodeId, (x, y): (f32, f32)) -> BackButton {
        const ICON: f32 = theme::ICON_SMALL;
        let root = scene.add(parent, NodeKind::Group);
        let node = scene.node(root);
        (node.x, node.y, node.width, node.height) = (x, y, Self::SIZE, Self::SIZE);
        let area = [0.0, 0.0, Self::SIZE, Self::SIZE];
        let plate = add_plate(scene, root, theme::SURFACE_HI, area, ShapeNode::PILL);
        let at = (Self::SIZE - ICON) / 2.0;
        let icon = add_icon(scene, root, Icon::ArrowLeft, theme::TEXT, (at, at), ICON);
        BackButton {
            root,
            plate,
            icon,
            focused: false,
            pointer: (-1.0, -1.0),
        }
    }

    /// The Back button of a full screen whose root lies at the canvas origin. Up takes the focus
    /// where the screen has nothing above (`at_top`); while it has the focus, A is Back, Down
    /// leaves it, and any other action leaves it and is the screen's. Pointing at it focuses it, a
    /// click on it is Back.
    pub fn act(&mut self, action: &Action, stage: &mut impl Stage, at_top: bool) -> BackUse {
        let focused = self.focused;
        match action {
            Action::Point(x, y) => {
                self.pointer = (*x, *y);
                let on = self.contains(stage.scene(), self.pointer);
                self.set_focus(stage, on);
                return if on { BackUse::Used } else { BackUse::Pass };
            }
            Action::Click if self.contains(stage.scene(), self.pointer) => return BackUse::Back,
            Action::Accept if focused => {
                self.press(stage);
                return BackUse::Back;
            }
            Action::Up if focused || at_top => {
                self.set_focus(stage, true);
                return BackUse::Used;
            }
            Action::Back | Action::Click => return BackUse::Pass,
            _ => {}
        }
        if !focused {
            return BackUse::Pass;
        }
        self.set_focus(stage, false);
        match action {
            Action::Down => BackUse::Used,
            _ => BackUse::Pass,
        }
    }

    pub fn root(&self) -> NodeId {
        self.root
    }

    pub fn is_shown(&self, scene: &Scene) -> bool {
        scene.get(self.root).is_some_and(|node| node.visible)
    }

    /// Shows or hides the button; a hidden one loses the focus.
    pub fn set_shown(&mut self, stage: &mut impl Stage, shown: bool) {
        stage.scene().node(self.root).visible = shown;
        if !shown {
            self.set_focus(stage, false);
        }
    }

    pub fn set_position(&self, scene: &mut Scene, x: f32, y: f32) {
        set_position(scene, self.root, x, y);
    }

    pub fn is_focused(&self) -> bool {
        self.focused
    }

    /// Fill `text` and arrow `bg` while focused (`ux.md` 1.5); the colours cross-fade.
    pub fn set_focus(&mut self, stage: &mut impl Stage, focused: bool) {
        if focused == self.focused {
            return;
        }
        self.focused = focused;
        let (plate, ink) = match focused {
            true => (theme::TEXT, theme::BG),
            false => (theme::SURFACE_HI, theme::TEXT),
        };
        stage.animator().play(
            Timeline::new()
                .tween(self.plate, Target::Colour(plate), Animation::ControlFocus)
                .tween(self.icon, Target::Colour(ink), Animation::ControlFocus),
        );
    }

    /// Whether a point, in the units of the button's parent, lies on the shown button.
    pub fn contains(&self, scene: &Scene, (x, y): (f32, f32)) -> bool {
        scene.get(self.root).is_some_and(|root| {
            root.visible
                && x >= root.x
                && x < root.x + Self::SIZE
                && y >= root.y
                && y < root.y + Self::SIZE
        })
    }

    /// The button dips and comes back (`ux.md` 4, row 14).
    pub fn press(&self, stage: &mut impl Stage) {
        stage.animator().play(
            Timeline::new()
                .tween(
                    self.root,
                    Target::Scale(theme::PRESSED_SCALE),
                    Animation::PressDown,
                )
                .then()
                .tween(self.root, Target::Scale(1.0), Animation::PressUp),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::tests::finish;
    use crate::texture::tests::Kit;

    #[test]
    fn a_focused_back_button_is_inverted_and_a_hidden_one_is_not_hit() {
        let mut kit = Kit::new("back-button", 1 << 20);
        let root = kit.scene.root();
        let mut back = BackButton::new(&mut kit.scene, root, BackButton::PLACE);
        let (x, y) = BackButton::PLACE;
        assert!(back.contains(&kit.scene, (x + 1.0, y + 1.0)));
        // Up at the screen's top takes the focus, Down gives it back, A and a click are Back.
        assert_eq!(back.act(&Action::Up, &mut kit, false), BackUse::Pass);
        assert_eq!(back.act(&Action::Up, &mut kit, true), BackUse::Used);
        assert_eq!(back.act(&Action::Accept, &mut kit, true), BackUse::Back);
        assert_eq!(back.act(&Action::Down, &mut kit, true), BackUse::Used);
        assert!(!back.is_focused());
        assert_eq!(back.act(&Action::Accept, &mut kit, true), BackUse::Pass);
        assert_eq!(
            back.act(&Action::Point(x + 2.0, y + 2.0), &mut kit, false),
            BackUse::Used
        );
        assert!(back.is_focused());
        assert_eq!(back.act(&Action::Right, &mut kit, false), BackUse::Pass);
        assert!(!back.is_focused());
        assert_eq!(back.act(&Action::Click, &mut kit, false), BackUse::Back);
        assert!(!back.contains(&kit.scene, (x + BackButton::SIZE, y + 1.0)));
        back.set_focus(&mut kit, true);
        finish(&mut kit);
        assert_eq!(
            kit.scene.get(back.plate).unwrap().colour(),
            Some(theme::TEXT)
        );
        assert_eq!(kit.scene.get(back.icon).unwrap().colour(), Some(theme::BG));
        back.set_shown(&mut kit, false);
        assert!(!back.is_focused());
        assert!(!back.contains(&kit.scene, (x + 1.0, y + 1.0)));
    }
}
