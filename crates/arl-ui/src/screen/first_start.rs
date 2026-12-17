//! `FirstStart` (`ux.md` 2.10, `first-start.svg`): shown once, and again at any start while ROMs or
//! games are missing. Three cards say what is there; "Start browsing" is always there. A kiosk
//! shows the Amiga ROMs, the games on its drives and the online games. A desktop asks where the
//! games are: the game folders with the games found so far, the Kickstart ROMs (looked for in the
//! game folders at once), the online games.

use std::rc::Rc;
use std::time::Instant;

use arl_core::{App, Job, JobKind, JobState};
use arl_media::text::Fit;
use arl_model::{RomRole, Source, SourceId, SourceKind, SourceState};
use arl_observable::{List, Subscriptions};

use super::library::{Captions, LibraryScreen};
use super::{Hint, Screen, Transition, canvas_width};
use crate::anim::{Animation, Target};
use crate::bind::Watch;
use crate::text::Label;
use crate::texts::{Texts, Word};
use crate::texture::Icon;
use crate::widget::activity::JobWords;
use crate::widget::button::{Button, Look, add_icon, add_plate, add_rect, set_area, set_position};
use crate::widget::folder_picker::FolderPicker;
use crate::widget::progress::{Moment, ProgressBlock};
use crate::widget::rom_dialog::RomDialog;
use crate::widget::switch::Switch;
use crate::{Action, NodeId, NodeKind, Scene, ShapeNode, Ui, theme};

/// The welcome page with the three cards.
pub struct FirstStart {
    app: Rc<App>,
    texts: Texts,
    captions: Captions,
    root: NodeId,
    /// Game folders and the ROMs in them; else (a kiosk) the drives.
    desktop: bool,
    title: Label,
    subtitle: Label,
    roms: Card,
    games: Card,
    online: Card,
    /// The scan progress at the foot of the games card: track and amber part; hidden without a
    /// known total.
    track: NodeId,
    progress: NodeId,
    /// A desktop's: the progress block of the first scan that runs, below the status line.
    block: Option<(Rc<Job>, ProgressBlock)>,
    /// A desktop's: "Look for games on <stick>" for each plugged-in stick the user has not chosen,
    /// below the block (`ux.md` 2.10).
    offers: Vec<(Rc<Source>, Button)>,
    words: JobWords,
    /// A desktop's: game folders, and the ROM folder ("Change …" once ROMs are found).
    choose_games: Button,
    choose_roms: Button,
    /// Shown while no ROM is found (on a desktop: once the look for them has ended).
    get_roms: Button,
    roms_missing: bool,
    switch: Switch,
    start: Button,
    note: Label,
    picker: FolderPicker,
    /// What the picker was asked for: game folders, else the ROM folder.
    for_games: bool,
    focus: Item,
    /// The last pointer position, in canvas units.
    pointer: (f32, f32),
    /// The ROMs, the sources, the folders, the online sources or the switch changed.
    changed: Watch,
    _subscriptions: Subscriptions,
}

/// What can have the focus, in the order of a desktop's page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Item {
    GameFolders,
    /// "Look for games on <stick>" of the stick at this place among the offered ones.
    UseStick(usize),
    RomFolder,
    GetRoms,
    Online,
    Start,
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

/// One card: a plate with a state icon, a title, one or two lines and a status line (the games
/// card on a desktop); as high as its text.
struct Card {
    plate: NodeId,
    icon: NodeId,
    /// What the card is about: ROMs, drives, online sources.
    subject: Icon,
    title: Label,
    text: Label,
    status: Label,
    /// Room below the status line, for the progress block of a scan.
    room: f32,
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

