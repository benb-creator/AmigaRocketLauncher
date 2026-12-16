//! `FirstStart` (`ux.md` 2.10, `first-start.svg`): shown once, and again at any start while ROMs or
//! games are missing. On a desktop it first asks where the games and the ROMs are. Three cards say
//! what is there (Amiga ROMs, games on the drives, online games); "Start browsing" is always there and
//! has the focus.

use std::rc::Rc;

use arl_core::App;
use arl_media::text::Fit;
use arl_model::{KickstartVersion, SourceId, SourceKind, SourceState};
use arl_observable::{List, Subscriptions};

use super::details::Named;
use super::library::{Captions, LibraryScreen};
use super::{Hint, Overlay, Screen, Transition, canvas_width};
use crate::anim::{Animation, Target};
use crate::bind::Watch;
use crate::text::Label;
use crate::texts::{Texts, Word};
use crate::texture::Icon;
use crate::widget::button::{Button, Look, add_icon, add_plate, add_rect, set_area, set_position};
use crate::widget::dialog::Dialog;
use crate::widget::folder_picker::FolderPicker;
use crate::widget::rom_dialog::RomDialog;
use crate::widget::switch::Switch;
use crate::{Action, NodeId, NodeKind, Scene, ShapeNode, Ui, theme};

/// The welcome page with the three cards.
pub struct FirstStart {
    app: Rc<App>,
    texts: Texts,
    captions: Captions,
    root: NodeId,
    /// The group of the cards; hidden while the folder step shows.
    cards: NodeId,
    /// The first step on a desktop, until it is done.
    step: Option<FolderStep>,
    title: Label,
    subtitle: Label,
    roms: Card,
    games: Card,
    online: Card,
    /// The scan progress under the games card: track and amber part; hidden without a known total.
    track: NodeId,
    progress: NodeId,
    /// Shown while no ROM is found.
    get_roms: Button,
    switch: Switch,
    start: Button,
    note: Label,
    focus: Item,
    /// The last pointer position, in canvas units.
    pointer: (f32, f32),
    /// The ROMs, the sources, the online sources or the switch changed.
    changed: Watch,
    _subscriptions: Subscriptions,
}

/// What can have the focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Item {
    GameFolders,
    RomFolder,
    Continue,
    GetRoms,
    Online,
    Start,
}

/// The first step on a desktop: where the games are (several folders) and, if wanted, the ROMs.
struct FolderStep {
    root: NodeId,
    title: Label,
    subtitle: Label,
    games: Card,
    roms: Card,
    choose_games: Button,
    choose_roms: Button,
    next: Button,
    picker: FolderPicker,
    /// What the picker was asked for: the game folders, else the ROM folder.
    for_games: bool,
}

impl FolderStep {
    fn new(ui: &mut Ui, parent: NodeId, x: f32, texts: &Texts) -> FolderStep {
        let scene = ui.scene();
        let root = scene.add(parent, NodeKind::Group);
        let mut title = Label::new(scene, root, theme::DISPLAY_L, Fit::default());
        let fit = Fit {
            width: Card::WIDTH,
            lines: 2,
            ..Fit::default()
        };
        let mut subtitle = Label::new(scene, root, theme::BODY, fit);
        subtitle.set_colour(scene, theme::TEXT_DIM);
        set_position(scene, title.root(), x, FirstStart::TITLE_Y);
        set_position(scene, subtitle.root(), x, FirstStart::TITLE_Y + 76.0);
        title.set_text(ui, texts.get(Word::WhereGames), None);
        subtitle.set_text(ui, texts.get(Word::WhereGamesText), None);
        let card_y = |at: f32| FirstStart::CARDS_Y + at * FirstStart::CARD_PITCH;
        let (games, roms) = (texts.get(Word::GameFoldersCard), texts.get(Word::WhereRoms));
        let games = Card::new(ui, root, (x, card_y(0.0)), Icon::Folder, games);
        let roms = Card::new(ui, root, (x, card_y(1.0)), Icon::Chip, roms);
        let mut button = |at: f32| {
            let button = Button::new(ui, root, texts.get(Word::ChooseFolder), Look::RAISED);
            let left = x + Card::WIDTH - 28.0 - button.width();
            let top = card_y(at) + (Card::HEIGHT - Button::HEIGHT) / 2.0;
            set_position(ui.scene(), button.root(), left, top);
            button
        };
        let (mut choose_games, choose_roms) = (button(0.0), button(1.0));
        let next = Button::new(ui, root, texts.get(Word::Continue), Look::RAISED);
        set_position(ui.scene(), next.root(), x, FirstStart::START_Y);
        choose_games.set_focus(ui, true);
        FolderStep {
            root,
            title,
            subtitle,
            games,
            roms,
            choose_games,
            choose_roms,
            next,
            picker: FolderPicker::default(),
            for_games: true,
        }
    }

    fn update(&mut self, ui: &mut Ui) {
        for label in [&mut self.title, &mut self.subtitle] {
            label.update(ui);
        }
        for card in [&mut self.games, &mut self.roms] {
            card.update(ui);
        }
        for button in [
            &mut self.choose_games,
            &mut self.choose_roms,
            &mut self.next,
        ] {
            button.update(ui);
        }
    }
}

/// The state icon of a card.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum State {
    /// A tick in a circle in `ok`.
    Done,
    /// A warning in `accent`.
    Missing,
    /// Still looking, or nothing to say: the icon of what the card is about, in `text-dim`.
    Busy,
    Idle,
}

/// One card: a plate with a state icon, a title and one or two lines; as high as its text.
struct Card {
    plate: NodeId,
    icon: NodeId,
    /// What the card is about: ROMs, drives, online sources.
    subject: Icon,
    title: Label,
    text: Label,
}

