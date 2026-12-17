//! `SettingsScreen` (`ux.md` 2.9): the sections on the left, the options of the chosen one on the right,
//! each bound to its `Setting` and following it. There are no accounts, logins or keys anywhere.

use std::path::PathBuf;
use std::rc::Rc;

use arl_core::{AnySetting, App, SettingText, SettingValue, Settings};
use arl_media::text::Fit;
use arl_model::{
    KickstartRom, Language, MachineProfile, ProviderId, RomRole, Source, SourceId, SourceKind,
    StickId,
};
use arl_observable::{List, Subscriptions};

use super::controllers::{ControllersScreen, RemapScreen};
use super::details::Named;
use super::library::Captions;
use super::{Hint, Screen, Transition};
use crate::anim::{Animation, Target};
use crate::bind::Watch;
use crate::text::Label;
use crate::texts::{Texts, Word};
use crate::texture::Icon;
use crate::widget::back::{BackButton, BackUse};
use crate::widget::button::{add_rect, set_position};
use crate::widget::folder_picker::FolderPicker;
use crate::widget::panel::{Panel, PanelEvent, Side as Edge};
use crate::widget::rom_dialog::RomDialog;
use crate::widget::states::{StateLine, StateWords};
use crate::{Action, GamepadInfo, NodeId, NodeKind, Ui, theme};

/// The settings, one section at a time.
pub struct SettingsScreen {
    app: Rc<App>,
    texts: Texts,
    captions: Captions,
    /// The state lines of folders and sticks.
    states: StateWords,
    root: NodeId,
    sections: Panel,
    /// Made again for each section, with its name as title.
    options: Panel,
    section: Section,
    /// The items of the options list at its top level, in the panel's order.
    lines: Vec<Line>,
    /// What each row of an open list of values sets.
    picks: Vec<Pick>,
    side: Side,
    /// The canvas width the panels were made for.
    width: f32,
    /// Asks for game folders or the ROM folder.
    picker: FolderPicker,
    /// What the picker was asked for: game folders, else the ROM folder.
    for_games: bool,
    /// A setting, a source, the ROMs or the input device changed.
    changed: Watch,
    _subscriptions: Subscriptions,
}

/// A section of the settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Section {
    Library,
    Online,
    Emulation,
    Controllers,
    Screen,
    System,
}

impl Section {
    pub const ALL: [Section; 6] = [
        Section::Library,
        Section::Online,
        Section::Emulation,
        Section::Controllers,
        Section::Screen,
        Section::System,
    ];

    fn word(self) -> Word {
        match self {
            Section::Library => Word::Library,
            Section::Online => Word::Online,
            Section::Emulation => Word::Emulation,
            Section::Controllers => Word::Controllers,
            Section::Screen => Word::ScreenAndSound,
            Section::System => Word::System,
        }
    }

    fn icon(self) -> Icon {
        match self {
            Section::Library => Icon::All,
            Section::Online => Icon::Cloud,
            Section::Emulation => Icon::Chip,
            Section::Controllers => Icon::Gamepad,
            Section::Screen => Icon::Device,
            Section::System => Icon::Settings,
        }
    }
}

/// The column with the focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Sections,
    Options,
}

/// An item of the options list.
struct Line {
    kind: Kind,
    text: String,
    /// A row's value on the right; a heading's note at its end.
    value: String,
    /// A row's state lines (`ux.md` 2.14); they belong to it and take no focus.
    states: Vec<StateLine>,
}

enum Kind {
    Heading,
    Note,
    Row(Act),
}

/// What Accept on a row does.
#[derive(Clone)]
enum Act {
    /// Switches a setting between its two values, or lists all of them.
    Setting(fn(&Settings) -> &dyn AnySetting),
    DownloadTarget,
    /// Adds game folders.
    AddFolder,
    RemoveFolder(PathBuf),
    /// Scans an offered stick.
    UseStick(Rc<Source>),
    /// Takes a stick off the chosen ones.
    DropStick(StickId),
    RomFolder,
    RemoveRomFolder,
    /// An online source on or off.
    Source(Rc<Source>),
    /// A game-info source on or off, by its id.
    Provider(&'static str),
    Rescan,
    UpdateLists,
    CheckAgain,
    GetRoms,
    TestControllers,
    /// Remap buttons of this pad.
    Remap(GamepadInfo),
    ShowLog,
}

/// What a row of a list of values sets.
enum Pick {
    Setting(fn(&Settings) -> &dyn AnySetting, SettingText),
    /// The download target; none: ask each time.
    Target(Option<Rc<Source>>),
}

impl Line {
    fn row(text: &str, value: String, act: Act) -> Line {
        Line {
            kind: Kind::Row(act),
            text: text.to_string(),
            value,
            states: Vec::new(),
        }
    }

    /// The row with its state lines.
    fn states(mut self, states: Vec<StateLine>) -> Line {
        self.states = states;
        self
    }

    fn note(text: String) -> Line {
        Line {
            kind: Kind::Note,
            text,
            value: String::new(),
            states: Vec::new(),
        }
    }

    fn heading(text: &str, aside: String) -> Line {
        Line {
            kind: Kind::Heading,
            text: text.to_string(),
            value: aside,
            states: Vec::new(),
        }
    }
}

impl SettingsScreen {
    /// The width of the sections; the options take the rest of the canvas.
    const SECTIONS_WIDTH: f32 = 520.0;
    /// The game-info sources that can be switched off, by their ids in `arl-metadata` (K.39), with
    /// their names. The files next to the games and the user's own changes are always used.
    const PROVIDERS: [(&str, &str); 6] = [
        ("amigavision", "AmigaVision"),
        ("whdload-db", "Amiberry game database"),
        ("wikidata", "Wikidata"),
        ("wikipedia", "Wikipedia"),
        ("libretro", "libretro-thumbnails"),
        ("whdload-de", "whdload.de"),
    ];
    /// The languages with a text table.
    const LANGUAGES: [Language; 1] = [Language(*b"en")];

    pub fn new(ui: &mut Ui) -> SettingsScreen {
        let app = ui.app().clone();
        let texts = Texts::new(ui.texts().language());
        let captions = Captions::new(texts.language(), app.library().sources());
        let width = ui.width();
        let scene = ui.scene();
        let parent = scene.root();
        let root = scene.add(parent, NodeKind::Group);
        let title = texts.get(Word::Settings);
        let mut sections = Panel::new(ui, root, Edge::Left, Self::SECTIONS_WIDTH, title, None);
        sections.add_back(ui);
        for section in Section::ALL {
            let at = sections.add_row(ui, texts.get(section.word()));
            sections.row(at).set_icon(ui, Some(section.icon()));
        }
        let options = Self::options_panel(ui, root, width, texts.get(Word::Library));
        let changed = Watch::new(ui.frames());
        let mut subscriptions = Subscriptions::default();
        for setting in app.settings().all() {
            let changed = changed.clone();
            subscriptions.add(setting.subscribe(Box::new(move || changed.mark())));
        }
        // Both lists track the sources' properties.
        subscriptions.add(changed.on(app.library().sources().changed()));
        subscriptions.add(changed.on(app.online().sources().changed()));
        subscriptions.add(changed.on(app.sources().offered().changed()));
        // Scans and preparations change the state lines.
        subscriptions.add(changed.on(app.jobs().running().changed()));
        subscriptions.add(changed.on(app.stick_prep().job().changed()));
        subscriptions.add(changed.on(app.roms().set().list().changed()));
        subscriptions.add(changed.on(app.roms().scanning().changed()));
        // A pad used for the first time is a new controller.
        subscriptions.add(changed.on(ui.input().device().changed()));
        let mut screen = SettingsScreen {
            states: StateWords::new(&app, texts.language()),
            app,
            texts,
            captions,
            root,
            sections,
            options,
            section: Section::Library,
            lines: Vec::new(),
            picks: Vec::new(),
            side: Side::Sections,
            width,
            picker: FolderPicker::default(),
            for_games: true,
            changed,
            _subscriptions: subscriptions,
        };
        screen.sections.row(0).set_current(ui, true);
        screen.refresh(ui);
        screen
    }