    fn new(ui: &mut Ui, parent: NodeId, x: f32, subject: Icon, title: &str) -> Card {
        let scene = ui.scene();
        let area = [x, 0.0, Self::WIDTH, Self::HEIGHT];
        let plate = add_plate(scene, parent, theme::SURFACE, area, theme::RADIUS_BUTTON);
        let icon = add_icon(
            scene,
            parent,
            subject,
            theme::TEXT_DIM,
            (x, 0.0),
            Self::ICON,
        );
        let mut title_label = Label::new(scene, parent, theme::HEADING, Fit::default());
        let fit = |lines| Fit {
            width: Self::WIDTH - Self::TEXT_X - Self::AFTER,
            lines,
            ..Fit::default()
        };
        let mut text = Label::new(scene, parent, theme::META, fit(2));
        text.set_colour(scene, theme::TEXT_DIM);
        let mut status = Label::new(scene, parent, theme::META, fit(1));
        status.set_colour(scene, theme::TEXT_DIM);
        title_label.set_text(ui, title, None);
        Card {
            plate,
            icon,
            subject,
            title: title_label,
            text,
            status,
            room: 0.0,
        }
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

    /// The design's height for one line of text, more for a second line and the status line.
    fn height(&self) -> f32 {
        let text = (self.text.size().1 - theme::META.line).max(0.0);
        Self::HEIGHT + text + self.status.size().1 + self.room
    }

    /// Where the room below the status line starts.
    fn room_at(&self, scene: &Scene) -> (f32, f32) {
        let (x, y) = scene
            .get(self.plate)
            .map_or((0.0, 0.0), |plate| (plate.x, plate.y));
        let status = y + 70.0 + self.text.size().1 + self.status.size().1;
        (x + Self::TEXT_X, status + 12.0)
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
        let status = y + 70.0 + self.text.size().1;
        set_position(scene, self.status.root(), x + Self::TEXT_X, status);
        y + height
    }

    /// The top of a control of `height` in the middle of the card.
    fn middle(&self, scene: &Scene, height: f32) -> f32 {
        let y = scene.get(self.plate).map_or(0.0, |plate| plate.y);
        y + (self.height() - height) / 2.0
    }

    fn update(&mut self, ui: &mut Ui) {
        for label in [&mut self.title, &mut self.text, &mut self.status] {
            label.update(ui);
        }
    }
}

impl FirstStart {
    /// The key in the UI's part of the session that marks the first start as seen.
    const SEEN: &str = "first_start_seen";
    const TITLE_Y: f32 = 134.0;
    const CARDS_Y: f32 = 290.0;
    const START_Y: f32 = 761.0;
    /// The scan bar: from the foot of the games card, and its height.
    const BAR_Y: f32 = 18.0;
    const BAR_HEIGHT: f32 = 6.0;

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
        let desktop = !app.capabilities().kiosk;
        let x = (canvas_width(ui.scene()) - Card::WIDTH) / 2.0;
        let scene = ui.scene();
        let parent = scene.root();
        let root = scene.add(parent, NodeKind::Group);
        add_rect(
            scene,
            root,
            theme::BG,
            [0.0, 0.0, theme::MAX_WIDTH, theme::HEIGHT],
        );
        let mut title = Label::new(scene, root, theme::DISPLAY_L, Fit::default());
        let fit = Fit {
            width: Card::WIDTH,
            lines: 2,
            ..Fit::default()
        };
        let mut subtitle = Label::new(scene, root, theme::BODY, fit);
        subtitle.set_colour(scene, theme::TEXT_DIM);
        let mut note = Label::new(scene, root, theme::META, Fit::default());
        note.set_colour(scene, theme::TEXT_DIM);
        set_position(scene, title.root(), x, Self::TITLE_Y);
        set_position(scene, subtitle.root(), x, Self::TITLE_Y + 76.0);
        let (heading, words) = match desktop {
            true => (
                texts.get(Word::WhereGames).to_string(),
                Word::WhereGamesText,
            ),
            false => (
                texts.fill(Word::Welcome, &[texts.get(Word::AppName)]),
                Word::TwoThings,
            ),
        };
        title.set_text(ui, &heading, None);
        subtitle.set_text(ui, texts.get(words), None);
        let (games, roms) = match desktop {
            true => ((Icon::Folder, Word::GameFoldersCard), Word::KickstartRoms),
            false => ((Icon::Usb, Word::GamesOnDrives), Word::AmigaRoms),
        };
        let roms = Card::new(ui, root, x, Icon::Chip, texts.get(roms));
        let mut games = Card::new(ui, root, x, games.0, texts.get(games.1));
        let online = texts.get(Word::OnlineGamesCard);
        let online = Card::new(ui, root, x, Icon::Cloud, online);
        // A kiosk's drives say all in one line above the bar, as wide as it.
        let bar_width = Card::WIDTH - Card::TEXT_X - 36.0;
        if !desktop {
            let fit = Fit {
                width: bar_width,
                lines: 1,
                ..Fit::default()
            };
            games.text.set_fit(ui, fit);
        }
        let scene = ui.scene();
        let area = [x + Card::TEXT_X, 0.0, bar_width, Self::BAR_HEIGHT];
        let track = add_plate(scene, root, theme::LINE, area, ShapeNode::PILL);
        let area = [x + Card::TEXT_X, 0.0, 0.0, Self::BAR_HEIGHT];
        let progress = add_plate(scene, root, theme::ACCENT, area, ShapeNode::PILL);
        let mut button = |word| Button::new(ui, root, texts.get(word), Look::RAISED);
        let (choose_games, choose_roms) = (button(Word::ChooseFolder), button(Word::ChooseFolder));
        let (get_roms, start) = (button(Word::GetRoms), button(Word::StartBrowsing));
        let words = [texts.get(Word::Off), texts.get(Word::On)];
        let shown = app.browser().visibility().show_online().get();
        let switch = Switch::new(ui, root, words, shown);
        for button in [&choose_games, &choose_roms] {
            ui.scene().node(button.root()).visible = desktop;
        }
        let changed = Watch::new(ui.frames());
        let mut subscriptions = Subscriptions::default();
        // The sources' list tracks their states and game counts.
        subscriptions.add(changed.on(app.library().sources().changed()));
        subscriptions.add(changed.on(app.online().sources().changed()));
        subscriptions.add(changed.on(app.roms().set().list().changed()));
        subscriptions.add(changed.on(app.roms().scanning().changed()));
        subscriptions.add(changed.on(app.browser().visibility().show_online().changed()));
        let settings = app.settings();
        let folders = settings.library.device_folders.value();
        subscriptions.add(changed.on(folders.changed()));
        subscriptions.add(changed.on(settings.emulation.rom_folder.value().changed()));
        // A desktop without game folders starts at choosing them.
        let focus = match desktop && folders.get().is_empty() {
            true => Item::GameFolders,
            false => Item::Start,
        };
        // The scans that start and end, the sticks offered.
        subscriptions.add(changed.on(app.jobs().running().changed()));
        subscriptions.add(changed.on(app.sources().offered().changed()));
        let mut first = FirstStart {
            words: JobWords::new(&app, texts.language()),
            app,
            texts,
            captions,
            root,
            desktop,
            title,
            subtitle,
            roms,
            games,
            online,
            track,
            progress,
            block: None,
            offers: Vec::new(),
            choose_games,
            choose_roms,
            get_roms,
            roms_missing: false,
            switch,
            start,
            note,
            picker: FolderPicker::default(),
            for_games: true,
            focus,
            pointer: (-1.0, -1.0),
            changed,
            _subscriptions: subscriptions,
        };
        first.set_focus(ui, focus);
        first.show(ui);
        first
    }

