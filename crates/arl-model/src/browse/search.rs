use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use arl_observable::{List, ListChange, ObservableVec, Subscriptions, Turn, TurnKey, Value};

use crate::{
    Availability, Category, CategoryName, CategoryTree, Game, GameId, Library, SortOrder, TitleKey,
    TreeId, Visibility,
};

/// Search over titles, publishers and developers; ignores filters and source ticks.
///
/// Matches are ranked: the title starts with the query, a later word of the title starts with it,
/// it is inside the title (from three letters on), a word of publisher or developer starts with
/// it; within a rank A–Z. Case and accents do not count. A new query searches all games at the end
/// of the turn; the results then follow the library step by step. Online matches are listed while
/// the switch is on and counted always.
pub struct Search {
    library: Rc<Library>,
    visibility: Rc<Visibility>,
    /// The trees whose category names a query can match.
    trees: Vec<Rc<CategoryTree>>,
    query: Value<Arc<str>>,
    /// The query of the current results.
    current: RefCell<Query>,
    local: Rc<ObservableVec<Rc<Game>>>,
    online: Rc<ObservableVec<Rc<Game>>>,
    categories: Rc<ObservableVec<CategoryMatch>>,
    online_count: Value<u32>,
    /// The folded texts of every game of the library.
    texts: RefCell<HashMap<GameId, Texts>>,
    /// The games that match the current query.
    hits: RefCell<HashMap<GameId, Hit>>,
    turn: Rc<Turn>,
    subscriptions: RefCell<Subscriptions>,
    this: Weak<Search>,
}

/// How well a game matches, best first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    TitleStart,
    WordStart,
    Inside,
    Maker,
}

/// A game that matches the query.
#[derive(Clone, PartialEq)]
struct Hit {
    game: Rc<Game>,
    rank: Rank,
    /// It has a copy on this device or a stick.
    local: bool,
    /// The titles its place was found with.
    titles: (Arc<str>, Arc<str>),
}

impl Hit {
    fn order(&self, other: &Hit) -> Ordering {
        self.rank
            .cmp(&other.rank)
            .then_with(|| SortOrder::TitleAz.compare(&self.game, &other.game))
    }
}

/// The texts of a game that a query is compared with, as folded words.
struct Texts {
    title: String,
    /// Publisher and developer.
    makers: String,
}

impl Texts {
    fn of(game: &Game) -> Texts {
        let (publisher, developer) = (game.publisher(), game.developer());
        let makers = format!(
            "{} {}",
            publisher.as_deref().unwrap_or(""),
            developer.as_deref().unwrap_or("")
        );
        Texts {
            title: Query::fold(&game.title()),
            makers: Query::fold(&makers),
        }
    }
}

/// A query as folded words; empty for none.
#[derive(Default)]
struct Query {
    text: String,
    /// The text after a space: it starts a later word.
    spaced: String,
}

impl Query {
    fn of(text: &str) -> Query {
        let text = Query::fold(text);
        Query {
            spaced: format!(" {text}"),
            text,
        }
    }

    /// The words of a text in lower case without accents, joined by single spaces.
    fn fold(text: &str) -> String {
        let mut folded = String::with_capacity(text.len());
        let words = text.split(|c: char| !c.is_alphanumeric());
        for word in words.filter(|word| !word.is_empty()) {
            if !folded.is_empty() {
                folded.push(' ');
            }
            if word.is_ascii() {
                folded.extend(word.chars().map(|c| c.to_ascii_lowercase()));
            } else {
                // TitleKey removes the accents; in lower case it splits a word only between
                // letters and digits, which `compact` joins again.
                folded.push_str(&TitleKey::of(&word.to_lowercase()).compact);
            }
        }
        folded
    }

    fn hit(&self, game: &Rc<Game>, texts: &Texts) -> Option<Hit> {
        /// The fewest letters and digits of a query that is looked for inside words.
        const INSIDE: usize = 3;
        if self.text.is_empty() {
            return None;
        }
        let rank = if texts.title.starts_with(&self.text) {
            Rank::TitleStart
        } else if texts.title.contains(&self.spaced) {
            Rank::WordStart
        } else if self.text.chars().filter(|c| *c != ' ').count() >= INSIDE
            && texts.title.contains(&self.text)
        {
            Rank::Inside
        } else if self.starts_word(&texts.makers) {
            Rank::Maker
        } else {
            return None;
        };
        Some(Hit {
            game: game.clone(),
            rank,
            local: game.availability() == Availability::Local,
            titles: (game.sort_title(), game.title()),
        })
    }

