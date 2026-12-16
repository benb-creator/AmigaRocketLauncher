//! Views against a recomputation (architecture section 8): after every step of a random sequence
//! of changes a view equals the result computed from scratch, and so does a mirror of the view fed
//! only by its events.

use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::collections::HashMap;
use std::fmt::Debug;
use std::rc::Rc;

use super::*;
use crate::notifier::tests::record;
use crate::object::tests::Thing;
use crate::{ListChange, MapChange, ObservableVec, Subscription};

type Item = Rc<Thing>;

/// A xorshift generator with a fixed seed, so a failing sequence repeats.
struct Random(Cell<u64>);

impl Random {
    fn below(&self, n: usize) -> usize {
        let mut x = self.0.get();
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0.set(x);
        (x % n as u64) as usize
    }
}

/// A tracking list of things and random changes of it.
struct Lab {
    source: Rc<ObservableVec<Item>>,
    random: Random,
    ids: Cell<u32>,
}

impl Lab {
    fn new(seed: u64, len: usize) -> Rc<Lab> {
        let lab = Lab {
            source: ObservableVec::tracking(),
            random: Random(Cell::new(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)),
            ids: Cell::new(0),
        };
        lab.source
            .replace_all((0..len).map(|_| lab.thing()).collect());
        Rc::new(lab)
    }

    /// A new thing with a count below 10, so many things have equal counts.
    fn thing(&self) -> Item {
        let id = self.ids.get();
        self.ids.set(id + 1);
        let thing = Thing::new(id);
        thing.set_count(self.count());
        thing
    }

    fn count(&self) -> u32 {
        self.random.below(10) as u32
    }

    /// One random change of the source; replacing all items only with `resets`.
    fn change(&self, resets: bool) {
        let (source, random) = (&self.source, &self.random);
        let len = source.len();
        match random.below(20) {
            0..=4 => source.insert(random.below(len + 1), self.thing()),
            5..=8 if len > 0 => _ = source.remove_at(random.below(len)),
            9..=11 if len > 0 => source.move_to(random.below(len), random.below(len)),
            12..=18 if len > 0 => source
                .get(random.below(len))
                .unwrap()
                .set_count(self.count()),
            19 if resets => {
                let mut items = source.snapshot();
                items.retain(|_| random.below(3) > 0);
                for _ in 0..random.below(5) {
                    items.insert(random.below(items.len() + 1), self.thing());
                }
                let len = items.len();
                if len > 0 {
                    items.swap(random.below(len), random.below(len));
                }
                source.replace_all(items);
            }
            _ => source.push(self.thing()),
        }
    }
}

fn keep(limit: u32) -> impl Fn(&Item) -> bool {
    move |thing| thing.count() < limit
}

fn order(descending: bool) -> impl Fn(&Item, &Item) -> Ordering {
    move |a, b| {
        let order = a.count().cmp(&b.count());
        if descending { order.reverse() } else { order }
    }
}

/// None, or two groups with one key given twice.
fn keys(thing: &Item) -> Vec<u32> {
    match thing.count() {
        9 => Vec::new(),
        count => vec![count % 3, 10 + count % 4, count % 3],
    }
}

fn filter(items: Vec<Item>, keep: impl Fn(&Item) -> bool) -> Vec<Item> {
    items.into_iter().filter(keep).collect()
}

fn sort(mut items: Vec<Item>, order: impl Fn(&Item, &Item) -> Ordering) -> Vec<Item> {
    items.sort_by(order);
    items
}

fn group(items: &[Item]) -> HashMap<u32, Vec<Item>> {
    let mut groups: HashMap<u32, Vec<Item>> = HashMap::new();
    for item in items {
        let mut seen = Vec::new();
        for key in keys(item) {
            if !seen.contains(&key) {
                seen.push(key);
                groups.entry(key).or_default().push(item.clone());
            }
        }
    }
    groups
}

fn ids(items: Vec<Item>) -> Vec<u32> {
    items.iter().map(|item| *item.id()).collect()
}

/// A view with a copy of it kept from its events alone; the copy reads the view only on Reset.
struct Watched<T> {
    view: Rc<dyn List<T>>,
    copy: Rc<RefCell<Vec<T>>>,
    _subscription: Subscription,
}

