//! `IndexBar`: the sections of the grid's order for jumping with L and R (`ux.md` 2.3, "Index";
//! `ux.md` 4, row 16). While jumping, a strip at the right edge lists the sections with the current one
//! in amber, and a bubble in the middle of the screen shows it large; both go after a while.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use arl_media::text::{Align, Face, Fit, TextStyle};
use arl_model::{Section, SectionLabel};

use crate::anim::{Animation, Target, Timeline};
use crate::screen::canvas_width;
use crate::text::{Label, Stage};
use crate::texts::{Texts, Word};
use crate::widget::button::{add_plate, add_rect, set_area, set_position};
use crate::{NodeId, NodeKind, Scene, theme};

/// The index of a grid: strip and bubble. The owner passes the sections of its view and moves the
/// grid's focus to the entry a jump returns.
pub struct IndexBar {
    texts: Texts,
    root: NodeId,
    strip: NodeId,
    plate: NodeId,
    /// One per section; a label stays hidden where sections are too many to show each.
    labels: Vec<Label>,
    /// The sections the labels show.
    sections: Rc<[Section]>,
    /// The section shown in amber and in the bubble.
    current: Option<usize>,
    bubble: NodeId,
    bubble_plate: NodeId,
    bubble_label: Label,
    /// The strip's width: at least `WIDTH`, wider for words ("This month").
    strip_width: f32,
    /// The last pointer position, in canvas units.
    pointer: (f32, f32),
}

/// An entry to jump to, asked for where the grid is out of reach (the View panel's "Jump to…" list)
/// and done by the screen that owns the grid: the index of a section of its view.
#[derive(Clone, Debug, Default)]
pub struct JumpRequest(Rc<Cell<Option<usize>>>);

impl JumpRequest {
    pub fn new() -> JumpRequest {
        JumpRequest::default()
    }

    /// Asks for a jump to the section at `section`.
    pub fn set(&self, section: usize) {
        self.0.set(Some(section));
    }

    /// The section asked for, once.
    pub fn take(&self) -> Option<usize> {
        self.0.take()
    }
}

impl IndexBar {
    /// The strip's least width, at the right edge inside the safe margin.
    pub const WIDTH: f32 = 96.0;
    /// The pointer this near the right edge shows the strip.
    const POINTER_EDGE: f32 = 96.0;
    /// The labels lie between these.
    const TOP: f32 = 134.0;
    const BOTTOM: f32 = 986.0;
    /// The largest and the smallest distance between labels; with less room, not every label shows.
    const PITCH: f32 = 40.0;
    const MIN_PITCH: f32 = 28.0;
    /// The bubble's plate.
    const BUBBLE: f32 = 280.0;
    /// The strip stays this long after the last use, the bubble this long after the last jump.
    const STRIP_STAYS: Duration = Duration::from_millis(1500);
    const BUBBLE_STAYS: Duration = Duration::from_millis(600);

    /// A hidden index in `parent` (at the canvas origin), with the words of `texts`.
    pub fn new(scene: &mut Scene, parent: NodeId, texts: Texts) -> IndexBar {
        const LARGE: TextStyle = TextStyle::new(Face::Title, 160.0, 160.0);
        let root = scene.add(parent, NodeKind::Group);
        let strip = scene.add(root, NodeKind::Group);
        let mut plate_colour = theme::BG;
        plate_colour.a = 235;
        let plate = add_rect(scene, strip, plate_colour, [0.0; 4]);
        scene.node(strip).opacity = 0.0;
        let bubble = scene.add(root, NodeKind::Group);
        let bubble_plate = add_plate(
            scene,
            bubble,
            theme::SURFACE,
            [0.0; 4],
            theme::RADIUS_DIALOG,
        );
        let mut bubble_label = Label::new(scene, bubble, LARGE, Fit::default());
        bubble_label.set_colour(scene, theme::TEXT);
        scene.node(bubble).opacity = 0.0;
        IndexBar {
            texts,
            root,
            strip,
            plate,
            labels: Vec::new(),
            sections: Rc::from([]),
            current: None,
            bubble,
            bubble_plate,
            bubble_label,
            strip_width: Self::WIDTH,
            pointer: (-1.0, -1.0),
        }
    }

    pub fn root(&self) -> NodeId {
        self.root
    }

    /// The label of the section shown as current.
    pub fn current(&self) -> Option<SectionLabel> {
        Some(self.sections.get(self.current?)?.label)
    }