    /// The section shown.
    pub fn section(&self) -> Section {
        self.section
    }

    /// An empty options panel right of the sections, in its place.
    fn options_panel(ui: &mut Ui, root: NodeId, width: f32, title: &str) -> Panel {
        let panel = Panel::new(
            ui,
            root,
            Edge::Right,
            width - Self::SECTIONS_WIDTH,
            title,
            None,
        );
        set_position(ui.scene(), panel.root(), Self::SECTIONS_WIDTH, 0.0);
        panel
    }

    /// Shows the options of another section; they fade in.
    fn show_section(&mut self, ui: &mut Ui, section: Section) {
        let old = self.section as usize;
        self.sections.row(old).set_current(ui, false);
        self.sections.row(section as usize).set_current(ui, true);
        self.section = section;
        ui.scene().remove(self.options.root());
        let title = self.texts.get(section.word());
        self.options = Self::options_panel(ui, self.root, self.width, title);
        let node = self.options.root();
        ui.scene().node(node).opacity = 0.0;
        ui.animator()
            .animate(node, Target::Opacity(1.0), Animation::SubListIn);
        self.lines.clear();
        self.refresh(ui);
    }

    /// Moves the focus to the other column; the row the focus left keeps its place there.
    fn set_side(&mut self, ui: &mut Ui, side: Side) {
        if side == self.side {
            return;
        }
        self.side = side;
        let options = side == Side::Options;
        if let Some(focus) = self.sections.focus() {
            self.sections.row(focus).set_focus(ui, !options);
        }
        if let Some(focus) = self.options.focus() {
            self.options.row(focus).set_focus(ui, options);
        }
    }

    /// Shows the options as they are now: values change in place; when the items changed (a stick
    /// came, a ROM was found), the list is filled again. Waits while a list of values is open.
    fn refresh(&mut self, ui: &mut Ui) {
        if self.options.depth() > 1 {
            return;
        }
        let lines = self.lines(ui);
        let same = lines.len() == self.lines.len()
            && lines.iter().zip(&self.lines).all(|(new, old)| {
                new.text == old.text
                    && std::mem::discriminant(&new.kind) == std::mem::discriminant(&old.kind)
            });
        if same {
            for (at, (line, old)) in lines.iter().zip(&self.lines).enumerate() {
                if let Kind::Row(_) = line.kind {
                    self.options.row(at).set_value(ui, &line.value, false);
                    if line.states != old.states {
                        self.options.set_row_lines(ui, at, &line.states);
                    }
                }
            }
        } else {
            let focus = self.options.focus();
            self.options.clear(ui);
            for line in &lines {
                match line.kind {
                    Kind::Heading => self.options.add_heading(ui, &line.text, &line.value),
                    Kind::Note => self.options.add_note(ui, &line.text),
                    Kind::Row(_) => {
                        let at = self.options.add_row(ui, &line.text);
                        self.options.row(at).set_value(ui, &line.value, false);
                        if !line.states.is_empty() {
                            self.options.set_row_lines(ui, at, &line.states);
                        }
                        at
                    }
                };
            }
            if let Some(focus) = focus {
                self.options
                    .set_focus(ui, focus.min(lines.len().saturating_sub(1)));
            }
            if let (Side::Sections, Some(focus)) = (self.side, self.options.focus()) {
                self.options.row(focus).set_focus(ui, false);
            }
        }
        self.lines = lines;
    }

