//! `Dialog`: a centred card for something that needs a decision: a title, one or two sentences, the
//! technical text behind "Details", and one to three buttons with the safe one focused (`ux.md` 2.12;
//! `ux.md` 4, row 26); at the right a QR code of a web address where one helps (`ux.md` 2.11).

use arl_media::text::Fit;

use crate::anim::{Animation, Target, Timeline};
use crate::screen::{Hint, Host, Overlay, Scrim, Transition, canvas_width};
use crate::text::{Label, Picture};
use crate::texts::Word;
use crate::texture::{ImagePriority, ImageRequest, ImageSource};
use crate::widget::button::{Button, Look, add_plate, set_area, set_position};
use crate::{Action, NodeId, NodeKind, Recipe, Ui, theme};

/// A dialog: made with `new`, `details` and one `button` per choice (`safe` and `cancel` mark the
/// button added last), opened with `Transition::Open`.
pub struct Dialog<U = Ui> {
    title: String,
    text: String,
    details: Option<String>,
    /// A web address shown as a QR code, and the words below it.
    code: Option<(String, String)>,
    width: f32,
    choices: Vec<Choice<U>>,
    /// Focused when the dialog opens.
    safe: Option<usize>,
    /// Chosen by Back and by a click beside the dialog.
    cancel: Option<usize>,
    nodes: Option<Nodes>,
    /// The focused button; the one after the choices is "Details".
    focus: usize,
    /// The last pointer position, in canvas units.
    pointer: (f32, f32),
    /// The hint words for Accept and Back.
    words: (&'static str, &'static str),
}

/// A button and what choosing it does.
struct Choice<U> {
    label: String,
    then: Then<U>,
}

/// What choosing a button does, and what happens next.
type Then<U> = Box<dyn FnMut(&mut U) -> Transition<U>>;

/// The nodes, made when the dialog opens.
struct Nodes {
    root: NodeId,
    plate: NodeId,
    title: Label,
    text: Label,
    /// The technical text, shown after "Details" was chosen.
    details: Label,
    /// The choices, then "Details" if there is technical text.
    buttons: Vec<Button>,
    open: bool,
    /// The QR code and its words.
    code: Option<(Picture, Label)>,
}

