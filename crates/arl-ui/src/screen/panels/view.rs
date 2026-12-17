//! `ViewPanel` (`ux.md` 2.3, `view-panel.svg`, `view-sources.svg`): the trees to browse by, the order,
//! the index as a list, the switch, the source ticks and the filters. Changes apply at once; sub-lists
//! slide in, B goes back one level, then closes.

use std::rc::Rc;

use arl_core::App;
use arl_model::{
    Browser, CategoryName, FacetValue, Filter, FilterId, FilterValue, Format, SortOrder, Source,
    SourceId, SourceKind, SourceState, TreeId, Year,
};
use arl_observable::{List, Observable, ObservableVec, Subscriptions};

use super::{Event, Item, Line, Sheet};
use crate::bind::Watch;
use crate::screen::first_start::FirstStart;
use crate::screen::library::Captions;
use crate::screen::{Hint, Overlay, Transition};
use crate::texts::{Texts, Word};
use crate::texture::Icon;
use crate::widget::index_bar::{IndexBar, JumpRequest};
use crate::widget::panel::Side;
use crate::widget::states::StateWords;
use crate::{Action, NodeId, Ui};

/// What the View panel filters by: the source ticks and the browser's filters.
pub struct Filtering {
    browser: Rc<Browser>,
    sources: Rc<ObservableVec<Rc<Source>>>,
}

impl Filtering {
    pub fn new(app: &App) -> Filtering {
        Filtering {
            browser: app.browser().clone(),
            sources: app.library().sources().clone(),
        }
    }

    /// The filters with ticked values, and the sources as one while any is unticked; the number on
    /// the View button.
    pub fn active(&self) -> u32 {
        let unticked = self
            .sources
            .snapshot()
            .iter()
            .any(|source| !source.ticked());
        self.browser.active_filters().get() + u32::from(unticked)
    }

    /// Unticks every value of the filters and ticks every source.
    pub fn reset(&self) {
        if let Some(filters) = self.browser.made_filters() {
            filters.reset();
        }
        for source in self.sources.snapshot() {
            source.set_ticked(true);
        }
    }

    /// Marks `watch` whenever `active` may change, as long as `subscriptions` live.
    pub fn watch(&self, watch: &Watch, subscriptions: &mut Subscriptions) {
        subscriptions.add(watch.on(self.browser.active_filters().changed()));
        // Tracking: also the sources' ticks.
        subscriptions.add(watch.on(self.sources.changed()));
    }
}

/// The View panel; right, 600 wide.
pub struct ViewPanel {
    app: Rc<App>,
    browser: Rc<Browser>,
    texts: Texts,
    captions: Captions,
    /// The scan state of the sources and what the sticks are prepared for.
    states: StateWords,
    filtering: Filtering,
    /// Where "Jump to…" asks the library to jump.
    jump: JumpRequest,
    /// Opened from the top bar's Browse by: the trees with a tab, which its list leaves out.
    tabs: Option<Vec<TreeId>>,
    sheet: Sheet<Level, Key>,
    changed: Watch,
    _subscriptions: Subscriptions,
    /// Of what only some lists show: the sections of the view, the counts of the values shown.
    shown: Subscriptions,
}

/// A list of the panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Level {
    Top,
    /// The trees to browse by.
    Trees,
    Sort,
    Jump,
    Sources,
    Filter(FilterId),
    More,
    /// The years to pick "From" or "To".
    Years(End),
}

/// An end of the year range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    From,
    To,
}

/// What a row stands for.
#[derive(Clone, Debug, PartialEq)]
enum Key {
    BrowseBy,
    Tree(TreeId),
    Online,
    Sort,
    Jump,
    Sources,
    Filter(FilterId),
    More,
    Reset,
    Order(SortOrder),
    /// A section of the view's index.
    Section(usize),
    Source(SourceId),
    Value(FilterId, FacetValue),
    End(End),
    /// A year to start or end the range; none for any.
    Year(Option<Year>),
}

impl ViewPanel {
    pub const WIDTH: f32 = 600.0;
    /// The filters with rows of their own at the top level; the others are under "More filters".
    const MAIN: [FilterId; 6] = [
        FilterId::Genre,
        FilterId::Year,
        FilterId::Players,
        FilterId::Model,
        FilterId::Controls,
        FilterId::Rating,
    ];
    const MORE: [FilterId; 6] = [
        FilterId::Format,
        FilterId::Language,
        FilterId::Kind,
        FilterId::Favourite,
        FilterId::NeverPlayed,
        FilterId::Manual,
    ];

