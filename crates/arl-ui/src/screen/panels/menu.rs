//! `MenuPanel` (`ux.md` 2.8): the focused game, the library and the app. Rows that do not apply are
//! left out, except "Prepare stick for THEA1200…", whose flow is a chain of sub-lists here (2.16):
//! the stick, the look and its summary, the preparation, the result.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

use arl_core::{
    App, EjectRefusal, Job, JobFailure, JobId, JobKind, JobState, JobSubject, PowerAction,
    PrepFloppies, PrepObstacle, PrepPlan, PrepResult, PrepTarget, Scope, StartHook, StartObstacle,
};
use arl_model::{Game, GameId, Source, SourceId, SourceKind};
use arl_observable::{List, Observable, Subscriptions};

use super::prepare::PrepareLook;
use super::{ActivityPanel, Event, Item, Line, Sheet};
use crate::bind::Watch;
use crate::screen::chooser::GameChooser;
use crate::screen::emulator_settings::EmulatorSettingsPanel;
use crate::screen::help::HelpScreen;
use crate::screen::library::Captions;
use crate::screen::settings::SettingsScreen;
use crate::screen::{Hint, Overlay, Transition};
use crate::texts::{Texts, Word};
use crate::texture::Icon;
use crate::widget::activity::JobWords;
use crate::widget::dialog::Dialog;
use crate::widget::panel::Side;
use crate::widget::progress::{Moment, ProgressBlock};
use crate::widget::states::StateWords;
use crate::{Action, Ending, NodeId, Ui, theme};

/// The Menu panel; right, 520 wide, opened with MENU.
pub struct MenuPanel {
    app: Rc<App>,
    /// The game focused in the grid, for the rows of the first group.
    game: Option<Rc<Game>>,
    texts: Texts,
    captions: Captions,
    words: JobWords,
    states: StateWords,
    sheet: Sheet<Level, Key>,
    /// The plan of the last look at the chosen stick once it is made; each look has its own slot,
    /// so a look given up does not fill the next one's.
    plan: Rc<RefCell<Option<PrepPlan>>>,
    /// The progress block of the look or the preparation, while its page shows.
    block: Option<ProgressBlock>,
    /// The preparation whose result the user has seen (`Ui::seen_preparation`).
    seen: Option<JobId>,
    changed: Watch,
    _subscriptions: Subscriptions,
}

/// A list of the panel.
#[derive(Clone, Debug, PartialEq)]
enum Level {
    Top,
    /// The sticks to prepare.
    Prepare,
    /// The look at this stick, then its summary.
    Plan(SourceId),
    /// What to prepare the stick for.
    Targets,
    /// Which floppy games ARL starts with its generic slave.
    Floppies,
    /// The reasons of a group of games, with their numbers.
    Reasons(Group),
    /// The games of one reason.
    Games(Group, Reason),
    /// The preparation as it runs.
    Preparing,
    /// How the preparation ended.
    Result,
    /// The sticks to eject.
    Eject,
    /// Which games to refetch.
    Refetch,
    /// The games whose match is unsure.
    Identify,
}

/// Games of the summary that do not go everywhere (`ux.md` 2.16).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Group {
    /// On the stick for the Carousel; ARL can't start them yet.
    CarouselOnly,
    /// In no list: nothing on the THEA1200 can start them.
    LeftOut,
}

/// Why games are in a group.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Reason {
    Prep(PrepObstacle),
    Start(StartObstacle),
}

/// What a row stands for.
#[derive(Clone, Debug, PartialEq)]
enum Key {
    Favourite,
    RefetchGame,
    EmulatorSettings,
    ChangeMatch,
    Refetch,
    Identify,
    Rescan,
    UpdateLists,
    Prepare,
    Activity,
    Settings,
    Eject,
    Help,
    Quit,
    ShutDown,
    Restart,
    Stick(SourceId),
    /// "Prepare it for", the first row of the summary.
    Target,
    PickTarget(PrepTarget),
    /// "Floppy games for ARL", the row after the target when ARL is one.
    Floppies,
    PickFloppies(PrepFloppies),
    Group(Group),
    Reason(Reason),
    /// A game of a reason; A does nothing.
    Game(GameId),
    Start,
    Stop,
    EjectStick,
    Retry,
    Close,
    RefetchView,
    RefetchAll,
    /// A game to identify.
    Unsure(GameId),
}

impl MenuPanel {
    pub const WIDTH: f32 = 520.0;

    /// A closed menu; `game` is the game focused in the grid, if any.
    pub fn new(ui: &mut Ui, game: Option<Rc<Game>>) -> MenuPanel {
        let app = ui.app().clone();
        let language = ui.texts().language();
        let texts = Texts::new(language);
        let title = texts.get(Word::Menu);
        let sheet = Sheet::new(
            ui,
            Side::Right,
            Self::WIDTH,
            title,
            Some(Action::Menu),
            Level::Top,
        );
        let changed = Watch::new(ui.frames());
        let mut subscriptions = Subscriptions::default();
        // Tracking: also each source's state, name and writability.
        subscriptions.add(changed.on(app.library().sources().changed()));
        if let Some(game) = &game {
            subscriptions.add(changed.on(game.changed()));
        }
        subscriptions.add(changed.on(app.metadata().unsure().changed()));
        subscriptions.add(changed.on(app.sources().offered().changed()));
        // Tracking: also each job's progress.
        subscriptions.add(changed.on(app.jobs().running().changed()));
        subscriptions.add(changed.on(app.jobs().history().changed()));
        subscriptions.add(changed.on(app.stick_prep().job().changed()));
        let mut panel = MenuPanel {
            captions: Captions::new(language, app.library().sources()),
            words: JobWords::new(&app, language),
            states: StateWords::new(&app, language),
            app,
            game,
            texts,
            sheet,
            plan: Rc::default(),
            block: None,
            seen: ui.seen_preparation(),
            changed,
            _subscriptions: subscriptions,
        };
        panel.refresh(ui);
        panel
    }

