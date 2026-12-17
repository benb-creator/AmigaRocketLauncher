//! `LocationLine`: where in the tree the Library's grid is (`ux.md` 2.2), between the top bar and
//! the marquee. Left the Back button (inside a category) and the path, a part per level; right the
//! number of games in the view, and before it a running scan or stick preparation in words (2.15).
//! The parts above the current level can be focused and opened.

use arl_media::text::Fit;

use crate::screen::canvas_width;
use crate::text::{Label, Stage};
use crate::widget::back::BackButton;
use crate::widget::button::{add_plate, set_position};
use crate::widget::{Direction, FocusMove, Handled};
use crate::{Action, NodeId, NodeKind, Scene, ShapeNode, theme};

/// What on the location line can have the focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Spot {
    Back,
    /// The part that opens this level of the path (0: the tree's top).
    Level(usize),
}

/// The location line. Its owner sets the path and does what a spot stands for when `act` reports
/// Accept on it.
pub struct LocationLine {
    root: NodeId,
    back: BackButton,
    /// The levels' names, from the tree's down to where the grid is.
    names: Vec<String>,
    /// Behind the parts: the focus pill.
    pills: NodeId,
    parts: Vec<Part>,
    /// "›" between the parts.
    separators: Vec<Label>,
    count: Label,
    /// The running job before the count: its name, its percentage in `accent`, the time left.
    status: Option<Status>,
    status_labels: [Label; 3],
    focus: Option<Spot>,
    /// The last pointer position, in canvas units.
    pointer: (f32, f32),
}

/// A job as the location line says it: "Scanning GAMES-2 · 62 % · about 2 min left"; in a narrow
/// window without the time left, then with the short name ("Scanning · 62 %").
#[derive(Clone, Debug, PartialEq)]
pub struct Status {
    pub title: String,
    pub short: String,
    pub percent: Option<String>,
    pub left: Option<String>,
}

/// A part of the path shown: its words, and the level it opens; none for the last part.
struct Part {
    label: Label,
    level: Option<usize>,
    pill: NodeId,
}

impl LocationLine {
    pub const Y: f32 = 126.0;
    pub const HEIGHT: f32 = 44.0;
    /// "›" has this much room on either side.
    const SEPARATOR_GAP: f32 = 16.0;
    /// The path ends at least this far before the count, or before the status.
    const BEFORE_COUNT: f32 = 48.0;
    /// The status ends this far before the count.
    const BEFORE_STATUS: f32 = 24.0;
    /// The status leaves the path at least this much room.
    const PATH_ROOM: f32 = 560.0;
    /// The focus pill reaches this far beyond the text.
    const PILL_OUT: f32 = 12.0;
    const ELLIPSIS: &str = "…";

    pub fn new(scene: &mut Scene, parent: NodeId) -> LocationLine {
        let root = scene.add(parent, NodeKind::Group);
        let back = BackButton::new(scene, root, (theme::SAFE_X, Self::Y));
        scene.node(back.root()).visible = false;
        let pills = scene.add(root, NodeKind::Group);
        let mut count = Label::new(scene, root, theme::META, Fit::default());
        count.set_colour(scene, theme::TEXT_DIM);
        let y = Self::Y + (Self::HEIGHT - theme::META.line) / 2.0;
        scene.node(count.root()).y = y;
        let status_labels = [theme::TEXT_DIM, theme::ACCENT, theme::TEXT_DIM].map(|colour| {
            let mut label = Label::new(scene, root, theme::META, Fit::default());
            label.set_colour(scene, colour);
            scene.node(label.root()).y = y;
            label
        });
        LocationLine {
            root,
            back,
            names: Vec::new(),
            pills,
            parts: Vec::new(),
            separators: Vec::new(),
            count,
            status: None,
            status_labels,
            focus: None,
            pointer: (-1.0, -1.0),
        }
    }

    pub fn root(&self) -> NodeId {
        self.root
    }