    /// A closed View panel; `jump` gets the section chosen in "Jump to…".
    pub fn new(ui: &mut Ui, jump: JumpRequest) -> ViewPanel {
        Self::open_at(ui, jump, None)
    }

    /// A closed View panel with the list of trees as its only level, without the trees of `tabs`:
    /// what the top bar's Browse by opens.
    pub fn browse_by(ui: &mut Ui, jump: JumpRequest, tabs: Vec<TreeId>) -> ViewPanel {
        Self::open_at(ui, jump, Some(tabs))
    }

    fn open_at(ui: &mut Ui, jump: JumpRequest, tabs: Option<Vec<TreeId>>) -> ViewPanel {
        let app = ui.app().clone();
        let browser = app.browser().clone();
        let language = ui.texts().language();
        let texts = Texts::new(language);
        let (title, level) = match tabs {
            Some(_) => (texts.get(Word::BrowseBy), Level::Trees),
            None => (texts.get(Word::View), Level::Top),
        };
        let sheet = Sheet::new(
            ui,
            Side::Right,
            Self::WIDTH,
            title,
            Some(Action::View),
            level,
        );
        let filtering = Filtering::new(&app);
        let changed = Watch::new(ui.frames());
        let mut subscriptions = Subscriptions::default();
        filtering.watch(&changed, &mut subscriptions);
        let visibility = browser.visibility();
        subscriptions.add(changed.on(visibility.show_online().changed()));
        subscriptions.add(changed.on(visibility.changed()));
        subscriptions.add(changed.on(browser.sort().changed()));
        subscriptions.add(changed.on(browser.view().changed()));
        subscriptions.add(changed.on(browser.trees().changed()));
        for filter in browser.filters().list().snapshot() {
            subscriptions.add(changed.on(filter.values().changed()));
        }
        let mut panel = ViewPanel {
            captions: Captions::new(language, app.library().sources()),
            states: StateWords::new(&app, language),
            app,
            browser,
            texts,
            filtering,
            jump,
            tabs,
            sheet,
            changed,
            _subscriptions: subscriptions,
            shown: Subscriptions::default(),
        };
        panel.refresh(ui);
        if level == Level::Trees {
            let current = Key::Tree(panel.current());
            panel.sheet.set_focus(ui, &current);
        }
        panel
    }