    /// The menu open at the page of the last preparation: its progress while it runs, else its
    /// result (from the Menu row and the Activity panel).
    pub fn preparation(ui: &mut Ui) -> MenuPanel {
        let mut panel = MenuPanel::new(ui, None);
        panel.open_preparation(ui);
        panel
    }

    /// The rows of the current list: text, value and whether it is enabled.
    #[cfg(test)]
    pub(crate) fn rows(&self) -> Vec<(String, String, bool)> {
        self.sheet.lines()
    }

    /// The sentences of the current list.
    #[cfg(test)]
    pub(crate) fn notes(&self) -> Vec<String> {
        self.sheet.notes()
    }

    /// The lines under the row with this text.
    #[cfg(test)]
    pub(crate) fn lines_of(&self, text: &str) -> Vec<String> {
        self.sheet.lines_of(text)
    }

    /// Focuses the row with this text in the current list.
    #[cfg(test)]
    pub(crate) fn focus_row(&mut self, ui: &mut Ui, text: &str) {
        self.sheet.focus_text(ui, text);
    }

    /// Shows the current list as the model is now; a page whose job ended turns into what follows,
    /// and a page with a progress block gets a new block when its list was filled again.
    fn refresh(&mut self, ui: &mut Ui) {
        self.seen = ui.seen_preparation();
        let level = self.sheet.level().clone();
        let job = self.app.stick_prep().job().get();
        let ended = job.as_ref().is_some_and(|job| job.state().is_ended());
        match (&level, ended) {
            (Level::Preparing, true) => {
                self.sheet.pop(ui);
                return self.open_preparation(ui);
            }
            // The chosen stick went before [Start]: back to the sticks.
            (Level::Plan(id), _) if !self.sticks().iter().any(|stick| stick.id() == id) => {
                self.sheet.pop(ui);
            }
            _ => {}
        }
        let level = self.sheet.level().clone();
        let items = self.items(&level);
        let filled = self.sheet.show(ui, items);
        let (rooms, width) = self.sheet.spaces();
        match rooms.first() {
            Some(&room) if filled || self.block.is_none() => {
                let frames = ui.frames().clone();
                let block = ProgressBlock::new(ui, room, width, true, &self.texts, &frames);
                self.block = Some(block);
            }
            Some(_) => {}
            None => self.block = None,
        }
    }

    fn items(&self, level: &Level) -> Vec<Item<Key>> {
        let texts = &self.texts;
        let word = |word| texts.get(word).to_string();
        let sources = self.app.library().sources().snapshot();
        match level {
            Level::Top => self.top(&sources),
            Level::Prepare => self.stick_list(),
            Level::Eject => (sources.iter())
                .filter(|source| source.can_eject())
                .map(|source| {
                    let line = Line::new(Key::Stick(source.id().clone()), source.name().as_ref());
                    let free = source.free_space().map(|free| texts.size(free));
                    line.value(free.unwrap_or_default(), false).row()
                })
                .collect(),
            Level::Refetch => {
                let view = self.app.browser().view().get();
                let games = self.app.metadata().estimate(&Scope::View(view)).games;
                vec![
                    Line::new(
                        Key::RefetchView,
                        texts.fill(Word::ThisView, &[&self.captions.games(games)]),
                    )
                    .row(),
                    Line::new(Key::RefetchAll, word(Word::AllGames)).row(),
                ]
            }
            Level::Identify => (self.app.metadata().unsure().snapshot().iter())
                .map(|game| Line::new(Key::Unsure(*game.id()), game.title().as_ref()).row())
                .collect(),
            Level::Plan(_) => match self.plan.borrow().as_ref() {
                Some(plan) => self.summary(plan),
                None => vec![Item::Space(ProgressBlock::height(true))],
            },
            Level::Targets => {
                let current = self.app.stick_prep().target().get();
                [
                    (
                        PrepTarget::Both,
                        Word::TargetBothShort,
                        Word::TargetBothLine,
                    ),
                    (PrepTarget::Arl, Word::TargetArl, Word::TargetArlLine),
                    (
                        PrepTarget::TheaMenu,
                        Word::TargetMenu,
                        Word::TargetCarouselLine,
                    ),
                ]
                .into_iter()
                .map(|(target, name, line)| {
                    Line::new(Key::PickTarget(target), word(name))
                        .line(word(line), theme::TEXT_DIM)
                        .current(target == current)
                        .row()
                })
                .collect()
            }
            Level::Floppies => {
                let current = self.app.stick_prep().floppies().get();
                [
                    (
                        PrepFloppies::DosDisks,
                        Word::FloppiesDos,
                        Word::FloppiesDosLine,
                    ),
                    (PrepFloppies::All, Word::FloppiesAll, Word::FloppiesAllLine),
                ]
                .into_iter()
                .map(|(floppies, name, line)| {
                    Line::new(Key::PickFloppies(floppies), word(name))
                        .line(word(line), theme::TEXT_DIM)
                        .current(floppies == current)
                        .row()
                })
                .collect()
            }
            Level::Reasons(group) => (self.reasons(*group).into_iter())
                .map(|(reason, games)| {
                    let text = match reason {
                        Reason::Prep(obstacle) => texts.prep_reason(obstacle),
                        Reason::Start(obstacle) => texts.start_reason(obstacle),
                    };
                    Line::new(Key::Reason(reason), text)
                        .value(texts.number(games.len() as u64), false)
                        .more()
                        .row()
                })
                .collect(),
            Level::Games(group, reason) => {
                let reasons = self.reasons(*group);
                let mut games = reasons.get(reason).cloned().unwrap_or_default();
                games.sort_by_key(|game| game.sort_title());
                (games.iter())
                    .map(|game| Line::new(Key::Game(*game.id()), game.title().as_ref()).row())
                    .collect()
            }
            Level::Preparing => vec![
                Item::Space(ProgressBlock::height(true)),
                Item::Note(word(Word::GoOnUsing)),
                Line::new(Key::Stop, word(Word::Stop)).row(),
            ],
            Level::Result => self.result(),
        }
    }

