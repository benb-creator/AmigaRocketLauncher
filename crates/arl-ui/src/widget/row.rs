//! `Row`: one line of a panel or list, with a label and on the right a value, an arrow to a sub-list,
//! a tick box on the left, or the amber mark of the current entry.

use arl_media::Colour;
use arl_media::text::Fit;

use crate::anim::{Animation, Target, Timeline};
use crate::text::{Label, Stage};
use crate::texture::Icon;
use crate::widget::button::{CLEAR, Ring, add_icon, add_plate, set_area, set_position};
use crate::widget::{Handled, Widget};
use crate::{Action, NodeId, NodeKind, Scene, ShapeNode, Ui, theme};

/// A row of a panel or list, inverted while focused (`ux.md` 1.5). Its owner places `root()`.
pub struct Row {
    root: NodeId,
    plate: NodeId,
    /// Left of the label, in its colour.
    icon: Option<NodeId>,
    label: Label,
    value: Label,
    /// The arrow to a sub-list, in the value's colour.
    more: Option<NodeId>,
    tick: Option<Tick>,
    /// The amber bar of the current entry; hidden unless current.
    bar: NodeId,
    width: f32,
    /// The value is an active choice (amber).
    accent: bool,
    current: bool,
    enabled: bool,
    focused: bool,
}

/// A tick box: amber with a tick, or an empty frame. It stays amber on a focused row.
struct Tick {
    fill: NodeId,
    mark: NodeId,
    frame: Ring,
    on: bool,
}

impl Tick {
    /// The box's place in the row.
    const AREA: [f32; 4] = [Row::INSET, 14.0, Row::TICK, Row::TICK];

    fn new(scene: &mut Scene, parent: NodeId, on: bool) -> Tick {
        let fill = add_plate(
            scene,
            parent,
            theme::ACCENT,
            Self::AREA,
            theme::RADIUS_COVER,
        );
        let frame = Ring::new(scene, parent, theme::TEXT_FAINT, 2.0, theme::RADIUS_COVER);
        frame.set_area(scene, Self::AREA);
        let [x, y, ..] = Self::AREA;
        let mark = add_icon(scene, parent, Icon::Check, theme::BG, (x, y), Row::TICK);
        let mut tick = Tick {
            fill,
            mark,
            frame,
            on,
        };
        tick.set(scene, on);
        tick
    }

    fn set(&mut self, scene: &mut Scene, on: bool) {
        self.on = on;
        for node in [self.fill, self.mark] {
            scene.node(node).visible = on;
        }
        scene.node(self.frame.root()).visible = !on;
    }

    fn remove(self, scene: &mut Scene) {
        for node in [self.fill, self.mark, self.frame.root()] {
            scene.remove(node);
        }
    }
}

impl Row {
    pub const HEIGHT: f32 = 56.0;
    /// Label and value keep this far from the edges; an icon is this far in, its label `ICON_LABEL`.
    const INSET: f32 = 16.0;
    const ICON_LABEL: f32 = 68.0;
    const TICK: f32 = 28.0;

    pub fn new(stage: &mut impl Stage, parent: NodeId, width: f32, text: &str) -> Row {
        let scene = stage.scene();
        let root = scene.add(parent, NodeKind::Group);
        let plate = scene.add(root, NodeKind::plate(CLEAR, theme::RADIUS_BUTTON));
        let bar = add_plate(
            scene,
            root,
            theme::ACCENT,
            [0.0, 12.0, 5.0, 32.0],
            ShapeNode::PILL,
        );
        scene.node(bar).visible = false;
        let line = Fit {
            lines: 1,
            ..Fit::default()
        };
        let label = Label::new(scene, root, theme::BODY, line.clone());
        let value = Label::new(scene, root, theme::META, line);
        let mut row = Row {
            root,
            plate,
            icon: None,
            label,
            value,
            more: None,
            tick: None,
            bar,
            width,
            accent: false,
            current: false,
            enabled: true,
            focused: false,
        };
        row.label.set_text(stage, text, None);
        row.paint(stage.scene());
        row.lay_out(stage);
        row
    }

    pub fn root(&self) -> NodeId {
        self.root
    }

    pub fn text(&self) -> &str {
        self.label.text()
    }

    pub fn set_text(&mut self, stage: &mut impl Stage, text: &str) {
        self.label.set_text(stage, text, None);
        self.lay_out(stage);
    }

    /// The text on the right ("Title A–Z", a count, "scanning…"); `accent` marks an active choice.
    pub fn set_value(&mut self, stage: &mut impl Stage, text: &str, accent: bool) {
        self.accent = accent;
        self.value.set_text(stage, text, None);
        self.paint(stage.scene());
        self.lay_out(stage);
    }

    /// An icon left of the label (`icons/README.md` 6: at 40 from the panel's edge, the label at 92).
    pub fn set_icon(&mut self, stage: &mut impl Stage, icon: Option<Icon>) {
        let scene = stage.scene();
        let ink = self.inks().0;
        match (icon, self.icon) {
            (Some(icon), Some(node)) => scene.node(node).kind = NodeKind::icon(icon, ink),
            (Some(icon), None) => {
                let y = (Self::HEIGHT - theme::ICON_SIZE) / 2.0;
                let node = add_icon(
                    scene,
                    self.root,
                    icon,
                    ink,
                    (Self::INSET, y),
                    theme::ICON_SIZE,
                );
                self.icon = Some(node);
            }
            (None, Some(node)) => {
                scene.remove(node);
                self.icon = None;
            }
            (None, None) => {}
        }
        self.lay_out(stage);
    }

