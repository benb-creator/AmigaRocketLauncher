use std::cmp::Ordering;

use serde::{Deserialize, Serialize};

use crate::{
    AmigaModel, CategoryName, Classifier, ControlDevice, ControlsClassifier, Format, Game,
    GameChange, GenreClassifier, GenreId, Kind, KindClassifier, Language, ModelClassifier, Players,
    PlayersClassifier, Year,
};

/// What a filter tests (Strategy, one per filter).
pub trait Facet {
    /// The values of this filter that the game has; a value may come more than once.
    fn values(&self, game: &Game) -> Vec<FacetValue>;
    /// True if this change of a game can change its values.
    fn affected_by(&self, change: &GameChange) -> bool;
    /// The order of two values in the filter's list.
    fn order(&self, a: &FacetValue, b: &FacetValue) -> Ordering;
    /// True if the game has one of the ticked values.
    fn matches(&self, game: &Game, ticked: &[FacetValue]) -> bool {
        let values = self.values(game);
        ticked.iter().any(|value| values.contains(value))
    }
}

/// One value of a filter.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FacetValue {
    Genre(GenreId),
    /// The first year of a decade.
    Decade(u16),
    /// One year, for the "From" / "To" rows of the year filter.
    Year(Year),
    Players(Players),
    Model(AmigaModel),
    Control(ControlDevice),
    /// At least this many stars.
    Stars(u8),
    Format(Format),
    Language(Language),
    Kind(Kind),
    /// The only value of the yes/no filters (favourites only, never played, has manual).
    Yes,
}

/// Genres nested like the genre tree: a game has its primary and secondary genres and the genres
/// above them; without a primary genre it has "unknown", as in the tree.
pub struct GenreFacet;

impl Facet for GenreFacet {
    fn values(&self, game: &Game) -> Vec<FacetValue> {
        let primary = game
            .genre()
            .unwrap_or_else(|| GenreId(GenreClassifier::UNKNOWN.into()));
        let secondary = game.genres();
        let mut values = Vec::new();
        for genre in std::iter::once(&primary).chain(secondary.iter()) {
            let ends = genre.0.match_indices('/').map(|(at, _)| at);
            for end in ends.chain([genre.0.len()]) {
                values.push(FacetValue::Genre(GenreId(genre.0[..end].into())));
            }
        }
        values
    }

    fn affected_by(&self, change: &GameChange) -> bool {
        matches!(change, GameChange::Genre | GameChange::Genres)
    }

    /// The order of the genre tree, a genre before those below it.
    fn order(&self, a: &FacetValue, b: &FacetValue) -> Ordering {
        let (FacetValue::Genre(a), FacetValue::Genre(b)) = (a, b) else {
            return Ordering::Equal;
        };
        GenreClassifier.order(
            &CategoryName::Genre(a.clone()),
            &CategoryName::Genre(b.clone()),
        )
    }
}

/// The decade of a game and its year; a decade is listed before its years.
pub struct YearFacet;

impl Facet for YearFacet {
    fn values(&self, game: &Game) -> Vec<FacetValue> {
        game.year().map_or_else(Vec::new, |year| {
            vec![
                FacetValue::Decade(year.0 - year.0 % 10),
                FacetValue::Year(year),
            ]
        })
    }

    fn affected_by(&self, change: &GameChange) -> bool {
        *change == GameChange::Year
    }

    fn order(&self, a: &FacetValue, b: &FacetValue) -> Ordering {
        let key = |value: &FacetValue| match value {
            FacetValue::Decade(decade) => (*decade, 0),
            FacetValue::Year(year) => (year.0 - year.0 % 10, year.0 + 1),
            _ => (0, 0),
        };
        key(a).cmp(&key(b))
    }
}

pub struct PlayersFacet;

impl Facet for PlayersFacet {
    fn values(&self, game: &Game) -> Vec<FacetValue> {
        game.players()
            .map(FacetValue::Players)
            .into_iter()
            .collect()
    }

    fn affected_by(&self, change: &GameChange) -> bool {
        *change == GameChange::Players
    }

    fn order(&self, a: &FacetValue, b: &FacetValue) -> Ordering {
        let (FacetValue::Players(a), FacetValue::Players(b)) = (a, b) else {
            return Ordering::Equal;
        };
        PlayersClassifier.order(&CategoryName::Players(*a), &CategoryName::Players(*b))
    }
}

/// The models grouped as in the Amiga model tree: A500 (also A500+ and A600), A1200 (also
/// A4000), CD32, CDTV.
pub struct ModelFacet;

impl Facet for ModelFacet {
    fn values(&self, game: &Game) -> Vec<FacetValue> {
        let models = game.models();
        let nodes = models.iter().map(|&model| match model {
            AmigaModel::A500 | AmigaModel::A500Plus | AmigaModel::A600 => AmigaModel::A500,
            AmigaModel::A1200 | AmigaModel::A4000 => AmigaModel::A1200,
            AmigaModel::Cd32 | AmigaModel::Cdtv => model,
        });
        nodes.map(FacetValue::Model).collect()
    }