impl Card {
    const WIDTH: f32 = 1080.0;
    /// With one line of text.
    const HEIGHT: f32 = 136.0;
    /// Between cards.
    const GAP: f32 = 16.0;
    const ICON: f32 = 48.0;
    /// Where title and text start, right of the icon.
    const TEXT_X: f32 = 112.0;
    /// Room on the right for the card's button or switch.
    const AFTER: f32 = 280.0;

    fn new(ui: &mut Ui, parent: NodeId, (x, y): (f32, f32), subject: Icon, title: &str) -> Card {
        let scene = ui.scene();
        let area = [x, y, Self::WIDTH, Self::HEIGHT];
        let plate = add_plate(scene, parent, theme::SURFACE, area, theme::RADIUS_BUTTON);
        let at = (x + 36.0, y + (Self::HEIGHT - Self::ICON) / 2.0);
        let icon = add_icon(scene, parent, subject, theme::TEXT_DIM, at, Self::ICON);
        let mut title_label = Label::new(scene, parent, theme::HEADING, Fit::default());
        let fit = Fit {
            width: Self::WIDTH - Self::TEXT_X - Self::AFTER,
            lines: 2,
            ..Fit::default()
        };
        let mut text = Label::new(scene, parent, theme::META, fit);
        text.set_colour(scene, theme::TEXT_DIM);
        title_label.set_text(ui, title, None);
        let scene = ui.scene();
        set_position(scene, title_label.root(), x + Self::TEXT_X, y + 24.0);
        set_position(scene, text.root(), x + Self::TEXT_X, y + 70.0);
        Card {
            plate,
            icon,
            subject,
            title: title_label,
            text,
        }
    }

    /// The design's height for one line of text, a line more for a second.
    fn height(&self) -> f32 {
        Self::HEIGHT + (self.text.size().1 - theme::META.line).max(0.0)
    }

    /// Puts the card's top at `y`; its bottom.
    fn place(&self, scene: &mut Scene, y: f32) -> f32 {
        let height = self.height();
        let x = scene.get(self.plate).map_or(0.0, |plate| plate.x);
        set_area(scene, self.plate, [x, y, Self::WIDTH, height]);
        let icon = (x + 36.0, y + (height - Self::ICON) / 2.0);
        set_position(scene, self.icon, icon.0, icon.1);
        set_position(scene, self.title.root(), x + Self::TEXT_X, y + 24.0);
        set_position(scene, self.text.root(), x + Self::TEXT_X, y + 70.0);
        y + height
    }

    /// The top of a control of `height` in the middle of the card.
    fn middle(&self, scene: &Scene, height: f32) -> f32 {
        let y = scene.get(self.plate).map_or(0.0, |plate| plate.y);
        y + (self.height() - height) / 2.0
    }

    fn set(&mut self, ui: &mut Ui, state: State, text: &str) {
        let (icon, colour) = match state {
            State::Done => (Icon::CheckCircle, theme::OK),
            State::Missing => (Icon::Warning, theme::ACCENT),
            State::Busy | State::Idle => (self.subject, theme::TEXT_DIM),
        };
        ui.scene().node(self.icon).kind = NodeKind::icon(icon, colour);
        self.text.set_text(ui, text, None);
    }

    fn update(&mut self, ui: &mut Ui) {
        self.title.update(ui);
        self.text.update(ui);
    }
}

impl FirstStart {
    /// The key in the UI's part of the session that marks the first start as seen.
    const SEEN: &str = "first_start_seen";
    const TITLE_Y: f32 = 134.0;
    const CARDS_Y: f32 = 290.0;
    const CARD_PITCH: f32 = 152.0;
    const START_Y: f32 = 761.0;

    /// Whether the first start shows: it has never shown, or ROMs or games are missing.
    pub fn is_needed(app: &App) -> bool {
        let seen = app.session().ui_state().get(Self::SEEN) == Some(&true.into());
        !seen
            || app.roms().set().list().is_empty()
            || !app
                .library()
                .sources()
                .snapshot()
                .iter()
                .any(|source| *source.kind() != SourceKind::Online && source.game_count() > 0)
    }