    /// The items of the section shown.
    fn lines(&self, ui: &Ui) -> Vec<Line> {
        let texts = &self.texts;
        let settings = self.app.settings();
        let setting = |word, pick: fn(&Settings) -> &dyn AnySetting| {
            Line::row(
                texts.get(word),
                self.value(&pick(settings).get()),
                Act::Setting(pick),
            )
        };
        let command = |word, act| Line::row(texts.get(word), String::new(), act);
        let heading = |word| Line::heading(texts.get(word), String::new());
        let on_off = |on| texts.get(if on { Word::On } else { Word::Off }).to_string();
        match self.section {
            Section::Library => {
                let target = match settings.library.download_target.value().get() {
                    Some(id) => self.captions.place(&id),
                    None => texts.get(Word::AskEachTime).to_string(),
                };
                let mut lines = vec![
                    Line::row(
                        texts.get(Word::SaveDownloadsTo),
                        target,
                        Act::DownloadTarget,
                    ),
                    setting(Word::TitlesUnderCovers, |settings| {
                        &settings.library.titles_under_covers
                    }),
                    setting(Word::FetchNew, |settings| &settings.library.fetch_new),
                    command(Word::RescanDrives, Act::Rescan),
                    heading(Word::GameFoldersCard),
                ];
                // Each folder by its path with its scan state; choosing one removes it.
                let folders = settings.library.device_folders.value().get();
                let states = &self.states;
                lines.extend(folders.iter().map(|folder| {
                    let remove = texts.get(Word::Remove).to_string();
                    Line::row(
                        &Texts::path(folder),
                        remove,
                        Act::RemoveFolder(folder.clone()),
                    )
                    .states(vec![states.folder(folder)])
                }));
                // A desktop's sticks in use: the user chose each. Their scan state and what they are
                // prepared for, or that they are not plugged in.
                let sticks = settings.library.chosen_sticks.value().get();
                let kiosk = self.app.capabilities().kiosk;
                if !kiosk {
                    let sources = self.app.library().sources().snapshot();
                    lines.extend(sticks.iter().map(|stick| {
                        let name = texts.fill(Word::UsbNamed, &[&stick.name]);
                        let remove = texts.get(Word::Remove).to_string();
                        let id = SourceId::Stick(stick.id);
                        let source = sources.iter().find(|source| *source.id() == id);
                        let lines = match source {
                            Some(source) => {
                                vec![states.scan(source, true), states.prepared(source, true)]
                            }
                            None => vec![states.away(&stick.id)],
                        };
                        Line::row(&name, remove, Act::DropStick(stick.id)).states(lines)
                    }));
                }
                if folders.is_empty() && (kiosk || sticks.is_empty()) {
                    lines.push(Line::note(texts.get(Word::NoGameFolder).into()));
                }
                lines.push(command(Word::AddFolder, Act::AddFolder));
                // A kiosk scans every stick; a desktop only those the user chose.
                if !kiosk {
                    lines.push(setting(Word::AllSticks, |settings| {
                        &settings.library.all_sticks
                    }));
                    // Plugged-in sticks the user has not chosen: a row each makes it a game source.
                    let offered = self.app.sources().offered().snapshot();
                    if !offered.is_empty() {
                        lines.push(heading(Word::UnusedSticks));
                    }
                    for stick in offered {
                        let words = texts.fill(Word::LookForGames, &[&stick.name()]);
                        let state = states.prepared(&stick, true);
                        let row = Line::row(&words, String::new(), Act::UseStick(stick));
                        lines.push(row.states(vec![state]));
                    }
                }
                lines
            }
            Section::Online => {
                let mut lines = vec![heading(Word::OnlineSources)];
                let off = settings.online.sources_off.value().get();
                let sources = self.app.online().sources().snapshot();
                for source in &sources {
                    let on = match source.id() {
                        SourceId::Online(key) => !off.contains(key),
                        _ => true,
                    };
                    lines.push(Line::row(
                        &source.name(),
                        on_off(on),
                        Act::Source(source.clone()),
                    ));
                    if let Some(licence) = source.licence() {
                        lines.push(Line::note(licence.to_string()));
                    }
                }
                if sources.is_empty() {
                    lines.push(Line::note(texts.get(Word::NoOnlineSources).into()));
                }
                lines.push(setting(Word::UpdateLists, |settings| {
                    &settings.online.list_updates
                }));
                lines.push(command(Word::UpdateListsNow, Act::UpdateLists));
                lines.push(heading(Word::GameInfoSources));
                let off = settings.online.providers_off.value().get();
                for (id, name) in Self::PROVIDERS {
                    let on = !off.iter().any(|provider| &*provider.0 == id);
                    lines.push(Line::row(name, on_off(on), Act::Provider(id)));
                }
                lines
            }
            Section::Emulation => {
                let folder = settings.emulation.rom_folder.value().get();
                let mut lines = vec![
                    heading(Word::KickstartRoms),
                    Line::note(self.roms_found()),
                    command(Word::CheckAgain, Act::CheckAgain),
                    command(Word::GetRoms, Act::GetRoms),
                    Line::row(
                        texts.get(Word::RomFolder),
                        folder.as_ref().map_or_else(
                            || texts.get(Word::NoFolder).into(),
                            |folder| Texts::path(folder),
                        ),
                        Act::RomFolder,
                    ),
                    setting(Word::Picture, |settings| &settings.emulation.picture),
                    heading(Word::GameDefaults),
                    setting(Word::AmigaModel, |settings| &settings.emulation.machine),
                    setting(Word::Video, |settings| &settings.emulation.video),
                ];
                // The ROM folder can be given up, as each place ARL uses.
                if folder.is_some() {
                    lines.insert(5, command(Word::RemoveRomFolder, Act::RemoveRomFolder));
                }
                lines
            }
            Section::Controllers => {
                let pads = ui.gamepads();
                let names: Vec<&str> = pads.iter().map(|pad| pad.name.as_str()).collect();
                let connected = match names.is_empty() {
                    true => texts.get(Word::NoController).to_string(),
                    false => names.join("\n"),
                };
                let mut lines = vec![
                    heading(Word::ConnectedControllers),
                    Line::note(connected),
                    command(Word::TestControllers, Act::TestControllers),
                ];
                // Pads of one name share their mapping: one row for them.
                for (at, pad) in pads.iter().enumerate() {
                    if !names[..at].contains(&names[at]) {
                        lines.push(Line::row(
                            texts.get(Word::RemapButtons),
                            pad.name.clone(),
                            Act::Remap(pad.clone()),
                        ));
                    }
                }
                lines.push(setting(Word::ConfirmWith, |settings| {
                    &settings.controllers.confirm_with
                }));
                lines
            }
            Section::Screen => {
                let mut lines = Vec::new();
                // A kiosk device has no windows.
                if !self.app.capabilities().kiosk {
                    lines.push(setting(Word::FullScreen, |settings| {
                        &settings.screen.fullscreen
                    }));
                }
                lines.extend([
                    setting(Word::ScreenFit, |settings| &settings.screen.fit),
                    setting(Word::Motion, |settings| &settings.screen.motion),
                    setting(Word::UiSounds, |settings| &settings.screen.sounds),
                    setting(Word::ButtonHints, |settings| &settings.screen.hints),
                ]);
                lines
            }
            Section::System => {
                let names: Vec<&str> = Self::PROVIDERS.iter().map(|(_, name)| *name).collect();
                let version = texts.fill(Word::Version, &[env!("CARGO_PKG_VERSION")]);
                vec![
                    setting(Word::Language, |settings| &settings.system.language),
                    heading(Word::Storage),
                    Line::note(self.storage()),
                    Line::heading(texts.get(Word::About), version),
                    Line::note(texts.get(Word::AboutText).into()),
                    Line::note(texts.fill(Word::AboutCredits, &[&names.join(", ")])),
                    Line::note(texts.get(Word::AboutWhdload).into()),
                    command(Word::ShowLog, Act::ShowLog),
                ]
            }
        }
    }

    /// The words for a setting's value, from its text form (K.14).
    fn value(&self, text: &SettingText) -> String {
        let texts = &self.texts;
        let word = match &*text.0 {
            "on" => Word::On,
            "off" => Word::Off,
            "weekly" => Word::Weekly,
            "by-hand" => Word::ByHand,
            "sharp-pixels" => Word::SharpPixels,
            "fill-screen" => Word::FillScreen,
            "bottom" => Word::BottomButton,
            "right" => Word::RightButton,
            "full" => Word::FullMotion,
            "reduced" => Word::ReducedMotion,
            "en" => Word::English,
            other => {
                if let Some(profile) = MachineProfile::parse(other) {
                    let model = profile.machine().model.name();
                    return match profile {
                        MachineProfile::A1200Fast => texts.fill(Word::WithFastMemory, &[model]),
                        _ => model.to_string(),
                    };
                }
                if other.parse::<u8>().is_ok() {
                    return texts.fill(Word::Percent, &[other]);
                }
                // PAL, NTSC, and language codes without a table.
                return other.to_uppercase();
            }
        };
        texts.get(word).to_string()
    }

    /// One line per place with Kickstart ROMs: the versions and where they are.
    fn roms_found(&self) -> String {
        let texts = &self.texts;
        let roms = self.app.roms();
        let mut places: Vec<(String, Vec<Rc<KickstartRom>>)> = Vec::new();
        for rom in roms.set().list().snapshot() {
            if rom.identity.role == RomRole::Extended {
                continue;
            }
            // ROMs outside sticks by their folder.
            let place = match &rom.source {
                SourceId::Device => rom.path.parent().map_or_else(String::new, Texts::path),
                id => self.captions.place(id),
            };
            match places.iter_mut().find(|(known, _)| *known == place) {
                Some((_, found)) => found.push(rom),
                None => places.push((place, vec![rom])),
            }
        }
        let found: Vec<String> = (places.iter())
            .map(|(place, found)| texts.fill(Word::RomAt, &[&texts.kickstarts(found), place]))
            .collect();
        match (found.is_empty(), roms.scanning().get()) {
            (false, _) => found.join("\n"),
            (true, true) => texts.get(Word::LookingForRoms).to_string(),
            (true, false) => texts.get(Word::NoRomFound).to_string(),
        }
    }

