//! Animation: tweens and timelines, the curves of `ux.md` 4 and the motion table (task T08).

/// Runs tweens of node properties; a new tween on the same node and property starts from the current value.
pub struct Animator {}

impl Animator {
    pub fn new() -> Animator {
        Animator {}
    }
}

impl Default for Animator {
    fn default() -> Self {
        Self::new()
    }
}