    pub fn new(ui: &mut Ui) -> FirstStart {
        let app = ui.app().clone();
        let texts = Texts::new(ui.texts().language());
        let captions = Captions::new(texts.language(), app.library().sources());
        let x = (canvas_width(ui.scene()) - Card::WIDTH) / 2.0;
        let scene = ui.scene();
        let parent = scene.root();
        let page = scene.add(parent, NodeKind::Group);
        add_rect(
            scene,
            page,
            theme::BG,
            [0.0, 0.0, theme::MAX_WIDTH, theme::HEIGHT],
        );
        let root = scene.add(page, NodeKind::Group);
        let mut title = Label::new(scene, root, theme::DISPLAY_L, Fit::default());
        let mut subtitle = Label::new(scene, root, theme::BODY, Fit::default());
        subtitle.set_colour(scene, theme::TEXT_DIM);
        let mut note = Label::new(scene, root, theme::META, Fit::default());
        note.set_colour(scene, theme::TEXT_DIM);
        let welcome = texts.fill(Word::Welcome, &[texts.get(Word::AppName)]);
        title.set_text(ui, &welcome, None);
        subtitle.set_text(ui, texts.get(Word::TwoThings), None);
        note.set_text(ui, texts.get(Word::BrowseNow), None);
        let card_y = |at: f32| Self::CARDS_Y + at * Self::CARD_PITCH;
        let roms = (x, card_y(0.0));
        let roms = Card::new(ui, root, roms, Icon::Chip, texts.get(Word::AmigaRoms));
        let games = (x, card_y(1.0));
        let mut games = Card::new(ui, root, games, Icon::Usb, texts.get(Word::GamesOnDrives));
        let online = (x, card_y(2.0));
        let online = Card::new(
            ui,
            root,
            online,
            Icon::Cloud,
            texts.get(Word::OnlineGamesCard),
        );
        // A bar along the foot of the games card, under its text, which keeps to one line above it.
        let bar_y = card_y(1.0) + Card::HEIGHT - 18.0;
        let bar_width = Card::WIDTH - Card::TEXT_X - 36.0;
        let fit = Fit {
            width: bar_width,
            lines: 1,
            ..Fit::default()
        };
        games.text.set_fit(ui, fit);
        let scene = ui.scene();
        let area = [x + Card::TEXT_X, bar_y, bar_width, 6.0];
        let track = add_plate(scene, root, theme::LINE, area, ShapeNode::PILL);
        let area = [x + Card::TEXT_X, bar_y, 0.0, 6.0];
        let progress = add_plate(scene, root, theme::ACCENT, area, ShapeNode::PILL);
        let get_roms = Button::new(ui, root, texts.get(Word::GetRoms), Look::RAISED);
        let button_y = Self::CARDS_Y + (Card::HEIGHT - Button::HEIGHT) / 2.0;
        let right = x + Card::WIDTH - 28.0;
        set_position(
            ui.scene(),
            get_roms.root(),
            right - get_roms.width(),
            button_y,
        );
        let words = [texts.get(Word::Off), texts.get(Word::On)];
        let shown = app.browser().visibility().show_online().get();
        let switch = Switch::new(ui, root, words, shown);
        let switch_y =
            Self::CARDS_Y + 2.0 * Self::CARD_PITCH + (Card::HEIGHT - Switch::HEIGHT) / 2.0;
        set_position(ui.scene(), switch.root(), right - switch.width(), switch_y);
        let mut start = Button::new(ui, root, texts.get(Word::StartBrowsing), Look::RAISED);
        set_position(ui.scene(), start.root(), x, Self::START_Y);
        let note_y = Self::START_Y + (Button::HEIGHT - theme::META.line) / 2.0;
        let scene = ui.scene();
        set_position(
            scene,
            note.root(),
            x + start.width() + theme::SPACE[4],
            note_y,
        );
        set_position(scene, title.root(), x, Self::TITLE_Y);
        set_position(scene, subtitle.root(), x, Self::TITLE_Y + 76.0);
        start.set_focus(ui, true);
        let changed = Watch::new(ui.frames());
        let mut subscriptions = Subscriptions::default();
        // The sources' list tracks their states and game counts.
        subscriptions.add(changed.on(app.library().sources().changed()));
        subscriptions.add(changed.on(app.online().sources().changed()));
        subscriptions.add(changed.on(app.roms().set().list().changed()));
        subscriptions.add(changed.on(app.roms().scanning().changed()));
        subscriptions.add(changed.on(app.browser().visibility().show_online().changed()));
        let library = &app.settings().library;
        subscriptions.add(changed.on(library.device_folders.value().changed()));
        subscriptions.add(changed.on(app.settings().emulation.rom_folder.value().changed()));
        // A desktop asks first where games and ROMs are, until the first start was seen once and
        // there is a game folder.
        let seen = app.session().ui_state().get(Self::SEEN) == Some(&true.into());
        let asked = seen && !library.device_folders.value().get().is_empty();
        let step = (!app.capabilities().kiosk && !asked).then(|| {
            ui.scene().node(root).visible = false;
            FolderStep::new(ui, page, x, &texts)
        });
        let focus = match step {
            Some(_) => Item::GameFolders,
            None => Item::Start,
        };
        if step.is_some() {
            start.set_focus(ui, false);
        }
        let mut first = FirstStart {
            app,
            texts,
            captions,
            root: page,
            cards: root,
            step,
            title,
            subtitle,
            roms,
            games,
            online,
            track,
            progress,
            get_roms,
            switch,
            start,
            note,
            focus,
            pointer: (-1.0, -1.0),
            changed,
            _subscriptions: subscriptions,
        };
        first.show(ui);
        first
    }

    /// Shows online games. The first time, a dialog asks before (`ux.md` 2.3); its "Turn on" also lets the
    /// online lists be fetched (`Settings.online.confirmed`). For every switch to online games: the
    /// top bar, the View panel, this page and the empty library.
    pub fn show_online(app: &Rc<App>, texts: &Texts) -> Transition {
        if app.settings().online.confirmed.value().get() {
            app.browser().visibility().show_online().set(true);
            return Transition::Stay;
        }
        let names = Self::online_names(app);
        let names = match names.is_empty() {
            true => texts.get(Word::SitesThatAllowIt).to_string(),
            false => names,
        };
        let app = app.clone();
        let dialog = Dialog::new(
            texts.get(Word::ShowOnlineTitle),
            texts.fill(Word::ShowOnlineText, &[&names]),
        )
        .button(texts.get(Word::TurnOn), move |_| {
            app.settings().online.confirmed.set(true);
            app.browser().visibility().show_online().set(true);
            Transition::Close
        })
        .safe()
        .button(texts.get(Word::NotNow), |_| Transition::Close)
        .cancel();
        Transition::Open(Box::new(dialog))
    }

    /// The names of the online sources, "Amigaland, archive.org, Aminet"; empty before their lists load.
    fn online_names(app: &App) -> String {
        let names: Vec<_> = (app.online().sources().snapshot().iter())
            .map(|source| source.name())
            .collect();
        names.join(", ")
    }

