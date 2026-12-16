//! `Switch`: two states side by side on a track, the chosen one on an amber knob ("Local | Local + Online").

use arl_media::text::Fit;

use crate::anim::{Animation, Target, Timeline};
use crate::text::{Label, Stage};
use crate::widget::button::{Ring, set_area, set_position};
use crate::widget::{Handled, Widget};
use crate::{Action, NodeId, NodeKind, Scene, ShapeNode, Ui, theme};

/// A two-state switch. Its fill shows the state; the focus is a ring around it (`ux.md` 1.5). The owner
/// places `root()` and changes the state when `act` reports a press.
pub struct Switch {
    root: NodeId,
    track: NodeId,
    /// One knob per state; the one of the chosen state shows.
    knobs: [NodeId; 2],
    labels: [Label; 2],
    ring: Ring,
    /// The widths of the two halves at the natural size.
    halves: [f32; 2],
    width: f32,
    on: bool,
    focused: bool,
}

impl Switch {
    pub const HEIGHT: f32 = 56.0;
    /// Between track and knob.
    const INSET: f32 = 4.0;

    /// A switch between `texts[0]` (off) and `texts[1]` (on), at its natural width.
    pub fn new(stage: &mut impl Stage, parent: NodeId, texts: [&str; 2], on: bool) -> Switch {
        // Left and right of a label on its knob.
        const PADDING: f32 = 34.0;
        let scene = stage.scene();
        let root = scene.add(parent, NodeKind::Group);
        let track = scene.add(root, NodeKind::plate(theme::SURFACE_HI, ShapeNode::PILL));
        let knobs =
            [(); 2].map(|_| scene.add(root, NodeKind::plate(theme::ACCENT, ShapeNode::PILL)));
        let mut labels = [(); 2].map(|_| Label::new(scene, root, theme::LABEL, Fit::default()));
        let ring = Ring::new(scene, root, theme::TEXT, theme::RING_WIDTH, ShapeNode::PILL);
        scene.node(ring.root()).opacity = 0.0;
        for (label, text) in labels.iter_mut().zip(texts) {
            label.set_text(stage, text, None);
        }
        let halves = labels
            .each_ref()
            .map(|label| label.size().0 + 2.0 * PADDING);
        let mut switch = Switch {
            root,
            track,
            knobs,
            labels,
            ring,
            halves,
            width: 0.0,
            on,
            focused: false,
        };
        switch.paint(stage.scene());
        switch.set_width(stage.scene(), 0.0);
        switch
    }

    pub fn root(&self) -> NodeId {
        self.root
    }

    pub fn width(&self) -> f32 {
        self.width
    }

    /// Stretches the switch to `width`, at least its natural width; the halves keep their proportion.
    pub fn set_width(&mut self, scene: &mut Scene, width: f32) {
        let [left, right] = self.halves;
        self.width = width.max(left + right + 2.0 * Self::INSET);
        let stretch = (self.width - 2.0 * Self::INSET) / (left + right);
        let halves = [left * stretch, right * stretch];
        let mut x = Self::INSET;
        for (i, half) in halves.into_iter().enumerate() {
            let knob = [x, Self::INSET, half, Self::HEIGHT - 2.0 * Self::INSET];
            set_area(scene, self.knobs[i], knob);
            let (text, _) = self.labels[i].size();
            let label_y = (Self::HEIGHT - theme::LABEL.line) / 2.0;
            set_position(
                scene,
                self.labels[i].root(),
                x + (half - text) / 2.0,
                label_y,
            );
            x += half;
        }
        set_area(scene, self.track, [0.0, 0.0, self.width, Self::HEIGHT]);
        let gap = theme::SWITCH_RING_GAP + theme::RING_WIDTH;
        self.ring.set_area(
            scene,
            [-gap, -gap, self.width + 2.0 * gap, Self::HEIGHT + 2.0 * gap],
        );
        let root = scene.node(self.root);
        (root.width, root.height) = (self.width, Self::HEIGHT);
    }

    pub fn is_on(&self) -> bool {
        self.on
    }

