//! `Reader` (`ux.md` 2.5): a text in one column of body type, or the pages of a manual fitted to
//! the width; A switches a page between its width and the whole page. Up and Down scroll (lines),
//! L and R turn pages, LT and RT move a screen.
//!
//! A long text is laid out in blocks; only the blocks near the screen have text nodes (and so
//! textures), the others are known by their height.

use std::path::Path;
use std::sync::Arc;

use arl_media::text::Fit;

use crate::anim::{Animation, Target};
use crate::screen::launch::Player;
use crate::screen::{Hint, Screen, Transition, canvas_width};
use crate::text::{Label, Picture, Stage};
use crate::texts::Word;
use crate::texture::{ImagePriority, ImageRequest, ImageSource, ImageState};
use crate::widget::back::{BackButton, BackUse};
use crate::widget::button::{add_rect, set_area, set_position};
use crate::{Action, NodeId, NodeKind, Recipe, theme};

/// What the reader shows.
enum Body {
    Text(Vec<Block>),
    Pages(Vec<Arc<Path>>),
}

/// Lines of a text, laid out once; the label lives while the block is near the screen.
struct Block {
    text: String,
    top: f32,
    height: f32,
    label: Option<Label>,
}

/// The reader of one text or manual.
pub struct Reader {
    title: String,
    body: Body,
    nodes: Option<Nodes>,
    /// How far the content is scrolled up.
    scroll: f32,
    page: usize,
    /// A page shown whole instead of at the column's width.
    whole: bool,
    words: [&'static str; 5],
}

struct Nodes {
    root: NodeId,
    back: BackButton,
    /// Scrolls in a group that clips it below the title.
    content: NodeId,
    title: Label,
    counter: Label,
    page: Option<Picture>,
}

impl Reader {
    /// The text column, centred.
    const COLUMN: f32 = 1000.0;
    /// The content lies between these.
    const TOP: f32 = 150.0;
    const BOTTOM: f32 = 960.0;
    /// Source lines per block of a text.
    const BLOCK_LINES: usize = 30;
    /// One step of Up or Down: three lines.
    const STEP: f32 = 3.0 * 40.0;

    /// A text.
    pub fn text(title: impl Into<String>, text: &str) -> Reader {
        let lines: Vec<&str> = text.lines().collect();
        let blocks = lines
            .chunks(Self::BLOCK_LINES)
            .map(|lines| Block {
                text: lines.join("\n"),
                top: 0.0,
                height: 0.0,
                label: None,
            })
            .collect();
        Reader::with(title.into(), Body::Text(blocks))
    }

    /// The pages of a manual, as pictures.
    pub fn pages(title: impl Into<String>, pages: Vec<Arc<Path>>) -> Reader {
        Reader::with(title.into(), Body::Pages(pages))
    }

    fn with(title: String, body: Body) -> Reader {
        Reader {
            title,
            body,
            nodes: None,
            scroll: 0.0,
            page: 0,
            whole: false,
            words: [""; 5],
        }
    }

    /// The page shown and the scroll offset.
    pub fn position(&self) -> (usize, f32) {
        (self.page, self.scroll)
    }

    /// The height of the content: the text's blocks, or the page shown.
    fn height(&self, stage: &mut impl Stage) -> f32 {
        match &self.body {
            Body::Text(blocks) => blocks.last().map_or(0.0, |block| block.top + block.height),
            Body::Pages(_) => (self.nodes.as_ref())
                .and_then(|nodes| nodes.page.as_ref())
                .and_then(|page| stage.scene().get(page.root()).map(|node| node.height))
                .unwrap_or(0.0),
        }
    }

    /// Scrolls by `by` units within the content; the blocks near the screen get their labels.
    fn scroll_by<U: Player>(&mut self, ui: &mut U, by: f32) {
        let room = Self::BOTTOM - Self::TOP;
        let most = (self.height(ui) - room).max(0.0);
        self.scroll = (self.scroll + by).clamp(0.0, most);
        if let Some(nodes) = &self.nodes {
            ui.animator().animate(
                nodes.content,
                Target::Y(-self.scroll),
                Animation::GridScroll,
            );
        }
        self.show_blocks(ui);
    }

