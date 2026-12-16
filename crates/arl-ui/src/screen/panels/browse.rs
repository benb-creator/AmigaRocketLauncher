//! `BrowsePanel` (`ux.md` 2.2, `browse-panel.svg`): the category trees with games under the current
//! switch, sources and filters; choosing one shows it in the grid.

use std::rc::Rc;

use arl_model::{Browser, CategoryName, TreeId};
use arl_observable::Subscriptions;

use super::{Event, Item, Line, Sheet};
use crate::bind::Watch;
use crate::screen::library::Captions;
use crate::screen::{Hint, Overlay, Transition};
use crate::texts::{Texts, Word};
use crate::texture::Icon;
use crate::widget::panel::Side;
use crate::{Action, NodeId, Ui};

/// The Browse-by panel; left, 520 wide. The current tree has an amber bar and amber text.
pub struct BrowsePanel {
    browser: Rc<Browser>,
    texts: Texts,
    captions: Captions,
    sheet: Sheet<(), TreeId>,
    changed: Watch,
    _subscriptions: Subscriptions,
    /// Of the trees' counts.
    counts: Subscriptions,
}

impl BrowsePanel {
    pub const WIDTH: f32 = 520.0;

    /// A closed panel with the focus on the current tree.
    pub fn new(ui: &mut Ui) -> BrowsePanel {
        let app = ui.app().clone();
        let browser = app.browser().clone();
        let language = ui.texts().language();
        let texts = Texts::new(language);
        let title = texts.get(Word::BrowseBy);
        let sheet = Sheet::new(ui, Side::Left, Self::WIDTH, title, Some(Action::Home), ());
        let changed = Watch::new(ui.frames());
        let mut subscriptions = Subscriptions::default();
        subscriptions.add(changed.on(browser.trees().changed()));
        subscriptions.add(changed.on(browser.view().changed()));
        let mut panel = BrowsePanel {
            captions: Captions::new(language, app.library().sources()),
            browser,
            texts,
            sheet,
            changed,
            _subscriptions: subscriptions,
            counts: Subscriptions::default(),
        };
        panel.refresh(ui);
        let current = panel.current();
        panel.sheet.set_focus(ui, &current);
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

    /// The tree the grid shows.
    fn current(&self) -> TreeId {
        match self.browser.path().first().map(|root| root.name()) {
            Some(CategoryName::Tree(tree)) => tree,
            _ => TreeId::All,
        }
    }

    /// The trees with visible games in three groups: the lists of games, the trees of categories,
    /// apps and demos. The first and last group show their counts.
    fn refresh(&mut self, ui: &mut Ui) {
        let trees = self.browser.trees().snapshot();
        let current = self.current();
        let group = |tree: TreeId| match tree {
            _ if tree.is_flat() => 0,
            TreeId::AppsAndDemos => 2,
            _ => 1,
        };
        let mut items = Vec::new();
        self.counts = Subscriptions::default();
        for (at, tree) in trees.iter().enumerate() {
            let id = tree.id();
            if at > 0 && group(trees[at - 1].id()) != group(id) {
                items.push(Item::Divider);
            }
            let icon = match id {
                TreeId::All => Icon::All,
                TreeId::RecentlyPlayed => Icon::Clock,
                TreeId::Favourites => Icon::Star,
                TreeId::RecentlyAdded => Icon::New,
                TreeId::Genres => Icon::Tag,
                TreeId::Folders => Icon::Folder,
                TreeId::Years => Icon::Calendar,
                TreeId::Publishers => Icon::Building,
                TreeId::Players => Icon::Players,
                TreeId::AmigaModel => Icon::Computer,
                TreeId::Controls => Icon::Gamepad,
                TreeId::Languages => Icon::Globe,
                TreeId::AppsAndDemos => Icon::Window,
            };
            let mut line = Line::new(id, self.captions.tree(id))
                .icon(icon)
                .current(id == current);
            if group(id) != 1 {
                line = line.value(self.captions.number(tree.count().get()), false);
                self.counts.add(self.changed.on(tree.count().changed()));
            }
            items.push(line.row());
        }
        if items.is_empty() {
            items.push(Item::Note(self.texts.get(Word::NoGamesYet).into()));
        }
        self.sheet.show(ui, items);
    }
}

impl Overlay for BrowsePanel {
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

    /// A tree chosen opens at its top and closes the panel.
    fn act(&mut self, action: &Action, ui: &mut Ui) -> Transition {
        match self.sheet.act(action, ui) {
            Event::Chosen(tree) => {
                self.browser.open(tree);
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
