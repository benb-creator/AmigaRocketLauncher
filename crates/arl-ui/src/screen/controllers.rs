//! Settings › Controllers (`ux.md` 2.9): Test, a drawn pad whose buttons light up as they are pressed, and
//! Remap, which asks for each button of THEGAMEPAD in turn and saves the pad's new layout as an SDL mapping in
//! the user's mapping file. The launcher reads that file when it starts, and Amiberry before each game (the
//! controller files of `arl-emulator`).
//!
//! Screens get actions, not buttons: a button is known by the action it gives in the launcher (with "Confirm
//! with"), so directions come from the D-pad, the stick and the arrow keys alike.

use std::fs;
use std::io;
use std::iter;
use std::path::PathBuf;

use arl_core::ConfirmButton;
use arl_media::Colour;
use arl_media::text::{Fit, TextStyle};

use super::{Hint, Screen, Transition, canvas_width};
use crate::anim::{Animation, Target};
use crate::text::{Label, Stage};
use crate::texts::{Texts, Word};
use crate::widget::back::{BackButton, BackUse};
use crate::widget::button::{Button, Look, add_rect, set_position};
use crate::{Action, GamepadInfo, InputDevice, NodeId, NodeKind, Scene, Ui, theme};

/// A button of the drawn pad.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    Up,
    Down,
    Left,
    Right,
    A,
    B,
    X,
    Y,
    L,
    R,
    Home,
    Menu,
    /// LT and RT: only Xbox-style pads have them.
    Lt,
    Rt,
}

impl Part {
    pub(crate) const ALL: [Part; 14] = [
        Part::Up,
        Part::Down,
        Part::Left,
        Part::Right,
        Part::A,
        Part::B,
        Part::X,
        Part::Y,
        Part::L,
        Part::R,
        Part::Home,
        Part::Menu,
        Part::Lt,
        Part::Rt,
    ];
    /// The buttons a remap asks for, in order: those of THEGAMEPAD.
    const REMAPPED: [Part; 8] = [
        Part::A,
        Part::B,
        Part::X,
        Part::Y,
        Part::L,
        Part::R,
        Part::Home,
        Part::Menu,
    ];

    /// The button that gives `action` in the launcher.
    fn of(action: &Action, confirm: ConfirmButton) -> Option<Part> {
        let (accept, back) = match confirm {
            ConfirmButton::Bottom => (Part::A, Part::B),
            ConfirmButton::Right => (Part::B, Part::A),
        };
        Some(match action {
            Action::Up => Part::Up,
            Action::Down => Part::Down,
            Action::Left => Part::Left,
            Action::Right => Part::Right,
            Action::Accept => accept,
            Action::Back => back,
            Action::View => Part::X,
            Action::Search => Part::Y,
            Action::PreviousSection => Part::L,
            Action::NextSection => Part::R,
            Action::Home => Part::Home,
            Action::Menu => Part::Menu,
            Action::PageUp => Part::Lt,
            Action::PageDown => Part::Rt,
            _ => return None,
        })
    }

    fn is_direction(self) -> bool {
        matches!(self, Part::Up | Part::Down | Part::Left | Part::Right)
    }

    /// Its name on THEGAMEPAD, or on an Xbox-style pad.
    fn name(self, xbox: bool) -> &'static str {
        match (self, xbox) {
            (Part::Up, _) => "↑",
            (Part::Down, _) => "↓",
            (Part::Left, _) => "←",
            (Part::Right, _) => "→",
            (Part::A, _) => "A",
            (Part::B, _) => "B",
            (Part::X, _) => "X",
            (Part::Y, _) => "Y",
            (Part::L, false) => "L",
            (Part::L, true) => "LB",
            (Part::R, false) => "R",
            (Part::R, true) => "RB",
            (Part::Home, false) => "HOME",
            (Part::Home, true) => "Start",
            (Part::Menu, false) => "MENU",
            (Part::Menu, true) => "Back",
            (Part::Lt, _) => "LT",
            (Part::Rt, _) => "RT",
        }
    }

    /// SDL's name of the button in a mapping; HOME is Start and MENU is Back (`ux.md` 5).
    pub(crate) fn sdl(self) -> &'static str {
        match self {
            Part::Up => "dpup",
            Part::Down => "dpdown",
            Part::Left => "dpleft",
            Part::Right => "dpright",
            Part::A => "a",
            Part::B => "b",
            Part::X => "x",
            Part::Y => "y",
            Part::L => "leftshoulder",
            Part::R => "rightshoulder",
            Part::Home => "start",
            Part::Menu => "back",
            Part::Lt => "lefttrigger",
            Part::Rt => "righttrigger",
        }
    }

    /// Where it is drawn in the pad (x, y, width, height): THEGAMEPAD's layout with the triggers above the
    /// shoulders.
    fn area(self) -> [f32; 4] {
        const KEY: f32 = 72.0;
        let (pad_x, pad_y, face_x, face_y) = (150.0, 260.0, 660.0, 260.0);
        match self {
            Part::Up => [pad_x, pad_y - KEY, KEY, KEY],
            Part::Down => [pad_x, pad_y + KEY, KEY, KEY],
            Part::Left => [pad_x - KEY, pad_y, KEY, KEY],
            Part::Right => [pad_x + KEY, pad_y, KEY, KEY],
            Part::Y => [face_x, face_y - KEY, KEY, KEY],
            Part::A => [face_x, face_y + KEY, KEY, KEY],
            Part::X => [face_x - KEY, face_y, KEY, KEY],
            Part::B => [face_x + KEY, face_y, KEY, KEY],
            Part::L => [50.0, 80.0, 220.0, 48.0],
            Part::R => [570.0, 80.0, 220.0, 48.0],
            Part::Lt => [50.0, 16.0, 220.0, 48.0],
            Part::Rt => [570.0, 16.0, 220.0, 48.0],
            Part::Home => [320.0, 274.0, 112.0, 44.0],
            Part::Menu => [448.0, 274.0, 112.0, 44.0],
        }
    }
}