    /// One line per drive: its games and its free space.
    fn storage(&self) -> String {
        let texts = &self.texts;
        let lines: Vec<String> = self
            .app
            .library()
            .sources()
            .snapshot()
            .iter()
            .filter(|source| *source.kind() != SourceKind::Online)
            .map(|source| {
                let name = self.captions.place(source.id());
                let games = self.captions.games(source.game_count());
                match source.free_space() {
                    Some(free) => {
                        let free = match free >> 30 {
                            0 => texts.fill(Word::Megabytes, &[&(free >> 20).to_string()]),
                            _ => {
                                let tenths = ((free * 10) >> 30).to_string();
                                let (whole, part) = tenths.split_at(tenths.len() - 1);
                                texts.fill(Word::Gigabytes, &[&format!("{whole}.{part}")])
                            }
                        };
                        texts.fill(Word::DriveStorage, &[&name, &games, &free])
                    }
                    None => texts.fill(Word::DriveGames, &[&name, &games]),
                }
            })
            .collect();
        lines.join("\n")
    }

    /// Accept on the row at `index` of the options.
    fn choose(&mut self, ui: &mut Ui, index: usize) -> Transition {
        if self.options.depth() > 1 {
            let settings = self.app.settings().clone();
            match self.picks.get(index) {
                Some(Pick::Setting(pick, text)) => pick(&settings).set(text),
                Some(Pick::Target(Some(source))) => self.app.sources().set_download_target(source),
                Some(Pick::Target(None)) => settings.library.download_target.set(None),
                None => {}
            }
            self.options.pop_list(ui);
            self.refresh(ui);
            return Transition::Stay;
        }
        let Some(Line {
            kind: Kind::Row(act),
            text,
            ..
        }) = self.lines.get(index)
        else {
            return Transition::Stay;
        };
        let (act, title) = (act.clone(), text.clone());
        let settings = self.app.settings().clone();
        match act {
            Act::Setting(pick) => {
                let setting = pick(&settings);
                let current = setting.get();
                let allowed = match setting.allowed() {
                    allowed if !allowed.is_empty() => allowed,
                    _ => Self::LANGUAGES.iter().map(Language::text).collect(),
                };
                match allowed.as_slice() {
                    [first, second] => setting.set(if *first == current { second } else { first }),
                    _ => {
                        let values = allowed
                            .into_iter()
                            .map(|text| {
                                (
                                    self.value(&text),
                                    text == current,
                                    Pick::Setting(pick, text),
                                )
                            })
                            .collect();
                        self.open_list(ui, &title, values);
                    }
                }
            }
            Act::DownloadTarget => {
                let chosen = settings.library.download_target.value().get();
                let ask = (
                    self.texts.get(Word::AskEachTime).to_string(),
                    chosen.is_none(),
                    Pick::Target(None),
                );
                let sources = self.app.library().sources().snapshot();
                let targets = sources
                    .into_iter()
                    .filter(|source| source.can_hold_downloads())
                    .map(|source| {
                        let current = chosen.as_ref() == Some(source.id());
                        (
                            self.captions.place(source.id()),
                            current,
                            Pick::Target(Some(source)),
                        )
                    });
                let values = [ask].into_iter().chain(targets).collect();
                self.open_list(ui, &title, values);
            }
            Act::AddFolder | Act::RomFolder => {
                self.for_games = matches!(act, Act::AddFolder);
                let start = match self.for_games {
                    true => settings
                        .library
                        .device_folders
                        .value()
                        .get()
                        .first()
                        .cloned(),
                    false => settings.emulation.rom_folder.value().get(),
                };
                self.picker
                    .ask(ui, &title, start.as_deref(), self.for_games);
            }
            Act::RemoveFolder(folder) => {
                let setting = &settings.library.device_folders;
                let folders = setting.value().get();
                setting.set(
                    folders
                        .iter()
                        .filter(|other| **other != folder)
                        .cloned()
                        .collect(),
                );
            }
            Act::UseStick(stick) => self.app.sources().use_stick(&stick),
            Act::DropStick(id) => self.app.sources().drop_stick(&id),
            Act::RemoveRomFolder => settings.emulation.rom_folder.set(None),
            Act::Source(source) => {
                let off = settings.online.sources_off.value().get();
                let on = matches!(source.id(), SourceId::Online(key) if !off.contains(key));
                self.app.online().set_enabled(&source, !on);
            }
            Act::Provider(id) => {
                let setting = &settings.online.providers_off;
                let mut off: Vec<ProviderId> = setting.value().get().to_vec();
                match off.iter().position(|provider| &*provider.0 == id) {
                    Some(at) => {
                        off.remove(at);
                    }
                    None => off.push(ProviderId(id.into())),
                }
                setting.set(off.into());
            }
            Act::Rescan => {
                for source in self.app.library().sources().snapshot() {
                    if *source.kind() != SourceKind::Online {
                        self.app.sources().rescan(&source);
                    }
                }
            }
            Act::UpdateLists => self.app.online().update_lists(),
            Act::CheckAgain => self.app.roms().check_again(),
            Act::GetRoms => {
                // The dialog of Play, for the machine of games without own settings.
                let machine = settings.emulation.machine.value().get().machine();
                let set = self.app.roms().set();
                let (needed, found) = set.needed_and_found(&machine);
                let lack = set.best_for(&machine).is_none().then(|| set.lack(&machine));
                let dialog =
                    RomDialog::new(&self.texts, machine.model, &needed, &found, lack.as_ref());
                return Transition::Open(Box::new(dialog.dialog(&self.texts, &self.app)));
            }
            Act::TestControllers => {
                return Transition::Push(Box::new(ControllersScreen::new(ui)));
            }
            Act::Remap(pad) => {
                let files = ui.mapping_files().clone();
                return Transition::Push(Box::new(RemapScreen::new(ui, &pad, files)));
            }
            Act::ShowLog => return Transition::Push(Box::new(LogScreen::new(ui))),
        }
        Transition::Stay
    }

    /// Opens a list of values in the options panel: each with its words, whether it is the current one,
    /// and what choosing it sets. The current value has the focus.
    fn open_list(&mut self, ui: &mut Ui, title: &str, values: Vec<(String, bool, Pick)>) {
        self.options.push_list(ui, title);
        self.picks.clear();
        for (text, current, pick) in values {
            let at = self.options.add_row(ui, &text);
            if current {
                self.options.row(at).set_current(ui, true);
                self.options.set_focus(ui, at);
            }
            self.picks.push(pick);
        }
    }

    /// The previous or next section, from either column; not while a list of values is open.
    fn step_section(&mut self, ui: &mut Ui, forward: bool) {
        let at = self.section as usize;
        let to = match forward {
            true => (at + 1).min(Section::ALL.len() - 1),
            false => at.saturating_sub(1),
        };
        if to != at {
            self.sections.set_focus(ui, to);
            if self.side == Side::Options {
                self.sections.row(to).set_focus(ui, false);
            }
            self.show_section(ui, Section::ALL[to]);
        }
    }

