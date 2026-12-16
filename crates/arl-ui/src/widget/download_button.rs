//! What the details page shows of an online game in place of Play (`ux.md` 2.6 and 3): "Download and
//! play"; while it downloads the phase with a bar along the button's foot, and Cancel; after a failure
//! "Retry download" with the reason; disabled while the source can't be reached. Below the row: where
//! it comes from and goes to, the bytes so far, or the reason. Also the words of online games and
//! downloads elsewhere: the marquee's fact line, toasts, the question for the target, the menu row.

use std::cell::Cell;
use std::rc::Rc;

use arl_core::{App, Download, Downloads, Notice, NoticeKind, Prompt, PromptChoice, PromptKind};
use arl_media::Colour;
use arl_media::text::Fit;
use arl_model::{
    Availability, DownloadFailure, DownloadPhase, Entry, Game, GameChange, Source, SourceId,
    Variant,
};
use arl_observable::{List, Observable, Subscriptions};

use crate::anim::{Animation, Target, Timeline};
use crate::bind::{Frames, Watch};
use crate::screen::details::canvas_area;
use crate::screen::launch::Player;
use crate::screen::{Host, Transition};
use crate::text::{Label, Stage};
use crate::texts::{Texts, Word};
use crate::texture::Icon;
use crate::widget::button::{Button, Look, add_plate, set_area, set_position};
use crate::widget::dialog::Dialog;
use crate::{Action, NodeId, NodeKind, ShapeNode, theme};

/// The words of online games and their downloads.
pub struct DownloadWords<'a> {
    texts: &'a Texts,
}

impl<'a> DownloadWords<'a> {
    pub fn new(texts: &'a Texts) -> DownloadWords<'a> {
        DownloadWords { texts }
    }

    /// "510 KB", "1.2 MB", "34 MB", "1.4 GB".
    pub fn size(&self, bytes: u64) -> String {
        const KILO: f64 = 1024.0;
        const MEGA: f64 = KILO * KILO;
        const GIGA: f64 = MEGA * KILO;
        let bytes = bytes as f64;
        let (word, value) = if bytes < MEGA {
            (Word::Kilobytes, format!("{:.0}", (bytes / KILO).ceil()))
        } else if bytes < 10.0 * MEGA {
            (Word::Megabytes, format!("{:.1}", bytes / MEGA))
        } else if bytes < GIGA {
            (Word::Megabytes, format!("{:.0}", bytes / MEGA))
        } else {
            (Word::Gigabytes, format!("{:.1}", bytes / GIGA))
        };
        self.texts.fill(word, &[&value])
    }

    /// Why a download failed, in plain words (`ux.md` 2.6, step 5).
    pub fn reason(&self, failure: DownloadFailure) -> String {
        let word = match failure {
            DownloadFailure::TargetFull { needed, free } => {
                let (needed, free) = (self.size(needed), self.size(free));
                return self.texts.fill(Word::ReasonTargetFull, &[&needed, &free]);
            }
            DownloadFailure::FileTooLarge { size } => {
                return self.texts.fill(Word::ReasonTooLarge, &[&self.size(size)]);
            }
            DownloadFailure::NoNetwork => Word::ReasonNoNetwork,
            DownloadFailure::SourceNotAnswering => Word::ReasonNotAnswering,
            DownloadFailure::FileGone => Word::ReasonFileGone,
            DownloadFailure::TargetRemoved => Word::ReasonTargetRemoved,
            DownloadFailure::FileDamaged => Word::ReasonFileDamaged,
            DownloadFailure::TargetReadOnly => Word::ReasonReadOnly,
        };
        self.texts.get(word).into()
    }

    /// The phase of a running download: "Downloading · 42 %", "Unpacking …".
    pub fn phase(&self, phase: DownloadPhase, progress: f32) -> String {
        let word = match phase {
            DownloadPhase::Downloading => {
                let percent = ((progress * 100.0).round() as u32).min(100).to_string();
                let percent = self.texts.fill(Word::Percent, &[&percent]);
                return self.texts.fill(Word::DownloadingAt, &[&percent]);
            }
            DownloadPhase::Queued => Word::DownloadQueued,
            DownloadPhase::Checking => Word::DownloadChecking,
            DownloadPhase::Unpacking => Word::Unpacking,
            DownloadPhase::Adding => Word::DownloadAdding,
        };
        self.texts.get(word).into()
    }

    /// The marquee's fact line of an entry that is not local, and its colour (`ux.md` 3): "Online ·
    /// Amigaland · 1.2 MB", "Downloading · 42 %", "Download failed" in `error`, "Online · Amigaland ·
    /// offline". None for local games and for categories.
    pub fn facts(&self, entry: &Entry, sources: &[Rc<Source>]) -> Option<(String, Colour)> {
        let (availability, copy) = match entry {
            Entry::Copy(_, variant) => (variant.availability(), Some(variant.clone())),
            Entry::Game(game) => (game.availability(), DownloadButton::copy_of(game)),
            Entry::All(_) | Entry::Category(_) => return None,
        };
        let name = || {
            let id = copy.as_ref().map(|copy| copy.source());
            let source = sources.iter().find(|source| Some(source.id()) == id);
            source.map_or_else(String::new, |source| source.name().to_string())
        };
        let facts = match availability {
            Availability::Local => return None,
            Availability::Online { size } if size > 0 => self
                .texts
                .fill(Word::OnlineFacts, &[&name(), &self.size(size)]),
            // Many sources name the size only when the download starts.
            Availability::Online { .. } => self.texts.fill(Word::OnlineFrom, &[&name()]),
            Availability::SourceOffline => {
                let offline = self.texts.get(Word::OfflineState);
                self.texts.fill(Word::OnlineFacts, &[&name(), offline])
            }
            Availability::Downloading { progress, phase } => self.phase(phase, progress),
            Availability::Failed(_) => {
                let failed = self.texts.get(Word::DownloadFailed);
                return Some((failed.into(), theme::ERROR));
            }
        };
        Some((facts, theme::TEXT_DIM))
    }

    /// The toast after a download: "Nebula Run is ready", or that it failed and why. None for other
    /// notices.
    pub fn toast(&self, notice: &Notice) -> Option<String> {
        match &notice.kind {
            NoticeKind::DownloadFinished { game } => {
                Some(self.texts.fill(Word::DownloadReady, &[&game.title()]))
            }
            NoticeKind::DownloadFailed { game, failure } => {
                let reason = self.reason(*failure);
                Some(
                    self.texts
                        .fill(Word::DownloadFailedToast, &[&game.title(), &reason]),
                )
            }
            _ => None,
        }
    }
}

/// The download row of a game's menu (`ux.md` 3, row "Menu").
#[derive(Clone, Debug)]
pub enum DownloadChoice {
    /// A local game that also has an online copy: its files may have come from a download.
    DeleteFiles,
    Cancel(Rc<Download>),
    Remove(Rc<Download>),
}

impl DownloadChoice {
    /// The row for the game as it is now; none for an online game that is not downloading, and for
    /// a local one without a copy in a download's folder (`…/Amiga/<name>`).
    pub fn of(game: &Rc<Game>, downloads: &Downloads) -> Option<DownloadChoice> {
        match downloads.of(game) {
            Some(download) if download.failure().is_some() => {
                Some(DownloadChoice::Remove(download))
            }
            Some(download) => Some(DownloadChoice::Cancel(download)),
            None if game.availability() == Availability::Local
                && DownloadButton::copy_of(game).is_some() =>
            {
                let variants = game.variants().snapshot();
                let downloaded = variants.iter().any(|variant| {
                    let folder = variant.folder();
                    let mut parts: Vec<&str> = folder.as_str().split('/').collect();
                    parts.pop();
                    parts.contains(&"Amiga")
                });
                downloaded.then_some(DownloadChoice::DeleteFiles)
            }
            None => None,
        }
    }

