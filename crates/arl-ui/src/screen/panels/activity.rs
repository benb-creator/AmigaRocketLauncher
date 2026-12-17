//! `ActivityPanel` (`ux.md` 2.12, 2.15): each running background job with its progress block and
//! [Pause] and [Cancel] at its title where possible; below, the last finished or failed ones with how
//! long they took.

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
    sheet: Sheet<(), Key>,
    /// The progress block under the row of each running job at the top level.
    blocks: Vec<(Rc<Job>, ProgressBlock)>,
    changed: Watch,
    _subscriptions: Subscriptions,
}

/// What a row or button stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Key {
    Running(JobId),
    Ended(JobId),
    Pause(JobId),
    Resume(JobId),
    Cancel(JobId),
}

impl ActivityPanel {
    pub const WIDTH: f32 = 600.0;

    pub fn new(ui: &mut Ui) -> ActivityPanel {
        let app = ui.app().clone();
        let language = ui.texts().language();
        let texts = Texts::new(language);
        let title = texts.get(Word::Activity);
        let sheet = Sheet::new(ui, Side::Right, Self::WIDTH, title, None, ());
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

    /// Shows the jobs as they are now.
    fn refresh(&mut self, ui: &mut Ui) {
        let running = self.app.jobs().running().snapshot();
        let items = self.top(&running);
        if self.sheet.show(ui, items) {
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

    /// Running jobs, each with its progress block and the buttons it allows at its title; below, the
    /// jobs that ended, the latest first, with how long they took. A stick preparation's row leads
    /// to its page, which has Stop.
    fn top(&self, running: &[Rc<Job>]) -> Vec<Item<Key>> {
        let texts = &self.texts;
        let preparation = self.app.stick_prep().job().get();
        let mut items: Vec<Item<Key>> = (running.iter())
            .flat_map(|job| {
                let (id, title) = (*job.id(), self.words.title(job));
                let page = (preparation.as_ref())
                    .is_some_and(|prep| Rc::ptr_eq(prep, job) && *job.can_cancel());
                let mut buttons = Vec::new();
                if *job.can_pause() {
                    buttons.push(match job.state() {
                        JobState::Paused => (Key::Resume(id), texts.get(Word::Resume).into()),
                        _ => (Key::Pause(id), texts.get(Word::Pause).into()),
                    });
                }
                if *job.can_cancel() {
                    buttons.push((Key::Cancel(id), texts.get(Word::Cancel).into()));
                }
                let head = match (page, buttons.is_empty()) {
                    (false, false) => Item::Buttons(title, buttons),
                    (true, _) => Line::new(Key::Running(id), title).more().row(),
                    (false, true) => Line::new(Key::Running(id), title).row(),
                };
                [head, Item::Space(ProgressBlock::height(false))]
            })
            .collect();
        if items.is_empty() {
            items.push(Item::Note(texts.get(Word::NothingRunning).into()));
        }
        let history = self.app.jobs().history().snapshot();
        if !history.is_empty() {
            items.push(Item::Heading(
                texts.get(Word::Finished).into(),
                String::new(),
            ));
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

    /// Does what a chosen row or button stands for. The row of a stick preparation leads to its
    /// page in the Menu: its progress, or its result (`ux.md` 2.16).
    fn choose(&mut self, ui: &mut Ui, key: Key) -> Transition {
        let running = self.app.jobs().running().snapshot();
        let job = |id: JobId| running.iter().find(|job| *job.id() == id);
        let preparation = self.app.stick_prep().job().get();
        match key {
            Key::Running(id) | Key::Ended(id)
                if (preparation.as_ref())
                    .is_some_and(|job| *job.id() == id && *job.can_cancel()) =>
            {
                return Transition::Open(Box::new(MenuPanel::preparation(ui)));
            }
            Key::Pause(id) => job(id).into_iter().for_each(|job| job.pause()),
            Key::Resume(id) => job(id).into_iter().for_each(|job| job.resume()),
            Key::Cancel(id) => job(id).into_iter().for_each(|job| job.cancel()),
            Key::Running(_) | Key::Ended(_) => {}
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
