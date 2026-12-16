use std::cell::RefCell;
use std::rc::Rc;

use arl_observable::{List, Notifier, ObservableVec, Subscriptions, Value};

use crate::{Entry, Game, Source, SourceId, Variant};

/// A test games must pass.
type Filter = Rc<dyn Fn(&Game) -> bool>;

/// Which games count at all: the online switch, the sources' ticks and a filter.
///
/// A game counts if one of its copies is on a ticked source that is local, or online while the
/// switch is on. A copy in the Folders tree counts by its own source, ticked or not.
pub struct Visibility {
    show_online: Value<bool>,
    sources: Rc<ObservableVec<Rc<Source>>>,
    /// The sources without tick; a copy on a source that is not listed counts as ticked.
    unticked: RefCell<Vec<SourceId>>,
    filter: RefCell<Filter>,
    changed: Notifier<()>,
    subscriptions: RefCell<Subscriptions>,
}

/// Where a game or copy can be played from, best first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Reach {
    Local,
    Online,
    Nowhere,
}

impl Reach {
    fn of(variant: &Variant) -> Reach {
        match variant.source() {
            SourceId::Online(_) => Reach::Online,
            SourceId::Device | SourceId::Stick(_) => Reach::Local,
        }
    }
}

/// Which entries of one game are shown. Equal verdicts show the same entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Verdict {
    /// The best reach among the copies on ticked sources.
    reach: Reach,
    /// The switch is on and the game has an online copy; false for a game without one, which the
    /// switch does not change.
    online_shown: bool,
    filtered: bool,
}

impl Verdict {
    pub(crate) fn allows(self) -> bool {
        self.passes(self.reach)
    }

    pub(crate) fn shows(self, entry: &Entry) -> bool {
        match entry {
            Entry::Game(_) => self.allows(),
            Entry::Copy(_, variant) => self.passes(Reach::of(variant)),
            Entry::All(_) | Entry::Category(_) => false,
        }
    }

    /// True if the entry is shown only with the switch on.
    pub(crate) fn online_only(self, entry: &Entry) -> bool {
        let reach = match entry {
            Entry::Game(_) => self.reach,
            Entry::Copy(_, variant) => Reach::of(variant),
            Entry::All(_) | Entry::Category(_) => return false,
        };
        reach == Reach::Online && self.filtered
    }

    fn passes(self, reach: Reach) -> bool {
        self.filtered
            && match reach {
                Reach::Local => true,
                Reach::Online => self.online_shown,
                Reach::Nowhere => false,
            }
    }
}

impl Visibility {
    pub fn new(sources: &Rc<ObservableVec<Rc<Source>>>) -> Rc<Visibility> {
        let visibility = Rc::new(Visibility {
            show_online: Value::new(false),
            sources: sources.clone(),
            unticked: RefCell::new(Vec::new()),
            filter: RefCell::new(Rc::new(|_: &Game| true)),
            changed: Notifier::new(),
            subscriptions: RefCell::new(Subscriptions::default()),
        });
        visibility.update_ticks();
        let mut subscriptions = visibility.subscriptions.borrow_mut();
        subscriptions.add(
            sources
                .changed()
                .subscribe_weak(&visibility, |visibility, _| visibility.update_ticks()),
        );
        subscriptions.add(
            visibility
                .show_online
                .changed()
                .subscribe_weak(&visibility, |visibility, _| visibility.changed.emit(())),
        );
        drop(subscriptions);
        visibility
    }

    /// The switch "Local + Online".
    pub fn show_online(&self) -> &Value<bool> {
        &self.show_online
    }

    pub fn allows(&self, game: &Game) -> bool {
        self.verdict(game).allows()
    }

    /// True if the entry is shown: a game as `allows`, a copy by its source and the filter.
    pub fn shows(&self, entry: &Entry) -> bool {
        entry
            .game()
            .is_some_and(|game| self.verdict(game).shows(entry))
    }

    /// Replaces the test that games must pass besides switch and ticks (the filters of the View
    /// panel); notifies `changed`.
    pub fn set_filter(&self, filter: impl Fn(&Game) -> bool + 'static) {
        *self.filter.borrow_mut() = Rc::new(filter);
        self.changed.emit(());
    }

    /// Notified when switch, ticks or filter change.
    pub fn changed(&self) -> &Notifier<()> {
        &self.changed
    }