    /// "a", "a and b", "a, b and c".
    fn and_list(texts: &Texts, items: &[String]) -> String {
        match items.split_last() {
            Some((last, rest)) if !rest.is_empty() => {
                texts.fill(Word::Both, &[&rest.join(", "), last])
            }
            _ => items.concat(),
        }
    }

    /// Shows the state of ROMs, drives and online games in the cards.
    fn show(&mut self, ui: &mut Ui) {
        let texts = &self.texts;
        // Amiga ROMs.
        let roms = self.app.roms();
        let found = roms.set().list().snapshot();
        let (state, text) = if found.is_empty() {
            match roms.scanning().get() {
                true => (State::Busy, texts.get(Word::LookingForRoms).to_string()),
                false => (State::Missing, texts.get(Word::RomsMissing).to_string()),
            }
        } else {
            let mut versions: Vec<KickstartVersion> = (found.iter())
                .map(|rom| rom.identity.kickstart.version)
                .collect();
            versions.sort();
            versions.dedup();
            let versions: Vec<String> = versions
                .iter()
                .map(|version| version.name().into())
                .collect();
            // "on GAMES-1", or the folder of ROMs found outside sticks: "in Kickstarts".
            let mut places: Vec<String> = Vec::new();
            for rom in &found {
                let place = match &rom.source {
                    SourceId::Device => {
                        let folder = rom.path.parent().and_then(|folder| folder.file_name());
                        let folder =
                            folder.map_or_else(String::new, |name| name.to_string_lossy().into());
                        texts.fill(Word::InFolder, &[&folder])
                    }
                    id => texts.fill(Word::OnDrive, &[&self.captions.place(id)]),
                };
                if !places.contains(&place) {
                    places.push(place);
                }
            }
            let kickstart = texts.fill(Word::Kickstart, &[&Self::and_list(texts, &versions)]);
            let text = texts.fill(
                Word::RomFound,
                &[&kickstart, &Self::and_list(texts, &places)],
            );
            (State::Done, text)
        };
        self.roms.set(ui, state, &text);
        // The folder step: the chosen folders, and the ROMs found or the ROM folder.
        if let Some(step) = &mut self.step {
            let settings = self.app.settings();
            let folders = settings.library.device_folders.value().get();
            let paths: Vec<String> = folders.iter().map(|folder| Texts::path(folder)).collect();
            let line = match paths.as_slice() {
                [] => (State::Idle, texts.get(Word::NoGameFolder).to_string()),
                _ => (State::Done, paths.join(", ")),
            };
            step.games.set(ui, line.0, &line.1);
            let line = match (
                found.is_empty(),
                settings.emulation.rom_folder.value().get(),
            ) {
                (false, _) => (State::Done, text),
                (true, Some(folder)) => (state, Texts::path(&folder)),
                (true, None) => (State::Idle, texts.get(Word::RomFolderOptional).to_string()),
            };
            step.roms.set(ui, line.0, &line.1);
        }
        let missing = found.is_empty();
        ui.scene().node(self.get_roms.root()).visible = missing;
        if !missing && self.focus == Item::GetRoms {
            self.set_focus(ui, Item::Online);
        }
        // Games on the drives: each stick, and this device when it has games. One drive by its name,
        // several as a total, so the line stays one line above the bar.
        let texts = &self.texts;
        let sources = self.app.library().sources().snapshot();
        let (mut drives, mut busy, mut games) = (Vec::new(), 0, 0);
        let (mut done, mut total) = (0, 0);
        for source in &sources {
            let (count, kind) = (source.game_count(), *source.kind());
            let name = match kind {
                SourceKind::Stick => format!("{} · {}", texts.get(Word::Usb), source.name()),
                SourceKind::Device if count > 0 => texts.source(source),
                _ => continue,
            };
            let scanning = match source.state() {
                SourceState::Connected => true,
                SourceState::Scanning {
                    done: now,
                    total: all,
                } => {
                    if let Some(all) = all {
                        (done, total) = (done + now, total + all);
                    }
                    true
                }
                _ => false,
            };
            busy += usize::from(scanning);
            games += count;
            drives.push((name, count, scanning));
        }
        let state = match (busy, games) {
            (0, 0) => State::Missing,
            (0, _) => State::Done,
            _ => State::Busy,
        };
        let count = |drives: usize| match drives {
            1 => texts.get(Word::OneDrive).to_string(),
            drives => texts.fill(Word::Drives, &[&drives.to_string()]),
        };
        let line = match drives.as_slice() {
            [(name, count, true)] => {
                texts.fill(Word::StillScanning, &[name, &self.captions.games(*count)])
            }
            [(name, count, false)] if *count > 0 => {
                texts.fill(Word::DriveGames, &[name, &self.captions.games(*count)])
            }
            [_, _, ..] if busy > 0 => texts.fill(
                Word::DrivesScanning,
                &[
                    &self.captions.games(games),
                    &count(drives.len()),
                    &count(busy),
                ],
            ),
            [_, _, ..] if games > 0 => texts.fill(
                Word::GamesOn,
                &[&self.captions.games(games), &count(drives.len())],
            ),
            _ => texts.get(Word::InsertStick).to_string(),
        };
        self.games.set(ui, state, &line);
        let shown = total > 0;
        for node in [self.track, self.progress] {
            ui.scene().node(node).visible = shown;
        }
        if shown {
            let track = ui
                .scene()
                .get(self.track)
                .expect("the track is in the scene");
            let [x, y, height] = [track.x, track.y, track.height];
            let width = track.width * done.min(total) as f32 / total as f32;
            set_area(ui.scene(), self.progress, [x, y, width, height]);
        }
        // Online games.
        let names = Self::online_names(&self.app);
        let text = match names.is_empty() {
            true => self.texts.get(Word::OnlineSites).to_string(),
            false => self.texts.fill(Word::OnlineGamesFrom, &[&names]),
        };
        let on = self.app.browser().visibility().show_online().get();
        let state = if on { State::Done } else { State::Idle };
        self.online.set(ui, state, &text);
        self.switch.set_on(ui, on);
        self.lay_out(ui.scene());
    }

