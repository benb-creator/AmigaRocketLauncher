//! The sections of the details page below its first view (`ux.md` 2.5): screenshots and images,
//! videos, controls, disks and settings, ratings and reviews, manual and instructions, about.
//!
//! The page describes the sections it should show as data; `Sections` makes them again only when
//! that description changed. A section without data is left out. Each section is a heading over a
//! row of cards; A on a card opens what the card shows (`Opens`).

use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use arl_media::Colour;
use arl_media::text::{Fit, TextStyle};
use arl_model::{
    CategoryName, ControlDevice, Details, DiskImage, DocumentBody, DocumentKind, FileRef, Game,
    GenreId, Image, ImageKind, Media, PartialDate, SettingKey, SettingOrigin, Source, SourceKind,
    Variant, WhdloadPacking,
};
use arl_observable::List;

use crate::anim::{Animation, Target};
use crate::screen::emulator_settings::SettingNames;
use crate::screen::library::Captions;
use crate::text::{Label, Picture, Stage};
use crate::texts::{Texts, Word};
use crate::texture::{ImagePriority, ImageRequest, ImageSource, ImageState};
use crate::widget::button::{CLEAR, Ring, add_plate, set_area, set_position};
use crate::{NodeId, NodeKind, Recipe, theme};

/// What A on a card opens.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Opens {
    /// The image viewer at this picture of `Sections::pictures`.
    Viewer(usize),
    /// A page elsewhere: its name and address.
    Link(String, String),
    /// A text or the pages of a manual.
    Reader(String, DocumentBody),
    /// The controls sheet on this device's tab.
    Controls(Option<ControlDevice>),
    Settings,
    Refetch,
    Change,
    /// An information card.
    Nothing,
}

/// The kinds of sections, in their order on the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Images,
    Videos,
    Controls,
    Disks,
    Reviews,
    Documents,
    About,
}

/// How a text line of a card looks.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Look {
    Title,
    Plain,
    Dim,
    Body,
    Stars,
    Score,
    /// A value the user chose.
    Accent,
}

impl Look {
    fn style(self) -> (TextStyle, Colour) {
        match self {
            Look::Title => (theme::LABEL, theme::TEXT),
            Look::Plain => (theme::META, theme::TEXT),
            Look::Dim => (theme::META, theme::TEXT_DIM),
            Look::Body => (theme::BODY, theme::TEXT),
            Look::Stars => (theme::LABEL, theme::ACCENT),
            Look::Score => (theme::HEADING, theme::ACCENT),
            Look::Accent => (theme::META, theme::ACCENT),
        }
    }
}

/// A text of a card: in which column, how it looks, and at most how many lines.
#[derive(Clone, Debug, PartialEq)]
struct Line {
    text: String,
    look: Look,
    lines: usize,
    column: usize,
}

/// What a card shows. A width of 0 fits the card to its one text (the buttons of About).
#[derive(Clone, Debug, PartialEq)]
struct CardData {
    width: f32,
    height: f32,
    /// An image across the card's top, and how high it is.
    picture: Option<(Arc<Path>, f32)>,
    lines: Vec<Line>,
    opens: Opens,
}

impl CardData {
    fn new(width: f32, height: f32, opens: Opens) -> CardData {
        CardData {
            width,
            height,
            picture: None,
            lines: Vec::new(),
            opens,
        }
    }

    fn line(mut self, text: impl Into<String>, look: Look, lines: usize) -> CardData {
        self.lines.push(Line {
            text: text.into(),
            look,
            lines,
            column: 0,
        });
        self
    }

    /// A line in the right half of a wide card.
    fn right(mut self, text: impl Into<String>, look: Look) -> CardData {
        self.lines.push(Line {
            text: text.into(),
            look,
            lines: 1,
            column: 1,
        });
        self
    }

    fn picture(mut self, path: Arc<Path>, height: f32) -> CardData {
        self.picture = Some((path, height));
        self
    }
}

