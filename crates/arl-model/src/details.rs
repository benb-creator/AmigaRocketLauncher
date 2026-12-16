use std::rc::Rc;
use std::sync::Arc;

use arl_observable::{Notifier, ObservableVec, Prop, observable};

use crate::{
    ControlLine, Cover, Credit, Document, GameId, Image, KnownId, Link, Rating, Review, Sourced,
    Text, Video, Year,
};

/// Whether the full form of a game has been loaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DetailsState {
    Loading,
    Ready,
}

observable! {
    /// The full form of a game, for the details page; filled when loaded.
    pub struct Details: DetailsChange {
        game: GameId,
        state / set_state: DetailsState => State,
        description / set_description: Option<Sourced<Text>> => Description,
        /// Free text about the controls.
        control_text / set_control_text: Option<Arc<str>> => ControlText,
    }
    private {
        controls: Rc<ObservableVec<ControlLine>>,
        images: Rc<ObservableVec<Image>>,
        videos: Rc<ObservableVec<Video>>,
        documents: Rc<ObservableVec<Document>>,
        reviews: Rc<ObservableVec<Review>>,
        ratings: Rc<ObservableVec<Rating>>,
        links: Rc<ObservableVec<Link>>,
        credits: Rc<ObservableVec<Credit>>,
        candidates: Rc<ObservableVec<Candidate>>,
    }
}

impl Details {
    /// Empty details in the state `Loading`.
    pub fn new(game: GameId) -> Rc<Details> {
        Rc::new(Details {
            game,
            state: Prop::new(DetailsState::Loading),
            description: Prop::new(None),
            control_text: Prop::new(None),
            controls: ObservableVec::new(),
            images: ObservableVec::new(),
            videos: ObservableVec::new(),
            documents: ObservableVec::new(),
            reviews: ObservableVec::new(),
            ratings: ObservableVec::new(),
            links: ObservableVec::new(),
            credits: ObservableVec::new(),
            candidates: ObservableVec::new(),
            changed: Notifier::new(),
        })
    }

    pub fn controls(&self) -> &Rc<ObservableVec<ControlLine>> {
        &self.controls
    }

    pub fn images(&self) -> &Rc<ObservableVec<Image>> {
        &self.images
    }

    pub fn videos(&self) -> &Rc<ObservableVec<Video>> {
        &self.videos
    }

    pub fn documents(&self) -> &Rc<ObservableVec<Document>> {
        &self.documents
    }

    pub fn reviews(&self) -> &Rc<ObservableVec<Review>> {
        &self.reviews
    }

    pub fn ratings(&self) -> &Rc<ObservableVec<Rating>> {
        &self.ratings
    }

    pub fn links(&self) -> &Rc<ObservableVec<Link>> {
        &self.links
    }

    /// The providers whose data is shown.
    pub fn credits(&self) -> &Rc<ObservableVec<Credit>> {
        &self.credits
    }

    /// Games of the reference index this one might be, while the match is unsure.
    pub fn candidates(&self) -> &Rc<ObservableVec<Candidate>> {
        &self.candidates
    }
}

/// A game of the reference index offered as a match.
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub known: KnownId,
    pub title: Arc<str>,
    pub year: Option<Year>,
    pub publisher: Option<Arc<str>>,
    pub cover: Cover,
}
