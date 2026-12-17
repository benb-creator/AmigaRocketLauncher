//! Panels over the Library (`ux.md` 2.3, 2.8, 2.12): View (with the trees to browse by), Menu and
//! Activity. The lists of the details page (versions, the game chooser, emulator settings) are sheets
//! too.
//!
//! Each panel describes what its current list shows as a list of `Item`s, made again from the model
//! whenever something it watches changed; a `Sheet` compares that with what the `Panel` shows and
//! changes only what differs, so focus and scrolling stay where they are.

use arl_media::Colour;

use crate::screen::Hint;
use crate::text::Stage;
use crate::texts::{Texts, Word};
use crate::texture::Icon;
use crate::widget::panel::{Panel, PanelEvent, Side};
use crate::{Action, NodeId, theme};

pub mod activity;
pub mod menu;
pub mod prepare;
pub mod view;

pub use activity::ActivityPanel;
pub use menu::MenuPanel;
pub use view::{Filtering, ViewPanel};

/// One item of a panel list as it should show.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Item<K> {
    /// A group heading with a note at its end ("3 active").
    Heading(String, String),
    Row(Line<K>),
    /// The switch "Local | Local + Online".
    Switch(K, [&'static str; 2], bool),
    Divider,
    Note(String),
    /// A sentence in `error`: what stands in the way.
    Alert(String),
    /// Room of this height that the owner fills (a progress block).
    Space(f32),
    /// A title with buttons at its right end (a running job's [Pause] [Cancel]), each with its key.
    Buttons(String, Vec<(K, String)>),
}

/// A row of a panel list: what it stands for and how it looks.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Line<K> {
    key: K,
    icon: Option<Icon>,
    text: String,
    value: String,
    /// The value is an active choice.
    accent: bool,
    /// The value's own colour, where it is a state (`done` in `ok`).
    ink: Option<Colour>,
    /// Lines under the text in their colours (the state of a stick, a reason).
    lines: Vec<(String, Colour)>,
    tick: Option<bool>,
    /// Opens a sub-list.
    more: bool,
    current: bool,
    enabled: bool,
    /// Faint, yet it takes the focus; choosing it only nudges it.
    faint: bool,
}

impl<K> Line<K> {
    pub(crate) fn new(key: K, text: impl Into<String>) -> Line<K> {
        Line {
            key,
            icon: None,
            text: text.into(),
            value: String::new(),
            accent: false,
            ink: None,
            lines: Vec::new(),
            tick: None,
            more: false,
            current: false,
            enabled: true,
            faint: false,
        }
    }

    pub(crate) fn value(mut self, value: impl Into<String>, accent: bool) -> Line<K> {
        (self.value, self.accent) = (value.into(), accent);
        self
    }

    /// The value in a colour of its own.
    pub(crate) fn ink(mut self, ink: Colour) -> Line<K> {
        self.ink = Some(ink);
        self
    }

    /// Adds a line under the text.
    pub(crate) fn line(mut self, text: impl Into<String>, colour: Colour) -> Line<K> {
        self.lines.push((text.into(), colour));
        self
    }

    /// A faint row that keeps the focus; the owner nudges it when chosen.
    pub(crate) fn faint(mut self, faint: bool) -> Line<K> {
        self.faint = faint;
        self
    }

    /// An icon before the text (the trees of Browse by, Menu, Settings).
    pub(crate) fn icon(mut self, icon: Icon) -> Line<K> {
        self.icon = Some(icon);
        self
    }

    pub(crate) fn tick(mut self, on: bool) -> Line<K> {
        self.tick = Some(on);
        self
    }

    pub(crate) fn more(mut self) -> Line<K> {
        self.more = true;
        self
    }

    pub(crate) fn current(mut self, current: bool) -> Line<K> {
        self.current = current;
        self
    }

    /// A disabled row is faint and cannot take the focus.
    pub(crate) fn enabled(mut self, enabled: bool) -> Line<K> {
        self.enabled = enabled;
        self
    }

    pub(crate) fn row(self) -> Item<K> {
        Item::Row(self)
    }
}

