//! `LinkCard` (`ux.md` 2.5): a page elsewhere — a video, a manual online, a review, the game's page
//! on another site — as a QR code to scan with a phone, with its address; on a desktop the browser
//! opens it too.

use arl_media::text::Fit;

use crate::anim::{Animation, Target, Timeline};
use crate::screen::launch::Player;
use crate::screen::{Hint, Overlay, Scrim, Transition, canvas_width};
use crate::text::{Label, Picture};
use crate::texts::Word;
use crate::texture::{ImagePriority, ImageRequest, ImageSource};
use crate::widget::button::{Button, Look, add_rect, set_area, set_position};
use crate::{Action, NodeId, NodeKind, Recipe, theme};

/// A card in the middle of the screen over a dimmed page.
pub struct LinkCard {
    title: String,
    address: String,
    nodes: Option<Nodes>,
    /// Open in browser (where the device can), Close.
    focus: usize,
    pointer: (f32, f32),
    words: (&'static str, &'static str),
}

struct Nodes {
    root: NodeId,
    title: Label,
    qr: Picture,
    address: Label,
    note: Label,
    buttons: Vec<Button>,
    /// True if the first button opens the browser.
    browser: bool,
}

impl LinkCard {
    const WIDTH: f32 = 1040.0;
    const HEIGHT: f32 = 560.0;
    const PADDING: f32 = 48.0;
    const QR: f32 = 360.0;
    /// The card grows from this size as it comes (`ux.md` 4, row 26).
    const SMALL: f32 = 0.94;

    /// The card of the page at `address`, named `title`.
    pub fn new(title: impl Into<String>, address: impl Into<String>) -> LinkCard {
        LinkCard {
            title: title.into(),
            address: address.into(),
            nodes: None,
            focus: 0,
            pointer: (-1.0, -1.0),
            words: ("", ""),
        }
    }

    pub fn address(&self) -> &str {
        &self.address
    }

    /// Whether a button opens the browser.
    #[cfg(test)]
    pub(crate) fn opens_browser(&self) -> bool {
        self.nodes.as_ref().is_some_and(|nodes| nodes.browser)
    }

    fn set_focus<U: Player>(&mut self, ui: &mut U, focus: usize) {
        let Some(nodes) = &mut self.nodes else {
            return;
        };
        if focus == self.focus || focus >= nodes.buttons.len() {
            return;
        }
        nodes.buttons[self.focus].set_focus(ui, false);
        nodes.buttons[focus].set_focus(ui, true);
        self.focus = focus;
    }

    fn press<U: Player>(&mut self, ui: &mut U) -> Transition<U> {
        let Some(nodes) = &self.nodes else {
            return Transition::Stay;
        };
        nodes.buttons[self.focus].press(ui);
        if nodes.browser && self.focus == 0 {
            if let Err(error) = ui.app().open_web_address(&self.address) {
                log::warn!("cannot open {}: {error}", self.address);
            }
            return Transition::Stay;
        }
        Transition::Close
    }

    /// The button under the pointer.
    fn button_at<U: Player>(&self, ui: &mut U) -> Option<usize> {
        let nodes = self.nodes.as_ref()?;
        let scene = ui.scene();
        let root = scene.get(nodes.root)?;
        let point = (self.pointer.0 - root.x, self.pointer.1 - root.y);
        (nodes.buttons.iter()).position(|button| button.contains(scene, point))
    }
}

