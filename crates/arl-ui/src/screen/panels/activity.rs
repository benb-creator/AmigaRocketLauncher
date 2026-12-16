//! `ActivityPanel` (`ux.md` 2.12): the running background jobs with a bar, numbers and Pause or
//! Cancel where possible; below, the last finished or failed ones.

use std::rc::Rc;

use arl_core::{App, Job, JobFailure, JobId, JobKind, JobState, JobSubject, WaitReason};
use arl_model::SourceId;
use arl_observable::{List, Subscriptions};

use super::{Event, Item, Line, Sheet};
use crate::bind::Watch;
use crate::screen::library::Captions;
use crate::screen::{Hint, Overlay, Transition};
use crate::texts::{Texts, Word};
use crate::widget::button::{add_rect, set_area};
use crate::widget::panel::Side;
use crate::widget::row::Row;
use crate::{Action, NodeId, Ui, theme};

/// The Activity panel; right, 600 wide.
pub struct ActivityPanel {
    app: Rc<App>,
    texts: Texts,
    captions: Captions,
    sheet: Sheet<Level, Key>,
    /// The progress bars on the rows of the running jobs at the top level: the job, the fill and
    /// the width of a full bar.
    bars: Vec<(JobId, NodeId, f32)>,
    changed: Watch,
    _subscriptions: Subscriptions,
}

/// A list of the panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Level {
    Top,
    /// Pause, resume or cancel a running job.
    Job(JobId),
}

/// What a row stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Key {
    Running(JobId),
    Ended(JobId),
    Pause,
    Resume,
    Cancel,
}

impl ActivityPanel {
    pub const WIDTH: f32 = 600.0;
    /// The bar's place in a row: inset like the row's texts, at its foot.
    const BAR_INSET: f32 = 16.0;
    const BAR_Y: f32 = Row::HEIGHT - 6.0;
    const BAR_HEIGHT: f32 = 3.0;

    pub fn new(ui: &mut Ui) -> ActivityPanel {
        let app = ui.app().clone();
        let language = ui.texts().language();
        let texts = Texts::new(language);
        let title = texts.get(Word::Activity);
        let sheet = Sheet::new(ui, Side::Right, Self::WIDTH, title, None, Level::Top);
        let changed = Watch::new(ui.frames());
        let jobs = app.jobs();
        let mut subscriptions = Subscriptions::default();
        // Tracking: also each job's progress and state.
        subscriptions.add(changed.on(jobs.running().changed()));
        subscriptions.add(changed.on(jobs.history().changed()));
        let mut panel = ActivityPanel {
            captions: Captions::new(language, app.library().sources()),
            app,
            texts,
            sheet,
            bars: Vec::new(),
            changed,
            _subscriptions: subscriptions,
        };
        panel.refresh(ui);
        panel
    }

    /// The rows of the current list: text, value and whether it is enabled.
    #[cfg(test)]
    pub(crate) fn rows(&self) -> Vec<(String, String, bool)> {
        self.sheet.lines()
    }

    /// Focuses the row with this text in the current list.
    #[cfg(test)]
    pub(crate) fn focus_row(&mut self, ui: &mut Ui, text: &str) {
        self.sheet.focus_text(ui, text);
    }

    /// Shows the jobs as they are now; a job that ended takes its own list along.
    fn refresh(&mut self, ui: &mut Ui) {
        let running = self.app.jobs().running().snapshot();
        if let Level::Job(id) = *self.sheet.level()
            && !running.iter().any(|job| *job.id() == id)
        {
            self.sheet.pop(ui);
        }
        let items = match *self.sheet.level() {
            Level::Top => self.top(&running),
            Level::Job(id) => self.options(&running, id),
        };
        let filled = self.sheet.show(ui, items);
        if *self.sheet.level() == Level::Top {
            self.set_bars(ui, &running, filled);
        }
    }

    /// Running jobs, each with what it is doing; below, the jobs that ended, the latest first.
    fn top(&self, running: &[Rc<Job>]) -> Vec<Item<Key>> {
        let mut items: Vec<Item<Key>> = (running.iter())
            .map(|job| {
                let line = Line::new(Key::Running(*job.id()), self.title(job))
                    .value(self.state(job), false);
                match *job.can_pause() || *job.can_cancel() {
                    true => line.more().row(),
                    false => line.row(),
                }
            })
            .collect();
        if items.is_empty() {
            items.push(Item::Note(self.texts.get(Word::NothingRunning).into()));
        }
        let history = self.app.jobs().history().snapshot();
        if !history.is_empty() {
            items.push(Item::Heading(
                self.texts.get(Word::Finished).into(),
                String::new(),
            ));
            items.extend(history.iter().map(|job| {
                Line::new(Key::Ended(*job.id()), self.title(job))
                    .value(self.state(job), false)
                    .row()
            }));
        }
        items
    }