    /// Puts the cards under each other, each as high as its text, with their controls, and the
    /// button at the foot below them; the same for the folder step.
    fn lay_out(&self, scene: &mut Scene) {
        let x = (canvas_width(scene) - Card::WIDTH) / 2.0;
        let right = |width: f32| x + Card::WIDTH - 28.0 - width;
        // The design's foot button, or lower when the cards grew.
        let foot = |bottom: f32| (bottom + 31.0).max(Self::START_Y);
        let games = self.roms.place(scene, Self::CARDS_Y) + Card::GAP;
        let online = self.games.place(scene, games) + Card::GAP;
        let start = foot(self.online.place(scene, online));
        let top = self.roms.middle(scene, Button::HEIGHT);
        set_position(
            scene,
            self.get_roms.root(),
            right(self.get_roms.width()),
            top,
        );
        let top = self.online.middle(scene, Switch::HEIGHT);
        set_position(scene, self.switch.root(), right(self.switch.width()), top);
        let bar = games + self.games.height() - 18.0;
        for node in [self.track, self.progress] {
            scene.node(node).y = bar;
        }
        set_position(scene, self.start.root(), x, start);
        let note = (
            start + (Button::HEIGHT - theme::META.line) / 2.0,
            self.start.width(),
        );
        set_position(
            scene,
            self.note.root(),
            x + note.1 + theme::SPACE[4],
            note.0,
        );
        if let Some(step) = &self.step {
            let roms = step.games.place(scene, Self::CARDS_Y) + Card::GAP;
            let next = foot(step.roms.place(scene, roms));
            for (card, button) in [
                (&step.games, &step.choose_games),
                (&step.roms, &step.choose_roms),
            ] {
                let top = card.middle(scene, Button::HEIGHT);
                set_position(scene, button.root(), right(button.width()), top);
            }
            set_position(scene, step.next.root(), x, next);
        }
    }

    /// The items that can have the focus, top to bottom.
    fn items(&self) -> Vec<Item> {
        if self.step.is_some() {
            return vec![Item::GameFolders, Item::RomFolder, Item::Continue];
        }
        let roms = self.app.roms().set().list().is_empty();
        [
            (Item::GetRoms, roms),
            (Item::Online, true),
            (Item::Start, true),
        ]
        .into_iter()
        .filter_map(|(item, shown)| shown.then_some(item))
        .collect()
    }

    fn set_focus(&mut self, ui: &mut Ui, item: Item) {
        if let Some(step) = &mut self.step {
            step.choose_games.set_focus(ui, item == Item::GameFolders);
            step.choose_roms.set_focus(ui, item == Item::RomFolder);
            step.next.set_focus(ui, item == Item::Continue);
        }
        self.get_roms.set_focus(ui, item == Item::GetRoms);
        self.switch.set_focus(ui, item == Item::Online);
        self.start.set_focus(ui, item == Item::Start);
        self.focus = item;
    }

    /// The item under a point of the canvas.
    fn item_at(&self, ui: &mut Ui, (x, y): (f32, f32)) -> Option<Item> {
        let scene = ui.scene();
        let switch = scene.get(self.switch.root())?;
        let on_switch = x >= switch.x
            && x < switch.x + switch.width
            && y >= switch.y
            && y < switch.y + switch.height;
        let step = self.step.as_ref();
        let on =
            |button: Option<&Button>| button.is_some_and(|button| button.contains(scene, (x, y)));
        self.items().into_iter().find(|item| match item {
            Item::GameFolders => on(step.map(|step| &step.choose_games)),
            Item::RomFolder => on(step.map(|step| &step.choose_roms)),
            Item::Continue => on(step.map(|step| &step.next)),
            Item::GetRoms => self.get_roms.contains(scene, (x, y)),
            Item::Online => on_switch,
            Item::Start => self.start.contains(scene, (x, y)),
        })
    }

    /// The folder step is done: the cards come in, with Start browsing focused.
    fn finish_step(&mut self, ui: &mut Ui) {
        let Some(step) = self.step.take() else {
            return;
        };
        ui.scene().remove(step.root);
        let scene = ui.scene();
        scene.node(self.cards).visible = true;
        scene.node(self.cards).opacity = 0.0;
        ui.animator()
            .animate(self.cards, Target::Opacity(1.0), Animation::StartFade);
        self.set_focus(ui, Item::Start);
    }

