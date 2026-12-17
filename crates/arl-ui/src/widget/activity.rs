//! The activity item of the top bar (`ux.md` 2.12): a ring with the progress of the most important
//! background job, turning while it has none, and that job in words: "Scanning GAMES-2 · 62 %",
//! "Fetching game info · 37 of 412", "Downloading 2 games". Hidden while nothing runs. Also the
//! words of a job, which the Activity panel shows too.

use std::rc::Rc;

use arl_core::{App, Job, JobFailure, JobKind, JobState, JobSubject, WaitReason};
use arl_model::Language;
use arl_observable::{List, Subscriptions};

use crate::bind::{Frames, Watch};
use crate::screen::library::Captions;
use crate::text::Stage;
use crate::texts::{Texts, Word};
use crate::widget::progress::Moment;
use crate::widget::progress_ring::ProgressRing;
use crate::widget::topbar::TopBar;

/// The words of background jobs: what a job does and how far it is.
pub struct JobWords {
    app: Rc<App>,
    texts: Texts,
    captions: Captions,
}

impl JobWords {
    pub fn new(app: &Rc<App>, language: Language) -> JobWords {
        JobWords {
            app: app.clone(),
            texts: Texts::new(language),
            captions: Captions::new(language, app.library().sources()),
        }
    }

    /// "Scanning GAMES-2", "Fetching game info", "Downloading GAMES-1".
    pub fn title(&self, job: &Job) -> String {
        let texts = &self.texts;
        let library = self.app.library();
        let subject = match job.subject() {
            JobSubject::Source(id) => self.captions.place(id),
            JobSubject::Game(id) => library
                .game(*id)
                .map(|game| game.title().to_string())
                .unwrap_or_default(),
            JobSubject::Games(count) => self.captions.games(*count),
            JobSubject::Nothing => String::new(),
        };
        let word = match job.kind() {
            JobKind::Scan => Word::JobScan,
            JobKind::Hash => Word::JobHash,
            JobKind::RomSearch => Word::JobRoms,
            JobKind::OnlineList => Word::JobOnlineList,
            JobKind::Metadata => Word::JobMetadata,
            JobKind::Download => Word::JobDownload,
            JobKind::WhdloadFetch => Word::JobWhdload,
            // The look at a stick can't be stopped; the preparation can.
            JobKind::StickPrep if !*job.can_cancel() => Word::JobLook,
            JobKind::StickPrep => Word::JobStickPrep,
            JobKind::Internal => Word::JobOther,
        };
        texts.fill(word, &[&subject])
    }

    /// What a job is doing: "62 %", "37 of 412", "waiting – offline", "done".
    pub fn state(&self, job: &Job) -> String {
        let texts = &self.texts;
        let word = match job.state() {
            JobState::Running => {
                let progress = job.progress();
                let number = |n: u64| self.captions.number(n.min(u64::from(u32::MAX)) as u32);
                return match progress.total {
                    Some(total) if *job.kind() == JobKind::Metadata => {
                        texts.fill(Word::CountOf, &[&number(progress.done), &number(total)])
                    }
                    Some(total) if total > 0 => {
                        let percent = (progress.done.min(total) * 100 / total).to_string();
                        texts.fill(Word::Percent, &[&percent])
                    }
                    _ => String::new(),
                };
            }
            JobState::Queued | JobState::Waiting(WaitReason::Queue) => Word::Queued,
            JobState::Paused => Word::Paused,
            JobState::Waiting(WaitReason::Offline) => Word::WaitingOffline,
            JobState::Waiting(WaitReason::AskingSlowly) => Word::WaitingSlowly,
            JobState::Done => Word::Done,
            JobState::Failed(JobFailure::Offline) => Word::FailedOffline,
            JobState::Failed(JobFailure::StorageFull) => Word::FailedFull,
            JobState::Failed(JobFailure::ReadOnly) => Word::FailedReadOnly,
            JobState::Failed(_) => Word::Failed,
            JobState::Cancelled => Word::Cancelled,
        };
        texts.get(word).into()
    }