    /// True if a word of the folded text starts with the query.
    fn starts_word(&self, text: &str) -> bool {
        text.starts_with(&self.text) || text.contains(&self.spaced)
    }
}

impl Search {
    /// The search of the browser; a query can find categories of `trees`.
    pub(crate) fn new(
        library: &Rc<Library>,
        visibility: &Rc<Visibility>,
        trees: &[Rc<CategoryTree>],
        turn: &Rc<Turn>,
    ) -> Rc<Search> {
        let texts = library
            .games()
            .snapshot()
            .iter()
            .map(|game| (*game.id(), Texts::of(game)))
            .collect();
        let search = Rc::new_cyclic(|this| Search {
            library: library.clone(),
            visibility: visibility.clone(),
            trees: trees.to_vec(),
            query: Value::new(Arc::from("")),
            current: RefCell::new(Query::default()),
            local: ObservableVec::new(),
            online: ObservableVec::new(),
            categories: ObservableVec::new(),
            online_count: Value::new(0),
            texts: RefCell::new(texts),
            hits: RefCell::new(HashMap::new()),
            turn: turn.clone(),
            subscriptions: RefCell::new(Subscriptions::default()),
            this: this.clone(),
        });
        let mut subscriptions = search.subscriptions.borrow_mut();
        subscriptions.add(search.query.changed().subscribe_weak(&search, |search, _| {
            let this = search.this.clone();
            search.turn.defer(TurnKey::new(search, 0), move || {
                if let Some(search) = this.upgrade() {
                    search.run();
                }
            });
        }));
        subscriptions.add(
            library
                .games()
                .changed()
                .subscribe_weak(&search, |search, change| match change {
                    ListChange::Inserted { item, .. } | ListChange::Changed { item, .. } => {
                        search.update(item)
                    }
                    ListChange::Removed { item, .. } => {
                        search.texts.borrow_mut().remove(item.id());
                        search.settle(item, None);
                    }
                    ListChange::Reset => search.reload(),
                    ListChange::Moved { .. } => {}
                }),
        );
        subscriptions.add(visibility.show_online().changed().subscribe_weak(
            &search,
            |search, &on| {
                let online = if on { search.sorted(false) } else { Vec::new() };
                search.online.replace_all(online);
            },
        ));
        drop(subscriptions);
        search
    }

    /// The text the user typed; the results follow at the end of the turn.
    pub fn query(&self) -> &Value<Arc<str>> {
        &self.query
    }

    /// Matching games with a copy on this device or a stick, best first.
    pub fn local(&self) -> Rc<dyn List<Rc<Game>>> {
        self.local.clone()
    }

    /// Matching games that are only online, best first; empty while the switch is on Local.
    pub fn online(&self) -> Rc<dyn List<Rc<Game>>> {
        self.online.clone()
    }

    /// Categories with visible games whose name matches: publishers by a word, years by number.
    pub fn categories(&self) -> Rc<dyn List<CategoryMatch>> {
        self.categories.clone()
    }

    /// Online games that match, also while the switch is on Local.
    pub fn online_count(&self) -> &Value<u32> {
        &self.online_count
    }

    /// Searches all games for the query.
    fn run(&self) {
        let query = Query::of(&self.query.get());
        let hits: HashMap<GameId, Hit> = {
            let texts = self.texts.borrow();
            self.library
                .games()
                .snapshot()
                .iter()
                .filter_map(|game| query.hit(game, texts.get(game.id())?))
                .map(|hit| (*hit.game.id(), hit))
                .collect()
        };
        let online = hits.values().filter(|hit| !hit.local).count();
        self.hits.replace(hits);
        self.current.replace(query);
        self.local.replace_all(self.sorted(true));
        let online_shown = self.visibility.show_online().get();
        self.online.replace_all(if online_shown {
            self.sorted(false)
        } else {
            Vec::new()
        });
        self.online_count.set(online as u32);
        self.categories.replace_all(self.find_categories());
    }

    /// The library's list was replaced.
    fn reload(&self) {
        let texts = self
            .library
            .games()
            .snapshot()
            .iter()
            .map(|game| (*game.id(), Texts::of(game)))
            .collect();
        self.texts.replace(texts);
        self.run();
    }