impl<U: Host + 'static> Dialog<U> {
    const WIDTH: f32 = 960.0;
    const PADDING: f32 = 56.0;
    const TOP: f32 = 48.0;
    const GAP: f32 = 24.0;
    const BEFORE_BUTTONS: f32 = 48.0;
    const BETWEEN_BUTTONS: f32 = 16.0;
    /// The side of the QR code.
    const CODE: f32 = 240.0;
    /// Grows from this size when it opens, shrinks to it when it closes.
    const SMALL: f32 = 0.94;

    pub fn new(title: impl Into<String>, text: impl Into<String>) -> Dialog<U> {
        Dialog {
            title: title.into(),
            text: text.into(),
            details: None,
            code: None,
            width: Self::WIDTH,
            choices: Vec::new(),
            safe: None,
            cancel: None,
            nodes: None,
            focus: 0,
            pointer: (-1.0, -1.0),
            words: ("", ""),
        }
    }

    /// The technical text, shown when the user chooses "Details".
    pub fn details(mut self, technical: impl Into<String>) -> Dialog<U> {
        self.details = Some(technical.into());
        self
    }

    /// 960 by default; the ROM dialog is 1200 wide.
    /// A QR code of `address` at the right, for a phone, with `words` below it.
    pub fn code(mut self, address: impl Into<String>, words: impl Into<String>) -> Dialog<U> {
        self.code = Some((address.into(), words.into()));
        self
    }

    /// The title and the sentences.
    #[cfg(test)]
    pub(crate) fn words(&self) -> (&str, &str) {
        (&self.title, &self.text)
    }

    /// The address of the QR code.
    pub fn code_address(&self) -> Option<&str> {
        self.code.as_ref().map(|(address, _)| address.as_str())
    }

    pub fn width(mut self, width: f32) -> Dialog<U> {
        self.width = width;
        self
    }

    /// Adds a button; `then` runs when it is chosen and says what happens next (`Transition::Close`
    /// closes the dialog, `Stay` keeps it open).
    pub fn button(
        mut self,
        label: impl Into<String>,
        then: impl FnMut(&mut U) -> Transition<U> + 'static,
    ) -> Dialog<U> {
        self.choices.push(Choice {
            label: label.into(),
            then: Box::new(then),
        });
        self
    }

    /// The button added last is the safe one: it has the focus when the dialog opens.
    pub fn safe(mut self) -> Dialog<U> {
        self.safe = self.choices.len().checked_sub(1);
        self
    }

    /// The button added last is Close or Cancel: Back and a click beside the dialog choose it.
    pub fn cancel(mut self) -> Dialog<U> {
        self.cancel = self.choices.len().checked_sub(1);
        self
    }

    /// The index of the focused button; the one after the choices is "Details".
    pub fn focused(&self) -> usize {
        self.focus
    }

    /// Whether the technical text shows.
    pub fn shows_details(&self) -> bool {
        self.nodes.as_ref().is_some_and(|nodes| nodes.open)
    }

    fn choose(&mut self, index: usize, ui: &mut U) -> Transition<U> {
        let Some(nodes) = &mut self.nodes else {
            return Transition::Stay;
        };
        if let Some(button) = nodes.buttons.get(index) {
            button.press(ui);
        }
        match self.choices.get_mut(index) {
            Some(choice) => (choice.then)(ui),
            None => {
                nodes.open = !nodes.open;
                self.lay_out(ui);
                Transition::Stay
            }
        }
    }

    fn set_focus(&mut self, ui: &mut U, index: usize) {
        let Some(nodes) = &mut self.nodes else {
            return;
        };
        if index == self.focus || index >= nodes.buttons.len() {
            return;
        }
        nodes.buttons[self.focus].set_focus(ui, false);
        nodes.buttons[index].set_focus(ui, true);
        self.focus = index;
    }

    /// The button under the pointer.
    fn button_at(&self, ui: &mut U) -> Option<usize> {
        let nodes = self.nodes.as_ref()?;
        let scene = ui.scene();
        let root = scene.get(nodes.root)?;
        let point = (self.pointer.0 - root.x, self.pointer.1 - root.y);
        nodes
            .buttons
            .iter()
            .position(|button| button.contains(scene, point))
    }

    /// Places texts and buttons under each other and the dialog in the middle of the canvas.
    fn lay_out(&self, ui: &mut U) {
        let Some(nodes) = &self.nodes else {
            return;
        };
        let scene = ui.scene();
        let mut y = Self::TOP;
        for label in [&nodes.title, &nodes.text] {
            set_position(scene, label.root(), Self::PADDING, y);
            y += label.size().1 + Self::GAP;
        }
        scene.node(nodes.details.root()).visible = nodes.open;
        if nodes.open {
            set_position(scene, nodes.details.root(), Self::PADDING, y);
            y += nodes.details.size().1 + Self::GAP;
        }
        if let Some((_, words)) = &nodes.code {
            let x = self.width - Self::PADDING - Self::CODE;
            set_position(
                scene,
                words.root(),
                x,
                Self::TOP + Self::CODE + Self::GAP / 2.0,
            );
            y = y.max(Self::TOP + Self::CODE + Self::GAP + words.size().1 + Self::GAP);
        }
        y += Self::BEFORE_BUTTONS - Self::GAP;
        let mut x = Self::PADDING;
        for button in &nodes.buttons {
            set_position(scene, button.root(), x, y);
            x += button.width() + Self::BETWEEN_BUTTONS;
        }
        let height = y + Button::HEIGHT + Self::TOP;
        set_area(scene, nodes.plate, [0.0, 0.0, self.width, height]);
        let left = (canvas_width(scene) - self.width) / 2.0;
        let top = (theme::HEIGHT - height) / 2.0;
        set_area(scene, nodes.root, [left, top, self.width, height]);
    }
}