    /// What a progress block shows of `job` now (`ux.md` 2.15).
    pub fn moment(&self, job: &Job) -> Moment {
        let progress = job.progress();
        let share = (progress.total)
            .filter(|&total| total > 0)
            .map(|total| progress.done.min(total) as f32 / total as f32);
        // A stick in use is prepared after its scan (`ux.md` 2.16).
        let scanned = || {
            (self.app.jobs().running().snapshot().iter())
                .any(|scan| *scan.kind() == JobKind::Scan && scan.subject() == job.subject())
        };
        let waiting = match job.state() {
            JobState::Running | JobState::Done => None,
            JobState::Queued | JobState::Waiting(WaitReason::Queue)
                if *job.kind() == JobKind::StickPrep && scanned() =>
            {
                let name = match job.subject() {
                    JobSubject::Source(id) => self.captions.place(id),
                    _ => String::new(),
                };
                Some(self.texts.fill(Word::WaitingForScan, &[&name]))
            }
            _ => Some(self.state(job)),
        };
        Moment {
            title: self.title(job),
            share,
            step: self.step(job),
            elapsed: job.elapsed(),
            left: job.left(),
            waiting,
        }
    }

    /// The step a job is in: "Copying 37 of 212 games", "Listing files · 12,400 so far"; for a job
    /// without steps, what it does.
    pub fn step(&self, job: &Job) -> String {
        (self.texts.stage(job.progress().stage)).unwrap_or_else(|| self.title(job))
    }

    /// The most important job in one line, as the top bar shows it; downloads name their game, or
    /// count the games while there are several.
    pub fn summary(&self, job: &Job) -> String {
        let title = match job.kind() {
            JobKind::Download => {
                let running = self.app.jobs().running().snapshot();
                let count = running
                    .iter()
                    .filter(|job| *job.kind() == JobKind::Download)
                    .count();
                let downloads = self.app.downloads().list().snapshot();
                let mut active = downloads
                    .iter()
                    .filter(|download| download.failure().is_none());
                match (count, active.next(), active.next()) {
                    (0 | 1, Some(only), None) => {
                        let title = only.game().title();
                        self.texts.fill(Word::JobDownload, &[&title])
                    }
                    _ => {
                        let games = self.captions.games(count as u32);
                        // The progress of one of several downloads would mislead.
                        return self.texts.fill(Word::JobDownload, &[&games]);
                    }
                }
            }
            _ => self.title(job),
        };
        match self.state(job) {
            state if state.is_empty() => title,
            state => format!("{title} · {state}"),
        }
    }
}

/// The activity in the top bar; the screen that owns the bar calls `update` each pass.
pub struct Activity {
    app: Rc<App>,
    words: JobWords,
    frames: Frames,
    /// Made the first time something runs, in the top bar's activity item.
    ring: Option<ProgressRing>,
    text: String,
    /// Marked when jobs come, go or change.
    watch: Watch,
    _subscriptions: Subscriptions,
}

impl Activity {
    const RING: f32 = 30.0;

    pub fn new(app: &Rc<App>, language: Language, frames: &Frames) -> Activity {
        let watch = Watch::new(frames);
        let jobs = app.jobs();
        let mut subscriptions = Subscriptions::default();
        // Tracking: also each job's progress and state.
        subscriptions.add(watch.on(jobs.running().changed()));
        subscriptions.add(watch.on(jobs.summary().changed()));
        watch.mark();
        Activity {
            app: app.clone(),
            words: JobWords::new(app, language),
            frames: frames.clone(),
            ring: None,
            text: String::new(),
            watch,
            _subscriptions: subscriptions,
        }
    }

    /// The words shown; empty while nothing runs.
    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn ring(&self) -> Option<&ProgressRing> {
        self.ring.as_ref()
    }