    fn affected_by(&self, change: &GameChange) -> bool {
        *change == GameChange::Models
    }

    fn order(&self, a: &FacetValue, b: &FacetValue) -> Ordering {
        let (FacetValue::Model(a), FacetValue::Model(b)) = (a, b) else {
            return Ordering::Equal;
        };
        ModelClassifier.order(&CategoryName::Model(*a), &CategoryName::Model(*b))
    }
}

/// The controls grouped as in the Controls tree: the CD32 pad counts as joystick.
pub struct ControlsFacet;

impl Facet for ControlsFacet {
    fn values(&self, game: &Game) -> Vec<FacetValue> {
        let controls = game.controls();
        let nodes = controls.iter().map(|&control| match control {
            ControlDevice::Cd32Pad => ControlDevice::Joystick,
            _ => control,
        });
        nodes.map(FacetValue::Control).collect()
    }

    fn affected_by(&self, change: &GameChange) -> bool {
        *change == GameChange::Controls
    }

    fn order(&self, a: &FacetValue, b: &FacetValue) -> Ordering {
        let (FacetValue::Control(a), FacetValue::Control(b)) = (a, b) else {
            return Ordering::Equal;
        };
        ControlsClassifier.order(&CategoryName::Control(*a), &CategoryName::Control(*b))
    }
}

/// 3+ and 4+ stars.
pub struct RatingFacet;

impl Facet for RatingFacet {
    fn values(&self, game: &Game) -> Vec<FacetValue> {
        let rating = game.rating().unwrap_or(0.0);
        [3, 4]
            .into_iter()
            .filter(|&stars| rating >= f32::from(stars))
            .map(FacetValue::Stars)
            .collect()
    }

    fn affected_by(&self, change: &GameChange) -> bool {
        *change == GameChange::Rating
    }

    fn order(&self, a: &FacetValue, b: &FacetValue) -> Ordering {
        let (FacetValue::Stars(a), FacetValue::Stars(b)) = (a, b) else {
            return Ordering::Equal;
        };
        a.cmp(b)
    }
}

/// The formats of all copies: WHDLoad, floppy, CD, hard file.
pub struct FormatFacet;

impl Facet for FormatFacet {
    fn values(&self, game: &Game) -> Vec<FacetValue> {
        game.formats()
            .iter()
            .map(|&format| FacetValue::Format(format))
            .collect()
    }

    fn affected_by(&self, change: &GameChange) -> bool {
        *change == GameChange::Formats
    }

    fn order(&self, a: &FacetValue, b: &FacetValue) -> Ordering {
        let rank = |value: &FacetValue| match value {
            FacetValue::Format(Format::Whdload) => 0,
            FacetValue::Format(Format::Floppy) => 1,
            FacetValue::Format(Format::Cd) => 2,
            _ => 3,
        };
        rank(a).cmp(&rank(b))
    }
}

/// Languages by code.
pub struct LanguageFacet;

impl Facet for LanguageFacet {
    fn values(&self, game: &Game) -> Vec<FacetValue> {
        let languages = game.languages();
        languages
            .iter()
            .map(|&language| FacetValue::Language(language))
            .collect()
    }

    fn affected_by(&self, change: &GameChange) -> bool {
        *change == GameChange::Languages
    }

    fn order(&self, a: &FacetValue, b: &FacetValue) -> Ordering {
        let (FacetValue::Language(a), FacetValue::Language(b)) = (a, b) else {
            return Ordering::Equal;
        };
        a.cmp(b)
    }
}

/// Games, applications, demos, disk magazines.
pub struct KindFacet;

impl Facet for KindFacet {
    fn values(&self, game: &Game) -> Vec<FacetValue> {
        vec![FacetValue::Kind(game.kind())]
    }

    fn affected_by(&self, change: &GameChange) -> bool {
        *change == GameChange::Kind
    }

    fn order(&self, a: &FacetValue, b: &FacetValue) -> Ordering {
        let (FacetValue::Kind(a), FacetValue::Kind(b)) = (a, b) else {
            return Ordering::Equal;
        };
        KindClassifier.order(&CategoryName::Kind(*a), &CategoryName::Kind(*b))
    }
}

/// Favourites only.
pub struct FavouriteFacet;

impl Facet for FavouriteFacet {
    fn values(&self, game: &Game) -> Vec<FacetValue> {
        game.favourite()
            .then_some(FacetValue::Yes)
            .into_iter()
            .collect()
    }

    fn affected_by(&self, change: &GameChange) -> bool {
        *change == GameChange::Favourite
    }

    fn order(&self, _a: &FacetValue, _b: &FacetValue) -> Ordering {
        Ordering::Equal
    }
}

/// Games never started, as the "Recently played" tree sees them.
pub struct NeverPlayedFacet;

impl Facet for NeverPlayedFacet {
    fn values(&self, game: &Game) -> Vec<FacetValue> {
        game.last_played()
            .is_none()
            .then_some(FacetValue::Yes)
            .into_iter()
            .collect()
    }