    /// The rows of the current list: text, value and whether it is enabled.
    #[cfg(test)]
    pub(crate) fn rows(&self) -> Vec<(String, String, bool)> {
        self.sheet.lines()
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

    /// Shows the current list as the model has it now, and watches what only it shows.
    fn refresh(&mut self, ui: &mut Ui) {
        let level = *self.sheet.level();
        let items = self.items(level);
        self.sheet.show(ui, items);
        self.shown = Subscriptions::default();
        let view = self.browser.view().get();
        self.shown.add(self.changed.on(view.sections().changed()));
        if level == Level::Trees {
            for tree in self.browser.trees().snapshot() {
                self.shown.add(self.changed.on(tree.count().changed()));
            }
        }
        let filters = match level {
            Level::Filter(id) => vec![id],
            Level::Years(_) => vec![FilterId::Year],
            Level::More => Self::MORE.to_vec(),
            Level::Top | Level::Trees | Level::Sort | Level::Jump | Level::Sources => Vec::new(),
        };
        for id in filters {
            for value in self.filter(id).values().snapshot() {
                self.shown.add(self.changed.on(value.changed()));
            }
        }
    }

    /// What the list of `level` shows.
    fn items(&self, level: Level) -> Vec<Item<Key>> {
        let texts = &self.texts;
        let word = |word| texts.get(word).to_string();
        match level {
            Level::Top => self.top(),
            Level::Trees => self.trees(),
            Level::Sort => {
                let sort = self.browser.sort().get();
                (SortOrder::all().iter())
                    .map(|&order| {
                        Line::new(Key::Order(order), self.order(order))
                            .current(order == sort)
                            .row()
                    })
                    .collect()
            }
            Level::Jump => {
                let sections = self.browser.view().get().sections().get();
                (sections.iter().enumerate())
                    .map(|(at, section)| {
                        Line::new(Key::Section(at), IndexBar::name(texts, section.label)).row()
                    })
                    .collect()
            }
            Level::Sources => self.sources(),
            Level::Filter(id) => self.values(id),
            Level::More => {
                let mut items = Vec::new();
                for id in Self::MORE {
                    let filter = self.filter(id);
                    let values = filter.values().snapshot();
                    match id {
                        FilterId::Favourite | FilterId::NeverPlayed | FilterId::Manual => {
                            items.extend(
                                (values.iter())
                                    .map(|value| self.tick(id, value, self.filter_name(id))),
                            );
                        }
                        _ if values.is_empty() => {}
                        _ => items.push(self.summary(&filter).row()),
                    }
                }
                items
            }
            Level::Years(end) => {
                let (from, to) = self.range();
                let chosen = match end {
                    End::From => from,
                    End::To => to,
                };
                let years = self.filter(FilterId::Year).values().snapshot();
                let any = Line::new(Key::Year(None), word(Word::Any)).current(chosen.is_none());
                std::iter::once(any.row())
                    .chain(years.iter().filter_map(|value| {
                        match value.value() {
                            FacetValue::Year(year) => Some(
                                Line::new(Key::Year(Some(*year)), year.0.to_string())
                                    .current(chosen == Some(*year))
                                    .row(),
                            ),
                            _ => None,
                        }
                    }))
                    .collect()
            }
        }
    }

    /// The top level: Arrange, Show and Filter, with only the rows that apply.
    fn top(&self) -> Vec<Item<Key>> {
        let texts = &self.texts;
        let word = |word| texts.get(word).to_string();
        let online = self.browser.visibility().show_online().get();
        let mut items = vec![
            Item::Heading(word(Word::Arrange), String::new()),
            Line::new(Key::BrowseBy, word(Word::BrowseBy))
                .value(self.captions.tree(self.current()), false)
                .more()
                .row(),
            Line::new(Key::Sort, word(Word::SortBy))
                .value(self.order(self.browser.sort().get()), false)
                .more()
                .row(),
        ];
        if !self.browser.view().get().sections().get().is_empty() {
            items.push(Line::new(Key::Jump, word(Word::JumpTo)).more().row());
        }
        items.extend([
            Item::Heading(word(Word::Show), String::new()),
            Item::Switch(
                Key::Online,
                [texts.get(Word::Local), texts.get(Word::LocalAndOnline)],
                online,
            ),
        ]);
        let sources = self.app.library().sources().snapshot();
        let ticked = sources.iter().filter(|source| source.ticked()).count();
        let all = ticked == sources.len();
        let value = match all {
            true => word(Word::All),
            false => texts.fill(
                Word::CountOf,
                &[&ticked.to_string(), &sources.len().to_string()],
            ),
        };
        items.push(
            Line::new(Key::Sources, word(Word::Sources))
                .value(value, !all)
                .more()
                .row(),
        );
        let active = self.filtering.active();
        let aside = match active {
            0 => String::new(),
            _ => texts.fill(Word::FiltersActiveShort, &[&active.to_string()]),
        };
        items.push(Item::Heading(word(Word::Filter), aside));
        for id in Self::MAIN {
            let filter = self.filter(id);
            if !filter.values().is_empty() {
                items.push(self.summary(&filter).row());
            }
        }
        let more: Vec<Rc<Filter>> = (Self::MORE.iter())
            .map(|&id| self.filter(id))
            .filter(|filter| !filter.values().is_empty())
            .collect();
        if !more.is_empty() {
            let ticked = (more.iter())
                .filter(|filter| {
                    filter
                        .values()
                        .snapshot()
                        .iter()
                        .any(|value| value.ticked())
                })
                .count();
            let value = match ticked {
                0 => String::new(),
                _ => texts.fill(Word::FiltersActiveShort, &[&ticked.to_string()]),
            };
            items.push(
                Line::new(Key::More, word(Word::MoreFilters))
                    .value(value, true)
                    .more()
                    .row(),
            );
        }
        if active > 0 {
            items.push(Item::Divider);
            items.push(Line::new(Key::Reset, word(Word::ResetAllFilters)).row());
        }
        items
    }

    /// The tree the grid shows.
    fn current(&self) -> TreeId {
        match self.browser.path().first().map(|root| root.name()) {
            Some(CategoryName::Tree(tree)) => tree,
            _ => TreeId::All,
        }
    }

    /// The trees with visible games in three groups: the lists of games, the trees of categories,
    /// apps and demos; the first and last group with their counts. From the top bar's Browse by,
    /// the trees without a tab.
    fn trees(&self) -> Vec<Item<Key>> {
        let current = self.current();
        let tabs = self.tabs.as_deref().unwrap_or_default();
        let trees: Vec<_> = (self.browser.trees().snapshot().into_iter())
            .filter(|tree| !tabs.contains(&tree.id()))
            .collect();
        let group = |tree: TreeId| match tree {
            _ if tree.is_flat() => 0,
            TreeId::AppsAndDemos => 2,
            _ => 1,
        };
        let mut items = Vec::new();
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
            let mut line = Line::new(Key::Tree(id), self.captions.tree(id))
                .icon(icon)
                .current(id == current);
            if group(id) != 1 {
                line = line.value(self.captions.number(tree.count().get()), false);
            }
            items.push(line.row());
        }
        if items.is_empty() {
            items.push(Item::Note(self.texts.get(Word::NoGamesYet).into()));
        }
        items
    }