impl<T: Clone + PartialEq + Debug + 'static> Watched<T> {
    fn new(view: Rc<dyn List<T>>) -> Watched<T> {
        let copy = Rc::new(RefCell::new(view.snapshot()));
        let subscription = view.changed().subscribe({
            let (copy, view) = (copy.clone(), Rc::downgrade(&view));
            move |change| {
                let mut copy = copy.borrow_mut();
                match change.clone() {
                    ListChange::Inserted { at, item } => copy.insert(at, item),
                    ListChange::Removed { at, item } => assert_eq!(copy.remove(at), item),
                    ListChange::Moved { from, to, item } => {
                        let moved = copy.remove(from);
                        assert_eq!(moved, item);
                        copy.insert(to, moved);
                    }
                    ListChange::Changed { at, item } => assert_eq!(copy[at], item),
                    ListChange::Reset => *copy = view.upgrade().unwrap().snapshot(),
                }
            }
        });
        Watched {
            view,
            copy,
            _subscription: subscription,
        }
    }

    fn check(&self, expected: &[T], step: usize) {
        assert_eq!(self.view.snapshot(), expected, "view after step {step}");
        assert_eq!(*self.copy.borrow(), expected, "copy after step {step}");
        assert_eq!(self.view.len(), expected.len());
        assert_eq!(self.view.get(expected.len()), None);
        if let Some(last) = expected.last() {
            assert_eq!(self.view.get(expected.len() - 1).as_ref(), Some(last));
        }
    }
}

/// A Grouped view with a copy of its map, and a watched copy of each group, kept from events.
struct WatchedGroups {
    view: Rc<Grouped<u32, Item>>,
    groups: Rc<RefCell<HashMap<u32, Watched<Item>>>>,
    _subscription: Subscription,
}

impl WatchedGroups {
    fn new(view: Rc<Grouped<u32, Item>>) -> WatchedGroups {
        let groups = Rc::new(RefCell::new(HashMap::new()));
        Self::read(&view, &mut groups.borrow_mut());
        let subscription = view.groups().changed().subscribe({
            let (view, groups) = (Rc::downgrade(&view), groups.clone());
            move |change| {
                let mut groups = groups.borrow_mut();
                match change.clone() {
                    MapChange::Added { key, value } => {
                        assert!(!value.is_empty(), "added group {key} is empty");
                        let old = groups.insert(key, Watched::new(value));
                        assert!(old.is_none());
                    }
                    MapChange::Removed { key, value } => {
                        assert!(value.is_empty(), "removed group {key} has items");
                        assert!(groups.remove(&key).is_some());
                    }
                    MapChange::Replaced { key, .. } => panic!("group {key} replaced"),
                    MapChange::Reset => Self::read(&view.upgrade().unwrap(), &mut groups),
                }
            }
        });
        WatchedGroups {
            view,
            groups,
            _subscription: subscription,
        }
    }

    /// Reads the map again; keeps the copies of the groups that remain.
    fn read(view: &Grouped<u32, Item>, groups: &mut HashMap<u32, Watched<Item>>) {
        let map = view.groups();
        groups.retain(|key, watched| {
            map.get(key).is_some_and(|group| {
                std::ptr::addr_eq(Rc::as_ptr(&group), Rc::as_ptr(&watched.view))
            })
        });
        for key in map.keys() {
            groups
                .entry(key)
                .or_insert_with(|| Watched::new(map.get(&key).unwrap()));
        }
    }

    fn check(&self, expected: &HashMap<u32, Vec<Item>>, step: usize) {
        let map = self.view.groups();
        let mut keys = map.keys();
        keys.sort();
        let mut expected_keys: Vec<u32> = expected.keys().copied().collect();
        expected_keys.sort();
        assert_eq!(keys, expected_keys, "keys after step {step}");
        let groups = self.groups.borrow();
        assert_eq!(groups.len(), keys.len());
        for key in keys {
            groups[&key].check(&expected[&key], step);
            assert_eq!(map.get(&key).unwrap().snapshot(), expected[&key]);
        }
    }
}

#[test]
fn filtered_equals_a_recomputation_after_random_changes() {
    for seed in 1..=4 {
        let lab = Lab::new(seed, 20);
        let limit = Cell::new(5);
        let view = lab.source.filtered(keep(limit.get()));
        let watched = Watched::new(view.clone());
        for step in 0..500 {
            if lab.random.below(25) == 0 {
                limit.set(lab.random.below(11) as u32);
                view.set_keep(keep(limit.get()));
            } else {
                lab.change(true);
            }
            watched.check(&filter(lab.source.snapshot(), keep(limit.get())), step);
        }
    }
}