impl<K: PartialEq> Item<K> {
    /// Whether `other` can show in this item's place by changing texts, ticks and marks.
    fn fits(&self, other: &Item<K>) -> bool {
        match (self, other) {
            (Item::Row(a), Item::Row(b)) => a.key == b.key && a.enabled == b.enabled,
            (Item::Switch(a, texts_a, _), Item::Switch(b, texts_b, _)) => {
                a == b && texts_a == texts_b
            }
            (Item::Divider, Item::Divider) => true,
            (Item::Space(a), Item::Space(b)) => a == b,
            (Item::Buttons(_, a), Item::Buttons(_, b)) => a.len() == b.len(),
            (a @ (Item::Heading(..) | Item::Note(_) | Item::Alert(_)), b) => a == b,
            _ => false,
        }
    }

    fn can_focus(&self) -> bool {
        match self {
            Item::Row(line) => line.enabled,
            Item::Switch(..) => true,
            Item::Buttons(_, buttons) => !buttons.is_empty(),
            Item::Heading(..) | Item::Divider | Item::Note(_) | Item::Alert(_) | Item::Space(_) => {
                false
            }
        }
    }

    /// The key of a row or switch; of a title with buttons, its first button's.
    fn key(&self) -> Option<&K> {
        match self {
            Item::Row(line) => Some(&line.key),
            Item::Switch(key, ..) => Some(key),
            Item::Buttons(_, buttons) => buttons.first().map(|(key, _)| key),
            Item::Heading(..) | Item::Divider | Item::Note(_) | Item::Alert(_) | Item::Space(_) => {
                None
            }
        }
    }
}

/// What a sheet made of an action.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Event<K> {
    /// The panel moved the focus or went back a level.
    Used,
    Chosen(K),
    Close,
    Pass,
}

/// A `Panel` with a level per list, each shown from a description (`L` names a level, `K` a row).
pub(crate) struct Sheet<L, K> {
    panel: Panel,
    /// The top level first, as many as the panel has lists.
    levels: Vec<(L, Vec<Item<K>>)>,
}

impl<L, K: Clone + PartialEq> Sheet<L, K> {
    /// A closed panel at the `side` edge of the scene's root with an empty list for `level`.
    pub(crate) fn new(
        ui: &mut impl Stage,
        side: Side,
        width: f32,
        title: &str,
        closes_with: Option<Action>,
        level: L,
    ) -> Sheet<L, K> {
        let parent = ui.scene().root();
        let mut panel = Panel::new(ui, parent, side, width, title, closes_with);
        panel.set_overlay();
        panel.add_back(ui);
        Sheet {
            panel,
            levels: vec![(level, Vec::new())],
        }
    }

    pub(crate) fn panel(&self) -> &Panel {
        &self.panel
    }

    /// The level of the current list.
    pub(crate) fn level(&self) -> &L {
        &self.top().0
    }

    /// The items of the current list.
    pub(crate) fn items(&self) -> &[Item<K>] {
        &self.top().1
    }

    /// The key of the focused row or button.
    pub(crate) fn focused(&self) -> Option<&K> {
        self.key_at(self.panel.focus()?)
    }

    /// The key of the item at `at`; of a title with buttons, the focused button's.
    fn key_at(&self, at: usize) -> Option<&K> {
        match self.items().get(at)? {
            Item::Buttons(_, buttons) => Some(&buttons.get(self.panel.button_focus(at))?.0),
            item => item.key(),
        }
    }

    /// Shows `items` in the current list: changes rows in place where the items fit, else fills
    /// the list again with the focus on the same row, or near its place. True if it filled it again.
    pub(crate) fn show(&mut self, ui: &mut impl Stage, items: Vec<Item<K>>) -> bool {
        let shown = &self.top().1;
        if shown.len() == items.len() && shown.iter().zip(&items).all(|(a, b)| a.fits(b)) {
            let changed: Vec<(usize, Item<K>)> = shown
                .iter()
                .zip(&items)
                .enumerate()
                .filter(|(_, (a, b))| a != b)
                .map(|(at, (_, b))| (at, b.clone()))
                .collect();
            for (at, item) in changed {
                self.change(ui, at, item);
            }
            return false;
        }
        let focus = self.panel.focus();
        let key = self.focused().cloned();
        self.panel.clear(ui);
        for item in &items {
            self.add(ui, item);
        }
        let wanted = items
            .iter()
            .position(|item| key.is_some() && item.key() == key.as_ref())
            .or(focus)
            .unwrap_or(0);
        // The nearest item that can take the focus, below first.
        let nearest = (0..items.len())
            .filter(|&at| items[at].can_focus())
            .min_by_key(|&at| (at.abs_diff(wanted), at < wanted));
        if let Some(at) = nearest {
            self.panel.set_focus(ui, at);
        }
        self.levels.last_mut().expect("a sheet has a level").1 = items;
        true
    }