    /// The sources, local ones first, each with a tick and its count or state.
    fn sources(&self) -> Vec<Item<Key>> {
        let texts = &self.texts;
        let online = self.browser.visibility().show_online().get();
        let sources = self.app.library().sources().snapshot();
        let line = |source: &Rc<Source>| {
            let name = match source.kind() {
                SourceKind::Device => texts.source(source),
                SourceKind::Stick => texts.fill(Word::UsbNamed, &[&source.name()]),
                SourceKind::Online => source.name().to_string(),
            };
            let line = Line::new(Key::Source(source.id().clone()), name).tick(source.ticked());
            // A local source's scan state in short form takes the place of its count (`ux.md` 2.14);
            // a stick says on a second line what it is prepared for.
            match (source.kind(), source.state()) {
                (_, SourceState::Offline) => line.value(texts.get(Word::OfflineState), false),
                (_, SourceState::Failed(_)) => line.value(texts.get(Word::ErrorState), false),
                (SourceKind::Online, SourceState::Scanning { .. }) => {
                    line.value(texts.get(Word::ScanningState), false)
                }
                (SourceKind::Online, _) => {
                    line.value(self.captions.number(source.game_count()), false)
                }
                (kind, _) => {
                    let (scan, ink) = self.states.scan(source, false);
                    let line = line.value(scan, false).ink(ink);
                    match kind {
                        SourceKind::Stick => {
                            let (prepared, colour) = self.states.prepared(source, false);
                            line.line(prepared, colour)
                        }
                        _ => line,
                    }
                }
            }
        };
        let (remote, local): (Vec<&Rc<Source>>, Vec<&Rc<Source>>) = sources
            .iter()
            .partition(|source| *source.kind() == SourceKind::Online);
        let mut items = vec![Item::Heading(
            texts.get(Word::DrivesHeading).into(),
            String::new(),
        )];
        items.extend(local.into_iter().map(|source| line(source).row()));
        if !remote.is_empty() {
            items.push(Item::Heading(
                texts.get(Word::Online).into(),
                texts.get(Word::ShownWithOnline).into(),
            ));
            items.extend(
                remote
                    .into_iter()
                    .map(|source| line(source).enabled(online).row()),
            );
        }
        items.push(Item::Note(texts.get(Word::UntickedSources).into()));
        items
    }

    /// The values of one filter as tick rows with the number of games each leaves; the year filter
    /// has its decades and the range.
    fn values(&self, id: FilterId) -> Vec<Item<Key>> {
        // Sub-genres are indented by figure spaces, which the layout keeps.
        const INDENT: &str = "\u{2007}\u{2007}";
        let values = self.filter(id).values().snapshot();
        let mut items: Vec<Item<Key>> = values
            .iter()
            .filter(|value| id != FilterId::Year || matches!(value.value(), FacetValue::Decade(_)))
            .map(|value| {
                let mut name = self.value_name(value.value());
                if let FacetValue::Genre(genre) = value.value() {
                    name.insert_str(0, &INDENT.repeat(genre.0.matches('/').count()));
                }
                self.tick(id, value, name)
            })
            .collect();
        if id == FilterId::Year {
            let texts = &self.texts;
            let (from, to) = self.range();
            items.push(Item::Divider);
            for (end, word, year) in [(End::From, Word::From, from), (End::To, Word::To, to)] {
                let value = year.map_or_else(|| texts.get(Word::Any).into(), |y| y.0.to_string());
                let line = Line::new(Key::End(end), texts.get(word)).value(value, year.is_some());
                items.push(line.more().row());
            }
        }
        items
    }