    /// Every plugged-in USB stick by its label with its free space and what it is prepared for;
    /// read-only ones disabled (`ux.md` 2.16, step 1).
    fn stick_list(&self) -> Vec<Item<Key>> {
        let texts = &self.texts;
        let sticks = self.sticks();
        let mut items: Vec<Item<Key>> = (sticks.iter())
            .map(|stick| {
                let line = Line::new(Key::Stick(stick.id().clone()), stick.name().as_ref());
                let free = stick
                    .free_space()
                    .map(|free| texts.fill(Word::FreeSpace, &[&texts.size(free)]));
                let line = line.value(free.unwrap_or_default(), false);
                match stick.writable() {
                    true => {
                        let (state, colour) = self.states.prepared(stick, true);
                        line.line(state, colour).row()
                    }
                    false => line
                        .line(texts.get(Word::CantBePrepared), theme::TEXT_FAINT)
                        .enabled(false)
                        .row(),
                }
            })
            .collect();
        let used = self.app.library().sources().snapshot();
        let unused =
            (sticks.iter()).any(|stick| !used.iter().any(|source| source.id() == stick.id()));
        if unused {
            items.push(Item::Note(texts.get(Word::OnlyThisStick).into()));
        }
        items
    }

    /// The summary of a look (`ux.md` 2.16, step 2): the target first, for ARL the floppy games it
    /// starts, the games and where they go, the space, the notes that apply, Start.
    fn summary(&self, plan: &PrepPlan) -> Vec<Item<Key>> {
        let texts = &self.texts;
        let word = |word| texts.get(word).to_string();
        let target = plan.target;
        let name = match target {
            PrepTarget::Both => Word::TargetBothShort,
            PrepTarget::Arl => Word::TargetArl,
            PrepTarget::TheaMenu => Word::TargetMenu,
        };
        let (games, copy, convert) = (plan.games(), plan.copy.len(), plan.convert.len());
        let there = games.saturating_sub(copy + convert);
        let number = |count: usize| texts.number(count as u64);
        let mut items = vec![
            Line::new(Key::Target, word(Word::PrepTargetTitle))
                .value(word(name), false)
                .more()
                .row(),
        ];
        if target.arl() {
            let floppies = match self.app.stick_prep().floppies().get() {
                PrepFloppies::DosDisks => Word::FloppiesDos,
                PrepFloppies::All => Word::FloppiesAll,
            };
            let line = Line::new(Key::Floppies, word(Word::FloppiesTitle));
            items.push(line.value(word(floppies), false).more().row());
        }
        items.push(Item::Note(texts.fill(
            Word::GamesForStick,
            &[
                &texts.games(games as u32),
                &number(copy),
                &number(convert),
                &number(there),
            ],
        )));
        if target == PrepTarget::Both {
            items.push(Item::Note(texts.fill(
                Word::PerTarget,
                &[
                    &texts.games(plan.startable() as u32),
                    &texts.games(games as u32),
                ],
            )));
        }
        items.extend(self.group_rows());
        let full = plan.needed > plan.free;
        let space = texts.fill(
            Word::PrepSpace,
            &[&texts.size(plan.needed), &texts.size(plan.free)],
        );
        match full {
            true => items.push(Item::Alert(format!("{space} {}", word(Word::PrepNoSpace)))),
            false => items.push(Item::Note(space)),
        }
        // ARL's catalog and program are written each time; the Carousel alone can be up to date.
        let done = !target.arl() && copy + convert == 0;
        for (shown, note) in [
            (done, Word::PrepUpToDate),
            (target.arl() && !plan.whdload, Word::PrepNoWhdload),
            (target.arl() && !plan.front_end, Word::PrepNoProgram),
            (target.arl() && !plan.kickstarts, Word::PrepNoKickstarts),
            (
                target != PrepTarget::Arl && !plan.package,
                Word::PrepNoCarouselPackage,
            ),
        ] {
            if shown {
                items.push(Item::Note(word(note)));
            }
        }
        // Whether a step on the THEA1200 will be left, foreseen by the look.
        match &plan.hook {
            Some(StartHook::NoSystemDisk) => items.push(Item::Note(word(Word::PrepNoWorkbench))),
            Some(StartHook::Refused(reason)) => {
                items.push(Item::Note(word(Word::PrepNoStartEntry)));
                items.push(Item::Note(reason.clone()));
            }
            _ => {}
        }
        if !plan.old_drawers.is_empty() {
            let size = plan.old_drawers.iter().map(|drawer| drawer.size).sum();
            items.push(Item::Note(texts.fill(
                Word::PrepOldDrawers,
                &[&number(plan.old_drawers.len()), &texts.size(size)],
            )));
        }
        let start = Line::new(Key::Start, word(Word::Start)).enabled(!full && !done);
        items.push(start.row());
        items
    }