    /// The name of a section: "#", "M", "1991", "4★", "This week".
    pub fn name(texts: &Texts, label: SectionLabel) -> String {
        match label {
            SectionLabel::Letter(letter) => letter.to_string(),
            SectionLabel::Digits => "#".into(),
            SectionLabel::Year(year) => year.0.to_string(),
            SectionLabel::Stars(stars) => texts.fill(Word::StarsSection, &[&stars.to_string()]),
            SectionLabel::Today => texts.get(Word::Today).into(),
            SectionLabel::ThisWeek => texts.get(Word::ThisWeek).into(),
            SectionLabel::ThisMonth => texts.get(Word::ThisMonth).into(),
            SectionLabel::Earlier => texts.get(Word::Earlier).into(),
        }
    }

    /// The section to jump to from the entry at `focused`: the next section, or the one before the
    /// section of the focused entry. None at the ends and without sections.
    pub fn target(sections: &[Section], focused: Option<usize>, forward: bool) -> Option<usize> {
        // The section of the focused entry: the last one that starts at or before it.
        let here = focused.and_then(|at| sections.iter().rposition(|section| section.first <= at));
        match (here, forward) {
            (Some(here), true) => (here + 1 < sections.len()).then_some(here + 1),
            (None, true) => (!sections.is_empty()).then_some(0),
            (Some(here), false) => here.checked_sub(1),
            (None, false) => None,
        }
    }

    /// L or R: shows the target section in strip and bubble and returns the entry to focus; none at
    /// the ends.
    pub fn jump(
        &mut self,
        stage: &mut impl Stage,
        sections: &Rc<[Section]>,
        focused: Option<usize>,
        forward: bool,
    ) -> Option<usize> {
        let at = Self::target(sections, focused, forward)?;
        self.show(stage, sections, at);
        Some(sections[at].first)
    }

    /// Shows the section at `at` as current in strip and bubble, as a jump there does.
    pub fn show(&mut self, stage: &mut impl Stage, sections: &Rc<[Section]>, at: usize) {
        self.set_sections(stage, sections);
        self.set_current(stage, Some(at));
        let name = Self::name(&self.texts, sections[at].label);
        self.bubble_label.set_text(stage, &name, None);
        let (width, height) = self.bubble_label.size();
        let size = Self::BUBBLE.max(width + 2.0 * theme::SPACE[4]);
        let scene = stage.scene();
        let (x, y) = (
            (canvas_width(scene) - size) / 2.0,
            (theme::HEIGHT - Self::BUBBLE) / 2.0,
        );
        set_area(scene, self.bubble, [x, y, size, Self::BUBBLE]);
        set_area(scene, self.bubble_plate, [0.0, 0.0, size, Self::BUBBLE]);
        let label = [(size - width) / 2.0, (Self::BUBBLE - height) / 2.0];
        set_position(scene, self.bubble_label.root(), label[0], label[1]);
        let node = scene.node(self.bubble);
        if node.opacity == 0.0 {
            node.scale = 0.8;
        }
        stage.animator().play(
            Timeline::new()
                .tween(self.bubble, Target::Opacity(1.0), Animation::BubbleIn)
                .tween(self.bubble, Target::Scale(1.0), Animation::BubbleIn)
                .then()
                .pause(Self::BUBBLE_STAYS)
                .tween(self.bubble, Target::Opacity(0.0), Animation::BubbleOut),
        );
        self.show_strip(stage);
    }

    /// The pointer moved: within `POINTER_EDGE` of the right edge the strip shows the sections.
    /// True while the pointer is over the shown strip.
    pub fn point(
        &mut self,
        stage: &mut impl Stage,
        sections: &Rc<[Section]>,
        x: f32,
        y: f32,
    ) -> bool {
        self.pointer = (x, y);
        let width = canvas_width(stage.scene());
        if x >= width - Self::POINTER_EDGE && !sections.is_empty() {
            self.set_sections(stage, sections);
            self.show_strip(stage);
        }
        self.over_strip(stage.scene())
    }

    /// A click on the strip: shows the section under the pointer and returns its first entry.
    pub fn click(&mut self, stage: &mut impl Stage) -> Option<usize> {
        if !self.over_strip(stage.scene()) || self.sections.is_empty() {
            return None;
        }
        let (step, pitch) = self.spacing();
        let row = ((self.pointer.1 - Self::TOP) / pitch).floor().max(0.0) as usize;
        let at = (row * step).min(self.sections.len() - 1);
        let sections = self.sections.clone();
        self.show(stage, &sections, at);
        Some(sections[at].first)
    }

