// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::cmp::Ordering;

use serde::{Deserialize, Serialize};

use crate::{Game, Timestamp, Year};

/// An order of the grid; remembered per tree.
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
        todo!()
    }

    /// The index section of the game in this order; none for orders without an index.
    pub fn section_of(self, game: &Game, now: Timestamp) -> Option<SectionLabel> {
        todo!()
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
