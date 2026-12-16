use std::cmp::Ordering;

use serde::{Deserialize, Serialize};

use crate::{Game, Timestamp, Year};

/// An order of the grid; remembered per tree.
///
/// Every order is total: equal keys fall back to the title, then to the game id. The key of the
/// index sections comes first, so each section is one run of entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SortOrder {
    TitleAz,
    TitleZa,
    YearOldest,
    YearNewest,
    BestRated,
    RecentlyAdded,
    RecentlyPlayed,
    MostPlayed,
}

impl SortOrder {
    pub fn all() -> &'static [SortOrder] {
        &[
            SortOrder::TitleAz,
            SortOrder::TitleZa,
            SortOrder::YearOldest,
            SortOrder::YearNewest,
            SortOrder::BestRated,
            SortOrder::RecentlyAdded,
            SortOrder::RecentlyPlayed,
            SortOrder::MostPlayed,
        ]
    }

    pub fn compare(self, a: &Game, b: &Game) -> Ordering {
        // Unknown values go last in both directions.
        fn known<T>(a: Option<T>, b: Option<T>, order: impl Fn(T, T) -> Ordering) -> Ordering {
            match (a, b) {
                (Some(a), Some(b)) => order(a, b),
                (a, b) => a.is_none().cmp(&b.is_none()),
            }
        }
        let order = match self {
            SortOrder::TitleAz => return Self::by_title(a, b),
            SortOrder::TitleZa => return Self::by_title(b, a),
            SortOrder::YearOldest => known(a.year(), b.year(), |a, b| a.cmp(&b)),
            SortOrder::YearNewest => known(a.year(), b.year(), |a, b| b.cmp(&a)),
            SortOrder::BestRated => known(a.rating(), b.rating(), |a, b| b.total_cmp(&a)),
            SortOrder::RecentlyAdded => b.added().cmp(&a.added()),
            SortOrder::RecentlyPlayed => known(a.last_played(), b.last_played(), |a, b| b.cmp(&a)),
            SortOrder::MostPlayed => b.play_count().cmp(&a.play_count()),
        };
        order.then_with(|| Self::by_title(a, b))
    }

    /// The index section of the game in this order; none for orders without an index and for
    /// games without the value (they come last).
    pub fn section_of(self, game: &Game, now: Timestamp) -> Option<SectionLabel> {
        let age = |when: Timestamp| {
            const DAY: i64 = 24 * 60 * 60;
            match now.0 - when.0 {
                age if age < DAY => SectionLabel::Today,
                age if age < 7 * DAY => SectionLabel::ThisWeek,
                age if age < 30 * DAY => SectionLabel::ThisMonth,
                _ => SectionLabel::Earlier,
            }
        };
        match self {
            SortOrder::TitleAz | SortOrder::TitleZa => Some(
                initial(&game.sort_title()).map_or(SectionLabel::Digits, |c| {
                    SectionLabel::Letter(c.to_ascii_uppercase())
                }),
            ),
            SortOrder::YearOldest | SortOrder::YearNewest => game.year().map(SectionLabel::Year),
            SortOrder::BestRated => game
                .rating()
                .map(|rating| SectionLabel::Stars(rating.clamp(0.0, 5.0) as u8)),
            SortOrder::RecentlyAdded => Some(age(game.added())),
            SortOrder::RecentlyPlayed => game.last_played().map(age),
            SortOrder::MostPlayed => None,
        }
    }

    /// Titles A–Z: "#" first, then by initial, by the folded sort title, the title, the id.
    fn by_title(a: &Game, b: &Game) -> Ordering {
        let (sa, sb) = (a.sort_title(), b.sort_title());
        initial(&sa)
            .cmp(&initial(&sb))
            .then_with(|| fold_cmp(&sa, &sb))
            .then_with(|| a.title().cmp(&b.title()))
            .then_with(|| a.id().cmp(b.id()))
    }
}

/// The label of an index section.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SectionLabel {
    Letter(char),
    /// "#": titles that start with a digit or sign.
    Digits,
    Year(Year),
    /// Star band: 5, 4, 3 … and up.
    Stars(u8),
    Today,
    ThisWeek,
    ThisMonth,
    Earlier,
}

/// One index section: its label and the index of its first entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Section {
    pub label: SectionLabel,
    pub first: usize,
}

/// Compares two texts without case and accents ("É" as "e").
pub(crate) fn fold_cmp(a: &str, b: &str) -> Ordering {
    a.chars().map(fold).cmp(b.chars().map(fold))
}

/// The letter a title is listed under: the first letter or digit, folded; none for a digit,
/// a sign or a letter outside A–Z.
fn initial(title: &str) -> Option<char> {
    let first = title.chars().map(fold).find(|c| c.is_alphanumeric())?;
    first.is_ascii_lowercase().then_some(first)
}