    /// Shows the arrow of a row that opens a sub-list.
    pub fn set_more(&mut self, stage: &mut impl Stage, more: bool) {
        let scene = stage.scene();
        match (more, self.more) {
            (true, None) => {
                let ink = self.inks().1;
                let node = add_icon(scene, self.root, Icon::ChevronRight, ink, (0.0, 0.0), 0.0);
                self.more = Some(node);
            }
            (false, Some(node)) => {
                scene.remove(node);
                self.more = None;
            }
            _ => {}
        }
        self.lay_out(stage);
    }

    /// A tick box, ticked or not; none for a row without one.
    pub fn set_tick(&mut self, stage: &mut impl Stage, tick: Option<bool>) {
        self.tick = match (tick, self.tick.take()) {
            (Some(on), Some(mut kept)) => {
                kept.set(stage.scene(), on);
                Some(kept)
            }
            (Some(on), None) => Some(Tick::new(stage.scene(), self.root, on)),
            (None, old) => {
                if let Some(old) = old {
                    old.remove(stage.scene());
                }
                None
            }
        };
        self.lay_out(stage);
    }

    pub fn is_ticked(&self) -> bool {
        self.tick.as_ref().is_some_and(|tick| tick.on)
    }

    /// Marks the current entry (the chosen tree): amber bar and amber label.
    pub fn set_current(&mut self, stage: &mut impl Stage, current: bool) {
        self.current = current;
        stage.scene().node(self.bar).visible = current;
        let style = if current { theme::BUTTON } else { theme::BODY };
        self.label.set_style(stage, style);
        self.paint(stage.scene());
        self.lay_out(stage);
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// A disabled row has a faint label; the owner does not focus it.
    pub fn set_enabled(&mut self, scene: &mut Scene, enabled: bool) {
        self.enabled = enabled;
        self.paint(scene);
    }

    pub fn is_focused(&self) -> bool {
        self.focused
    }

    /// Fill and texts cross-fade (`ux.md` 4, row 17).
    pub fn set_focus(&mut self, stage: &mut impl Stage, focused: bool) {
        if focused == self.focused {
            return;
        }
        self.focused = focused;
        let (label, value) = self.inks();
        let plate = if focused { theme::TEXT } else { CLEAR };
        let inks = [
            (Some(self.plate), plate),
            (Some(self.label.node()), label),
            (self.icon, label),
            (Some(self.value.node()), value),
            (self.more, value),
        ];
        let timeline = inks
            .into_iter()
            .filter_map(|(node, colour)| Some((node?, colour)))
            .fold(Timeline::new(), |timeline, (node, colour)| {
                timeline.tween(node, Target::Colour(colour), Animation::ControlFocus)
            });
        stage.animator().play(timeline);
    }

    /// Accept on an enabled row; the owner then does what it stands for.
    pub fn act(&mut self, action: &Action) -> Handled {
        if matches!(action, Action::Accept) && self.enabled {
            Handled::Yes
        } else {
            Handled::No
        }
    }

    /// Shows the texts once their textures are ready. True if the scene changed.
    pub fn update(&mut self, stage: &mut impl Stage) -> bool {
        self.label.update(stage) | self.value.update(stage)
    }

    /// The colours of the label and of the value and arrow.
    fn inks(&self) -> (Colour, Colour) {
        if self.focused {
            return (theme::BG, theme::BG);
        }
        let label = match (self.enabled, self.current) {
            (true, false) => theme::TEXT,
            (true, true) => theme::ACCENT,
            (false, _) => theme::TEXT_FAINT,
        };
        let value = if self.accent {
            theme::ACCENT
        } else {
            theme::TEXT_DIM
        };
        (label, value)
    }

    fn paint(&mut self, scene: &mut Scene) {
        let (label, value) = self.inks();
        self.label.set_colour(scene, label);
        self.value.set_colour(scene, value);
        for (node, colour) in [(self.icon, label), (self.more, value)] {
            if let Some(node) = node {
                scene.node(node).set_colour(colour);
            }
        }
    }

    fn lay_out(&mut self, stage: &mut impl Stage) {
        // The arrow is a small icon at the right edge.
        const ARROW: f32 = theme::ICON_SMALL;
        let start = match (&self.tick, self.icon) {
            (Some(_), _) => Self::INSET + Self::TICK + 20.0,
            (None, Some(_)) => Self::ICON_LABEL,
            (None, None) => Self::INSET,
        };
        let arrow_box = if self.more.is_some() { ARROW } else { 0.0 };
        let (value, _) = self.value.size();
        let value_end = self.width - Self::INSET - arrow_box;
        let end = if value > 0.0 {
            value_end - value - Self::INSET
        } else {
            value_end
        };
        let fit = Fit {
            width: (end - start).max(0.0),
            lines: 1,
            ..Fit::default()
        };
        self.label.set_fit(stage, fit);
        let scene = stage.scene();
        // The label's styles (body and button) share their line height.
        let middle = |line: f32| (Self::HEIGHT - line) / 2.0;
        let text_y = middle(theme::BODY.line);
        set_position(scene, self.label.root(), start, text_y);
        set_position(
            scene,
            self.value.root(),
            value_end - value,
            middle(theme::META.line),
        );
        if let Some(more) = self.more {
            let area = [value_end, middle(ARROW), ARROW, ARROW];
            set_area(scene, more, area);
        }
        set_area(scene, self.plate, [0.0, 0.0, self.width, Self::HEIGHT]);
        let root = scene.node(self.root);
        (root.width, root.height) = (self.width, Self::HEIGHT);
    }
}

impl Widget for Row {
    fn root(&self) -> NodeId {
        self.root
    }

    fn update(&mut self, ui: &mut Ui) {
        Row::update(self, ui);
    }

    fn act(&mut self, action: &Action, _ui: &mut Ui) -> Handled {
        Row::act(self, action)
    }
}