    pub fn word(&self) -> Word {
        match self {
            DownloadChoice::DeleteFiles => Word::DeleteDownloadedFiles,
            DownloadChoice::Cancel(_) => Word::CancelDownload,
            DownloadChoice::Remove(_) => Word::RemoveFailedDownload,
        }
    }

    pub fn choose(&self, game: &Rc<Game>, downloads: &Downloads) {
        match self {
            DownloadChoice::DeleteFiles => downloads.delete_files(game),
            DownloadChoice::Cancel(download) => downloads.cancel(download),
            DownloadChoice::Remove(download) => downloads.dismiss(download),
        }
    }
}

/// The download button of an online game's details page, with its second button and the line below
/// the row. Its owner places `root()`, hides its own Play button and source line while `is_shown`,
/// and starts the game when `take_finished` says the download ended while the page showed it.
pub struct DownloadButton {
    app: Rc<App>,
    game: Rc<Game>,
    texts: Texts,
    frames: Frames,
    root: NodeId,
    main: Main,
    /// Cancel while it runs, Details after a failure.
    second: Button,
    note: Label,
    /// What the buttons show.
    shown: Availability,
    /// The second button has the focus, not the main one.
    on_second: bool,
    focused: bool,
    download: Option<Rc<Download>>,
    /// The game came onto a drive while it was downloading.
    finished: bool,
    /// The bar pulses while the files are checked, unpacked and added.
    pulsing: bool,
    /// A pulse ended: the next update starts another.
    pulsed: Rc<Cell<bool>>,
    /// The last pointer position, in canvas units.
    pointer: (f32, f32),
    /// Marked when the game, the downloads, the sources or the download shown changed.
    watch: Watch,
    _subscriptions: Subscriptions,
    /// Of the download shown.
    followed: Subscriptions,
}

/// The main button with what is drawn on it: the amber download icon before "Download and play",
/// and the bar along its foot, a track that clips the fill moving in from the left.
struct Main {
    button: Button,
    track: NodeId,
    clip: NodeId,
    fill: NodeId,
}

impl DownloadButton {
    /// The main button is at least this wide, so it keeps its size as the words change.
    const WIDTH: f32 = 380.0;
    const GAP: f32 = 16.0;
    /// The bar: inset from the sides, from the top, and its height.
    const BAR_INSET: f32 = 14.0;
    const BAR_Y: f32 = 52.0;
    const BAR_HEIGHT: f32 = 6.0;
    /// The bar's opacity at the low point of a pulse.
    const PULSE_LOW: f32 = 0.5;