    /// A tick row of a filter value with the number of games it leaves.
    fn tick(&self, id: FilterId, value: &FilterValue, name: String) -> Item<Key> {
        Line::new(Key::Value(id, value.value().clone()), name)
            .tick(value.ticked())
            .value(self.captions.number(value.count()), false)
            .row()
    }

    /// The row of a filter at the top level: its name and what is ticked ("Any", "Joystick",
    /// "1989–1992", "Shooter +2").
    fn summary(&self, filter: &Filter) -> Line<Key> {
        let texts = &self.texts;
        let id = filter.id();
        let mut names: Vec<String> = (filter.values().snapshot().iter())
            .filter(|value| value.ticked() && !matches!(value.value(), FacetValue::Year(_)))
            .map(|value| self.value_name(value.value()))
            .collect();
        if id == FilterId::Year
            && let (Some(from), Some(to)) = self.range()
        {
            names.push(match from == to {
                true => from.0.to_string(),
                false => texts.fill(Word::YearRange, &[&from.0.to_string(), &to.0.to_string()]),
            });
        }
        let value = match names.as_slice() {
            [] => texts.get(Word::Any).to_string(),
            [only] => only.clone(),
            [first, rest @ ..] => texts.fill(Word::AndMore, &[first, &rest.len().to_string()]),
        };
        Line::new(Key::Filter(id), self.filter_name(id))
            .value(value, !names.is_empty())
            .more()
    }

    fn filter(&self, id: FilterId) -> Rc<Filter> {
        (self.browser.filters().list().snapshot().into_iter())
            .find(|filter| filter.id() == id)
            .expect("the browser has every filter")
    }

    /// The first and last ticked year of the year filter.
    fn range(&self) -> (Option<Year>, Option<Year>) {
        let years: Vec<Year> = (self.filter(FilterId::Year).values().snapshot().iter())
            .filter(|value| value.ticked())
            .filter_map(|value| match value.value() {
                FacetValue::Year(year) => Some(*year),
                _ => None,
            })
            .collect();
        (years.iter().min().copied(), years.iter().max().copied())
    }

    /// Sets one end of the year range: ticks the years from "From" to "To" (an open end reaches the
    /// first or last year with games), next to the ticked decades.
    fn set_range(&self, end: End, year: Option<Year>) {
        let filter = self.filter(FilterId::Year);
        let values = filter.values().snapshot();
        let (mut from, mut to) = self.range();
        match end {
            End::From => from = year,
            End::To => to = year,
        }
        if let (Some(a), Some(b)) = (from, to)
            && a > b
        {
            (from, to) = (year, year);
        }
        let years: Vec<Year> = (values.iter())
            .filter_map(|value| match value.value() {
                FacetValue::Year(year) => Some(*year),
                _ => None,
            })
            .collect();
        let mut ticked: Vec<FacetValue> = (values.iter())
            .filter(|value| value.ticked() && matches!(value.value(), FacetValue::Decade(_)))
            .map(|value| value.value().clone())
            .collect();
        if let (Some(first), Some(last)) = (years.iter().min(), years.iter().max())
            && (from, to) != (None, None)
        {
            let (from, to) = (from.unwrap_or(*first), to.unwrap_or(*last));
            ticked.extend((from.0..=to.0).map(|year| FacetValue::Year(Year(year))));
        }
        self.browser.filters().set_ticked(FilterId::Year, &ticked);
    }

    /// Does what a chosen row stands for.
    fn choose(&mut self, ui: &mut Ui, key: Key) -> Transition {
        let browser = &self.browser;
        match key {
            Key::BrowseBy => self.open(ui, Level::Trees, Word::BrowseBy),
            Key::Tree(tree) => {
                browser.open(tree);
                return Transition::Close;
            }
            Key::Online => {
                let online = browser.visibility().show_online();
                match online.get() {
                    true => online.set(false),
                    false => FirstStart::show_online(&self.app),
                }
            }
            Key::Sort => self.open(ui, Level::Sort, Word::SortBy),
            Key::Jump => self.open(ui, Level::Jump, Word::JumpTo),
            Key::Sources => self.open(ui, Level::Sources, Word::Sources),
            Key::Filter(id) => self.open(ui, Level::Filter(id), self.filter_word(id)),
            Key::More => self.open(ui, Level::More, Word::MoreFilters),
            Key::Reset => self.filtering.reset(),
            Key::Order(order) => {
                browser.set_sort(order);
                self.sheet.pop(ui);
            }
            Key::Section(at) => {
                self.jump.set(at);
                return Transition::Close;
            }
            Key::Source(id) => {
                let sources = self.app.library().sources().snapshot();
                if let Some(source) = sources.iter().find(|source| *source.id() == id) {
                    source.set_ticked(!source.ticked());
                }
            }
            Key::Value(id, value) => {
                let values = self.filter(id).values().snapshot();
                if let Some(item) = values.iter().find(|item| *item.value() == value) {
                    item.set_ticked(!item.ticked());
                }
            }
            Key::End(end) => {
                let word = match end {
                    End::From => Word::From,
                    End::To => Word::To,
                };
                self.open(ui, Level::Years(end), word);
            }
            Key::Year(year) => {
                if let Level::Years(end) = *self.sheet.level() {
                    self.set_range(end, year);
                }
                self.sheet.pop(ui);
            }
        }
        Transition::Stay
    }