    /// A game was added or changed: compares it with the query of the results again.
    fn update(&self, game: &Rc<Game>) {
        let texts = Texts::of(game);
        let hit = self.current.borrow().hit(game, &texts);
        self.texts.borrow_mut().insert(*game.id(), texts);
        self.settle(game, hit);
    }

    /// Moves a game from its old place in the results to its new one.
    fn settle(&self, game: &Rc<Game>, hit: Option<Hit>) {
        let old = self.hits.borrow().get(game.id()).cloned();
        if old == hit {
            return;
        }
        let online = |hit: &Option<Hit>| u32::from(hit.as_ref().is_some_and(|hit| !hit.local));
        self.online_count
            .set(self.online_count.get() + online(&hit) - online(&old));
        if let Some(old) = old {
            self.hits.borrow_mut().remove(game.id());
            self.list(old.local).remove(game);
        }
        let Some(hit) = hit else {
            return;
        };
        self.hits.borrow_mut().insert(*game.id(), hit.clone());
        if !hit.local && !self.visibility.show_online().get() {
            return;
        }
        let list = self.list(hit.local);
        let place = {
            let hits = self.hits.borrow();
            list.snapshot()
                .partition_point(|other| hits[other.id()].order(&hit) == Ordering::Less)
        };
        list.insert(place, hit.game);
    }

    fn list(&self, local: bool) -> &Rc<ObservableVec<Rc<Game>>> {
        if local { &self.local } else { &self.online }
    }

    /// The local or the online matches, best first.
    fn sorted(&self, local: bool) -> Vec<Rc<Game>> {
        let hits = self.hits.borrow();
        let mut found: Vec<&Hit> = hits.values().filter(|hit| hit.local == local).collect();
        found.sort_by(|a, b| a.order(b));
        found.into_iter().map(|hit| hit.game.clone()).collect()
    }

    /// The categories of the search trees with visible games whose name matches, in tree order.
    fn find_categories(&self) -> Vec<CategoryMatch> {
        let query = self.current.borrow();
        let mut found = Vec::new();
        if query.text.is_empty() {
            return found;
        }
        for tree in &self.trees {
            // Depth first: the children of a node come right after it.
            let mut nodes = tree.root().all_children().snapshot();
            nodes.reverse();
            while let Some(node) = nodes.pop() {
                let count = node.count().get();
                if count == 0 {
                    continue;
                }
                let matches = match node.name() {
                    CategoryName::Text(name) => query.starts_word(&Query::fold(&name)),
                    CategoryName::Year(year) => year.0.to_string() == query.text,
                    _ => false,
                };
                if matches {
                    found.push(CategoryMatch {
                        tree: tree.id(),
                        category: node.clone(),
                        count,
                    });
                }
                nodes.extend(node.all_children().snapshot().into_iter().rev());
            }
        }
        found
    }
}

/// A category whose name matches the query; `count` is its count at the time of the search.
#[derive(Clone, Debug, PartialEq)]
pub struct CategoryMatch {
    pub tree: TreeId,
    pub category: Rc<Category>,
    pub count: u32,
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;
    use crate::browse::browser::tests::{Generator, Random, add, library};
    use crate::library::tests::{online, stick};
    use crate::{Browser, FacetValue, FilterId, GameRow, Year};

    fn titles(list: &Rc<dyn List<Rc<Game>>>) -> Vec<String> {
        list.snapshot()
            .iter()
            .map(|game| game.title().to_string())
            .collect()
    }

    /// Searches again from scratch and compares with the results.
    fn assert_searched(search: &Search, library: &Library) {
        let query = Query::of(&search.query().get());
        let mut hits: Vec<Hit> = library
            .games()
            .snapshot()
            .iter()
            .filter_map(|game| query.hit(game, &Texts::of(game)))
            .collect();
        hits.sort_by(|a, b| a.order(b));
        let found = |local: bool| -> Vec<GameId> {
            let hits = hits.iter().filter(|hit| hit.local == local);
            hits.map(|hit| *hit.game.id()).collect()
        };
        let ids = |list: Rc<dyn List<Rc<Game>>>| -> Vec<GameId> {
            list.snapshot().iter().map(|game| *game.id()).collect()
        };
        assert_eq!(ids(search.local()), found(true), "{query:?}");
        let online = found(false);
        assert_eq!(search.online_count().get() as usize, online.len());
        let shown = search.visibility.show_online().get();
        assert_eq!(
            ids(search.online()),
            if shown { online } else { Vec::new() }
        );
    }

