//! `Row`: one line of a panel or list, with a label and on the right a value, an arrow to a sub-list,
//! a tick box on the left, or the amber mark of the current entry.

use arl_media::Colour;
use arl_media::text::{Face, Fit, TextStyle};

use crate::anim::{Animation, Target, Timeline};
use crate::text::{Label, Stage};
use crate::widget::button::{CLEAR, Ring, add_rect, set_area, set_position};
use crate::widget::{Handled, Widget};
use crate::{Action, NodeId, NodeKind, Scene, Ui, theme};

/// A row of a panel or list, inverted while focused (`ux.md` 1.5). Its owner places `root()`.
pub struct Row {
    root: NodeId,
    plate: NodeId,
    label: Label,
    value: Label,
    /// The arrow to a sub-list, or empty.
    more: Label,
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
    mark: Label,
    frame: Ring,
    on: bool,
}

impl Tick {
    /// The box's place in the row.
    const AREA: [f32; 4] = [Row::INSET, 14.0, Row::TICK, Row::TICK];

    fn new(stage: &mut impl Stage, parent: NodeId, on: bool) -> Tick {
        const MARK: TextStyle = TextStyle::new(Face::SemiBold, 24.0, 28.0);
        let scene = stage.scene();
        let fill = add_rect(scene, parent, theme::ACCENT, Self::AREA);
        let frame = Ring::new(scene, parent, theme::TEXT_FAINT, 2.0);
        frame.set_area(scene, Self::AREA);
        let mut mark = Label::new(scene, parent, MARK, Fit::default());
        mark.set_colour(scene, theme::BG);
        mark.set_text(stage, "✓", None);
        let (width, height) = mark.size();
        let [x, y, size, _] = Self::AREA;
        let (x, y) = (x + (size - width) / 2.0, y + (size - height) / 2.0);
        set_position(stage.scene(), mark.root(), x, y);
        let mut tick = Tick {
            fill,
            mark,
            frame,
            on,
        };
        tick.set(stage.scene(), on);
        tick
    }

    fn set(&mut self, scene: &mut Scene, on: bool) {
        self.on = on;
        for node in [self.fill, self.mark.root()] {
            scene.node(node).visible = on;
        }
        scene.node(self.frame.root()).visible = !on;
    }

    fn remove(self, scene: &mut Scene) {
        for node in [self.fill, self.mark.root(), self.frame.root()] {
            scene.remove(node);
        }
    }
}

impl Row {
    pub const HEIGHT: f32 = 56.0;
    /// Label and value keep this far from the edges.
    const INSET: f32 = 16.0;
    const TICK: f32 = 28.0;

    pub fn new(stage: &mut impl Stage, parent: NodeId, width: f32, text: &str) -> Row {
        let scene = stage.scene();
        let root = scene.add(parent, NodeKind::Group);
        let plate = scene.add(root, NodeKind::Rect(CLEAR));
        let bar = add_rect(scene, root, theme::ACCENT, [0.0, 12.0, 5.0, 32.0]);
        scene.node(bar).visible = false;
        let line = Fit {
            lines: 1,
            ..Fit::default()
        };
        let label = Label::new(scene, root, theme::BODY, line.clone());
        let value = Label::new(scene, root, theme::META, line.clone());
        let more = Label::new(scene, root, theme::BODY, line);
        let mut row = Row {
            root,
            plate,
            label,
            value,
            more,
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

    /// Shows the arrow of a row that opens a sub-list.
    pub fn set_more(&mut self, stage: &mut impl Stage, more: bool) {
        self.more.set_text(stage, if more { "›" } else { "" }, None);
        self.lay_out(stage);
    }

    /// A tick box, ticked or not; none for a row without one.
    pub fn set_tick(&mut self, stage: &mut impl Stage, tick: Option<bool>) {
        self.tick = match (tick, self.tick.take()) {
            (Some(on), Some(mut kept)) => {
                kept.set(stage.scene(), on);
                Some(kept)
            }
            (Some(on), None) => Some(Tick::new(stage, self.root, on)),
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
        stage.animator().play(
            Timeline::new()
                .tween(self.plate, Target::Colour(plate), Animation::ControlFocus)
                .tween(
                    self.label.node(),
                    Target::Colour(label),
                    Animation::ControlFocus,
                )
                .tween(
                    self.value.node(),
                    Target::Colour(value),
                    Animation::ControlFocus,
                )
                .tween(
                    self.more.node(),
                    Target::Colour(value),
                    Animation::ControlFocus,
                ),
        );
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
        let mut changed = self.label.update(stage);
        changed |= self.value.update(stage);
        changed |= self.more.update(stage);
        if let Some(tick) = &mut self.tick {
            changed |= tick.mark.update(stage);
        }
        changed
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
        self.more.set_colour(scene, value);
    }

    fn lay_out(&mut self, stage: &mut impl Stage) {
        // The arrow sits in a box of this width at the right edge.
        const ARROW: f32 = 28.0;
        let start = Self::INSET
            + if self.tick.is_some() {
                Self::TICK + 20.0
            } else {
                0.0
            };
        let (arrow, _) = self.more.size();
        let arrow_box = if arrow > 0.0 { ARROW } else { 0.0 };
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
        let arrow_x = self.width - Self::INSET - (ARROW + arrow) / 2.0;
        set_position(scene, self.more.root(), arrow_x, text_y);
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
