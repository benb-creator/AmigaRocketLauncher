//! The backdrop (`ux.md` 1.6): a cover or screenshot, blurred and darkened ahead of time, stretched
//! over the screen behind everything; it cross-fades to each new image.

use std::cell::Cell;
use std::rc::Rc;

use arl_media::Recipe;

use super::Widget;
use crate::anim::{Animation, Timeline};
use crate::bind::{Frames, Watch};
use crate::text::{CrossFade, Picture, Stage};
use crate::texture::{ImagePriority, ImageRequest, ImageSource};
use crate::{NodeId, Scene, Ui, theme};

/// The backdrop behind a screen. In the library it follows the focus once it rests.
pub struct Backdrop {
    picture: Picture,
    /// The image to show when the focus has rested.
    wanted: Option<ImageSource>,
    /// Marked when the focus has rested.
    rested: Watch,
    /// Counts the images asked for; a wait for an older one does nothing.
    asked: Rc<Cell<u64>>,
}

impl Backdrop {
    /// An empty backdrop in `parent`, over a canvas `width` units wide; `frames` wakes the loop
    /// when the focus has rested.
    pub fn new(scene: &mut Scene, parent: NodeId, width: f32, frames: &Frames) -> Backdrop {
        Backdrop {
            picture: Picture::new(scene, parent, width, theme::HEIGHT),
            wanted: None,
            rested: Watch::new(frames),
            asked: Rc::default(),
        }
    }

    pub fn root(&self) -> NodeId {
        self.picture.root()
    }

    /// Cross-fades to the backdrop of `source` once it is made (Details, the return from a game).
    pub fn show(&mut self, stage: &mut impl Stage, source: ImageSource) {
        self.asked.set(self.asked.get() + 1);
        self.wanted = None;
        let request = ImageRequest {
            source,
            recipe: Recipe::Backdrop,
            priority: ImagePriority::Visible,
        };
        let fade = CrossFade::over(Animation::Backdrop);
        self.picture.show(stage, request, Some(fade));
    }

    /// Shows the backdrop of `source` 300 ms after the last call: the focus has rested
    /// (`ux.md` 4, rows 2 and 5).
    pub fn show_after_rest(&mut self, stage: &mut impl Stage, source: ImageSource) {
        let asked = self.asked.get() + 1;
        self.asked.set(asked);
        self.wanted = Some(source);
        let (latest, rested) = (self.asked.clone(), self.rested.clone());
        stage.animator().play(
            Timeline::new()
                .pause(theme::BACKDROP_DELAY)
                .on_end(move |_| {
                    if latest.get() == asked {
                        rested.mark();
                    }
                }),
        );
    }

    /// Shows nothing; the screen's background shows through.
    pub fn clear(&mut self, scene: &mut Scene) {
        self.asked.set(self.asked.get() + 1);
        self.wanted = None;
        self.picture.clear(scene);
    }

    pub fn set_width(&mut self, scene: &mut Scene, width: f32) {
        self.picture.set_size(scene, width, theme::HEIGHT);
    }

    /// Asks for the image once the focus has rested and shows it once it is ready; the owner calls
    /// it from its `update()`. True if the scene changed.
    pub fn update(&mut self, stage: &mut impl Stage) -> bool {
        if self.rested.take()
            && let Some(source) = self.wanted.take()
        {
            self.show(stage, source);
        }
        self.picture.update(stage)
    }
}

impl Widget for Backdrop {
    fn root(&self) -> NodeId {
        self.picture.root()
    }

    fn update(&mut self, ui: &mut Ui) {
        Backdrop::update(self, ui);
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use arl_media::Colour;

    use super::*;
    use crate::texture::ImageState;
    use crate::texture::tests::Kit;

    #[test]
    fn backdrop_follows_the_focus_once_it_rests() {
        let mut kit = Kit::new("backdrop", 1 << 22);
        let (root, frames) = (kit.scene.root(), kit.frames.clone());
        let mut backdrop = Backdrop::new(&mut kit.scene, root, 1920.0, &frames);
        let source = |kit: &Kit, name: &str, colour| ImageSource::File {
            path: kit.folder.jpeg(name, 40, 50, colour),
            version: 0,
        };
        let (first, second) = (
            source(&kit, "first.jpg", Colour::rgb(200, 20, 20)),
            source(&kit, "second.jpg", Colour::rgb(20, 20, 200)),
        );
        let start = Instant::now();
        backdrop.show_after_rest(&mut kit, first);
        kit.animator.advance(start, &mut kit.scene);
        // The focus moves on before it rests.
        let moved = start + Duration::from_millis(100);
        kit.animator.advance(moved, &mut kit.scene);
        backdrop.show_after_rest(&mut kit, second);
        kit.animator.advance(moved, &mut kit.scene);
        frames.take();
        kit.animator
            .advance(start + Duration::from_millis(350), &mut kit.scene);
        assert!(!frames.take());
        backdrop.update(&mut kit);
        assert_eq!(
            backdrop.picture.state(),
            None,
            "the first one is not asked for"
        );
        kit.animator
            .advance(moved + Duration::from_millis(300), &mut kit.scene);
        assert!(frames.take(), "the loop wakes when the focus has rested");
        backdrop.update(&mut kit);
        assert_eq!(backdrop.picture.state(), Some(ImageState::Loading));
        kit.run();
        assert!(backdrop.update(&mut kit));
        assert!(matches!(
            backdrop.picture.state(),
            Some(ImageState::Ready(_))
        ));
        let node = kit.scene.get(backdrop.root()).unwrap();
        assert_eq!((node.width, node.height), (1920.0, theme::HEIGHT));
        backdrop.clear(&mut kit.scene);
        assert_eq!(backdrop.picture.state(), None);
    }
}
