use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use arl_observable::{
    List, Notifier, Observable, ObservableVec, Prop, Subscriptions, Turn, TurnKey, Value,
    observable,
};
use serde::{Deserialize, Serialize};

use crate::{
    ControlsFacet, Facet, FacetValue, FavouriteFacet, FormatFacet, Game, GameChange, GameId,
    GenreFacet, KindFacet, LanguageFacet, Library, ManualFacet, ModelFacet, NeverPlayedFacet,
    PlayersFacet, RatingFacet, Visibility, YearFacet,
};

/// One filter row of the View panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FilterId {
    Genre,
    Year,
    Players,
    Model,
    Controls,
    Rating,
    Format,
    Language,
    Kind,
    Favourite,
    NeverPlayed,
    Manual,
}

impl FilterId {
    /// All filters in the order of the View panel.
    pub fn all() -> &'static [FilterId] {
        &[
            FilterId::Genre,
            FilterId::Year,
            FilterId::Players,
            FilterId::Model,
            FilterId::Controls,
            FilterId::Rating,
            FilterId::Format,
            FilterId::Language,
            FilterId::Kind,
            FilterId::Favourite,
            FilterId::NeverPlayed,
            FilterId::Manual,
        ]
    }

    /// The filter's bit in a set of filters.
    fn bit(self) -> u16 {
        1 << self as u16
    }
}

/// All filters of the View panel; ticked values within a filter are alternatives, filters combine.
///
/// Each value counts the games that have it among those that switch, source ticks and the other
/// filters leave. The counts follow the games step by step (the browser passes their changes on)
/// and are published once per turn, together with the list of values: those with games to count
/// and the ticked ones.
pub struct Filters {
    /// In the order of `FilterId::all`.
    filters: Vec<Rc<Filter>>,
    list: Rc<ObservableVec<Rc<Filter>>>,
    active_count: Value<u32>,
    visibility: Rc<Visibility>,
    /// Switch and source ticks without the filters: the games the counts include.
    reach: Rc<Visibility>,
    tallies: RefCell<HashMap<GameId, Tally>>,
    turn: Rc<Turn>,
    subscriptions: RefCell<Subscriptions>,
    this: Weak<Filters>,
}

/// What one game adds to the counts.
#[derive(PartialEq)]
struct Tally {
    game: Rc<Game>,
    /// Shown by switch and source ticks.
    reach: bool,
    /// The filters it does not pass, one bit each.
    fails: u16,
    /// Its values: the filter and the place in the filter's slots.
    values: Box<[(FilterId, u32)]>,
}

impl Filters {
    /// The filters of the browser's `Visibility`, to which they pass their test.
    pub(crate) fn new(
        library: &Rc<Library>,
        visibility: &Rc<Visibility>,
        turn: &Rc<Turn>,
    ) -> Rc<Filters> {
        let filters: Vec<Rc<Filter>> = FilterId::all().iter().map(|&id| Filter::new(id)).collect();
        let list = ObservableVec::new();
        list.replace_all(filters.clone());
        let this = Rc::new_cyclic(|this| Filters {
            filters,
            list,
            active_count: Value::new(0),
            visibility: visibility.clone(),
            reach: Visibility::new(library.sources()),
            tallies: RefCell::new(HashMap::new()),
            turn: turn.clone(),
            subscriptions: RefCell::new(Subscriptions::default()),
            this: this.clone(),
        });
        let mut subscriptions = this.subscriptions.borrow_mut();
        subscriptions.add(visibility.show_online().observe({
            let reach = Rc::downgrade(&this.reach);
            move |on| {
                if let Some(reach) = reach.upgrade() {
                    reach.show_online().set(*on);
                }
            }
        }));
        subscriptions.add(
            this.reach
                .changed()
                .subscribe_weak(&this, |filters, _| filters.defer(0, Filters::refresh)),
        );
        drop(subscriptions);
        for game in library.games().snapshot() {
            this.update(&game, None);
        }
        this.publish();
        this
    }

    pub fn list(&self) -> Rc<dyn List<Rc<Filter>>> {
        self.list.clone()
    }

    /// The number of filters with a ticked value.
    pub fn active_count(&self) -> &Value<u32> {
        &self.active_count
    }

    /// Unticks every value.
    pub fn reset(&self) {
        for &id in FilterId::all() {
            self.set_ticked(id, &[]);
        }
    }

