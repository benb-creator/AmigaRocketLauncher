//! `ProgressRing`: a ring whose amber arc grows clockwise from 12 o'clock with the progress, or turns
//! while no value is known (`ux.md` 3 and 2.12; `ux.md` 4, rows 23 and 29).
//!
//! There are no shape textures yet: the ring is the tiles' focus ring (`TileLook::ring`), which is a
//! circle at its smallest size, and the arc is that ring in amber, cut by one clip per quarter.

use std::cell::Cell;
use std::f32::consts::TAU;
use std::rc::Rc;

use arl_media::Colour;

use crate::anim::{Animation, Target, Timeline};
use crate::bind::Frames;
use crate::text::Stage;
use crate::widget::button::set_area;
use crate::{NinePatchNode, NodeId, NodeKind, Scene, theme};

/// A ring of progress; its owner places `root()` and calls `update` each pass.
pub struct ProgressRing {
    root: NodeId,
    track: NodeId,
    /// A clip per quarter, clockwise from 12 o'clock, each holding the ring in amber.
    quarters: [(NodeId, NodeId); 4],
    /// Holds the arc in its position, so the animator eases it: x the length, y the start, in turns.
    arc: NodeId,
    size: f32,
    progress: Option<f32>,
    /// A turn of the arc ended: the next update starts another.
    turned: Rc<Cell<bool>>,
    frames: Frames,
    /// The arc the clips show: start and length in turns.
    shown: (f32, f32),
}

impl ProgressRing {
    /// The diameter at which the tiles' ring texture is a whole circle.
    const CIRCLE: f32 = 2.0 * (theme::RADIUS_COVER + theme::RING_GAP + theme::RING_WIDTH);
    /// The length of the arc that turns while no value is known.
    const TURNING: f32 = 0.25;

    /// An empty ring of `size` units at (0, 0) in `parent`, drawn with the tiles' ring `patch`.
    pub fn new(
        stage: &mut impl Stage,
        parent: NodeId,
        patch: NinePatchNode,
        size: f32,
        frames: &Frames,
    ) -> ProgressRing {
        let scene = stage.scene();
        let root = scene.add(parent, NodeKind::Group);
        set_area(scene, root, [0.0, 0.0, size, size]);
        let place = (size - Self::CIRCLE) / 2.0;
        let add_circle = |scene: &mut Scene, parent: NodeId, tint: Colour| {
            let circle = scene.add(parent, NodeKind::NinePatch(NinePatchNode { tint, ..patch }));
            let node = scene.node(circle);
            (node.x, node.y, node.width, node.height) = (place, place, Self::CIRCLE, Self::CIRCLE);
            node.scale = size / Self::CIRCLE;
            circle
        };
        let track = add_circle(scene, root, theme::LINE);
        let quarters = [(); 4].map(|_| {
            let clip = scene.add(root, NodeKind::Group);
            scene.node(clip).clip = true;
            (clip, add_circle(scene, clip, theme::ACCENT))
        });
        let arc = scene.add(root, NodeKind::Group);
        let mut ring = ProgressRing {
            root,
            track,
            quarters,
            arc,
            size,
            progress: Some(0.0),
            turned: Rc::default(),
            frames: frames.clone(),
            shown: (0.0, 0.0),
        };
        ring.show(stage.scene(), (0.0, 0.0));
        ring
    }

    pub fn root(&self) -> NodeId {
        self.root
    }

    pub fn progress(&self) -> Option<f32> {
        self.progress
    }

    /// The arc shown now: where it starts and how long it is, in turns from 12 o'clock.
    pub fn arc(&self) -> (f32, f32) {
        self.shown
    }

    /// A value from 0 to 1: the arc grows or shrinks to it in 200 ms. None: a quarter arc turns once
    /// a second; with reduced motion it stands still at the top.
    pub fn set_progress(&mut self, stage: &mut impl Stage, progress: Option<f32>) {
        let progress = progress.map(|value| value.clamp(0.0, 1.0));
        if progress == self.progress {
            return;
        }
        let turning = self.progress.is_none();
        self.progress = progress;
        match progress {
            Some(value) => {
                if turning {
                    stage.animator().stop(self.arc);
                    let node = stage.scene().node(self.arc);
                    (node.x, node.y) = (0.0, 0.0);
                }
                stage
                    .animator()
                    .animate(self.arc, Target::X(value), Animation::Progress);
            }
            None => {
                stage.animator().stop(self.arc);
                stage.scene().node(self.arc).x = Self::TURNING;
                self.turn(stage);
            }
        }
    }

