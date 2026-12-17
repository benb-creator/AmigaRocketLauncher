//! `MenuPanel` (`ux.md` 2.8): the focused game, the library and the app. Rows that do not apply are
//! left out.

use std::cell::RefCell;
use std::rc::Rc;

use arl_core::{
    App, EjectRefusal, JobKind, PowerAction, PrepObstacle, PrepPlan, PrepTarget, Scope,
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
use crate::widget::dialog::Dialog;
use crate::widget::panel::Side;
use crate::{Action, Ending, NodeId, Ui};

/// The Menu panel; right, 520 wide, opened with MENU.
pub struct MenuPanel {
    app: Rc<App>,
    /// The game focused in the grid, for the rows of the first group.
    game: Option<Rc<Game>>,
    texts: Texts,
    captions: Captions,
    sheet: Sheet<Level, Key>,
    /// The plan of "Prepare stick for THEA1200" once it is made.
    plan: Rc<RefCell<Option<PrepPlan>>>,
    changed: Watch,
    _subscriptions: Subscriptions,
}

/// A list of the panel.
#[derive(Clone, Debug, PartialEq)]
enum Level {
    Top,
    /// The sticks to prepare.
    Prepare,
    /// What to prepare this stick for.
    Target(SourceId),
    /// What preparing this stick does.
    Plan(SourceId),
    /// The games that cannot be put on the stick.
    Impossible,
    /// The games of ARL's catalog that cannot start on the THEA1200, with the reasons.
    CannotStart,
    /// The sticks to eject.
    Eject,
    /// Which games to refetch.
    Refetch,
    /// The games whose match is unsure.
    Identify,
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
    Target(PrepTarget),
    Impossible,
    CannotStart,
    Start,
    /// A game that cannot be converted or started, by its place in the plan.
    Obstacle(usize),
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
        let mut panel = MenuPanel {
            captions: Captions::new(language, app.library().sources()),
            app,
            game,
            texts,
            sheet,
            plan: Rc::default(),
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

    /// The sentences of the current list.
    #[cfg(test)]
    pub(crate) fn notes(&self) -> Vec<String> {
        self.sheet.notes()
    }

    /// Focuses the row with this text in the current list.
    #[cfg(test)]
    pub(crate) fn focus_row(&mut self, ui: &mut Ui, text: &str) {
        self.sheet.focus_text(ui, text);
    }

    fn refresh(&mut self, ui: &mut Ui) {
        let items = self.items(&self.sheet.level().clone());
        self.sheet.show(ui, items);
    }

    fn items(&self, level: &Level) -> Vec<Item<Key>> {
        let texts = &self.texts;
        let word = |word| texts.get(word).to_string();
        let sources = self.app.library().sources().snapshot();
        let sticks = |keep: fn(&Source) -> bool| -> Vec<Item<Key>> {
            (sources.iter())
                .filter(|source| keep(source))
                .map(|source| {
                    let line = Line::new(Key::Stick(source.id().clone()), source.name().as_ref());
                    let free = source.free_space().map(|free| self.size(free));
                    line.value(free.unwrap_or_default(), false).row()
                })
                .collect()
        };
        match level {
            Level::Top => self.top(&sources),
            Level::Prepare => {
                sticks(|source| *source.kind() == SourceKind::Stick && source.writable())
            }
            Level::Eject => sticks(Source::can_eject),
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
            Level::Target(_) => [
                (PrepTarget::Both, Word::TargetBoth),
                (PrepTarget::Arl, Word::TargetArl),
                (PrepTarget::TheaMenu, Word::TargetMenu),
            ]
            .into_iter()
            .map(|(target, label)| Line::new(Key::Target(target), word(label)).row())
            .collect(),
            Level::Plan(_) => {
                let plan = self.plan.borrow();
                let Some(plan) = plan.as_ref() else {
                    return vec![Item::Note(word(Word::Planning))];
                };
                if plan.target.arl() {
                    return self.arl_summary(plan);
                }
                let (copy, convert, impossible) =
                    (plan.copy.len(), plan.convert.len(), plan.impossible.len());
                let numbers = [
                    self.captions.games(copy as u32),
                    self.captions.number(convert as u32),
                    self.captions.number(impossible as u32),
                ];
                let numbers: Vec<&str> = numbers.iter().map(String::as_str).collect();
                let mut items = vec![
                    Item::Note(texts.fill(Word::PrepSummary, &numbers)),
                    Item::Note(texts.fill(
                        Word::PrepSpace,
                        &[&self.size(plan.needed), &self.size(plan.free)],
                    )),
                ];
                let full = plan.needed > plan.free;
                let done = copy + convert == 0;
                for (shown, note) in [
                    (!plan.package, Word::PrepNoPackage),
                    (full, Word::PrepNoSpace),
                    (done, Word::PrepUpToDate),
                ] {
                    if shown {
                        items.push(Item::Note(word(note)));
                    }
                }
                if impossible > 0 {
                    let line = Line::new(Key::Impossible, word(Word::CannotConvert))
                        .value(self.captions.number(impossible as u32), false);
                    items.push(line.more().row());
                }
                let start = Line::new(Key::Start, word(Word::Start)).enabled(!full && !done);
                items.push(start.row());
                items
            }
            Level::Impossible => {
                let plan = self.plan.borrow();
                let impossible = plan.iter().flat_map(|plan| plan.impossible.iter());
                impossible
                    .enumerate()
                    .map(|(at, (game, obstacle))| {
                        let reason = texts.get(match obstacle {
                            PrepObstacle::OnlineOnly => Word::ObstacleOnline,
                            PrepObstacle::UnsupportedImage => Word::ObstacleImage,
                            PrepObstacle::UnsupportedWhdload => Word::ObstacleWhdload,
                            PrepObstacle::EncryptedDms => Word::ObstacleEncrypted,
                            PrepObstacle::TooLarge => Word::ObstacleTooLarge,
                            PrepObstacle::Unreadable => Word::ObstacleUnreadable,
                            PrepObstacle::TooMany => Word::ObstacleTooMany,
                        });
                        Line::new(Key::Obstacle(at), game.title().as_ref())
                            .value(reason, false)
                            .row()
                    })
                    .collect()
            }
            Level::CannotStart => {
                let plan = self.plan.borrow();
                let games = plan.iter().flat_map(|plan| plan.cannot_start.iter());
                games
                    .enumerate()
                    .flat_map(|(at, (game, obstacle))| {
                        [
                            Line::new(Key::Obstacle(at), game.title().as_ref()).row(),
                            Item::Note(PrepareLook::reason(texts, *obstacle)),
                        ]
                    })
                    .collect()
            }
        }
    }

    /// What preparing a stick for ARL's front end, alone or with the Carousel, does
    /// (`thea1200-frontend.md` 4): the games for the stick, those ARL starts, those it cannot start
    /// with the reasons, the space it takes, what it goes without, drawers it no longer uses.
    fn arl_summary(&self, plan: &PrepPlan) -> Vec<Item<Key>> {
        let texts = &self.texts;
        let word = |word| texts.get(word).to_string();
        let cannot = plan.cannot_start.len() as u32;
        let games = self.captions.games(plan.games() as u32);
        let (summary, cannot_row) = match plan.target {
            PrepTarget::Arl => (
                texts.fill(
                    Word::PrepArlSummary,
                    &[&games, &self.captions.number(cannot)],
                ),
                Word::CantStartOnThea,
            ),
            _ => (
                texts.fill(
                    Word::PrepBothSummary,
                    &[&games, &self.captions.number(plan.startable() as u32)],
                ),
                Word::CarouselOnly,
            ),
        };
        let mut items = vec![
            Item::Note(summary),
            Item::Note(texts.fill(
                Word::PrepSpace,
                &[&self.size(plan.needed), &self.size(plan.free)],
            )),
        ];
        if !plan.old_drawers.is_empty() {
            let size = plan.old_drawers.iter().map(|drawer| drawer.size).sum();
            items.push(Item::Note(texts.fill(
                Word::PrepOldDrawers,
                &[
                    &self.captions.number(plan.old_drawers.len() as u32),
                    &self.size(size),
                ],
            )));
        }
        let full = plan.needed > plan.free;
        let both = plan.target == PrepTarget::Both;
        for (shown, note) in [
            (!plan.whdload, Word::PrepNoWhdload),
            (!plan.front_end, Word::PrepNoProgram),
            (!plan.kickstarts, Word::PrepNoKickstarts),
            (both && !plan.package, Word::PrepNoPackage),
            (full, Word::PrepNoSpace),
        ] {
            if shown {
                items.push(Item::Note(word(note)));
            }
        }
        if cannot > 0 {
            let line = Line::new(Key::CannotStart, word(cannot_row))
                .value(self.captions.number(cannot), false);
            items.push(line.more().row());
        }
        let left_out = plan.impossible.len() as u32;
        if left_out > 0 {
            let line = Line::new(Key::Impossible, word(Word::NotOnStick))
                .value(self.captions.number(left_out), false);
            items.push(line.more().row());
        }
        let start = Line::new(Key::Start, word(Word::Start)).enabled(!full && plan.games() > 0);
        items.push(start.row());
        items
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
        if (sources.iter()).any(|source| *source.kind() == SourceKind::Stick && source.writable()) {
            items.push(
                line(Key::Prepare, Icon::Usb, Word::PrepareStick)
                    .more()
                    .row(),
            );
        }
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
            Key::Prepare => self.open(ui, Level::Prepare, Word::PrepareTitle),
            Key::Eject => self.open(ui, Level::Eject, Word::EjectDrive),
            Key::Impossible => {
                let arl = (self.plan.borrow().as_ref()).is_some_and(|plan| plan.target.arl());
                let title = if arl {
                    Word::NotOnStick
                } else {
                    Word::CannotConvert
                };
                self.open(ui, Level::Impossible, title);
            }
            Key::CannotStart => {
                let both = (self.plan.borrow().as_ref())
                    .is_some_and(|plan| plan.target == PrepTarget::Both);
                let title = match both {
                    true => Word::CarouselOnly,
                    false => Word::CantStartOnThea,
                };
                self.open(ui, Level::CannotStart, title);
            }
            Key::Activity => return Transition::Open(Box::new(ActivityPanel::new(ui))),
            Key::Settings => return Transition::Push(Box::new(SettingsScreen::new(ui))),
            Key::Help => return Transition::Push(Box::new(HelpScreen::new(ui))),
            Key::Stick(id) => {
                let Some(source) = source(&id) else {
                    return Transition::Stay;
                };
                if *self.sheet.level() == Level::Eject {
                    // A notice brings the toast when it went; a refusal is told here.
                    return match app.sources().eject(&source) {
                        Ok(()) => Transition::Close,
                        Err(refusal) => Transition::Open(Box::new(self.refused(&source, refusal))),
                    };
                }
                self.open(ui, Level::Target(id), Word::PrepTargetTitle);
            }
            Key::Target(target) => {
                let Level::Target(id) = self.sheet.level().clone() else {
                    return Transition::Stay;
                };
                let Some(source) = source(&id) else {
                    return Transition::Stay;
                };
                app.stick_prep().target().set(target);
                *self.plan.borrow_mut() = None;
                let (plan, changed) = (self.plan.clone(), self.changed.clone());
                let look =
                    PrepareLook::new(self.texts.language(), app.library().sources(), ui.fonts());
                app.stick_prep().plan(&source, Rc::new(look), move |made| {
                    *plan.borrow_mut() = Some(made);
                    changed.mark();
                });
                let title = self.texts.get(Word::PrepareTitle);
                let items = self.items(&Level::Plan(id.clone()));
                self.sheet.push(ui, Level::Plan(id), title, items);
            }
            Key::Start => {
                if let Some(plan) = self.plan.borrow_mut().take() {
                    app.stick_prep().start(plan);
                }
                while self.sheet.pop(ui) {}
                return Transition::Open(Box::new(ActivityPanel::new(ui)));
            }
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
            Key::Obstacle(_) => {}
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

    /// A size in decimal units, as sticks are sold: "350 MB", "14.2 GB".
    fn size(&self, bytes: u64) -> String {
        const GIGA: f64 = 1e9;
        const MEGA: f64 = 1e6;
        let bytes = bytes as f64;
        match bytes >= GIGA {
            true => self
                .texts
                .fill(Word::Gigabytes, &[&format!("{:.1}", bytes / GIGA)]),
            false => self
                .texts
                .fill(Word::Megabytes, &[&format!("{:.0}", (bytes / MEGA).ceil())]),
        }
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
