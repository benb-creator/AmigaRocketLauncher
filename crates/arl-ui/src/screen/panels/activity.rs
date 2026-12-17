//! `ActivityPanel` (`ux.md` 2.12, 2.15): each running background job with its progress block and
//! Pause or Cancel where possible; below, the last finished or failed ones with how long they took.

use std::rc::Rc;

use std::time::Instant;

use arl_core::{App, Job, JobId, JobState};
use arl_observable::{List, Subscriptions};

use super::{Event, Item, Line, MenuPanel, Sheet};
use crate::bind::Watch;
use crate::screen::{Hint, Overlay, Transition};
use crate::texts::{Texts, Word};
use crate::widget::activity::JobWords;
use crate::widget::panel::Side;
use crate::widget::progress::ProgressBlock;
use crate::{Action, NodeId, Ui};

/// The Activity panel; right, 600 wide.
pub struct ActivityPanel {
    app: Rc<App>,
    texts: Texts,
    words: JobWords,
    sheet: Sheet<Level, Key>,
    /// The progress block under the row of each running job at the top level.
    blocks: Vec<(Rc<Job>, ProgressBlock)>,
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
            words: JobWords::new(&app, language),
            app,
            texts,
            sheet,
            blocks: Vec::new(),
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

    /// The label lines of the progress blocks.
    #[cfg(test)]
    pub(crate) fn progress(&self) -> Vec<String> {
        (self.blocks.iter())
            .map(|(_, block)| block.label().to_owned())
            .collect()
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
        if self.sheet.show(ui, items) && *self.sheet.level() == Level::Top {
            // The rooms are new: a block in each, in the order of the jobs.
            let (rooms, width) = self.sheet.spaces();
            let frames = ui.frames().clone();
            self.blocks = (running.into_iter().zip(rooms))
                .map(|(job, room)| {
                    let block = ProgressBlock::new(ui, room, width, false, &self.texts, &frames);
                    (job, block)
                })
                .collect();
        }
    }

    /// Running jobs, each with its progress block; below, the jobs that ended, the latest first,
    /// with how long they took.
    fn top(&self, running: &[Rc<Job>]) -> Vec<Item<Key>> {
        let mut items: Vec<Item<Key>> = (running.iter())
            .flat_map(|job| {
                let line = Line::new(Key::Running(*job.id()), self.words.title(job));
                let line = match *job.can_pause() || *job.can_cancel() {
                    true => line.more(),
                    false => line,
                };
                [line.row(), Item::Space(ProgressBlock::height(false))]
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
            let texts = &self.texts;
            items.extend(history.iter().map(|job| {
                let took = texts.fill(Word::Took, &[&texts.clock(job.elapsed())]);
                let mut parts = vec![self.words.state(job)];
                // A scan says what it counted: "412 games, 37 new".
                parts.extend(job.counts().map(|counts| match counts.new {
                    0 => texts.games(counts.games),
                    new => texts.fill(
                        Word::GamesNew,
                        &[&texts.games(counts.games), &texts.number(u64::from(new))],
                    ),
                }));
                parts.push(took);
                let state = parts.join(Texts::DOT);
                Line::new(Key::Ended(*job.id()), self.words.title(job))
                    .value(state, false)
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

    /// Does what a chosen row stands for. The row of a stick preparation leads to its page in the
    /// Menu: its progress, or its result (`ux.md` 2.16).
    fn choose(&mut self, ui: &mut Ui, key: Key) -> Transition {
        let running = self.app.jobs().running().snapshot();
        let job = |id: JobId| running.iter().find(|job| *job.id() == id).cloned();
        let preparation = self.app.stick_prep().job().get();
        match (key, *self.sheet.level()) {
            (Key::Running(id) | Key::Ended(id), _)
                if (preparation.as_ref())
                    .is_some_and(|job| *job.id() == id && *job.can_cancel()) =>
            {
                return Transition::Open(Box::new(MenuPanel::preparation(ui)));
            }
            (Key::Running(id), _) => {
                if let Some(job) = job(id)
                    && (*job.can_pause() || *job.can_cancel())
                {
                    let items = self.options(&running, id);
                    self.sheet
                        .push(ui, Level::Job(id), &self.words.title(&job), items);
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
        Transition::Stay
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
        let now = Instant::now();
        for (job, block) in &mut self.blocks {
            block.update(ui, &self.words.moment(job), now);
        }
        self.sheet.update(ui);
    }

    fn act(&mut self, action: &Action, ui: &mut Ui) -> Transition {
        let transition = match self.sheet.act(action, ui) {
            Event::Chosen(key) => self.choose(ui, key),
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
