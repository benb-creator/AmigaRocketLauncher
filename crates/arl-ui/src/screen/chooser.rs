//! `GameChooser` (`ux.md` 2.5, "Which game is this?"): the games the info sources offer for an
//! unsure match, or, to correct a match, the games of the reference index with a title like the
//! game's; and "None of these". The choice is the user's and is never overwritten.

use std::cell::RefCell;
use std::rc::Rc;

use arl_core::Metadata;
use arl_model::{Candidate, Game};
use arl_observable::{List, Observable, Subscriptions};

use crate::bind::Watch;
use crate::screen::launch::Player;
use crate::screen::panels::{Event, Item, Line, Sheet};
use crate::screen::{Hint, Overlay, Transition};
use crate::text::Stage;
use crate::texts::{Texts, Word};
use crate::widget::panel::Side;
use crate::{Action, NodeId};

/// What a row stands for.
#[derive(Clone, Debug, PartialEq)]
enum Choice {
    /// A candidate by its place in the list.
    Game(usize),
    None,
}

/// The chooser of a game's match; a right panel, 600 wide.
pub struct GameChooser {
    game: Rc<Game>,
    metadata: Rc<Metadata>,
    texts: Texts,
    sheet: Sheet<(), Choice>,
    /// None while the index is searched.
    candidates: Rc<RefCell<Option<Vec<Candidate>>>>,
    changed: Watch,
    _subscriptions: Subscriptions,
}

impl GameChooser {
    pub const WIDTH: f32 = 600.0;

    /// The candidates the details hold; without any, those of the reference index like the game's title.
    pub fn new<U: Player>(ui: &mut U, game: Rc<Game>) -> GameChooser {
        let metadata = ui.app().metadata().clone();
        let texts = Texts::new(ui.texts().language());
        let changed = Watch::new(ui.frames());
        let details = metadata.details(&game);
        let offered = details.candidates().snapshot();
        let candidates: Rc<RefCell<Option<Vec<Candidate>>>> = Rc::default();
        if offered.is_empty() {
            let (found, mark) = (candidates.clone(), changed.clone());
            metadata.candidates_for(&game, "", move |list| {
                *found.borrow_mut() = Some(list);
                mark.mark();
            });
        } else {
            *candidates.borrow_mut() = Some(offered);
        }
        let mut subscriptions = Subscriptions::default();
        subscriptions.add(changed.on(game.changed()));
        let sheet = Sheet::new(
            ui,
            Side::Right,
            Self::WIDTH,
            texts.get(Word::WhichGame),
            None,
            (),
        );
        let mut chooser = GameChooser {
            game,
            metadata,
            texts,
            sheet,
            candidates,
            changed,
            _subscriptions: subscriptions,
        };
        chooser.refresh(ui);
        chooser
    }

    /// The rows of the list: text, value and whether it is enabled.
    #[cfg(test)]
    pub(crate) fn rows(&self) -> Vec<(String, String, bool)> {
        self.sheet.lines()
    }

    #[cfg(test)]
    pub(crate) fn focus_row(&mut self, stage: &mut impl Stage, text: &str) {
        self.sheet.focus_text(stage, text);
    }

    fn refresh(&mut self, stage: &mut impl Stage) {
        let texts = &self.texts;
        let mut items = vec![Item::Note(texts.fill(Word::ShownAs, &[&self.game.title()]))];
        match &*self.candidates.borrow() {
            None => items.push(Item::Note(texts.get(Word::LookingForGames).to_owned())),
            Some(candidates) if candidates.is_empty() => {
                items.push(Item::Note(texts.get(Word::NoSimilarGames).to_owned()))
            }
            Some(candidates) => {
                items.extend(candidates.iter().enumerate().map(|(at, candidate)| {
                    let facts: Vec<String> = [
                        candidate.year.map(|year| year.0.to_string()),
                        candidate
                            .publisher
                            .as_ref()
                            .map(|publisher| publisher.to_string()),
                    ]
                    .into_iter()
                    .flatten()
                    .collect();
                    Line::new(Choice::Game(at), candidate.title.as_ref())
                        .value(facts.join(" · "), false)
                        .row()
                }))
            }
        }
        items.push(Item::Divider);
        items.push(Line::new(Choice::None, texts.get(Word::NoneOfThese)).row());
        self.sheet.show(stage, items);
    }
}

impl<U: Player + 'static> Overlay<U> for GameChooser {
    fn root(&self) -> NodeId {
        self.sheet.panel().root()
    }

    fn enter(&mut self, ui: &mut U) {
        self.sheet.panel().open(ui);
    }

    fn leave(&mut self, ui: &mut U) {
        self.sheet.panel().close(ui);
    }

    fn update(&mut self, ui: &mut U) {
        if self.changed.take() {
            self.refresh(ui);
        }
        self.sheet.update(ui);
    }

    fn act(&mut self, action: &Action, ui: &mut U) -> Transition<U> {
        match self.sheet.act(action, ui) {
            Event::Chosen(Choice::Game(at)) => {
                let known = (self.candidates.borrow().as_ref())
                    .and_then(|candidates| candidates.get(at))
                    .map(|candidate| candidate.known.clone());
                if let Some(known) = known {
                    self.metadata.choose(&self.game, &known);
                }
                Transition::Close
            }
            Event::Chosen(Choice::None) => {
                self.metadata.none_of_these(&self.game);
                Transition::Close
            }
            Event::Used => Transition::Stay,
            Event::Close => Transition::Close,
            Event::Pass => Transition::Pass,
        }
    }

    fn hints(&self) -> Vec<Hint> {
        self.sheet.hints(&self.texts, Word::Choose)
    }
}