    /// The tests of one game, done once for all its entries.
    pub(crate) fn verdict(&self, game: &Game) -> Verdict {
        let (mut reach, mut online) = (Reach::Nowhere, false);
        {
            let (unticked, variants) = (self.unticked.borrow(), game.variants());
            for variant in (0..variants.len()).filter_map(|at| variants.get(at)) {
                let copy = Reach::of(&variant);
                online |= copy == Reach::Online;
                if !unticked.contains(variant.source()) {
                    reach = reach.min(copy);
                }
            }
        }
        // Not borrowed while it runs, so a filter may replace itself.
        let filter = self.filter.borrow().clone();
        Verdict {
            reach,
            online_shown: online && self.show_online.get(),
            filtered: filter(game),
        }
    }

    fn update_ticks(&self) {
        let unticked: Vec<SourceId> = self
            .sources
            .snapshot()
            .iter()
            .filter(|source| !source.ticked())
            .map(|source| source.id().clone())
            .collect();
        if *self.unticked.borrow() != unticked {
            self.unticked.replace(unticked);
            self.changed.emit(());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use arl_observable::Turn;

    use super::*;
    use crate::Library;
    use crate::library::tests::{game_row, key, online, stick, variant_row};
    use crate::value::sample::whdload;
    use crate::{SourceKind, VariantId};

    #[test]
    fn switch_ticks_and_filter() {
        let library = Library::new(&Turn::new());
        for (id, kind) in [
            (stick(1), SourceKind::Stick),
            (stick(2), SourceKind::Stick),
            (online(), SourceKind::Online),
        ] {
            library
                .sources()
                .push(Source::new(id, kind, "GAMES".into(), None, None));
        }
        let visibility = Visibility::new(library.sources());
        let changes = Rc::new(Cell::new(0));
        let _subscription = visibility.changed().subscribe({
            let changes = changes.clone();
            move |_| changes.set(changes.get() + 1)
        });
        let add = |variant: u32, source: SourceId| {
            library.add(
                variant_row(variant, source, whdload("Games/Agony.lha")),
                game_row(1, key("Agony"), "Agony"),
            )
        };
        let (game, remote) = add(1, online());
        let copy = Entry::Copy(game.clone(), remote.clone());
        assert!(
            !visibility.allows(&game) && !visibility.shows(&copy),
            "online only, switch off"
        );
        visibility.show_online().set(true);
        assert!(visibility.allows(&game) && visibility.shows(&copy));
        assert_eq!(changes.get(), 1);

        visibility.show_online().set(false);
        let (_, local) = add(2, stick(1));
        assert!(visibility.allows(&game));
        assert!(!visibility.shows(&copy), "a copy by its own source");
        assert!(visibility.verdict(&game).online_only(&copy));
        assert!(
            !visibility
                .verdict(&game)
                .online_only(&Entry::Game(game.clone()))
        );

        let sources = library.sources().snapshot();
        sources[0].set_ticked(false);
        assert!(
            !visibility.allows(&game),
            "the only local copy is on an unticked stick"
        );
        assert!(
            visibility.shows(&Entry::Copy(game.clone(), local)),
            "copies ignore ticks"
        );
        assert!(
            visibility
                .verdict(&game)
                .online_only(&Entry::Game(game.clone()))
        );
        sources[1].set_name("OTHER".into());
        assert_eq!(changes.get(), 3, "a tick changes it, a name does not");
        add(3, stick(2));
        assert!(visibility.allows(&game));

        visibility.set_filter(|game| game.favourite());
        assert!(!visibility.allows(&game));
        game.set_favourite(true);
        assert!(visibility.allows(&game));
        assert_eq!(changes.get(), 4);

        // A game without copies is not shown.
        library.remove_variant(VariantId(2));
        library.remove_variant(VariantId(3));
        library.remove_variant(VariantId(1));
        assert!(!visibility.allows(&game));
    }

    #[test]
    fn the_switch_does_not_change_the_verdict_of_a_local_game() {
        let library = Library::new(&Turn::new());
        let visibility = Visibility::new(library.sources());
        let (game, _) = library.add(
            variant_row(1, stick(1), whdload("Agony.lha")),
            game_row(1, key("Agony"), "Agony"),
        );
        let before = visibility.verdict(&game);
        visibility.show_online().set(true);
        assert_eq!(visibility.verdict(&game), before);
        library.add(
            variant_row(2, online(), whdload("Agony.lha")),
            game_row(1, key("Agony"), "Agony"),
        );
        assert_ne!(visibility.verdict(&game), before);
    }
}
