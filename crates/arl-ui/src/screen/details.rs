//! `DetailsScreen`, the page of a game (`ux.md` 2.5): cover, title, facts, chips, rating,
//! description, the screen of screenshots, the row of buttons with Play, where the game is, and the
//! sections below. Down moves section by section and the page scrolls, with a compact header once
//! scrolled; L and R show the previous and next game of the library's view.
//!
//! Play checks the game and opens the launch screen; the page comes back with the focus on Play, or
//! with a dialog when the game did not start.

use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use arl_core::{Launch, LaunchCheck, LaunchOutcome, LaunchPhase, Scope};
use arl_media::text::Fit;
use arl_media::{Colour, Shape};
use arl_model::{
    AmigaModel, Chipset, ControlDevice, Details, DocumentBody, DocumentKind, Entry, Game, GenreId,
    ImageKind, KickstartVersion, MachineProfile, MatchState, Players, SourceKind, VariantId,
};
use arl_observable::{List, Observable, Subscription, Subscriptions};

use crate::anim::{Animation, Target, Timeline};
use crate::bind::Watch;
use crate::screen::chooser::GameChooser;
use crate::screen::controls::ControlsSheet;
use crate::screen::details_sections::{Content, Opens, Sections};
use crate::screen::emulator_settings::EmulatorSettingsPanel;
use crate::screen::launch::{LaunchScreen, Player};
use crate::screen::library::{Captions, LibraryScreen};
use crate::screen::link_card::LinkCard;
use crate::screen::panels::MenuPanel;
use crate::screen::reader::Reader;
use crate::screen::search::SearchScreen;
use crate::screen::versions::VersionList;
use crate::screen::viewer::ImageViewer;
use crate::screen::{Hint, Screen, Transition, canvas_width};
use crate::text::{CrossFade, Label, Picture};
use crate::texts::{Texts, Word};
use crate::texture::{Icon, ImagePriority, ImageRequest, ImageSource};
use crate::widget::back::BackButton;
use crate::widget::backdrop::Backdrop;
use crate::widget::button::{
    Button, CLEAR, Look, Ring, add_icon, add_plate, add_rect, set_area, set_position,
};
use crate::widget::download_button::DownloadButton;
use crate::widget::notice_view::NoticeView;
use crate::widget::rom_dialog::RomDialog;
use crate::widget::tile::Face;
use crate::{Action, NodeId, NodeKind, Recipe, Scene, ShapeNode, ThumbSize, Ui, theme};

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
            KickstartVersion::V1_0 => "1.0",
            KickstartVersion::V1_1 => "1.1",
            KickstartVersion::V1_2 => "1.2",
            KickstartVersion::V1_3 => "1.3",
            KickstartVersion::V1_4 => "1.4",
            KickstartVersion::V2_04 => "2.04",
            KickstartVersion::V2_05 => "2.05",
            KickstartVersion::V3_0 => "3.0",
            KickstartVersion::V3_1 => "3.1",
            KickstartVersion::V3X => "3.X",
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

/// What the details page opens that is made for the `Ui` alone. A host without them stays on the
/// page.
pub trait DetailsHost: Player + Sized {
    /// The Menu panel with the game's rows first.
    fn game_menu(&mut self, game: &Rc<Game>) -> Transition<Self>;
    fn search(&mut self) -> Transition<Self>;
}

impl DetailsHost for Ui {
    fn game_menu(&mut self, game: &Rc<Game>) -> Transition {
        Transition::Open(Box::new(MenuPanel::new(self, Some(game.clone()))))
    }

    fn search(&mut self) -> Transition {
        Transition::Push(Box::new(SearchScreen::new(self, "")))
    }
}

/// Where the page has the focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Focus {
    /// The Back button at the top left, above the page.
    Back,
    Description,
    /// The row of buttons; `DetailsScreen::action` says which.
    Actions,
    /// The button of "Not sure which game this is".
    Choose,
    /// A card of a section; `Sections` says which.
    Sections,
}

/// A button of the action row after Play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Extra {
    Version,
    Controls,
    Manual,
    /// On or off.
    Favourite(bool),
    More,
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
    /// Follows the settings of the chosen copy, for "Disks and settings".
    settings: Option<(VariantId, Subscription)>,
    /// The launch started from this page, until the page shows again.
    launch: Option<Rc<Launch>>,
    /// A screen the page opened (reader, viewer, controls, search) covers it, until the page shows
    /// again.
    covered: bool,
    /// How the last launch ended; the page opens its dialog by itself.
    ended: Option<LaunchOutcome>,
    /// Set by "Try again" in a dialog: the page starts the game again.
    again: Rc<Cell<bool>>,
    /// The last pointer position, in canvas units.
    pointer: (f32, f32),
    /// The hint words: Play, Download and play, Open, Back, previous and next game, Menu.
    words: [&'static str; 6],
    focus: Focus,
    /// The focused button of the action row: Play is 0, then the extra buttons.
    action: usize,
    /// How far the page is scrolled up.
    scroll: f32,
    /// L or R replaced this page by another game's: it slides out to the left (true) or right.
    sliding: Option<bool>,
    /// The page came by L or R: it slides in from the right (true) or left.
    arriving: Option<bool>,
    /// The picture of the slideshow shown.
    slide: usize,
    /// Marked by the slideshow's timer.
    slides: Option<Watch>,
    /// Counts the starts of the slideshow; a timer of an earlier one does nothing.
    shows: Rc<Cell<u32>>,
}

/// The nodes, made when the page first enters.
struct Nodes {
    root: NodeId,
    backdrop: Backdrop,
    /// Moves up as the page scrolls; holds the cover and the page.
    scroller: NodeId,
    cover: Picture,
    /// The cover as asked for; the launch screen asks for the same.
    request: ImageRequest,
    /// Everything but cover and backdrop: it fades in and out as one.
    page: NodeId,
    captions: Captions,
    texts: Texts,
    title: Label,
    facts: Label,
    chips: NodeId,
    /// The icons and words of the chips shown, and their labels.
    chip_words: Vec<(Icon, String)>,
    chip_labels: Vec<Label>,
    rating: Label,
    description: Label,
    /// Under the description: its source and licence, when it has a licence.
    credit: Label,
    /// Around the description while it has the focus.
    description_ring: Ring,
    play: Button,
    /// The other buttons of the row, after Play, with their words.
    extras: Vec<(Extra, String, Button)>,
    /// The line of where the game is, after the icon of its drive; both in `source_row`, which
    /// hides while the download button shows its own line there.
    source_row: NodeId,
    source: Label,
    source_icon: NodeId,
    /// In place of Play and the source line while an online game is not on a drive here.
    download: Option<DownloadButton>,
    /// "Not sure which game this is" and its button; hidden while the match is sure.
    unsure: Label,
    choose: Button,
    screen: Option<Slideshow>,
    sections: Sections,
    header: Header,
    /// Above the compact header; it does not scroll.
    back: BackButton,
}

/// The screenshots right of the text, one after the other, with dots below.
struct Slideshow {
    glow: NodeId,
    picture: Picture,
    dots: NodeId,
    pictures: Vec<Arc<Path>>,
}

/// The small header that stays at the top once the page is scrolled.
struct Header {
    root: NodeId,
    cover: Picture,
    title: Label,
    play: Button,
}

impl DetailsScreen {
    /// The cover: left, top, width, height.
    pub const COVER: [f32; 4] = [96.0, 132.0, 336.0, 420.0];
    /// The column of title, facts, chips and description; the screen of screenshots is right of it.
    const TEXT_X: f32 = 480.0;
    const TEXT_WIDTH: f32 = 656.0;
    const ACTIONS_Y: f32 = 588.0;
    const SOURCE_Y: f32 = 676.0;
    const UNSURE_Y: f32 = 728.0;
    const CHIP_HEIGHT: f32 = 44.0;
    /// The screen of screenshots (4:3), on a canvas wide enough for it.
    const SCREEN: [f32; 4] = [1184.0, 132.0, 640.0, 480.0];
    /// The first section's heading; lower with the line of an unsure match.
    const SECTIONS_Y: f32 = 760.0;
    const SECTIONS_UNSURE_Y: f32 = 840.0;
    /// A section's heading comes to this height when the page scrolls to it.
    const SECTION_AT: f32 = 132.0;
    /// The page rises this far as it fades in; L and R slide it this far.
    const RISE: f32 = 24.0;
    const SLIDE: f32 = 120.0;
    /// The slideshow starts after this, then shows each picture this long.
    const FIRST_SLIDE: std::time::Duration = std::time::Duration::from_millis(1500);
    const NEXT_SLIDE: std::time::Duration = std::time::Duration::from_secs(5);

