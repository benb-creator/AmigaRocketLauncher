//! `ImageViewer` (`ux.md` 2.5): the pictures of a game, full screen on `bg`. Left and Right (and L,
//! R) flip, sliding by a screen width; A switches between fitting the screen and whole multiples of
//! the image's pixels, which keeps pixel art sharp.

use std::path::Path;
use std::sync::Arc;

use arl_media::text::Fit;

use crate::anim::{Animation, Target, Timeline};
use crate::screen::launch::Player;
use crate::screen::{Hint, Screen, Transition, canvas_width};
use crate::text::{Label, Picture};
use crate::texts::Word;
use crate::texture::{ImagePriority, ImageRequest, ImageSource, ImageState};
use crate::widget::back::{BackButton, BackUse};
use crate::widget::button::{add_rect, set_area, set_position};
use crate::{Action, NodeId, NodeKind, Recipe, theme};

/// The image viewer.
pub struct ImageViewer {
    pictures: Vec<Arc<Path>>,
    at: usize,
    /// Whole multiples of the pixels instead of fitting the screen.
    exact: bool,
    nodes: Option<Nodes>,
    words: [&'static str; 4],
}

struct Nodes {
    root: NodeId,
    shown: Shown,
    counter: Label,
    back: BackButton,
}

/// The picture shown, in its own group that slides.
struct Shown {
    group: NodeId,
    picture: Picture,
}

impl ImageViewer {
    /// The pictures lie between these, below the counter and above the hint bar.
    const TOP: f32 = 120.0;
    const BOTTOM: f32 = 940.0;

    /// The viewer of `pictures`, showing the one at `at`.
    pub fn new(pictures: Vec<Arc<Path>>, at: usize) -> ImageViewer {
        ImageViewer {
            at: at.min(pictures.len().saturating_sub(1)),
            pictures,
            exact: false,
            nodes: None,
            words: [""; 4],
        }
    }

    /// The picture shown and whether it is shown in whole multiples of its pixels.
    pub fn shown(&self) -> (usize, bool) {
        (self.at, self.exact)
    }

    /// The area the pictures may fill: x, y, width, height in units.
    fn area(width: f32) -> [f32; 4] {
        [
            theme::SAFE_X,
            Self::TOP,
            width - 2.0 * theme::SAFE_X,
            Self::BOTTOM - Self::TOP,
        ]
    }

    /// A group with the picture at `at`, `offset` units right of its place.
    fn add<U: Player>(&self, ui: &mut U, root: NodeId, offset: f32) -> Shown {
        let scene = ui.scene();
        let width = canvas_width(scene);
        let scale = scene.get(scene.root()).map_or(1.0, |root| root.scale);
        let [_, _, area_width, area_height] = Self::area(width);
        let group = scene.add(root, NodeKind::Group);
        set_position(scene, group, offset, 0.0);
        let mut picture = Picture::new(scene, group, 0.0, 0.0);
        if let Some(path) = self.pictures.get(self.at) {
            let request = ImageRequest {
                source: ImageSource::File {
                    path: path.clone(),
                    version: 0,
                },
                recipe: Recipe::Fit {
                    width: (area_width * scale) as u32,
                    height: (area_height * scale) as u32,
                },
                priority: ImagePriority::Visible,
            };
            picture.show(ui, request, None);
        }
        Shown { group, picture }
    }

    /// Sizes the picture shown for the mode, in the middle of the area.
    fn lay_out<U: Player>(&mut self, ui: &mut U) {
        let Some(nodes) = &mut self.nodes else {
            return;
        };
        let Some(ImageState::Ready(texture)) = nodes.shown.picture.state() else {
            return;
        };
        let scene = ui.scene();
        let scale = scene.get(scene.root()).map_or(1.0, |root| root.scale);
        let [x, y, width, height] = Self::area(canvas_width(scene));
        let (pixels_wide, pixels_high) = (texture.width as f32, texture.height as f32);
        let fit = (width * scale / pixels_wide).min(height * scale / pixels_high);
        let times = match self.exact {
            true => fit.floor().max(1.0),
            false => fit,
        };
        let (shown_width, shown_height) =
            (pixels_wide * times / scale, pixels_high * times / scale);
        nodes
            .shown
            .picture
            .set_size(scene, shown_width, shown_height);
        set_position(
            scene,
            nodes.shown.picture.root(),
            x + (width - shown_width) / 2.0,
            y + (height - shown_height) / 2.0,
        );
    }

    /// Slides to the next picture (`forward`) or the one before; none past the ends.
    fn flip<U: Player>(&mut self, ui: &mut U, forward: bool) {
        let next = match forward {
            true if self.at + 1 < self.pictures.len() => self.at + 1,
            false if self.at > 0 => self.at - 1,
            _ => return,
        };
        let Some(root) = self.nodes.as_ref().map(|nodes| nodes.root) else {
            return;
        };
        self.at = next;
        let width = canvas_width(ui.scene());
        let away = if forward { -width } else { width };
        let shown = self.add(ui, root, -away);
        let Some(nodes) = &mut self.nodes else {
            return;
        };
        let old = std::mem::replace(&mut nodes.shown, shown);
        let counter = format!("{} / {}", next + 1, self.pictures.len());
        nodes.counter.set_text(ui, &counter, None);
        ui.animator().play(
            Timeline::new()
                .tween(old.group, Target::X(away), Animation::ViewerSlide)
                .tween(nodes.shown.group, Target::X(0.0), Animation::ViewerSlide)
                .on_end(move |scene| scene.remove(old.group)),
        );
        self.lay_out(ui);
    }
}

impl<U: Player + 'static> Screen<U> for ImageViewer {
    fn root(&self) -> NodeId {
        self.nodes
            .as_ref()
            .map_or_else(NodeId::default, |nodes| nodes.root)
    }