    fn act_on_sections(&mut self, action: &Action, ui: &mut Ui) -> Transition {
        let on_back = self.sections.back_focused();
        match action {
            Action::Back => return Transition::Pop,
            Action::Right | Action::Accept if !on_back => self.set_side(ui, Side::Options),
            // The Back button: A, or a click on it.
            _ => match self.sections.act(action, ui) {
                PanelEvent::Chosen(_) => self.set_side(ui, Side::Options),
                PanelEvent::Pass => return Transition::Pass,
                PanelEvent::Close => return Transition::Pop,
                PanelEvent::Used => {}
            },
        }
        let focus = self.sections.focus().unwrap_or(0);
        if focus != self.section as usize {
            self.show_section(ui, Section::ALL[focus]);
        }
        Transition::Stay
    }

    fn act_on_options(&mut self, action: &Action, ui: &mut Ui) -> Transition {
        let depth = self.options.depth();
        match self.options.act(action, ui) {
            PanelEvent::Chosen(index) => return self.choose(ui, index),
            // Back or Left at the top level.
            PanelEvent::Close => self.set_side(ui, Side::Sections),
            PanelEvent::Pass => return Transition::Pass,
            // A list of values closed: what changed meanwhile shows now.
            PanelEvent::Used if self.options.depth() < depth => self.refresh(ui),
            PanelEvent::Used => {}
        }
        Transition::Stay
    }
}

impl Screen for SettingsScreen {
    fn root(&self) -> NodeId {
        self.root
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

    /// Both columns slide in from their edges (`ux.md` 4, row 10).
    fn enter(&mut self, ui: &mut Ui) {
        ui.scene().node(self.root).opacity = 1.0;
        self.sections.open(ui);
        let node = self.options.root();
        ui.scene().node(node).x = ui.width();
        ui.animator()
            .animate(node, Target::X(Self::SECTIONS_WIDTH), Animation::PanelOpen);
    }

    fn leave(&mut self, ui: &mut Ui) {
        ui.animator()
            .animate(self.root, Target::Opacity(0.0), Animation::SwitchOut);
    }

    fn update(&mut self, ui: &mut Ui) {
        let width = ui.width();
        if width != self.width {
            self.width = width;
            self.show_section(ui, self.section);
        } else if self.changed.take() {
            self.refresh(ui);
        }
        self.sections.update(ui);
        self.options.update(ui);
    }

    fn act(&mut self, action: &Action, ui: &mut Ui) -> Transition {
        match action {
            Action::PreviousSection | Action::NextSection if self.options.depth() == 1 => {
                self.step_section(ui, *action == Action::NextSection);
                return Transition::Stay;
            }
            // The pointer focuses the column it is over.
            Action::Point(x, _) => {
                self.sections.act(action, ui);
                self.options.act(action, ui);
                let side = match *x < Self::SECTIONS_WIDTH {
                    true => Side::Sections,
                    false => Side::Options,
                };
                self.set_side(ui, side);
                let focus = self.sections.focus().unwrap_or(0);
                if focus != self.section as usize {
                    self.show_section(ui, Section::ALL[focus]);
                }
                return Transition::Stay;
            }
            _ => {}
        }
        match self.side {
            Side::Sections => self.act_on_sections(action, ui),
            Side::Options => self.act_on_options(action, ui),
        }
    }

    fn hints(&self) -> Vec<Hint> {
        let texts = &self.texts;
        let hint = |action, word| Hint {
            action,
            label: texts.get(word),
        };
        let mut hints = Vec::new();
        match self.side {
            Side::Sections if self.sections.back_focused() => {
                hints.push(hint(Action::Accept, Word::Back))
            }
            Side::Sections => hints.push(hint(Action::Accept, Word::Open)),
            Side::Options => {
                let row = self.options.focus().and_then(|at| self.lines.get(at));
                let word = match row.map(|line| &line.kind) {
                    Some(Kind::Row(Act::Setting(_) | Act::Source(_) | Act::Provider(_))) => {
                        Word::Change
                    }
                    _ => Word::Choose,
                };
                if self.options.depth() > 1 || row.is_some() {
                    hints.push(hint(Action::Accept, word));
                }
            }
        }
        hints.push(hint(Action::Back, Word::Back));
        if self.options.depth() == 1 {
            hints.push(hint(Action::PreviousSection, Word::Sections));
            hints.push(hint(Action::NextSection, Word::Sections));
        }
        hints
    }
}

/// Settings › Show log: the last lines of the log, the newest at the bottom.
pub struct LogScreen {
    texts: Texts,
    root: NodeId,
    back: BackButton,
    title: Label,
    lines: Vec<String>,
    /// One per line on the screen.
    labels: Vec<Label>,
    /// The first line shown.
    top: usize,
}

impl LogScreen {
    const TITLE_Y: f32 = 96.0;
    const TOP: f32 = 168.0;
    /// Lines on the screen, above the hint bar.
    const SHOWN: usize = 25;

    pub fn new(ui: &mut Ui) -> LogScreen {
        let texts = Texts::new(ui.texts().language());
        let mut lines = ui.log_lines();
        if lines.is_empty() {
            lines.push(texts.get(Word::LogEmpty).to_string());
        }
        let width = ui.width() - 2.0 * theme::SAFE_X;
        let scene = ui.scene();
        let parent = scene.root();
        let root = scene.add(parent, NodeKind::Group);
        add_rect(
            scene,
            root,
            theme::BG,
            [0.0, 0.0, theme::MAX_WIDTH, theme::HEIGHT],
        );
        let place = BackButton::beside_title(Self::TITLE_Y, theme::DISPLAY_L);
        let back = BackButton::new(scene, root, place);
        let mut title = Label::new(scene, root, theme::DISPLAY_L, Fit::default());
        title.set_text(ui, texts.get(Word::Log), None);
        set_position(ui.scene(), title.root(), BackButton::TITLE_X, Self::TITLE_Y);
        let fit = Fit {
            width,
            lines: 1,
            ..Fit::default()
        };
        let labels = (0..Self::SHOWN)
            .map(|at| {
                let scene = ui.scene();
                let mut label = Label::new(scene, root, theme::META, fit.clone());
                label.set_colour(scene, theme::TEXT_DIM);
                let y = Self::TOP + at as f32 * theme::META.line;
                set_position(scene, label.root(), theme::SAFE_X, y);
                label
            })
            .collect();
        let mut log = LogScreen {
            top: lines.len().saturating_sub(Self::SHOWN),
            texts,
            root,
            back,
            title,
            lines,
            labels,
        };
        log.scroll(ui, 0);
        log
    }

    /// The lines on the screen, from the top.
    pub fn shown(&self) -> Vec<&str> {
        self.labels.iter().map(Label::text).collect()
    }

    /// Moves the lines by `by` (down for more than zero) and shows them.
    fn scroll(&mut self, ui: &mut Ui, by: isize) {
        let last = self.lines.len().saturating_sub(Self::SHOWN);
        self.top = self.top.saturating_add_signed(by).min(last);
        for (at, label) in self.labels.iter_mut().enumerate() {
            let line = self.lines.get(self.top + at).map_or("", String::as_str);
            label.set_text(ui, line, None);
        }
    }
}

impl Screen for LogScreen {
    fn root(&self) -> NodeId {
        self.root
    }

    fn enter(&mut self, ui: &mut Ui) {
        ui.scene().node(self.root).opacity = 0.0;
        ui.animator()
            .animate(self.root, Target::Opacity(1.0), Animation::SearchIn);
    }

