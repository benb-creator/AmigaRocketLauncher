//! Animation: tweens and timelines of node properties, the curves and the motion table of `ux.md` 4.

pub mod curve;
pub mod motion;

use std::time::{Duration, Instant};

use arl_core::Motion;
use arl_media::Colour;

pub use curve::Curve;
pub use motion::{Animation, FullMotion, MotionProfile, ReducedMotion, Timing};

use crate::{NodeId, Property, Scene};

/// Runs tweens of node properties; a new tween on the same node and property starts from the current value.
///
/// Tweens start at the first `advance()` after they were played, so callers need no clock.
pub struct Animator {
    profile: Box<dyn MotionProfile>,
    /// In the order they were played; a later tween on the same property sees the earlier one's end.
    tweens: Vec<Tween>,
    endings: Vec<Ending>,
    next_timeline: u64,
}

impl Animator {
    pub fn new() -> Animator {
        Animator {
            profile: Box::new(FullMotion),
            tweens: Vec::new(),
            endings: Vec::new(),
            next_timeline: 0,
        }
    }

    /// Chooses the motion profile; tweens already playing keep their timing.
    pub fn set_motion(&mut self, motion: Motion) {
        self.profile = match motion {
            Motion::Full => Box::new(FullMotion),
            Motion::Reduced => Box::new(ReducedMotion),
        };
    }

    pub fn profile(&self) -> &dyn MotionProfile {
        self.profile.as_ref()
    }

    /// Plays one tween.
    pub fn animate(&mut self, node: NodeId, target: Target, animation: Animation) {
        self.play(Timeline::new().tween(node, target, animation));
    }

    /// Plays a timeline; its tweens replace those of earlier timelines on the same node and property.
    pub fn play(&mut self, timeline: Timeline) {
        let id = self.next_timeline;
        self.next_timeline += 1;
        let mut mark = Duration::ZERO;
        let mut end = Duration::ZERO;
        for step in timeline.steps {
            match step {
                Step::Tween(node, target, animation) => {
                    let (property, to) = target.split();
                    let timing = self.profile.timing(animation, property);
                    let start = mark + timing.delay;
                    end = end.max(start + timing.duration);
                    // The replaced tween leaves the node at its current value, where this one starts.
                    self.tweens.retain(|tween| {
                        tween.timeline == id || tween.node != node || tween.property != property
                    });
                    self.tweens.push(Tween {
                        timeline: id,
                        node,
                        property,
                        from: None,
                        to,
                        start: Start::After(start),
                        duration: timing.duration,
                        curve: timing.curve,
                    });
                }
                Step::Then => mark = end,
                Step::Pause(pause) => {
                    mark += pause;
                    end = end.max(mark);
                }
            }
        }
        if let Some(action) = timeline.end {
            self.endings.push(Ending {
                timeline: id,
                at: Start::After(end),
                action,
            });
        }
    }

    /// Stops the tweens of a node where they are.
    pub fn stop(&mut self, node: NodeId) {
        self.tweens.retain(|tween| tween.node != node);
    }

    /// Sets the animated properties for the time `now`, then runs the actions of ended timelines.
    pub fn advance(&mut self, now: Instant, scene: &mut Scene) {
        self.tweens.retain_mut(|tween| {
            let start = tween.start.at(now);
            if now < start {
                return true;
            }
            let Some(node) = scene.get(tween.node) else {
                return false;
            };
            let from = *tween.from.get_or_insert_with(|| node.value(tween.property));
            let elapsed = now - start;
            let running = elapsed < tween.duration;
            let value = if running {
                let progress = tween
                    .curve
                    .at(elapsed.as_secs_f32() / tween.duration.as_secs_f32());
                std::array::from_fn(|lane| from[lane] + (tween.to[lane] - from[lane]) * progress)
            } else {
                tween.to
            };
            scene.node(tween.node).set_value(tween.property, value);
            running
        });
        let tweens = &self.tweens;
        let ended: Vec<Ending> = self
            .endings
            .extract_if(.., |ending| {
                now >= ending.at.at(now)
                    && !tweens.iter().any(|tween| tween.timeline == ending.timeline)
            })
            .collect();
        for ending in ended {
            (ending.action)(scene);
        }
    }