    /// The rows "Carousel only" and "Left out" with their numbers, where they have games.
    fn group_rows(&self) -> Vec<Item<Key>> {
        let texts = &self.texts;
        [
            (Group::CarouselOnly, Word::CarouselOnlyCount),
            (Group::LeftOut, Word::LeftOut),
        ]
        .into_iter()
        .filter_map(|(group, word)| {
            let games: usize = self.reasons(group).values().map(Vec::len).sum();
            let text = texts.fill(word, &[&texts.games(games as u32)]);
            (games > 0).then(|| Line::new(Key::Group(group), text).more().row())
        })
        .collect()
    }

    /// The games of a group by their reason. Carousel only: the games ARL can't start, with Both.
    /// Left out: those no list takes, with ARL alone also those it can't start, and after a
    /// preparation those whose files could not be read.
    fn reasons(&self, group: Group) -> HashMap<Reason, Vec<Rc<Game>>> {
        let plan = self.plan.borrow();
        let mut reasons: HashMap<Reason, Vec<Rc<Game>>> = HashMap::new();
        let Some(plan) = plan.as_ref() else {
            return reasons;
        };
        let start = (plan.cannot_start.iter())
            .map(|(game, obstacle)| (Reason::Start(*obstacle), game.clone()));
        let prep = (plan.impossible.iter())
            .map(|(game, obstacle)| (Reason::Prep(*obstacle), game.clone()));
        let failed = (self.prepared().into_iter())
            .flat_map(|(_, result)| result.failed.clone())
            .map(|(game, obstacle)| (Reason::Prep(obstacle), game));
        let games: Vec<(Reason, Rc<Game>)> = match (group, plan.target) {
            (Group::CarouselOnly, PrepTarget::Both) => start.collect(),
            (Group::CarouselOnly, _) => Vec::new(),
            (Group::LeftOut, PrepTarget::Arl) => prep.chain(start).chain(failed).collect(),
            (Group::LeftOut, _) => prep.chain(failed).collect(),
        };
        for (reason, game) in games {
            reasons.entry(reason).or_default().push(game);
        }
        reasons
    }

    /// The preparation that ended well with its result, while it is the last job of the flow.
    fn prepared(&self) -> Option<(Rc<Job>, Rc<PrepResult>)> {
        let job = self.app.stick_prep().job().get()?;
        let done = *job.can_cancel() && job.state() == JobState::Done;
        let result = self.app.stick_prep().result().get()?;
        done.then_some((job, result))
    }