    /// The ticked values of each filter that has some, for the session.
    pub fn ticked(&self) -> Vec<(FilterId, Vec<FacetValue>)> {
        self.filters
            .iter()
            .map(|filter| (filter.id, filter.ticked.borrow().clone()))
            .filter(|(_, ticked)| !ticked.is_empty())
            .collect()
    }

    /// Replaces the ticked values of one filter. A value that no game has yet is listed while it
    /// is ticked, so a stored state can be restored before the games are loaded.
    pub fn set_ticked(&self, id: FilterId, values: &[FacetValue]) {
        let filter = &self.filters[id as usize];
        for value in values {
            self.slot(filter, value);
        }
        let items: Vec<Rc<FilterValue>> = filter
            .slots
            .borrow()
            .iter()
            .map(|slot| slot.value.clone())
            .collect();
        for item in items {
            item.set_ticked(values.contains(item.value()));
        }
    }

    /// Counts a game of the library again, or for the first time; `None`: the game is new or its
    /// copies changed.
    pub(crate) fn update(&self, game: &Rc<Game>, change: Option<&GameChange>) {
        if change.is_some_and(|change| {
            !self
                .filters
                .iter()
                .any(|filter| filter.facet.affected_by(change))
        }) {
            return;
        }
        let tally = self.tally(game);
        let old = self.tallies.borrow_mut().remove(game.id());
        if old.as_ref() != Some(&tally) {
            if let Some(old) = &old {
                self.count(old, false);
            }
            self.count(&tally, true);
        }
        self.tallies.borrow_mut().insert(*game.id(), tally);
    }

    /// Takes away a game that left the library.
    pub(crate) fn remove(&self, game: &Game) {
        let old = self.tallies.borrow_mut().remove(game.id());
        if let Some(old) = old {
            self.count(&old, false);
        }
    }

    fn tally(&self, game: &Rc<Game>) -> Tally {
        let mut values = Vec::new();
        for filter in &self.filters {
            for value in filter.facet.values(game) {
                let value = (filter.id, self.slot(filter, &value));
                if !values.contains(&value) {
                    values.push(value);
                }
            }
        }
        Tally {
            game: game.clone(),
            reach: self.reach.allows(game),
            fails: self.fails(&values),
            values: values.into(),
        }
    }

    /// The place of a value in the filter's slots; made when first needed.
    fn slot(&self, filter: &Filter, value: &FacetValue) -> u32 {
        if let Some(&at) = filter.index.borrow().get(value) {
            return at;
        }
        let item = FilterValue::new(value.clone());
        item.changed().attach({
            let (filters, id, item) = (self.this.clone(), filter.id, Rc::downgrade(&item));
            move |change| {
                if let (FilterValueChange::Ticked, Some(filters), Some(item)) =
                    (change, filters.upgrade(), item.upgrade())
                {
                    filters.follow_tick(id, &item);
                }
            }
        });
        let mut slots = filter.slots.borrow_mut();
        let at = slots.len() as u32;
        slots.push(Slot {
            value: item,
            count: Cell::new(0),
            listed: Cell::new(false),
        });
        filter.index.borrow_mut().insert(value.clone(), at);
        at
    }

    /// The filters that a game with these values does not pass, one bit each.
    fn fails(&self, values: &[(FilterId, u32)]) -> u16 {
        let mut fails = 0;
        for filter in &self.filters {
            let ticked = filter.ticked.borrow();
            if ticked.is_empty() {
                continue;
            }
            let slots = filter.slots.borrow();
            let passes = values.iter().any(|&(id, at)| {
                id == filter.id && ticked.contains(slots[at as usize].value.value())
            });
            if !passes {
                fails |= filter.id.bit();
            }
        }
        fails
    }

    /// Adds what a game adds to the counts, or takes it away: one to each of its values, if it
    /// passes switch, ticks and the filters other than the value's own.
    fn count(&self, tally: &Tally, add: bool) {
        if !tally.reach {
            return;
        }
        for &(id, at) in tally.values.iter() {
            if tally.fails & !id.bit() == 0 {
                let slots = self.filters[id as usize].slots.borrow();
                let count = &slots[at as usize].count;
                count.set(if add {
                    count.get() + 1
                } else {
                    count.get() - 1
                });
            }
        }
        self.defer(1, Filters::publish);
    }