    /// Does what the focused item stands for.
    fn choose(&mut self, ui: &mut Ui) -> Transition {
        let settings = self.app.settings();
        if let Some(step) = &mut self.step {
            let (button, title, start, many) = match self.focus {
                Item::GameFolders => {
                    let folders = settings.library.device_folders.value().get();
                    let start = folders.first().cloned();
                    (&mut step.choose_games, Word::WhereGames, start, true)
                }
                Item::RomFolder => {
                    let start = settings.emulation.rom_folder.value().get();
                    (&mut step.choose_roms, Word::WhereRoms, start, false)
                }
                _ => {
                    self.finish_step(ui);
                    return Transition::Stay;
                }
            };
            button.press(ui);
            step.for_games = many;
            let title = self.texts.get(title);
            step.picker.ask(ui, title, start.as_deref(), many);
            return Transition::Stay;
        }
        match self.focus {
            Item::GetRoms => {
                self.get_roms.press(ui);
                // The dialog of Play, for the machine of games without own settings.
                let settings = self.app.settings();
                let machine = settings.emulation.machine.value().get().machine();
                let (needed, found) = self.app.roms().set().needed_and_found(&machine);
                let dialog = RomDialog::new(&self.texts, machine.model, &needed, &found);
                Transition::Open(Box::new(dialog.dialog(&self.texts, &self.app)))
            }
            Item::Online => {
                let online = self.app.browser().visibility().show_online();
                if online.get() {
                    online.set(false);
                    return Transition::Stay;
                }
                Self::show_online(&self.app, &self.texts)
            }
            Item::GameFolders | Item::RomFolder | Item::Continue => Transition::Stay,
            Item::Start => {
                self.start.press(ui);
                let session = self.app.session();
                let mut state = session.ui_state();
                if !state.is_object() {
                    state = serde_json::json!({});
                }
                state[Self::SEEN] = true.into();
                session.set_ui_state(state);
                Transition::Replace(Box::new(LibraryScreen::new(ui)))
            }
        }
    }
}

impl Screen for FirstStart {
    fn root(&self) -> NodeId {
        self.root
    }

    fn enter(&mut self, ui: &mut Ui) {
        ui.scene().set_background(theme::BG);
        ui.scene().node(self.root).opacity = 0.0;
        ui.animator()
            .animate(self.root, Target::Opacity(1.0), Animation::StartFade);
    }

    fn leave(&mut self, ui: &mut Ui) {
        ui.animator()
            .animate(self.root, Target::Opacity(0.0), Animation::StartFade);
    }

    fn update(&mut self, ui: &mut Ui) {
        if self.changed.take() {
            self.show(ui);
        }
        for card in [&mut self.roms, &mut self.games, &mut self.online] {
            card.update(ui);
        }
        for label in [&mut self.title, &mut self.subtitle, &mut self.note] {
            label.update(ui);
        }
        self.get_roms.update(ui);
        self.switch.update(ui);
        self.start.update(ui);
        if let Some(step) = &mut self.step {
            step.update(ui);
        }
    }

    /// The folders chosen in the folder step go into the settings; without a folder dialog, the
    /// path entry opens.
    fn next(&mut self, _ui: &mut Ui) -> Transition {
        let Some(step) = &self.step else {
            return Transition::Stay;
        };
        let settings = self.app.settings();
        match step.picker.take(&self.texts) {
            Some(Ok(folders)) if step.for_games => settings.library.add_folders(folders),
            Some(Ok(folders)) => {
                if let Some(folder) = folders.into_iter().next() {
                    settings.emulation.rom_folder.set(Some(folder));
                }
            }
            Some(Err(entry)) => return Transition::Open(Box::new(entry) as Box<dyn Overlay>),
            None => {}
        }
        Transition::Stay
    }

    fn act(&mut self, action: &Action, ui: &mut Ui) -> Transition {
        let items = self.items();
        let at = items
            .iter()
            .position(|item| *item == self.focus)
            .unwrap_or(0);
        match action {
            Action::Up if at > 0 => self.set_focus(ui, items[at - 1]),
            Action::Down if at + 1 < items.len() => self.set_focus(ui, items[at + 1]),
            Action::Accept => return self.choose(ui),
            Action::Back if self.step.is_some() => self.finish_step(ui),
            Action::Back => {
                self.focus = Item::Start;
                return self.choose(ui);
            }
            Action::Point(x, y) => {
                self.pointer = (*x, *y);
                if let Some(item) = self.item_at(ui, self.pointer) {
                    self.set_focus(ui, item);
                }
            }
            Action::Click if self.item_at(ui, self.pointer) == Some(self.focus) => {
                return self.choose(ui);
            }
            Action::Fullscreen | Action::Help | Action::Menu => return Transition::Pass,
            _ => {}
        }
        Transition::Stay
    }