    /// The result page (`ux.md` 2.16, step 4): what the stick got, the lists of the summary as done,
    /// what is left to do on the THEA1200 and the Boot mode, Eject and Close. Failed: the reason,
    /// Try again and Close.
    fn result(&self) -> Vec<Item<Key>> {
        let texts = &self.texts;
        let word = |word| texts.get(word).to_string();
        let Some(job) = self.app.stick_prep().job().get() else {
            return Vec::new();
        };
        let Some((_, result)) = self.prepared() else {
            let mut items = vec![Item::Alert(self.failure(&job))];
            if let JobState::Failed(
                JobFailure::Failed(technical)
                | JobFailure::Damaged(technical)
                | JobFailure::Internal(technical),
            ) = job.state()
            {
                items.push(Item::Note(technical.to_string()));
            }
            items.push(Line::new(Key::Retry, word(Word::Retry)).row());
            items.push(Line::new(Key::Close, word(Word::Close)).row());
            return items;
        };
        let target = result.target;
        let prepared = match target {
            PrepTarget::Both => Word::PreparedBoth,
            PrepTarget::Arl => Word::PreparedArl,
            PrepTarget::TheaMenu => Word::PreparedCarousel,
        };
        let took = texts.fill(Word::Took, &[&texts.clock(job.elapsed())]);
        let there = result
            .games
            .saturating_sub(result.copied + result.converted);
        let number = |count: u32| texts.number(count.into());
        let mut items = vec![
            Item::Note([word(prepared), texts.games(result.games), took].join(Texts::DOT)),
            Item::Note(texts.fill(
                Word::CopiedConverted,
                &[
                    &number(result.copied),
                    &number(result.converted),
                    &number(there),
                ],
            )),
        ];
        if target == PrepTarget::Both {
            items.push(Item::Note(texts.fill(
                Word::PerTarget,
                &[&texts.games(result.startable), &texts.games(result.games)],
            )));
        }
        items.extend(self.group_rows());
        if target.arl() {
            // Only what is still to do on the THEA1200: nothing once the start entry is in the
            // stick's Workbench.
            let lines = match &result.hook {
                Some(hook) if hook.in_place() => vec![Word::StartsByItself],
                Some(StartHook::NoSystemDisk) => {
                    vec![
                        Word::OneStepLeft,
                        Word::StepSwitchToWorkbench,
                        Word::StepPrepareAgain,
                    ]
                }
                _ => vec![
                    Word::OneStepLeftOnThea,
                    Word::StepStartWorkbench,
                    Word::StepTypeInstall,
                ],
            };
            items.extend(lines.into_iter().map(|line| Item::Note(word(line))));
        }
        let boot = match target {
            PrepTarget::Both => Word::BootModeBoth,
            PrepTarget::Arl => Word::BootModeArl,
            PrepTarget::TheaMenu => Word::BootModeCarousel,
        };
        items.push(Item::Note(word(boot)));
        if self.app.capabilities().eject {
            let name = self.stick_name(&job);
            items.push(Line::new(Key::EjectStick, texts.fill(Word::EjectNamed, &[&name])).row());
        }
        items.push(Line::new(Key::Close, word(Word::Close)).row());
        items
    }

    /// Why a preparation failed, in plain words.
    fn failure(&self, job: &Job) -> String {
        let texts = &self.texts;
        let name = self.stick_name(job);
        let gone = !(self.sticks().iter())
            .any(|stick| JobSubject::Source(stick.id().clone()) == *job.subject());
        let reason = match job.state() {
            _ if gone => texts.get(Word::StickRemoved).to_owned(),
            JobState::Failed(JobFailure::ReadOnly) => texts.get(Word::StickReadOnly).to_owned(),
            JobState::Failed(JobFailure::StorageFull) => match self.plan.borrow().as_ref() {
                Some(plan) => texts.fill(
                    Word::ReasonTargetFull,
                    &[&texts.size(plan.needed), &texts.size(plan.free)],
                ),
                None => texts.get(Word::FailedFull).to_owned(),
            },
            _ => texts.get(Word::FileNotWritten).to_owned(),
        };
        texts.fill(Word::NotReadyBecause, &[&name, &reason])
    }

    /// The label of the stick of the flow's job, also once it is gone.
    fn stick_name(&self, job: &Job) -> String {
        let JobSubject::Source(id) = job.subject() else {
            return String::new();
        };
        (self.sticks().iter())
            .find(|stick| stick.id() == id)
            .map_or_else(|| self.captions.place(id), |stick| stick.name().to_string())
    }

    /// Opens the page of the last preparation: its progress while it runs, else its result, which
    /// counts as seen then.
    fn open_preparation(&mut self, ui: &mut Ui) {
        let Some(job) = self
            .app
            .stick_prep()
            .job()
            .get()
            .filter(|job| *job.can_cancel())
        else {
            return;
        };
        let name = self.stick_name(&job);
        let (level, title) = match job.state() {
            JobState::Done => (Level::Result, self.texts.fill(Word::StickReady, &[&name])),
            state if state.is_ended() => (Level::Result, self.texts.fill(Word::NotReady, &[&name])),
            _ => (
                Level::Preparing,
                self.texts.fill(Word::PreparingTitle, &[&name]),
            ),
        };
        if level == Level::Result {
            ui.set_seen_preparation(*job.id());
        }
        let items = self.items(&level);
        self.sheet.push(ui, level, &title, items);
        // The first action of a page has the focus: Eject, or Try again.
        for key in [Key::EjectStick, Key::Retry] {
            self.sheet.set_focus(ui, &key);
        }
    }

    /// Starts a look at `stick` for the current target; its plan comes into a new slot.
    fn look(&mut self, ui: &mut Ui, stick: &Rc<Source>) {
        let app = &self.app;
        self.plan = Rc::default();
        let (plan, changed) = (self.plan.clone(), self.changed.clone());
        let look = PrepareLook::new(self.texts.language(), app.library().sources(), ui.fonts());
        app.stick_prep().plan(stick, Rc::new(look), move |made| {
            *plan.borrow_mut() = Some(made);
            changed.mark();
        });
    }

    /// A new look at the stick of the summary that shows, after one of its settings changed.
    fn look_again(&mut self, ui: &mut Ui) {
        let stick = match self.sheet.level() {
            Level::Plan(id) => self.sticks().into_iter().find(|stick| stick.id() == id),
            _ => None,
        };
        if let Some(stick) = stick {
            self.look(ui, &stick);
        }
    }