#[test]
fn sorted_equals_a_stable_sort_after_random_changes() {
    for seed in 1..=4 {
        let lab = Lab::new(seed, 20);
        let descending = Cell::new(false);
        let view = lab.source.sorted(order(descending.get()));
        let watched = Watched::new(view.clone());
        for step in 0..500 {
            if lab.random.below(25) == 0 {
                descending.set(!descending.get());
                view.set_order(order(descending.get()));
            } else {
                lab.change(true);
            }
            watched.check(&sort(lab.source.snapshot(), order(descending.get())), step);
        }
    }
}

#[test]
fn mapped_equals_a_recomputation_after_random_changes() {
    for seed in 1..=4 {
        let lab = Lab::new(seed, 20);
        let watched = Watched::new(lab.source.mapped(|thing: &Item| *thing.id()));
        for step in 0..500 {
            lab.change(true);
            watched.check(&ids(lab.source.snapshot()), step);
        }
    }
}

#[test]
fn concat_equals_a_recomputation_after_random_changes() {
    for seed in 1..=4 {
        let lab = Lab::new(seed, 20);
        let (limit, descending) = (Cell::new(5), Cell::new(false));
        let filtered = lab.source.filtered(keep(limit.get()));
        let sorted = lab.source.sorted(order(descending.get()));
        let source: Rc<dyn List<Item>> = lab.source.clone();
        let watched = Watched::new(Concat::new(vec![filtered.clone(), source, sorted.clone()]));
        for step in 0..500 {
            match lab.random.below(30) {
                0 => {
                    limit.set(lab.random.below(11) as u32);
                    filtered.set_keep(keep(limit.get()));
                }
                1 => {
                    descending.set(!descending.get());
                    sorted.set_order(order(descending.get()));
                }
                _ => lab.change(true),
            }
            let items = lab.source.snapshot();
            let expected = [
                filter(items.clone(), keep(limit.get())),
                items.clone(),
                sort(items, order(descending.get())),
            ];
            watched.check(&expected.concat(), step);
        }
    }
}

#[test]
fn grouped_equals_a_recomputation_after_random_changes() {
    for seed in 1..=4 {
        let lab = Lab::new(seed, 20);
        let watched = WatchedGroups::new(lab.source.grouped(keys));
        for step in 0..500 {
            lab.change(true);
            watched.check(&group(&lab.source.snapshot()), step);
        }
    }
}

#[test]
fn chained_views_equal_a_recomputation_after_random_changes_and_new_parameters() {
    for seed in 1..=4 {
        let lab = Lab::new(seed, 20);
        let (limit, descending) = (Cell::new(6), Cell::new(true));
        let filtered = lab.source.filtered(keep(limit.get()));
        let sorted = filtered.sorted(order(descending.get()));
        let mapped = Watched::new(sorted.mapped(|thing: &Item| *thing.id()));
        // The same in the other order of filter and sort.
        let resorted = lab.source.sorted(order(descending.get()));
        let refiltered = resorted.filtered(keep(limit.get()));
        let concat = Watched::new(sorted.concat(refiltered.clone()));
        let groups = WatchedGroups::new(sorted.grouped(keys));
        for step in 0..500 {
            match lab.random.below(30) {
                0 => {
                    limit.set(lab.random.below(11) as u32);
                    filtered.set_keep(keep(limit.get()));
                    refiltered.set_keep(keep(limit.get()));
                }
                1 => {
                    descending.set(!descending.get());
                    sorted.set_order(order(descending.get()));
                    resorted.set_order(order(descending.get()));
                }
                _ => lab.change(true),
            }
            let expected = sort(
                filter(lab.source.snapshot(), keep(limit.get())),
                order(descending.get()),
            );
            mapped.check(&ids(expected.clone()), step);
            concat.check(&[expected.clone(), expected.clone()].concat(), step);
            groups.check(&group(&expected), step);
        }
    }
}

