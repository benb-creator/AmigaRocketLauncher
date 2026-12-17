//! What the logic tells, in words: toasts for sticks and ROMs (`ux.md` 2.12), and the dialogs when a
//! game cannot start or did not start (`ux.md` 2.7).

use std::cell::{Cell, RefCell};
use std::mem;
use std::rc::Rc;

use arl_core::{
    App, LaunchCheck, LaunchOutcome, Notice, NoticeAction, NoticeKind, Notices, StartFailure,
};
use arl_media::Colour;
use arl_model::Game;
use arl_observable::Subscription;

use crate::bind::Frames;
use crate::screen::details::Named;
use crate::screen::{Host, Navigator, ToastAction, Transition};
use crate::texts::{Texts, Word};
use crate::texture::Icon;
use crate::theme;
use crate::widget::dialog::Dialog;
use crate::widget::download_button::DownloadWords;

/// Shows the notices of the logic as toasts, or as a dialog where the user must hear of it. The loop that holds
/// the navigator calls `update` each pass.
pub struct NoticeView {
    /// Heard since the last update, oldest first.
    heard: Rc<RefCell<Vec<Notice>>>,
    /// For the offers of a stick and of a list to fetch again; without, offers are plain toasts.
    app: Option<Rc<App>>,
    _subscription: Subscription,
}

impl NoticeView {
    /// The dialog after a launch shows at most this many lines of the emulator's log.
    const LOG_LINES: usize = 8;

    pub fn new(notices: &Notices, frames: &Frames, app: Option<Rc<App>>) -> NoticeView {
        let heard: Rc<RefCell<Vec<Notice>>> = Rc::default();
        let subscription = notices.events().subscribe({
            let (heard, frames) = (heard.clone(), frames.clone());
            move |notice: &Notice| {
                heard.borrow_mut().push(notice.clone());
                frames.request();
            }
        });
        NoticeView {
            heard,
            app,
            _subscription: subscription,
        }
    }

