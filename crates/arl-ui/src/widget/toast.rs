//! `Toast`: a short message top right below the top bar that goes by itself (`ux.md` 2.12; `ux.md` 4, row 25).
//! The navigator stacks them.

use arl_media::Colour;
use arl_media::text::Fit;

use crate::anim::{Animation, Target, Timeline};
use crate::text::{Label, Stage};
use crate::texture::Icon;
use crate::widget::Widget;
use crate::widget::button::{add_icon, add_plate, set_area, set_position};
use crate::{NodeId, NodeKind, Ui, theme};

/// A message on a `surface` plate after its icon, up to two lines, and what a click on it does.
pub struct Toast {
    root: NodeId,
    label: Label,
    action: Option<Label>,
    height: f32,
}

impl Toast {
    pub const WIDTH: f32 = 560.0;
    const PADDING: f32 = 24.0;
    /// The text starts after the icon and a gap.
    const TEXT_X: f32 = Self::PADDING + theme::ICON_SIZE + 16.0;
    /// Moves in from this far to the right.
    const SHIFT: f32 = 32.0;

    /// A toast in `parent` with an icon in its colour, not shown yet; `action` names what a click
    /// on it does, in `accent` below the text.
    pub fn new(
        stage: &mut impl Stage,
        parent: NodeId,
        (icon, colour): (Icon, Colour),
        text: &str,
        action: Option<&str>,
    ) -> Toast {
        let scene = stage.scene();
        let root = scene.add(parent, NodeKind::Group);
        scene.node(root).opacity = 0.0;
        let plate = add_plate(scene, root, theme::SURFACE, [0.0; 4], theme::RADIUS_BUTTON);
        let fit = Fit {
            width: Self::WIDTH - Self::TEXT_X - Self::PADDING,
            lines: 2,
            ..Fit::default()
        };
        let mut label = Label::new(scene, root, theme::BODY, fit.clone());
        label.set_text(stage, text, None);
        let mut height = label.size().1 + 2.0 * Self::PADDING;
        let action = action.map(|words| {
            let mut action = Label::new(stage.scene(), root, theme::BUTTON, fit);
            action.set_colour(stage.scene(), theme::ACCENT);
            action.set_text(stage, words, None);
            set_position(stage.scene(), action.root(), Self::TEXT_X, height - 8.0);
            height += action.size().1 + 8.0;
            action
        });
        let scene = stage.scene();
        set_area(scene, plate, [0.0, 0.0, Self::WIDTH, height]);
        set_position(scene, label.root(), Self::TEXT_X, Self::PADDING);
        let at = (Self::PADDING, (height - theme::ICON_SIZE) / 2.0);
        add_icon(scene, root, icon, colour, at, theme::ICON_SIZE);
        set_area(scene, root, [0.0, 0.0, Self::WIDTH, height]);
        Toast {
            root,
            label,
            action,
            height,
        }
    }

    pub fn root(&self) -> NodeId {
        self.root
    }

    pub fn text(&self) -> &str {
        self.label.text()
    }

    pub fn height(&self) -> f32 {
        self.height
    }

    /// Comes in at (x, y): from 32 to the right, fading in.
    pub fn show(&self, stage: &mut impl Stage, x: f32, y: f32) {
        set_area(
            stage.scene(),
            self.root,
            [x + Self::SHIFT, y, Self::WIDTH, self.height],
        );
        stage.animator().play(
            Timeline::new()
                .tween(self.root, Target::X(x), Animation::ToastIn)
                .tween(self.root, Target::Opacity(1.0), Animation::ToastIn),
        );
    }

    /// Moves to `y` when the toasts above it change.
    pub fn move_to(&self, stage: &mut impl Stage, y: f32) {
        stage
            .animator()
            .animate(self.root, Target::Y(y), Animation::ToastIn);
    }

    /// Fades out and is removed from the scene.
    pub fn hide(self, stage: &mut impl Stage) {
        let root = self.root;
        stage.animator().play(
            Timeline::new()
                .tween(root, Target::Opacity(0.0), Animation::ToastOut)
                .on_end(move |scene| scene.remove(root)),
        );
    }

    /// Shows the text once its texture is ready. True if the scene changed.
    pub fn update(&mut self, stage: &mut impl Stage) -> bool {
        let action = self
            .action
            .as_mut()
            .is_some_and(|action| action.update(stage));
        self.label.update(stage) || action
    }
}

impl Widget for Toast {
    fn root(&self) -> NodeId {
        self.root
    }

    fn update(&mut self, ui: &mut Ui) {
        Toast::update(self, ui);
    }
}