    /// Makes the labels of the blocks within a screen of the visible part, drops the others.
    fn show_blocks<U: Player>(&mut self, ui: &mut U) {
        let (Some(nodes), Body::Text(blocks)) = (&self.nodes, &mut self.body) else {
            return;
        };
        let room = Self::BOTTOM - Self::TOP;
        let (from, to) = (self.scroll - room, self.scroll + 2.0 * room);
        for block in blocks.iter_mut() {
            let near = block.top + block.height > from && block.top < to;
            match (&block.label, near) {
                (None, true) => {
                    let mut label = Self::label(ui, nodes.content);
                    label.set_text(ui, &block.text, None);
                    set_position(ui.scene(), label.root(), 0.0, block.top);
                    block.label = Some(label);
                }
                (Some(_), false) => {
                    if let Some(label) = block.label.take() {
                        ui.scene().remove(label.root());
                    }
                }
                _ => {}
            }
        }
    }

    fn label(stage: &mut impl Stage, parent: NodeId) -> Label {
        let fit = Fit {
            width: Self::COLUMN,
            ..Fit::default()
        };
        Label::new(stage.scene(), parent, theme::BODY, fit)
    }

    /// Shows page `page` from its top, at the column's width or whole.
    fn show_page<U: Player>(&mut self, ui: &mut U, page: usize) {
        let Body::Pages(pages) = &self.body else {
            return;
        };
        let Some(path) = pages.get(page).cloned() else {
            return;
        };
        let count = pages.len();
        let Some(nodes) = &mut self.nodes else {
            return;
        };
        self.page = page;
        self.scroll = 0.0;
        if let Some(old) = nodes.page.take() {
            ui.scene().remove(old.root());
        }
        let scene = ui.scene();
        let scale = scene.get(scene.root()).map_or(1.0, |root| root.scale);
        let width = Self::page_width(canvas_width(scene));
        scene.node(nodes.content).y = 0.0;
        let mut picture = Picture::new(scene, nodes.content, 0.0, 0.0);
        picture.show(
            ui,
            ImageRequest {
                source: ImageSource::File { path, version: 0 },
                recipe: Recipe::Page {
                    width: (width * scale) as u32,
                },
                priority: ImagePriority::Visible,
            },
            None,
        );
        nodes.page = Some(picture);
        let counter = ui
            .texts()
            .fill(Word::PageOf, &[&(page + 1).to_string(), &count.to_string()]);
        nodes.counter.set_text(ui, &counter, None);
        let x = canvas_width(ui.scene()) - theme::SAFE_X - nodes.counter.size().0;
        set_position(ui.scene(), nodes.counter.root(), x, theme::SAFE_Y);
        self.lay_out_page(ui);
    }

    /// The width of a page at the column's width: the screen but its margins.
    fn page_width(canvas: f32) -> f32 {
        canvas - 2.0 * theme::SAFE_X
    }

    /// Sizes the page shown: the column's width, or whole within the screen.
    fn lay_out_page(&mut self, stage: &mut impl Stage) {
        let Some(page) = self.nodes.as_mut().and_then(|nodes| nodes.page.as_mut()) else {
            return;
        };
        let Some(ImageState::Ready(texture)) = page.state() else {
            return;
        };
        let scene = stage.scene();
        let canvas = canvas_width(scene);
        let aspect = texture.height as f32 / texture.width as f32;
        let room = Self::BOTTOM - Self::TOP;
        let width = match self.whole {
            true => Self::page_width(canvas).min(room / aspect),
            false => Self::page_width(canvas),
        };
        page.set_size(scene, width, width * aspect);
        let left = (canvas - width) / 2.0 - (canvas - Self::COLUMN) / 2.0;
        set_position(scene, page.root(), left, 0.0);
    }
}

impl<U: Player + 'static> Screen<U> for Reader {
    fn root(&self) -> NodeId {
        self.nodes
            .as_ref()
            .map_or_else(NodeId::default, |nodes| nodes.root)
    }