    /// Opens a sub-list for `level` with `items`.
    pub(crate) fn push(&mut self, ui: &mut impl Stage, level: L, title: &str, items: Vec<Item<K>>) {
        self.panel.push_list(ui, title);
        self.levels.push((level, Vec::new()));
        self.show(ui, items);
    }

    /// Goes back one level; false at the top level.
    pub(crate) fn pop(&mut self, ui: &mut impl Stage) -> bool {
        let popped = self.panel.pop_list(ui);
        self.levels.truncate(self.panel.depth());
        popped
    }

    /// Focuses the row of `key` in the current list.
    pub(crate) fn set_focus(&mut self, ui: &mut impl Stage, key: &K) {
        if let Some(at) = self.items().iter().position(|item| item.key() == Some(key)) {
            self.panel.set_focus(ui, at);
        }
    }

    pub(crate) fn act(&mut self, action: &Action, ui: &mut impl Stage) -> Event<K> {
        match self.panel.act(action, ui) {
            PanelEvent::Used => {
                self.levels.truncate(self.panel.depth());
                Event::Used
            }
            PanelEvent::Chosen(at) => {
                (self.key_at(at)).map_or(Event::Used, |key| Event::Chosen(key.clone()))
            }
            PanelEvent::Close => Event::Close,
            PanelEvent::Pass => Event::Pass,
        }
    }

    /// Shows texts whose textures became ready.
    pub(crate) fn update(&mut self, ui: &mut impl Stage) {
        self.panel.update(ui);
    }

    /// Accept with `accept`; Back closes at the top level and goes back below. On the Back button,
    /// Accept does what Back does.
    pub(crate) fn hints(&self, texts: &Texts, accept: Word) -> Vec<Hint> {
        let back = if self.levels.len() > 1 {
            Word::Back
        } else {
            Word::Close
        };
        let accept = match self.panel.back_focused() {
            true => back,
            false => accept,
        };
        vec![
            Hint {
                action: Action::Accept,
                label: texts.get(accept),
            },
            Hint {
                action: Action::Back,
                label: texts.get(back),
            },
        ]
    }

    /// Nudges the row of `key` in the current list: it can't do anything now.
    pub(crate) fn nudge(&mut self, ui: &mut impl Stage, key: &K) {
        if let Some(at) = self.items().iter().position(|item| item.key() == Some(key)) {
            self.panel.row(at).nudge(ui);
        }
    }

    /// The groups of the rooms of the current list in order, and their width, for the owner to fill.
    pub(crate) fn spaces(&self) -> (Vec<NodeId>, f32) {
        let rooms = (self.items().iter().enumerate())
            .filter(|(_, item)| matches!(item, Item::Space(_)))
            .map(|(at, _)| self.panel.space(at))
            .collect();
        (rooms, self.panel.content_width())
    }

    fn top(&self) -> &(L, Vec<Item<K>>) {
        self.levels.last().expect("a sheet has a level")
    }

    fn add(&mut self, ui: &mut impl Stage, item: &Item<K>) {
        match item {
            Item::Heading(text, aside) => {
                self.panel.add_heading(ui, text, aside);
            }
            Item::Row(line) => {
                let at = self.panel.add_row(ui, &line.text);
                let row = self.panel.row(at);
                if line.icon.is_some() {
                    row.set_icon(ui, line.icon);
                }
                if !line.value.is_empty() {
                    row.set_value(ui, &line.value, line.accent);
                }
                if line.ink.is_some() {
                    row.set_value_ink(ui.scene(), line.ink);
                }
                if line.faint {
                    row.set_faint(ui.scene(), true);
                }
                if line.tick.is_some() {
                    row.set_tick(ui, line.tick);
                }
                if line.more {
                    row.set_more(ui, true);
                }
                if line.current {
                    row.set_current(ui, true);
                }
                if !line.enabled {
                    row.set_enabled(ui.scene(), false);
                }
                if !line.lines.is_empty() {
                    self.panel.set_row_lines(ui, at, &line.lines);
                }
            }
            Item::Switch(_, texts, on) => {
                self.panel.add_switch(ui, *texts, *on);
            }
            Item::Divider => {
                self.panel.add_divider(ui);
            }
            Item::Note(text) => {
                self.panel.add_note(ui, text);
            }
            Item::Alert(text) => {
                let at = self.panel.add_note(ui, text);
                self.panel.set_note_colour(ui.scene(), at, theme::ERROR);
            }
            Item::Space(height) => {
                self.panel.add_space(ui, *height);
            }
            Item::Buttons(title, buttons) => {
                let texts: Vec<&str> = buttons.iter().map(|(_, text)| text.as_str()).collect();
                self.panel.add_buttons(ui, title, &texts);
            }
        }
    }