    fn leave(&mut self, ui: &mut Ui) {
        ui.animator()
            .animate(self.root, Target::Opacity(0.0), Animation::SwitchOut);
    }

    fn update(&mut self, ui: &mut Ui) {
        self.title.update(ui);
        for label in &mut self.labels {
            label.update(ui);
        }
    }

    fn act(&mut self, action: &Action, ui: &mut Ui) -> Transition {
        match self.back.act(action, ui, self.top == 0) {
            BackUse::Back => return Transition::Pop,
            BackUse::Used => return Transition::Stay,
            BackUse::Pass => {}
        }
        let page = Self::SHOWN as isize;
        let by = match action {
            Action::Up => -1,
            Action::Down => 1,
            Action::PageUp | Action::PreviousSection => -page,
            Action::PageDown | Action::NextSection => page,
            Action::First => isize::MIN,
            Action::Last => isize::MAX,
            Action::Wheel(notches) => -3 * *notches as isize,
            Action::Back => return Transition::Pop,
            Action::Fullscreen | Action::Help => return Transition::Pass,
            _ => return Transition::Stay,
        };
        self.scroll(ui, by);
        Transition::Stay
    }

    fn hints(&self) -> Vec<Hint> {
        let hints = match self.back.is_focused() {
            true => [(Action::Accept, Word::Back), (Action::Back, Word::Back)].to_vec(),
            false => [
                (Action::Up, Word::Scroll),
                (Action::Down, Word::Scroll),
                (Action::Back, Word::Back),
            ]
            .to_vec(),
        };
        hints
            .into_iter()
            .map(|(action, word)| Hint {
                action,
                label: self.texts.get(word),
            })
            .collect()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::HashSet;
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use arl_core::{ChosenStick, Environment, Motion, Startup};
    use arl_model::{OnlineKey, StickId};
    use arl_platform::{Capabilities, FakePlatform, Platform};

    use super::*;
    use crate::texture::tests::Folder;
    use crate::{Display, HeadlessDisplay, HeadlessProbe, InputEvent, Key, PadId};

    /// A `Ui` on a headless display once the database is open.
    pub(crate) struct Bench {
        pub(crate) ui: Ui,
        pub(crate) probe: HeadlessProbe,
        _folder: Folder,
    }

    impl Bench {
        pub(crate) fn new(name: &str) -> Bench {
            Bench::with_pads(name, &[])
        }

        /// On a kiosk device (`ARL_KIOSK`).
        pub(crate) fn kiosk(name: &str) -> Bench {
            Bench::with(name, &[], true)
        }

        /// With these pads connected.
        pub(crate) fn with_pads(name: &str, pads: &[GamepadInfo]) -> Bench {
            Bench::with(name, pads, false)
        }

        fn with(name: &str, pads: &[GamepadInfo], kiosk: bool) -> Bench {
            let folder = Folder::new(name);
            let platform = Arc::new(FakePlatform::new(&folder.0));
            let capabilities = platform.capabilities();
            platform.set_capabilities(Capabilities {
                kiosk,
                ..capabilities
            });
            let environment = Environment {
                platform,
                ..Environment::for_tests(&folder.0)
            };
            let app = App::new(environment.clone());
            // The tests add the online sources they need.
            app.online().set_clients(Vec::new());
            let mut display = HeadlessDisplay::new(1920, 1080);
            let probe = display.probe();
            probe.add_input(pads.iter().cloned().map(InputEvent::PadAdded));
            display.poll(Some(Duration::ZERO), &mut Vec::new());
            let ui = Ui::new(app.clone(), Box::new(display), &environment).unwrap();
            let deadline = Instant::now() + Duration::from_secs(5);
            while app.startup().get() != Startup::Ready {
                assert!(Instant::now() < deadline, "the database did not open");
                app.wait(Some(Duration::from_millis(10)));
                app.pump(Duration::from_millis(50));
            }
            Bench {
                ui,
                probe,
                _folder: folder,
            }
        }

        pub(crate) fn app(&self) -> Rc<App> {
            self.ui.app().clone()
        }

        /// The test's own folder.
        pub(crate) fn home(&self) -> PathBuf {
            self._folder.0.clone()
        }

        /// One pass of the loop for `screen`: worker results, then the screen applies its changes.
        pub(crate) fn pass(&mut self, screen: &mut dyn Screen) {
            self.ui.app().pump(Duration::from_millis(50));
            screen.update(&mut self.ui);
        }
    }

    impl Drop for Bench {
        fn drop(&mut self) {
            self.ui.app().shutdown();
        }
    }

    fn stick() -> Rc<Source> {
        let id = SourceId::Stick(StickId([7; 16]));
        let source = Source::new(id, SourceKind::Stick, "GAMES-1".into(), None, None);
        source.set_writable(true);
        source.set_state(arl_model::SourceState::Ready);
        source.set_free_space(Some(3 << 30));
        source
    }

    fn aminet() -> Rc<Source> {
        let id = SourceId::Online(OnlineKey("aminet".into()));
        let licence = Some(Arc::from("Freely distributable"));
        Source::new(id, SourceKind::Online, "Aminet".into(), None, licence)
    }

    /// The texts of the options list, in order.
    fn items(screen: &SettingsScreen) -> Vec<String> {
        screen.lines.iter().map(|line| line.text.clone()).collect()
    }

    #[test]
    fn game_folders_and_sticks_say_their_state_and_unused_sticks_are_offered() {
        let mut bench = Bench::new("settings-states");
        let app = bench.app();
        let folder = bench.home().join("Amiga games");
        app.settings().library.add_folders([folder.clone()]);
        // GAMES-1 is in use and plugged in; GAMES-2 is in use and away; PHOTO is plugged in only.
        let root = bench.home().join("stick");
        std::fs::create_dir_all(&root).unwrap();
        let games = stick();
        let plugged = Source::new(
            games.id().clone(),
            SourceKind::Stick,
            "GAMES-1".into(),
            Some(root.into()),
            None,
        );
        app.library().sources().push(plugged);
        let away = StickId([8; 16]);
        let chosen =
            [(StickId([7; 16]), "GAMES-1"), (away, "GAMES-2")].map(|(id, name)| ChosenStick {
                id,
                name: name.into(),
            });
        app.settings().library.chosen_sticks.set(Arc::from(chosen));
        let photo = SourceId::Stick(StickId([9; 16]));
        let photo = Source::new(photo, SourceKind::Stick, "PHOTO".into(), None, None);
        app.sources().offered().push(photo);
        let mut screen = SettingsScreen::new(&mut bench.ui);
        screen.enter(&mut bench.ui);
        bench.pass(&mut screen);
        let states = |text: &str| -> Vec<String> {
            let line = (screen.lines.iter()).find(|line| line.text.ends_with(text));
            let line = line.unwrap_or_else(|| panic!("{text} in {:?}", items(&screen)));
            line.states.iter().map(|(words, _)| words.clone()).collect()
        };
        assert_eq!(states("Amiga games").len(), 1, "the folder's scan state");
        let games = states("USB · GAMES-1");
        assert_eq!(games.len(), 2, "{games:?}");
        assert!(
            games[1].contains("Not prepared for the THEA1200"),
            "{games:?}"
        );
        assert!(states("USB · GAMES-2")[0].contains("Not plugged in"));
        let texts = items(&screen);
        let heading = (texts.iter()).position(|text| text == "USB sticks plugged in, not used");
        let photo = (texts.iter()).position(|text| text == "Look for games on PHOTO");
        assert!(heading.is_some() && heading < photo, "{texts:?}");
        assert_eq!(states("Look for games on PHOTO"), ["Left untouched so far"]);
        // Once no stick is left unused, the group goes.
        let photo = app.sources().offered().get(0).unwrap();
        app.sources().offered().remove(&photo);
        bench.pass(&mut screen);
        let texts = items(&screen);
        assert!(
            !texts.contains(&"USB sticks plugged in, not used".to_string()),
            "{texts:?}"
        );
    }

    #[test]
    fn game_folders_are_added_and_removed() {
        let mut bench = Bench::new("settings-folders");
        let app = bench.app();
        let folder = bench.home().join("Amiga games");
        app.settings().library.add_folders([folder.clone()]);
        let mut screen = SettingsScreen::new(&mut bench.ui);
        screen.enter(&mut bench.ui);
        bench.pass(&mut screen);
        let row = |screen: &SettingsScreen, act: fn(&Act) -> bool| {
            (screen.lines.iter())
                .position(|line| matches!(&line.kind, Kind::Row(row) if act(row)))
                .unwrap()
        };
        let texts: Vec<&str> = screen.lines.iter().map(|line| line.text.as_str()).collect();
        assert!(
            texts.contains(&"Look for games on all USB sticks"),
            "{texts:?}"
        );
        let at = row(&screen, |act| matches!(act, Act::RemoveFolder(_)));
        assert!(screen.lines[at].text.ends_with("Amiga games"));
        screen.choose(&mut bench.ui, at);
        assert!(
            app.settings()
                .library
                .device_folders
                .value()
                .get()
                .is_empty()
        );

        // Without a folder dialog, "Add folder" opens the path entry.
        bench.pass(&mut screen);
        let at = row(&screen, |act| matches!(act, Act::AddFolder));
        screen.choose(&mut bench.ui, at);
        assert!(matches!(screen.next(&mut bench.ui), Transition::Open(_)));

        // A chosen stick is listed, also while it is out, and can be taken off.
        let id = StickId([3; 16]);
        let stick = ChosenStick {
            id,
            name: "GAMES-1".into(),
        };
        app.settings().library.chosen_sticks.set(Arc::from([stick]));
        bench.pass(&mut screen);
        let at = row(&screen, |act| matches!(act, Act::DropStick(_)));
        assert_eq!(screen.lines[at].text, "USB · GAMES-1");
        screen.choose(&mut bench.ui, at);
        assert!(
            app.settings()
                .library
                .chosen_sticks
                .value()
                .get()
                .is_empty()
        );

        // The ROM folder too can be given up.
        screen.act(&Action::Left, &mut bench.ui);
        screen.act(&Action::Down, &mut bench.ui);
        screen.act(&Action::Down, &mut bench.ui);
        assert_eq!(screen.section(), Section::Emulation);
        let removing = |screen: &SettingsScreen| {
            (screen.lines.iter()).any(|line| matches!(line.kind, Kind::Row(Act::RemoveRomFolder)))
        };
        assert!(!removing(&screen));
        app.settings().emulation.rom_folder.set(Some(bench.home()));
        bench.pass(&mut screen);
        let at = row(&screen, |act| matches!(act, Act::RemoveRomFolder));
        screen.choose(&mut bench.ui, at);
        assert_eq!(app.settings().emulation.rom_folder.value().get(), None);
        bench.pass(&mut screen);
        assert!(!removing(&screen));
    }

    #[test]
    fn every_setting_is_listed_and_changes_its_setting() {
        let mut bench = Bench::new("settings-all");
        let app = bench.app();
        app.library().sources().push(stick());
        app.online().sources().push(aminet());
        let settings = app.settings().clone();
        // A language without a table, so choosing English changes it.
        settings.system.language.set(Language(*b"de"));
        let mut screen = SettingsScreen::new(&mut bench.ui);
        screen.enter(&mut bench.ui);
        bench.pass(&mut screen);
        let before: Vec<SettingText> = settings.all().iter().map(|setting| setting.get()).collect();
        for (at, &section) in Section::ALL.iter().enumerate() {
            if at > 0 {
                screen.act(&Action::Down, &mut bench.ui);
            }
            assert_eq!(screen.section(), section);
            screen.act(&Action::Right, &mut bench.ui);
            assert_eq!(screen.side, Side::Options);
            for index in 0..screen.lines.len() {
                let Kind::Row(act) = &screen.lines[index].kind else {
                    continue;
                };
                if matches!(
                    act,
                    Act::Rescan
                        | Act::UpdateLists
                        | Act::CheckAgain
                        | Act::TestControllers
                        | Act::Remap(_)
                        | Act::ShowLog
                ) {
                    continue;
                }
                let getroms = matches!(act, Act::GetRoms);
                screen.options.set_focus(&mut bench.ui, index);
                let transition = screen.act(&Action::Accept, &mut bench.ui);
                if getroms {
                    assert!(matches!(transition, Transition::Open(_)), "the ROM dialog");
                    continue;
                }
                if screen.options.depth() > 1 {
                    // A list of values: the one after the current, or the one before it.
                    let next = match screen.options.focus() {
                        Some(focus) if focus + 1 < screen.picks.len() => Action::Down,
                        _ => Action::Up,
                    };
                    screen.act(&next, &mut bench.ui);
                    screen.act(&Action::Accept, &mut bench.ui);
                    assert_eq!(screen.options.depth(), 1, "choosing closes the list");
                }
                bench.pass(&mut screen);
            }
            screen.act(&Action::Back, &mut bench.ui);
            assert_eq!(screen.side, Side::Sections);
        }
        let changed: HashSet<&str> = settings
            .all()
            .iter()
            .zip(&before)
            .filter(|(setting, before)| setting.get() != **before)
            .map(|(setting, _)| setting.key())
            .collect();
        // Folders come from the folder dialog, chosen sticks from offered ones.
        let shown_elsewhere = [
            "online.confirmed",
            "library.device_folders",
            "library.chosen_sticks",
            "emulation.rom_folder",
        ];
        for setting in settings.all() {
            assert_eq!(
                changed.contains(setting.key()),
                !shown_elsewhere.contains(&setting.key()),
                "{}",
                setting.key()
            );
        }
        // The first source that can hold downloads, after "Ask each time".
        assert!(settings.library.download_target.value().get().is_some());
        assert_eq!(settings.system.language.value().get(), Language(*b"en"));
        assert_eq!(settings.screen.motion.value().get(), Motion::Reduced);
        let off = settings.online.sources_off.value().get();
        assert_eq!(&*off, [OnlineKey("aminet".into())]);
        assert_eq!(
            settings.online.providers_off.value().get().len(),
            SettingsScreen::PROVIDERS.len()
        );
        // The rows follow: the sixth section shows English now.
        assert_eq!(screen.lines[0].value, "English");
    }

    #[test]
    fn rows_follow_their_settings_and_the_sources() {
        let mut bench = Bench::new("settings-follow");
        let app = bench.app();
        let mut screen = SettingsScreen::new(&mut bench.ui);
        screen.enter(&mut bench.ui);
        let titles = items(&screen);
        assert!(titles.contains(&"Titles under covers".to_string()));
        assert_eq!(screen.lines[1].value, "Off");
        app.settings().library.titles_under_covers.set(true);
        bench.pass(&mut screen);
        assert_eq!(screen.lines[1].value, "On");
        assert_eq!(screen.lines[0].value, "Ask each time");

        // L and R go through the sections; the online list grows when a source comes.
        screen.act(&Action::NextSection, &mut bench.ui);
        assert_eq!(screen.section(), Section::Online);
        assert!(
            items(&screen)
                .iter()
                .any(|item| item.contains("not loaded"))
        );
        app.online().sources().push(aminet());
        bench.pass(&mut screen);
        let online = items(&screen);
        assert!(online.contains(&"Aminet".to_string()));
        assert!(
            online.contains(&"Freely distributable".to_string()),
            "the licence note"
        );
        assert!(!online.iter().any(|item| item.contains("not loaded")));

        // ROMs found show with where they are; without them, Get ROMs is still there.
        screen.act(&Action::NextSection, &mut bench.ui);
        assert_eq!(screen.section(), Section::Emulation);
        assert!(items(&screen).contains(&"Get ROMs".to_string()));
        assert!(items(&screen).iter().any(|item| item.contains("Kickstart")));

        // Storage per drive.
        app.library().sources().push(stick());
        for _ in 0..3 {
            screen.act(&Action::NextSection, &mut bench.ui);
        }
        bench.pass(&mut screen);
        assert_eq!(screen.section(), Section::System);
        assert!(
            items(&screen)
                .iter()
                .any(|item| item.contains("GAMES-1: 0 games, 3.0 GB free"))
        );
        assert!(
            screen
                .lines
                .iter()
                .any(|line| line.value.starts_with("Version"))
        );
        screen.act(&Action::NextSection, &mut bench.ui);
        assert_eq!(screen.section(), Section::System, "stays at the last");
    }

    #[test]
    fn controllers_have_a_test_and_a_remap_per_kind_of_pad() {
        let pad = |id, name: &str| GamepadInfo {
            id: PadId(id),
            name: name.to_string(),
            vendor: 0x1c59,
            product: 0x0026,
        };
        let pads = [
            pad(1, "THEGamepad"),
            pad(2, "THEGamepad"),
            pad(3, "Other pad"),
        ];
        let mut bench = Bench::with_pads("settings-controllers", &pads);
        let mut screen = SettingsScreen::new(&mut bench.ui);
        for _ in 0..3 {
            screen.act(&Action::NextSection, &mut bench.ui);
        }
        assert_eq!(screen.section(), Section::Controllers);
        let remapped: Vec<&str> = screen
            .lines
            .iter()
            .filter(|line| matches!(line.kind, Kind::Row(Act::Remap(_))))
            .map(|line| line.value.as_str())
            .collect();
        assert_eq!(remapped, ["THEGamepad", "Other pad"]);
        screen.act(&Action::Right, &mut bench.ui);
        for item in ["Test controllers", "Remap buttons"] {
            let at = items(&screen).iter().position(|text| text == item).unwrap();
            screen.options.set_focus(&mut bench.ui, at);
            assert!(matches!(
                screen.act(&Action::Accept, &mut bench.ui),
                Transition::Push(_)
            ));
        }
    }

    #[test]
    fn back_leaves_the_options_then_the_screen() {
        let mut bench = Bench::new("settings-back");
        let mut screen = SettingsScreen::new(&mut bench.ui);
        screen.enter(&mut bench.ui);
        assert!(matches!(
            screen.act(&Action::Accept, &mut bench.ui),
            Transition::Stay
        ));
        assert_eq!(screen.side, Side::Options);
        // A list of values closes with Back first.
        let fit = screen.app.settings().screen.fit.value().get();
        screen.act(&Action::NextSection, &mut bench.ui);
        screen.act(&Action::NextSection, &mut bench.ui);
        screen.act(&Action::NextSection, &mut bench.ui);
        screen.act(&Action::NextSection, &mut bench.ui);
        assert_eq!(screen.section(), Section::Screen);
        let at = screen
            .lines
            .iter()
            .position(|line| line.text == "Screen fit")
            .unwrap();
        screen.options.set_focus(&mut bench.ui, at);
        screen.act(&Action::Accept, &mut bench.ui);
        assert_eq!(screen.options.depth(), 2);
        assert_eq!(screen.picks.len(), 6, "0 to 5 %");
        assert!(matches!(
            screen.act(&Action::Back, &mut bench.ui),
            Transition::Stay
        ));
        assert_eq!(screen.options.depth(), 1);
        assert_eq!(screen.app.settings().screen.fit.value().get(), fit);
        assert!(matches!(
            screen.act(&Action::Menu, &mut bench.ui),
            Transition::Stay
        ));
        assert!(matches!(
            screen.act(&Action::Back, &mut bench.ui),
            Transition::Stay
        ));
        assert_eq!(screen.side, Side::Sections);
        assert!(matches!(
            screen.act(&Action::Back, &mut bench.ui),
            Transition::Pop
        ));
    }

    #[test]
    fn the_log_shows_its_last_lines_and_scrolls() {
        let mut bench = Bench::new("settings-log");
        let lines: Vec<String> = (0..60).map(|n| format!("line {n}")).collect();
        bench.ui.set_log(move || lines.clone());
        let mut log = LogScreen::new(&mut bench.ui);
        assert_eq!(log.shown().last(), Some(&"line 59"));
        log.act(&Action::First, &mut bench.ui);
        assert_eq!(log.shown()[0], "line 0");
        log.act(&Action::Down, &mut bench.ui);
        assert_eq!(log.shown()[0], "line 1");
        log.act(&Action::PageDown, &mut bench.ui);
        log.act(&Action::PageDown, &mut bench.ui);
        assert_eq!(log.shown()[0], "line 35", "stops at the last page");
        assert!(matches!(
            log.act(&Action::Back, &mut bench.ui),
            Transition::Pop
        ));
        bench.ui.set_log(Vec::new);
        let empty = LogScreen::new(&mut bench.ui);
        assert_eq!(empty.shown()[0], "The log is empty");
    }

    #[test]
    fn motion_fit_and_sounds_apply_to_the_ui() {
        let mut bench = Bench::new("settings-apply");
        let settings = bench.app().settings().clone();
        settings.screen.motion.set(Motion::Reduced);
        settings.screen.fit.set(3);
        let key = |down| InputEvent::Key {
            key: Key::Down,
            down,
            repeat: false,
        };
        bench
            .probe
            .add_input([key(true), key(false), InputEvent::Quit]);
        bench.ui.run().unwrap();
        assert!(
            !bench.ui.animator().profile().moves(),
            "the reduced profile"
        );
        let root = bench.ui.scene().root();
        assert_eq!(bench.ui.scene().get(root).unwrap().scale, 0.97);
        assert!(!settings.screen.sounds.value().get(), "sounds are off");

        // Moving the focus makes no sound, also with sounds on.
        settings.screen.sounds.set(true);
        bench
            .probe
            .add_input([key(true), key(false), InputEvent::Quit]);
        bench.ui.run().unwrap();
        assert!(bench.probe.played().is_empty());
    }
}