    fn enter(&mut self, ui: &mut U) {
        if self.nodes.is_none() {
            let texts = ui.texts();
            self.words = [
                texts.get(Word::Scroll),
                texts.get(Word::PageFit),
                texts.get(Word::PreviousPage),
                texts.get(Word::NextPage),
                texts.get(Word::Close),
            ];
            let scene = ui.scene();
            let width = canvas_width(scene);
            let parent = scene.root();
            let root = scene.add(parent, NodeKind::Group);
            set_area(scene, root, [0.0, 0.0, width, theme::HEIGHT]);
            add_rect(scene, root, theme::BG, [0.0, 0.0, width, theme::HEIGHT]);
            let column = (width - Self::COLUMN) / 2.0;
            let title_fit = Fit {
                width: Self::COLUMN,
                lines: 1,
                ..Fit::default()
            };
            let mut title = Label::new(scene, root, theme::HEADING, title_fit);
            set_position(scene, title.root(), column, theme::SAFE_Y + 24.0);
            let mut counter = Label::new(scene, root, theme::META, Fit::default());
            counter.set_colour(scene, theme::TEXT_DIM);
            let window = scene.add(root, NodeKind::Group);
            set_area(
                scene,
                window,
                [column, Self::TOP, width, Self::BOTTOM - Self::TOP],
            );
            scene.node(window).clip = true;
            let content = scene.add(window, NodeKind::Group);
            let back = BackButton::new(scene, root, BackButton::PLACE);
            title.set_text(ui, &self.title, None);
            self.nodes = Some(Nodes {
                root,
                back,
                content,
                title,
                counter,
                page: None,
            });
            match &mut self.body {
                Body::Text(blocks) => {
                    // Each block is laid out once for its height; its label comes when it is near.
                    let mut top = 0.0;
                    for block in blocks.iter_mut() {
                        let mut label = Self::label(ui, content);
                        label.set_text(ui, &block.text, None);
                        (block.top, block.height) = (top, label.size().1);
                        ui.scene().remove(label.root());
                        top += block.height;
                    }
                    self.show_blocks(ui);
                }
                Body::Pages(_) => self.show_page(ui, 0),
            }
        }
        let root = Screen::<U>::root(self);
        ui.scene().node(root).opacity = 0.0;
        ui.animator()
            .animate(root, Target::Opacity(1.0), Animation::SearchIn);
    }

    fn leave(&mut self, ui: &mut U) {
        let root = Screen::<U>::root(self);
        ui.animator()
            .animate(root, Target::Opacity(0.0), Animation::SwitchOut);
    }

    fn update(&mut self, ui: &mut U) {
        let Some(nodes) = &mut self.nodes else {
            return;
        };
        nodes.title.update(ui);
        nodes.counter.update(ui);
        let ready = nodes.page.as_mut().is_some_and(|page| page.update(ui));
        if ready {
            self.lay_out_page(ui);
        }
        if let Body::Text(blocks) = &mut self.body {
            for label in blocks.iter_mut().filter_map(|block| block.label.as_mut()) {
                label.update(ui);
            }
        }
    }

    fn act(&mut self, action: &Action, ui: &mut U) -> Transition<U> {
        let screen = Self::BOTTOM - Self::TOP - Self::STEP;
        let pages = matches!(self.body, Body::Pages(_));
        // Up at the top of the text reaches the Back button.
        let at_top = self.scroll <= 0.0;
        if let Some(nodes) = &mut self.nodes {
            match nodes.back.act(action, ui, at_top) {
                BackUse::Back => return Transition::Pop,
                BackUse::Used => return Transition::Stay,
                BackUse::Pass => {}
            }
        }
        match action {
            Action::Up => self.scroll_by(ui, -Self::STEP),
            Action::Down => self.scroll_by(ui, Self::STEP),
            Action::Wheel(notches) => self.scroll_by(ui, -(*notches as f32) * theme::BODY.line),
            Action::PageUp => self.scroll_by(ui, -screen),
            Action::PageDown => self.scroll_by(ui, screen),
            Action::First => self.scroll_by(ui, f32::NEG_INFINITY),
            Action::Last => self.scroll_by(ui, f32::INFINITY),
            Action::PreviousSection | Action::Left if pages => {
                self.show_page(ui, self.page.saturating_sub(1))
            }
            Action::NextSection | Action::Right if pages => self.show_page(ui, self.page + 1),
            Action::Accept if pages => {
                self.whole = !self.whole;
                self.scroll = 0.0;
                self.lay_out_page(ui);
                self.scroll_by(ui, 0.0);
            }
            Action::Back => return Transition::Pop,
            Action::Fullscreen | Action::Quit | Action::Help => return Transition::Pass,
            _ => {}
        }
        Transition::Stay
    }

