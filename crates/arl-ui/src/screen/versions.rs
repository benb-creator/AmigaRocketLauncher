//! `VersionList` (`ux.md` 2.5): the copies of a game, one row each with format, Amiga model,
//! language and where it is; the chosen one is marked. A chooses a copy for Play, the chips, the
//! source line and "Disks and settings"; the game remembers the choice.

use std::rc::Rc;

use arl_model::{CategoryName, Game, Media, Source, SourceKind, Variant, VariantId};
use arl_observable::{List, Observable, Subscriptions};

use crate::bind::Watch;
use crate::screen::details::Named;
use crate::screen::launch::Player;
use crate::screen::library::Captions;
use crate::screen::panels::{Event, Item, Line, Sheet};
use crate::screen::{Hint, Overlay, Transition};
use crate::text::Stage;
use crate::texts::{Texts, Word};
use crate::widget::download_button::DownloadWords;
use crate::widget::panel::Side;
use crate::{Action, NodeId};

/// The versions of a game; a right panel, 600 wide.
pub struct VersionList {
    game: Rc<Game>,
    texts: Texts,
    captions: Captions,
    sources: Rc<arl_observable::ObservableVec<Rc<Source>>>,
    sheet: Sheet<(), VariantId>,
    changed: Watch,
    _subscriptions: Subscriptions,
}

impl VersionList {
    pub const WIDTH: f32 = 600.0;

    pub fn new<U: Player>(ui: &mut U, game: Rc<Game>) -> VersionList {
        let texts = Texts::new(ui.texts().language());
        let sources = ui.app().library().sources().clone();
        let changed = Watch::new(ui.frames());
        let mut subscriptions = Subscriptions::default();
        subscriptions.add(changed.on(game.changed()));
        subscriptions.add(changed.on(game.variants().changed()));
        subscriptions.add(changed.on(sources.changed()));
        let sheet = Sheet::new(
            ui,
            Side::Right,
            Self::WIDTH,
            texts.get(Word::Versions),
            None,
            (),
        );
        let mut list = VersionList {
            captions: Captions::new(texts.language(), &sources),
            game,
            texts,
            sources,
            sheet,
            changed,
            _subscriptions: subscriptions,
        };
        list.refresh(ui);
        if let Some(chosen) = list.game.chosen() {
            list.sheet.set_focus(ui, chosen.id());
        }
        list
    }

    /// The short name of a copy on the Version button: "WHDLoad · AGA".
    pub(crate) fn label(texts: &Texts, variant: &Variant) -> String {
        let chipset = variant.settings().machine().chipset;
        format!("{} · {}", Self::format(texts, variant), chipset.name())
    }

    fn format(texts: &Texts, variant: &Variant) -> &'static str {
        texts.get(match variant.media() {
            Media::Floppies(_) => Word::FormatFloppy,
            Media::Whdload(_) => Word::Whdload,
            Media::Cd(_) => Word::Cd,
            Media::HardFile(_) => Word::FormatHardFile,
        })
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
        let sources = self.sources.snapshot();
        let chosen = self.game.chosen();
        let items = (self.game.variants().snapshot().iter())
            .map(|variant| {
                let model = variant.settings().machine().model;
                let mut parts = vec![
                    Self::format(texts, variant).to_owned(),
                    model.name().to_owned(),
                ];
                parts.extend(
                    (variant.languages().iter())
                        .map(|language| self.captions.name(CategoryName::Language(*language))),
                );
                Line::new(*variant.id(), parts.join(" · "))
                    .value(self.place(&sources, variant), false)
                    .current(chosen.as_ref() == Some(variant))
                    .row()
            })
            .collect::<Vec<Item<VariantId>>>();
        self.sheet.show(stage, items);
    }

    /// Where a copy is: "GAMES-1 › Games/Lemmings", "~/Amiga games/Lemmings", or "Online ·
    /// Amigaland · 1.2 MB".
    fn place(&self, sources: &[Rc<Source>], variant: &Variant) -> String {
        let texts = &self.texts;
        let source = sources
            .iter()
            .find(|source| source.id() == variant.source());
        let name = source.map_or_else(String::new, |source| texts.source(source));
        match source.map(|source| (*source.kind(), source.root())) {
            Some((SourceKind::Device, Some(root))) => {
                Texts::path(&root.join(variant.folder().as_str()))
            }
            Some((SourceKind::Online, _)) => {
                let size = DownloadWords::new(texts).size(variant.size());
                format!("{} · {name} · {size}", texts.get(Word::Online))
            }
            _ => [name, variant.folder().as_str().to_owned()]
                .into_iter()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" › "),
        }
    }
}

impl<U: Player + 'static> Overlay<U> for VersionList {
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
            Event::Chosen(id) => {
                if let Some(variant) = (self.game.variants().snapshot().into_iter())
                    .find(|variant| *variant.id() == id)
                {
                    self.game.choose(&variant);
                }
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