/// A character in lower case and without accent, for the Latin-1 letters.
fn fold(c: char) -> char {
    if c.is_ascii() {
        return c.to_ascii_lowercase();
    }
    match c {
        'à'..='æ' | 'À'..='Æ' => 'a',
        'ç' | 'Ç' => 'c',
        'è'..='ë' | 'È'..='Ë' => 'e',
        'ì'..='ï' | 'Ì'..='Ï' => 'i',
        'ð' | 'Ð' => 'd',
        'ñ' | 'Ñ' => 'n',
        'ò'..='ö' | 'ø' | 'Ò'..='Ö' | 'Ø' => 'o',
        'ù'..='ü' | 'Ù'..='Ü' => 'u',
        'ý' | 'ÿ' | 'Ý' => 'y',
        'ß' => 's',
        _ => c.to_lowercase().next().unwrap_or(c),
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;
    use crate::library::tests::{game_row, key};

    fn game(id: u32, title: &str, edit: impl FnOnce(&mut crate::GameRow)) -> Rc<Game> {
        let mut row = game_row(id, key(title), title);
        row.sort_title = title.into();
        edit(&mut row);
        Game::new(row)
    }

    fn sorted(order: SortOrder, games: &[Rc<Game>]) -> Vec<u32> {
        let mut games = games.to_vec();
        games.sort_by(|a, b| order.compare(a, b));
        games.iter().map(|game| game.id().0).collect()
    }

    #[test]
    fn titles_fold_case_and_accents_and_signs_come_first() {
        let games = [
            game(1, "fire and ice", |_| {}),
            game(2, "Ègypte", |_| {}),
            game(3, "Dune", |_| {}),
            game(4, "1943", |_| {}),
            game(5, "'Allo 'Allo", |_| {}),
            game(6, "Agony", |_| {}),
            game(7, "Agony", |_| {}),
        ];
        assert_eq!(sorted(SortOrder::TitleAz, &games), [4, 5, 6, 7, 3, 2, 1]);
        assert_eq!(sorted(SortOrder::TitleZa, &games), [1, 2, 3, 7, 6, 5, 4]);
        let now = Timestamp(0);
        let label = |id: usize| SortOrder::TitleAz.section_of(&games[id - 1], now);
        assert_eq!(label(4), Some(SectionLabel::Digits));
        assert_eq!(label(5), Some(SectionLabel::Letter('A')));
        assert_eq!(label(2), Some(SectionLabel::Letter('E')));
    }

    #[test]
    fn unknown_values_go_last() {
        let games = [
            game(1, "A", |row| row.year = None),
            game(2, "B", |row| row.year = Some(Year(1991))),
            game(3, "C", |row| row.year = Some(Year(1989))),
        ];
        assert_eq!(sorted(SortOrder::YearOldest, &games), [3, 2, 1]);
        assert_eq!(sorted(SortOrder::YearNewest, &games), [2, 3, 1]);
        assert_eq!(
            SortOrder::YearOldest.section_of(&games[0], Timestamp(0)),
            None
        );

        let games = [
            game(1, "A", |row| row.rating = None),
            game(2, "B", |row| row.rating = Some(4.5)),
            game(3, "C", |row| row.rating = Some(5.0)),
            game(4, "D", |row| row.last_played = Some(Timestamp(10))),
        ];
        assert_eq!(sorted(SortOrder::BestRated, &games), [3, 2, 1, 4]);
        assert_eq!(sorted(SortOrder::RecentlyPlayed, &games), [4, 1, 2, 3]);
        let stars = |at: usize| SortOrder::BestRated.section_of(&games[at], Timestamp(0));
        assert_eq!(
            (stars(0), stars(1), stars(2)),
            (
                None,
                Some(SectionLabel::Stars(4)),
                Some(SectionLabel::Stars(5))
            )
        );
    }

    #[test]
    fn counts_and_dates() {
        const DAY: i64 = 24 * 60 * 60;
        let now = Timestamp(100 * DAY);
        let added = |id: u32, age: i64, plays: u32| {
            game(id, "A", move |row| {
                row.added = Timestamp(now.0 - age);
                row.play_count = plays;
            })
        };
        let games = [
            added(1, 40 * DAY, 3),
            added(2, 2 * DAY, 0),
            added(3, 3600, 9),
            added(4, 6 * DAY, 3),
            added(5, 29 * DAY, 1),
        ];
        assert_eq!(sorted(SortOrder::RecentlyAdded, &games), [3, 2, 4, 5, 1]);
        assert_eq!(sorted(SortOrder::MostPlayed, &games), [3, 1, 4, 5, 2]);
        let labels: Vec<_> = games
            .iter()
            .map(|game| SortOrder::RecentlyAdded.section_of(game, now).unwrap())
            .collect();
        use SectionLabel::*;
        assert_eq!(labels, [Earlier, ThisWeek, Today, ThisWeek, ThisMonth]);
        assert!(
            games
                .iter()
                .all(|game| SortOrder::MostPlayed.section_of(game, now).is_none())
        );
    }
}