    /// Shows the most important job in `top_bar`.
    pub fn update(&mut self, stage: &mut impl Stage, top_bar: &mut TopBar) {
        if self.watch.take() {
            let top = self.app.jobs().summary().get().top;
            let text = top
                .as_ref()
                .map_or_else(String::new, |job| self.words.summary(job));
            if text != self.text {
                top_bar.set_activity(stage, &text);
                self.text = text;
            }
            if let Some(job) = top {
                let progress = job.progress();
                let progress = match (job.state(), progress.total) {
                    (JobState::Running, Some(total)) if total > 0 => {
                        Some(progress.done.min(total) as f32 / total as f32)
                    }
                    _ => None,
                };
                let ring = match &mut self.ring {
                    Some(ring) => ring,
                    None => {
                        let slot = top_bar.set_activity_ring(stage, Self::RING);
                        let ring = ProgressRing::new(stage, slot, Self::RING, &self.frames);
                        self.ring.insert(ring)
                    }
                };
                ring.set_progress(stage, progress);
            } else if let Some(ring) = &mut self.ring {
                // Hidden, it stops turning.
                ring.set_progress(stage, Some(0.0));
            }
        }
        if let Some(ring) = &mut self.ring {
            ring.update(stage);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::thread;
    use std::time::{Duration, Instant};

    use arl_core::{JobSpec, JobSubject, Lane, Priority, Task, TaskContext};

    use super::*;
    use crate::screen::details::tests::TestPlayer;
    use crate::screen::launch::Player;
    use crate::widget::topbar::TopItem;

    /// Reports one progress and runs until it is cancelled.
    struct Hold(u64, Option<u64>);

    impl Task for Hold {
        type Update = ();
        type Done = ();

        fn run(self: Box<Self>, ctx: &TaskContext<()>) {
            ctx.progress(self.0, self.1);
            while ctx.checkpoint().is_ok() {
                thread::sleep(Duration::from_millis(2));
            }
        }
    }

    /// The top bar with its activity, over an app with the stick GAMES-1.
    struct Bench {
        player: TestPlayer,
        bar: TopBar,
        activity: Activity,
    }

    impl Bench {
        fn new(name: &str) -> Bench {
            let mut player = TestPlayer::new(name);
            let root = player.scene().root();
            let bar = TopBar::new(&mut player, root);
            let frames = player.frames().clone();
            let activity = Activity::new(&player.app, Language(*b"en"), &frames);
            let mut bench = Bench {
                player,
                bar,
                activity,
            };
            bench.until(|bench| bench.player.app.jobs().running().is_empty());
            bench
        }

        /// A visible job of `kind` on a lane of its own that has done `done` of `total`.
        fn start(
            &mut self,
            kind: JobKind,
            priority: Priority,
            done: u64,
            total: Option<u64>,
        ) -> Rc<Job> {
            let sources = self.player.app.library().sources().snapshot();
            let stick = sources.iter().find(|source| &*source.name() == "GAMES-1");
            let stick = stick.unwrap().id().clone();
            let spec = JobSpec {
                kind,
                subject: JobSubject::Source(stick),
                lane: Lane::Net(format!("t53-{kind:?}-{done}")),
                priority,
                visible: true,
                can_pause: false,
                can_cancel: true,
            };
            let job = (self.player.app.jobs()).start(spec, Hold(done, total), |()| {}, |_| {});
            self.until(|_| job.progress().done == done && job.state() == JobState::Running);
            job
        }

        /// Passes until `done`; fails after five seconds.
        fn until(&mut self, done: impl Fn(&Bench) -> bool) {
            let deadline = Instant::now() + Duration::from_secs(5);
            while !done(self) {
                assert!(Instant::now() < deadline, "timed out");
                self.player.app.wait(Some(Duration::from_millis(5)));
                self.pass();
            }
            self.pass();
        }

        fn pass(&mut self) {
            self.player.app.pump(Duration::from_millis(50));
            self.activity.update(&mut self.player, &mut self.bar);
        }

        fn shown(&mut self) -> bool {
            let item = self.bar.place(self.player.scene(), TopItem::Activity);
            item.1 > 0.0 && !self.activity.text().is_empty()
        }
    }

    #[test]
    fn the_top_bar_shows_the_most_important_job_with_its_ring() {
        let mut bench = Bench::new("t53-activity");
        assert_eq!(bench.activity.text(), "");
        assert!(!bench.shown(), "nothing runs");

        let scan = bench.start(JobKind::Scan, Priority::Normal, 62, Some(100));
        assert_eq!(bench.activity.text(), "Scanning GAMES-1 · 62 %");
        assert!(bench.shown());
        assert_eq!(bench.activity.ring().unwrap().progress(), Some(0.62));

        // Interactive work comes first: its count instead of a percent.
        let metadata = bench.start(JobKind::Metadata, Priority::Interactive, 37, Some(412));
        assert_eq!(bench.activity.text(), "Fetching game info · 37 of 412");
        metadata.cancel();
        bench.until(|bench| bench.activity.text().starts_with("Scanning"));

        // Without a total the ring turns.
        let hash = bench.start(JobKind::Hash, Priority::Interactive, 5, None);
        assert_eq!(bench.activity.ring().unwrap().progress(), None);
        hash.cancel();
        scan.cancel();
        bench.until(|bench| bench.player.app.jobs().running().is_empty());
        let ring = bench.activity.ring().unwrap();
        assert!(ring.progress().is_some(), "hidden, the ring stops turning");

        // Several downloads are counted.
        let first = bench.start(JobKind::Download, Priority::Interactive, 1, Some(10));
        let second = bench.start(JobKind::Download, Priority::Interactive, 2, Some(10));
        assert_eq!(bench.activity.text(), "Downloading 2 games");
        first.cancel();
        second.cancel();
        bench.until(|bench| bench.activity.text().is_empty());
        assert!(!bench.shown(), "hidden while nothing runs");
    }
}
