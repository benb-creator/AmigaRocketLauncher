//! `DetailsScreen`, the first view of a game's page (`ux.md` 2.5): cover, title, facts, chips,
//! description, the Play button and where the game is. Play checks the game and opens the launch
//! screen; the page comes back with the focus on Play, or with a dialog when the game did not start.

use std::cell::Cell;
use std::rc::Rc;

use arl_core::{Launch, LaunchCheck, LaunchOutcome, LaunchPhase};
use arl_media::text::Fit;
use arl_model::{
    AmigaModel, CdFormat, Chipset, ControlDevice, Details, DiskImage, Game, GenreId,
    KickstartVersion, Media, Players, SourceKind, WhdloadPacking,
};
use arl_observable::{List, Observable, Subscriptions};

use crate::anim::{Animation, Target, Timeline};
use crate::bind::Watch;
use crate::screen::launch::{LaunchScreen, Player};
use crate::screen::library::Captions;
use crate::screen::{Hint, Screen, Transition, canvas_width};
use crate::text::{CrossFade, Label, Picture};
use crate::texts::Word;
use crate::texture::{ImagePriority, ImageRequest};
use crate::widget::backdrop::Backdrop;
use crate::widget::button::{Button, Look, add_rect, set_area, set_position};
use crate::widget::download_button::DownloadButton;
use crate::widget::notice_view::NoticeView;
use crate::widget::rom_dialog::RomDialog;
use crate::widget::tile::Face;
use crate::{Action, NodeId, NodeKind, Recipe, Scene, ThumbSize, theme};

/// The name of an Amiga term as the UI writes it; the same in every language.
pub trait Named {
    fn name(self) -> &'static str;
}

impl Named for AmigaModel {
    fn name(self) -> &'static str {
        match self {
            AmigaModel::A500 => "A500",
            AmigaModel::A500Plus => "A500+",
            AmigaModel::A600 => "A600",
            AmigaModel::A1200 => "A1200",
            AmigaModel::A4000 => "A4000",
            AmigaModel::Cd32 => "CD32",
            AmigaModel::Cdtv => "CDTV",
        }
    }
}

impl Named for Chipset {
    fn name(self) -> &'static str {
        match self {
            Chipset::Ocs => "OCS",
            Chipset::Ecs => "ECS",
            Chipset::Aga => "AGA",
        }
    }
}

impl Named for KickstartVersion {
    fn name(self) -> &'static str {
        match self {
            KickstartVersion::V1_2 => "1.2",
            KickstartVersion::V1_3 => "1.3",
            KickstartVersion::V2_04 => "2.04",
            KickstartVersion::V2_05 => "2.05",
            KickstartVersion::V3_0 => "3.0",
            KickstartVersion::V3_1 => "3.1",
            KickstartVersion::V3_1_4 => "3.1.4",
            KickstartVersion::V3_2 => "3.2",
        }
    }
}

/// Where a node of `width` × `height`, scaled about its centre, lies over `area` (x, y, width,
/// height): x, y and scale. The cover flies between a tile, the details page and the launch screen.
pub(crate) fn placed_over(area: [f32; 4], width: f32, height: f32) -> (f32, f32, f32) {
    let [x, y, area_width, area_height] = area;
    (
        x + (area_width - width) / 2.0,
        y + (area_height - height) / 2.0,
        area_width / width,
    )
}

/// Where a node lies on the canvas with its own scale about its origin: x, y, width, height. The
/// groups above it only move it (a tile in the grid, for the cover to fly from).
pub(crate) fn canvas_area(scene: &Scene, node: NodeId) -> [f32; 4] {
    let Some(own) = scene.get(node) else {
        return [0.0; 4];
    };
    let (mut x, mut y) = (own.x, own.y);
    let mut above = own.parent().filter(|&parent| parent != scene.root());
    while let Some(group) = above.and_then(|parent| scene.get(parent)) {
        (x, y) = (x + group.x, y + group.y);
        above = group.parent().filter(|&parent| parent != scene.root());
    }
    let (width, height) = (own.width * own.scale, own.height * own.scale);
    [
        x + (own.width - width) * own.origin.0,
        y + (own.height - height) * own.origin.1,
        width,
        height,
    ]
}

/// The page of one game.
pub struct DetailsScreen {
    game: Rc<Game>,
    details: Rc<Details>,
    /// Where the game's tile is on the canvas; the cover flies from there and back.
    tile: Option<[f32; 4]>,
    nodes: Option<Nodes>,
    /// Marked when the game, its details or the sources change.
    watch: Option<Watch>,
    subscriptions: Subscriptions,
    /// The launch started from this page, until the page shows again.
    launch: Option<Rc<Launch>>,
    /// How the last launch ended; the page opens its dialog by itself.
    ended: Option<LaunchOutcome>,
    /// Set by "Try again" in a dialog: the page starts the game again.
    again: Rc<Cell<bool>>,
    /// The last pointer position, in canvas units.
    pointer: (f32, f32),
    /// The hint words for Accept and Back.
    words: (&'static str, &'static str),
}

/// The nodes, made when the page first enters.
struct Nodes {
    root: NodeId,
    backdrop: Backdrop,
    cover: Picture,
    /// The cover as asked for; the launch screen asks for the same.
    request: ImageRequest,
    /// Everything but cover and backdrop: it fades in and out as one.
    page: NodeId,
    title: Label,
    facts: Label,
    chips: NodeId,
    /// The words of the chips shown, and their labels.
    chip_words: Vec<String>,
    chip_labels: Vec<Label>,
    description: Label,
    play: Button,
    source: Label,
    /// In place of Play and the source line while an online game is not on a drive here.
    download: Option<DownloadButton>,
}