    /// Pause or resume, and cancel, as far as the job allows.
    fn options(&self, running: &[Rc<Job>], id: JobId) -> Vec<Item<Key>> {
        let Some(job) = running.iter().find(|job| *job.id() == id) else {
            return Vec::new();
        };
        let texts = &self.texts;
        let mut items = Vec::new();
        if *job.can_pause() {
            items.push(match job.state() {
                JobState::Paused => Line::new(Key::Resume, texts.get(Word::Resume)).row(),
                _ => Line::new(Key::Pause, texts.get(Word::Pause)).row(),
            });
        }
        if *job.can_cancel() {
            items.push(Line::new(Key::Cancel, texts.get(Word::Cancel)).row());
        }
        items
    }

    /// Puts a bar on the row of each running job, after the rows were made again, and sets how full
    /// each is; a job without a total has an empty track.
    fn set_bars(&mut self, ui: &mut Ui, running: &[Rc<Job>], filled: bool) {
        if filled {
            self.bars.clear();
            for at in 0..self.sheet.items().len() {
                let Some(Item::Row(line)) = self.sheet.items().get(at) else {
                    continue;
                };
                let Key::Running(id) = line.key else {
                    continue;
                };
                let row = self.sheet.row_root(at);
                let scene = ui.scene();
                let width = scene.get(row).map_or(0.0, |node| node.width) - 2.0 * Self::BAR_INSET;
                let track = [Self::BAR_INSET, Self::BAR_Y, width, Self::BAR_HEIGHT];
                add_rect(scene, row, theme::LINE, track);
                let fill = add_rect(scene, row, theme::ACCENT, track);
                self.bars.push((id, fill, width));
            }
        }
        let scene = ui.scene();
        for (id, fill, width) in &self.bars {
            let Some(job) = running.iter().find(|job| job.id() == id) else {
                continue;
            };
            let progress = job.progress();
            let share = match progress.total {
                Some(total) if total > 0 => (progress.done as f32 / total as f32).min(1.0),
                _ => 0.0,
            };
            let area = [
                Self::BAR_INSET,
                Self::BAR_Y,
                width * share,
                Self::BAR_HEIGHT,
            ];
            set_area(scene, *fill, area);
        }
    }

    /// "Scanning GAMES-2", "Fetching game info", "Downloading Turrican".
    fn title(&self, job: &Job) -> String {
        let texts = &self.texts;
        let library = self.app.library();
        let subject = match job.subject() {
            JobSubject::Source(SourceId::Device) => texts.get(Word::ThisDevice).to_string(),
            JobSubject::Source(id) => (library.sources().snapshot().iter())
                .find(|source| source.id() == id)
                .map(|source| source.name().to_string())
                .unwrap_or_else(|| texts.get(Word::UsbStick).into()),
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
            JobKind::StickPrep => Word::JobStickPrep,
            JobKind::Internal => Word::JobOther,
        };
        texts.fill(word, &[&subject])
    }

    /// What a job is doing: "62 %", "37 of 412", "waiting – offline", "done".
    fn state(&self, job: &Job) -> String {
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

    /// Does what a chosen row stands for.
    fn choose(&mut self, ui: &mut Ui, key: Key) {
        let running = self.app.jobs().running().snapshot();
        let job = |id: JobId| running.iter().find(|job| *job.id() == id).cloned();
        match (key, *self.sheet.level()) {
            (Key::Running(id), _) => {
                if let Some(job) = job(id)
                    && (*job.can_pause() || *job.can_cancel())
                {
                    let items = self.options(&running, id);
                    self.sheet
                        .push(ui, Level::Job(id), &self.title(&job), items);
                }
            }
            (Key::Pause | Key::Resume | Key::Cancel, Level::Job(id)) => {
                if let Some(job) = job(id) {
                    match key {
                        Key::Pause => job.pause(),
                        Key::Resume => job.resume(),
                        _ => job.cancel(),
                    }
                }
                self.sheet.pop(ui);
            }
            _ => {}
        }
    }
}

impl Overlay for ActivityPanel {
    fn root(&self) -> NodeId {
        self.sheet.panel().root()
    }

    fn enter(&mut self, ui: &mut Ui) {
        self.sheet.panel().open(ui);
    }

    fn leave(&mut self, ui: &mut Ui) {
        self.sheet.panel().close(ui);
    }

    fn update(&mut self, ui: &mut Ui) {
        if self.changed.take() {
            self.refresh(ui);
        }
        self.sheet.update(ui);
    }

    fn act(&mut self, action: &Action, ui: &mut Ui) -> Transition {
        let transition = match self.sheet.act(action, ui) {
            Event::Chosen(key) => {
                self.choose(ui, key);
                Transition::Stay
            }
            Event::Used => Transition::Stay,
            Event::Close => Transition::Close,
            Event::Pass => Transition::Pass,
        };
        self.refresh(ui);
        transition
    }

    fn hints(&self) -> Vec<Hint> {
        self.sheet.hints(&self.texts, Word::Choose)
    }
}
