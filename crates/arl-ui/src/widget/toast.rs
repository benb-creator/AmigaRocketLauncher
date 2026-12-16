//! `Toast`: a short message in one line at the bottom right, in the row of the hint bar, that goes by
//! itself (`ux.md` 2.12; `ux.md` 4, row 25). That row is free on every screen: pages fade out above
//! it. The navigator shows one at a time.

use arl_media::Colour;
use arl_media::text::Fit;

use crate::anim::{Animation, Target, Timeline};
use crate::text::{Label, Stage};
use crate::texture::Icon;
use crate::widget::Widget;
use crate::widget::button::{add_icon, add_plate, set_area, set_position};
use crate::{NodeId, NodeKind, Ui, theme};

/// A message on a `surface` plate after its icon, in one line, and the words of what a click on it
/// does, in `accent` after the text.
pub struct Toast {
    root: NodeId,
    plate: NodeId,
    label: Label,
    action: Option<Label>,
    width: f32,
}

impl Toast {
    pub const HEIGHT: f32 = 56.0;
    /// The widest a toast gets.
    pub const MAX_WIDTH: f32 = 1040.0;
    const PADDING: f32 = 20.0;
    /// The text starts after the icon and a gap.
    const TEXT_X: f32 = Self::PADDING + theme::ICON_SIZE + 12.0;
    /// Between the text and the action.
    const GAP: f32 = 24.0;
    /// Moves in from this far to the right.
    const SHIFT: f32 = 32.0;

    /// A toast in `parent` with an icon in its colour, not shown yet; `action` names what a click
    /// on it does.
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
        let at = (Self::PADDING, (Self::HEIGHT - theme::ICON_SIZE) / 2.0);
        add_icon(scene, root, icon, colour, at, theme::ICON_SIZE);
        let line = Fit {
            lines: 1,
            ..Fit::default()
        };
        let mut label = Label::new(scene, root, theme::BODY, line.clone());
        set_position(
            scene,
            label.root(),
            Self::TEXT_X,
            (Self::HEIGHT - theme::BODY.line) / 2.0,
        );
        label.set_text(stage, text, None);
        let action = action.map(|words| {
            let mut action = Label::new(stage.scene(), root, theme::BUTTON, line);
            action.set_colour(stage.scene(), theme::ACCENT);
            action.set_text(stage, words, None);
            action
        });
        let mut toast = Toast {
            root,
            plate,
            label,
            action,
            width: 0.0,
        };
        toast.fit(stage, Self::MAX_WIDTH);
        toast
    }

    pub fn root(&self) -> NodeId {
        self.root
    }

    pub fn text(&self) -> &str {
        self.label.text()
    }

    pub fn width(&self) -> f32 {
        self.width
    }

    /// At most `width` wide, `MAX_WIDTH` at the most: the text is cut, the action keeps its words;
    /// with too little room for the text, the action alone. Its width.
    pub fn fit(&mut self, stage: &mut impl Stage, width: f32) -> f32 {
        // Less text than this says nothing.
        const LEAST: f32 = 240.0;
        let action = (self.action.as_ref()).map_or(0.0, |action| Self::GAP + action.size().0);
        let room = width.min(Self::MAX_WIDTH) - Self::TEXT_X - Self::PADDING - action;
        let alone = self.action.is_some() && room < LEAST;
        let fit = Fit {
            width: room.max(0.0),
            lines: 1,
            ..Fit::default()
        };
        self.label.set_fit(stage, fit);
        let scene = stage.scene();
        scene.node(self.label.root()).visible = !alone;
        let end = match alone {
            true => Self::TEXT_X - Self::GAP,
            false => Self::TEXT_X + self.label.size().0,
        };
        if let Some(words) = &self.action {
            let y = (Self::HEIGHT - theme::BUTTON.line) / 2.0;
            set_position(scene, words.root(), end + Self::GAP, y);
        }
        self.width = end + action + Self::PADDING;
        set_area(scene, self.plate, [0.0, 0.0, self.width, Self::HEIGHT]);
        let root = scene.node(self.root);
        (root.width, root.height) = (self.width, Self::HEIGHT);
        self.width
    }

    /// Comes in at (x, y): from 32 to the right, fading in.
    pub fn show(&self, stage: &mut impl Stage, x: f32, y: f32) {
        let area = [x + Self::SHIFT, y, self.width, Self::HEIGHT];
        set_area(stage.scene(), self.root, area);
        stage.animator().play(
            Timeline::new()
                .tween(self.root, Target::X(x), Animation::ToastIn)
                .tween(self.root, Target::Opacity(1.0), Animation::ToastIn),
        );
    }

    /// Moves to `x` when the room beside the hints changes.
    pub fn move_to(&self, stage: &mut impl Stage, x: f32) {
        stage
            .animator()
            .animate(self.root, Target::X(x), Animation::ToastIn);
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