    impl std::fmt::Debug for Query {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str(&self.text)
        }
    }

    /// A game on the first stick.
    fn local(library: &Library, id: u32, title: &str, edit: impl FnOnce(&mut GameRow)) {
        add(
            library,
            id,
            title,
            &[(id, stick(1), &format!("{title}.lha"))],
            edit,
        );
    }

    #[test]
    fn folding() {
        assert_eq!(
            Query::fold("Turrican II - The Final Fight"),
            "turrican ii the final fight"
        );
        assert_eq!(
            Query::fold("  Ègypte: Über-Straße! "),
            "egypte uber strasse"
        );
        assert_eq!(Query::fold("R-Type"), "r type");
        assert_eq!(Query::fold("ÆON 2"), "aeon 2");
        assert_eq!(Query::fold("Über2"), "uber2", "one word stays one word");
        assert_eq!(Query::fold("—"), "");
    }

    #[test]
    fn ranks_and_order() {
        let (turn, library) = library();
        local(&library, 1, "Turrican", |_| {});
        local(&library, 2, "Turrican II - The Final Fight", |_| {});
        local(&library, 3, "Super Turrican", |_| {});
        local(&library, 4, "Saturn Racer", |_| {});
        local(&library, 5, "Agony", |row| {
            row.publisher = Some("Turbo Soft".into())
        });
        local(&library, 6, "Lotus", |row| {
            row.publisher = Some("Gremlin".into());
            row.developer = Some("Magnetic Turtle".into());
        });
        local(&library, 7, "Ègypte", |_| {});
        local(&library, 8, "Zool", |row| row.year = Some(Year(1993)));
        local(&library, 9, "Return to Turrican", |_| {});
        local(&library, 10, "TURBO OUTRUN", |_| {});
        local(&library, 11, "R-Type", |_| {});
        let browser = Browser::new(&library, &turn);
        let search = browser.search().clone();
        assert!(search.local().is_empty());

        search.query().set("tur".into());
        assert!(search.local().is_empty(), "at the end of the turn");
        turn.flush();
        assert_eq!(
            titles(&search.local()),
            [
                "TURBO OUTRUN",
                "Turrican",
                "Turrican II - The Final Fight",
                "Return to Turrican",
                "Super Turrican",
                "Saturn Racer",
                "Agony",
                "Lotus",
            ]
        );
        assert_searched(&search, &library);

        search.query().set("TÜR".into());
        turn.flush();
        assert_eq!(search.local().len(), 8, "case and accents do not count");
        search.query().set("tu".into());
        turn.flush();
        assert!(
            !titles(&search.local()).contains(&"Saturn Racer".to_string()),
            "not inside words below three letters"
        );
        search.query().set("egy".into());
        turn.flush();
        assert_eq!(titles(&search.local()), ["Ègypte"]);
        search.query().set("final fight".into());
        turn.flush();
        assert_eq!(titles(&search.local()), ["Turrican II - The Final Fight"]);
        search.query().set("r t".into());
        turn.flush();
        assert_eq!(titles(&search.local()), ["R-Type"]);
        search.query().set(" - ".into());
        turn.flush();
        assert!(search.local().is_empty());
    }

    #[test]
    fn online_count_with_the_switch_off() {
        let (turn, library) = library();
        local(&library, 1, "Turrican", |_| {});
        add(
            &library,
            2,
            "Turrican 3",
            &[(2, online(), "Turrican3.lha")],
            |_| {},
        );
        add(
            &library,
            3,
            "Mega Turrican",
            &[(3, online(), "MegaTurrican.lha"), (4, stick(2), "Mega.lha")],
            |_| {},
        );
        add(
            &library,
            4,
            "Turrican 2",
            &[(5, online(), "Turrican2.lha")],
            |_| {},
        );
        let browser = Browser::new(&library, &turn);
        let search = browser.search().clone();
        search.query().set("turrican".into());
        turn.flush();
        assert_eq!(titles(&search.local()), ["Turrican", "Mega Turrican"]);
        assert!(search.online().is_empty(), "the switch is on Local");
        assert_eq!(search.online_count().get(), 2);

        browser.visibility().show_online().set(true);
        assert_eq!(titles(&search.online()), ["Turrican 2", "Turrican 3"]);
        add(
            &library,
            5,
            "Turrican Arcade",
            &[(6, online(), "Arcade.lha")],
            |_| {},
        );
        assert_eq!(search.online_count().get(), 3);
        assert_eq!(search.online().len(), 3);
        browser.visibility().show_online().set(false);
        assert!(search.online().is_empty());
        add(
            &library,
            2,
            "Turrican 3",
            &[(7, stick(1), "Turrican3.lha")],
            |_| {},
        );
        assert_eq!(search.online_count().get(), 2, "a local copy came");
        assert_eq!(search.local().len(), 3);
        assert_searched(&search, &library);
    }

    #[test]
    fn ignores_filters_and_source_ticks() {
        let (turn, library) = library();
        local(&library, 1, "Turrican", |_| {});
        local(&library, 2, "Turrican 2", |row| row.favourite = true);
        let browser = Browser::new(&library, &turn);
        browser
            .filters()
            .set_ticked(FilterId::Favourite, &[FacetValue::Yes]);
        library.sources().snapshot()[1].set_ticked(false);
        turn.flush();
        assert_eq!(browser.view().get().game_count().get(), 0);
        let search = browser.search().clone();
        search.query().set("turr".into());
        turn.flush();
        assert_eq!(search.local().len(), 2);
    }

    #[test]
    fn categories() {
        let (turn, library) = library();
        local(&library, 1, "Agony", |row| {
            row.publisher = Some("Psygnosis".into());
            row.year = Some(Year(1992));
        });
        local(&library, 2, "Lemmings", |row| {
            row.publisher = Some("psygnosis".into());
            row.year = Some(Year(1991));
        });
        local(&library, 3, "Xenon", |row| {
            row.publisher = Some("The Bitmap Brothers".into());
            row.year = Some(Year(1991));
        });
        add(&library, 4, "Zool", &[(4, online(), "Zool.lha")], |row| {
            row.publisher = Some("Gremlin".into());
        });
        let browser = Browser::new(&library, &turn);
        turn.flush();
        let search = browser.search().clone();
        let found = |query: &str| {
            search.query().set(query.into());
            turn.flush();
            search
                .categories()
                .snapshot()
                .iter()
                .map(|found| (found.tree, found.category.id().0.to_string(), found.count))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            found("psy"),
            [(TreeId::Publishers, "publisher:psygnosis".into(), 2)]
        );
        assert_eq!(
            found("brot"),
            [(
                TreeId::Publishers,
                "publisher:the bitmap brothers".into(),
                1
            )]
        );
        assert_eq!(found("1991"), [(TreeId::Years, "year:1990/1991".into(), 2)]);
        assert!(found("gre").is_empty(), "no visible games");
        assert!(found("199").is_empty(), "years only as a whole");
        assert!(found("").is_empty());
        let chip = found("1992");
        let category = &search.categories().snapshot()[0].category;
        browser.enter(category);
        assert_eq!(browser.view().get().game_count().get(), chip[0].2);
    }

    #[test]
    fn results_follow_the_library() {
        let (turn, library) = library();
        let mut generator = Generator::new();
        for _ in 0..5_000 {
            generator.add(&library);
        }
        turn.flush();
        let browser = Browser::new(&library, &turn);
        let started = Instant::now();
        let search = browser.search().clone();
        let built = started.elapsed();
        let mut random = Random(5);
        let mut searching = Duration::ZERO;
        let queries = ["tur", "e", "ègy", "publisher 1", "lemmings 3", ""];
        for (round, query) in queries.into_iter().enumerate() {
            let started = Instant::now();
            search.query().set(query.into());
            turn.flush();
            searching += started.elapsed();
            assert_searched(&search, &library);
            if round == 2 {
                library.remove_source(&stick(3));
            }
            for _ in 0..150 {
                generator.change(&library, &browser, &turn);
                if random.chance(2) {
                    let show = browser.visibility().show_online();
                    show.set(!show.get());
                }
            }
            turn.flush();
            assert_searched(&search, &library);
        }
        println!(
            "search of 5,000 games made in {built:?}; a query takes {:?}",
            searching / queries.len() as u32
        );
    }
}
