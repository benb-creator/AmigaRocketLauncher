//! `ProgressBlock`: the one widget of real progress (`ux.md` 2.15) in the Activity panel, the prepare
//! flow and the first start's Game folders card: a title, a bar, the percentage with the step, and
//! the time so far with the time left. Also the words of progress, which the location line and the
//! Menu row use too.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use arl_media::text::Fit;

use crate::anim::{Animation, Target, Timeline};
use crate::bind::Frames;
use crate::text::{Label, Stage};
use crate::texts::{Texts, Word};
use crate::widget::button::{add_rect, set_area, set_position};
use crate::{NodeId, NodeKind, theme};

/// What a progress block shows of a job at one moment; `JobWords::moment` makes it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Moment {
    pub title: String,
    /// Of the whole job, 0–1; none while the amount is not known: the bar pulses.
    pub share: Option<f32>,
    /// The step in words, with its count ("Copying 37 of 212 games").
    pub step: String,
    pub elapsed: Duration,
    /// None while not known.
    pub left: Option<Duration>,
    /// Paused or waiting, in words; it takes the place of the times.
    pub waiting: Option<String>,
}

impl Moment {
    /// The share in whole percent, rounded down; 100 only once the job is done.
    pub fn percent(share: f32) -> u32 {
        ((share.clamp(0.0, 1.0) * 100.0).floor() as u32).min(99)
    }

    /// The time line: "1:10 so far · about 7 min left", "0:08 so far · working out the time left",
    /// or the waiting state instead. The logic keeps the time left steady (`ux.md` 2.15, section 6).
    pub fn times(&self, texts: &Texts) -> String {
        match &self.waiting {
            Some(waiting) => waiting.clone(),
            None => [
                texts.fill(Word::SoFar, &[&texts.clock(self.elapsed)]),
                texts.left(self.left),
            ]
            .join(Texts::DOT),
        }
    }

    /// "14 % · Copying 37 of 212 games", or the step alone while the amount is not known.
    pub fn label(&self, texts: &Texts) -> String {
        match self.share {
            Some(share) => {
                let percent = texts.fill(Word::Percent, &[&Self::percent(share).to_string()]);
                [percent, self.step.clone()].join(Texts::DOT)
            }
            None => self.step.clone(),
        }
    }
}

/// The progress block; its owner places `root()`, gives it a `Moment` in each `update` and keeps it
/// only while it shows.
pub struct ProgressBlock {
    root: NodeId,
    title: Option<Label>,
    track: NodeId,
    clip: NodeId,
    fill: NodeId,
    label: Label,
    meta: Label,
    width: f32,
    texts: Texts,
    /// The share shown; it never goes back.
    share: Option<f32>,
    /// A pulse of the full bar ended: the next update starts another.
    pulsed: Rc<Cell<bool>>,
    pulsing: bool,
    frames: Frames,
}

impl ProgressBlock {
    const BAR_HEIGHT: f32 = 6.0;
    const GAP: f32 = 10.0;
    /// The bar's opacity at the low point of a pulse.
    const PULSE_LOW: f32 = 0.4;

    /// An empty block `width` wide in `parent`, with a title line or without (the Activity panel's
    /// row is its title).
    pub fn new(
        stage: &mut impl Stage,
        parent: NodeId,
        width: f32,
        titled: bool,
        texts: &Texts,
        frames: &Frames,
    ) -> ProgressBlock {
        let scene = stage.scene();
        let root = scene.add(parent, NodeKind::Group);
        let fit = Fit {
            width,
            lines: 1,
            ..Fit::default()
        };
        let title = titled.then(|| Label::new(scene, root, theme::BODY, fit.clone()));
        let track = add_rect(
            scene,
            root,
            theme::LINE,
            [0.0, 0.0, width, Self::BAR_HEIGHT],
        );
        let clip = scene.add(root, NodeKind::Group);
        scene.node(clip).clip = true;
        let fill = add_rect(
            scene,
            clip,
            theme::ACCENT,
            [0.0, 0.0, width, Self::BAR_HEIGHT],
        );
        let mut label = Label::new(scene, root, theme::META, fit.clone());
        label.set_colour(scene, theme::TEXT);
        let mut meta = Label::new(scene, root, theme::META, fit);
        meta.set_colour(scene, theme::TEXT_DIM);
        let mut block = ProgressBlock {
            root,
            title,
            track,
            clip,
            fill,
            label,
            meta,
            width,
            texts: Texts::new(texts.language()),
            share: None,
            pulsed: Rc::default(),
            pulsing: false,
            frames: frames.clone(),
        };
        block.lay_out(stage);
        block
    }

    /// The height of a block with or without its title.
    pub fn height(titled: bool) -> f32 {
        let title = if titled { theme::BODY.line } else { 0.0 };
        title + Self::GAP + Self::BAR_HEIGHT + Self::GAP + 2.0 * theme::META.line
    }

    pub fn root(&self) -> NodeId {
        self.root
    }