    /// The button of `game` in `parent`; the line below the row lies `note_y` lower, as wide as
    /// `width`.
    pub fn new(
        ui: &mut impl Player,
        parent: NodeId,
        game: &Rc<Game>,
        note_y: f32,
        width: f32,
    ) -> DownloadButton {
        let app = ui.app().clone();
        let texts = Texts::new(ui.texts().language());
        let frames = ui.frames().clone();
        let root = ui.scene().add(parent, NodeKind::Group);
        let main = Main::new(ui, root, theme::TEXT);
        let second = Button::new(ui, root, "", Look::RAISED);
        let scene = ui.scene();
        scene.node(second.root()).visible = false;
        let fit = Fit {
            width,
            lines: 1,
            ..Fit::default()
        };
        let note = Label::new(scene, root, theme::META, fit);
        set_position(scene, note.root(), 0.0, note_y);
        let watch = Watch::new(&frames);
        let mut subscriptions = Subscriptions::default();
        subscriptions.add(watch.on_some(game.changed(), |change| {
            matches!(change, GameChange::Availability | GameChange::Chosen)
        }));
        subscriptions.add(watch.on(app.downloads().list().changed()));
        // Tracking: also their states and names.
        subscriptions.add(watch.on(app.library().sources().changed()));
        subscriptions.add(watch.on(app.settings().library.download_target.value().changed()));
        let mut button = DownloadButton {
            app,
            game: game.clone(),
            texts,
            frames,
            root,
            main,
            second,
            note,
            shown: Availability::Local,
            on_second: false,
            focused: false,
            download: None,
            finished: false,
            pulsing: false,
            pulsed: Rc::default(),
            pointer: (-1.0, -1.0),
            watch,
            _subscriptions: subscriptions,
            followed: Subscriptions::default(),
        };
        button.refresh(ui);
        button
    }

    /// The online copy a download takes: the chosen one if it is online, else the first online one.
    pub fn copy_of(game: &Game) -> Option<Rc<Variant>> {
        let online = |variant: &Rc<Variant>| matches!(variant.source(), SourceId::Online(_));
        game.chosen().filter(online).or_else(|| {
            let variants = game.variants().snapshot();
            variants.into_iter().find(online)
        })
    }

    /// The question for the drive downloads go to, as a dialog: one button per drive and Cancel.
    pub fn target_dialog<U: Host + 'static>(texts: &Texts, prompt: &Rc<Prompt>) -> Dialog<U> {
        const WIDTH: f32 = 1200.0;
        let mut dialog = Dialog::new(
            texts.get(Word::ChooseTargetTitle),
            texts.get(Word::ChooseTargetText),
        )
        .width(WIDTH);
        let PromptKind::ChooseDownloadTarget(sources) = prompt.kind() else {
            return dialog;
        };
        for (at, source) in sources.iter().enumerate() {
            let (prompt, source) = (prompt.clone(), source.clone());
            dialog = dialog.button(texts.source(&source), move |_| {
                prompt.answer(PromptChoice::Target(source.clone()));
                Transition::Close
            });
            if at == 0 {
                dialog = dialog.safe();
            }
        }
        let prompt = prompt.clone();
        dialog
            .button(texts.get(Word::Cancel), move |_| {
                prompt.answer(PromptChoice::Cancel);
                Transition::Close
            })
            .cancel()
    }

    pub fn root(&self) -> NodeId {
        self.root
    }

    /// Whether it shows: while the game is not on a drive here.
    pub fn is_shown(&self) -> bool {
        self.shown != Availability::Local
    }

    /// True once after the download ended with the game on a drive while the button showed it.
    pub fn take_finished(&mut self) -> bool {
        std::mem::take(&mut self.finished)
    }

    /// The words of the main button.
    pub fn text(&self) -> &str {
        self.main.button.text()
    }

    /// Shows the focus on the main button, or on the second one where it was.
    pub fn set_focus(&mut self, stage: &mut impl Stage, focused: bool) {
        self.focused = focused;
        self.main
            .button
            .set_focus(stage, focused && !self.on_second);
        self.second.set_focus(stage, focused && self.on_second);
    }

    /// Follows the game and its download; shows texts once they are ready.
    pub fn update(&mut self, stage: &mut impl Stage) {
        if self.watch.take() {
            self.refresh(stage);
        }
        if self.pulsed.replace(false) && self.pulsing {
            self.pulse(stage);
        }
        self.main.button.update(stage);
        self.second.update(stage);
        self.note.update(stage);
    }