    /// The path from the tree's full name down to where the grid is; the Back button shows below
    /// the top level. Parts that do not fit become one "…" next to the tree, those nearest the tree
    /// first; then the last part is cut.
    pub fn set_path(&mut self, stage: &mut impl Stage, names: &[String]) {
        let scene = stage.scene();
        for part in self.parts.drain(..) {
            scene.remove(part.label.root());
            scene.remove(part.pill);
        }
        for separator in self.separators.drain(..) {
            scene.remove(separator.root());
        }
        self.names = names.to_vec();
        let inside = names.len() > 1;
        self.back.set_shown(stage, inside);
        if names.is_empty() {
            return;
        }
        let labels: Vec<Label> = (names.iter())
            .map(|name| self.add_label(stage, name))
            .collect();
        let mut dots = Some(self.add_label(stage, Self::ELLIPSIS));
        let dots_width = dots.as_ref().map_or(0.0, |dots| dots.size().0);
        let separator = self.add_label(stage, "›");
        let gap = separator.size().0 + 2.0 * Self::SEPARATOR_GAP;
        stage.scene().remove(separator.root());
        let start = self.path_start(inside);
        let room = self.path_end(stage.scene()) - start;
        let widths: Vec<f32> = labels.iter().map(|label| label.size().0).collect();
        // The width of the path with the levels 1 to `hidden` as "…".
        let total = |hidden: usize| {
            let shown = widths.len() - hidden + usize::from(hidden > 0);
            let hidden_width: f32 = widths[1..=hidden].iter().sum();
            let dots = if hidden > 0 { dots_width } else { 0.0 };
            widths.iter().sum::<f32>() - hidden_width + dots + gap * (shown - 1) as f32
        };
        let most = names.len().saturating_sub(2);
        let hidden = (0..=most)
            .find(|&hidden| total(hidden) <= room)
            .unwrap_or(most);
        let last = labels.len() - 1;
        let mut shown: Vec<(Label, Option<usize>)> = Vec::new();
        for (level, label) in labels.into_iter().enumerate() {
            if level == 0 || level > hidden {
                shown.push((label, (level < last).then_some(level)));
                continue;
            }
            stage.scene().remove(label.root());
            if level == hidden
                && let Some(dots) = dots.take()
            {
                shown.push((dots, Some(level)));
            }
        }
        if let Some(dots) = dots {
            stage.scene().remove(dots.root());
        }
        let used = total(hidden);
        if used > room
            && let Some((label, _)) = shown.last_mut()
        {
            let fit = Fit {
                width: (label.size().0 - used + room).max(0.0),
                lines: 1,
                ..Fit::default()
            };
            label.set_fit(stage, fit);
        }
        let y = Self::Y + (Self::HEIGHT - theme::LABEL.line) / 2.0;
        let mut x = start;
        let count = shown.len();
        for (at, (mut label, level)) in shown.into_iter().enumerate() {
            let scene = stage.scene();
            let colour = match level {
                Some(_) => theme::TEXT_DIM,
                None => theme::TEXT,
            };
            label.set_colour(scene, colour);
            set_position(scene, label.root(), x, y);
            let width = label.size().0;
            let area = [
                x - Self::PILL_OUT,
                Self::Y,
                width + 2.0 * Self::PILL_OUT,
                Self::HEIGHT,
            ];
            let pill = add_plate(scene, self.pills, theme::TEXT, area, ShapeNode::PILL);
            scene.node(pill).visible = false;
            x += width;
            self.parts.push(Part { label, level, pill });
            if at + 1 < count {
                let mut separator = self.add_label(stage, "›");
                let scene = stage.scene();
                separator.set_colour(scene, theme::TEXT_FAINT);
                set_position(scene, separator.root(), x + Self::SEPARATOR_GAP, y);
                x += gap;
                self.separators.push(separator);
            }
        }
        let focus = (self.focus).filter(|spot| self.spots(stage.scene()).contains(spot));
        self.focus = None;
        self.set_focus(stage, focus);
    }

    /// The words of the path as shown, "›" between the parts.
    pub fn path(&self) -> String {
        let parts: Vec<&str> = self.parts.iter().map(|part| part.label.text()).collect();
        parts.join(" › ")
    }

    /// The number of games in the view, at the right margin.
    pub fn set_count(&mut self, stage: &mut impl Stage, count: &str) {
        self.count.set_text(stage, count, None);
        self.lay_out_count(stage.scene());
    }

    /// The running job before the count, or none; the path makes room for it.
    pub fn set_status(&mut self, stage: &mut impl Stage, status: Option<Status>) {
        if status == self.status {
            return;
        }
        let shown = status.is_some() != self.status.is_some();
        self.status = status;
        self.lay_out_status(stage);
        if shown {
            let names = self.names.clone();
            self.set_path(stage, &names);
        }
    }