    /// The label line, as tests read it.
    pub fn label(&self) -> &str {
        self.label.text()
    }

    /// The time line, as tests read it.
    pub fn meta(&self) -> &str {
        self.meta.text()
    }

    /// Shows `moment` at `now` and asks for a pass when the clock turns to its next second.
    pub fn update(&mut self, stage: &mut impl Stage, moment: &Moment, now: Instant) {
        let texts = &self.texts;
        if let Some(title) = &mut self.title
            && title.text() != moment.title
        {
            title.set_text(stage, &moment.title, None);
        }
        let label = moment.label(texts);
        if self.label.text() != label {
            self.label.set_text(stage, &label, None);
        }
        let meta = moment.times(texts);
        if self.meta.text() != meta {
            self.meta.set_text(stage, &meta, None);
        }
        self.set_share(stage, moment.share);
        if self.pulsed.replace(false) && self.pulsing {
            self.pulse(stage);
        }
        self.label.update(stage);
        self.meta.update(stage);
        if let Some(title) = &mut self.title {
            title.update(stage);
        }
        let tick =
            Duration::from_secs(1) - Duration::from_nanos(moment.elapsed.subsec_nanos().into());
        self.frames.request_at(now + tick);
    }

    /// The bar follows the share, eased, and never goes back; without one the full bar pulses.
    fn set_share(&mut self, stage: &mut impl Stage, share: Option<f32>) {
        let Some(share) = share else {
            stage.scene().node(self.fill).x = 0.0;
            if !self.pulsing {
                self.pulsing = true;
                self.pulse(stage);
            }
            return;
        };
        if self.pulsing {
            self.pulsing = false;
            stage.scene().node(self.fill).opacity = 1.0;
        }
        let share = share.clamp(0.0, 1.0).max(self.share.unwrap_or(0.0));
        if self.share == Some(share) {
            return;
        }
        let x = (share - 1.0) * self.width;
        match self.share {
            Some(_) => (stage.animator()).animate(self.fill, Target::X(x), Animation::Progress),
            None => stage.scene().node(self.fill).x = x,
        }
        self.share = Some(share);
    }

    fn pulse(&mut self, stage: &mut impl Stage) {
        if !stage.animator().profile().moves() {
            return;
        }
        let (pulsed, frames) = (self.pulsed.clone(), self.frames.clone());
        stage.animator().play(
            Timeline::new()
                .tween(
                    self.fill,
                    Target::Opacity(Self::PULSE_LOW),
                    Animation::Pulse,
                )
                .then()
                .tween(self.fill, Target::Opacity(1.0), Animation::Pulse)
                .on_end(move |_| {
                    pulsed.set(true);
                    frames.request();
                }),
        );
    }

    fn lay_out(&mut self, stage: &mut impl Stage) {
        let scene = stage.scene();
        let mut y = 0.0;
        if let Some(title) = &self.title {
            set_position(scene, title.root(), 0.0, 0.0);
            y += theme::BODY.line;
        }
        y += Self::GAP;
        let bar = [0.0, y, self.width, Self::BAR_HEIGHT];
        set_area(scene, self.track, bar);
        set_area(scene, self.clip, bar);
        set_area(
            scene,
            self.fill,
            [-self.width, 0.0, self.width, Self::BAR_HEIGHT],
        );
        y += Self::BAR_HEIGHT + Self::GAP;
        set_position(scene, self.label.root(), 0.0, y);
        set_position(scene, self.meta.root(), 0.0, y + theme::META.line);
        let root = scene.node(self.root);
        (root.width, root.height) = (self.width, Self::height(self.title.is_some()));
    }
}

#[cfg(test)]
mod tests {
    use arl_model::Language;

    use super::*;

    fn moment(seconds: u64, share: f32, left: u64) -> Moment {
        Moment {
            share: Some(share),
            elapsed: Duration::from_secs(seconds),
            left: Some(Duration::from_secs(left)),
            ..Moment::default()
        }
    }

    #[test]
    fn the_time_line_says_the_time_so_far_and_left_or_the_waiting() {
        let texts = Texts::new(Language(*b"en"));
        let mut moment = moment(70, 0.14, 420);
        assert_eq!(moment.times(&texts), "1:10 so far · about 7 min left");
        moment.left = None;
        assert!(moment.times(&texts).contains("working out the time left"));
        moment.waiting = Some("paused".into());
        assert_eq!(moment.times(&texts), "paused");
    }

    #[test]
    fn the_percentage_is_rounded_down_and_never_100_while_running() {
        assert_eq!(Moment::percent(0.149), 14);
        assert_eq!(Moment::percent(0.999), 99);
        assert_eq!(Moment::percent(1.0), 99);
        let texts = Texts::new(Language(*b"en"));
        let mut moment = moment(70, 0.14, 420);
        moment.step = "Copying 37 of 212 games".into();
        assert_eq!(moment.label(&texts), "14 % · Copying 37 of 212 games");
        moment.share = None;
        assert_eq!(moment.label(&texts), "Copying 37 of 212 games");
    }
}
