// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use arl_emulator::WhdloadFailure;
use arl_model::{DownloadFailure, Game, Kickstart, Source};
use arl_observable::{Notifier, ObservableVec, Prop, observable};

use crate::{Download, EjectRefusal};

/// Toasts and dialogs the logic asks for, and questions that need an answer.
pub struct Notices {
    events: Notifier<Notice>,
    prompts: Rc<ObservableVec<Rc<Prompt>>>,
}

impl Notices {
    pub fn new() -> Rc<Notices> {
        Rc::new(Notices { events: Notifier::new(), prompts: ObservableVec::new() })
    }

    pub fn events(&self) -> &Notifier<Notice> {
        &self.events
    }

    /// Open questions; a prompt leaves the list when it is answered.
    pub fn prompts(&self) -> &Rc<ObservableVec<Rc<Prompt>>> {
        &self.prompts
    }
}

/// Something the user should hear of; the UI chooses toast or dialog by kind and writes the words.
#[derive(Clone, Debug)]
pub struct Notice {
    pub kind: NoticeKind,
    /// The text behind "Details".
    pub technical: Option<Arc<str>>,
    pub actions: Vec<NoticeAction>,
}

/// What happened.
#[derive(Clone, Debug)]
pub enum NoticeKind {
    SourceConnected { name: Arc<str> },
    ScanFinished { name: Arc<str>, games: u32, new: u32 },
    /// `hidden`: games that are no longer shown.
    SourceRemoved { name: Arc<str>, hidden: u32 },
    SourceRemovedWhileWriting { name: Arc<str> },
    DownloadFinished { game: Rc<Game> },
    DownloadFailed { game: Rc<Game>, failure: DownloadFailure },
    MetadataFinished { updated: u32, not_found: u32 },
    EjectDone { name: Arc<str> },
    EjectRefused { name: Arc<str>, reason: EjectRefusal },
    /// `source`: the name of the source the ROM was found on.
    RomFound { version: Kickstart, source: Arc<str> },
    /// ROMs found in `THEA1200/Kickstarts/`: the one-time note about their licence.
    Thea1200Roms,
    SourceOffline { name: Arc<str> },
    WhdloadFetchFailed { reason: WhdloadFailure },
    Other { what: Arc<str> },
}

/// A button a notice offers.
#[derive(Clone, Debug)]
pub enum NoticeAction {
    ShowGame(Rc<Game>),
    RetryDownload(Rc<Download>),
    ShowActivity,
    GetRoms,
}

observable! {
    /// A question the logic needs answered to go on.
    pub struct Prompt: PromptChange {
        kind: PromptKind,
        answered / set_answered: bool => Answered,
    }
    private {
        then: RefCell<Option<Box<dyn FnOnce(PromptChoice)>>>,
    }
}

impl Prompt {
    /// `then` continues the operation with the answer.
    pub fn new(kind: PromptKind, then: impl FnOnce(PromptChoice) + 'static) -> Rc<Prompt> {
        Rc::new(Prompt {
            kind,
            answered: Prop::new(false),
            then: RefCell::new(Some(Box::new(then))),
            changed: Notifier::new(),
        })
    }

    pub fn answer(&self, choice: PromptChoice) {
        todo!()
    }
}

/// What a prompt asks.
#[derive(Clone, Debug, PartialEq)]
pub enum PromptKind {
    /// Several writable sources and no download target set.
    ChooseDownloadTarget(Vec<Rc<Source>>),
    RebuildDatabase,
}

/// An answer to a prompt.
#[derive(Clone, Debug, PartialEq)]
pub enum PromptChoice {
    Target(Rc<Source>),
    Rebuild,
    Cancel,
}