impl DetailsScreen {
    /// The cover: left, top, width, height.
    pub const COVER: [f32; 4] = [96.0, 132.0, 336.0, 420.0];
    /// The column of title, facts, chips and description; the screen of screenshots is right of it.
    const TEXT_X: f32 = 480.0;
    const TEXT_WIDTH: f32 = 656.0;
    const ACTIONS_Y: f32 = 588.0;
    const SOURCE_Y: f32 = 676.0;
    const CHIP_HEIGHT: f32 = 44.0;
    /// The page rises this far as it fades in.
    const RISE: f32 = 24.0;

    /// The page of `game`, with what `details` holds.
    pub fn new(game: Rc<Game>, details: Rc<Details>) -> DetailsScreen {
        DetailsScreen {
            game,
            details,
            tile: None,
            nodes: None,
            watch: None,
            subscriptions: Subscriptions::default(),
            launch: None,
            ended: None,
            again: Rc::default(),
            pointer: (-1.0, -1.0),
            words: ("", ""),
        }
    }

    /// The cover flies from the game's tile at `area` (x, y, width, height on the canvas) and back.
    pub fn from_tile(mut self, area: [f32; 4]) -> DetailsScreen {
        self.tile = Some(area);
        self
    }

    pub fn game(&self) -> &Rc<Game> {
        &self.game
    }

    /// Makes the nodes, shows the game and plays the way in: the cover from its tile, the rest fading
    /// in from a little below (`ux.md` 4, row 11).
    fn build<U: Player>(&mut self, ui: &mut U) {
        let frames = ui.frames().clone();
        let watch = Watch::new(&frames);
        self.subscriptions.add(watch.on(self.game.changed()));
        self.subscriptions.add(watch.on(self.details.changed()));
        self.subscriptions
            .add(watch.on(ui.app().library().sources().changed()));
        let texts = ui.texts();
        self.words = (texts.get(Word::Play), texts.get(Word::Back));
        let Face::Cover(source) = Face::game(&self.game) else {
            unreachable!("the face of a game is a cover")
        };
        // Details shows the cover a size larger than the grid (`ux.md` 1.4).
        let thumb = match ui.budget().thumb {
            ThumbSize::S160 => ThumbSize::S240,
            ThumbSize::S240 | ThumbSize::S480 => ThumbSize::S480,
        };
        let request = ImageRequest {
            source: source.clone(),
            recipe: Recipe::Thumb(thumb),
            priority: ImagePriority::Visible,
        };

        let scene = ui.scene();
        let width = canvas_width(scene);
        let parent = scene.root();
        let root = scene.add(parent, NodeKind::Group);
        set_area(scene, root, [0.0, 0.0, width, theme::HEIGHT]);
        let mut backdrop = Backdrop::new(scene, root, width, &frames);
        let [x, y, cover_width, cover_height] = Self::COVER;
        let mut cover = Picture::new(scene, root, cover_width, cover_height);
        set_position(scene, cover.root(), x, y);
        let page = scene.add(root, NodeKind::Group);
        let column = |lines| Fit {
            width: Self::TEXT_WIDTH,
            lines,
            ..Fit::default()
        };
        let title = Label::new(
            scene,
            page,
            theme::DISPLAY_XL,
            Fit {
                shrink: vec![theme::DISPLAY_XL_SHRUNK],
                ..column(2)
            },
        );
        let mut facts = Label::new(scene, page, theme::LABEL, column(1));
        facts.set_colour(scene, theme::TEXT_DIM);
        let chips = scene.add(page, NodeKind::Group);
        let description = Label::new(scene, page, theme::BODY, column(4));
        let line = Fit {
            width: width - 2.0 * theme::SAFE_X,
            lines: 1,
            ..Fit::default()
        };
        let mut source_line = Label::new(scene, page, theme::META, line);
        source_line.set_colour(scene, theme::TEXT_DIM);
        set_position(scene, source_line.root(), theme::SAFE_X, Self::SOURCE_Y);
        let look = Look {
            min_width: 240.0,
            ..Look::RAISED
        };
        let mut play = Button::new(ui, page, self.words.0, look);
        set_position(ui.scene(), play.root(), theme::SAFE_X, Self::ACTIONS_Y);
        play.set_focus(ui, true);
        let download = DownloadButton::copy_of(&self.game).map(|_| {
            let note = Self::SOURCE_Y - Self::ACTIONS_Y;
            let line = width - 2.0 * theme::SAFE_X;
            let mut button = DownloadButton::new(ui, page, &self.game, note, line);
            set_position(ui.scene(), button.root(), theme::SAFE_X, Self::ACTIONS_Y);
            button.set_focus(ui, true);
            button
        });
        cover.show(
            ui,
            request.clone(),
            Some(CrossFade::arriving(Animation::CoverArrives)),
        );
        backdrop.show(ui, source);

        let moving = cover.root();
        let scene = ui.scene();
        let node = scene.node(page);
        (node.opacity, node.y) = (0.0, Self::RISE);
        let mut way_in = Timeline::new()
            .tween(page, Target::Opacity(1.0), Animation::DetailsTextIn)
            .tween(page, Target::Y(0.0), Animation::DetailsTextIn);
        way_in = match self.tile {
            Some(tile) => {
                let node = scene.node(moving);
                (node.x, node.y, node.scale) = placed_over(tile, cover_width, cover_height);
                way_in
                    .tween(moving, Target::X(x), Animation::DetailsCover)
                    .tween(moving, Target::Y(y), Animation::DetailsCover)
                    .tween(moving, Target::Scale(1.0), Animation::DetailsCover)
            }
            None => {
                scene.node(moving).opacity = 0.0;
                way_in.tween(moving, Target::Opacity(1.0), Animation::DetailsTextIn)
            }
        };
        ui.animator().play(way_in);
        self.watch = Some(watch);
        self.nodes = Some(Nodes {
            root,
            backdrop,
            cover,
            request,
            page,
            title,
            facts,
            chips,
            chip_words: Vec::new(),
            chip_labels: Vec::new(),
            description,
            play,
            source: source_line,
            download,
        });
        self.refresh(ui);
    }