/// The pad as plates with the buttons' names; a plate's colour says whether its button was pressed, or
/// on the controls sheet whether the game uses it.
pub(crate) struct PadDrawing {
    root: NodeId,
    plates: Vec<(Part, NodeId, Label)>,
}

impl PadDrawing {
    pub(crate) const WIDTH: f32 = 840.0;
    const HEIGHT: f32 = 420.0;
    /// Not pressed yet, pressed before, pressed last or asked for.
    pub(crate) const NEW: Colour = theme::SURFACE_HI;
    const SEEN: Colour = theme::TEXT_FAINT;
    pub(crate) const LIT: Colour = theme::ACCENT;

    /// At (x, y) in `parent`; an Xbox-style pad has LT and RT and its own names.
    pub(crate) fn new(
        ui: &mut impl Stage,
        parent: NodeId,
        (x, y): (f32, f32),
        xbox: bool,
    ) -> PadDrawing {
        let scene = ui.scene();
        let root = scene.add(parent, NodeKind::Group);
        set_position(scene, root, x, y);
        add_rect(
            scene,
            root,
            theme::SURFACE,
            [0.0, 0.0, Self::WIDTH, Self::HEIGHT],
        );
        let plates = Part::ALL
            .into_iter()
            .filter(|part| xbox || !matches!(part, Part::Lt | Part::Rt))
            .map(|part| {
                let [x, y, width, height] = part.area();
                let scene = ui.scene();
                let plate = add_rect(scene, root, Self::NEW, [x, y, width, height]);
                let mut label = Label::new(scene, root, theme::BUTTON, Fit::default());
                label.set_text(ui, part.name(xbox), None);
                let (w, h) = label.size();
                let (x, y) = (x + (width - w) / 2.0, y + (height - h) / 2.0);
                set_position(ui.scene(), label.root(), x, y);
                (part, plate, label)
            })
            .collect();
        PadDrawing { root, plates }
    }

    pub(crate) fn root(&self) -> NodeId {
        self.root
    }

    pub(crate) fn set_colour(&mut self, scene: &mut Scene, part: Part, colour: Colour) {
        if let Some((_, plate, _)) = self.plates.iter().find(|(of, ..)| *of == part) {
            scene.node(*plate).set_colour(colour);
        }
    }

    /// The colour of a button's plate.
    #[cfg(test)]
    pub(crate) fn colour(&self, scene: &Scene, part: Part) -> Option<Colour> {
        let (_, plate, _) = self.plates.iter().find(|(of, ..)| *of == part)?;
        match scene.get(*plate)?.kind {
            NodeKind::Rect(colour) => Some(colour),
            _ => None,
        }
    }

    pub(crate) fn update(&mut self, ui: &mut impl Stage) {
        for (_, _, label) in &mut self.plates {
            label.update(ui);
        }
    }
}

/// A line of words at the left margin, as wide as the canvas allows.
fn add_label(ui: &mut Ui, parent: NodeId, style: TextStyle, y: f32) -> Label {
    let scene = ui.scene();
    let fit = Fit {
        width: canvas_width(scene) - 2.0 * theme::SAFE_X,
        ..Fit::default()
    };
    let mut label = Label::new(scene, parent, style, fit);
    label.set_colour(scene, theme::TEXT);
    set_position(ui.scene(), label.root(), theme::SAFE_X, y);
    label
}