    /// Accept presses the focused button, Left and Right move between the two, a click presses the
    /// one under the pointer. A press may open a dialog: the question for the target, or the
    /// failure's details. The rest passes, also the pointer's moves after it took them.
    pub fn act<U: Host + 'static>(&mut self, action: &Action, ui: &mut U) -> Transition<U> {
        match action {
            Action::Accept => self.press(ui),
            Action::Left | Action::Right => {
                let second = *action == Action::Right;
                if second != self.on_second && (!second || self.has_second()) {
                    self.on_second = second;
                    self.set_focus(ui, true);
                }
                Transition::Stay
            }
            Action::Point(x, y) => {
                self.pointer = (*x, *y);
                Transition::Pass
            }
            Action::Click => {
                let scene = ui.scene();
                let [x, y, ..] = canvas_area(scene, self.root);
                let point = (self.pointer.0 - x, self.pointer.1 - y);
                let on_second = self.has_second() && self.second.contains(scene, point);
                if !on_second && !self.main.button.contains(scene, point) {
                    return Transition::Pass;
                }
                if on_second != self.on_second {
                    self.on_second = on_second;
                    self.set_focus(ui, true);
                }
                self.press(ui)
            }
            _ => Transition::Pass,
        }
    }

    fn has_second(&self) -> bool {
        matches!(
            self.shown,
            Availability::Downloading { .. } | Availability::Failed(_)
        )
    }

    /// Does what the focused button stands for.
    fn press<U: Host + 'static>(&mut self, ui: &mut U) -> Transition<U> {
        let downloads = self.app.downloads().clone();
        let download = downloads.of(&self.game);
        match (&self.shown, self.on_second, download) {
            (Availability::Online { .. }, ..) => {
                self.main.button.press(ui);
                if downloads.start(&self.game).is_some() {
                    return Transition::Stay;
                }
                // None: the question for the target is open, or the game cannot be downloaded.
                let prompts = self.app.notices().prompts().snapshot();
                let asking = prompts
                    .iter()
                    .rev()
                    .find(|prompt| matches!(prompt.kind(), PromptKind::ChooseDownloadTarget(_)));
                match asking {
                    Some(prompt) => {
                        let dialog = Self::target_dialog(ui.texts(), prompt);
                        Transition::Open(Box::new(dialog))
                    }
                    None => Transition::Stay,
                }
            }
            (Availability::Downloading { .. }, true, Some(download)) => {
                self.second.press(ui);
                downloads.cancel(&download);
                Transition::Stay
            }
            (Availability::Failed(_), false, Some(download)) => {
                self.main.button.press(ui);
                downloads.retry(&download);
                Transition::Stay
            }
            (Availability::Failed(failure), true, Some(download)) => {
                self.second.press(ui);
                let texts = ui.texts();
                let title = texts.fill(Word::DownloadFailedTitle, &[&self.game.title()]);
                let reason = DownloadWords::new(texts).reason(*failure);
                let retry = downloads.clone();
                let again = download.clone();
                let mut dialog = Dialog::new(title, reason)
                    .button(texts.get(Word::RetryDownload), move |_| {
                        retry.retry(&again);
                        Transition::Close
                    })
                    .safe()
                    .button(texts.get(Word::Close), |_| Transition::Close)
                    .cancel();
                if let Some(technical) = download.technical() {
                    dialog = dialog.details(technical.to_string());
                }
                Transition::Open(Box::new(dialog))
            }
            _ => Transition::Stay,
        }
    }

    /// Shows the game's state: the words and look of the buttons, the bar and the line below.
    fn refresh(&mut self, stage: &mut impl Stage) {
        let download = self.app.downloads().of(&self.game);
        if download.as_ref().map(Rc::as_ptr) != self.download.as_ref().map(Rc::as_ptr) {
            self.followed = Subscriptions::default();
            if let Some(download) = &download {
                self.followed.add(self.watch.on(download.changed()));
            }
            self.download = download;
        }
        let availability = self.game.availability();
        let was_downloading = matches!(self.shown, Availability::Downloading { .. });
        if was_downloading && availability == Availability::Local {
            self.finished = true;
        }
        let failed = matches!(availability, Availability::Failed(_));
        if failed != matches!(self.shown, Availability::Failed(_)) {
            let ink = if failed { theme::ERROR } else { theme::TEXT };
            let old = std::mem::replace(&mut self.main, Main::new(stage, self.root, ink));
            stage.scene().remove(old.button.root());
        }
        self.shown = availability;
        if !self.has_second() {
            self.on_second = false;
        }
        self.set_focus(stage, self.focused);
        stage.scene().node(self.root).visible = availability != Availability::Local;

        let words = DownloadWords::new(&self.texts);
        let (text, icon) = match &availability {
            Availability::Downloading { progress, phase } => (words.phase(*phase, *progress), None),
            Availability::Failed(_) => (
                self.texts.get(Word::RetryDownload).into(),
                Some(Icon::Refresh),
            ),
            _ => (
                self.texts.get(Word::DownloadAndPlay).into(),
                Some(Icon::Download),
            ),
        };
        self.main.show(stage, &text, icon);
        let scene = stage.scene();
        let enabled = availability != Availability::SourceOffline;
        self.main.button.set_enabled(scene, enabled);

        let second = match availability {
            Availability::Downloading { .. } => Some((Icon::Close, Word::Cancel)),
            Availability::Failed(_) => Some((Icon::ChevronDown, Word::Details)),
            _ => None,
        };
        if let Some((icon, word)) = second {
            self.second.set_text(stage, self.texts.get(word));
            self.second.set_icon(stage.scene(), Some(icon));
            let x = self.main.button.width() + Self::GAP;
            set_position(stage.scene(), self.second.root(), x, 0.0);
        }
        stage.scene().node(self.second.root()).visible = second.is_some();

        // Checking, unpacking and adding have no progress of their own: the full bar pulses.
        let (progress, pulsing) = match availability {
            Availability::Downloading { progress, phase } => (
                Some(progress),
                matches!(
                    phase,
                    DownloadPhase::Checking | DownloadPhase::Unpacking | DownloadPhase::Adding
                ),
            ),
            _ => (None, false),
        };
        self.main.set_progress(stage, progress);
        if pulsing != self.pulsing {
            self.pulsing = pulsing;
            stage.animator().stop(self.main.fill);
            stage.scene().node(self.main.fill).opacity = 1.0;
            if pulsing {
                self.pulse(stage);
            }
        }

        let (note, colour) = self.note_for(&availability);
        let scene = stage.scene();
        self.note.set_colour(scene, colour);
        self.note.set_text(stage, &note, None);
    }

    /// The bar's opacity goes to half and back, 800 ms in all (`ux.md` 4, row 23); not with reduced
    /// motion.
    fn pulse(&mut self, stage: &mut impl Stage) {
        if !stage.animator().profile().moves() {
            return;
        }
        let (pulsed, frames) = (self.pulsed.clone(), self.frames.clone());
        let fill = self.main.fill;
        stage.animator().play(
            Timeline::new()
                .tween(fill, Target::Opacity(Self::PULSE_LOW), Animation::Pulse)
                .then()
                .tween(fill, Target::Opacity(1.0), Animation::Pulse)
                .on_end(move |_| {
                    pulsed.set(true);
                    frames.request();
                }),
        );
    }

    /// The line below the row (`ux.md` 3, row "Details source line"): source, licence, size and
    /// target; the bytes so far; the reason of a failure; that the source can't be reached.
    fn note_for(&self, availability: &Availability) -> (String, Colour) {
        let words = DownloadWords::new(&self.texts);
        let texts = &self.texts;
        let copy = Self::copy_of(&self.game);
        let sources = self.app.library().sources().snapshot();
        let source = copy
            .as_ref()
            .and_then(|copy| sources.iter().find(|source| source.id() == copy.source()));
        let name = source.map_or_else(String::new, |source| source.name().to_string());
        let line = match availability {
            Availability::Local => Vec::new(),
            Availability::Online { size } => {
                let licence = (copy.as_ref().and_then(|copy| copy.licence().clone()))
                    .or_else(|| source.and_then(|source| source.licence().clone()));
                let target = self.app.sources().download_target();
                let target =
                    target.map(|target| texts.fill(Word::SavedTo, &[&texts.source(&target)]));
                [
                    Some(name),
                    licence.map(|licence| licence.to_string()),
                    // Many sources name the size only when the download starts.
                    (*size > 0).then(|| words.size(*size)),
                    target,
                ]
                .into_iter()
                .flatten()
                .collect()
            }
            Availability::Downloading { .. } => {
                let download = self.download.as_ref();
                let done = words.size(download.map_or(0, |download| download.bytes_done()));
                let bytes = match download.and_then(|download| download.bytes_total()) {
                    Some(total) => texts.fill(Word::BytesOf, &[&done, &words.size(total)]),
                    None => done,
                };
                let target = download.map(|download| texts.source(download.target()));
                [
                    Some(bytes),
                    Some(texts.fill(Word::FromSource, &[&name])),
                    target.map(|target| texts.fill(Word::ToTarget, &[&target])),
                ]
                .into_iter()
                .flatten()
                .collect()
            }
            Availability::Failed(failure) => {
                return (words.reason(*failure), theme::ERROR);
            }
            Availability::SourceOffline => vec![texts.fill(Word::SourceOffline, &[&name])],
        };
        let line: Vec<String> = line.into_iter().filter(|part| !part.is_empty()).collect();
        (line.join(" · "), theme::TEXT_DIM)
    }
}

