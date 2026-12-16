use std::rc::Rc;

use serde::{Deserialize, Serialize};

use crate::{AmigaModel, ControlDevice, FilterId, Format, Game, GenreId, Kind, Language, Players};

/// What a filter tests (Strategy, one per filter).
pub trait Facet {
    fn id(&self) -> FilterId;
    /// All values this filter offers for the current library.
    fn values(&self, games: &[Rc<Game>]) -> Vec<FacetValue>;
    fn matches(&self, game: &Game, ticked: &[FacetValue]) -> bool;
}

/// One value of a filter.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FacetValue {
    Genre(GenreId),
    /// The first year of a decade.
    Decade(u16),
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