/// The page's title in display style, after the Back button.
fn add_title(ui: &mut Ui, parent: NodeId, text: &str) -> (BackButton, Label) {
    let place = BackButton::beside_title(TITLE_Y, theme::DISPLAY_L);
    let back = BackButton::new(ui.scene(), parent, place);
    let mut title = add_label(ui, parent, theme::DISPLAY_L, TITLE_Y);
    title.set_text(ui, text, None);
    ui.scene().node(title.root()).x = BackButton::TITLE_X;
    (back, title)
}

/// The Back button of a page whose pad buttons are tested or remapped: only for the pointer.
fn act_on_back(back: &mut BackButton, action: &Action, ui: &mut Ui) -> Option<Transition> {
    if !matches!(action, Action::Point(..) | Action::Click) {
        back.set_focus(ui, false);
        return None;
    }
    match back.act(action, ui, false) {
        BackUse::Back => Some(Transition::Pop),
        BackUse::Used => Some(Transition::Stay),
        BackUse::Pass => None,
    }
}

/// A full-screen page with a plain background.
fn add_page(ui: &mut Ui) -> NodeId {
    let scene = ui.scene();
    let parent = scene.root();
    let root = scene.add(parent, NodeKind::Group);
    add_rect(
        scene,
        root,
        theme::BG,
        [0.0, 0.0, theme::MAX_WIDTH, theme::HEIGHT],
    );
    root
}

fn enter_page(root: NodeId, ui: &mut Ui) {
    ui.scene().node(root).opacity = 0.0;
    ui.animator()
        .animate(root, Target::Opacity(1.0), Animation::SearchIn);
}

fn leave_page(root: NodeId, ui: &mut Ui) {
    ui.animator()
        .animate(root, Target::Opacity(0.0), Animation::SwitchOut);
}

/// Where a screen's lines start: the title, the pads, the pad, the words below it.
const TITLE_Y: f32 = 96.0;
const PADS_Y: f32 = 176.0;
const PAD_Y: f32 = 250.0;
const TEXT_Y: f32 = PAD_Y + PadDrawing::HEIGHT + 36.0;

/// Settings › Controllers › Test: every button lights up when pressed, with what it does in the launcher.
/// B twice in a row closes it, as B itself is tested.
pub struct ControllersScreen {
    texts: Texts,
    confirm: ConfirmButton,
    root: NodeId,
    back: BackButton,
    title: Label,
    /// The connected pads.
    pads: Label,
    pad: PadDrawing,
    /// The button pressed last and what it does.
    last: Label,
    /// The chords in a game.
    notes: Label,
    lit: Option<Part>,
    /// B was pressed last: once more closes.
    closing: bool,
}

impl ControllersScreen {
    pub fn new(ui: &mut Ui) -> ControllersScreen {
        let texts = Texts::new(ui.texts().language());
        let confirm = ui.app().settings().controllers.confirm_with.value().get();
        let xbox = ui.input().device().get() == InputDevice::Xbox;
        let root = add_page(ui);
        let (back, title) = add_title(ui, root, texts.get(Word::TestControllers));
        let mut pads = add_label(ui, root, theme::BODY, PADS_Y);
        pads.set_colour(ui.scene(), theme::TEXT_DIM);
        let pad = PadDrawing::new(ui, root, (theme::SAFE_X, PAD_Y), xbox);
        let mut last = add_label(ui, root, theme::HEADING, TEXT_Y);
        last.set_text(ui, texts.get(Word::PressEachButton), None);
        let mut notes = add_label(ui, root, theme::BODY, TEXT_Y + 64.0);
        notes.set_colour(ui.scene(), theme::TEXT_DIM);
        let (home, menu, r) = match xbox {
            true => ("Start", "Back", "RB"),
            false => ("HOME", "MENU", "R"),
        };
        let lines = [
            texts.get(Word::InAGame).to_string(),
            texts.fill(Word::QuitHint, &[home, menu]),
            texts.fill(Word::NextDiskHint, &[home, r]),
            texts.fill(Word::QuitKeys, &["F11", "F12"]),
        ];
        notes.set_text(ui, &lines.join("\n"), None);
        let mut screen = ControllersScreen {
            texts,
            confirm,
            root,
            back,
            title,
            pads,
            pad,
            last,
            notes,
            lit: None,
            closing: false,
        };
        screen.show_pads(ui);
        screen
    }

    /// The connected pads by name; they change while the screen shows.
    fn show_pads(&mut self, ui: &mut Ui) {
        let names: Vec<String> = ui.gamepads().into_iter().map(|pad| pad.name).collect();
        let text = match names.is_empty() {
            true => self.texts.get(Word::NoController).to_string(),
            false => names.join(", "),
        };
        self.pads.set_text(ui, &text, None);
    }