#[test]
fn views_stay_equal_under_changes_made_by_listeners() {
    for seed in 1..=6 {
        let lab = Lab::new(seed, 30);
        // Hears the source before the views and changes it further, so the views get events of items
        // that have changed again since, and several items out of their sorted place at once.
        let _changer = lab.source.changed().subscribe({
            let lab = Rc::downgrade(&lab);
            move |change| {
                let lab = lab.upgrade().unwrap();
                let source = &lab.source;
                match change {
                    ListChange::Inserted { item, .. } if item.count() == 7 => {
                        let len = source.len();
                        for _ in 0..3 {
                            source
                                .get(lab.random.below(len))
                                .unwrap()
                                .set_count(lab.count());
                        }
                        source.insert(lab.random.below(len + 1), lab.thing());
                    }
                    ListChange::Changed { item, .. } if item.count() == 8 => {
                        if let Some(at) = source.position(item) {
                            source.move_to(at, 0);
                        }
                    }
                    ListChange::Removed { .. } if source.len() > 2 => {
                        source.get(1).unwrap().set_count(lab.count());
                    }
                    _ => {}
                }
            }
        });
        let (limit, descending) = (Rc::new(Cell::new(6)), Rc::new(Cell::new(false)));
        let filtered = lab.source.filtered(keep(limit.get()));
        let sorted = filtered.sorted(order(descending.get()));
        // Change the parameters while the views deliver, before the copies hear the event.
        let _refilter = filtered.changed().subscribe({
            let (lab, filtered, limit) =
                (Rc::downgrade(&lab), Rc::downgrade(&filtered), limit.clone());
            move |change| {
                let lab = lab.upgrade().unwrap();
                if let ListChange::Inserted { .. } = change
                    && lab.random.below(8) == 0
                {
                    limit.set(3 + lab.random.below(7) as u32);
                    filtered.upgrade().unwrap().set_keep(keep(limit.get()));
                }
            }
        });
        let _resort = sorted.changed().subscribe({
            let (lab, sorted, descending) = (
                Rc::downgrade(&lab),
                Rc::downgrade(&sorted),
                descending.clone(),
            );
            move |change| {
                let lab = lab.upgrade().unwrap();
                if let ListChange::Moved { .. } = change
                    && lab.random.below(6) == 0
                {
                    descending.set(!descending.get());
                    sorted.upgrade().unwrap().set_order(order(descending.get()));
                }
            }
        });
        let watched = Watched::new(sorted.clone());
        let mapped = Watched::new(sorted.mapped(|thing: &Item| *thing.id()));
        let groups = WatchedGroups::new(filtered.grouped(keys));
        let concat = Watched::new(Concat::new(vec![sorted.clone(), filtered.clone()]));
        for step in 0..400 {
            lab.change(true);
            let kept = filter(lab.source.snapshot(), keep(limit.get()));
            let expected = sort(kept.clone(), order(descending.get()));
            watched.check(&expected, step);
            mapped.check(&ids(expected.clone()), step);
            groups.check(&group(&kept), step);
            concat.check(&[expected, kept].concat(), step);
        }
    }
}

#[test]
fn a_change_of_a_large_list_tests_one_item_and_compares_few() {
    let lab = Lab::new(7, 10_000);
    let (tests, compares, groupings) = (
        Rc::new(Cell::new(0)),
        Rc::new(Cell::new(0)),
        Rc::new(Cell::new(0)),
    );
    let filtered = lab.source.filtered({
        let tests = tests.clone();
        move |thing| {
            tests.set(tests.get() + 1);
            keep(8)(thing)
        }
    });
    let sorted = filtered.sorted({
        let compares = compares.clone();
        move |a, b| {
            compares.set(compares.get() + 1);
            order(false)(a, b)
        }
    });
    let grouped = sorted.grouped({
        let groupings = groupings.clone();
        move |thing| {
            groupings.set(groupings.get() + 1);
            keys(thing)
        }
    });
    let mapped = sorted.mapped(|thing: &Item| *thing.id());
    for step in 0..300 {
        for count in [&tests, &compares, &groupings] {
            count.set(0);
        }
        lab.change(false);
        assert!(tests.get() <= 1, "step {step}: {} tests", tests.get());
        assert!(
            compares.get() <= 40,
            "step {step}: {} compares",
            compares.get()
        );
        assert!(
            groupings.get() <= 1,
            "step {step}: {} groupings",
            groupings.get()
        );
    }
    let expected = sort(filter(lab.source.snapshot(), keep(8)), order(false));
    assert_eq!(sorted.snapshot(), expected);
    assert_eq!(mapped.snapshot(), ids(expected.clone()));
    let groups = group(&expected);
    for key in grouped.groups().keys() {
        assert_eq!(grouped.groups().get(&key).unwrap().snapshot(), groups[&key]);
    }
}

#[test]
fn filtered_reports_items_that_start_or_stop_passing() {
    let things: Vec<Item> = (0..4).map(Thing::new).collect();
    things[1].set_count(5);
    let source = ObservableVec::tracking();
    source.replace_all(things.clone());
    let view = source.filtered(keep(3));
    let (log, _subscription) = record(view.changed());
    things[1].set_count(1);
    things[2].set_count(7);
    things[3].set_count(2);
    source.move_to(3, 0);
    source.move_to(2, 3);
    assert_eq!(
        view.snapshot(),
        [&things[3], &things[0], &things[1]].map(Rc::clone)
    );
    assert_eq!(
        *log.borrow(),
        [
            ListChange::Inserted {
                at: 1,
                item: things[1].clone()
            },
            ListChange::Removed {
                at: 2,
                item: things[2].clone()
            },
            ListChange::Changed {
                at: 2,
                item: things[3].clone()
            },
            ListChange::Moved {
                from: 2,
                to: 0,
                item: things[3].clone()
            },
        ]
    );
}