impl Main {
    fn new(stage: &mut impl Stage, parent: NodeId, ink: Colour) -> Main {
        let look = Look {
            ink,
            min_width: 0.0,
            ..Look::RAISED
        };
        let button = Button::new(stage, parent, "", look);
        let scene = stage.scene();
        let root = button.root();
        let track = add_plate(scene, root, theme::LINE, [0.0; 4], ShapeNode::PILL);
        let clip = scene.add(track, NodeKind::Group);
        scene.node(clip).clip = true;
        let fill = add_plate(scene, clip, theme::ACCENT, [0.0; 4], ShapeNode::PILL);
        scene.node(track).visible = false;
        Main {
            button,
            track,
            clip,
            fill,
        }
    }

    /// The words, with an icon left-aligned before them (the download icon in amber), or centred
    /// without one; the button keeps its width.
    fn show(&mut self, stage: &mut impl Stage, text: &str, icon: Option<Icon>) {
        self.button.set_text(stage, text);
        let scene = stage.scene();
        self.button.set_icon(scene, icon);
        let amber = (icon == Some(Icon::Download)).then_some(theme::ACCENT);
        self.button.set_icon_colour(scene, amber);
        self.button.set_insets(scene, 0.0, 0.0);
        let spare = (DownloadButton::WIDTH - self.button.width()).max(0.0);
        let (lead, trail) = if icon.is_some() {
            (0.0, spare)
        } else {
            (spare / 2.0, spare / 2.0)
        };
        self.button.set_insets(scene, lead, trail);
        let inset = DownloadButton::BAR_INSET;
        let width = self.button.width() - 2.0 * inset;
        let bar = [
            inset,
            DownloadButton::BAR_Y,
            width,
            DownloadButton::BAR_HEIGHT,
        ];
        set_area(scene, self.track, bar);
        set_area(
            scene,
            self.clip,
            [0.0, 0.0, width, DownloadButton::BAR_HEIGHT],
        );
        let fill = scene.node(self.fill);
        (fill.width, fill.height) = (width, DownloadButton::BAR_HEIGHT);
    }