    /// The top level: the focused game, the library, the app.
    fn top(&self, sources: &[Rc<Source>]) -> Vec<Item<Key>> {
        let texts = &self.texts;
        let line = |key, icon, word| Line::new(key, texts.get(word)).icon(icon);
        let capabilities = self.app.capabilities();
        let mut items = Vec::new();
        if let Some(game) = &self.game {
            let (star, favourite) = match game.favourite() {
                true => (Icon::StarFill, Word::RemoveFavourite),
                false => (Icon::Star, Word::AddFavourite),
            };
            items.extend([
                Item::Heading(game.title().to_string(), String::new()),
                line(Key::Favourite, star, favourite).row(),
                line(Key::RefetchGame, Icon::Refresh, Word::RefetchGame).row(),
                line(Key::EmulatorSettings, Icon::Chip, Word::EmulatorSettings)
                    .enabled(game.chosen().is_some())
                    .row(),
                line(Key::ChangeMatch, Icon::Swap, Word::ChangeMatch).row(),
                Item::Divider,
            ]);
        }
        items.push(
            line(Key::Refetch, Icon::Refresh, Word::RefetchInfo)
                .more()
                .row(),
        );
        let unsure = self.app.metadata().unsure().len() as u32;
        if unsure > 0 {
            let count = self.captions.number(unsure);
            items.push(
                line(Key::Identify, Icon::Help, Word::GamesToIdentify)
                    .value(count, false)
                    .more()
                    .row(),
            );
        }
        let has = |kind: SourceKind| sources.iter().any(|source| *source.kind() == kind);
        if has(SourceKind::Device) || has(SourceKind::Stick) {
            items.push(line(Key::Rescan, Icon::Scan, Word::RescanDrives).row());
        }
        if has(SourceKind::Online) {
            items.push(line(Key::UpdateLists, Icon::Cloud, Word::UpdateOnlineLists).row());
        }
        items.push(self.prepare_row());
        items.push(Item::Divider);
        items.push(line(Key::Activity, Icon::Activity, Word::Activity).row());
        items.push(line(Key::Settings, Icon::Settings, Word::Settings).row());
        if capabilities.eject && sources.iter().any(|source| source.can_eject()) {
            items.push(line(Key::Eject, Icon::Eject, Word::EjectDrive).more().row());
        }
        items.push(line(Key::Help, Icon::Help, Word::Help).row());
        items.push(line(Key::Quit, Icon::Exit, Word::Quit).row());
        if capabilities.power {
            items.push(line(Key::ShutDown, Icon::Power, Word::ShutDown).row());
            items.push(line(Key::Restart, Icon::Refresh, Word::Restart).row());
        }
        items
    }

    /// "Prepare stick for THEA1200…" is always there: enabled while a writable USB stick is plugged
    /// in, chosen as a game source or not; else faint with the reason below it. A running preparation
    /// shows its percentage (`ux.md` 2.16).
    fn prepare_row(&self) -> Item<Key> {
        let texts = &self.texts;
        let line = Line::new(Key::Prepare, texts.get(Word::PrepareStick))
            .icon(Icon::Usb)
            .more();
        if let Some(job) = self
            .app
            .stick_prep()
            .job()
            .get()
            .filter(|job| *job.can_cancel())
        {
            let state = job.state();
            let unseen = state.is_ended() && self.seen != Some(*job.id());
            match state {
                JobState::Done if unseen => {
                    return line
                        .value(texts.get(Word::Done), false)
                        .ink(theme::OK)
                        .row();
                }
                JobState::Failed(_) if unseen => {
                    return line
                        .value(texts.get(Word::Failed), false)
                        .ink(theme::ERROR)
                        .row();
                }
                state if !state.is_ended() => {
                    let percent = self.words.moment(&job).share.map_or(0, Moment::percent);
                    let value = texts.fill(Word::Percent, &[&percent.to_string()]);
                    return line.value(value, true).row();
                }
                _ => {}
            }
        }
        let sticks = self.sticks();
        let reason = match sticks.first() {
            _ if !self.app.capabilities().sticks => texts.get(Word::PrepareElsewhere).to_owned(),
            _ if sticks.iter().any(|stick| stick.writable()) => return line.row(),
            Some(stick) => texts.fill(Word::OnlyReadOnlySticks, &[&stick.name()]),
            None => texts.get(Word::PlugInStick).to_owned(),
        };
        line.faint(true).line(reason, theme::TEXT_FAINT).row()
    }

    /// Every plugged-in USB stick, in use or not: those can be prepared.
    fn sticks(&self) -> Vec<Rc<Source>> {
        let sources = self.app.library().sources().snapshot();
        let used = sources
            .into_iter()
            .filter(|source| *source.kind() == SourceKind::Stick);
        used.chain(self.app.sources().offered().snapshot())
            .collect()
    }