    /// The knob moves to the chosen state: the knobs and label colours cross-fade.
    pub fn set_on(&mut self, stage: &mut impl Stage, on: bool) {
        if on == self.on {
            return;
        }
        self.on = on;
        let mut timeline = Timeline::new();
        for (i, (knob, label)) in self.knobs.iter().zip(&self.labels).enumerate() {
            let chosen = (i == 1) == on;
            let ink = if chosen { theme::BG } else { theme::TEXT_DIM };
            let opacity = if chosen { 1.0 } else { 0.0 };
            timeline = timeline
                .tween(*knob, Target::Opacity(opacity), Animation::ControlFocus)
                .tween(label.node(), Target::Colour(ink), Animation::ControlFocus);
        }
        stage.animator().play(timeline);
    }

    pub fn is_focused(&self) -> bool {
        self.focused
    }

    /// The ring fades in or out; the fill keeps showing the state.
    pub fn set_focus(&mut self, stage: &mut impl Stage, focused: bool) {
        if focused != self.focused {
            self.focused = focused;
            let opacity = if focused { 1.0 } else { 0.0 };
            let ring = self.ring.root();
            stage
                .animator()
                .animate(ring, Target::Opacity(opacity), Animation::ControlFocus);
        }
    }

    /// Accept asks for the other state; the owner sets it, or asks first.
    pub fn act(&mut self, action: &Action) -> Handled {
        if matches!(action, Action::Accept) {
            Handled::Yes
        } else {
            Handled::No
        }
    }

    /// Shows the labels once their textures are ready. True if the scene changed.
    pub fn update(&mut self, stage: &mut impl Stage) -> bool {
        let [left, right] = &mut self.labels;
        left.update(stage) | right.update(stage)
    }

    fn paint(&mut self, scene: &mut Scene) {
        for (i, (knob, label)) in self.knobs.iter().zip(&mut self.labels).enumerate() {
            let chosen = (i == 1) == self.on;
            scene.node(*knob).opacity = if chosen { 1.0 } else { 0.0 };
            label.set_colour(scene, if chosen { theme::BG } else { theme::TEXT_DIM });
        }
    }
}

impl Widget for Switch {
    fn root(&self) -> NodeId {
        self.root
    }

    fn update(&mut self, ui: &mut Ui) {
        Switch::update(self, ui);
    }

    fn act(&mut self, action: &Action, _ui: &mut Ui) -> Handled {
        Switch::act(self, action)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::tests::finish;
    use crate::texture::tests::Kit;

    fn shown_knob(kit: &Kit, switch: &Switch) -> usize {
        let opacities = switch
            .knobs
            .map(|knob| kit.scene.get(knob).unwrap().opacity);
        assert!(opacities.contains(&0.0) && opacities.contains(&1.0));
        opacities
            .iter()
            .position(|&opacity| opacity == 1.0)
            .unwrap()
    }

    #[test]
    fn the_knob_shows_the_state_and_the_focus_is_a_ring() {
        let mut kit = Kit::new("t26-switch", 1 << 20);
        let root = kit.scene.root();
        let mut switch = Switch::new(&mut kit, root, ["Local", "Local + Online"], false);
        assert_eq!(shown_knob(&kit, &switch), 0);
        let natural = switch.width();
        let [left, right] = switch.knobs.map(|knob| kit.scene.get(knob).unwrap().width);
        assert!(right > left, "the longer label has the wider half");

        switch.set_on(&mut kit, true);
        finish(&mut kit);
        assert!(switch.is_on());
        assert_eq!(shown_knob(&kit, &switch), 1);
        let ring = switch.ring.root();
        assert_eq!(kit.scene.get(ring).unwrap().opacity, 0.0);
        switch.set_focus(&mut kit, true);
        finish(&mut kit);
        assert_eq!(kit.scene.get(ring).unwrap().opacity, 1.0);
        assert_eq!(shown_knob(&kit, &switch), 1, "the fill keeps the state");

        // Stretched, the halves keep their proportion; it never gets narrower than its labels.
        switch.set_width(&mut kit.scene, natural + 64.0);
        let [wide_left, wide_right] = switch.knobs.map(|knob| kit.scene.get(knob).unwrap().width);
        assert!((wide_left / wide_right - left / right).abs() < 0.001);
        switch.set_width(&mut kit.scene, 10.0);
        assert_eq!(switch.width(), natural);
        assert_eq!(switch.act(&Action::Accept), Handled::Yes);
        assert_eq!(switch.act(&Action::Left), Handled::No);
    }
}