    fn affected_by(&self, change: &GameChange) -> bool {
        *change == GameChange::LastPlayed
    }

    fn order(&self, _a: &FacetValue, _b: &FacetValue) -> Ordering {
        Ordering::Equal
    }
}

pub struct ManualFacet;

impl Facet for ManualFacet {
    fn values(&self, game: &Game) -> Vec<FacetValue> {
        game.has_manual()
            .then_some(FacetValue::Yes)
            .into_iter()
            .collect()
    }

    fn affected_by(&self, change: &GameChange) -> bool {
        *change == GameChange::HasManual
    }

    fn order(&self, _a: &FacetValue, _b: &FacetValue) -> Ordering {
        Ordering::Equal
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;
    use std::sync::Arc;

    use super::*;
    use crate::GameRow;
    use crate::library::tests::{game_row, key};

    fn game(edit: impl FnOnce(&mut GameRow)) -> Rc<Game> {
        let mut row = game_row(1, key("Agony"), "Agony");
        edit(&mut row);
        Game::new(row)
    }

    fn genre(id: &str) -> FacetValue {
        FacetValue::Genre(GenreId(id.into()))
    }

    #[test]
    fn genres_are_nested() {
        let shmup = game(|row| {
            row.genre = Some(GenreId("shooter/shmup/horizontal".into()));
            row.genres = Arc::from([GenreId("shooter/run-and-gun".into())]);
        });
        let values = GenreFacet.values(&shmup);
        for id in [
            "shooter",
            "shooter/shmup",
            "shooter/shmup/horizontal",
            "shooter/run-and-gun",
        ] {
            assert!(values.contains(&genre(id)), "{id}");
        }
        assert!(GenreFacet.matches(&shmup, &[genre("puzzle"), genre("shooter/run-and-gun")]));
        assert!(!GenreFacet.matches(&shmup, &[genre("shooter/shmup/vertical")]));
        assert!(!GenreFacet.matches(&shmup, &[]));
        assert_eq!(GenreFacet.values(&game(|_| {})), [genre("unknown")]);

        assert_eq!(
            GenreFacet.order(&genre("shooter"), &genre("shooter/shmup")),
            Ordering::Less
        );
        assert_eq!(
            GenreFacet.order(&genre("platform"), &genre("shooter")),
            Ordering::Less
        );
    }

    #[test]
    fn values_of_the_other_facets() {
        let game = game(|row| {
            row.year = Some(Year(1991));
            row.players = Some(Players::TwoTogether);
            row.models = Arc::from([AmigaModel::A600, AmigaModel::A500, AmigaModel::A4000]);
            row.controls = Arc::from([ControlDevice::Cd32Pad, ControlDevice::Mouse]);
            row.rating = Some(3.5);
            row.formats = Arc::from([Format::Whdload, Format::Floppy, Format::Floppy]);
            row.languages = Arc::from([Language(*b"de"), Language(*b"de")]);
            row.kind = Kind::Demo;
            row.has_manual = true;
        });
        assert_eq!(
            YearFacet.values(&game),
            [FacetValue::Decade(1990), FacetValue::Year(Year(1991))]
        );
        assert_eq!(
            ModelFacet.values(&game),
            [
                FacetValue::Model(AmigaModel::A500),
                FacetValue::Model(AmigaModel::A500),
                FacetValue::Model(AmigaModel::A1200)
            ]
        );
        assert_eq!(
            ControlsFacet.values(&game),
            [
                FacetValue::Control(ControlDevice::Joystick),
                FacetValue::Control(ControlDevice::Mouse)
            ]
        );
        assert_eq!(RatingFacet.values(&game), [FacetValue::Stars(3)]);
        assert!(
            FormatFacet
                .values(&game)
                .contains(&FacetValue::Format(Format::Floppy))
        );
        assert_eq!(
            LanguageFacet.values(&game)[0],
            FacetValue::Language(Language(*b"de"))
        );
        assert_eq!(KindFacet.values(&game), [FacetValue::Kind(Kind::Demo)]);
        assert!(FavouriteFacet.values(&game).is_empty());
        assert_eq!(NeverPlayedFacet.values(&game), [FacetValue::Yes]);
        assert_eq!(ManualFacet.values(&game), [FacetValue::Yes]);
        assert!(YearFacet.affected_by(&GameChange::Year));
        assert!(!YearFacet.affected_by(&GameChange::Kind));

        let year = |year: u16| FacetValue::Year(Year(year));
        let mut values = vec![
            year(1991),
            FacetValue::Decade(1990),
            year(1989),
            FacetValue::Decade(1980),
        ];
        values.sort_by(|a, b| YearFacet.order(a, b));
        assert_eq!(
            values,
            [
                FacetValue::Decade(1980),
                year(1989),
                FacetValue::Decade(1990),
                year(1991)
            ]
        );
        assert_eq!(
            FormatFacet.order(
                &FacetValue::Format(Format::Cd),
                &FacetValue::Format(Format::Whdload)
            ),
            Ordering::Greater
        );
    }
}