    /// Does what a chosen row stands for.
    fn choose(&mut self, ui: &mut Ui, key: Key) -> Transition {
        let app = self.app.clone();
        let source = |id: &SourceId| {
            (app.library().sources().snapshot().into_iter()).find(|source| source.id() == id)
        };
        match key {
            Key::Favourite => {
                if let Some(game) = &self.game {
                    game.set_favourite(!game.favourite());
                }
            }
            Key::Rescan => {
                for source in app.library().sources().snapshot() {
                    if *source.kind() != SourceKind::Online {
                        app.sources().rescan(&source);
                    }
                }
                return Transition::Close;
            }
            Key::UpdateLists => {
                app.online().update_lists();
                return Transition::Close;
            }
            Key::Prepare => {
                // A preparation that runs, or whose result was not looked at, leads to its page.
                let job = app.stick_prep().job().get().filter(|job| *job.can_cancel());
                let open = job.is_some_and(|job| match job.state() {
                    JobState::Cancelled => false,
                    state if state.is_ended() => ui.seen_preparation() != Some(*job.id()),
                    _ => true,
                });
                if open {
                    self.open_preparation(ui);
                } else if self.sticks().iter().any(|stick| stick.writable()) {
                    self.open(ui, Level::Prepare, Word::PrepareTitle);
                } else {
                    self.sheet.nudge(ui, &Key::Prepare);
                }
            }
            Key::Eject => self.open(ui, Level::Eject, Word::EjectDrive),
            Key::Activity => return Transition::Open(Box::new(ActivityPanel::new(ui))),
            Key::Settings => return Transition::Push(Box::new(SettingsScreen::new(ui))),
            Key::Help => return Transition::Push(Box::new(HelpScreen::new(ui))),
            Key::Stick(id) if *self.sheet.level() == Level::Eject => {
                let Some(source) = source(&id) else {
                    return Transition::Stay;
                };
                // A notice brings the toast when it went; a refusal is told here.
                return match app.sources().eject(&source) {
                    Ok(()) => Transition::Close,
                    Err(refusal) => Transition::Open(Box::new(self.refused(&source, refusal))),
                };
            }
            Key::Stick(id) => {
                // The user's choice of this stick for this preparation; Both is always the default.
                let Some(stick) = self.sticks().into_iter().find(|stick| *stick.id() == id) else {
                    return Transition::Stay;
                };
                app.stick_prep().target().set(PrepTarget::Both);
                self.look(ui, &stick);
                let items = self.items(&Level::Plan(id.clone()));
                self.sheet.push(ui, Level::Plan(id), &stick.name(), items);
            }
            Key::Target => self.open(ui, Level::Targets, Word::PrepTargetTitle),
            Key::PickTarget(target) => {
                self.sheet.pop(ui);
                if app.stick_prep().target().get() != target {
                    app.stick_prep().target().set(target);
                    self.look_again(ui);
                }
            }
            Key::Floppies => self.open(ui, Level::Floppies, Word::FloppiesTitle),
            Key::PickFloppies(floppies) => {
                self.sheet.pop(ui);
                if app.stick_prep().floppies().get() != floppies {
                    app.stick_prep().floppies().set(floppies);
                    self.look_again(ui);
                }
            }
            Key::Group(group) => {
                let title = match group {
                    Group::CarouselOnly => Word::CarouselOnly,
                    Group::LeftOut => Word::LeftOutTitle,
                };
                self.open(ui, Level::Reasons(group), title);
            }
            Key::Reason(reason) => {
                let Level::Reasons(group) = *self.sheet.level() else {
                    return Transition::Stay;
                };
                let title = match reason {
                    Reason::Prep(obstacle) => self.texts.prep_reason(obstacle),
                    Reason::Start(obstacle) => self.texts.start_reason(obstacle),
                };
                let items = self.items(&Level::Games(group, reason));
                self.sheet
                    .push(ui, Level::Games(group, reason), &title, items);
            }
            Key::Game(_) => {}
            Key::Start => {
                let plan = self.plan.borrow().clone();
                if let Some(plan) = plan {
                    app.stick_prep().start(plan);
                }
                while self.sheet.pop(ui) {}
                self.open_preparation(ui);
            }
            Key::Stop => {
                let Some(job) = app.stick_prep().job().get() else {
                    return Transition::Stay;
                };
                let texts = &self.texts;
                let title = texts.fill(Word::StopTitle, &[&self.stick_name(&job)]);
                let dialog = Dialog::new(title, texts.get(Word::StopText))
                    .button(texts.get(Word::KeepGoing), |_| Transition::Close)
                    .safe()
                    .cancel()
                    .button(texts.get(Word::Stop), move |_| {
                        job.cancel();
                        Transition::Close
                    });
                return Transition::Open(Box::new(dialog));
            }
            Key::EjectStick => {
                let job = app.stick_prep().job().get();
                let subject = job.as_ref().map(|job| job.subject().clone());
                let stick = (self.sticks().into_iter())
                    .find(|stick| Some(JobSubject::Source(stick.id().clone())) == subject);
                let Some(stick) = stick else {
                    return Transition::Stay;
                };
                return match app.sources().eject(&stick) {
                    Ok(()) => Transition::Close,
                    Err(refusal) => Transition::Open(Box::new(self.refused(&stick, refusal))),
                };
            }
            Key::Retry => {
                let job = app.stick_prep().job().get();
                let subject = job.as_ref().map(|job| job.subject().clone());
                let stick = (self.sticks().into_iter())
                    .find(|stick| Some(JobSubject::Source(stick.id().clone())) == subject);
                let Some(stick) = stick else {
                    self.sheet.nudge(ui, &Key::Retry);
                    return Transition::Stay;
                };
                self.sheet.pop(ui);
                self.look(ui, &stick);
                let id = stick.id().clone();
                let items = self.items(&Level::Plan(id.clone()));
                self.sheet.push(ui, Level::Plan(id), &stick.name(), items);
            }
            Key::Close => return Transition::Close,
            Key::RefetchGame => {
                if let Some(game) = &self.game {
                    app.metadata().refetch(Scope::Game(game.clone()));
                }
                return Transition::Close;
            }
            Key::EmulatorSettings => {
                let panel =
                    (self.game.as_ref()).and_then(|game| EmulatorSettingsPanel::new(ui, game));
                if let Some(panel) = panel {
                    return Transition::Open(Box::new(panel));
                }
            }
            Key::ChangeMatch => {
                if let Some(game) = &self.game {
                    return Transition::Open(Box::new(GameChooser::new(ui, game.clone())));
                }
            }
            Key::Refetch => self.open(ui, Level::Refetch, Word::RefetchInfo),
            Key::Identify => self.open(ui, Level::Identify, Word::GamesToIdentify),
            Key::RefetchView | Key::RefetchAll => {
                let scope = match key {
                    Key::RefetchView => Scope::View(app.browser().view().get()),
                    _ => Scope::All,
                };
                self.sheet.pop(ui);
                return Transition::Open(Box::new(self.refetch(scope)));
            }
            Key::Unsure(id) => {
                if let Some(game) = app.library().game(id) {
                    return Transition::Open(Box::new(GameChooser::new(ui, game)));
                }
            }
            Key::Quit => ui.request_quit(Ending::Quit),
            Key::ShutDown => ui.request_quit(Ending::Power(PowerAction::ShutDown)),
            Key::Restart => ui.request_quit(Ending::Power(PowerAction::Restart)),
        }
        Transition::Stay
    }