    /// The page of `game`, with what `details` holds.
    pub fn new(game: Rc<Game>, details: Rc<Details>) -> DetailsScreen {
        DetailsScreen {
            game,
            details,
            tile: None,
            nodes: None,
            watch: None,
            subscriptions: Subscriptions::default(),
            settings: None,
            launch: None,
            covered: false,
            ended: None,
            again: Rc::default(),
            pointer: (-1.0, -1.0),
            words: [""; 6],
            focus: Focus::Actions,
            action: 0,
            scroll: 0.0,
            sliding: None,
            arriving: None,
            slide: 0,
            slides: None,
            shows: Rc::default(),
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
    /// in from a little below (`ux.md` 4, row 11); after L or R the whole page slides in (row 19).
    fn build<U: DetailsHost>(&mut self, ui: &mut U) {
        let frames = ui.frames().clone();
        let watch = Watch::new(&frames);
        let details = &self.details;
        for notifier in [
            watch.on(self.game.changed()),
            watch.on(self.game.variants().changed()),
            watch.on(details.changed()),
            watch.on(details.controls().changed()),
            watch.on(details.images().changed()),
            watch.on(details.videos().changed()),
            watch.on(details.documents().changed()),
            watch.on(details.reviews().changed()),
            watch.on(details.ratings().changed()),
            watch.on(details.links().changed()),
            watch.on(details.credits().changed()),
            watch.on(ui.app().library().sources().changed()),
        ] {
            self.subscriptions.add(notifier);
        }
        let texts = ui.texts();
        self.words = [
            texts.get(Word::Play),
            texts.get(Word::DownloadAndPlay),
            texts.get(Word::Open),
            texts.get(Word::Back),
            texts.get(Word::PreviousNextGame),
            texts.get(Word::Menu),
        ];
        let texts = Texts::new(texts.language());
        let captions = Captions::new(texts.language(), ui.app().library().sources());
        let Face::Cover(source) = Face::game(&self.game, &captions) else {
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
        let scroller = scene.add(root, NodeKind::Group);
        let [x, y, cover_width, cover_height] = Self::COVER;
        let mut cover = Picture::new(scene, scroller, cover_width, cover_height);
        set_position(scene, cover.root(), x, y);
        let page = scene.add(scroller, NodeKind::Group);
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
        let mut rating = Label::new(scene, page, theme::META, column(1));
        rating.set_colour(scene, theme::TEXT_DIM);
        let description_ring = Ring::new(
            scene,
            page,
            CLEAR,
            theme::RING_WIDTH,
            theme::RADIUS_BUTTON + theme::RING_GAP + theme::RING_WIDTH,
        );
        let description = Label::new(scene, page, theme::BODY, column(4));
        let mut credit = Label::new(scene, page, theme::META, column(1));
        credit.set_colour(scene, theme::TEXT_DIM);
        let line = Fit {
            width: width - 2.0 * theme::SAFE_X,
            lines: 1,
            ..Fit::default()
        };
        let source_row = scene.add(page, NodeKind::Group);
        let mut source_line = Label::new(scene, source_row, theme::META, line.clone());
        source_line.set_colour(scene, theme::TEXT_DIM);
        let source_x = theme::SAFE_X + theme::ICON_SMALL + 8.0;
        set_position(scene, source_line.root(), source_x, Self::SOURCE_Y);
        let icon_y = Self::SOURCE_Y + (theme::META.line - theme::ICON_SMALL) / 2.0;
        let at = (theme::SAFE_X, icon_y);
        let source_icon = add_icon(
            scene,
            source_row,
            Icon::Usb,
            theme::TEXT_DIM,
            at,
            theme::ICON_SMALL,
        );
        let mut unsure = Label::new(scene, page, theme::BODY, line);
        unsure.set_colour(scene, theme::TEXT_DIM);
        let look = Look {
            min_width: 240.0,
            ..Look::RAISED
        };
        let mut play = Button::new(ui, page, self.words[0], look);
        play.set_icon(ui.scene(), Some(Icon::Play));
        set_position(ui.scene(), play.root(), theme::SAFE_X, Self::ACTIONS_Y);
        play.set_focus(ui, true);
        let choose = Button::new(ui, page, texts.get(Word::Choose), Look::RAISED);
        unsure.set_text(ui, texts.get(Word::NotSure), None);
        let unsure_y = Self::UNSURE_Y + (Button::HEIGHT - theme::BODY.line) / 2.0;
        set_position(ui.scene(), unsure.root(), theme::SAFE_X, unsure_y);
        let choose_x = theme::SAFE_X + unsure.size().0 + theme::SPACE[2];
        set_position(ui.scene(), choose.root(), choose_x, Self::UNSURE_Y);
        let download = DownloadButton::copy_of(&self.game).map(|_| {
            let note = Self::SOURCE_Y - Self::ACTIONS_Y;
            let line = width - 2.0 * theme::SAFE_X;
            let mut button = DownloadButton::new(ui, page, &self.game, note, line);
            set_position(ui.scene(), button.root(), theme::SAFE_X, Self::ACTIONS_Y);
            button.set_focus(ui, true);
            button
        });
        // The screen of screenshots on a canvas wide enough for it (`ux.md` 2.5).
        let [screen_x, screen_y, screen_width, screen_height] = Self::SCREEN;
        let screen = (width >= screen_x + screen_width + theme::SAFE_X).then(|| {
            let scene = ui.scene();
            // A soft light around the screen, fading out like a tile's glow.
            const LIGHT: f32 = 48.0;
            let glow = scene.add(
                page,
                NodeKind::Shape(ShapeNode {
                    shape: Shape::Glow(LIGHT),
                    radius: 0.0,
                    tint: CLEAR,
                }),
            );
            let area = [
                screen_x - LIGHT,
                screen_y - LIGHT,
                screen_width + 2.0 * LIGHT,
                screen_height + 2.0 * LIGHT,
            ];
            set_area(scene, glow, area);
            scene.node(glow).opacity = 0.35;
            add_rect(scene, page, theme::SURFACE, Self::SCREEN);
            let picture = Picture::new(scene, page, screen_width, screen_height);
            set_position(scene, picture.root(), screen_x, screen_y);
            let dots = scene.add(page, NodeKind::Group);
            Slideshow {
                glow,
                picture,
                dots,
                pictures: Vec::new(),
            }
        });
        let sections = Sections::new(ui, page);
        // The page fades out under the hint bar, as the library's grid does.
        let scene = ui.scene();
        let fade = scene.add(root, NodeKind::Fade(theme::BG));
        let (top, solid) = LibraryScreen::FADE;
        set_area(scene, fade, [0.0, top, theme::MAX_WIDTH, solid - top]);
        add_rect(
            scene,
            root,
            theme::BG,
            [0.0, solid, theme::MAX_WIDTH, theme::HEIGHT - solid],
        );
        let header = Self::header(ui, root, width, &source, &self.game);
        let back = BackButton::new(ui.scene(), root, BackButton::PLACE);
        cover.show(
            ui,
            request.clone(),
            Some(CrossFade::arriving(Animation::CoverArrives)),
        );
        backdrop.show(ui, source);

        let moving = cover.root();
        let scene = ui.scene();
        let mut way_in = Timeline::new();
        match (self.arriving, self.tile) {
            (Some(from_right), _) => {
                let node = scene.node(root);
                node.opacity = 0.0;
                node.x = if from_right {
                    Self::SLIDE
                } else {
                    -Self::SLIDE
                };
                way_in = way_in
                    .tween(root, Target::Opacity(1.0), Animation::GameIn)
                    .tween(root, Target::X(0.0), Animation::GameIn);
            }
            (None, Some(tile)) => {
                let node = scene.node(page);
                (node.opacity, node.y) = (0.0, Self::RISE);
                let node = scene.node(moving);
                (node.x, node.y, node.scale) = placed_over(tile, cover_width, cover_height);
                way_in = way_in
                    .tween(page, Target::Opacity(1.0), Animation::DetailsTextIn)
                    .tween(page, Target::Y(0.0), Animation::DetailsTextIn)
                    .tween(moving, Target::X(x), Animation::DetailsCover)
                    .tween(moving, Target::Y(y), Animation::DetailsCover)
                    .tween(moving, Target::Scale(1.0), Animation::DetailsCover);
            }
            (None, None) => {
                let node = scene.node(page);
                (node.opacity, node.y) = (0.0, Self::RISE);
                scene.node(moving).opacity = 0.0;
                way_in = way_in
                    .tween(page, Target::Opacity(1.0), Animation::DetailsTextIn)
                    .tween(page, Target::Y(0.0), Animation::DetailsTextIn)
                    .tween(moving, Target::Opacity(1.0), Animation::DetailsTextIn);
            }
        }
        ui.animator().play(way_in);
        self.watch = Some(watch);
        self.slides = Some(Watch::new(&frames));
        self.nodes = Some(Nodes {
            root,
            backdrop,
            scroller,
            cover,
            request,
            page,
            captions,
            texts,
            title,
            facts,
            chips,
            chip_words: Vec::new(),
            chip_labels: Vec::new(),
            rating,
            description,
            credit,
            description_ring,
            play,
            extras: Vec::new(),
            source_row,
            source: source_line,
            source_icon,
            download,
            unsure,
            choose,
            screen,
            sections,
            header,
            back,
        });
        self.refresh(ui);
        self.start_slides(ui, Self::FIRST_SLIDE);
    }

    /// The compact header: small cover, title and Play, hidden until the page scrolls.
    fn header<U: Player>(
        ui: &mut U,
        parent: NodeId,
        width: f32,
        source: &ImageSource,
        game: &Game,
    ) -> Header {
        const TOP: f32 = 54.0;
        const HEIGHT: f32 = 64.0;
        let play_word = ui.texts().get(Word::Play);
        let scene = ui.scene();
        let root = scene.add(parent, NodeKind::Group);
        scene.node(root).opacity = 0.0;
        add_rect(
            scene,
            root,
            theme::BG,
            [0.0, 0.0, width, TOP + HEIGHT + 16.0],
        );
        // After the Back button, as the Library's path is.
        let left = BackButton::TITLE_X;
        let mut cover = Picture::new(scene, root, 48.0, 60.0);
        set_position(scene, cover.root(), left, TOP + 2.0);
        let fit = Fit {
            width: width - left - theme::SAFE_X - 72.0 - 280.0,
            lines: 1,
            ..Fit::default()
        };
        let mut title = Label::new(scene, root, theme::HEADING, fit);
        let title_y = TOP + (HEIGHT - theme::HEADING.line) / 2.0;
        set_position(scene, title.root(), left + 72.0, title_y);
        title.set_text(ui, &game.title(), None);
        cover.show(
            ui,
            ImageRequest {
                source: source.clone(),
                recipe: Recipe::Thumb(ThumbSize::S160),
                priority: ImagePriority::Visible,
            },
            None,
        );
        let mut play = Button::new(ui, root, play_word, Look::RAISED);
        play.set_icon(ui.scene(), Some(Icon::Play));
        let x = width - theme::SAFE_X - play.width();
        set_position(ui.scene(), play.root(), x, TOP);
        Header {
            root,
            cover,
            title,
            play,
        }
    }

    /// Shows the game as it is now: title, facts, chips, rating, description, buttons, where it is,
    /// the screen of screenshots and the sections; the column laid out from the top.
    fn refresh<U: DetailsHost>(&mut self, ui: &mut U) {
        const BELOW_TITLE: f32 = 10.0;
        const BELOW_FACTS: f32 = 16.0;
        const BELOW_CHIPS: f32 = 36.0;
        const BELOW_RATING: f32 = 24.0;
        const ABOVE_ACTIONS: f32 = 36.0;
        // Chips: 16 before the icon, 8 to the label, 20 after it (`icons/README.md` 6).
        const CHIP_LEAD: f32 = 16.0;
        const CHIP_ICON_GAP: f32 = 8.0;
        const CHIP_TRAIL: f32 = 20.0;
        const CHIP_GAP: f32 = 12.0;
        let game = &self.game;
        let variant = game.chosen();
        let sources = ui.app().library().sources().snapshot();
        let Some(nodes) = &mut self.nodes else {
            return;
        };
        let texts = &nodes.texts;

        // The settings of the chosen copy show in "Disks and settings".
        let chosen = variant.as_ref().map(|variant| *variant.id());
        if self.settings.as_ref().map(|(id, _)| *id) != chosen {
            self.settings = (variant.as_ref())
                .zip(self.watch.as_ref())
                .map(|(variant, watch)| (*variant.id(), watch.on(variant.settings().changed())));
        }

        // "Platform › Jump and run": the names of the genre and of the genres above it.
        let genre = game.genre().map(|genre| {
            let parts: Vec<String> = genre
                .0
                .match_indices('/')
                .map(|(end, _)| &genre.0[..end])
                .chain([&*genre.0])
                .map(|id| nodes.captions.genre(&GenreId(id.into())))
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
            chips.push((
                Icon::Computer,
                format!("{} · {}", machine.model.name(), machine.chipset.name()),
            ));
        }
        if let Some(players) = game.players() {
            let (icon, word) = match players {
                Players::One => (Icon::Player, Word::OnePlayer),
                Players::TwoTogether => (Icon::Players, Word::TwoPlayersTogether),
                Players::TwoInTurns => (Icon::Players, Word::TwoPlayersInTurns),
                Players::ThreeOrMore => (Icon::Players, Word::ThreeOrMorePlayers),
            };
            chips.push((icon, texts.get(word).to_owned()));
        }
        if let Some(variant) = &variant {
            chips.push(match variant.media() {
                arl_model::Media::Floppies(set) if set.disks.len() == 1 => {
                    (Icon::Disk, texts.get(Word::OneDisk).to_owned())
                }
                arl_model::Media::Floppies(set) => (
                    Icon::Disk,
                    texts.fill(Word::Disks, &[&set.disks.len().to_string()]),
                ),
                arl_model::Media::Whdload(_) => {
                    (Icon::HardDrive, texts.get(Word::Whdload).to_owned())
                }
                arl_model::Media::Cd(_) => (Icon::Cd, texts.get(Word::Cd).to_owned()),
                arl_model::Media::HardFile(_) => {
                    (Icon::HardDrive, texts.get(Word::HardDrive).to_owned())
                }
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
        if let Some(first) = game.controls().first() {
            let icon = match first {
                ControlDevice::Joystick | ControlDevice::LightGun => Icon::Joystick,
                ControlDevice::Mouse => Icon::Mouse,
                ControlDevice::Keyboard => Icon::Keyboard,
                ControlDevice::Cd32Pad => Icon::Gamepad,
            };
            chips.push((icon, controls.join(" · ")));
        }

        // "★★★★☆ 4.3 · 128 ratings".
        let rating = game.rating().map_or_else(String::new, |rating| {
            let votes: u32 = (self.details.ratings().snapshot().iter())
                .filter_map(|rating| rating.votes)
                .sum();
            let score = format!("{rating:.1}");
            let numbers = match votes {
                0 => score,
                1 => texts.fill(Word::OneRating, &[&score]),
                votes => texts.fill(Word::Ratings, &[&score, &votes.to_string()]),
            };
            format!("{}  {numbers}", Sections::stars(rating))
        });

        // The drive's icon, then "GAMES-1 › Games/Nebula Run · 3 floppy disks (ADF)"; a copy in
        // the user's folders by its path, "~/Amiga games/Nebula Run".
        let drive = variant.as_ref().and_then(|variant| {
            sources
                .iter()
                .find(|source| source.id() == variant.source())
        });
        let drive_icon = match drive.map(|source| source.kind()) {
            Some(SourceKind::Device) => Icon::Folder,
            Some(SourceKind::Online) => Icon::Cloud,
            _ => Icon::Usb,
        };
        let source = variant.as_ref().map_or_else(String::new, |variant| {
            let folder = variant.folder().as_str();
            let line: Vec<String> = match drive.map(|source| (source.kind(), source.root())) {
                Some((SourceKind::Device, Some(root))) => vec![Texts::path(&root.join(folder))],
                _ => [
                    drive.map(|source| texts.source(source)),
                    Some(folder.to_owned()),
                ]
                .into_iter()
                .flatten()
                .filter(|part| !part.is_empty())
                .collect(),
            };
            let media = Sections::media(texts, variant.media());
            [line.join(" › "), media]
                .into_iter()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" · ")
        });
        let description = self.details.description();
        // A text with a licence names it below: "From Wikipedia, CC BY-SA 4.0".
        let credit = (description.as_ref())
            .and_then(|text| {
                let licence = text.value.licence.as_deref()?;
                let credits = self.details.credits().snapshot();
                let credit = credits
                    .iter()
                    .find(|credit| credit.provider == text.provider);
                let name = credit.map_or(&*text.provider.0, |credit| credit.name.as_str());
                Some(texts.fill(Word::DescriptionFrom, &[name, licence]))
            })
            .unwrap_or_default();
        let description = description.map(|text| text.value.text).unwrap_or_default();
        let title = game.title();

        // The buttons with data, after Play (`ux.md` 2.5, "Action row").
        let mut extras: Vec<(Extra, String)> = Vec::new();
        if game.variants().len() > 1
            && let Some(variant) = &variant
        {
            extras.push((Extra::Version, VersionList::label(texts, variant)));
        }
        if !self.details.controls().is_empty() || self.details.control_text().is_some() {
            extras.push((Extra::Controls, texts.get(Word::Controls).to_owned()));
        }
        if (self.details.documents().snapshot().iter())
            .any(|document| document.kind == DocumentKind::Manual)
        {
            extras.push((Extra::Manual, texts.get(Word::Manual).to_owned()));
        }
        extras.push((Extra::Favourite(game.favourite()), String::new()));
        extras.push((Extra::More, String::new()));

        nodes.title.set_text(ui, &title, None);
        nodes.header.title.set_text(ui, &title, None);
        nodes.facts.set_text(ui, &facts, None);
        nodes.source.set_text(ui, &source, None);
        let scene = ui.scene();
        let icon = scene.node(nodes.source_icon);
        icon.kind = NodeKind::icon(drive_icon, theme::TEXT_DIM);
        icon.visible = !source.is_empty();
        nodes.rating.set_text(ui, &rating, None);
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
            for (icon, words) in &chips {
                let scene = ui.scene();
                let plate = add_plate(
                    scene,
                    nodes.chips,
                    theme::SURFACE_HI,
                    [0.0; 4],
                    ShapeNode::PILL,
                );
                let icon_y = (Self::CHIP_HEIGHT - theme::ICON_SMALL) / 2.0;
                let at = (x + CHIP_LEAD, icon_y);
                add_icon(
                    scene,
                    nodes.chips,
                    *icon,
                    theme::TEXT,
                    at,
                    theme::ICON_SMALL,
                );
                let mut label = Label::new(scene, nodes.chips, theme::META, Fit::default());
                label.set_text(ui, words, None);
                let lead = CHIP_LEAD + theme::ICON_SMALL + CHIP_ICON_GAP;
                let width = lead + label.size().0 + CHIP_TRAIL;
                let scene = ui.scene();
                set_area(scene, plate, [x, 0.0, width, Self::CHIP_HEIGHT]);
                let top = (Self::CHIP_HEIGHT - theme::META.line) / 2.0;
                set_position(scene, label.root(), x + lead, top);
                x += width + CHIP_GAP;
                nodes.chip_labels.push(label);
            }
            nodes.chip_words = chips;
        }
        let shown: Vec<(Extra, &str)> = (nodes.extras.iter())
            .map(|(extra, words, _)| (*extra, words.as_str()))
            .collect();
        let wanted: Vec<(Extra, &str)> = (extras.iter())
            .map(|(extra, words)| (*extra, words.as_str()))
            .collect();
        if shown != wanted {
            for (_, _, button) in nodes.extras.drain(..) {
                ui.scene().remove(button.root());
            }
            for (extra, words) in extras {
                let icon = match extra {
                    Extra::Version => Icon::Layers,
                    Extra::Controls => Icon::Gamepad,
                    Extra::Manual => Icon::Book,
                    Extra::Favourite(true) => Icon::StarFill,
                    Extra::Favourite(false) => Icon::Star,
                    Extra::More => Icon::More,
                };
                let mut button = Button::new(ui, nodes.page, &words, Look::RAISED);
                let scene = ui.scene();
                button.set_icon(scene, Some(icon));
                if extra == Extra::Favourite(true) {
                    button.set_icon_colour(scene, Some(theme::ACCENT));
                }
                nodes.extras.push((extra, words, button));
            }
            self.action = self.action.min(nodes.extras.len());
        }
        // While the download button shows, it is the row.
        let online = nodes
            .download
            .as_ref()
            .is_some_and(DownloadButton::is_shown);
        let mut x = theme::SAFE_X + nodes.play.width() + theme::SPACE[1];
        for (_, _, button) in &nodes.extras {
            let scene = ui.scene();
            set_position(scene, button.root(), x, Self::ACTIONS_Y);
            scene.node(button.root()).visible = !online;
            x += button.width() + theme::SPACE[1];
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
        if !rating.is_empty() {
            set_position(ui.scene(), nodes.rating.root(), Self::TEXT_X, y);
            y += theme::META.line + BELOW_RATING;
        }
        // As many lines as fit above the buttons and the credit line, at most four.
        let below = match credit.is_empty() {
            true => 0.0,
            false => theme::META.line,
        };
        let lines = ((Self::ACTIONS_Y - ABOVE_ACTIONS - below - y) / theme::BODY.line)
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
        let (width, height) = nodes.description.size();
        nodes.credit.set_text(ui, &credit, None);
        set_position(ui.scene(), nodes.credit.root(), Self::TEXT_X, y + height);
        let gap = theme::RING_GAP + theme::RING_WIDTH;
        nodes.description_ring.set_area(
            ui.scene(),
            [
                Self::TEXT_X - gap - 8.0,
                y - gap,
                width + 2.0 * gap + 16.0,
                height + 2.0 * gap,
            ],
        );

        // The line of an unsure match, and the sections below.
        let unsure = game.match_state() == MatchState::Unsure;
        let scene = ui.scene();
        for node in [nodes.unsure.root(), nodes.choose.root()] {
            scene.node(node).visible = unsure;
        }
        let sections_y = if unsure {
            Self::SECTIONS_UNSURE_Y
        } else {
            Self::SECTIONS_Y
        };
        set_position(scene, nodes.sections.root(), theme::SAFE_X, sections_y);
        let content = Content {
            game,
            variant: variant.as_deref(),
            details: &self.details,
            texts,
            captions: &nodes.captions,
            sources: &sources,
            width: canvas_width(scene) - 2.0 * theme::SAFE_X,
        };
        nodes.sections.show(ui, &content);

        // The screenshots of the slideshow; without any, the cover, blurred.
        if let Some(screen) = &mut nodes.screen {
            let pictures: Vec<Arc<Path>> = Sections::pictures(&self.details)
                .into_iter()
                .filter(|image| matches!(image.kind, ImageKind::InGame | ImageKind::TitleScreen))
                .map(|image| image.path)
                .collect();
            if pictures != screen.pictures || screen.picture.state().is_none() {
                screen.pictures = pictures;
                self.slide = 0;
                let scene = ui.scene();
                for dot in scene
                    .get(screen.dots)
                    .map(|dots| dots.children().to_vec())
                    .unwrap_or_default()
                {
                    scene.remove(dot);
                }
                let [x, y, width, height] = Self::SCREEN;
                let count = screen.pictures.len();
                if count > 1 {
                    const DOT: f32 = 12.0;
                    const PITCH: f32 = 28.0;
                    let left = x + (width - (count as f32 * PITCH - (PITCH - DOT))) / 2.0;
                    for at in 0..count {
                        let area = [left + at as f32 * PITCH, y + height + 20.0, DOT, DOT];
                        add_plate(scene, screen.dots, theme::LINE, area, ShapeNode::PILL);
                    }
                }
                let request = match screen.pictures.first() {
                    Some(path) => ImageRequest {
                        source: ImageSource::File {
                            path: path.clone(),
                            version: 0,
                        },
                        recipe: Recipe::Fit {
                            width: 640,
                            height: 480,
                        },
                        priority: ImagePriority::Visible,
                    },
                    None => ImageRequest {
                        recipe: Recipe::Backdrop,
                        ..nodes.request.clone()
                    },
                };
                screen
                    .picture
                    .show(ui, request, Some(CrossFade::over(Animation::Slideshow)));
                Self::mark_dot(ui.scene(), screen, 0);
            }
        }
        // A section, the choose button or the description may have gone with the focus.
        let focus = match self.focus {
            Focus::Sections if nodes.sections.focus().is_none() => Focus::Actions,
            Focus::Choose if !unsure => Focus::Actions,
            Focus::Description if description.is_empty() => Focus::Actions,
            focus => focus,
        };
        if focus != self.focus {
            self.set_focus(ui, focus, None);
        }
    }

    /// Colours the dot of the picture shown.
    fn mark_dot(scene: &mut Scene, screen: &Slideshow, shown: usize) {
        let dots = scene
            .get(screen.dots)
            .map(|dots| dots.children().to_vec())
            .unwrap_or_default();
        for (at, dot) in dots.into_iter().enumerate() {
            let colour = if at == shown {
                theme::TEXT_DIM
            } else {
                theme::LINE
            };
            scene.node(dot).set_colour(colour);
        }
    }

    /// The next picture of the slideshow comes after `wait`; a timer of an earlier start is void.
    fn start_slides<U: Player>(&mut self, ui: &mut U, wait: std::time::Duration) {
        let (Some(slides), Some(nodes)) = (&self.slides, &self.nodes) else {
            return;
        };
        if nodes
            .screen
            .as_ref()
            .is_none_or(|screen| screen.pictures.len() < 2)
        {
            return;
        }
        let start = self.shows.get();
        let (shows, slides) = (self.shows.clone(), slides.clone());
        ui.animator()
            .play(Timeline::new().pause(wait).on_end(move |_| {
                if shows.get() == start {
                    slides.mark();
                }
            }));
    }

    /// Shows the next picture of the slideshow with a cross-fade (`ux.md` 4, row 20).
    fn next_slide<U: Player>(&mut self, ui: &mut U) {
        let Some(screen) = self.nodes.as_mut().and_then(|nodes| nodes.screen.as_mut()) else {
            return;
        };
        let count = screen.pictures.len();
        if count < 2 {
            return;
        }
        self.slide = (self.slide + 1) % count;
        let request = ImageRequest {
            source: ImageSource::File {
                path: screen.pictures[self.slide].clone(),
                version: 0,
            },
            recipe: Recipe::Fit {
                width: 640,
                height: 480,
            },
            priority: ImagePriority::Visible,
        };
        screen
            .picture
            .show(ui, request, Some(CrossFade::over(Animation::Slideshow)));
        Self::mark_dot(ui.scene(), screen, self.slide);
        self.start_slides(ui, Self::NEXT_SLIDE);
    }

    /// Moves the focus; `section` is the section for `Focus::Sections` (none: the first). The page
    /// scrolls to what has the focus, unless the pointer gave it.
    fn set_focus<U: Player>(&mut self, ui: &mut U, focus: Focus, section: Option<usize>) {
        self.show_focus(ui, focus, section);
        let Some(nodes) = &self.nodes else {
            return;
        };
        let scroll = match (focus, nodes.sections.focus()) {
            (Focus::Sections, Some(at)) => (nodes.sections.top(ui, at) - Self::SECTION_AT).max(0.0),
            _ => 0.0,
        };
        if scroll != self.scroll {
            self.scroll = scroll;
            let header = if scroll > 0.0 { 1.0 } else { 0.0 };
            ui.animator().play(
                Timeline::new()
                    .tween(nodes.scroller, Target::Y(-scroll), Animation::SectionScroll)
                    .tween(
                        nodes.header.root,
                        Target::Opacity(header),
                        Animation::HeaderFade,
                    ),
            );
        }
    }

    /// Gives the focus look to what has the focus, and takes it from the rest.
    fn show_focus<U: Player>(&mut self, ui: &mut U, focus: Focus, section: Option<usize>) {
        let Some(nodes) = &mut self.nodes else {
            return;
        };
        let ring = match focus {
            Focus::Description => theme::TEXT,
            _ => CLEAR,
        };
        nodes.description_ring.set_colour(ui.scene(), ring);
        let action = (focus == Focus::Actions).then_some(self.action);
        nodes.play.set_focus(ui, action == Some(0));
        for (at, (_, _, button)) in nodes.extras.iter_mut().enumerate() {
            button.set_focus(ui, action == Some(at + 1));
        }
        nodes.choose.set_focus(ui, focus == Focus::Choose);
        nodes.back.set_focus(ui, focus == Focus::Back);
        let section = match focus {
            Focus::Sections => section.or(Some(0)),
            _ => None,
        };
        if nodes.sections.focus() != section {
            nodes.sections.set_focus(ui, section);
        }
        self.focus = focus;
    }

    /// Up (`down` false) or Down between the description, the buttons, the choose line and the
    /// sections; false at the ends.
    fn step<U: Player>(&mut self, ui: &mut U, down: bool) -> bool {
        let Some(nodes) = &self.nodes else {
            return false;
        };
        let has_description = !nodes.description.text().is_empty();
        let unsure = ui
            .scene()
            .get(nodes.choose.root())
            .is_some_and(|node| node.visible);
        let (sections, at) = (nodes.sections.len(), nodes.sections.focus());
        let (focus, section) = match (self.focus, down) {
            // Nothing is above the description, or the buttons without one, but the Back button.
            (Focus::Back, true) if has_description => (Focus::Description, None),
            (Focus::Back, true) => (Focus::Actions, None),
            (Focus::Description, false) => (Focus::Back, None),
            (Focus::Actions, false) if !has_description => (Focus::Back, None),
            (Focus::Description, true) => (Focus::Actions, None),
            (Focus::Actions, false) if has_description => (Focus::Description, None),
            (Focus::Actions, true) if unsure => (Focus::Choose, None),
            (Focus::Actions | Focus::Choose, true) if sections > 0 => (Focus::Sections, Some(0)),
            (Focus::Choose, false) => (Focus::Actions, None),
            (Focus::Sections, true) => match at {
                Some(at) if at + 1 < sections => (Focus::Sections, Some(at + 1)),
                _ => return false,
            },
            (Focus::Sections, false) => match at {
                Some(at) if at > 0 => (Focus::Sections, Some(at - 1)),
                _ if unsure => (Focus::Choose, None),
                _ => (Focus::Actions, None),
            },
            _ => return false,
        };
        self.set_focus(ui, focus, section);
        true
    }

    /// Left or Right in the row of buttons or of a section's cards.
    fn sideways<U: Player>(&mut self, ui: &mut U, forward: bool) {
        let Some(nodes) = &mut self.nodes else {
            return;
        };
        match self.focus {
            Focus::Actions => {
                let last = match nodes
                    .download
                    .as_ref()
                    .is_some_and(DownloadButton::is_shown)
                {
                    true => 0,
                    false => nodes.extras.len(),
                };
                let action = match forward {
                    true => (self.action + 1).min(last),
                    false => self.action.saturating_sub(1),
                };
                if action != self.action {
                    self.action = action;
                    self.set_focus(ui, Focus::Actions, None);
                }
            }
            Focus::Sections => {
                nodes.sections.step(ui, forward);
            }
            Focus::Back if forward => self.set_focus(ui, Focus::Actions, None),
            Focus::Back | Focus::Description | Focus::Choose => {}
        }
    }

    /// Does what the focused element stands for; a screen it opens covers the page.
    fn accept<U: DetailsHost + 'static>(&mut self, ui: &mut U) -> Transition<U> {
        let transition = self.open_focused(ui);
        self.covered = matches!(transition, Transition::Push(_)) && self.launch.is_none();
        transition
    }

    fn open_focused<U: DetailsHost + 'static>(&mut self, ui: &mut U) -> Transition<U> {
        let Some(nodes) = &self.nodes else {
            return Transition::Stay;
        };
        match self.focus {
            Focus::Back => {
                nodes.back.press(ui);
                Transition::Pop
            }
            Focus::Description => {
                let Some(text) = self.details.description().map(|text| text.value) else {
                    return Transition::Stay;
                };
                // The reader ends with the credit line and the address of the source.
                let credit = nodes.credit.text();
                let body = match (credit.is_empty(), &text.address) {
                    (true, _) => text.text,
                    (false, Some(address)) => format!("{}\n\n{credit}\n{address}", text.text),
                    (false, None) => format!("{}\n\n{credit}", text.text),
                };
                Transition::Push(Box::new(Reader::text(self.game.title().to_string(), &body)))
            }
            Focus::Actions if self.action == 0 => self.play(ui),
            Focus::Actions => {
                let Some((extra, _, button)) = nodes.extras.get(self.action - 1) else {
                    return Transition::Stay;
                };
                button.press(ui);
                match extra {
                    Extra::Version => {
                        Transition::Open(Box::new(VersionList::new(ui, self.game.clone())))
                    }
                    Extra::Controls => Transition::Push(Box::new(ControlsSheet::new(
                        &self.game,
                        &self.details,
                        None,
                    ))),
                    Extra::Manual => {
                        let manual = (self.details.documents().snapshot().into_iter())
                            .find(|document| document.kind == DocumentKind::Manual);
                        manual.map_or(Transition::Stay, |manual| {
                            Self::open(&nodes.texts, manual.title, manual.body)
                        })
                    }
                    Extra::Favourite(on) => {
                        self.game.set_favourite(!on);
                        Transition::Stay
                    }
                    Extra::More => ui.game_menu(&self.game),
                }
            }
            Focus::Choose => {
                nodes.choose.press(ui);
                Transition::Open(Box::new(GameChooser::new(ui, self.game.clone())))
            }
            Focus::Sections => {
                match nodes.sections.opens().cloned() {
                    Some(Opens::Viewer(at)) => {
                        let pictures = nodes.sections.shown_pictures().to_vec();
                        Transition::Push(Box::new(ImageViewer::new(pictures, at)))
                    }
                    Some(Opens::Link(name, address)) => {
                        Transition::Open(Box::new(LinkCard::new(name, address)))
                    }
                    Some(Opens::Reader(title, body)) => Self::open(&nodes.texts, title, body),
                    Some(Opens::Controls(device)) => Transition::Push(Box::new(
                        ControlsSheet::new(&self.game, &self.details, device),
                    )),
                    Some(Opens::Settings) => EmulatorSettingsPanel::new(ui, &self.game)
                        .map_or(Transition::Stay, |panel| Transition::Open(Box::new(panel))),
                    Some(Opens::Refetch) => {
                        ui.app().metadata().refetch(Scope::Game(self.game.clone()));
                        Transition::Stay
                    }
                    Some(Opens::Change) => {
                        Transition::Open(Box::new(GameChooser::new(ui, self.game.clone())))
                    }
                    Some(Opens::Nothing) | None => Transition::Stay,
                }
            }
        }
    }

    /// The reader of a text or of the pages of a manual; a link card for a manual online. Pages the
    /// reader cannot show (a PDF) are named with their place.
    fn open<U: Player + 'static>(
        texts: &Texts,
        title: String,
        body: DocumentBody,
    ) -> Transition<U> {
        const PICTURES: [&str; 6] = ["png", "jpg", "jpeg", "gif", "webp", "iff"];
        match body {
            DocumentBody::Text(text) => Transition::Push(Box::new(Reader::text(title, &text))),
            DocumentBody::Pages(pages)
                if !pages.is_empty()
                    && pages.iter().all(|page| {
                        (page.extension().and_then(|extension| extension.to_str())).is_some_and(
                            |extension| PICTURES.contains(&extension.to_ascii_lowercase().as_str()),
                        )
                    }) =>
            {
                Transition::Push(Box::new(Reader::pages(title, pages)))
            }
            DocumentBody::Pages(pages) => {
                let files: Vec<String> = (pages.iter())
                    .map(|page| page.display().to_string())
                    .collect();
                let note = format!("{}\n\n{}", texts.get(Word::PdfManual), files.join("\n"));
                Transition::Push(Box::new(Reader::text(title, &note)))
            }
            DocumentBody::Link(address) => {
                Transition::Open(Box::new(LinkCard::new(title, address)))
            }
        }
    }

    /// The previous or next game of the library's view, which replaces this page (`ux.md` 4, row 19).
    fn switch<U: DetailsHost + 'static>(&mut self, ui: &mut U, forward: bool) -> Transition<U> {
        let entries = ui.app().browser().view().get().entries().snapshot();
        let game_of = |entry: &Entry| match entry {
            Entry::Game(game) | Entry::Copy(game, _) => Some(game.clone()),
            Entry::Category(_) | Entry::All(_) => None,
        };
        let Some(at) =
            (entries.iter()).position(|entry| game_of(entry).as_ref() == Some(&self.game))
        else {
            return Transition::Stay;
        };
        let next = match forward {
            true => entries[at + 1..]
                .iter()
                .find_map(|entry| game_of(entry).filter(|game| *game != self.game)),
            false => entries[..at]
                .iter()
                .rev()
                .find_map(|entry| game_of(entry).filter(|game| *game != self.game)),
        };
        let Some(next) = next else {
            return Transition::Stay;
        };
        let details = ui.app().metadata().details(&next);
        let mut page = DetailsScreen::new(next, details);
        page.arriving = Some(forward);
        self.sliding = Some(forward);
        Transition::Replace(Box::new(page))
    }

    /// Focuses what lies under the pointer; true if something does.
    fn point<U: Player>(&mut self, ui: &mut U) -> bool {
        let (x, y) = self.pointer;
        let Some(nodes) = &mut self.nodes else {
            return false;
        };
        let scene = ui.scene();
        let on = |node: NodeId| {
            let [left, top, width, height] = canvas_area(scene, node);
            scene.get(node).is_some_and(|node| node.visible)
                && x >= left
                && x < left + width
                && y >= top
                && y < top + height
        };
        if nodes.back.contains(scene, (x, y)) {
            self.show_focus(ui, Focus::Back, None);
            return true;
        }
        let buttons = [&nodes.play]
            .into_iter()
            .chain(nodes.extras.iter().map(|(_, _, button)| button));
        let action = buttons.into_iter().position(|button| on(button.root()));
        if let Some(action) = action {
            self.action = action;
            self.set_focus(ui, Focus::Actions, None);
            return true;
        }
        if on(nodes.choose.root()) {
            self.set_focus(ui, Focus::Choose, None);
            return true;
        }
        if nodes.sections.point(ui, (x, y)) {
            let section = nodes.sections.focus();
            self.show_focus(ui, Focus::Sections, section);
            return true;
        }
        false
    }

    /// Checks the game and starts it: a dialog when it cannot start, else the launch screen.
    fn play<U: Player + 'static>(&mut self, ui: &mut U) -> Transition<U> {
        let Some(nodes) = &self.nodes else {
            return Transition::Stay;
        };
        nodes.play.press(ui);
        let request = nodes.request.clone();
        let cover = canvas_area(ui.scene(), nodes.cover.root());
        let app = ui.app().clone();
        let launcher = app.launcher();
        let texts = ui.texts();
        match launcher.check(&self.game) {
            LaunchCheck::Ok => {}
            LaunchCheck::RomMissing { needed, found } => {
                let machine = self.game.chosen().map_or_else(
                    || MachineProfile::A500.machine(),
                    |variant| variant.settings().machine(),
                );
                let lack = app.roms().set().lack(&machine);
                let dialog = RomDialog::new(texts, machine.model, &needed, &found, Some(&lack))
                    .dialog(texts, &app);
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
        Transition::Push(Box::new(LaunchScreen::new(launch, request, cover)))
    }
}

impl<U: DetailsHost + 'static> Screen<U> for DetailsScreen {
    fn root(&self) -> NodeId {
        self.nodes
            .as_ref()
            .map_or_else(NodeId::default, |nodes| nodes.root)
    }

    fn game(&self) -> Option<&Rc<Game>> {
        Some(&self.game)
    }

    /// The first time the page builds itself and comes in; back from the launch screen the cover
    /// returns to its place, the focus is on Play, and how the game ended is kept for `next`.
    fn enter(&mut self, ui: &mut U) {
        let Some(nodes) = &mut self.nodes else {
            self.build(ui);
            return;
        };
        ui.scene().node(nodes.cover.root()).visible = true;
        self.covered = false;
        if let Some(launch) = self.launch.take() {
            self.action = 0;
            self.set_focus(ui, Focus::Actions, None);
            if let LaunchPhase::Ended(outcome) = launch.phase().get() {
                self.ended = Some(outcome);
            }
        }
        self.start_slides(ui, Self::FIRST_SLIDE);
    }

    /// Covered by the launch screen, the page hides its cover, which the launch screen takes over;
    /// covered by a screen it opened, it stays as it is. Closing, the words fade and the cover flies
    /// back to its tile (`ux.md` 4, row 11); replaced by another game's page, it slides away (row 19).
    fn leave(&mut self, ui: &mut U) {
        self.shows.set(self.shows.get() + 1);
        let Some(nodes) = &self.nodes else {
            return;
        };
        if self.covered {
            return;
        }
        let cover = nodes.cover.root();
        if self.launch.is_some() {
            ui.scene().node(cover).visible = false;
            return;
        }
        if let Some(forward) = self.sliding {
            let away = if forward { -Self::SLIDE } else { Self::SLIDE };
            ui.animator().play(
                Timeline::new()
                    .tween(nodes.root, Target::Opacity(0.0), Animation::GameOut)
                    .tween(nodes.root, Target::X(away), Animation::GameOut),
            );
            return;
        }
        let mut way_out = Timeline::new()
            .tween(nodes.page, Target::Opacity(0.0), Animation::DetailsTextOut)
            .tween(
                nodes.backdrop.root(),
                Target::Opacity(0.0),
                Animation::DetailsTextOut,
            )
            .tween(
                nodes.header.root,
                Target::Opacity(0.0),
                Animation::DetailsTextOut,
            );
        way_out = match self.tile {
            // The cover lies in the page, which may be scrolled.
            Some(tile) => {
                let [_, _, width, height] = Self::COVER;
                let (x, y, scale) = placed_over(tile, width, height);
                way_out
                    .tween(cover, Target::X(x), Animation::DetailsCoverBack)
                    .tween(
                        cover,
                        Target::Y(y + self.scroll),
                        Animation::DetailsCoverBack,
                    )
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
        if self.slides.as_ref().is_some_and(Watch::take) {
            self.next_slide(ui);
        }
        let Some(nodes) = &mut self.nodes else {
            return;
        };
        nodes.backdrop.update(ui);
        nodes.cover.update(ui);
        for label in [
            &mut nodes.title,
            &mut nodes.facts,
            &mut nodes.rating,
            &mut nodes.description,
            &mut nodes.source,
            &mut nodes.unsure,
            &mut nodes.header.title,
        ]
        .into_iter()
        .chain(&mut nodes.chip_labels)
        {
            label.update(ui);
        }
        nodes.play.update(ui);
        nodes.choose.update(ui);
        nodes.header.play.update(ui);
        nodes.header.cover.update(ui);
        for (_, _, button) in &mut nodes.extras {
            button.update(ui);
        }
        nodes.sections.update(ui);
        if let Some(screen) = &mut nodes.screen
            && screen.picture.update(ui)
            && let Some(ambient) = screen.picture.ambient()
        {
            // Soft light in the picture's ambient colour around the screen.
            ui.scene()
                .node(screen.glow)
                .set_colour(Colour { a: 255, ..ambient });
        }
        if let Some(download) = &mut nodes.download {
            download.update(ui);
            let local = !download.is_shown();
            let scene = ui.scene();
            // The header's Play too: it starts only a game on a drive here.
            let header = nodes.header.play.root();
            for node in [nodes.play.root(), nodes.source_row, header]
                .into_iter()
                .chain(nodes.extras.iter().map(|(_, _, button)| button.root()))
            {
                if scene.get(node).is_some_and(|node| node.visible != local) {
                    scene.node(node).visible = local;
                }
            }
        }
    }

    /// The D-pad moves between the description, the buttons, the choose line and the sections' cards;
    /// A does what the focused element stands for; B returns to the grid, HOME to the library with
    /// Browse by; L and R show another game; MENU opens the Menu with the game's rows first.
    fn act(&mut self, action: &Action, ui: &mut U) -> Transition<U> {
        let on_play = self.focus == Focus::Actions && self.action == 0;
        let nodes = self.nodes.as_mut();
        if let Some(download) = nodes.and_then(|nodes| nodes.download.as_mut())
            && on_play
            && download.is_shown()
            && let transition @ (Transition::Stay | Transition::Open(_)) = download.act(action, ui)
        {
            return transition;
        }
        match action {
            Action::Accept => self.accept(ui),
            Action::Back | Action::Home => Transition::Pop,
            Action::Menu => ui.game_menu(&self.game),
            Action::Search => {
                self.covered = true;
                ui.search()
            }
            Action::Favourite => {
                self.game.set_favourite(!self.game.favourite());
                Transition::Stay
            }
            Action::PreviousSection => self.switch(ui, false),
            Action::NextSection => self.switch(ui, true),
            Action::Up | Action::Down => {
                self.step(ui, *action == Action::Down);
                Transition::Stay
            }
            Action::Left | Action::Right => {
                self.sideways(ui, *action == Action::Right);
                Transition::Stay
            }
            Action::Wheel(notches) => {
                for _ in 0..notches.unsigned_abs() {
                    self.step(ui, *notches < 0);
                }
                Transition::Stay
            }
            Action::Point(x, y) => {
                self.pointer = (*x, *y);
                self.point(ui);
                Transition::Stay
            }
            Action::Click => {
                let on_header = self.scroll > 0.0
                    && self.nodes.as_ref().is_some_and(|nodes| {
                        let scene = ui.scene();
                        let play = nodes.header.play.root();
                        let [x, y, width, height] = canvas_area(scene, play);
                        let (px, py) = self.pointer;
                        scene.get(play).is_some_and(|play| play.visible)
                            && px >= x
                            && px < x + width
                            && py >= y
                            && py < y + height
                    });
                if on_header {
                    self.play(ui)
                } else if self.point(ui) {
                    self.accept(ui)
                } else {
                    Transition::Stay
                }
            }
            _ => Transition::Pass,
        }
    }

    fn hints(&self) -> Vec<Hint> {
        let [play, download, open, back, games, menu] = self.words;
        // An online-only game shows the download button in Play's place.
        let online = (self.nodes.as_ref())
            .and_then(|nodes| nodes.download.as_ref())
            .is_some_and(DownloadButton::is_shown);
        let accept = match self.focus {
            Focus::Back => back,
            Focus::Actions if self.action == 0 && online => download,
            Focus::Actions if self.action == 0 => play,
            _ => open,
        };
        [
            (Action::Accept, accept),
            (Action::Back, back),
            (Action::PreviousSection, games),
            (Action::NextSection, games),
            (Action::Menu, menu),
        ]
        .map(|(action, label)| Hint { action, label })
        .to_vec()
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
        Cover, Disk, DiskImage, FileRef, FloppySet, GameId, GameKey, GameRow, Hashes, Kickstart,
        KickstartRom, Kind, Media, MetadataState, ParsedName, RelPath, RomIdentity, RomRole,
        Source, SourceId, StickId, Timestamp, TitleKey, VariantRow, Year,
    };

    use super::*;
    use crate::anim::Animator;
    use crate::bind::Frames;
    use crate::screen::tests::{TestHost, finish};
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
            launch.display_released(Vec::new());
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

    impl DetailsHost for TestPlayer {
        fn game_menu(&mut self, _: &Rc<Game>) -> Transition<TestPlayer> {
            Transition::Stay
        }

        fn search(&mut self) -> Transition<TestPlayer> {
            Transition::Stay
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
            if matches!(node.kind, NodeKind::Rect(_) | NodeKind::Shape(_))
                && node.colour() == Some(theme::TEXT)
            {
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
        let accept = Screen::<TestPlayer>::hints(&screen)
            .into_iter()
            .find(|hint| hint.action == Action::Accept);
        assert_eq!(accept.unwrap().label, "Download and play");
        let nodes = screen.nodes.as_ref().unwrap();
        let (play, source) = (nodes.play.root(), nodes.source_row);
        let header = nodes.header.play.root();
        assert!(!player.scene().get(play).unwrap().visible);
        assert!(!player.scene().get(source).unwrap().visible);
        assert!(!player.scene().get(header).unwrap().visible, "no Play");
        // Once the texts are made and the fades are over, no words lie over others or an icon.
        let drawn = |screen: &mut DetailsScreen, player: &mut TestPlayer| {
            for _ in 0..2 {
                player.host.kit.run();
                Screen::<TestPlayer>::update(screen, player);
            }
            finish(&mut player.host.kit);
            player.scene().overlapping_texts()
        };
        assert_eq!(drawn(&mut screen, &mut player), []);

        for (progress, phase) in [
            (0.0, arl_model::DownloadPhase::Downloading),
            (1.0, arl_model::DownloadPhase::Adding),
        ] {
            copy.set_availability(arl_model::Availability::Downloading { progress, phase });
            app.pump(Duration::ZERO);
            assert_eq!(drawn(&mut screen, &mut player), [], "{phase:?}");
        }
        assert!(!player.scene().get(header).unwrap().visible, "no Play");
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
        assert!(player.scene().get(header).unwrap().visible);
        assert_eq!(drawn(&mut screen, &mut player), []);
        let started = Screen::<TestPlayer>::next(&mut screen, &mut player);
        assert!(
            matches!(started, Transition::Open(_)),
            "Play was pressed: no ROM, so the ROM dialog"
        );
        let again = Screen::<TestPlayer>::next(&mut screen, &mut player);
        assert!(matches!(again, Transition::Stay));
    }

    #[test]
    fn the_back_button_is_above_the_page_and_goes_back() {
        let mut player = TestPlayer::new("navigation-details-back");
        let game = player.add_game("Nebula Run", "Games/Nebula Run/Disk1.adf", &[]);
        let mut screen = DetailsScreen::new(game.clone(), Details::new(*game.id()));
        Screen::<TestPlayer>::enter(&mut screen, &mut player);
        let mut act = |screen: &mut DetailsScreen, action| {
            Screen::<TestPlayer>::act(screen, &action, &mut player)
        };
        // Without a description the buttons are the top of the page: Up reaches the Back button.
        assert_eq!(screen.focus, Focus::Actions);
        act(&mut screen, Action::Up);
        assert_eq!(screen.focus, Focus::Back);
        assert_eq!(Screen::<TestPlayer>::hints(&screen)[0].label, "Back");
        act(&mut screen, Action::Down);
        assert_eq!(screen.focus, Focus::Actions);
        act(&mut screen, Action::Up);
        assert!(matches!(act(&mut screen, Action::Accept), Transition::Pop));
        // A click on it, where the screens with a parent have it.
        let (x, y) = BackButton::PLACE;
        act(&mut screen, Action::Point(x + 10.0, y + 10.0));
        assert_eq!(screen.focus, Focus::Back);
        assert!(matches!(act(&mut screen, Action::Click), Transition::Pop));
        // The compact header starts after it.
        let header = &screen.nodes.as_ref().unwrap().header;
        let cover = player.scene().get(header.cover.root()).unwrap().x;
        assert!(cover >= x + BackButton::SIZE);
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
        let chips: Vec<&str> = nodes
            .chip_words
            .iter()
            .map(|(_, words)| words.as_str())
            .collect();
        assert_eq!(
            chips,
            ["A500 · OCS", "2 players together", "1 disk", "Joystick"]
        );
        let source = nodes.source.text();
        assert!(source.contains("GAMES-1 › Games/Nebula Run"), "{source}");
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

        // A text under a licence names its source and the licence.
        let wikipedia = arl_model::ProviderId("wikipedia".into());
        let licence = Some("CC BY-SA 4.0".to_string());
        screen.details.credits().push(arl_model::Credit {
            provider: wikipedia.clone(),
            name: "Wikipedia".into(),
            licence: licence.clone(),
            address: None,
        });
        screen.details.set_description(Some(arl_model::Sourced {
            value: arl_model::Text {
                language: None,
                text: "Nebula Run is a shooter of 1991.".into(),
                licence,
                address: Some("https://en.wikipedia.org/wiki/Nebula_Run".into()),
            },
            provider: wikipedia,
            fetched: arl_model::Timestamp(0),
        }));
        Screen::<TestPlayer>::update(&mut screen, &mut player);
        let credit = screen.nodes.as_ref().unwrap().credit.text();
        assert_eq!(credit, "From Wikipedia, CC BY-SA 4.0");
    }

    /// The page in a `Ui` on a headless display (T52): what it opens are the real panels.
    mod full {
        use arl_model::{
            Candidate, Chipset, ControlLine, Document, DocumentKind, Image, KnownId, Link, Rating,
            Review, SettingKey, SettingOrigin, SettingValue, SlaveInfo, Variant, Video,
            WhdloadPackage, WhdloadPacking,
        };

        use super::*;
        use crate::screen::Overlay;
        use crate::screen::details_sections::Kind as Section;
        use crate::screen::settings::tests::Bench;
        use crate::widget::download_button::tests::game_row;

        /// "Nebula Run" on GAMES-2 as three floppy disks (an A500 by default) and as a WHDLoad
        /// archive that needs AGA; the WHDLoad copy is chosen.
        fn two_copies(app: &App) -> (Rc<Game>, Rc<Variant>, Rc<Variant>) {
            let stick = SourceId::Stick(StickId([9; 16]));
            app.library().sources().push(Source::new(
                stick.clone(),
                SourceKind::Stick,
                "GAMES-2".into(),
                Some(Path::new("/nowhere").into()),
                None,
            ));
            let file = |path: &str| FileRef {
                source: stick.clone(),
                path: RelPath::new(path),
                inner: Vec::new(),
                size: 901_120,
                mtime: Timestamp(1_700_000_000),
            };
            let disks = (0..3)
                .map(|n| Disk {
                    file: file(&format!("Games/Nebula Run/Disk{}.adf", n + 1)),
                    image: DiskImage::Adf,
                    index: n,
                    label: None,
                    volume_name: None,
                    bootable: n == 0,
                    hashes: Hashes::default(),
                })
                .collect();
            let row = |id, media, settings| VariantRow {
                id: VariantId(id),
                source: stick.clone(),
                folder: RelPath::new("Games/Nebula Run"),
                media,
                name: ParsedName::default(),
                languages: Arc::new([]),
                licence: None,
                hashes_known: true,
                embedded_ids: Vec::new(),
                settings,
            };
            let floppies = Media::Floppies(FloppySet {
                disks,
                save_disks: Vec::new(),
                total: Some(3),
            });
            let whdload = Media::Whdload(WhdloadPackage {
                file: file("Games/Nebula Run/NebulaRun.lha"),
                packed: WhdloadPacking::Lha,
                slaves: vec![SlaveInfo {
                    name: "NebulaRun.slave".into(),
                    needs_aga: true,
                    needs_68020: true,
                    title: None,
                }],
                hashes: Hashes::default(),
            });
            let aga = vec![(
                SettingOrigin::Guessed,
                vec![(SettingKey::Chipset, SettingValue::Chipset(Chipset::Aga))],
            )];
            let library = app.library();
            let (game, floppies) = library.add(row(950, floppies, Vec::new()), game_row());
            let (_, whdload) = library.add(row(951, whdload, aga), game_row());
            game.choose(&whdload);
            (game, floppies, whdload)
        }

        fn page(bench: &mut Bench, game: &Rc<Game>, details: &Rc<Details>) -> DetailsScreen {
            let mut screen = DetailsScreen::new(game.clone(), details.clone());
            Screen::<Ui>::enter(&mut screen, &mut bench.ui);
            screen
        }

        fn nodes(screen: &DetailsScreen) -> &Nodes {
            screen.nodes.as_ref().unwrap()
        }

        fn extras(screen: &DetailsScreen) -> Vec<Extra> {
            (nodes(screen).extras.iter())
                .map(|(extra, ..)| *extra)
                .collect()
        }

        fn image(name: &str, kind: ImageKind) -> Image {
            Image {
                path: Path::new("/nowhere").join(name).into(),
                width: 320,
                height: 256,
                kind,
            }
        }

        /// The details of every kind the sections show.
        fn fill(details: &Details) {
            details
                .images()
                .push(image("title.png", ImageKind::TitleScreen));
            details.images().push(image("shot.png", ImageKind::InGame));
            details.images().push(image("back.png", ImageKind::BoxBack));
            details.videos().push(Video {
                title: "Longplay".into(),
                source: "YouTube".into(),
                address: "https://www.youtube.com/watch?v=x".into(),
                preview: None,
                seconds: Some(752),
            });
            details.controls().push(ControlLine {
                device: ControlDevice::Keyboard,
                input: "Space".into(),
                action: "Smart bomb".into(),
            });
            details.documents().push(Document {
                kind: DocumentKind::Manual,
                title: "Nebula Run manual".into(),
                body: DocumentBody::Text("Load the game from disk 1.".into()),
            });
            details.ratings().push(Rating {
                provider: arl_model::ProviderId("lemon".into()),
                score: 4.3,
                votes: Some(128),
            });
            details.reviews().push(Review {
                source: "Amiga Format".into(),
                issue: Some("Issue 27".into()),
                date: None,
                score_text: None,
                score: Some(87),
                excerpt: Some("A fine blast.".into()),
                body: DocumentBody::Link("https://example.org/review".into()),
            });
            details.links().push(Link {
                name: "Hall of Light".into(),
                address: "https://amiga.abime.net/games/view/1535".into(),
            });
        }

        #[test]
        fn sections_without_data_are_absent() {
            let mut bench = Bench::new("t52-sections");
            let (game, ..) = two_copies(&bench.app());
            let details = Details::new(*game.id());
            let mut screen = page(&mut bench, &game, &details);
            assert_eq!(
                nodes(&screen).sections.kinds(),
                [Section::Disks, Section::About]
            );
            assert_eq!(
                extras(&screen),
                [Extra::Version, Extra::Favourite(false), Extra::More]
            );
            assert!(nodes(&screen).rating.text().is_empty());
            assert!(
                !bench
                    .ui
                    .scene()
                    .get(nodes(&screen).choose.root())
                    .unwrap()
                    .visible
            );

            fill(&details);
            game.set_rating(Some(4.3));
            bench.pass(&mut screen);
            assert_eq!(
                nodes(&screen).sections.kinds(),
                [
                    Section::Images,
                    Section::Videos,
                    Section::Controls,
                    Section::Disks,
                    Section::Reviews,
                    Section::Documents,
                    Section::About
                ]
            );
            assert_eq!(
                extras(&screen),
                [
                    Extra::Version,
                    Extra::Controls,
                    Extra::Manual,
                    Extra::Favourite(false),
                    Extra::More
                ]
            );
            assert!(nodes(&screen).rating.text().contains("4.3 · 128 ratings"));
            let sections = &nodes(&screen).sections;
            assert!(sections.texts(Section::Videos)[0].contains("12:32"));
            assert!(sections.texts(Section::Controls)[0].contains("Space → Smart bomb"));
            let reviews = sections.texts(Section::Reviews);
            assert!(
                reviews[0].contains("★★★★☆") && reviews[1].contains("87 %"),
                "{reviews:?}"
            );
            let about = sections.texts(Section::About);
            for button in ["Hall of Light", "Refetch info", "Wrong game? Change…"] {
                assert!(
                    about.iter().any(|card| card == button),
                    "{button} in {about:?}"
                );
            }
            // The screenshots first, the title screen next, the box back last.
            let pictures = sections.shown_pictures();
            assert!(pictures[0].ends_with("shot.png") && pictures[2].ends_with("back.png"));

            details.videos().replace_all(Vec::new());
            details.reviews().replace_all(Vec::new());
            details.ratings().replace_all(Vec::new());
            details.documents().replace_all(Vec::new());
            bench.pass(&mut screen);
            assert_eq!(
                nodes(&screen).sections.kinds(),
                [
                    Section::Images,
                    Section::Controls,
                    Section::Disks,
                    Section::About
                ]
            );
            assert!(!extras(&screen).contains(&Extra::Manual));
        }

        #[test]
        fn the_screen_shows_the_screenshots_one_after_the_other() {
            let mut bench = Bench::new("t52-slides");
            let (game, ..) = two_copies(&bench.app());
            let details = Details::new(*game.id());
            fill(&details);
            let mut screen = page(&mut bench, &game, &details);
            let slides = nodes(&screen).screen.as_ref().expect("1920 wide");
            assert_eq!(slides.pictures.len(), 2, "screenshot and title screen");
            assert_eq!(screen.slide, 0);
            let start = std::time::Instant::now();
            for after in [0, 1600, 1700, 6800] {
                let now = start + std::time::Duration::from_millis(after);
                let ui = &mut bench.ui;
                let mut scene = std::mem::take(ui.scene());
                ui.animator().advance(now, &mut scene);
                *ui.scene() = scene;
                Screen::<Ui>::update(&mut screen, ui);
            }
            assert_eq!(screen.slide, 0, "back to the first after the second");
            Screen::<Ui>::leave(&mut screen, &mut bench.ui);
            assert_eq!(screen.shows.get(), 1, "the timers of the page are void");
        }

        #[test]
        fn choosing_a_version_changes_play_chips_and_disks() {
            let mut bench = Bench::new("t52-versions");
            let app = bench.app();
            let (game, floppies, _) = two_copies(&app);
            let details = Details::new(*game.id());
            let mut screen = page(&mut bench, &game, &details);
            let version = |screen: &DetailsScreen| nodes(screen).extras[0].1.clone();
            assert!(
                nodes(&screen)
                    .chip_words
                    .contains(&(Icon::Computer, "A1200 · AGA".to_owned()))
            );
            assert!(
                nodes(&screen)
                    .chip_words
                    .contains(&(Icon::HardDrive, "WHDLoad".to_owned()))
            );
            assert_eq!(version(&screen), "WHDLoad · AGA");
            let disks = || nodes(&screen).sections.texts(Section::Disks).join(" ");
            assert!(disks().contains("WHDLoad archive (LHA)"), "{}", disks());
            // Play starts the chosen copy: it needs another Kickstart for each.
            let needed = || match app.launcher().check(&game) {
                LaunchCheck::RomMissing { needed, .. } => needed,
                check => panic!("{check:?}"),
            };
            let before = needed();

            let mut list = VersionList::new(&mut bench.ui, game.clone());
            let rows = list.rows();
            assert_eq!(rows.len(), 2);
            assert!(rows.iter().all(|(_, place, _)| place.contains("GAMES-2")));
            list.focus_row(&mut bench.ui, "Floppy disks · A500");
            assert!(matches!(
                Overlay::<Ui>::act(&mut list, &Action::Accept, &mut bench.ui),
                Transition::Close
            ));
            assert_eq!(game.chosen(), Some(floppies));
            bench.pass(&mut screen);
            let chips = &nodes(&screen).chip_words;
            assert!(
                chips.contains(&(Icon::Computer, "A500 · OCS".to_owned()))
                    && chips.contains(&(Icon::Disk, "3 disks".to_owned()))
            );
            assert_eq!(version(&screen), "Floppy disks · OCS");
            assert!(
                nodes(&screen)
                    .source
                    .text()
                    .contains("3 floppy disks (ADF)")
            );
            let disks = nodes(&screen).sections.texts(Section::Disks).join(" ");
            assert!(
                disks.contains("Disk 1 · Disk1.adf · DF0") && disks.contains("Disk 3"),
                "{disks}"
            );
            assert_ne!(needed(), before);
        }

        #[test]
        fn an_override_shows_your_setting_as_its_origin() {
            let mut bench = Bench::new("t52-override");
            let (game, ..) = two_copies(&bench.app());
            let details = Details::new(*game.id());
            let mut screen = page(&mut bench, &game, &details);
            let ui = &mut bench.ui;
            let mut panel = EmulatorSettingsPanel::new(ui, &game).expect("a chosen copy");
            let row = |panel: &EmulatorSettingsPanel, text: &str| {
                (panel.rows().into_iter())
                    .find(|row| row.0 == text)
                    .unwrap()
            };
            assert_eq!(row(&panel, "Chipset").1, "AGA · guessed");
            assert!(!row(&panel, "Kickstart").1.contains("your setting"));
            assert!(!row(&panel, "Reset to automatic").2, "nothing to reset");

            panel.focus_row(ui, "Kickstart");
            Overlay::<Ui>::act(&mut panel, &Action::Accept, ui);
            assert!(panel.rows().iter().any(|row| row.0 == "3.1"));
            panel.focus_row(ui, "1.3");
            Overlay::<Ui>::act(&mut panel, &Action::Accept, ui);
            bench.ui.app().pump(std::time::Duration::from_millis(50));
            Overlay::<Ui>::update(&mut panel, &mut bench.ui);
            assert_eq!(row(&panel, "Kickstart").1, "1.3 · your setting");
            bench.pass(&mut screen);
            let disks = nodes(&screen).sections.texts(Section::Disks).join(" ");
            assert!(disks.contains("Kickstart: 1.3 · your setting"), "{disks}");

            let ui = &mut bench.ui;
            panel.focus_row(ui, "Reset to automatic");
            Overlay::<Ui>::act(&mut panel, &Action::Accept, ui);
            Overlay::<Ui>::update(&mut panel, ui);
            assert!(!row(&panel, "Kickstart").1.contains("your setting"));
        }

        #[test]
        fn down_goes_section_by_section_and_a_opens_the_card() {
            let mut bench = Bench::new("t52-moves");
            let (game, ..) = two_copies(&bench.app());
            let details = Details::new(*game.id());
            fill(&details);
            let mut screen = page(&mut bench, &game, &details);
            let ui = &mut bench.ui;
            let mut act =
                |screen: &mut DetailsScreen, action| Screen::<Ui>::act(screen, &action, ui);
            // Images, Videos, Controls, Disks, Reviews, Documents, About.
            assert!(matches!(act(&mut screen, Action::Down), Transition::Stay));
            assert_eq!(screen.focus, Focus::Sections);
            assert!(screen.scroll > 0.0, "the first section comes up");
            assert!(matches!(
                act(&mut screen, Action::Accept),
                Transition::Push(_)
            ));
            act(&mut screen, Action::Right);
            act(&mut screen, Action::Down);
            assert!(
                matches!(act(&mut screen, Action::Accept), Transition::Open(_)),
                "a link card"
            );
            act(&mut screen, Action::Down);
            assert!(
                matches!(act(&mut screen, Action::Accept), Transition::Push(_)),
                "controls"
            );
            act(&mut screen, Action::Down);
            assert!(
                matches!(act(&mut screen, Action::Accept), Transition::Open(_)),
                "settings"
            );
            act(&mut screen, Action::Down);
            act(&mut screen, Action::Right);
            assert!(
                matches!(act(&mut screen, Action::Accept), Transition::Open(_)),
                "a review online"
            );
            act(&mut screen, Action::Down);
            assert!(
                matches!(act(&mut screen, Action::Accept), Transition::Push(_)),
                "the reader"
            );
            act(&mut screen, Action::Down);
            act(&mut screen, Action::Down);
            assert_eq!(
                nodes(&screen).sections.focus(),
                Some(6),
                "About is the last"
            );
            for _ in 0..7 {
                act(&mut screen, Action::Up);
            }
            assert_eq!((screen.focus, screen.scroll), (Focus::Actions, 0.0));
            // Right goes along the buttons; the star marks the favourite.
            for _ in 0..4 {
                act(&mut screen, Action::Right);
            }
            assert_eq!(screen.action, 4);
            act(&mut screen, Action::Accept);
            assert!(game.favourite());
            assert!(matches!(act(&mut screen, Action::Home), Transition::Pop));
            assert!(matches!(
                act(&mut screen, Action::Menu),
                Transition::Open(_)
            ));
            assert!(matches!(
                act(&mut screen, Action::Search),
                Transition::Push(_)
            ));
        }

        #[test]
        fn l_and_r_show_the_neighbours_in_the_view_and_an_unsure_match_can_be_chosen() {
            let mut bench = Bench::new("t52-neighbours");
            let app = bench.app();
            let (game, ..) = two_copies(&app);
            let mut other = game_row();
            (other.id, other.title, other.sort_title) = (GameId(960), "Zool".into(), "zool".into());
            other.key = GameKey::Title {
                key: TitleKey::of("Zool"),
                year: None,
                kind: Kind::Game,
            };
            let mut copy = crate::widget::download_button::tests::copy_row(
                960,
                SourceId::Stick(StickId([9; 16])),
                "Games/Zool/Zool.hdf",
            );
            copy.hashes_known = true;
            app.library().add(copy, other);
            bench.ui.app().pump(std::time::Duration::from_millis(50));
            let details = app.metadata().details(&game);
            let mut screen = page(&mut bench, &game, &details);
            let ui = &mut bench.ui;
            assert!(matches!(
                Screen::<Ui>::act(&mut screen, &Action::PreviousSection, ui),
                Transition::Stay
            ));
            assert!(matches!(
                Screen::<Ui>::act(&mut screen, &Action::NextSection, ui),
                Transition::Replace(_)
            ));

            // Unsure: the line with Choose shows below the source line and opens the chooser. The
            // candidates come once the stored details are read.
            for _ in 0..100 {
                if details.state() == arl_model::DetailsState::Ready {
                    break;
                }
                bench.pass(&mut screen);
            }
            game.set_match_state(MatchState::Unsure);
            details.candidates().replace_all(vec![Candidate {
                known: KnownId("hol:1535".into()),
                title: "Nebula Run".into(),
                year: Some(Year(1991)),
                publisher: Some("Orbit Works".into()),
                cover: Cover::default(),
            }]);
            bench.pass(&mut screen);
            assert!(
                bench
                    .ui
                    .scene()
                    .get(nodes(&screen).choose.root())
                    .unwrap()
                    .visible
            );
            let ui = &mut bench.ui;
            Screen::<Ui>::act(&mut screen, &Action::Down, ui);
            assert_eq!(screen.focus, Focus::Choose);
            assert!(matches!(
                Screen::<Ui>::act(&mut screen, &Action::Accept, ui),
                Transition::Open(_)
            ));
            let mut chooser = GameChooser::new(ui, game.clone());
            let rows = chooser.rows();
            assert!(
                rows.iter()
                    .any(|row| row.0 == "Nebula Run" && row.1 == "1991 · Orbit Works")
            );
            assert!(rows.iter().any(|row| row.0 == "None of these"));
            chooser.focus_row(ui, "Nebula Run");
            assert!(matches!(
                Overlay::<Ui>::act(&mut chooser, &Action::Accept, ui),
                Transition::Close
            ));
            assert!(matches!(
                game.match_state(),
                MatchState::Sure {
                    method: arl_model::MatchMethod::User,
                    ..
                }
            ));
        }
    }
}
