// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::rc::Rc;
use std::sync::Arc;

use arl_model::{DownloadFailure, DownloadPhase, Game, Source};
use arl_observable::{ObservableVec, observable};

use crate::Context;

observable! {
    /// One download of an online game to a stick.
    pub struct Download: DownloadChange {
        game: Rc<Game>,
        target: Rc<Source>,
        bytes_total: Option<u64>,
        phase / set_phase: DownloadPhase => Phase,
        bytes_done / set_bytes_done: u64 => BytesDone,
        failure / set_failure: Option<DownloadFailure> => Failure,
        /// The text behind "Details".
        technical / set_technical: Option<Arc<str>> => Technical,
    }
}

/// Downloads online games to a stick: check, unpack where needed, add to the library.
pub struct Downloads {
    ctx: Context,
    list: Rc<ObservableVec<Rc<Download>>>,
}

impl Downloads {
    pub fn new(ctx: &Context) -> Rc<Downloads> {
        Rc::new(Downloads { ctx: ctx.clone(), list: ObservableVec::new() })
    }

    pub fn list(&self) -> &Rc<ObservableVec<Rc<Download>>> {
        &self.list
    }

    pub fn of(&self, game: &Rc<Game>) -> Option<Rc<Download>> {
        todo!()
    }

    pub fn start(&self, game: &Rc<Game>) -> Rc<Download> {
        todo!()
    }

    pub fn cancel(&self, download: &Rc<Download>) {
        todo!()
    }

    pub fn retry(&self, download: &Rc<Download>) {
        todo!()
    }

    /// Removes an ended download from the list.
    pub fn dismiss(&self, download: &Rc<Download>) {
        todo!()
    }

    /// Deletes the files of a downloaded game.
    pub fn delete_files(&self, game: &Rc<Game>) {
        todo!()
    }
}