impl<U: Host + 'static> Overlay<U> for Dialog<U> {
    fn root(&self) -> NodeId {
        self.nodes
            .as_ref()
            .map_or_else(NodeId::default, |nodes| nodes.root)
    }

    fn enter(&mut self, ui: &mut U) {
        let texts = ui.texts();
        self.words = (texts.get(Word::Choose), texts.get(Word::Close));
        let details_word = texts.get(Word::Details);
        // The texts leave room for the code at the right, and may take more lines for it.
        let (beside, lines) = match self.code {
            Some(_) => (Self::CODE + Self::PADDING, 10),
            None => (0.0, 6),
        };
        let inner = self.width - 2.0 * Self::PADDING - beside;
        let scene = ui.scene();
        // The code at its size in pixels, so that each module is sharp.
        let pixels = (Self::CODE * scene.get(scene.root()).map_or(1.0, |root| root.scale)).round();
        let parent = scene.root();
        let root = scene.add(parent, NodeKind::Group);
        let plate = add_plate(scene, root, theme::SURFACE, [0.0; 4], theme::RADIUS_DIALOG);
        let fit = |lines| Fit {
            width: inner,
            lines,
            ..Fit::default()
        };
        let mut title = Label::new(scene, root, theme::HEADING, fit(2));
        let mut text = Label::new(scene, root, theme::BODY, fit(lines));
        let mut details = Label::new(scene, root, theme::META, fit(8));
        details.set_colour(scene, theme::TEXT_DIM);
        title.set_text(ui, &self.title, None);
        text.set_text(ui, &self.text, None);
        details.set_text(ui, self.details.as_deref().unwrap_or_default(), None);
        let labels = self.choices.iter().map(|choice| choice.label.as_str());
        let labels: Vec<&str> = match self.details {
            Some(_) => labels.chain([details_word]).collect(),
            None => labels.collect(),
        };
        let mut buttons: Vec<Button> = labels
            .into_iter()
            .map(|label| Button::new(ui, root, label, Look::RAISED))
            .collect();
        self.focus = self
            .safe
            .or(self.cancel)
            .unwrap_or(0)
            .min(buttons.len().saturating_sub(1));
        if let Some(button) = buttons.get_mut(self.focus) {
            button.set_focus(ui, true);
        }
        let code = self.code.as_ref().map(|(address, words)| {
            let scene = ui.scene();
            let mut picture = Picture::new(scene, root, Self::CODE, Self::CODE);
            let x = self.width - Self::PADDING - Self::CODE;
            set_position(scene, picture.root(), x, Self::TOP);
            let fit = Fit {
                width: Self::CODE,
                lines: 3,
                ..Fit::default()
            };
            let mut label = Label::new(scene, root, theme::META, fit);
            label.set_colour(scene, theme::TEXT_DIM);
            label.set_text(ui, words, None);
            picture.show(
                ui,
                ImageRequest {
                    source: ImageSource::Qr(address.as_str().into()),
                    recipe: Recipe::Fit {
                        width: pixels as u32,
                        height: pixels as u32,
                    },
                    priority: ImagePriority::Visible,
                },
                None,
            );
            (picture, label)
        });
        self.nodes = Some(Nodes {
            root,
            plate,
            title,
            text,
            details,
            buttons,
            open: false,
            code,
        });
        self.lay_out(ui);
        let node = ui.scene().node(root);
        (node.opacity, node.scale) = (0.0, Self::SMALL);
        ui.animator().play(
            Timeline::new()
                .tween(root, Target::Opacity(1.0), Animation::DialogIn)
                .tween(root, Target::Scale(1.0), Animation::DialogIn),
        );
    }

    fn leave(&mut self, ui: &mut U) {
        let root = Overlay::root(self);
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
        nodes.title.update(ui);
        nodes.text.update(ui);
        nodes.details.update(ui);
        for button in &mut nodes.buttons {
            button.update(ui);
        }
        if let Some((picture, words)) = &mut nodes.code {
            picture.update(ui);
            words.update(ui);
        }
    }

    /// Left and Right move between the buttons, Accept chooses, Back chooses Close or Cancel.
    /// Full screen, quit and help pass on; everything else stays with the dialog.
    fn act(&mut self, action: &Action, ui: &mut U) -> Transition<U> {
        match action {
            Action::Left => self.set_focus(ui, self.focus.saturating_sub(1)),
            Action::Right => self.set_focus(ui, self.focus + 1),
            Action::Accept => return self.choose(self.focus, ui),
            Action::Back => {
                if let Some(cancel) = self.cancel {
                    return self.choose(cancel, ui);
                }
            }
            Action::Point(x, y) => {
                self.pointer = (*x, *y);
                if let Some(index) = self.button_at(ui) {
                    self.set_focus(ui, index);
                }
            }
            Action::Click if self.button_at(ui) == Some(self.focus) => {
                return self.choose(self.focus, ui);
            }
            Action::Fullscreen | Action::Quit | Action::Help => return Transition::Pass,
            _ => {}
        }
        Transition::Stay
    }

    fn hints(&self) -> Vec<Hint> {
        let (choose, close) = self.words;
        let mut hints = vec![Hint {
            action: Action::Accept,
            label: choose,
        }];
        if self.cancel.is_some() {
            hints.push(Hint {
                action: Action::Back,
                label: close,
            });
        }
        hints
    }

    fn scrim(&self) -> Scrim {
        Scrim::Dialog
    }
}