    /// What the button of `action` does in the launcher.
    fn meaning(&self, action: &Action) -> &'static str {
        self.texts.get(match action {
            Action::Accept => Word::Select,
            Action::Back => Word::Back,
            Action::View => Word::ViewPanel,
            Action::Search => Word::Search,
            Action::PreviousSection | Action::NextSection => Word::PreviousNextSection,
            Action::Home => Word::BrowseBy,
            Action::Menu => Word::Menu,
            Action::PageUp | Action::PageDown => Word::ScreenUpDown,
            _ => Word::Move,
        })
    }
}

impl Screen for ControllersScreen {
    fn root(&self) -> NodeId {
        self.root
    }

    fn enter(&mut self, ui: &mut Ui) {
        enter_page(self.root, ui);
    }

    fn leave(&mut self, ui: &mut Ui) {
        leave_page(self.root, ui);
    }

    fn update(&mut self, ui: &mut Ui) {
        self.show_pads(ui);
        for label in [
            &mut self.title,
            &mut self.pads,
            &mut self.last,
            &mut self.notes,
        ] {
            label.update(ui);
        }
        self.pad.update(ui);
    }

    fn act(&mut self, action: &Action, ui: &mut Ui) -> Transition {
        if let Some(transition) = act_on_back(&mut self.back, action, ui) {
            return transition;
        }
        match action {
            Action::Back if self.closing => return Transition::Pop,
            Action::Fullscreen => return Transition::Pass,
            _ => {}
        }
        self.closing = *action == Action::Back;
        let Some(part) = Part::of(action, self.confirm) else {
            return Transition::Stay;
        };
        let xbox = ui.input().device().get() == InputDevice::Xbox;
        if let Some(lit) = self.lit.replace(part) {
            self.pad.set_colour(ui.scene(), lit, PadDrawing::SEEN);
        }
        self.pad.set_colour(ui.scene(), part, PadDrawing::LIT);
        let mut text = format!("{}: {}", part.name(xbox), self.meaning(action));
        if self.closing {
            text = format!(
                "{text} · {}",
                self.texts.fill(Word::PressAgainToClose, &[part.name(xbox)])
            );
        }
        self.last.set_text(ui, &text, None);
        Transition::Stay
    }

    fn hints(&self) -> Vec<Hint> {
        vec![Hint {
            action: Action::Back,
            label: self.texts.get(Word::TwiceToClose),
        }]
    }
}

/// ARL's gamepad mapping files: the bundled ones (SDL's database and the like, later lines winning), and the
/// user's file, whose lines win and which Remap writes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MappingFiles {
    pub bundled: Vec<PathBuf>,
    pub user: PathBuf,
}

impl MappingFiles {
    /// The pad's mappings for this platform: those of the user's file if it has any, else those of the last
    /// bundled file that has any.
    fn find(&self, pad: &GamepadInfo) -> Vec<PadMapping> {
        let platform = sdl_platform();
        iter::once(&self.user)
            .chain(self.bundled.iter().rev())
            .map(|file| {
                let text = fs::read(file).unwrap_or_default();
                String::from_utf8_lossy(&text)
                    .lines()
                    .filter_map(PadMapping::parse)
                    .filter(|mapping| mapping.is_of(pad, platform))
                    .collect::<Vec<_>>()
            })
            .find(|mappings| !mappings.is_empty())
            .unwrap_or_default()
    }

    /// Writes `mappings` to the user's file in place of earlier lines of the same pads.
    fn save(&self, mappings: &[PadMapping]) -> io::Result<()> {
        let old = match fs::read(&self.user) {
            Ok(text) => String::from_utf8_lossy(&text).into_owned(),
            Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
            Err(error) => return Err(error),
        };
        let replaced = |line: &str| {
            PadMapping::parse(line).is_some_and(|old| {
                mappings
                    .iter()
                    .any(|new| new.guid == old.guid && new.platform() == old.platform())
            })
        };
        let mut text: String = old
            .lines()
            .filter(|line| !replaced(line))
            .flat_map(|line| [line, "\n"])
            .collect();
        for mapping in mappings {
            text.push_str(&mapping.line());
            text.push('\n');
        }
        if let Some(folder) = self.user.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(&self.user, text)
    }
}

/// SDL's name of this platform in mapping lines.
fn sdl_platform() -> &'static str {
    match std::env::consts::OS {
        "linux" => "Linux",
        "windows" => "Windows",
        "macos" => "macOS",
        "android" => "Android",
        "ios" => "iOS",
        other => other,
    }
}

/// One SDL gamepad mapping: `GUID,name,element:binding,…,platform:…,`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct PadMapping {
    guid: String,
    name: String,
    fields: Vec<(String, String)>,
}