    /// A value was ticked or unticked: gives `Visibility` the new test; the counts follow at the
    /// end of the turn.
    fn follow_tick(&self, id: FilterId, item: &FilterValue) {
        let filter = &self.filters[id as usize];
        {
            let mut ticked = filter.ticked.borrow_mut();
            ticked.retain(|value| value != item.value());
            if item.ticked() {
                ticked.push(item.value().clone());
            }
        }
        let tests: Vec<(Rc<Filter>, Vec<FacetValue>)> = self
            .filters
            .iter()
            .map(|filter| (filter.clone(), filter.ticked.borrow().clone()))
            .filter(|(_, ticked)| !ticked.is_empty())
            .collect();
        self.active_count.set(tests.len() as u32);
        self.visibility.set_filter(move |game| {
            tests
                .iter()
                .all(|(filter, ticked)| filter.facet.matches(game, ticked))
        });
        self.defer(0, Filters::refresh);
        self.defer(1, Filters::publish);
    }

    /// Tests every game against switch, ticks and filters again and counts the difference.
    fn refresh(&self) {
        let mut tallies = self.tallies.borrow_mut();
        for tally in tallies.values_mut() {
            let (reach, fails) = (self.reach.allows(&tally.game), self.fails(&tally.values));
            if (reach, fails) != (tally.reach, tally.fails) {
                self.count(tally, false);
                (tally.reach, tally.fails) = (reach, fails);
                self.count(tally, true);
            }
        }
    }

    /// Publishes the counts and lists the values with games and the ticked ones.
    fn publish(&self) {
        for filter in &self.filters {
            let len = filter.slots.borrow().len();
            for at in 0..len {
                let (item, count, listed) = {
                    let slots = filter.slots.borrow();
                    let slot = &slots[at];
                    (slot.value.clone(), slot.count.get(), slot.listed.get())
                };
                item.set_count(count);
                let wanted = count > 0 || item.ticked();
                if wanted == listed {
                    continue;
                }
                filter.slots.borrow()[at].listed.set(wanted);
                if wanted {
                    let place = filter.values.snapshot().partition_point(|other| {
                        filter.facet.order(other.value(), item.value()) != Ordering::Greater
                    });
                    filter.values.insert(place, item);
                } else {
                    filter.values.remove(&item);
                }
            }
        }
    }

    fn defer(&self, part: u32, work: fn(&Filters)) {
        let this = self.this.clone();
        self.turn.defer(TurnKey::new(self, part), move || {
            if let Some(filters) = this.upgrade() {
                work(&filters);
            }
        });
    }
}

/// One filter: its facet and its values.
pub struct Filter {
    id: FilterId,
    facet: Box<dyn Facet>,
    /// The values with games and the ticked ones, in the facet's order.
    values: Rc<ObservableVec<Rc<FilterValue>>>,
    /// Every value a game had or a state ticked; never removed, tallies point at them by place.
    slots: RefCell<Vec<Slot>>,
    /// The place of each value in `slots`.
    index: RefCell<HashMap<FacetValue, u32>>,
    ticked: RefCell<Vec<FacetValue>>,
}

/// A value with its count as counted now.
struct Slot {
    value: Rc<FilterValue>,
    count: Cell<u32>,
    /// True while it is in the filter's `values`.
    listed: Cell<bool>,
}

impl Filter {
    /// The filter of `id` with its facet (Factory).
    fn new(id: FilterId) -> Rc<Filter> {
        let facet: Box<dyn Facet> = match id {
            FilterId::Genre => Box::new(GenreFacet),
            FilterId::Year => Box::new(YearFacet),
            FilterId::Players => Box::new(PlayersFacet),
            FilterId::Model => Box::new(ModelFacet),
            FilterId::Controls => Box::new(ControlsFacet),
            FilterId::Rating => Box::new(RatingFacet),
            FilterId::Format => Box::new(FormatFacet),
            FilterId::Language => Box::new(LanguageFacet),
            FilterId::Kind => Box::new(KindFacet),
            FilterId::Favourite => Box::new(FavouriteFacet),
            FilterId::NeverPlayed => Box::new(NeverPlayedFacet),
            FilterId::Manual => Box::new(ManualFacet),
        };
        Rc::new(Filter {
            id,
            facet,
            values: ObservableVec::new(),
            slots: RefCell::new(Vec::new()),
            index: RefCell::new(HashMap::new()),
            ticked: RefCell::new(Vec::new()),
        })
    }

    pub fn id(&self) -> FilterId {
        self.id
    }