    /// The status as shown, in one line.
    pub fn status(&self) -> String {
        self.status_labels.iter().map(Label::text).collect()
    }

    /// Whether the pointer is over the status (a click on it opens the Activity panel).
    pub fn on_status(&self, scene: &Scene) -> bool {
        let (x, y) = self.pointer;
        let start = scene
            .get(self.status_labels[0].root())
            .map_or(0.0, |node| node.x);
        let end = self.status_end(scene);
        self.status.is_some()
            && (Self::Y..Self::Y + Self::HEIGHT).contains(&y)
            && (start..end).contains(&x)
    }

    /// Lays the line out again for the canvas width.
    pub fn set_width(&mut self, stage: &mut impl Stage) {
        self.lay_out_count(stage.scene());
        self.lay_out_status(stage);
        let names = self.names.clone();
        self.set_path(stage, &names);
    }

    /// The focused spot; none while the focus is elsewhere on the screen.
    pub fn focused(&self) -> Option<Spot> {
        self.focus
    }

    pub fn set_focus(&mut self, stage: &mut impl Stage, spot: Option<Spot>) {
        if spot == self.focus {
            return;
        }
        for (spot, focused) in [(self.focus, false), (spot, true)] {
            match spot {
                Some(Spot::Back) => self.back.set_focus(stage, focused),
                Some(Spot::Level(level)) => {
                    let scene = stage.scene();
                    if let Some(part) =
                        (self.parts.iter_mut()).find(|part| part.level == Some(level))
                    {
                        scene.node(part.pill).visible = focused;
                        let ink = match focused {
                            true => theme::BG,
                            false => theme::TEXT_DIM,
                        };
                        part.label.set_colour(scene, ink);
                    }
                }
                None => {}
            }
        }
        self.focus = spot;
    }

    /// The first spot straight above the span from `left` to `right` (a tile); none if nothing
    /// focusable lies above it.
    pub fn spot_above(&self, scene: &Scene, left: f32, right: f32) -> Option<Spot> {
        self.spots(scene).into_iter().find(|&spot| {
            let (x, width) = self.place(scene, spot);
            x < right && x + width > left
        })
    }

    /// Left and Right move between the spots; at the ends the move is the owner's.
    pub fn focus(&mut self, direction: Direction, stage: &mut impl Stage) -> FocusMove {
        let spots = self.spots(stage.scene());
        let at = (self.focus).and_then(|focus| spots.iter().position(|&spot| spot == focus));
        let next = match (direction, at) {
            (Direction::Left, Some(at)) if at > 0 => spots[at - 1],
            (Direction::Right, Some(at)) if at + 1 < spots.len() => spots[at + 1],
            _ => return FocusMove::Edge,
        };
        self.set_focus(stage, Some(next));
        FocusMove::Moved
    }

    /// Accept on the focused spot (the owner then reads `focused()`), Left and Right between the
    /// spots; the pointer focuses and a click accepts.
    pub fn act(&mut self, action: &Action, stage: &mut impl Stage) -> Handled {
        let handled = |yes| if yes { Handled::Yes } else { Handled::No };
        match action {
            Action::Left => handled(self.focus(Direction::Left, stage) == FocusMove::Moved),
            Action::Right => handled(self.focus(Direction::Right, stage) == FocusMove::Moved),
            Action::Accept => {
                if self.focus == Some(Spot::Back) {
                    self.back.press(stage);
                }
                handled(self.focus.is_some())
            }
            Action::Point(x, y) => {
                self.pointer = (*x, *y);
                let spot = self.spot_at(stage.scene());
                if spot.is_some() {
                    self.set_focus(stage, spot);
                }
                handled(spot.is_some())
            }
            Action::Click if self.focus.is_some() && self.spot_at(stage.scene()) == self.focus => {
                Handled::Yes
            }
            _ => Handled::No,
        }
    }

    /// Shows texts whose textures became ready. True if the scene changed.
    pub fn update(&mut self, stage: &mut impl Stage) -> bool {
        let mut changed = self.count.update(stage);
        for label in &mut self.status_labels {
            changed |= label.update(stage);
        }
        for part in &mut self.parts {
            changed |= part.label.update(stage);
        }
        for separator in &mut self.separators {
            changed |= separator.update(stage);
        }
        changed
    }