#[test]
fn sorted_keeps_equal_items_in_the_source_order_and_moves_a_changed_item() {
    let things: Vec<Item> = (0..4).map(Thing::new).collect();
    let source = ObservableVec::tracking();
    source.replace_all(things.clone());
    let view = source.sorted(order(false));
    assert_eq!(ids(view.snapshot()), [0, 1, 2, 3]);
    let (log, _subscription) = record(view.changed());
    things[0].set_count(1);
    source.move_to(3, 0);
    assert_eq!(ids(view.snapshot()), [3, 1, 2, 0]);
    assert_eq!(
        *log.borrow(),
        [
            ListChange::Moved {
                from: 0,
                to: 3,
                item: things[0].clone()
            },
            ListChange::Changed {
                at: 3,
                item: things[0].clone()
            },
            ListChange::Moved {
                from: 2,
                to: 0,
                item: things[3].clone()
            },
        ]
    );
}

#[test]
fn mapped_makes_each_item_once() {
    let source = ObservableVec::tracking();
    source.replace_all((0..3).map(Thing::new).collect());
    let made = Rc::new(Cell::new(0));
    let view = source.mapped({
        let made = made.clone();
        move |thing: &Item| {
            made.set(made.get() + 1);
            Rc::new(*thing.id())
        }
    });
    let first = view.get(0).unwrap();
    source.move_to(0, 2);
    source.get(2).unwrap().set_count(4);
    source.insert(1, Thing::new(3));
    assert_eq!(made.get(), 4);
    assert!(Rc::ptr_eq(&view.get(3).unwrap(), &first));
}

#[test]
fn concat_shifts_the_places_of_later_lists() {
    let (first, second) = (ObservableVec::new(), ObservableVec::new());
    first.replace_all(vec![1, 2]);
    second.replace_all(vec![3, 4]);
    let view = first.concat(second.clone());
    let (log, _subscription) = record(view.changed());
    second.move_to(1, 0);
    first.remove_at(0);
    second.notify_changed(&3);
    second.replace_all(vec![5]);
    assert_eq!(view.snapshot(), [2, 5]);
    assert_eq!(
        *log.borrow(),
        [
            ListChange::Moved {
                from: 3,
                to: 2,
                item: 4
            },
            ListChange::Removed { at: 0, item: 1 },
            ListChange::Changed { at: 2, item: 3 },
            ListChange::Reset,
        ]
    );
}

#[test]
fn grouped_moves_items_between_groups_and_keeps_group_lists_over_a_reset() {
    let things: Vec<Item> = (0..3).map(Thing::new).collect();
    let source = ObservableVec::tracking();
    source.replace_all(things.clone());
    let view = source.grouped(keys);
    let zero = view.groups().get(&0).unwrap();
    assert_eq!(view.groups().keys(), [0, 10]);
    assert_eq!(zero.snapshot(), things);
    things[1].set_count(9);
    assert_eq!(zero.snapshot(), [&things[0], &things[2]].map(Rc::clone));
    things[0].set_count(1);
    things[2].set_count(5);
    assert_eq!(view.groups().keys(), [1, 11, 2]);
    assert!(zero.is_empty());
    things[1].set_count(4);
    let one = view.groups().get(&1).unwrap();
    source.replace_all(things.iter().rev().cloned().collect());
    assert!(Rc::ptr_eq(&view.groups().get(&1).unwrap(), &one));
    assert_eq!(one.snapshot(), [&things[1], &things[0]].map(Rc::clone));
    assert_eq!(view.groups().keys(), [2, 11, 1, 10]);
    assert!(zero.is_empty());
}

#[test]
fn dropping_a_view_ends_it() {
    let source = ObservableVec::tracking();
    source.replace_all(vec![Thing::new(0)]);
    let views: [Rc<dyn std::any::Any>; 5] = [
        source.filtered(keep(5)).sorted(order(false)),
        source.mapped(|thing: &Item| *thing.id()),
        source.concat(source.clone()),
        source.grouped(keys),
        source.filtered(keep(5)),
    ];
    let left: Vec<_> = views.iter().map(Rc::downgrade).collect();
    drop(views);
    assert!(left.iter().all(|view| view.upgrade().is_none()));
    assert!(!source.changed().has_listeners());
}