/// What a section shows.
#[derive(Clone, Debug, PartialEq)]
struct Part {
    kind: Kind,
    heading: String,
    /// Lines above the cards (About's facts).
    facts: Vec<String>,
    cards: Vec<CardData>,
}

/// What the page knows of the game, for its sections.
pub(crate) struct Content<'a> {
    pub game: &'a Game,
    pub variant: Option<&'a Variant>,
    pub details: &'a Details,
    pub texts: &'a Texts,
    pub captions: &'a Captions,
    pub sources: &'a [Rc<Source>],
    /// The width of the row of cards.
    pub width: f32,
}

/// A card on the page: a plate with an image and texts, and a ring while it has the focus.
struct Card {
    root: NodeId,
    ring: Ring,
    picture: Option<(Picture, [f32; 4])>,
    labels: Vec<Label>,
    width: f32,
    opens: Opens,
}

impl Card {
    const PADDING: f32 = 20.0;
    const GAP: f32 = 24.0;

    fn new(stage: &mut impl Stage, parent: NodeId, x: f32, data: &CardData) -> Card {
        let scene = stage.scene();
        let root = scene.add(parent, NodeKind::Group);
        let plate = add_plate(scene, root, theme::SURFACE, [0.0; 4], theme::RADIUS_BUTTON);
        let ring = Ring::new(
            scene,
            root,
            CLEAR,
            theme::RING_WIDTH,
            theme::RADIUS_BUTTON + theme::RING_GAP + theme::RING_WIDTH,
        );
        let mut card = Card {
            root,
            ring,
            picture: None,
            labels: Vec::new(),
            width: data.width,
            opens: data.opens.clone(),
        };
        let mut top = 0.0;
        if let Some((path, height)) = &data.picture {
            let area = [0.0, 0.0, data.width, *height];
            let mut picture = Picture::new(stage.scene(), root, data.width, *height);
            let request = ImageRequest {
                source: ImageSource::File {
                    path: path.clone(),
                    version: 0,
                },
                // Screenshots are small: up to 400 pixels they are drawn sharp.
                recipe: Recipe::Fit {
                    width: 400,
                    height: 300,
                },
                priority: ImagePriority::Visible,
            };
            picture.show(stage, request, None);
            card.picture = Some((picture, area));
            top = *height;
        }
        let columns = 1 + data.lines.iter().map(|line| line.column).max().unwrap_or(0);
        let inner = if data.width > 0.0 {
            (data.width - 2.0 * Self::PADDING - (columns - 1) as f32 * Self::GAP) / columns as f32
        } else {
            f32::INFINITY
        };
        let mut tops = vec![top + Self::PADDING * f32::from(!data.lines.is_empty()); columns];
        for line in &data.lines {
            let (style, colour) = line.look.style();
            let fit = Fit {
                width: inner,
                lines: line.lines,
                ..Fit::default()
            };
            let scene = stage.scene();
            let mut label = Label::new(scene, root, style, fit);
            label.set_colour(scene, colour);
            label.set_text(stage, &line.text, None);
            let x = Self::PADDING + line.column as f32 * (inner + Self::GAP);
            set_position(stage.scene(), label.root(), x, tops[line.column]);
            tops[line.column] += label.size().1 + 4.0;
            if card.width == 0.0 {
                card.width = label.size().0 + 2.0 * Self::PADDING;
            }
            card.labels.push(label);
        }
        let height = data.height;
        let scene = stage.scene();
        set_area(scene, root, [x, 0.0, card.width, height]);
        set_area(scene, plate, [0.0, 0.0, card.width, height]);
        // The buttons of About: their one line in the middle.
        if data.width == 0.0
            && let Some(label) = card.labels.first()
        {
            let y = (height - label.size().1) / 2.0;
            set_position(scene, label.root(), Self::PADDING, y);
        }
        let gap = theme::RING_GAP + theme::RING_WIDTH;
        card.ring.set_area(
            scene,
            [-gap, -gap, card.width + 2.0 * gap, height + 2.0 * gap],
        );
        card
    }

