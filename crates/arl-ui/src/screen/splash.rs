//! `Splash` (`ux.md` 2.10): the word mark on `bg` while the database opens, at least 600 ms.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use arl_core::Startup;
use arl_media::text::Fit;

use super::{Hint, Screen, Transition, canvas_width};
use crate::anim::{Animation, Target, Timeline};
use crate::text::Label;
use crate::texts::Word;
use crate::widget::button::set_position;
use crate::{Action, NodeId, Ui, theme};

/// The start of the app. The `Ui` shows it before the library and replaces it once `is_done`.
pub struct Splash {
    word_mark: Label,
    /// The shortest time has passed.
    waited: Rc<Cell<bool>>,
}

impl Splash {
    /// The word mark shows at least this long.
    const SHORTEST: Duration = Duration::from_millis(600);
    /// It grows from this size as it comes in (`ux.md` 4, row 28).
    const SMALL: f32 = 0.96;

    /// The word mark, centred and hidden until `enter`.
    pub fn new(ui: &mut Ui) -> Splash {
        let scene = ui.scene();
        let parent = scene.root();
        let mut word_mark = Label::new(scene, parent, theme::DISPLAY_L, Fit::default());
        let name = ui.texts().get(Word::AppName);
        word_mark.set_text(ui, name, None);
        let (width, height) = word_mark.size();
        let scene = ui.scene();
        let x = (canvas_width(scene) - width) / 2.0;
        set_position(scene, word_mark.root(), x, (theme::HEIGHT - height) / 2.0);
        let node = scene.node(word_mark.root());
        (node.opacity, node.scale) = (0.0, Self::SMALL);
        Splash {
            word_mark,
            waited: Rc::default(),
        }
    }

    /// True once the word mark has shown long enough and the database is open.
    pub fn is_done(&self, ui: &Ui) -> bool {
        self.waited.get() && ui.app().startup().get() != Startup::OpeningDatabase
    }
}

impl Screen for Splash {
    fn root(&self) -> NodeId {
        self.word_mark.root()
    }

    fn enter(&mut self, ui: &mut Ui) {
        ui.scene().set_background(theme::BG);
        let root = self.word_mark.root();
        let (waited, frames) = (self.waited.clone(), ui.frames().clone());
        ui.animator().play(
            Timeline::new()
                .tween(root, Target::Opacity(1.0), Animation::WordMarkIn)
                .tween(root, Target::Scale(1.0), Animation::WordMarkIn),
        );
        ui.animator()
            .play(Timeline::new().pause(Self::SHORTEST).on_end(move |_| {
                waited.set(true);
                frames.request();
            }));
    }

    /// Fades out while the library fades in, and goes.
    fn leave(&mut self, ui: &mut Ui) {
        let root = self.word_mark.root();
        ui.animator().play(
            Timeline::new()
                .tween(root, Target::Opacity(0.0), Animation::StartFade)
                .on_end(move |scene| scene.remove(root)),
        );
    }

    fn update(&mut self, ui: &mut Ui) {
        self.word_mark.update(ui);
    }

    fn act(&mut self, _action: &Action, _ui: &mut Ui) -> Transition {
        Transition::Stay
    }

    fn hints(&self) -> Vec<Hint> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use std::mem;
    use std::time::Instant;

    use arl_core::{App, Environment};

    use super::*;
    use crate::HeadlessDisplay;
    use crate::texture::tests::Folder;

    /// Runs the animations up to `now`.
    fn advance(ui: &mut Ui, now: Instant) {
        let mut scene = mem::take(ui.scene());
        ui.animator().advance(now, &mut scene);
        *ui.scene() = scene;
    }

    #[test]
    fn the_word_mark_shows_at_least_600_ms_and_until_the_database_is_open() {
        let folder = Folder::new("splash");
        let environment = Environment::for_tests(&folder.0);
        let app = App::new(environment.clone());
        let display = Box::new(HeadlessDisplay::new(1920, 1080));
        let mut ui = Ui::new(app.clone(), display, &environment).unwrap();
        let mut splash = Splash::new(&mut ui);
        splash.enter(&mut ui);
        let start = Instant::now();
        advance(&mut ui, start);
        advance(&mut ui, start + Duration::from_millis(500));
        let word_mark = ui.scene().get(splash.root()).unwrap();
        assert_eq!((word_mark.opacity, word_mark.scale), (1.0, 1.0));
        assert!(!splash.is_done(&ui));
        // The results of the database arrive only with `pump`.
        ui.frames().take();
        advance(&mut ui, start + Duration::from_millis(700));
        assert!(ui.frames().take(), "the end of the wait wakes the loop");
        assert!(!splash.is_done(&ui));
        let deadline = Instant::now() + Duration::from_secs(5);
        while app.startup().get() == Startup::OpeningDatabase {
            assert!(Instant::now() < deadline, "the database did not open");
            app.wait(Some(Duration::from_millis(10)));
            app.pump(Duration::from_millis(50));
        }
        assert!(splash.is_done(&ui));
        // It fades out and goes.
        splash.leave(&mut ui);
        let later = Instant::now();
        advance(&mut ui, later);
        advance(&mut ui, later + Duration::from_secs(1));
        assert!(ui.scene().get(splash.root()).is_none());
        app.shutdown();
    }
}