    fn enter(&mut self, ui: &mut U) {
        if self.nodes.is_none() {
            let texts = ui.texts();
            self.words = [
                texts.get(Word::Flip),
                texts.get(Word::Fit),
                texts.get(Word::PixelExact),
                texts.get(Word::Close),
            ];
            let scene = ui.scene();
            let width = canvas_width(scene);
            let parent = scene.root();
            let root = scene.add(parent, NodeKind::Group);
            set_area(scene, root, [0.0, 0.0, width, theme::HEIGHT]);
            add_rect(scene, root, theme::BG, [0.0, 0.0, width, theme::HEIGHT]);
            let mut counter = Label::new(scene, root, theme::META, Fit::default());
            counter.set_colour(scene, theme::TEXT_DIM);
            counter.set_text(
                ui,
                &format!("{} / {}", self.at + 1, self.pictures.len()),
                None,
            );
            let x = width - theme::SAFE_X - counter.size().0;
            set_position(ui.scene(), counter.root(), x, theme::SAFE_Y);
            let shown = self.add(ui, root, 0.0);
            let back = BackButton::new(ui.scene(), root, BackButton::PLACE);
            self.nodes = Some(Nodes {
                root,
                shown,
                counter,
                back,
            });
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
        nodes.counter.update(ui);
        if nodes.shown.picture.update(ui) {
            self.lay_out(ui);
        }
    }

    fn act(&mut self, action: &Action, ui: &mut U) -> Transition<U> {
        if let Some(nodes) = &mut self.nodes {
            match nodes.back.act(action, ui, true) {
                BackUse::Back => return Transition::Pop,
                BackUse::Used => return Transition::Stay,
                BackUse::Pass => {}
            }
        }
        match action {
            Action::Left | Action::PreviousSection => self.flip(ui, false),
            Action::Right | Action::NextSection => self.flip(ui, true),
            Action::Accept | Action::Click => {
                self.exact = !self.exact;
                self.lay_out(ui);
            }
            Action::Wheel(notches) => self.flip(ui, *notches < 0),
            Action::Back => return Transition::Pop,
            Action::Fullscreen | Action::Quit | Action::Help => return Transition::Pass,
            _ => {}
        }
        Transition::Stay
    }

    fn hints(&self) -> Vec<Hint> {
        let [flip, fit, exact, close] = self.words;
        let accept = match self.exact {
            true => fit,
            false => exact,
        };
        let mut hints = Vec::new();
        if self
            .nodes
            .as_ref()
            .is_some_and(|nodes| nodes.back.is_focused())
        {
            hints.push(Hint {
                action: Action::Accept,
                label: close,
            });
            return hints;
        }
        if self.pictures.len() > 1 {
            hints.push(Hint {
                action: Action::Left,
                label: flip,
            });
            hints.push(Hint {
                action: Action::Right,
                label: flip,
            });
        }
        hints.push(Hint {
            action: Action::Accept,
            label: accept,
        });
        hints.push(Hint {
            action: Action::Back,
            label: close,
        });
        hints
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Ui;
    use crate::screen::settings::tests::Bench;

    #[test]
    fn left_and_right_flip_and_a_switches_to_whole_pixels() {
        let mut bench = Bench::new("t52-viewer");
        let pictures: Vec<Arc<Path>> = ["a.png", "b.png", "c.png"]
            .map(|name| Path::new("/nowhere").join(name).into())
            .to_vec();
        let mut viewer = ImageViewer::new(pictures, 1);
        let ui = &mut bench.ui;
        Screen::<Ui>::enter(&mut viewer, ui);
        let mut act = |viewer: &mut ImageViewer, action| Screen::<Ui>::act(viewer, &action, ui);
        act(&mut viewer, Action::Right);
        assert_eq!(viewer.shown(), (2, false));
        act(&mut viewer, Action::NextSection);
        assert_eq!(viewer.shown(), (2, false), "the last stays");
        act(&mut viewer, Action::Left);
        act(&mut viewer, Action::Accept);
        assert_eq!(viewer.shown(), (1, true));
        assert_eq!(viewer.nodes.as_ref().unwrap().counter.text(), "2 / 3");
        assert!(matches!(act(&mut viewer, Action::Back), Transition::Pop));
        // The Back button: Up takes the focus, A goes back.
        act(&mut viewer, Action::Up);
        assert!(matches!(act(&mut viewer, Action::Accept), Transition::Pop));
        assert_eq!(viewer.shown(), (1, true));
    }
}