    /// Opens the sub-list of `level` with the focus on its current row, if it has one.
    fn open(&mut self, ui: &mut Ui, level: Level, title: Word) {
        let items = self.items(level);
        let current = items.iter().find_map(|item| match item {
            Item::Row(line) if line.current => Some(line.key.clone()),
            _ => None,
        });
        self.sheet.push(ui, level, self.texts.get(title), items);
        if let Some(key) = current {
            self.sheet.set_focus(ui, &key);
        }
    }

    fn order(&self, order: SortOrder) -> String {
        self.texts
            .get(match order {
                SortOrder::TitleAz => Word::TitleAz,
                SortOrder::TitleZa => Word::TitleZa,
                SortOrder::YearOldest => Word::YearOldest,
                SortOrder::YearNewest => Word::YearNewest,
                SortOrder::BestRated => Word::BestRated,
                SortOrder::RecentlyAdded => Word::RecentlyAdded,
                SortOrder::RecentlyPlayed => Word::RecentlyPlayed,
                SortOrder::MostPlayed => Word::MostPlayed,
            })
            .into()
    }

    fn filter_word(&self, id: FilterId) -> Word {
        match id {
            FilterId::Genre => Word::Genre,
            FilterId::Year => Word::Year,
            FilterId::Players => Word::Players,
            FilterId::Model => Word::AmigaModel,
            FilterId::Controls => Word::Controls,
            FilterId::Rating => Word::Rating,
            FilterId::Format => Word::Format,
            FilterId::Language => Word::Language,
            FilterId::Kind => Word::Kind,
            FilterId::Favourite => Word::FavouritesOnly,
            FilterId::NeverPlayed => Word::NeverPlayed,
            FilterId::Manual => Word::HasManual,
        }
    }

    fn filter_name(&self, id: FilterId) -> String {
        self.texts.get(self.filter_word(id)).into()
    }

    /// The words for a value of a filter.
    fn value_name(&self, value: &FacetValue) -> String {
        let texts = &self.texts;
        let name = match value {
            FacetValue::Genre(genre) => return self.captions.genre(genre),
            FacetValue::Decade(year) => CategoryName::Decade(*year),
            FacetValue::Year(year) => CategoryName::Year(*year),
            FacetValue::Players(players) => CategoryName::Players(*players),
            FacetValue::Model(model) => CategoryName::Model(*model),
            FacetValue::Control(control) => CategoryName::Control(*control),
            FacetValue::Language(language) => CategoryName::Language(*language),
            FacetValue::Kind(kind) => CategoryName::Kind(*kind),
            FacetValue::Stars(stars) => {
                return texts.fill(Word::StarsAtLeast, &[&stars.to_string()]);
            }
            FacetValue::Format(format) => {
                return texts
                    .get(match format {
                        Format::Whdload => Word::Whdload,
                        Format::Floppy => Word::FormatFloppy,
                        Format::Cd => Word::Cd,
                        Format::HardFile => Word::FormatHardFile,
                    })
                    .into();
            }
            FacetValue::Yes => return String::new(),
        };
        self.captions.name(name)
    }
}

impl Overlay for ViewPanel {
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
        let accept = match self.sheet.level() {
            Level::Top => Word::Change,
            Level::Sources | Level::Filter(_) | Level::More => Word::Tick,
            Level::Trees | Level::Sort | Level::Jump | Level::Years(_) => Word::Choose,
        };
        self.sheet.hints(&self.texts, accept)
    }
}