    /// Shows online games at once, with no question before (decision "No warning before
    /// online"); from then on the online lists may be fetched (`online.confirmed`). For every switch
    /// to online games: the top bar, the View panel, this page, the search and the empty library.
    pub fn show_online(app: &App) {
        app.settings().online.confirmed.set(true);
        app.browser().visibility().show_online().set(true);
    }

    /// The names of the online sources, "Amigaland, archive.org, Aminet"; empty before their lists load.
    fn online_names(app: &App) -> String {
        let names: Vec<_> = (app.online().sources().snapshot().iter())
            .map(|source| source.name())
            .collect();
        names.join(", ")
    }

    /// Shows the state of ROMs, games and online games in the cards.
    fn show(&mut self, ui: &mut Ui) {
        self.show_roms(ui);
        if self.desktop {
            self.show_folders(ui);
        } else {
            self.show_drives(ui);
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
        // A control that went takes the focus along to the next one.
        let items = self.items();
        if !items.contains(&self.focus) {
            let next = items.iter().find(|item| **item > self.focus).copied();
            self.set_focus(ui, next.unwrap_or(Item::Start));
        }
        self.lay_out(ui.scene());
    }

    /// The ROMs found and where ("Kickstart 1.3 and 3.1 found on GAMES-1 and in ~/Amiga/ROMs"),
    /// or the look for them, or that there are none: then Get ROMs shows.
    fn show_roms(&mut self, ui: &mut Ui) {
        let texts = &self.texts;
        let roms = self.app.roms();
        // Extended ROMs alone are no Kickstart.
        let mut found = roms.set().list().snapshot();
        found.retain(|rom| rom.identity.role != RomRole::Extended);
        let folders = !self
            .app
            .settings()
            .library
            .device_folders
            .value()
            .get()
            .is_empty();
        let (state, text) = match (found.is_empty(), roms.scanning().get()) {
            (true, true) if self.desktop && folders => {
                (State::Busy, texts.get(Word::LookingInFolders).to_string())
            }
            (true, true) => (State::Busy, texts.get(Word::LookingForRoms).to_string()),
            (true, false) if self.desktop => {
                (State::Missing, texts.get(Word::NoRomFound).to_string())
            }
            (true, false) => (State::Missing, texts.get(Word::RomsMissing).to_string()),
            (false, _) => {
                // "on GAMES-1", or the folder of ROMs found outside sticks: "in ~/Amiga/ROMs".
                let mut places: Vec<String> = Vec::new();
                for rom in &found {
                    let place = match &rom.source {
                        SourceId::Device => {
                            let folder = rom.path.parent().map_or_else(String::new, Texts::path);
                            texts.fill(Word::InFolder, &[&folder])
                        }
                        id => texts.fill(Word::OnDrive, &[&self.captions.place(id)]),
                    };
                    if !places.contains(&place) {
                        places.push(place);
                    }
                }
                let places = texts.and_list(&places);
                (
                    State::Done,
                    texts.fill(Word::RomFound, &[&texts.kickstarts(&found), &places]),
                )
            }
        };
        let missing = state == State::Missing;
        let choose = match found.is_empty() {
            true => texts.get(Word::ChooseFolder),
            false => texts.get(Word::ChangeFolder),
        };
        self.choose_roms.set_text(ui, choose);
        ui.scene().node(self.get_roms.root()).visible = missing;
        self.roms_missing = missing;
        // The line beside Start browsing warns only while no ROM is found.
        let note = if missing {
            texts.get(Word::BrowseNow)
        } else {
            ""
        };
        self.note.set_text(ui, note, None);
        // The text keeps clear of the buttons on its right.
        let mut buttons = 0.0;
        if missing {
            buttons += self.get_roms.width() + Card::GAP;
        }
        if self.desktop {
            buttons += self.choose_roms.width() + Card::GAP;
        }
        const MARGIN: f32 = 28.0;
        let fit = Fit {
            width: Card::WIDTH - Card::TEXT_X - MARGIN - f32::max(buttons, Card::AFTER - MARGIN),
            lines: 2,
            ..Fit::default()
        };
        self.roms.text.set_fit(ui, fit);
        self.roms.set(ui, state, &text);
    }

    /// A desktop's game folders by name, and below them the games found so far in them and on the
    /// sticks in use, with the scan's progress.
    fn show_folders(&mut self, ui: &mut Ui) {
        let texts = &self.texts;
        let folders = self.app.settings().library.device_folders.value().get();
        let names: Vec<String> = (folders.iter())
            .map(|folder| folder.file_name().unwrap_or(folder.as_os_str()))
            .map(|name| name.to_string_lossy().into_owned())
            .collect();
        let (state, line) = match names.is_empty() {
            true => (State::Idle, texts.get(Word::NoGameFolder).to_string()),
            false => (State::Done, names.join(", ")),
        };
        let sources = self.app.library().sources().snapshot();
        let (mut games, mut sticks, mut scanning) = (0, 0, false);
        let (mut done, mut total) = (0, 0);
        for source in &sources {
            match source.kind() {
                SourceKind::Device if !folders.is_empty() => {}
                SourceKind::Stick => sticks += 1,
                _ => continue,
            }
            games += source.game_count();
            match source.state() {
                SourceState::Connected => scanning = true,
                SourceState::Scanning {
                    done: now,
                    total: all,
                } => {
                    scanning = true;
                    if let Some(all) = all {
                        (done, total) = (done + now, total + all);
                    }
                }
                _ => {}
            }
        }
        let count = |count: usize, one, more| match count {
            1 => texts.get(one).to_string(),
            count => texts.fill(more, &[&count.to_string()]),
        };
        let places: Vec<String> = [
            (folders.len(), Word::OneFolder, Word::FolderCount),
            (sticks, Word::OneStick, Word::Sticks),
        ]
        .into_iter()
        .filter(|(count, ..)| *count > 0)
        .map(|(n, one, more)| count(n, one, more))
        .collect();
        let status = match (places.is_empty(), scanning) {
            (true, _) => String::new(),
            (false, true) => texts.fill(
                Word::FoundInSoFar,
                &[&self.captions.games(games), &texts.and_list(&places)],
            ),
            (false, false) => texts.fill(
                Word::FoundIn,
                &[&self.captions.games(games), &texts.and_list(&places)],
            ),
        };
        self.games.status.set_text(ui, &status, None);
        self.games.set(ui, state, &line);
        // While a scan runs, its progress block below the line takes the place of the bar
        // (`ux.md` 2.10, 2.15).
        let scans: Vec<Rc<Job>> = (self.app.jobs().running().snapshot().into_iter())
            .filter(|job| *job.kind() == JobKind::Scan)
            .collect();
        let first = (scans.iter())
            .find(|job| job.state() == JobState::Running)
            .or(scans.first());
        self.show_offers(ui);
        match first {
            Some(job) => {
                if self
                    .block
                    .as_ref()
                    .is_none_or(|(shown, _)| shown.id() != job.id())
                {
                    self.drop_block(ui);
                    let width = Card::WIDTH - Card::TEXT_X - Card::AFTER;
                    let frames = ui.frames().clone();
                    let block =
                        ProgressBlock::new(ui, self.root, width, true, &self.texts, &frames);
                    self.block = Some((job.clone(), block));
                }
                self.games.room = ProgressBlock::height(true) + 12.0 + self.offers_height();
                self.show_progress(ui, 0, 0);
            }
            None => {
                self.drop_block(ui);
                self.games.room = self.offers_height();
                self.show_progress(ui, done, total);
            }
        }
    }

    /// A button "Look for games on <stick>" for each stick offered now, made again when they
    /// changed.
    fn show_offers(&mut self, ui: &mut Ui) {
        let offered = self.app.sources().offered().snapshot();
        let same = offered.len() == self.offers.len()
            && offered
                .iter()
                .zip(&self.offers)
                .all(|(a, (b, _))| Rc::ptr_eq(a, b));
        if same {
            return;
        }
        for (_, button) in self.offers.drain(..) {
            ui.scene().remove(button.root());
        }
        for stick in offered {
            let words = self.texts.fill(Word::LookForGames, &[&stick.name()]);
            let button = Button::new(ui, self.root, &words, Look::FLAT);
            self.offers.push((stick, button));
        }
    }

    /// The room the offers take in the games card.
    fn offers_height(&self) -> f32 {
        self.offers.len() as f32 * (Button::HEIGHT + 8.0)
    }

    fn drop_block(&mut self, ui: &mut Ui) {
        if let Some((_, block)) = self.block.take() {
            ui.scene().remove(block.root());
        }
    }

    /// The block's moment: the scan that runs first, and how many more are to come.
    fn scan_moment(&self, job: &Job) -> Moment {
        let mut moment = self.words.moment(job);
        let scans = (self.app.jobs().running().snapshot().iter())
            .filter(|job| *job.kind() == JobKind::Scan)
            .count();
        if scans > 1 {
            let more = self
                .texts
                .fill(Word::MoreToScan, &[&(scans - 1).to_string()]);
            moment.title = [moment.title, more].join(Texts::DOT);
        }
        moment
    }

    /// A kiosk's drives: each stick, and this device when it has games. One drive by its name,
    /// several as a total, so the line stays one line above the bar.
    fn show_drives(&mut self, ui: &mut Ui) {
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
        self.show_progress(ui, done, total);
    }

    /// The scan bar, while a scan with a known total runs.
    fn show_progress(&self, ui: &mut Ui, done: u32, total: u32) {
        let shown = total > 0;
        for node in [self.track, self.progress] {
            ui.scene().node(node).visible = shown;
        }
        if shown {
            let scene = ui.scene();
            let width = scene.get(self.track).map_or(0.0, |track| track.width);
            scene.node(self.progress).width = width * done.min(total) as f32 / total as f32;
        }
    }

    /// Puts the cards under each other, each as high as its text, with their controls at the
    /// right, and Start browsing below them.
    fn lay_out(&self, scene: &mut Scene) {
        let x = (canvas_width(scene) - Card::WIDTH) / 2.0;
        let cards = match self.desktop {
            true => [&self.games, &self.roms, &self.online],
            false => [&self.roms, &self.games, &self.online],
        };
        let mut y = Self::CARDS_Y;
        for card in cards {
            y = card.place(scene, y) + Card::GAP;
        }
        // The controls from the right edge leftwards.
        let mut right = x + Card::WIDTH - 28.0;
        let mut put = |scene: &mut Scene, card: &Card, button: &Button| {
            if scene.get(button.root()).is_some_and(|node| node.visible) {
                right -= button.width();
                let top = card.middle(scene, Button::HEIGHT);
                set_position(scene, button.root(), right, top);
                right -= Card::GAP;
            }
        };
        put(scene, &self.roms, &self.get_roms);
        put(scene, &self.roms, &self.choose_roms);
        let right = x + Card::WIDTH - 28.0;
        let top = self.games.middle(scene, Button::HEIGHT);
        let left = right - self.choose_games.width();
        set_position(scene, self.choose_games.root(), left, top);
        let top = self.online.middle(scene, Switch::HEIGHT);
        set_position(scene, self.switch.root(), right - self.switch.width(), top);
        let (room_x, mut room_y) = self.games.room_at(scene);
        if let Some((_, block)) = &self.block {
            set_position(scene, block.root(), room_x, room_y);
            room_y += ProgressBlock::height(true) + 12.0;
        }
        for (_, button) in &self.offers {
            set_position(scene, button.root(), room_x, room_y);
            room_y += Button::HEIGHT + 8.0;
        }
        let games = scene.get(self.games.plate).map_or(0.0, |plate| plate.y);
        let bar = games + self.games.height() - Self::BAR_Y;
        for node in [self.track, self.progress] {
            scene.node(node).y = bar;
        }
        // The design's place, or lower when the cards grew.
        let start = (y - Card::GAP + 31.0).max(Self::START_Y);
        set_position(scene, self.start.root(), x, start);
        let note = start + (Button::HEIGHT - theme::META.line) / 2.0;
        let after = x + self.start.width() + theme::SPACE[4];
        set_position(scene, self.note.root(), after, note);
    }

    /// The items that can have the focus, top to bottom.
    fn items(&self) -> Vec<Item> {
        let offers = (0..self.offers.len()).map(|at| (Item::UseStick(at), true));
        [(Item::GameFolders, self.desktop)]
            .into_iter()
            .chain(offers)
            .chain([
                (Item::RomFolder, self.desktop),
                (Item::GetRoms, self.roms_missing),
                (Item::Online, true),
                (Item::Start, true),
            ])
            .filter_map(|(item, shown)| shown.then_some(item))
            .collect()
    }

    fn set_focus(&mut self, ui: &mut Ui, item: Item) {
        self.choose_games.set_focus(ui, item == Item::GameFolders);
        for (at, (_, button)) in self.offers.iter_mut().enumerate() {
            button.set_focus(ui, item == Item::UseStick(at));
        }
        self.choose_roms.set_focus(ui, item == Item::RomFolder);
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
        self.items().into_iter().find(|item| match item {
            Item::GameFolders => self.choose_games.contains(scene, (x, y)),
            Item::UseStick(at) => {
                (self.offers.get(*at)).is_some_and(|(_, button)| button.contains(scene, (x, y)))
            }
            Item::RomFolder => self.choose_roms.contains(scene, (x, y)),
            Item::GetRoms => self.get_roms.contains(scene, (x, y)),
            Item::Online => on_switch,
            Item::Start => self.start.contains(scene, (x, y)),
        })
    }

    /// Does what the focused item stands for.
    fn choose(&mut self, ui: &mut Ui) -> Transition {
        let settings = self.app.settings();
        match self.focus {
            Item::GameFolders => {
                self.choose_games.press(ui);
                self.for_games = true;
                let start = settings
                    .library
                    .device_folders
                    .value()
                    .get()
                    .first()
                    .cloned();
                let title = self.texts.get(Word::WhereGames);
                self.picker.ask(ui, title, start.as_deref(), true);
                Transition::Stay
            }
            Item::UseStick(at) => {
                // It becomes a game source and its scan starts; the button goes with the offer.
                if let Some((stick, button)) = self.offers.get(at) {
                    button.press(ui);
                    self.app.sources().use_stick(stick);
                }
                Transition::Stay
            }
            Item::RomFolder => {
                self.choose_roms.press(ui);
                self.for_games = false;
                let start = settings.emulation.rom_folder.value().get();
                let title = self.texts.get(Word::WhereRoms);
                self.picker.ask(ui, title, start.as_deref(), false);
                Transition::Stay
            }
            Item::GetRoms => {
                self.get_roms.press(ui);
                // The dialog of Play, for the machine of games without own settings.
                let machine = settings.emulation.machine.value().get().machine();
                let set = self.app.roms().set();
                let (needed, found) = set.needed_and_found(&machine);
                let lack = set.best_for(&machine).is_none().then(|| set.lack(&machine));
                let dialog =
                    RomDialog::new(&self.texts, machine.model, &needed, &found, lack.as_ref());
                Transition::Open(Box::new(dialog.dialog(&self.texts, &self.app)))
            }
            Item::Online => {
                let online = self.app.browser().visibility().show_online();
                match online.get() {
                    true => online.set(false),
                    false => Self::show_online(&self.app),
                }
                Transition::Stay
            }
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
        if let Some((job, _)) = &self.block {
            let moment = self.scan_moment(job);
            if let Some((_, block)) = &mut self.block {
                block.update(ui, &moment, Instant::now());
            }
        }
        for card in [&mut self.roms, &mut self.games, &mut self.online] {
            card.update(ui);
        }
        for label in [&mut self.title, &mut self.subtitle, &mut self.note] {
            label.update(ui);
        }
        for button in [
            &mut self.choose_games,
            &mut self.choose_roms,
            &mut self.get_roms,
            &mut self.start,
        ] {
            button.update(ui);
        }
        for (_, button) in &mut self.offers {
            button.update(ui);
        }
        self.switch.update(ui);
    }

    /// Chosen folders go into the settings; without a folder dialog, the path entry opens.
    fn next(&mut self, _ui: &mut Ui) -> Transition {
        let settings = self.app.settings();
        match self.picker.take(&self.texts) {
            Some(Ok(folders)) if self.for_games => settings.library.add_folders(folders),
            Some(Ok(folders)) => {
                if let Some(folder) = folders.into_iter().next() {
                    settings.emulation.rom_folder.set(Some(folder));
                }
            }
            Some(Err(entry)) => return Transition::Open(Box::new(entry)),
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
        [
            (Action::Accept, Word::Select),
            (Action::Back, Word::StartBrowsing),
        ]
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
    use std::time::{Duration, Instant};

    use arl_model::{
        AmigaModel, Kickstart, KickstartRom, KickstartVersion, OnlineKey, RomIdentity, RomRole,
        Source, StickId,
    };

    use arl_core::{JobSpec, JobSubject, Lane, Priority, Stage, Task, TaskContext};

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

    /// Pumps until no ROM search runs: the one of this device at the start would take the ROMs a
    /// test adds away again.
    fn settle(bench: &mut Bench, first: &mut FirstStart) {
        let app = bench.app();
        let deadline = Instant::now() + Duration::from_secs(5);
        while app.roms().scanning().get() {
            assert!(Instant::now() < deadline, "the ROM search did not end");
            app.wait(Some(Duration::from_millis(10)));
            bench.pass(first);
        }
        bench.pass(first);
    }

    #[test]
    fn a_kiosk_shows_roms_drives_and_the_online_switch() {
        let mut bench = Bench::kiosk("first-start");
        let app = bench.app();
        assert!(FirstStart::is_needed(&app), "never seen, nothing found");
        let mut first = FirstStart::new(&mut bench.ui);
        first.enter(&mut bench.ui);
        settle(&mut bench, &mut first);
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
        let text = first.games.text.text();
        assert!(text.contains("2 games so far"), "{text}");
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
            "Kickstart 1.3 (A1200) and 3.1 (A1200) found on GAMES-1 and in /roms"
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
        // No question first: the switch turns at once, and the lists may be fetched.
        assert!(matches!(
            first.act(&Action::Accept, &mut bench.ui),
            Transition::Stay
        ));
        assert!(app.settings().online.confirmed.value().get());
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
    fn a_kiosk_puts_several_drives_in_one_line_above_the_bar() {
        let mut bench = Bench::kiosk("first-start-drives");
        let app = bench.app();
        let mut first = FirstStart::new(&mut bench.ui);
        first.enter(&mut bench.ui);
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

    #[test]
    fn a_desktop_asks_for_game_folders_and_finds_no_rom_there() {
        let mut bench = Bench::new("first-start-folders");
        let app = bench.app();
        let mut first = FirstStart::new(&mut bench.ui);
        first.enter(&mut bench.ui);
        settle(&mut bench, &mut first);
        assert_eq!(first.title.text(), "Where are your Amiga games?");
        // Nothing is scanned before a folder is chosen: no count, no bar.
        assert!(first.games.text.text().contains("No folder"));
        assert_eq!(first.games.status.text(), "");
        assert!(!bench.ui.scene().get(first.progress).unwrap().visible);
        assert_eq!(first.focus, Item::GameFolders);
        assert_eq!(
            first.items(),
            [
                Item::GameFolders,
                Item::RomFolder,
                Item::GetRoms,
                Item::Online,
                Item::Start
            ]
        );

        // The headless display has no folder dialog: the path entry opens.
        assert!(matches!(
            first.act(&Action::Accept, &mut bench.ui),
            Transition::Stay
        ));
        assert!(matches!(first.next(&mut bench.ui), Transition::Open(_)));
        let folder = bench.home().join("Amiga games");
        std::fs::create_dir_all(folder.join("Docs")).unwrap();
        app.settings().library.add_folders([folder]);
        // Before the look through the folder can end.
        first.update(&mut bench.ui);
        assert!(first.games.text.text().contains("Amiga games"));
        assert!(
            first
                .roms
                .text
                .text()
                .contains("Looking for ROMs in your game folders")
        );
        assert!(!first.items().contains(&Item::GetRoms), "not while looking");
        assert_eq!(first.note.text(), "", "no warning while looking");

        // Nothing there: Get ROMs beside Choose folder, and the line to browse without them.
        settle(&mut bench, &mut first);
        assert_eq!(first.roms.text.text(), "No Kickstart ROM found");
        assert!(first.items().contains(&Item::GetRoms));
        assert!(bench.ui.scene().get(first.get_roms.root()).unwrap().visible);
        assert!(first.note.text().contains("You can browse now"));
        assert!(app.settings().emulation.rom_folder.value().get().is_none());

        // ROMs found: a tick, and the ROM folder can be changed.
        app.roms()
            .set()
            .list()
            .push(rom(KickstartVersion::V3_1, SourceId::Device));
        bench.pass(&mut first);
        assert_eq!(
            first.roms.text.text(),
            "Kickstart 3.1 (A1200) found in /roms"
        );
        assert!(!first.items().contains(&Item::GetRoms));
        assert_eq!(first.choose_roms.text(), "Change …");
        assert_eq!(first.note.text(), "", "no warning with ROMs");
    }

    #[test]
    fn plugged_in_sticks_not_used_are_offered_on_the_games_card() {
        let mut bench = Bench::new("first-start-offers");
        let app = bench.app();
        let mut first = FirstStart::new(&mut bench.ui);
        first.enter(&mut bench.ui);
        let id = SourceId::Stick(StickId([9; 16]));
        let photo = Source::new(id, SourceKind::Stick, "PHOTO".into(), None, None);
        app.sources().offered().push(photo.clone());
        settle(&mut bench, &mut first);
        assert!(first.items().contains(&Item::UseStick(0)));
        assert_eq!(first.offers[0].1.text(), "Look for games on PHOTO");
        for _ in 0..2 {
            bench.ui.settle();
            bench.pass(&mut first);
        }
        assert_eq!(bench.ui.scene().overlapping_texts(), []);
        // Taken up elsewhere (Settings, the toast), the row goes.
        app.sources().offered().remove(&photo);
        bench.pass(&mut first);
        assert!(!first.items().contains(&Item::UseStick(0)));
    }

    /// A scan that reads until it is cancelled.
    struct Reading;

    impl Task for Reading {
        type Update = ();
        type Done = ();

        fn run(self: Box<Self>, ctx: &TaskContext<()>) {
            let mut done = 0;
            while ctx.checkpoint().is_ok() {
                done = (done + 1).min(99);
                ctx.set_stage(Stage::Reading { done, total: 100 });
                ctx.progress(done.into(), Some(100));
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }

    #[test]
    fn a_running_scan_shows_its_progress_block_in_the_games_card() {
        let mut bench = Bench::new("first-start-block");
        let app = bench.app();
        let mut first = FirstStart::new(&mut bench.ui);
        first.enter(&mut bench.ui);
        let spec = |subject| JobSpec {
            kind: JobKind::Scan,
            subject,
            lane: Lane::Cpu,
            priority: Priority::Normal,
            visible: true,
            can_pause: true,
            can_cancel: true,
        };
        let jobs = app.jobs();
        let scans = [
            JobSubject::Source(stick()),
            JobSubject::Source(SourceId::Device),
        ]
        .map(|subject| jobs.start(spec(subject), Reading, |()| {}, |_| {}));
        let deadline = Instant::now() + Duration::from_secs(5);
        let label = |first: &FirstStart| {
            first
                .block
                .as_ref()
                .map(|(_, block)| block.label().to_owned())
        };
        while !label(&first).is_some_and(|label| label.contains("Reading")) {
            assert!(Instant::now() < deadline, "no block: {:?}", label(&first));
            app.wait(Some(Duration::from_millis(10)));
            bench.pass(&mut first);
        }
        let (job, _) = first.block.as_ref().unwrap();
        assert!(first.scan_moment(job).title.ends_with("· 1 more to scan"));
        assert!(
            !bench.ui.scene().get(first.progress).unwrap().visible,
            "the block has the bar"
        );
        for scan in &scans {
            scan.cancel();
        }
        while first.block.is_some() {
            assert!(Instant::now() < deadline, "the block stays");
            app.wait(Some(Duration::from_millis(10)));
            bench.pass(&mut first);
        }
    }

    #[test]
    fn a_desktop_counts_the_games_while_it_shows() {
        let mut bench = Bench::new("first-start-count");
        let app = bench.app();
        let mut first = FirstStart::new(&mut bench.ui);
        first.enter(&mut bench.ui);
        let folders = ["Amiga games", "Demos"].map(|name| bench.home().join(name));
        app.settings().library.add_folders(folders);
        let source = Source::new(stick(), SourceKind::Stick, "GAMES-1".into(), None, None);
        source.set_state(SourceState::Scanning {
            done: 1,
            total: Some(4),
        });
        app.library().sources().push(source.clone());
        add(app.library(), 1, "Agony", None);
        settle(&mut bench, &mut first);
        let status = first.games.status.text().to_string();
        assert_eq!(status, "1 game in 2 folders and 1 stick so far · scanning");
        // The bar, or the progress block while the folders' scan job runs.
        let bar = bench.ui.scene().get(first.progress).unwrap().visible;
        assert!(bar || first.block.is_some());
        // Once drawn, the line as it changes lies over no other text or icon.
        let overlaps = |bench: &mut Bench, first: &mut FirstStart| {
            for _ in 0..2 {
                bench.ui.settle();
                bench.pass(first);
            }
            bench.ui.scene().overlapping_texts()
        };
        assert_eq!(overlaps(&mut bench, &mut first), []);
        add(app.library(), 2, "Turrican", None);
        bench.pass(&mut first);
        assert!(first.games.status.text().starts_with("2 games in"));
        assert_eq!(overlaps(&mut bench, &mut first), []);
        source.set_state(SourceState::Ready);
        // The scan of the folders ends too.
        let deadline = Instant::now() + Duration::from_secs(5);
        while first.games.status.text().ends_with("scanning") {
            assert!(Instant::now() < deadline, "the scan did not end");
            app.wait(Some(Duration::from_millis(10)));
            bench.pass(&mut first);
        }
        assert_eq!(
            first.games.status.text(),
            "2 games in 2 folders and 1 stick"
        );
        assert_eq!(overlaps(&mut bench, &mut first), []);
        let scene = bench.ui.scene();
        let (status, bar) = (
            scene.get(first.games.status.root()).unwrap(),
            scene.get(first.track).unwrap(),
        );
        assert!(
            status.y + status.height <= bar.y,
            "the line ends above the bar"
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

    /// The texts and the controls shown, in canvas units.
    fn shown_areas(first: &FirstStart, scene: &Scene) -> Vec<[f32; 4]> {
        let area = |node: NodeId, size: Option<(f32, f32)>| {
            let node = scene.get(node).unwrap();
            let (width, height) = size.unwrap_or((node.width, node.height));
            [node.x, node.y, width, height]
        };
        let label = |label: &Label| area(label.root(), None);
        let buttons = [
            &first.choose_games,
            &first.choose_roms,
            &first.get_roms,
            &first.start,
        ];
        let buttons = (buttons.into_iter())
            .filter(|button| scene.get(button.root()).unwrap().visible)
            .map(|button| area(button.root(), Some((button.width(), Button::HEIGHT))));
        [&first.title, &first.subtitle, &first.note]
            .map(label)
            .into_iter()
            .chain(
                [&first.roms, &first.games, &first.online]
                    .into_iter()
                    .flat_map(|card| [label(&card.title), label(&card.text), label(&card.status)]),
            )
            .chain(buttons)
            .chain([area(first.switch.root(), None)])
            .collect()
    }

    #[test]
    fn toasts_cover_no_text_or_control() {
        for kiosk in [false, true] {
            let mut bench = match kiosk {
                true => Bench::kiosk("first-start-toasts-kiosk"),
                false => Bench::new("first-start-toasts"),
            };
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
            settle(&mut bench, &mut first);
            let areas = shown_areas(&first, bench.ui.scene());
            let root = bench.ui.scene().add(first.root, NodeKind::Group);
            let screen = Box::new(Hinted(root, first.hints()));
            let mut navigator = Navigator::new(&mut bench.ui, screen, |_, _| Transition::Pass);
            let name = "Holiday photos from the summer";
            let words = format!("Look for games on {name}");
            let act: ToastAction = Box::new(|| {});
            let text = format!("{name} is left untouched");
            let icon = (Icon::Usb, theme::TEXT);
            navigator.add_offer(&mut bench.ui, icon, &text, Some((&words, act)));
            navigator.update(&mut bench.ui, Instant::now());
            let [x, y, width, height] = navigator.toast_area().unwrap();
            for [left, top, w, h] in areas {
                let apart = x >= left + w || left >= x + width || y >= top + h || top >= y + height;
                assert!(
                    apart,
                    "the toast at {x}, {y} covers {left}, {top} ({w} × {h})"
                );
            }
            // A card grows with its text.
            let scene = bench.ui.scene();
            assert!(first.online.text.size().1 > theme::META.line, "two lines");
            for card in [&first.roms, &first.games, &first.online] {
                let plate = scene.get(card.plate).unwrap();
                let last = match card.status.text() {
                    "" => &card.text,
                    _ => &card.status,
                };
                let last = scene.get(last.root()).unwrap();
                assert!(last.y + last.height + 24.0 <= plate.y + plate.height);
            }
            let online = scene.get(first.online.plate).unwrap();
            let start = scene.get(first.start.root()).unwrap();
            assert!(start.y >= online.y + online.height + 16.0);
        }
    }

    #[test]
    fn get_roms_opens_the_rom_dialog() {
        let mut bench = Bench::kiosk("first-start-roms");
        let mut first = FirstStart::new(&mut bench.ui);
        settle(&mut bench, &mut first);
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
