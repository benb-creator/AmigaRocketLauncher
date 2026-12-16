//! The marquee above the grid (`ux.md` 2.1): the focused item's title and one fact line, and
//! right-aligned the number of games in the view.

use arl_media::Colour;
use arl_media::text::Fit;

use super::Widget;
use crate::anim::{Animation, Target, Timeline};
use crate::text::{Label, Stage};
use crate::{NodeId, NodeKind, Scene, Ui, theme};

/// Title and fact line of the focused item; a new one fades in rising 8 units while the old one
/// fades out (`ux.md` 4, row 4). The owner shows a new item when the focus rests, not while a
/// direction is held.
pub struct Marquee {
    root: NodeId,
    /// Two sets of lines: one shown, the other fading out or waiting.
    lines: [Lines; 2],
    shown: usize,
    count: Label,
    width: f32,
}

/// The title and fact line of one item.
struct Lines {
    group: NodeId,
    title: Label,
    facts: Label,
    colour: Colour,
}

impl Marquee {
    /// The top of the marquee's area.
    const TOP: f32 = 134.0;
    /// The fact line and the count end with the area at 228.
    const FACTS_Y: f32 = 228.0 - Self::TOP - theme::LABEL.line;
    /// A new title comes in from this far below.
    const RISE: f32 = 8.0;

    /// An empty marquee in `parent`, between the safe margins of a canvas `width` units wide.
    pub fn new(scene: &mut Scene, parent: NodeId, width: f32) -> Marquee {
        let root = scene.add(parent, NodeKind::Group);
        let node = scene.node(root);
        (node.x, node.y) = (theme::SAFE_X, Self::TOP);
        let lines = [(); 2].map(|_| {
            let group = scene.add(root, NodeKind::Group);
            let title = Label::new(scene, group, theme::DISPLAY_L, Fit::default());
            let mut facts = Label::new(scene, group, theme::LABEL, Fit::default());
            facts.set_colour(scene, theme::TEXT_DIM);
            scene.node(facts.root()).y = Self::FACTS_Y;
            Lines {
                group,
                title,
                facts,
                colour: theme::TEXT_DIM,
            }
        });
        let mut count = Label::new(scene, root, theme::LABEL, Fit::default());
        count.set_colour(scene, theme::TEXT_DIM);
        scene.node(count.root()).y = Self::FACTS_Y;
        Marquee {
            root,
            lines,
            shown: 0,
            count,
            width,
        }
    }

    pub fn root(&self) -> NodeId {
        self.root
    }

    /// The title shown, or coming in.
    pub fn title(&self) -> &str {
        self.lines[self.shown].title.text()
    }

    pub fn facts(&self) -> &str {
        self.lines[self.shown].facts.text()
    }

    /// Shows an item: its title, and its fact line in `colour` (`theme::TEXT_DIM`, or
    /// `theme::ERROR` for a failed download). The same title again only replaces the fact line, without
    /// fading: a download's progress changes it at every percent.
    pub fn show(&mut self, stage: &mut impl Stage, title: &str, facts: &str, colour: Colour) {
        let shown = &mut self.lines[self.shown];
        if shown.title.text() == title {
            if shown.facts.text() != facts {
                shown.facts.set_text(stage, facts, None);
            }
            if shown.colour != colour {
                shown.facts.set_colour(stage.scene(), colour);
                shown.colour = colour;
            }
            return;
        }
        let old = shown.group;
        self.shown = 1 - self.shown;
        let (title_fit, facts_fit) = self.fits();
        let lines = &mut self.lines[self.shown];
        lines.title.set_fit(stage, title_fit);
        lines.title.set_text(stage, title, None);
        lines.facts.set_fit(stage, facts_fit);
        lines.facts.set_text(stage, facts, None);
        lines.facts.set_colour(stage.scene(), colour);
        lines.colour = colour;
        let new = lines.group;
        stage.animator().stop(new);
        let node = stage.scene().node(new);
        (node.y, node.opacity) = (Self::RISE, 0.0);
        stage.animator().play(
            Timeline::new()
                .tween(old, Target::Opacity(0.0), Animation::MarqueeOut)
                .tween(new, Target::Opacity(1.0), Animation::MarqueeIn)
                .tween(new, Target::Y(0.0), Animation::MarqueeIn),
        );
    }

    /// The number of games in the view, e.g. "2,431 games".
    pub fn set_count(&mut self, stage: &mut impl Stage, count: &str) {
        self.count.set_text(stage, count, None);
        self.lay_out(stage);
    }

    /// Lays out the marquee for a canvas `width` units wide.
    pub fn set_width(&mut self, stage: &mut impl Stage, width: f32) {
        self.width = width;
        self.lay_out(stage);
    }