    /// The ring shows and the card grows a little (`ux.md` 1.5, 4 row 17).
    fn set_focus(&self, stage: &mut impl Stage, focused: bool) {
        let (colour, scale) = match focused {
            true => (theme::TEXT, theme::BUTTON_FOCUS_SCALE),
            false => (CLEAR, 1.0),
        };
        self.ring.set_colour(stage.scene(), colour);
        stage
            .animator()
            .animate(self.root, Target::Scale(scale), Animation::ControlFocus);
    }

    /// Shows texts and the image once ready; the image keeps its shape inside its area.
    fn update(&mut self, stage: &mut impl Stage) {
        for label in &mut self.labels {
            label.update(stage);
        }
        if let Some((picture, [x, y, width, height])) = &mut self.picture
            && picture.update(stage)
            && let Some(ImageState::Ready(texture)) = picture.state()
        {
            let scale = (*width / texture.width as f32).min(*height / texture.height as f32);
            let (shown_width, shown_height) =
                (texture.width as f32 * scale, texture.height as f32 * scale);
            let scene = stage.scene();
            picture.set_size(scene, shown_width, shown_height);
            set_position(
                scene,
                picture.root(),
                *x + (*width - shown_width) / 2.0,
                *y + (*height - shown_height) / 2.0,
            );
        }
    }
}

/// A section on the page.
struct Section {
    kind: Kind,
    root: NodeId,
    labels: Vec<Label>,
    /// Holds the cards; moves left so that the focused card shows.
    row: NodeId,
    cards: Vec<Card>,
    /// Of the section's top, in the sections' group.
    top: f32,
    focus: usize,
}

/// The sections of the page, in a group of the page.
pub(crate) struct Sections {
    root: NodeId,
    shown: Vec<Part>,
    list: Vec<Section>,
    /// The pictures of the images section, in its order.
    pictures: Vec<Arc<Path>>,
    focus: Option<usize>,
    width: f32,
}

impl Sections {
    /// From a section's top to its cards; below the cards to the next section.
    const HEADING: f32 = 56.0;
    const BELOW: f32 = 64.0;
    const CARD_GAP: f32 = 24.0;
    const THUMB: (f32, f32) = (320.0, 240.0);
    /// Controls and disks: lines shown on a card.
    const CONTROL_LINES: usize = 6;

    pub(crate) fn new(stage: &mut impl Stage, parent: NodeId) -> Sections {
        let root = stage.scene().add(parent, NodeKind::Group);
        Sections {
            root,
            shown: Vec::new(),
            list: Vec::new(),
            pictures: Vec::new(),
            focus: None,
            width: 0.0,
        }
    }

    pub(crate) fn root(&self) -> NodeId {
        self.root
    }

    /// The pictures of a game in the order of the page: screenshots, title screen, then the
    /// others (box back, disks, maps).
    pub(crate) fn pictures(details: &Details) -> Vec<Image> {
        let mut images = details.images().snapshot();
        images.sort_by_key(|image| match image.kind {
            ImageKind::InGame => 0,
            ImageKind::TitleScreen => 1,
            ImageKind::BoxBack => 2,
            ImageKind::Disk => 3,
            ImageKind::Map => 4,
            ImageKind::Other => 5,
        });
        images
    }

    /// Whole stars for a rating of 0–5: "★★★★☆".
    pub(crate) fn stars(score: f32) -> String {
        let full = (score.clamp(0.0, 5.0)).round() as usize;
        "★".repeat(full) + &"☆".repeat(5 - full)
    }