    /// Takes the ring texture of another display scale.
    pub fn set_look(&self, scene: &mut Scene, patch: NinePatchNode) {
        let rings = self.quarters.iter().map(|&(_, ring)| ring);
        for node in rings.chain([self.track]) {
            let node = scene.node(node);
            let tint = node.colour().unwrap_or(theme::ACCENT);
            node.kind = NodeKind::NinePatch(NinePatchNode { tint, ..patch });
        }
    }

    /// Cuts the clips to the eased arc and keeps it turning. True if the scene changed.
    pub fn update(&mut self, stage: &mut impl Stage) -> bool {
        if self.turned.replace(false) && self.progress.is_none() {
            self.turn(stage);
        }
        let arc = stage
            .scene()
            .get(self.arc)
            .map_or(self.shown, |node| (node.y, node.x));
        if arc == self.shown {
            return false;
        }
        self.show(stage.scene(), arc);
        true
    }

    /// One turn of the arc; at its end it asks for a frame, and the next update starts another.
    fn turn(&mut self, stage: &mut impl Stage) {
        stage.scene().node(self.arc).y = 0.0;
        if !stage.animator().profile().moves() {
            return;
        }
        let (turned, frames) = (self.turned.clone(), self.frames.clone());
        stage.animator().play(
            Timeline::new()
                .tween(self.arc, Target::Y(1.0), Animation::ActivityTurn)
                .on_end(move |_| {
                    turned.set(true);
                    frames.request();
                }),
        );
    }