    /// The values with games and the ticked ones, in order. The year filter lists each decade
    /// followed by its years; the years are for the "From" / "To" rows.
    pub fn values(&self) -> Rc<dyn List<Rc<FilterValue>>> {
        self.values.clone()
    }
}

impl PartialEq for Filter {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

observable! {
    /// One value a filter offers.
    pub struct FilterValue: FilterValueChange {
        value: FacetValue,
        ticked / set_ticked: bool => Ticked,
        /// The games with this value that switch, source ticks and the other filters leave: as
        /// many as remain when it is the only ticked value of its filter.
        count / set_count: u32 => Count,
    }
}

impl FilterValue {
    pub fn new(value: FacetValue) -> Rc<FilterValue> {
        Rc::new(FilterValue {
            value,
            ticked: Prop::new(false),
            count: Prop::new(0),
            changed: Notifier::new(),
        })
    }
}

impl std::fmt::Debug for Filter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Filter").field(&self.id).finish()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Instant;

    use super::*;
    use crate::browse::browser::tests::{Generator, Random, add, library};
    use crate::library::tests::{online, stick};
    use crate::{Browser, BrowserState, GenreId, SourceId, Year};

    fn genre(id: &str) -> FacetValue {
        FacetValue::Genre(GenreId(id.into()))
    }

    /// The listed values of a filter with their counts.
    fn counts(filters: &Filters, id: FilterId) -> Vec<(FacetValue, u32)> {
        filters.filters[id as usize]
            .values()
            .snapshot()
            .iter()
            .map(|value| (value.value().clone(), value.count()))
            .collect()
    }

    fn count(filters: &Filters, id: FilterId, value: &FacetValue) -> Option<u32> {
        counts(filters, id)
            .into_iter()
            .find(|(other, _)| other == value)
            .map(|(_, count)| count)
    }

    fn tick(filters: &Filters, id: FilterId, value: &FacetValue, ticked: bool) {
        let values = filters.filters[id as usize].values().snapshot();
        let item = values.iter().find(|item| item.value() == value).unwrap();
        item.set_ticked(ticked);
    }

    /// Counts every value again from scratch and compares with the published counts and lists.
    fn assert_recounted(filters: &Filters, browser: &Browser, library: &Library) {
        let reach = Visibility::new(library.sources());
        reach
            .show_online()
            .set(browser.visibility().show_online().get());
        let games = library.games().snapshot();
        let ticked = filters.ticked();
        let passes = |game: &Game, except: Option<FilterId>| {
            ticked
                .iter()
                .filter(|(id, _)| Some(*id) != except)
                .all(|(id, values)| filters.filters[*id as usize].facet.matches(game, values))
        };
        for filter in &filters.filters {
            let mut expected: HashMap<FacetValue, u32> = HashMap::new();
            for game in games.iter().filter(|game| reach.allows(game)) {
                if passes(game, Some(filter.id)) {
                    let values: std::collections::HashSet<FacetValue> =
                        filter.facet.values(game).into_iter().collect();
                    for value in values {
                        *expected.entry(value).or_default() += 1;
                    }
                }
            }
            let own: Vec<FacetValue> = ticked
                .iter()
                .find(|(id, _)| *id == filter.id)
                .map_or_else(Vec::new, |(_, values)| values.clone());
            let mut listed: Vec<FacetValue> = expected.keys().cloned().collect();
            listed.extend(
                own.iter()
                    .filter(|value| !expected.contains_key(value))
                    .cloned(),
            );
            listed.sort_by(|a, b| filter.facet.order(a, b));
            let values = filter.values().snapshot();
            let shown: Vec<FacetValue> = values.iter().map(|value| value.value().clone()).collect();
            assert_eq!(shown, listed, "{:?}", filter.id);
            for value in &values {
                let wanted = expected.get(value.value()).copied().unwrap_or(0);
                assert_eq!(value.count(), wanted, "{:?}", value.value());
                assert_eq!(value.ticked(), own.contains(value.value()));
            }
        }
        assert_eq!(filters.active_count().get() as usize, ticked.len());
        for game in &games {
            assert_eq!(
                browser.visibility().allows(game),
                reach.allows(game) && passes(game, None),
                "{}",
                game.title()
            );
        }
    }