impl PadMapping {
    fn parse(line: &str) -> Option<PadMapping> {
        let line = line.trim();
        if line.starts_with('#') {
            return None;
        }
        let mut parts = line.split(',');
        let guid = parts.next()?.trim();
        let name = parts.next()?;
        if guid.len() != 32 || !guid.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let fields = parts
            .filter_map(|field| field.split_once(':'))
            .map(|(key, value)| (key.trim().to_string(), value.trim().to_string()))
            .collect();
        Some(PadMapping {
            guid: guid.to_ascii_lowercase(),
            name: name.to_string(),
            fields,
        })
    }

    fn field(&self, key: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(of, _)| of == key)
            .map(|(_, value)| value.as_str())
    }

    fn platform(&self) -> Option<&str> {
        self.field("platform")
    }

    /// The mapping SDL gives `pad` here: the same name, this platform or none, and the pad's USB vendor and
    /// product in the GUID (bytes 4–5 and 8–9, little-endian) where they are known.
    fn is_of(&self, pad: &GamepadInfo, platform: &str) -> bool {
        let hex = |id: u16| format!("{:02x}{:02x}", id & 0xff, id >> 8);
        self.name == pad.name
            // Older files name macOS "Mac OS X", as SDL2 did.
            && self.platform().is_none_or(|name| {
                name.eq_ignore_ascii_case(platform) || (name == "Mac OS X" && platform == "macOS")
            })
            && (pad.vendor == 0
                || (self.guid[8..12] == hex(pad.vendor) && self.guid[16..20] == hex(pad.product)))
    }

    /// Each button of `remap` (asked for, pressed) bound to what the pressed one was bound to.
    fn remapped(&self, remap: &[(Part, Part)]) -> PadMapping {
        let mut fields: Vec<(String, String)> = self
            .fields
            .iter()
            .filter(|(key, _)| !remap.iter().any(|(asked, _)| asked.sdl() == key))
            .cloned()
            .collect();
        let at = fields
            .iter()
            .position(|(key, _)| key == "platform")
            .unwrap_or(fields.len());
        let bound = remap.iter().filter_map(|(asked, pressed)| {
            let binding = self.field(pressed.sdl())?;
            Some((asked.sdl().to_string(), binding.to_string()))
        });
        fields.splice(at..at, bound);
        PadMapping {
            fields,
            ..self.clone()
        }
    }

    fn line(&self) -> String {
        let mut line = format!("{},{},", self.guid, self.name);
        for (key, value) in &self.fields {
            line.push_str(&format!("{key}:{value},"));
        }
        line
    }
}

/// Settings › Controllers › Remap buttons: asks for A, B, X, Y, L, R, HOME and MENU in turn and saves the
/// pad's new layout. Until it is saved the old layout counts, so at the end the D-pad chooses Save, Start
/// again or Cancel and any button confirms. Esc or the right mouse button cancels at any time.
pub struct RemapScreen {
    texts: Texts,
    confirm: ConfirmButton,
    files: MappingFiles,
    /// The pad's mappings found; none: it cannot be remapped here.
    mappings: Vec<PadMapping>,
    root: NodeId,
    back: BackButton,
    title: Label,
    prompt: Label,
    pad: PadDrawing,
    /// The button pressed for each of `Part::REMAPPED`, so far.
    pressed: Vec<Part>,
    choices: Vec<(Choice, Button)>,
    focus: usize,
}

/// What a button at the end of a remap does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Choice {
    Save,
    Again,
    Cancel,
    Close,
}

impl RemapScreen {
    /// Remaps `pad`, whose mappings are in `files`.
    pub fn new(ui: &mut Ui, pad: &GamepadInfo, files: MappingFiles) -> RemapScreen {
        let texts = Texts::new(ui.texts().language());
        let confirm = ui.app().settings().controllers.confirm_with.value().get();
        let mappings = files.find(pad);
        let root = add_page(ui);
        let (back, title) = add_title(ui, root, &texts.fill(Word::RemapPad, &[&pad.name]));
        let drawing = PadDrawing::new(ui, root, (theme::SAFE_X, PAD_Y), false);
        let prompt = add_label(ui, root, theme::HEADING, TEXT_Y);
        let mut screen = RemapScreen {
            texts,
            confirm,
            files,
            mappings,
            root,
            back,
            title,
            prompt,
            pad: drawing,
            pressed: Vec::new(),
            choices: Vec::new(),
            focus: 0,
        };
        match screen.mappings.is_empty() {
            true => screen.finish(ui, Word::NotRemappable, &[Choice::Close]),
            false => screen.ask(ui),
        }
        screen
    }

    /// Asks for the next button, or what to do with the new layout.
    fn ask(&mut self, ui: &mut Ui) {
        for (at, part) in Part::REMAPPED.into_iter().enumerate() {
            let colour = match at.cmp(&self.pressed.len()) {
                std::cmp::Ordering::Less => PadDrawing::SEEN,
                std::cmp::Ordering::Equal => PadDrawing::LIT,
                std::cmp::Ordering::Greater => PadDrawing::NEW,
            };
            self.pad.set_colour(ui.scene(), part, colour);
        }
        match Part::REMAPPED.get(self.pressed.len()) {
            Some(part) => {
                let text = self.texts.fill(Word::PressButtonFor, &[part.name(false)]);
                self.prompt.set_text(ui, &text, None);
            }
            None => self.finish(
                ui,
                Word::SaveLayout,
                &[Choice::Save, Choice::Again, Choice::Cancel],
            ),
        }
    }