    /// The dialog of a stick that cannot be ejected now (`ux.md` 2.12).
    fn refused(&self, source: &Source, refusal: EjectRefusal) -> Dialog {
        let texts = &self.texts;
        let name = source.name();
        let (title, text, technical) = match refusal {
            EjectRefusal::Busy(kind) => {
                let reason = match kind {
                    JobKind::Scan | JobKind::Hash => Word::BusyScanning,
                    JobKind::Download => Word::BusyDownloading,
                    JobKind::StickPrep => Word::BusyPreparing,
                    _ => Word::BusyWriting,
                };
                (Word::EjectBusy, reason, None)
            }
            EjectRefusal::NotEjectable => (Word::EjectFailed, Word::EjectFailedText, None),
            EjectRefusal::Failed(technical) => {
                (Word::EjectFailed, Word::EjectFailedText, Some(technical))
            }
        };
        let dialog = Dialog::new(texts.fill(title, &[&name]), texts.get(text));
        let dialog = match technical {
            Some(technical) => dialog.details(technical),
            None => dialog,
        };
        let button = match title {
            Word::EjectBusy => Word::Wait,
            _ => Word::Ok,
        };
        dialog
            .button(texts.get(button), |_| Transition::Close)
            .safe()
            .cancel()
    }

    /// The confirmation of a refetch with the games and the time it takes (`ux.md` 2.8).
    fn refetch(&self, scope: Scope) -> Dialog {
        let texts = &self.texts;
        let estimate = self.app.metadata().estimate(&scope);
        let minutes = estimate.seconds.div_ceil(60);
        let time = match (estimate.seconds, minutes) {
            (0..60, _) => texts.fill(Word::Seconds, &[&estimate.seconds.to_string()]),
            (_, 1) => texts.get(Word::OneMinute).to_owned(),
            (_, minutes) => texts.fill(Word::Minutes, &[&minutes.to_string()]),
        };
        let title = texts.fill(Word::RefetchTitle, &[&self.captions.games(estimate.games)]);
        let app = self.app.clone();
        Dialog::new(title, texts.fill(Word::RefetchText, &[&time]))
            .button(texts.get(Word::Refetch), move |_| {
                app.metadata().refetch(scope.clone());
                Transition::Close
            })
            .button(texts.get(Word::Cancel), |_| Transition::Close)
            .cancel()
    }

    fn open(&mut self, ui: &mut Ui, level: Level, title: Word) {
        let items = self.items(&level);
        self.sheet.push(ui, level, self.texts.get(title), items);
    }
}

impl Overlay for MenuPanel {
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
        if let (Some(block), Some(job)) = (&mut self.block, self.app.stick_prep().job().get()) {
            block.update(ui, &self.words.moment(&job), Instant::now());
        }
        self.sheet.update(ui);
    }

    fn act(&mut self, action: &Action, ui: &mut Ui) -> Transition {
        let level = self.sheet.level().clone();
        let transition = match self.sheet.act(action, ui) {
            Event::Chosen(key) => self.choose(ui, key),
            Event::Used => Transition::Stay,
            Event::Close => Transition::Close,
            Event::Pass => Transition::Pass,
        };
        // Back from a look that has not ended stops it.
        let left = *self.sheet.level() != level || matches!(transition, Transition::Close);
        if let (Level::Plan(_), true, None) = (&level, left, self.plan.borrow().as_ref())
            && let Some(job) = self.app.stick_prep().job().get()
            && !*job.can_cancel()
        {
            job.cancel();
        }
        self.refresh(ui);
        transition
    }

    fn hints(&self) -> Vec<Hint> {
        self.sheet.hints(&self.texts, Word::Choose)
    }
}