    /// Shows the notices heard since the last call as toasts or dialogs.
    pub fn update<U: Host + 'static>(&mut self, ui: &mut U, navigator: &mut Navigator<U>) {
        let heard = mem::take(&mut *self.heard.borrow_mut());
        for notice in heard {
            // The game's page starts the game once it is ready; its launch shows it.
            if let NoticeKind::DownloadFinished { game } = &notice.kind
                && navigator
                    .game()
                    .is_some_and(|shown| shown.id() == game.id())
            {
                continue;
            }
            let (words, act) = match (&notice.actions[..], &self.app) {
                ([NoticeAction::UseStick(stick)], Some(app)) => {
                    let (stick, sources) = (stick.clone(), app.sources().clone());
                    let words = ui.texts().fill(Word::LookForGames, &[&stick.name()]);
                    let act: ToastAction = Box::new(move || sources.use_stick(&stick));
                    (Some(words), Some(act))
                }
                ([NoticeAction::UpdateList(source)], Some(app)) => {
                    let (source, online) = (source.clone(), app.online().clone());
                    let words = ui.texts().get(Word::Retry).to_owned();
                    let act: ToastAction = Box::new(move || online.update(&source));
                    (Some(words), Some(act))
                }
                _ => (None, None),
            };
            if let Some(text) = Self::toast(ui.texts(), &notice) {
                let offer = words.as_deref().zip(act);
                navigator.add_offer(ui, Self::icon(&notice), &text, offer);
            } else if let Some(dialog) = Self::dialog(ui.texts(), &notice) {
                navigator.open(ui, Box::new(dialog));
            }
        }
    }

    /// The dialog for a notice the user must not miss (`ux.md` 2.12, 2.16): a stick removed while it
    /// was written or prepared.
    fn dialog<U: Host + 'static>(texts: &Texts, notice: &Notice) -> Option<Dialog<U>> {
        let (title, text) = match &notice.kind {
            NoticeKind::SourceRemovedWhileWriting { name } => (
                texts.fill(Word::RemovedWhileSaving, &[&**name]),
                texts.get(Word::LastDownloadIncomplete),
            ),
            NoticeKind::RemovedWhilePreparing { name } => (
                texts.fill(Word::PulledTitle, &[&**name]),
                texts.get(Word::PulledText),
            ),
            _ => return None,
        };
        Some(
            Dialog::new(title, text)
                .button(texts.get(Word::Ok), |_| Transition::Close)
                .safe()
                .cancel(),
        )
    }

    /// The icon of a notice's toast, in its colour.
    fn icon(notice: &Notice) -> (Icon, Colour) {
        match &notice.kind {
            NoticeKind::ScanFinished { .. }
            | NoticeKind::DownloadFinished { .. }
            | NoticeKind::StickPrepared { .. } => (Icon::CheckCircle, theme::OK),
            NoticeKind::DownloadFailed { .. }
            | NoticeKind::NotSaved { .. }
            | NoticeKind::ListFailed { .. } => (Icon::Error, theme::ERROR),
            NoticeKind::EjectDone { .. } => (Icon::Eject, theme::TEXT),
            NoticeKind::RomFound { .. } | NoticeKind::Thea1200Roms => (Icon::Chip, theme::TEXT),
            NoticeKind::SourceOffline { .. } => (Icon::CloudOff, theme::TEXT_DIM),
            NoticeKind::Other { .. } => (Icon::Warning, theme::ACCENT),
            _ => (Icon::Usb, theme::TEXT),
        }
    }

    /// The words of the toast for a notice about sticks and ROMs; none for the notices that other
    /// parts of the UI show.
    pub fn toast(texts: &Texts, notice: &Notice) -> Option<String> {
        let games = |count: &u32| match count {
            1 => texts.get(Word::OneGame).to_owned(),
            count => texts.fill(Word::Games, &[&count.to_string()]),
        };
        // The user's game folders have no name when there are several.
        let place = |name: &str| match name {
            "" => texts.get(Word::YourFolders).to_owned(),
            name => name.to_owned(),
        };
        let text = match &notice.kind {
            NoticeKind::SourceConnected { name } => texts.fill(Word::SourceConnected, &[&**name]),
            NoticeKind::StickOffered { name } => texts.fill(Word::StickOffered, &[&**name]),
            NoticeKind::ScanFinished {
                name,
                games: all,
                new: 0,
            } => texts.fill(Word::ScanFinished, &[&place(name), &games(all)]),
            NoticeKind::ScanFinished {
                name,
                games: all,
                new,
            } => texts.fill(
                Word::ScanFinishedNew,
                &[&place(name), &games(all), &new.to_string()],
            ),
            NoticeKind::SourceRemoved { name, hidden: 0 } => {
                texts.fill(Word::SourceRemoved, &[&**name])
            }
            NoticeKind::SourceRemoved { name, hidden } => {
                texts.fill(Word::SourceRemovedHidden, &[&**name, &games(hidden)])
            }
            NoticeKind::EjectDone { name } => texts.fill(Word::EjectDone, &[&**name]),
            // The result page is in the Menu, whose row says `done` until it was looked at.
            NoticeKind::StickPrepared { name, .. } => texts.fill(Word::StickReady, &[&**name]),
            NoticeKind::RomFound { version, source } => {
                let kickstart = texts.fill(Word::Kickstart, &[version.version.name()]);
                let place = texts.fill(Word::OnDrive, &[&**source]);
                texts.fill(Word::RomFound, &[&kickstart, &place])
            }
            NoticeKind::Thea1200Roms => texts.get(Word::Thea1200Roms).to_owned(),
            NoticeKind::SourceOffline { name } => texts.fill(Word::SourceOffline, &[&**name]),
            NoticeKind::ListFailed { name } => texts.fill(Word::ListFailed, &[&**name]),
            NoticeKind::NotSaved { path } => texts.fill(Word::NotSaved, &[&Texts::path(path)]),
            NoticeKind::DownloadFinished { .. } | NoticeKind::DownloadFailed { .. } => {
                return DownloadWords::new(texts).toast(notice);
            }
            NoticeKind::Other { .. }
                if notice
                    .actions
                    .iter()
                    .any(|action| matches!(action, NoticeAction::GetRoms)) =>
            {
                texts.get(Word::NoRomFound).to_owned()
            }
            _ => return None,
        };
        Some(text)
    }

    /// The dialog when a check stops a game before it starts: its files are not there, or there is
    /// no room to unpack it. None for the other checks; a missing ROM has its own dialog.
    pub fn check_dialog<U: Host + 'static>(
        texts: &Texts,
        game: &Game,
        check: &LaunchCheck,
    ) -> Option<Dialog<U>> {
        let title = game.title();
        let megabytes = |bytes: &u64| bytes.div_ceil(1 << 20).to_string();
        let (heading, text) = match check {
            LaunchCheck::FilesUnreachable => (
                texts.fill(Word::FilesMissing, &[&title]),
                texts.get(Word::ConnectStick).to_owned(),
            ),
            LaunchCheck::FileMissing(path) => (
                texts.fill(Word::FilesMissing, &[&title]),
                texts.fill(Word::FileMissing, &[&Texts::path(path)]),
            ),
            LaunchCheck::NoSpace { needed, free } => (
                texts.fill(Word::NoSpace, &[&title]),
                texts.fill(Word::SpaceNeeded, &[&megabytes(needed), &megabytes(free)]),
            ),
            LaunchCheck::Ok | LaunchCheck::RomMissing { .. } => return None,
        };
        Some(
            Dialog::new(heading, text)
                .button(texts.get(Word::Ok), |_| Transition::Close)
                .safe()
                .cancel(),
        )
    }

    /// The dialog after a launch that ended without the game (`ux.md` 2.7, steps 4 and 6): the
    /// reason, "Try again" (it sets `again`), "Close", and the last lines of the log behind
    /// "Details". None for the other ends.
    pub fn launch_dialog<U: Host + 'static>(
        texts: &Texts,
        game: &Game,
        outcome: &LaunchOutcome,
        again: &Rc<Cell<bool>>,
    ) -> Option<Dialog<U>> {
        let LaunchOutcome::DidNotStart { reason, log } = outcome else {
            return None;
        };
        let did_not_start = || texts.fill(Word::DidNotStart, &[&game.title()]);
        let (heading, text, technical) = match reason {
            StartFailure::WhdloadMissing => (
                texts.get(Word::WhdloadFailed).to_owned(),
                Word::WhdloadNeeded,
                None,
            ),
            StartFailure::RomRejected => (did_not_start(), Word::RomRejected, None),
            StartFailure::MediaUnreadable => (did_not_start(), Word::MediaUnreadable, None),
            StartFailure::EndedEarly { code } => (
                did_not_start(),
                Word::EndedEarly,
                code.map(|code| format!("Exit code {code}")),
            ),
            StartFailure::NotLaunched(technical) => {
                (did_not_start(), Word::NotLaunched, Some(technical.clone()))
            }
        };
        let tail = &log[log.len().saturating_sub(Self::LOG_LINES)..];
        let details: Vec<&str> = technical
            .as_deref()
            .into_iter()
            .chain(tail.iter().map(String::as_str))
            .collect();
        let again = again.clone();
        let mut dialog = Dialog::new(heading, texts.get(text))
            .button(texts.get(Word::Retry), move |_| {
                again.set(true);
                Transition::Close
            })
            .safe()
            .button(texts.get(Word::Close), |_| Transition::Close)
            .cancel();
        if !details.is_empty() {
            dialog = dialog.details(details.join("\n"));
        }
        Some(dialog)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Instant;

    use arl_model::{
        GameId, GameKey, GameRow, Kickstart, KickstartVersion, Kind, Language, Library, TitleKey,
    };
    use arl_observable::Turn;

    use super::*;
    use crate::screen::tests::{TestHost, finish};
    use crate::screen::{Hint, Screen};
    use crate::widget::download_button::tests::{amigaland, copy_row, game_row, online_game};
    use crate::{Action, NodeId, NodeKind};

    fn notice(kind: NoticeKind) -> Notice {
        Notice {
            kind,
            technical: None,
            actions: Vec::new(),
        }
    }

    fn stick() -> Arc<str> {
        "GAMES-2".into()
    }

    #[test]
    fn sticks_and_roms_have_toasts() {
        let texts = Texts::new(Language(*b"en"));
        let toast = |kind| NoticeView::toast(&texts, &notice(kind)).unwrap_or_default();
        let connected = toast(NoticeKind::SourceConnected { name: stick() });
        assert!(connected.contains("GAMES-2") && connected.contains("scanning"));
        let path = std::path::Path::new("/opt/arl/config/settings.json");
        let unsaved = toast(NoticeKind::NotSaved { path: path.into() });
        assert!(
            unsaved.contains("settings.json could not be saved"),
            "{unsaved}"
        );
        let scanned = toast(NoticeKind::ScanFinished {
            name: stick(),
            games: 412,
            new: 37,
        });
        assert!(
            scanned.contains("412 games") && scanned.contains("37 new"),
            "{scanned}"
        );
        let none_new = toast(NoticeKind::ScanFinished {
            name: stick(),
            games: 1,
            new: 0,
        });
        assert!(
            none_new.contains("1 game") && !none_new.contains("new"),
            "{none_new}"
        );
        let removed = toast(NoticeKind::SourceRemoved {
            name: stick(),
            hidden: 412,
        });
        assert!(removed.contains("removed") && removed.contains("412 games hidden"));
        let found = toast(NoticeKind::RomFound {
            version: Kickstart {
                version: KickstartVersion::V3_1,
                revision: (40, 68),
            },
            source: stick(),
        });
        assert!(
            found.contains("Kickstart 3.1") && found.contains("GAMES-2"),
            "{found}"
        );
        assert!(!toast(NoticeKind::EjectDone { name: stick() }).is_empty());
        let list = toast(NoticeKind::ListFailed {
            name: "Aminet".into(),
        });
        assert!(list.starts_with("Aminet list could not"), "{list}");
        let no_rom = Notice {
            actions: vec![NoticeAction::GetRoms],
            ..notice(NoticeKind::Other {
                what: "Kickstart ROM".into(),
            })
        };
        assert!(NoticeView::toast(&texts, &no_rom).is_some());
        let database = notice(NoticeKind::Other {
            what: "database".into(),
        });
        assert_eq!(NoticeView::toast(&texts, &database), None);
    }

    /// A screen that shows nothing, about a game or not.
    struct Blank(NodeId, Option<Rc<Game>>);

    impl Screen<TestHost> for Blank {
        fn root(&self) -> NodeId {
            self.0
        }
        fn enter(&mut self, ui: &mut TestHost) {
            let parent = ui.kit.scene.root();
            self.0 = ui.kit.scene.add(parent, NodeKind::Group);
        }
        fn leave(&mut self, _ui: &mut TestHost) {}
        fn update(&mut self, _ui: &mut TestHost) {}
        fn act(&mut self, _action: &Action, _ui: &mut TestHost) -> Transition<TestHost> {
            Transition::Pass
        }
        fn hints(&self) -> Vec<Hint> {
            Vec::new()
        }
        fn game(&self) -> Option<&Rc<Game>> {
            self.1.as_ref()
        }
    }

    #[test]
    fn heard_notices_become_toasts_in_order() {
        let mut host = TestHost::new("t31-notices");
        let notices = Notices::new();
        let frames = host.kit.frames.clone();
        let mut view = NoticeView::new(&notices, &frames, None);
        let mut navigator = Navigator::new(
            &mut host,
            Box::new(Blank(NodeId::default(), None)),
            |_, _| Transition::Stay,
        );
        frames.take();
        notices.emit(notice(NoticeKind::SourceConnected { name: stick() }));
        notices.emit(notice(NoticeKind::Other {
            what: "database".into(),
        }));
        notices.emit(notice(NoticeKind::SourceRemoved {
            name: stick(),
            hidden: 2,
        }));
        assert!(frames.take(), "a notice asks for a frame");
        assert_eq!(
            navigator.toasts().count(),
            0,
            "nothing shows before the update"
        );
        view.update(&mut host, &mut navigator);
        let toasts: Vec<&str> = navigator.toasts().collect();
        assert_eq!(toasts.len(), 1, "the last takes the place: {toasts:?}");
        assert!(toasts[0].contains("removed"));
        view.update(&mut host, &mut navigator);
        assert_eq!(navigator.toasts().count(), 1, "each notice shows once");
        // Drawn, the toast that took the place lies over nothing of the ones before.
        for _ in 0..2 {
            host.kit.run();
            navigator.update(&mut host, Instant::now());
        }
        finish(&mut host.kit);
        assert_eq!(host.kit.scene.overlapping_texts(), []);
        // Pulled out while saving: a dialog, no toast.
        notices.emit(notice(NoticeKind::SourceRemovedWhileWriting {
            name: stick(),
        }));
        view.update(&mut host, &mut navigator);
        assert_eq!((navigator.toasts().count(), navigator.overlays()), (1, 1));
        // Pulled out while it was prepared: a dialog too.
        notices.emit(notice(NoticeKind::RemovedWhilePreparing { name: stick() }));
        view.update(&mut host, &mut navigator);
        assert_eq!(navigator.overlays(), 2);
    }

    #[test]
    fn a_game_ready_on_its_own_page_has_no_toast() {
        let mut host = TestHost::new("notices-ready");
        let notices = Notices::new();
        let frames = host.kit.frames.clone();
        let mut view = NoticeView::new(&notices, &frames, None);
        let library = Library::new(&Turn::new());
        let (shown, _) = online_game(&library);
        let delta = GameRow {
            id: GameId(901),
            key: GameKey::Title {
                key: TitleKey::of("Delta"),
                year: None,
                kind: Kind::Game,
            },
            title: "Delta".into(),
            sort_title: "Delta".into(),
            ..game_row()
        };
        let (other, _) = library.add(copy_row(901, amigaland(), "delta"), delta);
        let page = Blank(NodeId::default(), Some(shown.clone()));
        let mut navigator = Navigator::new(&mut host, Box::new(page), |_, _| Transition::Stay);
        let ready = |game: &Rc<Game>| notice(NoticeKind::DownloadFinished { game: game.clone() });
        notices.emit(ready(&shown));
        view.update(&mut host, &mut navigator);
        assert_eq!(navigator.toasts().count(), 0, "the page starts it");
        notices.emit(ready(&other));
        view.update(&mut host, &mut navigator);
        let toasts: Vec<&str> = navigator.toasts().collect();
        assert!(
            matches!(toasts[..], [toast] if toast.contains("Delta")),
            "{toasts:?}"
        );
    }
}