    /// The bar at the foot follows the progress, eased; none hides it.
    fn set_progress(&self, stage: &mut impl Stage, progress: Option<f32>) {
        let scene = stage.scene();
        let shown = scene.get(self.track).is_some_and(|track| track.visible);
        scene.node(self.track).visible = progress.is_some();
        let Some(progress) = progress else {
            return;
        };
        let width = scene.get(self.fill).map_or(0.0, |fill| fill.width);
        let x = (progress.clamp(0.0, 1.0) - 1.0) * width;
        if shown {
            (stage.animator()).animate(self.fill, Target::X(x), Animation::Progress);
        } else {
            scene.node(self.fill).x = x;
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use arl_model::DownloadPhase as Phase;
    use arl_model::{
        Cover, FileRef, GameId, GameKey, GameRow, HardFile, Kind, Language, Library, MatchState,
        Media, MetadataState, OnlineKey, ParsedName, RelPath, SourceKind, SourceState, Timestamp,
        TitleKey, VariantId, VariantRow,
    };
    use arl_observable::Subscription;

    use super::*;
    use crate::screen::details::tests::TestPlayer;
    use crate::widget::notice_view::NoticeView;

    /// The online source of the tests, named Amigaland; no client has its key, so nothing is fetched.
    pub(crate) fn amigaland() -> SourceId {
        SourceId::Online(OnlineKey("t53-site".into()))
    }

    /// "Nebula Run".
    pub(crate) fn game_row() -> GameRow {
        let title = "Nebula Run";
        GameRow {
            id: GameId(900),
            key: GameKey::Title {
                key: TitleKey::of(title),
                year: None,
                kind: Kind::Game,
            },
            title: title.into(),
            sort_title: title.into(),
            kind: Kind::Game,
            year: None,
            genre: None,
            genres: Arc::from([]),
            publisher: None,
            developer: None,
            players: None,
            models: Arc::from([]),
            controls: Arc::from([]),
            languages: Arc::from([]),
            formats: Arc::from([]),
            rating: None,
            has_manual: false,
            cover: Cover::default(),
            favourite: false,
            last_played: None,
            play_count: 0,
            added: Timestamp(1_700_000_000),
            metadata_state: MetadataState::Never,
            match_state: MatchState::Unknown,
            chosen: None,
        }
    }

    /// A copy of 1.2 MB as a hard file at `path`; an online copy's path is its entry.
    pub(crate) fn copy_row(id: u32, source: SourceId, path: &str) -> VariantRow {
        let path = RelPath::new(path);
        let file = FileRef {
            source: source.clone(),
            path: path.clone(),
            inner: Vec::new(),
            size: 1_258_291,
            mtime: Timestamp(1_700_000_000),
        };
        let online = matches!(source, SourceId::Online(_));
        VariantRow {
            id: VariantId(id),
            source,
            folder: if online {
                RelPath::new("")
            } else {
                path.parent()
            },
            media: Media::HardFile(HardFile {
                file,
                partitioned: false,
            }),
            name: ParsedName::default(),
            languages: Arc::from([]),
            licence: online.then(|| "Freely distributable".into()),
            hashes_known: false,
            embedded_ids: Vec::new(),
            settings: Vec::new(),
        }
    }

    /// "Nebula Run" with one copy, on Amigaland.
    pub(crate) fn online_game(library: &Library) -> (Rc<Game>, Rc<Variant>) {
        library.add(copy_row(900, amigaland(), "nebula-run"), game_row())
    }

    /// The download button of "Nebula Run" in a player with Amigaland and the stick GAMES-1, and the
    /// notices the app emits.
    struct Page {
        player: TestPlayer,
        app: Rc<App>,
        game: Rc<Game>,
        copy: Rc<Variant>,
        button: DownloadButton,
        heard: Rc<std::cell::RefCell<Vec<Notice>>>,
        _listening: Subscription,
    }

    impl Page {
        /// With `target`, downloads go to GAMES-1; else a second stick makes the app ask.
        fn new(name: &str, target: bool) -> Page {
            let mut player = TestPlayer::new(name);
            let app = player.app.clone();
            app.downloads().set_services(app.sources(), app.online());
            let sources = app.library().sources();
            let licence = Some("Freely distributable".into());
            let site = Source::new(
                amigaland(),
                SourceKind::Online,
                "Amigaland".into(),
                None,
                licence,
            );
            site.set_state(SourceState::Ready);
            sources.push(site);
            let stick = Page::source(&app, "GAMES-1");
            if target {
                app.sources().set_download_target(&stick);
            } else {
                let id = SourceId::Stick(arl_model::StickId([8; 16]));
                let root = std::env::temp_dir().join(format!("arl-ui-{name}-2"));
                let second = Source::new(
                    id,
                    SourceKind::Stick,
                    "GAMES-2".into(),
                    Some(root.into()),
                    None,
                );
                second.set_writable(true);
                sources.push(second);
            }
            let (game, copy) = online_game(app.library());
            let heard: Rc<std::cell::RefCell<Vec<Notice>>> = Rc::default();
            let listening = app.notices().events().subscribe({
                let heard = heard.clone();
                move |notice: &Notice| heard.borrow_mut().push(notice.clone())
            });
            app.pump(Duration::ZERO);
            let root = player.scene().root();
            let mut button = DownloadButton::new(&mut player, root, &game, 88.0, 1700.0);
            button.set_focus(&mut player, true);
            Page {
                player,
                app,
                game,
                copy,
                button,
                heard,
                _listening: listening,
            }
        }

        /// The words of the second button; empty while there is none.
        fn second(&self) -> &str {
            match self.button.has_second() {
                true => self.button.second.text(),
                false => "",
            }
        }

        fn source(app: &App, name: &str) -> Rc<Source> {
            let sources = app.library().sources().snapshot();
            let source = sources.into_iter().find(|source| &*source.name() == name);
            source.expect("the source is there")
        }

        /// Worker results, then the button follows.
        fn pass(&mut self) {
            self.app.pump(Duration::from_millis(50));
            self.button.update(&mut self.player);
        }

        fn act(&mut self, action: Action) -> Transition<TestPlayer> {
            let transition = self.button.act(&action, &mut self.player);
            self.pass();
            transition
        }

        fn set(&mut self, availability: Availability) {
            self.copy.set_availability(availability);
            self.pass();
        }

        fn note_colour(&self) -> Option<Colour> {
            let scene = &self.player.host.kit.scene;
            scene
                .get(self.button.note.node())
                .and_then(|node| node.colour())
        }

        fn facts(&self) -> Option<(String, Colour)> {
            let texts = Texts::new(Language(*b"en"));
            let sources = self.app.library().sources().snapshot();
            DownloadWords::new(&texts).facts(&Entry::Game(self.game.clone()), &sources)
        }

        fn menu(&self) -> Option<Word> {
            DownloadChoice::of(&self.game, self.app.downloads()).map(|choice| choice.word())
        }

        fn download(&self) -> Option<Rc<Download>> {
            self.app.downloads().of(&self.game)
        }

        fn failures(&self) -> usize {
            let heard = self.heard.borrow();
            let failed =
                |notice: &&Notice| matches!(notice.kind, NoticeKind::DownloadFailed { .. });
            heard.iter().filter(failed).count()
        }
    }

    /// Each column of `ux.md` 3 in turn on one page: the buttons, the line below, the marquee's fact
    /// line and the menu row.
    #[test]
    fn each_state_of_an_online_game_on_its_page() {
        let mut page = Page::new("t53-states", true);

        // Online, not downloaded.
        assert!(page.button.is_shown() && page.button.main.button.is_enabled());
        assert_eq!(page.button.text(), "Download and play");
        assert_eq!(page.second(), "");
        let note = page.button.note.text().to_string();
        let parts = [
            "Amigaland",
            "Freely distributable",
            "1.2 MB",
            "saved to GAMES-1",
        ];
        assert!(parts.iter().all(|part| note.contains(part)), "{note}");
        assert_eq!(page.note_colour(), Some(theme::TEXT_DIM));
        let scene = &page.player.host.kit.scene;
        assert!(page.button.main.button.icon().is_some());
        assert!(
            !scene.get(page.button.main.track).unwrap().visible,
            "no bar"
        );
        let online = ("Online · Amigaland · 1.2 MB".to_string(), theme::TEXT_DIM);
        assert_eq!(page.facts(), Some(online));
        assert_eq!(page.menu(), None);

        // Failed: there is no client for the source in the tests, so the file counts as gone.
        page.act(Action::Accept);
        let download = page.download().expect("a download was started");
        assert_eq!(download.failure(), Some(DownloadFailure::FileGone));
        assert_eq!(page.button.text(), "Retry download");
        assert_eq!(page.second(), "Details");
        assert_eq!(page.button.note.text(), "The file is no longer there.");
        assert_eq!(page.note_colour(), Some(theme::ERROR));
        page.button.set_focus(&mut page.player, false);
        assert_eq!(page.button.main.button.ink(), theme::ERROR, "red words");
        page.button.set_focus(&mut page.player, true);
        assert_eq!(page.facts(), Some(("Download failed".into(), theme::ERROR)));
        assert_eq!(page.menu(), Some(Word::RemoveFailedDownload));
        assert_eq!(page.failures(), 1);
        let texts = Texts::new(Language(*b"en"));
        let heard = page.heard.borrow();
        let failed =
            (heard.iter()).find(|notice| matches!(notice.kind, NoticeKind::DownloadFailed { .. }));
        let toast = NoticeView::toast(&texts, failed.unwrap()).unwrap_or_default();
        drop(heard);
        assert!(
            toast.contains("Nebula Run could not be downloaded"),
            "{toast}"
        );
        assert!(toast.contains("no longer"), "{toast}");
        // Details: a dialog with the reason and the technical text; its Retry has the focus.
        page.act(Action::Right);
        assert!(page.button.on_second);
        let Transition::Open(mut dialog) = page.act(Action::Accept) else {
            panic!("the details open");
        };
        dialog.enter(&mut page.player);
        dialog.act(&Action::Accept, &mut page.player);
        page.pass();
        assert_eq!(page.failures(), 2, "tried again");
        page.act(Action::Left);
        page.act(Action::Accept);
        assert_eq!(page.failures(), 3, "Retry on the page");

        // Downloading, as if it ran: 510 KB of 1.2 MB.
        download.set_failure(None);
        download.set_bytes_done(522_240);
        page.set(Availability::Downloading {
            progress: 0.42,
            phase: Phase::Downloading,
        });
        assert_eq!(page.button.text(), "Downloading · 42 %");
        assert_eq!(page.second(), "Cancel");
        let bytes = "510 KB of 1.2 MB · from Amigaland · to GAMES-1";
        assert_eq!(page.button.note.text(), bytes);
        let scene = &page.player.host.kit.scene;
        assert!(
            scene.get(page.button.main.track).unwrap().visible,
            "the bar"
        );
        assert!(page.button.main.button.icon().is_none());
        assert_eq!(page.facts().unwrap().0, "Downloading · 42 %");
        assert_eq!(page.menu(), Some(Word::CancelDownload));
        page.set(Availability::Downloading {
            progress: 1.0,
            phase: Phase::Unpacking,
        });
        assert!(page.button.text().starts_with("Unpacking"));
        assert!(page.button.pulsing, "the bar pulses");
        page.set(Availability::Downloading {
            progress: 1.0,
            phase: Phase::Adding,
        });
        assert!(page.button.text().starts_with("Adding"));
        assert!(page.button.pulsing, "the bar pulses on");
        // Cancel: the download leaves (its job has ended already) and the game is online again.
        download.set_failure(Some(DownloadFailure::FileGone));
        page.act(Action::Right);
        page.act(Action::Accept);
        assert!(page.download().is_none());
        assert_eq!(page.button.text(), "Download and play");
        assert!(!page.button.on_second && page.second().is_empty());
        assert!(!page.button.pulsing);
        // The menu removes a failed download.
        page.act(Action::Accept);
        let remove = DownloadChoice::of(&page.game, page.app.downloads()).unwrap();
        remove.choose(&page.game, page.app.downloads());
        page.pass();
        assert!(page.download().is_none());
        assert_eq!(page.button.text(), "Download and play");

        // Source offline.
        let sources = page.app.library().sources().snapshot();
        let site = sources
            .iter()
            .find(|source| *source.id() == amigaland())
            .unwrap();
        site.set_state(SourceState::Offline);
        page.set(Availability::SourceOffline);
        assert_eq!(page.button.text(), "Download and play");
        assert!(!page.button.main.button.is_enabled());
        assert_eq!(page.button.note.text(), "Amigaland can't be reached");
        let offline = ("Online · Amigaland · offline".to_string(), theme::TEXT_DIM);
        assert_eq!(page.facts(), Some(offline));
        assert_eq!(page.menu(), None);
        page.act(Action::Accept);
        assert!(page.download().is_none(), "nothing starts");
        site.set_state(SourceState::Ready);

        // Local: the scan of a download's folder adds a local copy to the game.
        page.set(Availability::Downloading {
            progress: 0.9,
            phase: Phase::Adding,
        });
        assert!(!page.button.take_finished());
        let stick = Page::source(&page.app, "GAMES-1").id().clone();
        let local = copy_row(901, stick, "Amiga/Nebula Run/nebula-run.hdf");
        page.app.library().add(local, game_row());
        page.pass();
        assert!(!page.button.is_shown());
        let scene = &page.player.host.kit.scene;
        assert!(!scene.get(page.button.root()).unwrap().visible);
        assert!(page.button.take_finished(), "the page starts the game");
        assert!(!page.button.take_finished(), "once");
        assert_eq!(page.facts(), None, "the marquee shows the usual facts");
        assert_eq!(page.menu(), Some(Word::DeleteDownloadedFiles));
        let ready = Notice {
            kind: NoticeKind::DownloadFinished {
                game: page.game.clone(),
            },
            technical: None,
            actions: Vec::new(),
        };
        let ready = NoticeView::toast(&texts, &ready);
        assert_eq!(ready.as_deref(), Some("Nebula Run is ready"));
    }

    #[test]
    fn without_a_target_a_dialog_asks_where_downloads_go() {
        let mut page = Page::new("t53-target", false);
        assert!(page.app.sources().download_target().is_none());
        assert!(!page.button.note.text().contains("saved to"));
        // Cancel answers, and nothing starts.
        let Transition::Open(mut dialog) = page.act(Action::Accept) else {
            panic!("the question opens");
        };
        dialog.enter(&mut page.player);
        dialog.act(&Action::Back, &mut page.player);
        page.pass();
        assert!(page.download().is_none());
        assert!(page.app.notices().prompts().is_empty());
        // The first drive has the focus; choosing it starts the download.
        let Transition::Open(mut dialog) = page.act(Action::Accept) else {
            panic!("the question opens again");
        };
        assert!(
            page.download().is_none(),
            "nothing starts before the answer"
        );
        dialog.enter(&mut page.player);
        dialog.act(&Action::Accept, &mut page.player);
        page.pass();
        let target = page.app.sources().download_target().expect("chosen");
        let download = page.download().expect("the answer starts the download");
        assert_eq!(download.target().id(), target.id());
        assert!(page.app.notices().prompts().is_empty());
    }

    #[test]
    fn sizes_reasons_and_phases_read_well() {
        let texts = Texts::new(Language(*b"en"));
        let words = DownloadWords::new(&texts);
        assert_eq!(words.size(522_240), "510 KB");
        assert_eq!(words.size(1_258_291), "1.2 MB");
        assert_eq!(words.size(35_651_584), "34 MB");
        assert_eq!(words.size(1_503_238_554), "1.4 GB");
        let full = words.reason(DownloadFailure::TargetFull {
            needed: 12 << 20,
            free: 3 << 20,
        });
        assert!(full.contains("12 MB") && full.contains("3.0 MB"), "{full}");
        let large = words.reason(DownloadFailure::FileTooLarge { size: 5 << 30 });
        assert!(large.contains("5.0 GB"), "{large}");
        for failure in [
            DownloadFailure::NoNetwork,
            DownloadFailure::SourceNotAnswering,
            DownloadFailure::FileGone,
            DownloadFailure::TargetRemoved,
            DownloadFailure::FileDamaged,
            DownloadFailure::TargetReadOnly,
        ] {
            assert!(words.reason(failure).ends_with('.'), "{failure:?}");
        }
        assert_eq!(words.phase(Phase::Downloading, 0.42), "Downloading · 42 %");
        assert!(words.phase(Phase::Unpacking, 1.0).starts_with("Unpacking"));
    }
}