    /// Shows texts whose textures became ready. True if the scene changed.
    pub fn update(&mut self, stage: &mut impl Stage) -> bool {
        let mut changed = self.bubble_label.update(stage);
        for label in &mut self.labels {
            changed |= label.update(stage);
        }
        changed
    }

    /// Makes the labels for `sections` when they are others than shown.
    fn set_sections(&mut self, stage: &mut impl Stage, sections: &Rc<[Section]>) {
        if self.sections == *sections {
            return;
        }
        let scene = stage.scene();
        for label in self.labels.drain(..) {
            scene.remove(label.root());
        }
        let fit = Fit {
            align: Align::Centre,
            lines: 1,
            ..Fit::default()
        };
        for section in sections.iter() {
            let name = Self::name(&self.texts, section.label);
            let mut label = Label::new(stage.scene(), self.strip, theme::META, fit.clone());
            label.set_colour(stage.scene(), theme::TEXT_DIM);
            label.set_text(stage, &name, None);
            self.labels.push(label);
        }
        self.sections = sections.clone();
        self.current = None;
        self.lay_out(stage);
    }

    /// Marks the section at `at` in amber.
    fn set_current(&mut self, stage: &mut impl Stage, at: Option<usize>) {
        for (index, label) in self.labels.iter_mut().enumerate() {
            let current = at == Some(index);
            if current == (self.current == Some(index)) {
                continue;
            }
            let (colour, style) = match current {
                true => (theme::ACCENT, theme::LABEL),
                false => (theme::TEXT_DIM, theme::META),
            };
            label.set_colour(stage.scene(), colour);
            label.set_style(stage, style);
        }
        self.current = at;
        self.lay_out(stage);
    }

    /// Slides the strip in, or keeps it, and lets it go `STRIP_STAYS` after now.
    fn show_strip(&mut self, stage: &mut impl Stage) {
        let width = canvas_width(stage.scene());
        let shown = width - theme::SAFE_X - self.strip_width;
        let node = stage.scene().node(self.strip);
        if node.opacity == 0.0 {
            node.x = shown + theme::SPACE[2];
        }
        stage.animator().play(
            Timeline::new()
                .tween(self.strip, Target::X(shown), Animation::IndexBarIn)
                .tween(self.strip, Target::Opacity(1.0), Animation::IndexBarIn)
                .then()
                .pause(Self::STRIP_STAYS)
                .tween(self.strip, Target::Opacity(0.0), Animation::IndexBarOut),
        );
    }

    /// Every `step`-th label shows, `pitch` apart, so the labels fit between `TOP` and `BOTTOM`.
    fn spacing(&self) -> (usize, f32) {
        let room = Self::BOTTOM - Self::TOP;
        let count = self.sections.len().max(1);
        let step = (count as f32 * Self::MIN_PITCH / room).ceil().max(1.0) as usize;
        let rows = count.div_ceil(step);
        (step, (room / rows as f32).min(Self::PITCH))
    }

    fn over_strip(&self, scene: &Scene) -> bool {
        let (x, y) = self.pointer;
        scene.get(self.strip).is_some_and(|strip| {
            strip.opacity > 0.0 && x >= strip.x && (Self::TOP..Self::BOTTOM).contains(&y)
        })
    }

    /// Places the labels under each other in the strip, the current one always, and sizes the strip
    /// for the canvas width.
    pub fn lay_out(&mut self, stage: &mut impl Stage) {
        let widest = self
            .labels
            .iter()
            .map(|label| label.size().0)
            .fold(0.0, f32::max);
        self.strip_width = Self::WIDTH.max(widest + 2.0 * theme::SPACE[1]);
        let (step, pitch) = self.spacing();
        let scene = stage.scene();
        let width = canvas_width(scene);
        let strip = scene.node(self.strip);
        strip.width = self.strip_width + theme::SAFE_X;
        strip.height = theme::HEIGHT;
        if strip.opacity == 0.0 {
            strip.x = width - theme::SAFE_X - self.strip_width;
        }
        set_area(
            scene,
            self.plate,
            [0.0, 0.0, self.strip_width + theme::SAFE_X, theme::HEIGHT],
        );
        for (index, label) in self.labels.iter().enumerate() {
            let shown = index % step == 0 || Some(index) == self.current;
            let (label_width, height) = label.size();
            let row = (index / step) as f32;
            let y = Self::TOP + row * pitch + (pitch - height) / 2.0;
            let node = scene.node(label.root());
            node.visible = shown;
            set_position(
                scene,
                label.root(),
                (self.strip_width - label_width) / 2.0,
                y,
            );
        }
    }
}