    /// The spots shown, left to right.
    fn spots(&self, scene: &Scene) -> Vec<Spot> {
        let back = self.back.is_shown(scene).then_some(Spot::Back);
        back.into_iter()
            .chain(
                self.parts
                    .iter()
                    .filter_map(|part| part.level.map(Spot::Level)),
            )
            .collect()
    }

    /// The left edge and width of a spot.
    fn place(&self, scene: &Scene, spot: Spot) -> (f32, f32) {
        match spot {
            Spot::Back => (theme::SAFE_X, BackButton::SIZE),
            Spot::Level(level) => (self.parts.iter())
                .find(|part| part.level == Some(level))
                .and_then(|part| scene.get(part.pill))
                .map_or((0.0, 0.0), |pill| (pill.x, pill.width)),
        }
    }

    /// The spot under the pointer.
    fn spot_at(&self, scene: &Scene) -> Option<Spot> {
        let (x, y) = self.pointer;
        if !(Self::Y..Self::Y + Self::HEIGHT).contains(&y) {
            return None;
        }
        self.spots(scene).into_iter().find(|&spot| {
            let (left, width) = self.place(scene, spot);
            x >= left && x < left + width
        })
    }

    fn add_label(&self, stage: &mut impl Stage, text: &str) -> Label {
        let mut label = Label::new(stage.scene(), self.root, theme::LABEL, Fit::default());
        label.set_text(stage, text, None);
        label
    }

    /// The path starts at the safe margin, or after the Back button.
    fn path_start(&self, inside: bool) -> f32 {
        match inside {
            true => BackButton::TITLE_X,
            false => theme::SAFE_X,
        }
    }

    /// Where the path's room ends: before the status, else before the count.
    fn path_end(&self, scene: &Scene) -> f32 {
        let start = match self.status {
            Some(_) => scene
                .get(self.status_labels[0].root())
                .map_or(0.0, |node| node.x),
            None => canvas_width(scene) - theme::SAFE_X - self.count.size().0,
        };
        start - Self::BEFORE_COUNT
    }

    /// Where the status ends: before the count.
    fn status_end(&self, scene: &Scene) -> f32 {
        canvas_width(scene) - theme::SAFE_X - self.count.size().0 - Self::BEFORE_STATUS
    }

    /// The status in the longest form that leaves the path its room: without the time left, then
    /// with the short name.
    fn lay_out_status(&mut self, stage: &mut impl Stage) {
        const DOT: &str = " · ";
        let texts: [String; 3] = match &self.status {
            None => Default::default(),
            Some(status) => {
                let room = self.status_end(stage.scene()) - theme::SAFE_X - Self::PATH_ROOM;
                let left = status.left.as_ref().map(|left| format!("{DOT}{left}"));
                let forms = [
                    (&status.title, left.clone().unwrap_or_default()),
                    (&status.title, String::new()),
                    (&status.short, String::new()),
                ];
                let percent = status.percent.clone().unwrap_or_default();
                let lead = |title: &String| match percent.is_empty() {
                    true => title.clone(),
                    false => format!("{title}{DOT}"),
                };
                let mut chosen = None;
                for (title, tail) in &forms {
                    let texts = [lead(title), percent.clone(), tail.clone()];
                    for (label, text) in self.status_labels.iter_mut().zip(&texts) {
                        label.set_text(stage, text, None);
                    }
                    let width: f32 = self.status_labels.iter().map(|label| label.size().0).sum();
                    if width <= room {
                        chosen = Some(texts);
                        break;
                    }
                }
                chosen.unwrap_or_else(|| [lead(&status.short), percent.clone(), String::new()])
            }
        };
        for (label, text) in self.status_labels.iter_mut().zip(&texts) {
            if label.text() != text {
                label.set_text(stage, text, None);
            }
        }
        let scene = stage.scene();
        let mut x = self.status_end(scene)
            - self
                .status_labels
                .iter()
                .map(|label| label.size().0)
                .sum::<f32>();
        for label in &self.status_labels {
            scene.node(label.root()).x = x;
            x += label.size().0;
        }
    }

    fn lay_out_count(&mut self, scene: &mut Scene) {
        let x = canvas_width(scene) - theme::SAFE_X - self.count.size().0;
        scene.node(self.count.root()).x = x;
    }
}