    /// Shows the game as it is now: title, facts, chips, description and where it is, the column laid
    /// out from the top.
    fn refresh<U: Player>(&mut self, ui: &mut U) {
        const BELOW_TITLE: f32 = 10.0;
        const BELOW_FACTS: f32 = 16.0;
        const BELOW_CHIPS: f32 = 36.0;
        const ABOVE_ACTIONS: f32 = 36.0;
        const CHIP_PADDING: f32 = 24.0;
        const CHIP_GAP: f32 = 12.0;
        let game = &self.game;
        let variant = game.chosen();
        let texts = ui.texts();

        // "Platform › Jump and run": the names of the genre and of the genres above it.
        let genre = game.genre().map(|genre| {
            let captions = Captions::new(texts.language(), ui.app().library().sources());
            let parts: Vec<String> = genre
                .0
                .match_indices('/')
                .map(|(end, _)| &genre.0[..end])
                .chain([&*genre.0])
                .map(|id| captions.genre(&GenreId(id.into())))
                .collect();
            parts.join(" › ")
        });
        let facts: Vec<String> = [
            game.year().map(|year| year.0.to_string()),
            game.publisher().map(|publisher| publisher.to_string()),
            genre,
        ]
        .into_iter()
        .flatten()
        .collect();
        let facts = facts.join(" · ");

        let mut chips = Vec::new();
        if let Some(variant) = &variant {
            let machine = variant.settings().machine();
            chips.push(format!(
                "{} · {}",
                machine.model.name(),
                machine.chipset.name()
            ));
        }
        if let Some(players) = game.players() {
            chips.push(
                texts
                    .get(match players {
                        Players::One => Word::OnePlayer,
                        Players::TwoTogether => Word::TwoPlayersTogether,
                        Players::TwoInTurns => Word::TwoPlayersInTurns,
                        Players::ThreeOrMore => Word::ThreeOrMorePlayers,
                    })
                    .to_owned(),
            );
        }
        if let Some(variant) = &variant {
            chips.push(match variant.media() {
                Media::Floppies(set) if set.disks.len() == 1 => texts.get(Word::OneDisk).to_owned(),
                Media::Floppies(set) => texts.fill(Word::Disks, &[&set.disks.len().to_string()]),
                Media::Whdload(_) => texts.get(Word::Whdload).to_owned(),
                Media::Cd(_) => texts.get(Word::Cd).to_owned(),
                Media::HardFile(_) => texts.get(Word::HardDrive).to_owned(),
            });
        }
        let controls: Vec<&str> = game
            .controls()
            .iter()
            .map(|control| {
                texts.get(match control {
                    ControlDevice::Joystick => Word::Joystick,
                    ControlDevice::Mouse => Word::Mouse,
                    ControlDevice::Keyboard => Word::Keyboard,
                    ControlDevice::Cd32Pad => Word::Cd32Pad,
                    ControlDevice::LightGun => Word::LightGun,
                })
            })
            .collect();
        if !controls.is_empty() {
            chips.push(controls.join(" · "));
        }

        // "USB · GAMES-1 › Games/Nebula Run · 3 floppy disks (ADF)".
        let source = variant.as_ref().map_or_else(String::new, |variant| {
            let sources = ui.app().library().sources().snapshot();
            let place = sources
                .iter()
                .find(|source| source.id() == variant.source())
                .map(|source| match source.kind() {
                    SourceKind::Device => texts.get(Word::ThisDevice).to_owned(),
                    SourceKind::Stick => format!("{} · {}", texts.get(Word::Usb), source.name()),
                    SourceKind::Online => source.name().to_string(),
                });
            let folder = Some(variant.folder().as_str())
                .filter(|folder| !folder.is_empty())
                .map(str::to_owned);
            let media = match variant.media() {
                Media::Floppies(set) => {
                    let image = set.disks.first().map_or("ADF", |disk| match disk.image {
                        DiskImage::Adf => "ADF",
                        DiskImage::ExtendedAdf => "extended ADF",
                        DiskImage::Adz => "ADZ",
                        DiskImage::Dms => "DMS",
                        DiskImage::Ipf => "IPF",
                        DiskImage::Scp => "SCP",
                        DiskImage::Fdi => "FDI",
                    });
                    match set.disks.len() {
                        1 => texts.fill(Word::OneFloppy, &[image]),
                        count => texts.fill(Word::Floppies, &[&count.to_string(), image]),
                    }
                }
                Media::Whdload(package) => match package.packed {
                    WhdloadPacking::Lha => texts.fill(Word::WhdloadArchive, &["LHA"]),
                    WhdloadPacking::Lzx => texts.fill(Word::WhdloadArchive, &["LZX"]),
                    WhdloadPacking::Folder => texts.get(Word::WhdloadFolder).to_owned(),
                },
                Media::Cd(cd) => texts.fill(
                    Word::CdImage,
                    &[match cd.image {
                        CdFormat::Cue => "CUE",
                        CdFormat::Iso => "ISO",
                        CdFormat::Chd => "CHD",
                    }],
                ),
                Media::HardFile(_) => texts.get(Word::HardFile).to_owned(),
            };
            let line: Vec<String> = [place, folder].into_iter().flatten().collect();
            [line.join(" › "), media]
                .into_iter()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" · ")
        });
        let description = self
            .details
            .description()
            .map(|text| text.value.text)
            .unwrap_or_default();
        let title = game.title();