    fn hints(&self) -> Vec<Hint> {
        let back = match self.step {
            Some(_) => Word::Continue,
            None => Word::StartBrowsing,
        };
        [(Action::Accept, Word::Select), (Action::Back, back)]
            .map(|(action, word)| Hint {
                action,
                label: self.texts.get(word),
            })
            .to_vec()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use arl_model::{
        AmigaModel, Kickstart, KickstartRom, OnlineKey, RomIdentity, RomRole, Source, StickId,
    };

    use std::time::Instant;

    use super::*;
    use crate::screen::library::tests::{add, stick};
    use crate::screen::settings::tests::Bench;
    use crate::screen::{Navigator, ToastAction};

    fn rom(version: KickstartVersion, source: SourceId) -> Rc<KickstartRom> {
        Rc::new(KickstartRom {
            identity: RomIdentity {
                kickstart: Kickstart {
                    version,
                    revision: (0, 0),
                },
                models: vec![AmigaModel::A1200],
                role: RomRole::Kickstart,
                crc32: 0,
                sha1: [0; 20],
            },
            source,
            path: Arc::from(std::path::Path::new("/roms/kick.rom")),
            encoded: false,
            from_thea1200: false,
        })
    }

    #[test]
    fn the_cards_follow_roms_drives_and_the_online_switch() {
        let mut bench = Bench::new("first-start");
        let app = bench.app();
        // The ROM search of this device at start would take the ROMs the test adds away again.
        while app.roms().scanning().get() {
            app.wait(Some(Duration::from_millis(10)));
            app.pump(Duration::from_millis(50));
        }
        assert!(FirstStart::is_needed(&app), "never seen, nothing found");
        let mut first = FirstStart::new(&mut bench.ui);
        first.enter(&mut bench.ui);
        // A desktop asks for folders first; Back goes on to the cards.
        first.act(&Action::Back, &mut bench.ui);
        assert!(first.roms.text.text().contains("No Kickstart ROM"));
        assert!(first.games.text.text().contains("Insert a USB stick"));
        assert_eq!(first.focus, Item::Start, "Start browsing has the focus");
        assert_eq!(first.items(), [Item::GetRoms, Item::Online, Item::Start]);

        // A stick being scanned with two games found so far, then ready; its ROMs.
        let source = Source::new(stick(), SourceKind::Stick, "GAMES-1".into(), None, None);
        source.set_state(SourceState::Scanning {
            done: 62,
            total: Some(100),
        });
        app.library().sources().push(source.clone());
        add(app.library(), 1, "Agony", None);
        add(app.library(), 2, "Turrican", None);
        bench.pass(&mut first);
        assert!(
            first.games.text.text().contains("2 games so far"),
            "{}",
            first.games.text.text()
        );
        assert!(bench.ui.scene().get(first.progress).unwrap().visible);
        source.set_state(SourceState::Ready);
        let list = app.roms().set().list();
        list.push(rom(KickstartVersion::V3_1, source.id().clone()));
        list.push(rom(KickstartVersion::V1_3, SourceId::Device));
        bench.pass(&mut first);
        assert_eq!(first.games.text.text(), "USB · GAMES-1: 2 games");
        assert!(!bench.ui.scene().get(first.progress).unwrap().visible);
        assert_eq!(
            first.roms.text.text(),
            "Kickstart 1.3 and 3.1 found on GAMES-1 and in roms"
        );
        assert_eq!(first.items(), [Item::Online, Item::Start], "Get ROMs goes");

        // The online switch asks the first time; once confirmed, it switches at once.
        app.online().sources().push(Source::new(
            SourceId::Online(OnlineKey("aminet".into())),
            SourceKind::Online,
            "Aminet".into(),
            None,
            None,
        ));
        bench.pass(&mut first);
        assert!(first.online.text.text().contains("Aminet"));
        first.act(&Action::Up, &mut bench.ui);
        assert_eq!(first.focus, Item::Online);
        assert!(matches!(
            first.act(&Action::Accept, &mut bench.ui),
            Transition::Open(_)
        ));
        assert!(!app.browser().visibility().show_online().get());
        app.settings().online.confirmed.set(true);
        assert!(matches!(
            first.act(&Action::Accept, &mut bench.ui),
            Transition::Stay
        ));
        bench.pass(&mut first);
        assert!(first.switch.is_on());
        first.act(&Action::Accept, &mut bench.ui);
        assert!(!app.browser().visibility().show_online().get());

        // Start browsing goes to the library and marks the first start as seen; with ROMs and games
        // it does not come again.
        first.act(&Action::Down, &mut bench.ui);
        assert!(matches!(
            first.act(&Action::Accept, &mut bench.ui),
            Transition::Replace(_)
        ));
        assert!(!FirstStart::is_needed(&app));
        list.replace_all(Vec::new());
        assert!(FirstStart::is_needed(&app), "the ROMs went");
    }

    #[test]
    fn a_desktop_asks_first_where_the_games_are() {
        let mut bench = Bench::new("first-start-folders");
        let app = bench.app();
        let mut first = FirstStart::new(&mut bench.ui);
        first.enter(&mut bench.ui);
        bench.pass(&mut first);
        let step = first
            .step
            .as_ref()
            .expect("a desktop asks for folders first");
        assert_eq!(step.title.text(), "Where are your Amiga games?");
        assert!(step.games.text.text().contains("No folder"));
        assert!(step.roms.text.text().contains("Optional"));
        assert!(!bench.ui.scene().get(first.cards).unwrap().visible);
        assert_eq!(first.focus, Item::GameFolders);
        assert_eq!(first.hints()[1].label, "Continue");

        // The headless display has no folder dialog: the path entry opens.
        assert!(matches!(
            first.act(&Action::Accept, &mut bench.ui),
            Transition::Stay
        ));
        assert!(matches!(first.next(&mut bench.ui), Transition::Open(_)));
        let folder = bench.home().join("Amiga games");
        app.settings().library.add_folders([folder.clone()]);
        bench.pass(&mut first);
        let step = first.step.as_ref().unwrap();
        assert!(step.games.text.text().contains("Amiga games"));

        first.act(&Action::Down, &mut bench.ui);
        first.act(&Action::Down, &mut bench.ui);
        assert_eq!(first.focus, Item::Continue);
        first.act(&Action::Accept, &mut bench.ui);
        assert!(first.step.is_none());
        assert!(bench.ui.scene().get(first.cards).unwrap().visible);
        assert_eq!(first.focus, Item::Start);
    }

    #[test]
    fn several_drives_have_one_line_above_the_bar() {
        let mut bench = Bench::new("first-start-drives");
        let app = bench.app();
        let mut first = FirstStart::new(&mut bench.ui);
        first.enter(&mut bench.ui);
        first.act(&Action::Back, &mut bench.ui);
        let sticks = [
            (1, "Thunderbird", SourceState::Ready),
            (
                2,
                "MyData with a long name",
                SourceState::Scanning {
                    done: 10,
                    total: Some(400),
                },
            ),
            (
                3,
                "Photo",
                SourceState::Scanning {
                    done: 0,
                    total: None,
                },
            ),
        ];
        for (byte, name, state) in sticks {
            let id = SourceId::Stick(StickId([byte; 16]));
            let source = Source::new(id, SourceKind::Stick, name.into(), None, None);
            source.set_state(state);
            app.library().sources().push(source);
        }
        add(app.library(), 1, "Agony", None);
        bench.pass(&mut first);
        let text = first.games.text.text();
        assert!(text.contains("1 game on 3 drives so far"), "{text}");
        assert!(text.contains("scanning 2 drives"), "{text}");
        assert!(!first.games.text.is_cut(), "{text}");
        let scene = bench.ui.scene();
        let label = scene.get(first.games.text.root()).unwrap();
        let bar = scene.get(first.track).unwrap();
        assert!(bar.visible);
        assert!(
            label.y + label.height <= bar.y,
            "the text ends above the bar"
        );
    }

    /// A screen with these hints, for a navigator.
    struct Hinted(NodeId, Vec<Hint>);

    impl Screen for Hinted {
        fn root(&self) -> NodeId {
            self.0
        }
        fn enter(&mut self, _ui: &mut Ui) {}
        fn leave(&mut self, _ui: &mut Ui) {}
        fn update(&mut self, _ui: &mut Ui) {}
        fn act(&mut self, _action: &Action, _ui: &mut Ui) -> Transition {
            Transition::Pass
        }
        fn hints(&self) -> Vec<Hint> {
            self.1.clone()
        }
    }

    /// The texts and controls of the step shown, in canvas units.
    fn shown_areas(first: &FirstStart, scene: &Scene) -> Vec<[f32; 4]> {
        let area = |node: NodeId, size: Option<(f32, f32)>| {
            let node = scene.get(node).unwrap();
            let (width, height) = size.unwrap_or((node.width, node.height));
            [node.x, node.y, width, height]
        };
        let label = |label: &Label| area(label.root(), None);
        let button = |button: &Button| area(button.root(), Some((button.width(), Button::HEIGHT)));
        let card = |card: &Card| [label(&card.title), label(&card.text)];
        match &first.step {
            Some(step) => [label(&step.title), label(&step.subtitle)]
                .into_iter()
                .chain(card(&step.games))
                .chain(card(&step.roms))
                .chain([&step.choose_games, &step.choose_roms, &step.next].map(button))
                .collect(),
            None => [
                label(&first.title),
                label(&first.subtitle),
                label(&first.note),
            ]
            .into_iter()
            .chain(card(&first.roms))
            .chain(card(&first.games))
            .chain(card(&first.online))
            .chain([&first.get_roms, &first.start].map(button))
            .chain([area(first.switch.root(), None)])
            .collect(),
        }
    }

    #[test]
    fn toasts_cover_no_text_or_control() {
        let mut bench = Bench::new("first-start-toasts");
        // The online card's text takes two lines.
        for name in [
            "Amigaland",
            "archive.org",
            "Aminet",
            "Another site with a long name",
        ] {
            let id = SourceId::Online(OnlineKey(name.into()));
            let source = Source::new(id, SourceKind::Online, name.into(), None, None);
            bench.app().online().sources().push(source);
        }
        let mut first = FirstStart::new(&mut bench.ui);
        first.enter(&mut bench.ui);
        bench.pass(&mut first);
        for step in ["folders", "cards"] {
            let areas = shown_areas(&first, bench.ui.scene());
            let root = bench.ui.scene().add(first.root, NodeKind::Group);
            let screen = Box::new(Hinted(root, first.hints()));
            let mut navigator = Navigator::new(&mut bench.ui, screen, |_, _| Transition::Pass);
            let name = "Holiday photos from the summer";
            let words = format!("Look for games on {name}");
            let act: ToastAction = Box::new(|| {});
            let text = format!("{name} is left untouched");
            navigator.add_offer(
                &mut bench.ui,
                (Icon::Usb, theme::TEXT),
                &text,
                Some((&words, act)),
            );
            navigator.update(&mut bench.ui, Instant::now());
            let [x, y, width, height] = navigator.toast_area().unwrap();
            for [left, top, w, h] in areas {
                let apart = x >= left + w || left >= x + width || y >= top + h || top >= y + height;
                assert!(
                    apart,
                    "{step}: the toast at {x}, {y} covers {left}, {top} ({w} × {h})"
                );
            }
            first.act(&Action::Back, &mut bench.ui);
            bench.pass(&mut first);
        }
        // A card grows with its text.
        let scene = bench.ui.scene();
        assert!(first.online.text.size().1 > theme::META.line, "two lines");
        for card in [&first.roms, &first.games, &first.online] {
            let (text, plate) = (
                scene.get(card.text.root()).unwrap(),
                scene.get(card.plate).unwrap(),
            );
            assert!(text.y + text.height + 24.0 <= plate.y + plate.height);
        }
        let (online, start) = (
            scene.get(first.online.plate).unwrap(),
            scene.get(first.start.root()).unwrap(),
        );
        assert!(start.y >= online.y + online.height + 16.0);
    }

    #[test]
    fn get_roms_opens_the_rom_dialog() {
        let mut bench = Bench::new("first-start-roms");
        let mut first = FirstStart::new(&mut bench.ui);
        first.act(&Action::Back, &mut bench.ui);
        first.act(&Action::Up, &mut bench.ui);
        first.act(&Action::Up, &mut bench.ui);
        assert_eq!(first.focus, Item::GetRoms);
        assert!(matches!(
            first.act(&Action::Accept, &mut bench.ui),
            Transition::Open(_)
        ));
        assert!(matches!(
            first.act(&Action::Back, &mut bench.ui),
            Transition::Replace(_)
        ));
    }
}