    /// Shows `word` and the buttons of `choices`, the first one focused.
    fn finish(&mut self, ui: &mut Ui, word: Word, choices: &[Choice]) {
        self.prompt.set_text(ui, self.texts.get(word), None);
        for (_, button) in self.choices.drain(..) {
            ui.scene().remove(button.root());
        }
        let mut x = theme::SAFE_X;
        for &choice in choices {
            let word = match choice {
                Choice::Save => Word::Save,
                Choice::Again => Word::StartAgain,
                Choice::Cancel => Word::Cancel,
                Choice::Close => Word::Close,
            };
            let button = Button::new(ui, self.root, self.texts.get(word), Look::RAISED);
            set_position(ui.scene(), button.root(), x, TEXT_Y + 80.0);
            x += button.width() + theme::SPACE[2];
            self.choices.push((choice, button));
        }
        self.focus = 0;
        if let Some((_, button)) = self.choices.first_mut() {
            button.set_focus(ui, true);
        }
    }

    fn set_focus(&mut self, ui: &mut Ui, focus: usize) {
        if focus >= self.choices.len() || focus == self.focus {
            return;
        }
        self.choices[self.focus].1.set_focus(ui, false);
        self.choices[focus].1.set_focus(ui, true);
        self.focus = focus;
    }

    fn choose(&mut self, ui: &mut Ui) -> Transition {
        match self.choices.get(self.focus).map(|(choice, _)| *choice) {
            Some(Choice::Save) => {
                let remap: Vec<(Part, Part)> = Part::REMAPPED
                    .into_iter()
                    .zip(self.pressed.iter().copied())
                    .collect();
                let mappings: Vec<PadMapping> = self
                    .mappings
                    .iter()
                    .map(|mapping| mapping.remapped(&remap))
                    .collect();
                match self.files.save(&mappings) {
                    Ok(()) => self.finish(ui, Word::LayoutSaved, &[Choice::Close]),
                    Err(error) => {
                        log::warn!("{}: {error}", self.files.user.display());
                        self.finish(ui, Word::LayoutNotSaved, &[Choice::Close]);
                    }
                }
                Transition::Stay
            }
            Some(Choice::Again) => {
                self.pressed.clear();
                for (_, button) in self.choices.drain(..) {
                    ui.scene().remove(button.root());
                }
                self.ask(ui);
                Transition::Stay
            }
            Some(Choice::Cancel | Choice::Close) => Transition::Pop,
            None => Transition::Stay,
        }
    }
}

impl Screen for RemapScreen {
    fn root(&self) -> NodeId {
        self.root
    }

    fn enter(&mut self, ui: &mut Ui) {
        enter_page(self.root, ui);
    }

    fn leave(&mut self, ui: &mut Ui) {
        leave_page(self.root, ui);
    }

    fn update(&mut self, ui: &mut Ui) {
        self.title.update(ui);
        self.prompt.update(ui);
        self.pad.update(ui);
        for (_, button) in &mut self.choices {
            button.update(ui);
        }
    }

    fn act(&mut self, action: &Action, ui: &mut Ui) -> Transition {
        let pad = !matches!(
            ui.input().device().get(),
            InputDevice::Keyboard | InputDevice::Mouse
        );
        if let Some(transition) = act_on_back(&mut self.back, action, ui) {
            return transition;
        }
        match action {
            Action::Back if !pad => return Transition::Pop,
            Action::Fullscreen => return Transition::Pass,
            Action::Point(x, y) => {
                let at = (*x, *y);
                if let Some(focus) =
                    (self.choices.iter()).position(|(_, button)| button.contains(ui.scene(), at))
                {
                    self.set_focus(ui, focus);
                }
                return Transition::Stay;
            }
            Action::Click if !self.choices.is_empty() => return self.choose(ui),
            _ => {}
        }
        let Some(part) = Part::of(action, self.confirm) else {
            return Transition::Stay;
        };
        if !self.choices.is_empty() {
            return match part {
                Part::Left => {
                    self.set_focus(ui, self.focus.saturating_sub(1));
                    Transition::Stay
                }
                Part::Right => {
                    self.set_focus(ui, self.focus + 1);
                    Transition::Stay
                }
                Part::Up | Part::Down => Transition::Stay,
                _ => self.choose(ui),
            };
        }
        if part.is_direction() {
            return Transition::Stay;
        }
        match self.pressed.iter().position(|pressed| *pressed == part) {
            Some(used) => {
                let names = [part.name(false), Part::REMAPPED[used].name(false)];
                let text = self.texts.fill(Word::AlreadyUsedFor, &names);
                self.prompt.set_text(ui, &text, None);
            }
            None => {
                self.pressed.push(part);
                self.ask(ui);
            }
        }
        Transition::Stay
    }