        let Some(nodes) = &mut self.nodes else {
            return;
        };
        nodes.title.set_text(ui, &title, None);
        nodes.facts.set_text(ui, &facts, None);
        nodes.source.set_text(ui, &source, None);
        if chips != nodes.chip_words {
            let scene = ui.scene();
            for child in scene
                .get(nodes.chips)
                .map(|group| group.children().to_vec())
                .unwrap_or_default()
            {
                scene.remove(child);
            }
            nodes.chip_labels.clear();
            let mut x = 0.0;
            for words in &chips {
                let scene = ui.scene();
                let plate = add_rect(scene, nodes.chips, theme::SURFACE_HI, [0.0; 4]);
                let mut label = Label::new(scene, nodes.chips, theme::META, Fit::default());
                label.set_text(ui, words, None);
                let width = label.size().0 + 2.0 * CHIP_PADDING;
                let scene = ui.scene();
                set_area(scene, plate, [x, 0.0, width, Self::CHIP_HEIGHT]);
                let top = (Self::CHIP_HEIGHT - theme::META.line) / 2.0;
                set_position(scene, label.root(), x + CHIP_PADDING, top);
                x += width + CHIP_GAP;
                nodes.chip_labels.push(label);
            }
            nodes.chip_words = chips;
        }
        // The title starts at the top of the cover.
        let mut y = Self::COVER[1];
        set_position(ui.scene(), nodes.title.root(), Self::TEXT_X, y);
        y += nodes.title.size().1 + BELOW_TITLE;
        if !facts.is_empty() {
            set_position(ui.scene(), nodes.facts.root(), Self::TEXT_X, y);
            y += nodes.facts.size().1 + BELOW_FACTS;
        }
        set_position(ui.scene(), nodes.chips, Self::TEXT_X, y);
        if !nodes.chip_words.is_empty() {
            y += Self::CHIP_HEIGHT + BELOW_CHIPS;
        }
        // As many lines as fit above the buttons, at most four.
        let lines = ((Self::ACTIONS_Y - ABOVE_ACTIONS - y) / theme::BODY.line)
            .floor()
            .clamp(1.0, 4.0) as usize;
        nodes.description.set_fit(
            ui,
            Fit {
                width: Self::TEXT_WIDTH,
                lines,
                ..Fit::default()
            },
        );
        nodes.description.set_text(ui, &description, None);
        set_position(ui.scene(), nodes.description.root(), Self::TEXT_X, y);
    }

    /// Checks the game and starts it: a dialog when it cannot start, else the launch screen.
    fn play<U: Player + 'static>(&mut self, ui: &mut U) -> Transition<U> {
        let Some(nodes) = &self.nodes else {
            return Transition::Stay;
        };
        nodes.play.press(ui);
        let request = nodes.request.clone();
        let app = ui.app().clone();
        let launcher = app.launcher();
        let texts = ui.texts();
        match launcher.check(&self.game) {
            LaunchCheck::Ok => {}
            LaunchCheck::RomMissing { needed, found } => {
                let model = self.game.chosen().map_or(AmigaModel::A500, |variant| {
                    variant.settings().machine().model
                });
                let dialog = RomDialog::new(texts, model, &needed, &found).dialog(texts, &app);
                return Transition::Open(Box::new(dialog));
            }
            check => {
                return NoticeView::check_dialog(texts, &self.game, &check)
                    .map_or(Transition::Stay, |dialog| {
                        Transition::Open(Box::new(dialog))
                    });
            }
        }
        let launch = launcher.play(&self.game);
        if let LaunchPhase::Ended(outcome) = launch.phase().get() {
            return NoticeView::launch_dialog(texts, &self.game, &outcome, &self.again)
                .map_or(Transition::Stay, |dialog| {
                    Transition::Open(Box::new(dialog))
                });
        }
        self.launch = Some(launch.clone());
        Transition::Push(Box::new(LaunchScreen::new(launch, request, Self::COVER)))
    }
}