    #[test]
    fn or_within_a_filter_and_between_filters() {
        let (turn, library) = library();
        let edit = |id: &str, secondary: &[&str], year: u16| {
            let (id, year) = (GenreId(id.into()), Year(year));
            let secondary: Arc<[GenreId]> =
                secondary.iter().map(|id| GenreId((*id).into())).collect();
            move |row: &mut crate::GameRow| {
                row.genre = Some(id);
                row.genres = secondary;
                row.year = Some(year);
            }
        };
        add(
            &library,
            1,
            "Xenon",
            &[(1, stick(1), "Xenon.lha")],
            edit("shooter/shmup", &[], 1988),
        );
        add(
            &library,
            2,
            "Lemmings",
            &[(2, stick(1), "Lemmings.lha")],
            edit("puzzle", &[], 1991),
        );
        add(
            &library,
            3,
            "Zool",
            &[(3, stick(2), "Zool.lha")],
            edit("platform", &[], 1992),
        );
        add(
            &library,
            4,
            "Turrican",
            &[(4, SourceId::Device, "Turrican.lha")],
            edit("platform", &["shooter/run-and-gun"], 1990),
        );
        add(
            &library,
            5,
            "Agony",
            &[(5, online(), "Agony.lha")],
            edit("shooter/shmup/horizontal", &[], 1992),
        );
        let browser = Browser::new(&library, &turn);
        let filters = browser.filters().clone();
        let shown = || {
            turn.flush();
            let view = browser.view().get();
            let mut titles: Vec<String> = view
                .entries()
                .snapshot()
                .iter()
                .filter_map(|entry| entry.game().map(|game| game.title().to_string()))
                .collect();
            titles.sort();
            titles
        };
        assert_eq!(shown(), ["Lemmings", "Turrican", "Xenon", "Zool"]);
        assert_eq!(
            counts(&filters, FilterId::Genre),
            [
                (genre("platform"), 2),
                (genre("shooter"), 2),
                (genre("shooter/shmup"), 1),
                (genre("shooter/run-and-gun"), 1),
                (genre("puzzle"), 1),
            ],
            "nested, in the order of the tree; the online game is not counted"
        );

        tick(&filters, FilterId::Genre, &genre("shooter"), true);
        tick(&filters, FilterId::Genre, &genre("puzzle"), true);
        assert_eq!(
            shown(),
            ["Lemmings", "Turrican", "Xenon"],
            "or within a filter"
        );
        assert_eq!(filters.active_count().get(), 1);
        assert_eq!(
            count(&filters, FilterId::Genre, &genre("platform")),
            Some(2)
        );
        assert_eq!(
            count(&filters, FilterId::Year, &FacetValue::Year(Year(1992))),
            None,
            "Zool does not pass the genre filter"
        );
        assert_eq!(
            count(&filters, FilterId::Year, &FacetValue::Decade(1990)),
            Some(2)
        );

        tick(&filters, FilterId::Year, &FacetValue::Decade(1990), true);
        assert_eq!(shown(), ["Lemmings", "Turrican"], "and between filters");
        assert_eq!(filters.active_count().get(), 2);
        assert_eq!(count(&filters, FilterId::Genre, &genre("shooter")), Some(1));
        assert_eq!(
            count(&filters, FilterId::Genre, &genre("shooter/shmup")),
            None
        );
        assert_eq!(
            count(&filters, FilterId::Year, &FacetValue::Decade(1980)),
            Some(1)
        );
        assert_recounted(&filters, &browser, &library);

        browser.visibility().show_online().set(true);
        assert_eq!(shown(), ["Agony", "Lemmings", "Turrican"]);
        assert_eq!(count(&filters, FilterId::Genre, &genre("shooter")), Some(2));
        assert_recounted(&filters, &browser, &library);

        library.sources().snapshot()[1].set_ticked(false);
        assert_eq!(
            shown(),
            ["Agony", "Turrican"],
            "Lemmings is on an unticked stick"
        );
        assert_recounted(&filters, &browser, &library);

        assert_eq!(
            browser.state().filters,
            [
                (FilterId::Genre, vec![genre("shooter"), genre("puzzle")]),
                (FilterId::Year, vec![FacetValue::Decade(1990)])
            ]
        );
        filters.reset();
        assert_eq!(shown(), ["Agony", "Turrican", "Zool"]);
        assert_eq!(filters.active_count().get(), 0);
        assert!(filters.ticked().is_empty());
        assert_recounted(&filters, &browser, &library);
    }