    /// Changes the item at `at` to `item`, which fits it.
    fn change(&mut self, ui: &mut impl Stage, at: usize, item: Item<K>) {
        let old = &self.levels.last().expect("a sheet has a level").1[at];
        match (old, &item) {
            (Item::Row(old), Item::Row(new)) => {
                let (old, row) = (old.clone(), self.panel.row(at));
                if old.text != new.text {
                    row.set_text(ui, &new.text);
                }
                if old.icon != new.icon {
                    row.set_icon(ui, new.icon);
                }
                if (&old.value, old.accent) != (&new.value, new.accent) {
                    row.set_value(ui, &new.value, new.accent);
                }
                if old.ink != new.ink {
                    row.set_value_ink(ui.scene(), new.ink);
                }
                if old.faint != new.faint {
                    row.set_faint(ui.scene(), new.faint);
                }
                if old.tick != new.tick {
                    row.set_tick(ui, new.tick);
                }
                if old.more != new.more {
                    row.set_more(ui, new.more);
                }
                if old.current != new.current {
                    row.set_current(ui, new.current);
                }
                if old.lines != new.lines {
                    self.panel.set_row_lines(ui, at, &new.lines);
                }
            }
            (Item::Switch(..), Item::Switch(_, _, on)) => self.panel.switch(at).set_on(ui, *on),
            (Item::Buttons(..), Item::Buttons(title, buttons)) => {
                let texts: Vec<&str> = buttons.iter().map(|(_, text)| text.as_str()).collect();
                self.panel.buttons(at).set_texts(ui, title, &texts);
            }
            _ => {}
        }
        self.levels.last_mut().expect("a sheet has a level").1[at] = item;
    }
}

#[cfg(test)]
impl<L, K: Clone + PartialEq> Sheet<L, K> {
    /// The rows of the current list: text, value and whether it is enabled.
    /// A title with buttons gives its title, which can't be chosen, then each button.
    pub(crate) fn lines(&self) -> Vec<(String, String, bool)> {
        (self.items().iter())
            .flat_map(|item| match item {
                Item::Row(line) => vec![(line.text.clone(), line.value.clone(), line.enabled)],
                Item::Buttons(title, buttons) => {
                    let buttons = buttons
                        .iter()
                        .map(|(_, text)| (text.clone(), String::new(), true));
                    [(title.clone(), String::new(), false)]
                        .into_iter()
                        .chain(buttons)
                        .collect()
                }
                _ => Vec::new(),
            })
            .collect()
    }

    /// The lines under the row with this text.
    pub(crate) fn lines_of(&self, text: &str) -> Vec<String> {
        (self.items().iter())
            .find_map(|item| match item {
                Item::Row(line) if line.text == text => {
                    Some(line.lines.iter().map(|(text, _)| text.clone()).collect())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("a row {text} in {:?}", self.lines()))
    }

    /// The sentences of the current list.
    #[cfg(test)]
    pub(crate) fn notes(&self) -> Vec<String> {
        (self.items().iter())
            .filter_map(|item| match item {
                Item::Note(text) | Item::Alert(text) => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    /// Focuses the row or button with this text.
    pub(crate) fn focus_text(&mut self, ui: &mut impl Stage, text: &str) {
        let shown = |item: &Item<K>| match item {
            Item::Row(line) => line.text.trim_start_matches('\u{2007}') == text,
            Item::Buttons(_, buttons) => buttons.iter().any(|(_, button)| button == text),
            _ => false,
        };
        let at = (self.items().iter())
            .position(shown)
            .unwrap_or_else(|| panic!("a row {text} in {:?}", self.lines()));
        self.panel.set_focus(ui, at);
        let button = match &self.items()[at] {
            Item::Buttons(_, buttons) => buttons.iter().position(|(_, button)| button == text),
            _ => None,
        };
        if let Some(button) = button {
            self.panel.buttons(at).set_current(ui, button);
        }
    }
}

#[cfg(test)]
mod tests;