    /// Cuts each quarter's clip to the part of the arc in it. A cut is a line across the ring at the
    /// arc's end: upright near the top and bottom, level near the sides, where the ring runs across it.
    fn show(&mut self, scene: &mut Scene, (start, length): (f32, f32)) {
        self.shown = (start, length);
        let size = self.size;
        let centre = size / 2.0;
        // The middle of the ring's line.
        let middle = (size - theme::RING_WIDTH * size / Self::CIRCLE) / 2.0;
        let start = start.rem_euclid(1.0);
        let end = start + length.clamp(0.0, 1.0);
        let place = centre - Self::CIRCLE / 2.0;
        for (quarter, &(clip, ring)) in self.quarters.iter().enumerate() {
            let (first, last) = (quarter as f32 / 4.0, (quarter + 1) as f32 / 4.0);
            // The arc in this quarter, also where it runs past 12 o'clock into the next turn.
            let part = [0.0, 1.0]
                .into_iter()
                .map(|turn| ((start - turn).max(first), (end - turn).min(last)))
                .find(|(from, to)| from < to);
            let (left, right) = if quarter < 2 {
                (centre, size)
            } else {
                (0.0, centre)
            };
            let (top, bottom) = if quarter % 3 == 0 {
                (0.0, centre)
            } else {
                (centre, size)
            };
            let mut area = [left, top, right, bottom];
            match part {
                Some((from, to)) => {
                    for (at, keep_after) in [(from, true), (to, false)] {
                        if at == first || at == last {
                            continue;
                        }
                        let (sin, cos) = (at * TAU).sin_cos();
                        // Clockwise the ring runs along (cos, sin); the part kept lies ahead of the
                        // start and behind the end.
                        let (axis, point, ahead) = if cos.abs() >= sin.abs() {
                            (0, centre + middle * sin, cos > 0.0)
                        } else {
                            (1, centre - middle * cos, sin > 0.0)
                        };
                        if ahead == keep_after {
                            area[axis] = area[axis].max(point);
                        } else {
                            area[axis + 2] = area[axis + 2].min(point);
                        }
                    }
                }
                None => area = [left, top, left, top],
            }
            let [left, top, right, bottom] = area;
            set_area(
                scene,
                clip,
                [left, top, (right - left).max(0.0), (bottom - top).max(0.0)],
            );
            let node = scene.node(ring);
            (node.x, node.y) = (place - left, place - top);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use arl_core::Motion;

    use super::*;
    use crate::texture::tests::Kit;
    use crate::widget::tile::TileLook;
    use crate::{ThumbSize, theme};

    /// A ring of 30 units in a kit, with the tiles' textures.
    fn ring(kit: &mut Kit) -> ProgressRing {
        let look = TileLook::new(&mut *kit.display, 1.0, ThumbSize::S240).unwrap();
        let root = kit.scene.root();
        let frames = kit.frames.clone();
        ProgressRing::new(kit, root, look.ring, 30.0, &frames)
    }

    /// The area of each quarter's clip.
    fn clips(kit: &Kit, ring: &ProgressRing) -> Vec<[f32; 4]> {
        (ring.quarters.iter())
            .map(|&(clip, _)| {
                let node = kit.scene.get(clip).unwrap();
                [node.x, node.y, node.width, node.height]
            })
            .collect()
    }

    fn advance(kit: &mut Kit, ring: &mut ProgressRing, at: Instant) {
        kit.animator.advance(at, &mut kit.scene);
        ring.update(kit);
    }

    #[test]
    fn the_arc_eases_to_the_value_and_the_clips_follow() {
        let mut kit = Kit::new("t53-ring", 1 << 20);
        let mut ring = ring(&mut kit);
        assert!(
            clips(&kit, &ring)
                .iter()
                .all(|area| area[2] * area[3] == 0.0)
        );
        ring.set_progress(&mut kit, Some(0.5));
        let start = Instant::now();
        advance(&mut kit, &mut ring, start);
        advance(&mut kit, &mut ring, start + Duration::from_millis(100));
        let (_, length) = ring.arc();
        assert!(length > 0.1 && length < 0.4, "eased: {length}");
        advance(&mut kit, &mut ring, start + Duration::from_millis(300));
        assert_eq!(ring.arc(), (0.0, 0.5));
        let areas = clips(&kit, &ring);
        assert_eq!(
            areas[0],
            [15.0, 0.0, 15.0, 15.0],
            "the top-right quarter whole"
        );
        assert_eq!(areas[1], [15.0, 15.0, 15.0, 15.0]);
        assert!(areas[2][2] * areas[2][3] == 0.0 && areas[3][2] * areas[3][3] == 0.0);

        // A tenth more: the bottom-left quarter is cut by an upright line left of the middle.
        ring.set_progress(&mut kit, Some(0.6));
        advance(&mut kit, &mut ring, start + Duration::from_secs(1));
        advance(&mut kit, &mut ring, start + Duration::from_secs(2));
        let [x, y, width, height] = clips(&kit, &ring)[2];
        assert!(
            x < 15.0 && x > 0.0 && (x + width - 15.0).abs() < 1e-4,
            "{x} {width}"
        );
        assert_eq!((y, height), (15.0, 15.0));
        // The amber ring stays centred on the track whatever the clip.
        let (clip, amber) = ring.quarters[2];
        let (clip, amber) = (kit.scene.get(clip).unwrap(), kit.scene.get(amber).unwrap());
        let track = kit.scene.get(ring.track).unwrap();
        assert_eq!((clip.x + amber.x, clip.y + amber.y), (track.x, track.y));
        assert_eq!(amber.colour(), Some(theme::ACCENT));
        assert_eq!(track.colour(), Some(theme::LINE));
    }

    #[test]
    fn without_a_value_a_quarter_turns_once_a_second() {
        let mut kit = Kit::new("t53-ring-turn", 1 << 20);
        let mut ring = ring(&mut kit);
        ring.set_progress(&mut kit, None);
        let start = Instant::now();
        advance(&mut kit, &mut ring, start);
        advance(&mut kit, &mut ring, start + Duration::from_millis(500));
        let (at, length) = ring.arc();
        assert!((at - 0.5).abs() < 0.01 && length == 0.25, "{at} {length}");
        // Past the top: the arc lies in the last quarter and the first.
        advance(&mut kit, &mut ring, start + Duration::from_millis(900));
        let areas = clips(&kit, &ring);
        assert!(areas[0][2] > 0.0 && areas[3][2] > 0.0 && areas[1][2] * areas[1][3] == 0.0);
        // The turn ends, asks for a frame, and the next update starts another.
        kit.frames.take();
        advance(&mut kit, &mut ring, start + Duration::from_millis(1000));
        assert!(kit.frames.take());
        ring.update(&mut kit);
        advance(&mut kit, &mut ring, start + Duration::from_millis(1250));
        assert!(ring.arc().0 < 0.5);
        // A value stops the turn.
        ring.set_progress(&mut kit, Some(1.0));
        advance(&mut kit, &mut ring, start + Duration::from_secs(3));
        advance(&mut kit, &mut ring, start + Duration::from_secs(4));
        assert_eq!(ring.arc(), (0.0, 1.0));
    }

    #[test]
    fn with_reduced_motion_the_arc_stands_still() {
        let mut kit = Kit::new("t53-ring-still", 1 << 20);
        kit.animator.set_motion(Motion::Reduced);
        let mut ring = ring(&mut kit);
        ring.set_progress(&mut kit, None);
        advance(
            &mut kit,
            &mut ring,
            Instant::now() + Duration::from_millis(500),
        );
        assert_eq!(ring.arc(), (0.0, 0.25));
        ring.set_progress(&mut kit, Some(0.75));
        advance(&mut kit, &mut ring, Instant::now());
        assert_eq!(ring.arc(), (0.0, 0.75));
    }
}