    fn hints(&self) -> Vec<Hint> {
        let [scroll, fit, previous, next, close] = self.words;
        let hint = |action, label| Hint { action, label };
        if self
            .nodes
            .as_ref()
            .is_some_and(|nodes| nodes.back.is_focused())
        {
            return vec![hint(Action::Accept, close), hint(Action::Back, close)];
        }
        let mut hints = vec![hint(Action::Up, scroll), hint(Action::Down, scroll)];
        if let Body::Pages(pages) = &self.body {
            hints.push(hint(Action::Accept, fit));
            if pages.len() > 1 {
                hints.push(hint(Action::PreviousSection, previous));
                hints.push(hint(Action::NextSection, next));
            }
        }
        hints.push(hint(Action::Back, close));
        hints
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Ui;
    use crate::screen::settings::tests::Bench;

    fn labelled(reader: &Reader) -> Vec<bool> {
        match &reader.body {
            Body::Text(blocks) => blocks.iter().map(|block| block.label.is_some()).collect(),
            Body::Pages(_) => Vec::new(),
        }
    }

    #[test]
    fn a_long_text_has_labels_only_near_the_screen() {
        let mut bench = Bench::new("t52-reader");
        let text: String = (0..600)
            .map(|line| format!("Line {line} of the instructions\n"))
            .collect();
        let mut reader = Reader::text("Instructions", &text);
        let ui = &mut bench.ui;
        Screen::<Ui>::enter(&mut reader, ui);
        let shown = labelled(&reader);
        assert_eq!(shown.len(), 20);
        assert!(shown[0] && !shown[19], "{shown:?}");
        Screen::<Ui>::act(&mut reader, &Action::Last, ui);
        let shown = labelled(&reader);
        assert!(!shown[0] && shown[19], "{shown:?}");
        assert!(reader.position().1 > 20_000.0);
        Screen::<Ui>::act(&mut reader, &Action::Up, ui);
        Screen::<Ui>::act(&mut reader, &Action::First, ui);
        assert_eq!(reader.position(), (0, 0.0));
        assert!(matches!(
            Screen::<Ui>::act(&mut reader, &Action::Back, ui),
            Transition::Pop
        ));
    }

    #[test]
    fn l_and_r_turn_the_pages_of_a_manual() {
        let mut bench = Bench::new("t52-pages");
        let pages: Vec<Arc<Path>> = ["p1.png", "p2.png", "p3.png"]
            .map(|name| Path::new("/nowhere").join(name).into())
            .to_vec();
        let mut reader = Reader::pages("Manual", pages);
        let ui = &mut bench.ui;
        Screen::<Ui>::enter(&mut reader, ui);
        let counter = |reader: &Reader| reader.nodes.as_ref().unwrap().counter.text().to_owned();
        assert_eq!(counter(&reader), "Page 1 of 3");
        for _ in 0..3 {
            Screen::<Ui>::act(&mut reader, &Action::NextSection, ui);
        }
        assert_eq!(reader.position().0, 2);
        assert_eq!(counter(&reader), "Page 3 of 3");
        Screen::<Ui>::act(&mut reader, &Action::PreviousSection, ui);
        Screen::<Ui>::act(&mut reader, &Action::Accept, ui);
        assert!(reader.whole);
        assert_eq!(reader.position(), (1, 0.0));
        let hints = Screen::<Ui>::hints(&reader);
        assert!(hints.iter().any(|hint| hint.action == Action::Accept));
    }
}