    fn hints(&self) -> Vec<Hint> {
        match self.choices.is_empty() {
            true => Vec::new(),
            false => vec![Hint {
                action: Action::Accept,
                label: self.texts.get(Word::Choose),
            }],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::settings::tests::Bench;
    use crate::{InputEvent, PadButton, PadId};

    fn pad(name: &str) -> GamepadInfo {
        GamepadInfo {
            id: PadId(1),
            name: name.to_string(),
            vendor: 0x1c59,
            product: 0x0026,
        }
    }

    /// The pad was used last, as when its buttons are pressed.
    fn use_pad(bench: &mut Bench) {
        let pad = pad("THEGamepad");
        let events = [
            InputEvent::PadAdded(pad.clone()),
            InputEvent::PadButton {
                pad: pad.id,
                button: PadButton::DpadUp,
                down: true,
            },
            InputEvent::PadButton {
                pad: pad.id,
                button: PadButton::DpadUp,
                down: false,
            },
        ];
        bench
            .ui
            .input()
            .map(&events, std::time::Instant::now(), &mut Vec::new());
    }

    #[test]
    fn test_lights_the_pressed_button_and_b_twice_closes() {
        let mut bench = Bench::new("controllers-test");
        let mut screen = ControllersScreen::new(&mut bench.ui);
        screen.enter(&mut bench.ui);
        bench.pass(&mut screen);
        let lit = |screen: &ControllersScreen, bench: &mut Bench, part| {
            screen.pad.colour(bench.ui.scene(), part)
        };
        assert_eq!(
            lit(&screen, &mut bench, Part::A),
            Some(PadDrawing::NEW),
            "nothing pressed yet"
        );
        screen.act(&Action::Accept, &mut bench.ui);
        assert_eq!(lit(&screen, &mut bench, Part::A), Some(PadDrawing::LIT));
        assert!(screen.last.text().contains("Select"));
        screen.act(&Action::View, &mut bench.ui);
        assert_eq!(lit(&screen, &mut bench, Part::X), Some(PadDrawing::LIT));
        assert_eq!(lit(&screen, &mut bench, Part::A), Some(PadDrawing::SEEN));
        screen.act(&Action::Menu, &mut bench.ui);
        assert!(screen.last.text().starts_with("MENU"));
        assert!(screen.notes.text().contains("HOME + MENU"));

        // B lights up first; only a second B in a row closes.
        assert!(matches!(
            screen.act(&Action::Back, &mut bench.ui),
            Transition::Stay
        ));
        assert_eq!(lit(&screen, &mut bench, Part::B), Some(PadDrawing::LIT));
        screen.act(&Action::Up, &mut bench.ui);
        assert!(matches!(
            screen.act(&Action::Back, &mut bench.ui),
            Transition::Stay
        ));
        assert!(matches!(
            screen.act(&Action::Back, &mut bench.ui),
            Transition::Pop
        ));
    }

    #[test]
    fn confirm_with_the_right_button_swaps_a_and_b() {
        let mut bench = Bench::new("controllers-confirm");
        let settings = bench.ui.app().settings().clone();
        settings.controllers.confirm_with.set(ConfirmButton::Right);
        let mut screen = ControllersScreen::new(&mut bench.ui);
        screen.act(&Action::Accept, &mut bench.ui);
        assert_eq!(
            screen.pad.colour(bench.ui.scene(), Part::B),
            Some(PadDrawing::LIT)
        );
    }

    /// A database with THEGamepad of this platform, the same pad elsewhere and another pad.
    fn files(name: &str) -> (crate::texture::tests::Folder, MappingFiles) {
        let folder = crate::texture::tests::Folder::new(name);
        let platform = sdl_platform();
        let database = folder.0.join("gamecontrollerdb.txt");
        let text = format!(
            "# SDL\n\
             03000000591c00002600000010010000,THEGamepad,a:b2,b:b1,back:b6,leftshoulder:b4,leftx:a0,lefty:a1,rightshoulder:b5,start:b7,x:b3,y:b0,platform:{platform},\n\
             03000000591c00002600000000000000,THEGamepad,a:b9,b:b9,platform:Elsewhere,\n\
             030000005e0400008e02000010010000,Other pad,a:b0,b:b1,platform:{platform},\n"
        );
        fs::write(&database, text).unwrap();
        let user = folder.0.join("config/gamecontrollerdb.txt");
        let bundled = vec![database, folder.0.join("missing.txt")];
        (folder, MappingFiles { bundled, user })
    }

    #[test]
    fn mappings_of_a_pad_and_a_new_layout() {
        let (_folder, files) = files("controllers-mapping");
        let found = files.find(&pad("THEGamepad"));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].field("a"), Some("b2"));
        assert!(files.find(&pad("Unknown pad")).is_empty());
        let other_vendor = GamepadInfo {
            vendor: 0x045e,
            ..pad("THEGamepad")
        };
        assert!(files.find(&other_vendor).is_empty());

        // A and B swapped; the rest as it was.
        let mut remap: Vec<(Part, Part)> = Part::REMAPPED.into_iter().map(|p| (p, p)).collect();
        remap[0].1 = Part::B;
        remap[1].1 = Part::A;
        let swapped = found[0].remapped(&remap);
        assert_eq!(
            (swapped.field("a"), swapped.field("b")),
            (Some("b1"), Some("b2"))
        );
        assert_eq!(swapped.field("leftx"), Some("a0"));
        assert!(
            swapped
                .line()
                .ends_with(&format!("platform:{},", sdl_platform()))
        );
        files.save(std::slice::from_ref(&swapped)).unwrap();
        files.save(&[swapped]).unwrap();
        let user = fs::read_to_string(&files.user).unwrap();
        assert_eq!(user.lines().count(), 1, "a pad's line is replaced");
        // The user's file wins.
        assert_eq!(files.find(&pad("THEGamepad"))[0].field("a"), Some("b1"));
    }