impl<U: Player + 'static> Screen<U> for DetailsScreen {
    fn root(&self) -> NodeId {
        self.nodes
            .as_ref()
            .map_or_else(NodeId::default, |nodes| nodes.root)
    }

    /// The first time the page builds itself and comes in; back from the launch screen the cover
    /// returns to its place, the focus is on Play, and how the game ended is kept for `next`.
    fn enter(&mut self, ui: &mut U) {
        let Some(nodes) = &mut self.nodes else {
            self.build(ui);
            return;
        };
        ui.scene().node(nodes.cover.root()).visible = true;
        nodes.play.set_focus(ui, true);
        if let Some(launch) = self.launch.take()
            && let LaunchPhase::Ended(outcome) = launch.phase().get()
        {
            self.ended = Some(outcome);
        }
    }

    /// Covered by the launch screen, the page hides its cover, which the launch screen takes over.
    /// Closing, the words fade and the cover flies back to its tile (`ux.md` 4, row 11).
    fn leave(&mut self, ui: &mut U) {
        let Some(nodes) = &self.nodes else {
            return;
        };
        let cover = nodes.cover.root();
        if self.launch.is_some() {
            ui.scene().node(cover).visible = false;
            return;
        }
        let mut way_out = Timeline::new()
            .tween(nodes.page, Target::Opacity(0.0), Animation::DetailsTextOut)
            .tween(
                nodes.backdrop.root(),
                Target::Opacity(0.0),
                Animation::DetailsTextOut,
            );
        way_out = match self.tile {
            Some(tile) => {
                let [_, _, width, height] = Self::COVER;
                let (x, y, scale) = placed_over(tile, width, height);
                way_out
                    .tween(cover, Target::X(x), Animation::DetailsCoverBack)
                    .tween(cover, Target::Y(y), Animation::DetailsCoverBack)
                    .tween(cover, Target::Scale(scale), Animation::DetailsCoverBack)
            }
            None => way_out.tween(cover, Target::Opacity(0.0), Animation::DetailsTextOut),
        };
        ui.animator().play(way_out);
    }

    fn update(&mut self, ui: &mut U) {
        if self.watch.as_ref().is_some_and(Watch::take) {
            self.refresh(ui);
        }
        let Some(nodes) = &mut self.nodes else {
            return;
        };
        nodes.backdrop.update(ui);
        nodes.cover.update(ui);
        for label in [
            &mut nodes.title,
            &mut nodes.facts,
            &mut nodes.description,
            &mut nodes.source,
        ]
        .into_iter()
        .chain(&mut nodes.chip_labels)
        {
            label.update(ui);
        }
        nodes.play.update(ui);
        if let Some(download) = &mut nodes.download {
            download.update(ui);
            let local = !download.is_shown();
            let scene = ui.scene();
            for node in [nodes.play.root(), nodes.source.root()] {
                if scene.get(node).is_some_and(|node| node.visible != local) {
                    scene.node(node).visible = local;
                }
            }
        }
    }

    /// Accept, or a click on it, presses Play; Back returns to the grid. The rest goes on to the
    /// navigator.
    fn act(&mut self, action: &Action, ui: &mut U) -> Transition<U> {
        let nodes = self.nodes.as_mut();
        if let Some(download) = nodes.and_then(|nodes| nodes.download.as_mut())
            && download.is_shown()
            && let transition @ (Transition::Stay | Transition::Open(_)) = download.act(action, ui)
        {
            return transition;
        }
        match action {
            Action::Accept => self.play(ui),
            Action::Back => Transition::Pop,
            Action::Point(x, y) => {
                self.pointer = (*x, *y);
                Transition::Stay
            }
            Action::Click => {
                let pointer = self.pointer;
                let on_play = self
                    .nodes
                    .as_ref()
                    .is_some_and(|nodes| nodes.play.contains(ui.scene(), pointer));
                if on_play {
                    self.play(ui)
                } else {
                    Transition::Stay
                }
            }
            // Play is the only button so far.
            Action::Up | Action::Down | Action::Left | Action::Right => Transition::Stay,
            _ => Transition::Pass,
        }
    }

    fn hints(&self) -> Vec<Hint> {
        let (play, back) = self.words;
        vec![
            Hint {
                action: Action::Accept,
                label: play,
            },
            Hint {
                action: Action::Back,
                label: back,
            },
        ]
    }

    /// "Try again" starts the game again; after a launch that did not start, its dialog opens.
    fn next(&mut self, ui: &mut U) -> Transition<U> {
        // A download that ended while the page showed it starts the game (`ux.md` 2.6, step 2).
        let download = self
            .nodes
            .as_mut()
            .and_then(|nodes| nodes.download.as_mut());
        if self.again.replace(false) || download.is_some_and(DownloadButton::take_finished) {
            return self.play(ui);
        }
        match self.ended.take() {
            Some(outcome) => {
                NoticeView::launch_dialog(ui.texts(), &self.game, &outcome, &self.again)
                    .map_or(Transition::Stay, |dialog| {
                        Transition::Open(Box::new(dialog))
                    })
            }
            None => Transition::Stay,
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::RefCell;
    use std::fs;
    use std::mem;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use arl_core::{App, Environment, StartFailure, Startup};
    use arl_model::{
        Cover, Disk, FileRef, FloppySet, GameId, GameKey, GameRow, Hashes, Kickstart, KickstartRom,
        Kind, MatchState, MetadataState, ParsedName, RelPath, RomIdentity, RomRole, Source,
        SourceId, StickId, Timestamp, TitleKey, VariantId, VariantRow, Year,
    };

    use super::*;
    use crate::anim::Animator;
    use crate::bind::Frames;
    use crate::screen::tests::TestHost;
    use crate::screen::{Host, Navigator};
    use crate::text::Stage;
    use crate::texts::Texts;
    use crate::texture::{Budget, TextureCache};
    use crate::{DeviceClass, HeadlessDisplay, InputMapper, Scene};

    const STICK: StickId = StickId([7; 16]);

    /// The UI of the tests: a stage on a headless display, an app over a test home with one stick,
    /// and a hand-over that waits for the game while the display is released.
    pub(crate) struct TestPlayer {
        pub(crate) host: TestHost,
        pub(crate) app: Rc<App>,
        input: InputMapper,
        home: PathBuf,
        /// The time of the loop; each pass adds 50 ms.
        pub(crate) now: Instant,
        /// For each hand-over: the time of the loop, and whether the display showed while the game ran.
        pub(crate) handed: Vec<(Instant, bool)>,
        next_id: u32,
    }

    impl TestPlayer {
        pub(crate) fn new(name: &str) -> TestPlayer {
            let home = std::env::temp_dir().join(format!("arl-ui-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&home);
            let app = App::new(Environment::for_tests(&home));
            let player = TestPlayer {
                host: TestHost::new(name),
                app,
                input: InputMapper::new(),
                home,
                now: Instant::now(),
                handed: Vec::new(),
                next_id: 1,
            };
            let app = player.app.clone();
            player.pump_until(|| app.startup().get() == Startup::Ready);
            let stick = player.stick();
            fs::create_dir_all(&stick).unwrap();
            let source = Source::new(
                SourceId::Stick(STICK),
                SourceKind::Stick,
                "GAMES-1".into(),
                Some(stick.as_path().into()),
                None,
            );
            source.set_writable(true);
            app.library().sources().push(source);
            // The stick's ROM search would take back a ROM that a test adds before it ends.
            player.pump_until(|| !app.roms().scanning().get());
            player
        }

        fn stick(&self) -> PathBuf {
            self.home.join("stick")
        }

        /// Kickstart 1.3 for the A500, as if found on the stick.
        pub(crate) fn add_rom(&self) {
            let path = self.stick().join("Kickstarts/kick34005.A500");
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, b"rom").unwrap();
            self.app.roms().set().list().push(Rc::new(KickstartRom {
                identity: RomIdentity {
                    kickstart: Kickstart {
                        version: KickstartVersion::V1_3,
                        revision: (34, 5),
                    },
                    models: vec![AmigaModel::A500],
                    role: RomRole::Kickstart,
                    crc32: 0,
                    sha1: [0; 20],
                },
                source: SourceId::Stick(STICK),
                path: path.into(),
                encoded: false,
                from_thea1200: false,
            }));
        }

        /// A floppy game on the stick; `inner`: the members its disk lies in.
        pub(crate) fn add_game(&mut self, title: &str, path: &str, inner: &[&str]) -> Rc<Game> {
            let file = self.stick().join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(&file, b"not really a disk").unwrap();
            let id = self.next_id;
            self.next_id += 1;
            let disk = Disk {
                file: FileRef {
                    source: SourceId::Stick(STICK),
                    path: RelPath::new(path),
                    inner: inner.iter().map(|member| member.to_string()).collect(),
                    size: 17,
                    mtime: Timestamp(1_700_000_000),
                },
                image: DiskImage::Adf,
                index: 0,
                label: None,
                volume_name: None,
                bootable: true,
                hashes: Hashes::default(),
            };
            let game = GameRow {
                id: GameId(id),
                key: GameKey::Title {
                    key: TitleKey::of(title),
                    year: None,
                    kind: Kind::Game,
                },
                title: title.into(),
                sort_title: title.into(),
                kind: Kind::Game,
                year: Some(Year(1991)),
                genre: None,
                genres: Arc::new([]),
                publisher: Some("Orbit Works".into()),
                developer: None,
                players: Some(Players::TwoTogether),
                models: Arc::new([]),
                controls: Arc::new([ControlDevice::Joystick]),
                languages: Arc::new([]),
                formats: Arc::new([]),
                rating: None,
                has_manual: false,
                cover: Cover::default(),
                favourite: false,
                last_played: None,
                play_count: 0,
                added: Timestamp(0),
                metadata_state: MetadataState::default(),
                match_state: MatchState::default(),
                chosen: None,
            };
            let variant = VariantRow {
                id: VariantId(id),
                source: SourceId::Stick(STICK),
                folder: RelPath::new(Path::new(path).parent().unwrap().to_str().unwrap()),
                media: Media::Floppies(FloppySet {
                    disks: vec![disk],
                    save_disks: Vec::new(),
                    total: None,
                }),
                name: ParsedName::default(),
                languages: Arc::new([]),
                licence: None,
                hashes_known: false,
                embedded_ids: Vec::new(),
                settings: Vec::new(),
            };
            self.app.library().add(variant, game).0
        }

        /// Applies worker results until `done`; fails after ten seconds.
        fn pump_until(&self, done: impl Fn() -> bool) {
            let deadline = Instant::now() + Duration::from_secs(10);
            while !done() {
                assert!(Instant::now() < deadline, "timed out");
                self.app.wait(Some(Duration::from_millis(5)));
                self.app.pump(Duration::from_secs(1));
            }
        }

        /// Runs passes of the loop until `done`: worker results, the navigator, 50 ms of animation,
        /// images and texts. Fails after 400 passes.
        pub(crate) fn run_until(
            &mut self,
            navigator: &mut Navigator<TestPlayer>,
            done: impl Fn(&Navigator<TestPlayer>, &TestPlayer) -> bool,
        ) {
            for _ in 0..400 {
                if done(navigator, self) {
                    return;
                }
                self.pass(navigator);
            }
            panic!("not done after 400 passes");
        }

        pub(crate) fn pass(&mut self, navigator: &mut Navigator<TestPlayer>) {
            self.now += Duration::from_millis(50);
            self.app.wait(Some(Duration::from_millis(2)));
            self.app.pump(Duration::from_secs(1));
            navigator.update(self, self.now);
            let kit = &mut self.host.kit;
            kit.animator.advance(self.now, &mut kit.scene);
            kit.run();
        }

        /// A second of passes: the animations end, lingering screens go.
        pub(crate) fn settle(&mut self, navigator: &mut Navigator<TestPlayer>) {
            for _ in 0..20 {
                self.pass(navigator);
            }
        }
    }

    impl Drop for TestPlayer {
        fn drop(&mut self) {
            self.app.shutdown();
            let _ = fs::remove_dir_all(&self.home);
        }
    }

    impl Stage for TestPlayer {
        fn scene(&mut self) -> &mut Scene {
            &mut self.host.kit.scene
        }

        fn animator(&mut self) -> &mut Animator {
            &mut self.host.kit.animator
        }

        fn textures(&mut self) -> &mut TextureCache {
            &mut self.host.kit.textures
        }
    }

    impl Host for TestPlayer {
        fn texts(&self) -> &Texts {
            self.host.texts()
        }
    }

    impl Player for TestPlayer {
        fn app(&self) -> &Rc<App> {
            &self.app
        }

        fn budget(&self) -> Budget {
            Budget::of(DeviceClass::Standard)
        }

        fn frames(&self) -> &Frames {
            &self.host.kit.frames
        }

        fn input(&mut self) -> &mut InputMapper {
            &mut self.input
        }

        fn hand_over(&mut self, launch: &Rc<Launch>) {
            let kit = &mut self.host.kit;
            let display = mem::replace(&mut kit.display, Box::new(HeadlessDisplay::new(1, 1)));
            let seed = display.release();
            kit.textures.forget_textures();
            launch.display_released();
            let shown = kit.probe.shown();
            let deadline = Instant::now() + Duration::from_secs(10);
            while !matches!(launch.phase().get(), LaunchPhase::Ended(_)) {
                assert!(Instant::now() < deadline, "the game did not end");
                self.app.wait(Some(Duration::from_millis(5)));
                self.app.pump(Duration::from_secs(1));
            }
            self.host.kit.display = seed
                .acquire()
                .unwrap_or_else(|_| panic!("the display comes back"));
            self.handed.push((self.now, shown));
        }
    }

    fn details(game: &Rc<Game>) -> Box<DetailsScreen> {
        Box::new(DetailsScreen::new(game.clone(), Details::new(*game.id())))
    }

    pub(crate) fn navigator(player: &mut TestPlayer, game: &Rc<Game>) -> Navigator<TestPlayer> {
        let mut navigator = Navigator::new(player, details(game), |_, _| Transition::Stay);
        player.settle(&mut navigator);
        navigator
    }

    /// The phases of the launch that runs now, as they come.
    pub(crate) fn phases(
        player: &TestPlayer,
    ) -> (Rc<RefCell<Vec<LaunchPhase>>>, arl_observable::Subscription) {
        let launch = player
            .app
            .launcher()
            .current()
            .get()
            .expect("a launch runs");
        let seen: Rc<RefCell<Vec<LaunchPhase>>> = Rc::default();
        let subscription = launch.phase().changed().subscribe({
            let seen = seen.clone();
            move |phase: &LaunchPhase| seen.borrow_mut().push(phase.clone())
        });
        (seen, subscription)
    }

    /// Whether the details page has one focused element, and it is Play: the one plate in the focus
    /// colour, in the row of buttons.
    pub(crate) fn focus_on_play(player: &mut TestPlayer) -> bool {
        let scene = player.scene();
        let layers = scene.get(scene.root()).unwrap().children().to_vec();
        let page = scene.get(layers[0]).unwrap().children()[0];
        let mut focused = Vec::new();
        let mut open = vec![page];
        while let Some(node) = open.pop() {
            let node = scene.get(node).unwrap();
            open.extend(node.children());
            if matches!(node.kind, NodeKind::Rect(_)) && node.colour() == Some(theme::TEXT) {
                focused.push(scene.get(node.parent().unwrap()).unwrap().y);
            }
        }
        focused == [DetailsScreen::ACTIONS_Y]
    }

    pub(crate) fn play_hint(navigator: &Navigator<TestPlayer>) -> bool {
        navigator.hints().contains(&Hint {
            action: Action::Accept,
            label: "Play",
        })
    }

    #[test]
    fn a_missing_rom_opens_the_rom_dialog() {
        let mut player = TestPlayer::new("t31-rom");
        let game = player.add_game("Nebula Run", "Games/Nebula Run/Disk1.adf", &[]);
        let mut navigator = navigator(&mut player, &game);
        navigator.act(&Action::Accept, &mut player);
        assert_eq!(navigator.overlays(), 1, "the dialog opens");
        assert_eq!(navigator.screens(), 1, "no launch");
        assert_eq!(player.app.launcher().current().get(), None);
        player.settle(&mut navigator);
        // Back is "Close".
        navigator.act(&Action::Back, &mut player);
        assert_eq!(navigator.overlays(), 0);
        player.settle(&mut navigator);
        assert!(play_hint(&navigator) && focus_on_play(&mut player));
    }

    #[test]
    fn a_game_that_did_not_start_opens_its_dialog_and_try_again_starts_it_again() {
        let mut player = TestPlayer::new("t31-failed");
        player.add_rom();
        // A disk inside a ZIP inside a damaged ZIP is unpacked first, which fails.
        let game = player.add_game(
            "Broken Run",
            "Games/Broken/Broken.zip",
            &["Inner.zip", "Disk1.adf"],
        );
        let mut navigator = navigator(&mut player, &game);
        navigator.act(&Action::Accept, &mut player);
        let launch = player
            .app
            .launcher()
            .current()
            .get()
            .expect("a launch runs");
        player.run_until(&mut navigator, |navigator, _| {
            navigator.screens() == 1 && navigator.overlays() == 1
        });
        assert!(matches!(
            launch.phase().get(),
            LaunchPhase::Ended(LaunchOutcome::DidNotStart {
                reason: StartFailure::MediaUnreadable,
                ..
            })
        ));
        assert!(player.handed.is_empty(), "nothing to hand over");

        // "Try again" has the focus.
        player.settle(&mut navigator);
        navigator.act(&Action::Accept, &mut player);
        assert_eq!(navigator.overlays(), 0);
        player.pass(&mut navigator);
        assert_eq!(navigator.screens(), 2, "the game starts again");
        let again = player
            .app
            .launcher()
            .current()
            .get()
            .expect("a launch runs");
        assert_ne!(again, launch);
        player.run_until(&mut navigator, |navigator, _| {
            navigator.screens() == 1 && navigator.overlays() == 1
        });
    }

    #[test]
    fn a_node_on_the_canvas_adds_the_places_of_its_groups_and_its_own_scale() {
        let mut scene = Scene::new();
        let root = scene.root();
        let outer = scene.add(root, NodeKind::Group);
        set_position(&mut scene, outer, 100.0, 20.0);
        let inner = scene.add(outer, NodeKind::Group);
        set_position(&mut scene, inner, 10.0, 200.0);
        let tile = add_rect(&mut scene, inner, theme::SURFACE, [5.0, 6.0, 200.0, 100.0]);
        scene.node(tile).scale = 1.1;
        let area = canvas_area(&scene, tile);
        let near = |a: f32, b: f32| (a - b).abs() < 0.01;
        assert!(
            area.iter()
                .zip([105.0, 221.0, 220.0, 110.0])
                .all(|(a, b)| near(*a, b)),
            "{area:?}"
        );
    }

    #[test]
    fn an_online_game_has_the_download_button_and_starts_once_downloaded() {
        use crate::widget::download_button::tests::{copy_row, game_row, online_game};
        let mut player = TestPlayer::new("t53-page");
        let app = player.app.clone();
        let (game, copy) = online_game(app.library());
        let mut screen = DetailsScreen::new(game.clone(), Details::new(*game.id()));
        Screen::<TestPlayer>::enter(&mut screen, &mut player);
        Screen::<TestPlayer>::update(&mut screen, &mut player);
        let nodes = screen.nodes.as_ref().unwrap();
        let download = nodes.download.as_ref().expect("an online copy");
        assert!(download.is_shown());
        assert_eq!(download.text(), "Download and play");
        let (play, source) = (nodes.play.root(), nodes.source.root());
        assert!(!player.scene().get(play).unwrap().visible);
        assert!(!player.scene().get(source).unwrap().visible);

        copy.set_availability(arl_model::Availability::Downloading {
            progress: 1.0,
            phase: arl_model::DownloadPhase::Adding,
        });
        app.pump(Duration::ZERO);
        Screen::<TestPlayer>::update(&mut screen, &mut player);
        // The scan of the download adds a local copy: Play is back and pressed by itself.
        let local = copy_row(
            901,
            SourceId::Stick(STICK),
            "Amiga/Nebula Run/nebula-run.hdf",
        );
        app.library().add(local, game_row());
        app.pump(Duration::ZERO);
        Screen::<TestPlayer>::update(&mut screen, &mut player);
        assert!(player.scene().get(play).unwrap().visible);
        assert!(player.scene().get(source).unwrap().visible);
        let started = Screen::<TestPlayer>::next(&mut screen, &mut player);
        assert!(
            matches!(started, Transition::Open(_)),
            "Play was pressed: no ROM, so the ROM dialog"
        );
        let again = Screen::<TestPlayer>::next(&mut screen, &mut player);
        assert!(matches!(again, Transition::Stay));
    }

    #[test]
    fn the_page_shows_the_game_and_follows_its_changes() {
        let mut player = TestPlayer::new("t31-page");
        let game = player.add_game("Nebula Run", "Games/Nebula Run/Disk1.adf", &[]);
        let mut screen = DetailsScreen::new(game.clone(), Details::new(*game.id()));
        Screen::<TestPlayer>::enter(&mut screen, &mut player);
        let nodes = screen.nodes.as_ref().unwrap();
        assert_eq!(nodes.title.text(), "Nebula Run");
        assert!(nodes.facts.text().contains("1991") && nodes.facts.text().contains("Orbit Works"));
        assert_eq!(
            nodes.chip_words,
            ["A500 · OCS", "2 players together", "1 disk", "Joystick"]
        );
        let source = nodes.source.text();
        assert!(
            source.contains("USB · GAMES-1") && source.contains("Games/Nebula Run"),
            "{source}"
        );
        assert!(source.contains("1 floppy disk (ADF)"), "{source}");

        game.set_publisher(None);
        game.set_genre(Some(GenreId("shooter/run-and-gun".into())));
        Screen::<TestPlayer>::update(&mut screen, &mut player);
        let facts = screen.nodes.as_ref().unwrap().facts.text();
        assert_eq!(facts, "1991 · Shooter › Run and gun");
        game.set_genre(Some(GenreId("shooter/made-up".into())));
        Screen::<TestPlayer>::update(&mut screen, &mut player);
        let facts = screen.nodes.as_ref().unwrap().facts.text();
        assert_eq!(facts, "1991 · Shooter › Made up");
    }
}