    #[test]
    fn values_follow_the_games() {
        let (turn, library) = library();
        let browser = Browser::new(&library, &turn);
        browser.restore(&BrowserState {
            filters: vec![(FilterId::Genre, vec![genre("shooter")])],
            ..BrowserState::default()
        });
        let filters = browser.filters().clone();
        turn.flush();
        assert_eq!(
            counts(&filters, FilterId::Genre),
            [(genre("shooter"), 0)],
            "a restored value is listed before any game has it"
        );
        assert!(counts(&filters, FilterId::Kind).is_empty());

        let xenon = add(&library, 1, "Xenon", &[(1, stick(1), "Xenon.lha")], |row| {
            row.genre = Some(GenreId("shooter/shmup".into()));
            row.year = Some(Year(1988));
        });
        let zool = add(&library, 2, "Zool", &[(2, stick(1), "Zool.lha")], |_| {});
        turn.flush();
        assert_eq!(
            counts(&filters, FilterId::Genre),
            [
                (genre("shooter"), 1),
                (genre("shooter/shmup"), 1),
                (genre("unknown"), 1)
            ]
        );
        assert_eq!(
            counts(&filters, FilterId::Kind),
            [(FacetValue::Kind(crate::Kind::Game), 1)],
            "Zool does not pass the genre filter"
        );
        assert_eq!(browser.view().get().game_count().get(), 1);

        xenon.set_genre(Some(GenreId("platform".into())));
        zool.set_favourite(true);
        turn.flush();
        assert_eq!(
            counts(&filters, FilterId::Genre),
            [
                (genre("platform"), 1),
                (genre("shooter"), 0),
                (genre("unknown"), 1)
            ],
            "the ticked value stays, the other leaves"
        );
        assert!(counts(&filters, FilterId::Favourite).is_empty());
        assert_eq!(browser.view().get().game_count().get(), 0);

        let agony = add(&library, 3, "Agony", &[(3, online(), "Agony.lha")], |row| {
            row.genre = Some(GenreId("shooter".into()));
        });
        turn.flush();
        assert_eq!(count(&filters, FilterId::Genre, &genre("shooter")), Some(0));
        add(&library, 3, "Agony", &[(4, stick(2), "Agony.lha")], |_| {});
        turn.flush();
        assert_eq!(
            count(&filters, FilterId::Genre, &genre("shooter")),
            Some(1),
            "a local copy came"
        );
        library.remove_source(&stick(2));
        turn.flush();
        assert_eq!(count(&filters, FilterId::Genre, &genre("shooter")), Some(0));
        assert_eq!(agony.variants().len(), 1);
        assert_recounted(&filters, &browser, &library);

        library.remove_variant(crate::VariantId(2));
        turn.flush();
        assert_eq!(count(&filters, FilterId::Genre, &genre("unknown")), None);
        assert_recounted(&filters, &browser, &library);
    }

    #[test]
    fn counts_equal_a_recount_after_random_changes() {
        let (turn, library) = library();
        let mut generator = Generator::new();
        for _ in 0..5_000 {
            generator.add(&library);
        }
        turn.flush();
        let browser = Browser::new(&library, &turn);
        let started = Instant::now();
        let filters = browser.filters().clone();
        let built = started.elapsed();
        turn.flush();
        assert_recounted(&filters, &browser, &library);

        let mut random = Random(11);
        // Ticks a listed value, or unticks one while three filters are active.
        let toggle = |random: &mut Random| {
            let untick = filters.active_count().get() >= 3;
            let values: Vec<Rc<FilterValue>> = filters
                .filters
                .iter()
                .flat_map(|filter| filter.values().snapshot())
                .filter(|value| value.ticked() == untick)
                .collect();
            random.pick(&values).set_ticked(!untick);
        };
        let mut ticked = std::time::Duration::ZERO;
        for round in 0..6 {
            for _ in 0..150 {
                generator.change(&library, &browser, &turn);
                if random.chance(4) {
                    toggle(&mut random);
                }
            }
            if round == 3 {
                library.remove_source(&stick(3));
                filters.set_ticked(FilterId::Genre, &[genre("made-up"), genre("shooter")]);
            }
            // A last tick gives `Visibility` the filters' test again: the generator sets others.
            let started = Instant::now();
            toggle(&mut random);
            turn.flush();
            ticked += started.elapsed();
            assert_recounted(&filters, &browser, &library);
        }
        println!(
            "filters of 5,000 games built in {built:?}; a tick with the browser's recount {:?}",
            ticked / 6
        );
    }
}