    #[test]
    fn remap_asks_each_button_and_saves_the_layout() {
        let mut bench = Bench::new("controllers-remap");
        use_pad(&mut bench);
        let (_folder, files) = files("controllers-remap-files");
        let mut screen = RemapScreen::new(&mut bench.ui, &pad("THEGamepad"), files.clone());
        screen.enter(&mut bench.ui);
        assert!(screen.prompt.text().contains("for A"));
        // For A the button that is B now, for B the one that is A; directions do not count.
        screen.act(&Action::Back, &mut bench.ui);
        screen.act(&Action::Up, &mut bench.ui);
        assert!(screen.prompt.text().contains("for B"));
        screen.act(&Action::Back, &mut bench.ui);
        assert!(screen.prompt.text().contains("already"), "B is taken");
        for action in [
            Action::Accept,
            Action::View,
            Action::Search,
            Action::PreviousSection,
            Action::NextSection,
            Action::Home,
            Action::Menu,
        ] {
            screen.act(&action, &mut bench.ui);
        }
        assert_eq!(screen.choices.len(), 3, "Save, Start again, Cancel");
        assert!(!fs::exists(&files.user).unwrap(), "nothing saved yet");
        // Any button confirms the focused choice, Save.
        screen.act(&Action::Back, &mut bench.ui);
        let user = fs::read_to_string(&files.user).unwrap();
        assert!(user.contains("a:b1,") && user.contains("b:b2,"), "{user}");
        assert!(matches!(
            screen.act(&Action::Accept, &mut bench.ui),
            Transition::Pop
        ));
    }

    #[test]
    fn remap_starts_again_or_is_cancelled() {
        let mut bench = Bench::new("controllers-again");
        use_pad(&mut bench);
        let (_folder, files) = files("controllers-again-files");
        let mut screen = RemapScreen::new(&mut bench.ui, &pad("THEGamepad"), files.clone());
        for action in [
            Action::Accept,
            Action::Back,
            Action::View,
            Action::Search,
            Action::PreviousSection,
            Action::NextSection,
            Action::Home,
            Action::Menu,
        ] {
            screen.act(&action, &mut bench.ui);
        }
        screen.act(&Action::Right, &mut bench.ui);
        screen.act(&Action::Accept, &mut bench.ui);
        assert!(
            screen.choices.is_empty() && screen.pressed.is_empty(),
            "again"
        );
        assert!(screen.prompt.text().contains("for A"));

        // Esc cancels at any time; a pad's B is a button to remap.
        bench.ui.input().map(
            &[InputEvent::Key {
                key: crate::Key::Escape,
                down: true,
                repeat: false,
            }],
            std::time::Instant::now(),
            &mut Vec::new(),
        );
        assert!(matches!(
            screen.act(&Action::Back, &mut bench.ui),
            Transition::Pop
        ));
        assert!(!fs::exists(&files.user).unwrap());

        // A pad that is in no mapping file cannot be remapped.
        let mut unknown = RemapScreen::new(&mut bench.ui, &pad("Unknown pad"), files);
        assert_eq!(unknown.choices.len(), 1);
        assert!(matches!(
            unknown.act(&Action::Accept, &mut bench.ui),
            Transition::Pop
        ));
    }
}