    /// How long the main loop may wait before the next `advance()`: zero while something moves,
    /// the time until the next tween or action is due, none when nothing is planned.
    pub fn wait(&self, now: Instant) -> Option<Duration> {
        let tweens = self.tweens.iter().map(|tween| tween.start);
        let endings = self.endings.iter().map(|ending| ending.at);
        tweens
            .chain(endings)
            .map(|start| match start {
                Start::After(_) => Duration::ZERO,
                Start::At(at) => at.saturating_duration_since(now),
            })
            .min()
    }
}

impl Default for Animator {
    fn default() -> Self {
        Self::new()
    }
}

/// A value to move a node property to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    X(f32),
    Y(f32),
    Scale(f32),
    Opacity(f32),
    Colour(Colour),
}

impl Target {
    fn split(self) -> (Property, [f32; 4]) {
        match self {
            Target::X(x) => (Property::X, [x, 0.0, 0.0, 0.0]),
            Target::Y(y) => (Property::Y, [y, 0.0, 0.0, 0.0]),
            Target::Scale(scale) => (Property::Scale, [scale, 0.0, 0.0, 0.0]),
            Target::Opacity(opacity) => (Property::Opacity, [opacity, 0.0, 0.0, 0.0]),
            Target::Colour(colour) => (
                Property::Colour,
                [colour.r, colour.g, colour.b, colour.a].map(f32::from),
            ),
        }
    }
}

/// Tweens that play together and one after another, and an action at the end.
///
/// Each tween starts at the mark plus its animation's delay; the mark starts at zero.
#[derive(Default)]
pub struct Timeline {
    steps: Vec<Step>,
    end: Option<EndAction>,
}

/// What runs when a timeline ends.
type EndAction = Box<dyn FnOnce(&mut Scene)>;

enum Step {
    Tween(NodeId, Target, Animation),
    Then,
    Pause(Duration),
}

impl Timeline {
    pub fn new() -> Timeline {
        Timeline::default()
    }

    /// Adds a tween to `target`; it starts from the value the property has then.
    pub fn tween(mut self, node: NodeId, target: Target, animation: Animation) -> Timeline {
        self.steps.push(Step::Tween(node, target, animation));
        self
    }

    /// Moves the mark to the end of everything added so far.
    pub fn then(mut self) -> Timeline {
        self.steps.push(Step::Then);
        self
    }

    /// Moves the mark on by `pause`.
    pub fn pause(mut self, pause: Duration) -> Timeline {
        self.steps.push(Step::Pause(pause));
        self
    }

    /// Runs `action` once the timeline has passed its end and none of its tweens plays any more,
    /// also when later timelines replaced them.
    pub fn on_end(mut self, action: impl FnOnce(&mut Scene) + 'static) -> Timeline {
        self.end = Some(Box::new(action));
        self
    }
}

struct Tween {
    timeline: u64,
    node: NodeId,
    property: Property,
    /// Read from the node when the tween starts.
    from: Option<[f32; 4]>,
    to: [f32; 4],
    start: Start,
    duration: Duration,
    curve: Curve,
}

struct Ending {
    timeline: u64,
    at: Start,
    action: EndAction,
}

/// When something starts: after a delay from the first `advance()` after `play()`, then at a time.
#[derive(Clone, Copy)]
enum Start {
    After(Duration),
    At(Instant),
}

impl Start {
    /// The time, fixed on the first call.
    fn at(&mut self, now: Instant) -> Instant {
        let at = match *self {
            Start::After(delay) => now + delay,
            Start::At(at) => at,
        };
        *self = Start::At(at);
        at
    }
}

#[cfg(test)]
mod tests;