    /// Shows texts once they are ready; the owner calls it from its `update()`. True if the scene changed.
    pub fn update(&mut self, stage: &mut impl Stage) -> bool {
        let mut changed = self.count.update(stage);
        for lines in &mut self.lines {
            changed |= lines.title.update(stage);
            changed |= lines.facts.update(stage);
        }
        changed
    }

    /// Places the count at the right margin; the fact lines end before it.
    fn lay_out(&mut self, stage: &mut impl Stage) {
        let (title_fit, facts_fit) = self.fits();
        let right = self.width - 2.0 * theme::SAFE_X;
        stage.scene().node(self.count.root()).x = right - self.count.size().0;
        for lines in &mut self.lines {
            lines.title.set_fit(stage, title_fit.clone());
            lines.facts.set_fit(stage, facts_fit.clone());
        }
    }

    /// One line each: the title across the marquee, the facts up to the count.
    fn fits(&self) -> (Fit, Fit) {
        let width = self.width - 2.0 * theme::SAFE_X;
        let count = self.count.size().0;
        let count = if count > 0.0 {
            count + theme::SPACE[4]
        } else {
            0.0
        };
        let fit = |width| Fit {
            width,
            lines: 1,
            ..Fit::default()
        };
        (fit(width), fit(width - count))
    }
}

impl Widget for Marquee {
    fn root(&self) -> NodeId {
        self.root
    }

    fn update(&mut self, ui: &mut Ui) {
        Marquee::update(self, ui);
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;
    use crate::texture::tests::Kit;

    fn opacity_and_y(kit: &Kit, node: NodeId) -> (f32, f32) {
        let node = kit.scene.get(node).unwrap();
        (node.opacity, node.y)
    }

    #[test]
    fn a_new_title_rises_in_while_the_old_one_fades_out() {
        let mut kit = Kit::new("marquee", 1 << 22);
        let root = kit.scene.root();
        let mut marquee = Marquee::new(&mut kit.scene, root, 1920.0);
        marquee.set_count(&mut kit, "2,431 games");
        let count = kit.scene.get(marquee.count.root()).unwrap();
        let right = 1920.0 - 2.0 * theme::SAFE_X;
        assert!((count.x + marquee.count.size().0 - right).abs() < 0.01);
        assert!(count.x > right / 2.0);

        marquee.show(
            &mut kit,
            "Solar Sails",
            "1991 · Platform · Orbit Works",
            theme::TEXT_DIM,
        );
        assert_eq!(marquee.title(), "Solar Sails");
        let first = marquee.lines[marquee.shown].group;
        assert_eq!(opacity_and_y(&kit, first), (0.0, Marquee::RISE));
        let start = Instant::now();
        kit.animator.advance(start, &mut kit.scene);
        kit.animator
            .advance(start + Duration::from_millis(80), &mut kit.scene);
        assert_eq!(
            opacity_and_y(&kit, first).0,
            0.0,
            "in after the old one is out"
        );
        kit.animator
            .advance(start + Duration::from_millis(200), &mut kit.scene);
        assert_eq!(opacity_and_y(&kit, first), (1.0, 0.0));
        // The same item changes nothing.
        marquee.show(
            &mut kit,
            "Solar Sails",
            "1991 · Platform · Orbit Works",
            theme::TEXT_DIM,
        );
        assert_eq!(marquee.lines[marquee.shown].group, first);
        kit.run();
        assert!(marquee.update(&mut kit));
        // A download's progress: the facts change in place.
        marquee.show(
            &mut kit,
            "Solar Sails",
            "Downloading · 42 %",
            theme::TEXT_DIM,
        );
        assert_eq!(marquee.lines[marquee.shown].group, first);
        assert_eq!(marquee.facts(), "Downloading · 42 %");
        assert_eq!(opacity_and_y(&kit, first), (1.0, 0.0));

        let failed =
            "Download failed: the server did not answer, and this is a long line that does not fit";
        marquee.show(&mut kit, "Zool", &failed.repeat(3), theme::ERROR);
        let second = &marquee.lines[marquee.shown];
        assert_ne!(second.group, first);
        assert!(second.facts.is_cut(), "the facts end before the count");
        let facts = kit.scene.get(second.facts.node()).unwrap();
        assert_eq!(facts.colour(), Some(theme::ERROR));
        let second = second.group;
        let start = Instant::now();
        kit.animator.advance(start, &mut kit.scene);
        kit.animator
            .advance(start + Duration::from_secs(1), &mut kit.scene);
        assert_eq!(opacity_and_y(&kit, first).0, 0.0);
        assert_eq!(opacity_and_y(&kit, second), (1.0, 0.0));
        assert_eq!(
            (marquee.title(), marquee.facts().is_empty()),
            ("Zool", false)
        );
    }
}