    /// The media of a copy in words: "3 floppy disks (ADF)", "WHDLoad archive (LHA)".
    pub(crate) fn media(texts: &Texts, media: &Media) -> String {
        match media {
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
                    arl_model::CdFormat::Cue => "CUE",
                    arl_model::CdFormat::Iso => "ISO",
                    arl_model::CdFormat::Chd => "CHD",
                }],
            ),
            Media::HardFile(_) => texts.get(Word::HardFile).to_owned(),
        }
    }

    /// Shows the sections of `content`; made again only when what they show changed. The focus
    /// stays on the same kind of section and card.
    pub(crate) fn show(&mut self, stage: &mut impl Stage, content: &Content) {
        let parts = Self::parts(content);
        let pictures: Vec<Arc<Path>> = Self::pictures(content.details)
            .into_iter()
            .map(|image| image.path)
            .collect();
        if parts == self.shown && content.width == self.width {
            return;
        }
        let focused = self
            .focus
            .map(|at| (self.list[at].kind, self.list[at].focus));
        for section in self.list.drain(..) {
            stage.scene().remove(section.root);
        }
        self.width = content.width;
        let mut top = 0.0;
        for part in &parts {
            let section = Self::section(stage, self.root, part, top);
            top = section.top + Self::height(stage, &section) + Self::BELOW;
            self.list.push(section);
        }
        self.shown = parts;
        self.pictures = pictures;
        self.focus = focused.and_then(|(kind, card)| {
            let at = self.list.iter().position(|section| section.kind == kind)?;
            let section = &mut self.list[at];
            section.focus = card.min(section.cards.len().saturating_sub(1));
            Some(at)
        });
        if let Some(at) = self.focus {
            self.set_focus(stage, Some(at));
        }
    }

    /// Makes one section at `top`.
    fn section(stage: &mut impl Stage, parent: NodeId, part: &Part, top: f32) -> Section {
        let scene = stage.scene();
        let root = scene.add(parent, NodeKind::Group);
        set_position(scene, root, 0.0, top);
        let mut heading = Label::new(scene, root, theme::HEADING, Fit::default());
        heading.set_text(stage, &part.heading, None);
        let mut labels = vec![heading];
        let mut y = Self::HEADING;
        for fact in &part.facts {
            let scene = stage.scene();
            let mut label = Label::new(scene, root, theme::META, Fit::default());
            label.set_colour(scene, theme::TEXT_DIM);
            label.set_text(stage, fact, None);
            set_position(stage.scene(), label.root(), 0.0, y);
            y += theme::META.line;
            labels.push(label);
        }
        if !part.facts.is_empty() {
            y += theme::SPACE[1];
        }
        let row = stage.scene().add(root, NodeKind::Group);
        set_position(stage.scene(), row, 0.0, y);
        let mut x = 0.0;
        let cards = (part.cards.iter())
            .map(|data| {
                let card = Card::new(stage, row, x, data);
                x += card.width + Self::CARD_GAP;
                card
            })
            .collect();
        Section {
            kind: part.kind,
            root,
            labels,
            row,
            cards,
            top,
            focus: 0,
        }
    }

    /// From the section's top to the foot of its highest card.
    fn height(stage: &mut impl Stage, section: &Section) -> f32 {
        let scene = stage.scene();
        let row = scene.get(section.row).map_or(0.0, |row| row.y);
        let cards = (section.cards.iter())
            .filter_map(|card| scene.get(card.root).map(|node| node.height))
            .fold(0.0, f32::max);
        row + cards
    }

    /// The descriptions of the sections that have data, in their order.
    fn parts(content: &Content) -> Vec<Part> {
        let texts = content.texts;
        let part = |kind, word, cards| Part {
            kind,
            heading: texts.get(word).to_owned(),
            facts: Vec::new(),
            cards,
        };
        let details = content.details;
        let mut parts = Vec::new();

        let (width, height) = Self::THUMB;
        let images: Vec<CardData> = Self::pictures(details)
            .into_iter()
            .enumerate()
            .map(|(at, image)| {
                CardData::new(width, height, Opens::Viewer(at)).picture(image.path, height)
            })
            .collect();
        if !images.is_empty() {
            parts.push(part(Kind::Images, Word::ScreenshotsAndImages, images));
        }

        let videos: Vec<CardData> = (details.videos().snapshot().into_iter())
            .map(|video| {
                let mut facts = vec![video.source.clone()];
                if let Some(seconds) = video.seconds {
                    facts.push(format!("{}:{:02}", seconds / 60, seconds % 60));
                }
                let card = CardData::new(
                    width,
                    height,
                    Opens::Link(video.title.clone(), video.address),
                );
                let card = match video.preview {
                    Some(arl_model::ImageRef::File(path)) => card.picture(path.into(), 150.0),
                    _ => card,
                };
                card.line(video.title, Look::Title, 1)
                    .line(facts.join(" · "), Look::Dim, 1)
            })
            .collect();
        if !videos.is_empty() {
            parts.push(part(Kind::Videos, Word::Videos, videos));
        }

        let controls = details.controls().snapshot();
        let mut cards = Vec::new();
        for device in [
            ControlDevice::Joystick,
            ControlDevice::Cd32Pad,
            ControlDevice::Mouse,
            ControlDevice::Keyboard,
            ControlDevice::LightGun,
        ] {
            let lines: Vec<String> = (controls.iter())
                .filter(|line| line.device == device)
                .take(Self::CONTROL_LINES)
                .map(|line| format!("{} → {}", line.input, line.action))
                .collect();
            if lines.is_empty() {
                continue;
            }
            let name = content.captions.name(CategoryName::Control(device));
            let card = CardData::new(480.0, height, Opens::Controls(Some(device))).line(
                name,
                Look::Title,
                1,
            );
            cards.push(
                lines
                    .into_iter()
                    .fold(card, |card, line| card.line(line, Look::Plain, 1)),
            );
        }
        if cards.is_empty()
            && let Some(text) = details.control_text()
        {
            cards.push(CardData::new(640.0, height, Opens::Controls(None)).line(
                text.to_string(),
                Look::Plain,
                Self::CONTROL_LINES,
            ));
        }
        if !cards.is_empty() {
            parts.push(part(Kind::Controls, Word::Controls, cards));
        }

        if let Some(variant) = content.variant {
            parts.push(part(
                Kind::Disks,
                Word::DisksAndSettings,
                vec![Self::disks(texts, variant, content.width)],
            ));
        }

        let credits = details.credits().snapshot();
        let mut cards: Vec<CardData> = (details.ratings().snapshot().into_iter())
            .map(|rating| {
                let name = (credits.iter())
                    .find(|credit| credit.provider == rating.provider)
                    .map_or_else(
                        || rating.provider.0.to_string(),
                        |credit| credit.name.clone(),
                    );
                let score = format!("{:.1}", rating.score);
                let votes = match rating.votes {
                    Some(votes) => texts.fill(Word::Votes, &[&score, &votes.to_string()]),
                    None => score,
                };
                CardData::new(320.0, 160.0, Opens::Nothing)
                    .line(name, Look::Title, 1)
                    .line(Self::stars(rating.score), Look::Stars, 1)
                    .line(votes, Look::Dim, 1)
            })
            .collect();
        for review in details.reviews().snapshot() {
            let when = [
                review.issue.clone(),
                review.date.map(|date| Self::date(&date)),
            ];
            let when: Vec<String> = when.into_iter().flatten().collect();
            let score = (review.score_text.clone()).or_else(|| {
                review
                    .score
                    .map(|score| texts.fill(Word::Percent, &[&score.to_string()]))
            });
            let opens = match &review.body {
                DocumentBody::Link(address) => Opens::Link(review.source.clone(), address.clone()),
                body => Opens::Reader(review.source.clone(), body.clone()),
            };
            let mut card = CardData::new(480.0, height, opens).line(&review.source, Look::Title, 1);
            if !when.is_empty() {
                card = card.line(when.join(" · "), Look::Dim, 1);
            }
            if let Some(score) = score {
                card = card.line(score, Look::Score, 1);
            }
            if let Some(excerpt) = &review.excerpt {
                card = card.line(excerpt, Look::Plain, 3);
            }
            cards.push(card);
        }
        if !cards.is_empty() {
            parts.push(part(Kind::Reviews, Word::RatingsAndReviews, cards));
        }

        let cards: Vec<CardData> = (details.documents().snapshot().into_iter())
            .map(|document| {
                let kind = texts.get(match document.kind {
                    DocumentKind::Manual => Word::ManualKind,
                    DocumentKind::Instructions => Word::InstructionsKind,
                    DocumentKind::Readme => Word::ReadmeKind,
                });
                let (extent, opens) = match &document.body {
                    DocumentBody::Pages(pages) => (
                        match pages.len() {
                            1 => texts.get(Word::OnePage).to_owned(),
                            count => texts.fill(Word::PageCount, &[&count.to_string()]),
                        },
                        Opens::Reader(document.title.clone(), document.body.clone()),
                    ),
                    DocumentBody::Text(_) => (
                        texts.get(Word::OnThisDrive).to_owned(),
                        Opens::Reader(document.title.clone(), document.body.clone()),
                    ),
                    DocumentBody::Link(address) => (
                        texts.get(Word::OnTheWeb).to_owned(),
                        Opens::Link(document.title.clone(), address.clone()),
                    ),
                };
                CardData::new(320.0, 200.0, opens)
                    .line(kind, Look::Dim, 1)
                    .line(&document.title, Look::Body, 2)
                    .line(extent, Look::Dim, 1)
            })
            .collect();
        if !cards.is_empty() {
            parts.push(part(Kind::Documents, Word::ManualAndInstructions, cards));
        }

        parts.push(Self::about(content, &credits));
        parts
    }

    /// The disks or files of the copy (left) and its emulator settings with their origins (right).
    fn disks(texts: &Texts, variant: &Variant, width: f32) -> CardData {
        let name = |file: &FileRef| {
            (file.inner.last()).map_or_else(|| file.path.name().to_owned(), String::clone)
        };
        let media = variant.media();
        let mut card = CardData::new(width, 0.0, Opens::Settings).line(
            Self::media(texts, media),
            Look::Title,
            1,
        );
        match media {
            Media::Floppies(set) => {
                // The first disk is in DF0; the others wait in the disk swapper.
                for (at, disk) in set.disks.iter().enumerate().take(Self::CONTROL_LINES + 2) {
                    let mut line =
                        texts.fill(Word::DiskLine, &[&(at + 1).to_string(), &name(&disk.file)]);
                    if at == 0 {
                        line.push_str(" · DF0");
                    }
                    card = card.line(line, Look::Plain, 1);
                }
                if set.disks.len() > 1 {
                    card = card.line(texts.get(Word::DiskSwap), Look::Dim, 1);
                }
            }
            Media::Whdload(package) => {
                card = card.line(name(&package.file), Look::Plain, 1);
                for slave in &package.slaves {
                    card = card.line(&slave.name, Look::Dim, 1);
                }
            }
            Media::Cd(cd) => card = card.line(name(&cd.file), Look::Plain, 1),
            Media::HardFile(hard) => card = card.line(name(&hard.file), Look::Plain, 1),
        }
        let settings = variant.settings();
        let names = SettingNames::new(texts);
        for keys in [
            &[SettingKey::Kickstart][..],
            &[SettingKey::Model, SettingKey::Chipset],
            &[SettingKey::Cpu, SettingKey::Speed],
            &[SettingKey::Jit],
            &[
                SettingKey::ChipMemory,
                SettingKey::SlowMemory,
                SettingKey::FastMemory,
            ],
            &[SettingKey::Video],
            &[SettingKey::FastFloppy],
            &[SettingKey::HardDriveUse],
        ] {
            let values: Vec<String> = keys
                .iter()
                .filter_map(|key| names.part(*key, settings.value(*key)))
                .collect();
            // The most specific origin of the values: "your setting" shows when one is the user's.
            let origin = (keys.iter())
                .map(|key| settings.origin(*key))
                .min_by_key(|origin| match origin {
                    SettingOrigin::User => 0,
                    SettingOrigin::GameDatabase(_) => 1,
                    SettingOrigin::Guessed => 2,
                    SettingOrigin::Default => 3,
                })
                .unwrap_or(SettingOrigin::Default);
            let line = format!(
                "{}: {} · {}",
                names.group(keys[0]),
                values.join(" · "),
                names.origin(&origin)
            );
            let look = match origin {
                SettingOrigin::User => Look::Accent,
                _ => Look::Plain,
            };
            card = card.right(line, look);
        }
        let rows = (card.lines.iter())
            .filter(|line| line.column == 0)
            .count()
            .max(card.lines.iter().filter(|line| line.column == 1).count());
        card.height = 2.0 * Card::PADDING + rows as f32 * (theme::META.line + 4.0);
        card
    }

    /// Facts, credits and the licence; the game's pages elsewhere, Refetch and Change.
    fn about(content: &Content, credits: &[arl_model::Credit]) -> Part {
        let (texts, game, captions) = (content.texts, content.game, content.captions);
        let mut facts = Vec::new();
        let mut fact = |word, value: Option<String>| {
            if let Some(value) = value.filter(|value| !value.is_empty()) {
                facts.push(texts.fill(word, &[&value]));
            }
        };
        fact(
            Word::AboutDeveloper,
            game.developer().map(|name| name.to_string()),
        );
        fact(
            Word::AboutPublisher,
            game.publisher().map(|name| name.to_string()),
        );
        fact(Word::AboutYear, game.year().map(|year| year.0.to_string()));
        let genres: Vec<String> = (game.genre().iter())
            .chain(game.genres().iter())
            .map(|genre: &GenreId| captions.genre(genre))
            .collect();
        fact(Word::AboutGenres, Some(genres.join(", ")));
        fact(
            Word::AboutPlayers,
            game.players()
                .map(|players| captions.name(CategoryName::Players(players))),
        );
        let languages: Vec<String> = (game.languages().iter())
            .map(|language| captions.name(CategoryName::Language(*language)))
            .collect();
        fact(Word::AboutLanguages, Some(languages.join(", ")));
        // The licence note of the copy, or of the online source it comes from.
        let licence = content.variant.and_then(|variant| {
            variant.licence().clone().or_else(|| {
                (content.sources.iter())
                    .find(|source| {
                        source.id() == variant.source() && *source.kind() == SourceKind::Online
                    })
                    .and_then(|source| source.licence().clone())
            })
        });
        fact(
            Word::AboutLicence,
            licence.map(|licence| licence.to_string()),
        );
        let credits: Vec<String> = credits
            .iter()
            .map(|credit| match &credit.licence {
                Some(licence) => format!("{} ({licence})", credit.name),
                None => credit.name.clone(),
            })
            .collect();
        fact(Word::InfoFrom, Some(credits.join(", ")));

        let button = |text: &str, opens| CardData::new(0.0, 64.0, opens).line(text, Look::Body, 1);
        let mut cards: Vec<CardData> = (content.details.links().snapshot().into_iter())
            .map(|link| button(&link.name, Opens::Link(link.name.clone(), link.address)))
            .collect();
        cards.push(button(texts.get(Word::RefetchShort), Opens::Refetch));
        cards.push(button(texts.get(Word::ChangeMatch), Opens::Change));
        Part {
            kind: Kind::About,
            heading: texts.get(Word::About).to_owned(),
            facts,
            cards,
        }
    }

    /// "1991", "1991-03", "1991-03-12" as the date of a review.
    fn date(date: &PartialDate) -> String {
        match (date.month, date.day) {
            (Some(month), Some(day)) => format!("{}-{month:02}-{day:02}", date.year.0),
            (Some(month), None) => format!("{}-{month:02}", date.year.0),
            _ => date.year.0.to_string(),
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.list.len()
    }

    /// The top of a section in the page.
    pub(crate) fn top(&self, stage: &mut impl Stage, at: usize) -> f32 {
        let y = stage.scene().get(self.root).map_or(0.0, |root| root.y);
        y + self.list.get(at).map_or(0.0, |section| section.top)
    }

    pub(crate) fn focus(&self) -> Option<usize> {
        self.focus
    }

    /// Gives the focus to a section's card, or takes it from the sections.
    pub(crate) fn set_focus(&mut self, stage: &mut impl Stage, at: Option<usize>) {
        if let Some(section) = self.focus.and_then(|old| self.list.get(old))
            && let Some(card) = section.cards.get(section.focus)
        {
            card.set_focus(stage, false);
        }
        self.focus = at.filter(|at| *at < self.list.len());
        if let Some(at) = self.focus {
            self.show_card(stage, at);
        }
    }

    /// Moves the focus to the card on the left or right; false at the row's end.
    pub(crate) fn step(&mut self, stage: &mut impl Stage, forward: bool) -> bool {
        let Some(at) = self.focus else {
            return false;
        };
        let section = &mut self.list[at];
        let card = match forward {
            true if section.focus + 1 < section.cards.len() => section.focus + 1,
            false if section.focus > 0 => section.focus - 1,
            _ => return false,
        };
        section.cards[section.focus].set_focus(stage, false);
        section.focus = card;
        self.show_card(stage, at);
        true
    }

    /// Focuses the card of section `at` and moves the row so that it shows.
    fn show_card(&mut self, stage: &mut impl Stage, at: usize) {
        let width = self.width;
        let section = &self.list[at];
        let Some(card) = section.cards.get(section.focus) else {
            return;
        };
        card.set_focus(stage, true);
        let scene = stage.scene();
        let (Some(node), Some(row)) = (scene.get(card.root), scene.get(section.row)) else {
            return;
        };
        let (left, right) = (node.x, node.x + node.width);
        let shift = if right + row.x > width {
            width - right
        } else if left + row.x < 0.0 {
            -left
        } else {
            return;
        };
        stage.animator().animate(
            section.row,
            Target::X(shift.min(0.0)),
            Animation::GridScroll,
        );
    }

    /// What the focused card opens.
    pub(crate) fn opens(&self) -> Option<&Opens> {
        let section = self.list.get(self.focus?)?;
        Some(&section.cards.get(section.focus)?.opens)
    }

    /// The pictures of the images section, for the viewer.
    pub(crate) fn shown_pictures(&self) -> &[Arc<Path>] {
        &self.pictures
    }

    /// The section and card under a point of the canvas, focused; false if none is there.
    pub(crate) fn point(&mut self, stage: &mut impl Stage, (x, y): (f32, f32)) -> bool {
        let hit = self.list.iter().enumerate().find_map(|(at, section)| {
            let card = section.cards.iter().position(|card| {
                let [left, top, width, height] =
                    crate::screen::details::canvas_area(stage.scene(), card.root);
                x >= left && x < left + width && y >= top && y < top + height
            })?;
            Some((at, card))
        });
        let Some((at, card)) = hit else {
            return false;
        };
        if self.focus != Some(at) || self.list[at].focus != card {
            self.set_focus(stage, None);
            self.list[at].focus = card;
            self.set_focus(stage, Some(at));
        }
        true
    }

    pub(crate) fn update(&mut self, stage: &mut impl Stage) {
        for section in &mut self.list {
            for label in &mut section.labels {
                label.update(stage);
            }
            for card in &mut section.cards {
                card.update(stage);
            }
        }
    }
}

#[cfg(test)]
impl Sections {
    /// The kinds of the sections shown.
    pub(crate) fn kinds(&self) -> Vec<Kind> {
        self.list.iter().map(|section| section.kind).collect()
    }

    /// The texts of the cards of a section, one string per card.
    pub(crate) fn texts(&self, kind: Kind) -> Vec<String> {
        let Some(section) = self.list.iter().find(|section| section.kind == kind) else {
            return Vec::new();
        };
        (section.cards.iter())
            .map(|card| {
                let texts: Vec<&str> = card.labels.iter().map(Label::text).collect();
                texts.join(" | ")
            })
            .collect()
    }
}
