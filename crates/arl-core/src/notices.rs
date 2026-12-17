use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use arl_emulator::WhdloadFailure;
use arl_model::{DownloadFailure, Game, Kickstart, Source};
use arl_observable::{Notifier, Observable, ObservableVec, Prop, observable};

use crate::{Download, EjectRefusal, PrepResult};

/// Toasts and dialogs the logic asks for, and questions that need an answer.
pub struct Notices {
    events: Notifier<Notice>,
    prompts: Rc<ObservableVec<Rc<Prompt>>>,
}

impl Notices {
    pub fn new() -> Rc<Notices> {
        Rc::new(Notices {
            events: Notifier::new(),
            prompts: ObservableVec::new(),
        })
    }

    pub fn events(&self) -> &Notifier<Notice> {
        &self.events
    }

    /// Open questions; a prompt leaves the list when it is answered.
    pub fn prompts(&self) -> &Rc<ObservableVec<Rc<Prompt>>> {
        &self.prompts
    }

    /// Tells the UI; the technical text is logged.
    pub fn emit(&self, notice: Notice) {
        if let Some(technical) = &notice.technical {
            log::info!("{:?}: {technical}", notice.kind);
        }
        self.events.emit(notice);
    }

    /// Asks the UI; the prompt leaves `prompts()` when it is answered.
    pub fn add_prompt(&self, prompt: Rc<Prompt>) {
        let prompts = Rc::downgrade(&self.prompts);
        let asked = Rc::downgrade(&prompt);
        prompt.changed().attach(move |change| {
            if let (PromptChange::Answered, Some(prompts), Some(prompt)) =
                (change, prompts.upgrade(), asked.upgrade())
            {
                prompts.remove(&prompt);
            }
        });
        self.prompts.push(prompt);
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
    SourceConnected {
        name: Arc<str>,
    },
    /// A stick that is not scanned until the user chooses it (a desktop); offers `UseStick`.
    StickOffered {
        name: Arc<str>,
    },
    ScanFinished {
        name: Arc<str>,
        games: u32,
        new: u32,
    },
    /// `hidden`: games that are no longer shown.
    SourceRemoved {
        name: Arc<str>,
        hidden: u32,
    },
    SourceRemovedWhileWriting {
        name: Arc<str>,
    },
    DownloadFinished {
        game: Rc<Game>,
    },
    DownloadFailed {
        game: Rc<Game>,
        failure: DownloadFailure,
    },
    MetadataFinished {
        updated: u32,
        not_found: u32,
    },
    EjectDone {
        name: Arc<str>,
    },
    EjectRefused {
        name: Arc<str>,
        reason: EjectRefusal,
    },
    /// `source`: the name of the source the ROM was found on.
    RomFound {
        version: Kickstart,
        source: Arc<str>,
    },
    /// ROMs found in `THEA1200/Kickstarts/`: the one-time note about their licence.
    Thea1200Roms,
    SourceOffline {
        name: Arc<str>,
    },
    /// An online source answered, but its list could not be read; offers `UpdateList`.
    ListFailed {
        name: Arc<str>,
    },
    WhdloadFetchFailed {
        reason: WhdloadFailure,
    },
    /// A stick was prepared for the THEA1200: what it got, and for ARL the steps that come once.
    StickPrepared {
        name: Arc<str>,
        result: Rc<PrepResult>,
    },
    /// The stick was pulled while it was being prepared; it is not ready.
    RemovedWhilePreparing {
        name: Arc<str>,
    },
    /// ARL's own file (settings, session) could not be written.
    NotSaved {
        path: Arc<Path>,
    },
    Other {
        what: Arc<str>,
    },
}

/// A button a notice offers.
#[derive(Clone, Debug)]
pub enum NoticeAction {
    ShowGame(Rc<Game>),
    RetryDownload(Rc<Download>),
    ShowActivity,
    GetRoms,
    /// Scans an offered stick (`Sources::offered`).
    UseStick(Rc<Source>),
    /// Fetches the list of an online source again (`Online::update`).
    UpdateList(Rc<Source>),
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

    /// The first answer counts; later ones are ignored.
    pub fn answer(&self, choice: PromptChoice) {
        let Some(then) = self.then.borrow_mut().take() else {
            return;
        };
        self.set_answered(true);
        then(choice);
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

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use arl_observable::List;

    use super::*;

    #[test]
    fn an_answered_prompt_leaves_the_list_and_continues_once() {
        let notices = Notices::new();
        let answers = Rc::new(Cell::new(0));
        let prompt = Prompt::new(PromptKind::RebuildDatabase, {
            let answers = answers.clone();
            move |choice| {
                assert_eq!(choice, PromptChoice::Rebuild);
                answers.set(answers.get() + 1);
            }
        });
        notices.add_prompt(prompt.clone());
        assert_eq!(notices.prompts().snapshot(), std::slice::from_ref(&prompt));
        prompt.answer(PromptChoice::Rebuild);
        prompt.answer(PromptChoice::Cancel);
        assert_eq!(answers.get(), 1);
        assert!(prompt.answered());
        assert!(notices.prompts().is_empty());
    }

    #[test]
    fn emitted_notices_reach_the_listeners() {
        let notices = Notices::new();
        let heard = Rc::new(Cell::new(false));
        let _subscription = notices.events().subscribe({
            let heard = heard.clone();
            move |notice: &Notice| heard.set(matches!(notice.kind, NoticeKind::Thea1200Roms))
        });
        notices.emit(Notice {
            kind: NoticeKind::Thea1200Roms,
            technical: None,
            actions: Vec::new(),
        });
        assert!(heard.get());
    }
}