impl<U: Player + 'static> Overlay<U> for LinkCard {
    fn root(&self) -> NodeId {
        self.nodes
            .as_ref()
            .map_or_else(NodeId::default, |nodes| nodes.root)
    }

    fn enter(&mut self, ui: &mut U) {
        if self.nodes.is_some() {
            return;
        }
        let texts = ui.texts();
        self.words = (texts.get(Word::Open), texts.get(Word::Close));
        let (scan, open, close) = (
            texts.get(Word::ScanToOpen),
            texts.get(Word::OpenInBrowser),
            texts.get(Word::Close),
        );
        let browser = ui.app().capabilities().open_web_address;
        // The code at its size in pixels, so that each module is sharp.
        let scene = ui.scene();
        let scale = scene.get(scene.root()).map_or(1.0, |root| root.scale);
        let pixels = (Self::QR * scale).round() as u32;
        let (left, top) = (
            (canvas_width(scene) - Self::WIDTH) / 2.0,
            (theme::HEIGHT - Self::HEIGHT) / 2.0,
        );
        let parent = scene.root();
        let root = scene.add(parent, NodeKind::Group);
        set_area(scene, root, [left, top, Self::WIDTH, Self::HEIGHT]);
        add_rect(
            scene,
            root,
            theme::SURFACE,
            [0.0, 0.0, Self::WIDTH, Self::HEIGHT],
        );
        let column = Self::PADDING + Self::QR + Self::PADDING;
        let width = Self::WIDTH - column - Self::PADDING;
        let fit = |lines| Fit {
            width,
            lines,
            ..Fit::default()
        };
        let mut title = Label::new(scene, root, theme::HEADING, fit(2));
        let mut address = Label::new(scene, root, theme::META, fit(4));
        address.set_colour(scene, theme::ONLINE);
        let mut note = Label::new(scene, root, theme::BODY, fit(3));
        note.set_colour(scene, theme::TEXT_DIM);
        let mut qr = Picture::new(scene, root, Self::QR, Self::QR);
        set_position(scene, qr.root(), Self::PADDING, Self::PADDING);
        title.set_text(ui, &self.title, None);
        address.set_text(ui, &self.address, None);
        note.set_text(ui, scan, None);
        qr.show(
            ui,
            ImageRequest {
                source: ImageSource::Qr(self.address.as_str().into()),
                recipe: Recipe::Fit {
                    width: pixels,
                    height: pixels,
                },
                priority: ImagePriority::Visible,
            },
            None,
        );
        let mut y = Self::PADDING;
        for label in [&title, &address, &note] {
            set_position(ui.scene(), label.root(), column, y);
            y += label.size().1 + theme::SPACE[2];
        }
        let words: Vec<&str> = match browser {
            true => vec![open, close],
            false => vec![close],
        };
        let mut x = column;
        let buttons: Vec<Button> = words
            .into_iter()
            .map(|word| {
                let button = Button::new(ui, root, word, Look::RAISED);
                let y = Self::HEIGHT - Self::PADDING - Button::HEIGHT;
                set_position(ui.scene(), button.root(), x, y);
                x += button.width() + theme::SPACE[1];
                button
            })
            .collect();
        self.nodes = Some(Nodes {
            root,
            title,
            qr,
            address,
            note,
            buttons,
            browser,
        });
        self.focus = 0;
        if let Some(nodes) = &mut self.nodes {
            nodes.buttons[0].set_focus(ui, true);
        }
        let node = ui.scene().node(root);
        (node.opacity, node.scale) = (0.0, Self::SMALL);
        ui.animator().play(
            Timeline::new()
                .tween(root, Target::Opacity(1.0), Animation::DialogIn)
                .tween(root, Target::Scale(1.0), Animation::DialogIn),
        );
    }

    fn leave(&mut self, ui: &mut U) {
        let root = Overlay::<U>::root(self);
        ui.animator().play(
            Timeline::new()
                .tween(root, Target::Opacity(0.0), Animation::DialogClose)
                .tween(root, Target::Scale(Self::SMALL), Animation::DialogClose),
        );
    }

    fn update(&mut self, ui: &mut U) {
        let Some(nodes) = &mut self.nodes else {
            return;
        };
        nodes.qr.update(ui);
        for label in [&mut nodes.title, &mut nodes.address, &mut nodes.note] {
            label.update(ui);
        }
        for button in &mut nodes.buttons {
            button.update(ui);
        }
    }

    /// Left and Right move between the buttons, A presses one, B closes.
    fn act(&mut self, action: &Action, ui: &mut U) -> Transition<U> {
        match action {
            Action::Left => self.set_focus(ui, self.focus.saturating_sub(1)),
            Action::Right => self.set_focus(ui, self.focus + 1),
            Action::Accept => return self.press(ui),
            Action::Back => return Transition::Close,
            Action::Point(x, y) => {
                self.pointer = (*x, *y);
                if let Some(at) = self.button_at(ui) {
                    self.set_focus(ui, at);
                }
            }
            Action::Click if self.button_at(ui) == Some(self.focus) => return self.press(ui),
            Action::Fullscreen | Action::Quit | Action::Help => return Transition::Pass,
            _ => {}
        }
        Transition::Stay
    }

    fn hints(&self) -> Vec<Hint> {
        let (open, close) = self.words;
        let browser = self.nodes.as_ref().is_some_and(|nodes| nodes.browser);
        let accept = match browser && self.focus == 0 {
            true => open,
            false => close,
        };
        vec![
            Hint {
                action: Action::Accept,
                label: accept,
            },
            Hint {
                action: Action::Back,
                label: close,
            },
        ]
    }

    fn scrim(&self) -> Scrim {
        Scrim::Dialog
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Ui;
    use crate::screen::settings::tests::Bench;

    #[test]
    fn the_card_shows_the_address_and_opens_the_browser_where_it_can() {
        let mut bench = Bench::new("t52-link");
        let address = "https://amiga.abime.net/games/view/1535";
        let mut card = LinkCard::new("Hall of Light", address);
        let ui = &mut bench.ui;
        Overlay::<Ui>::enter(&mut card, ui);
        assert_eq!(card.address(), address);
        assert!(card.opens_browser(), "the test platform can open addresses");
        let nodes = card.nodes.as_ref().unwrap();
        assert_eq!(nodes.address.text(), address);
        assert_eq!(nodes.buttons.len(), 2);
        assert!(matches!(
            Overlay::<Ui>::act(&mut card, &Action::Accept, ui),
            Transition::Stay
        ));
        Overlay::<Ui>::act(&mut card, &Action::Right, ui);
        assert!(matches!(
            Overlay::<Ui>::act(&mut card, &Action::Accept, ui),
            Transition::Close
        ));
        assert!(matches!(
            Overlay::<Ui>::act(&mut card, &Action::Back, ui),
            Transition::Close
        ));
    }
}
