//! `LaunchScreen`: the lights go down, the emulator gets the display, and the way back to the details
//! page (`ux.md` 2.7; `ux.md` 4, rows 12 and 13; `architecture.md` 4.11).

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use arl_core::{App, Launch, LaunchPhase, Step};
use arl_media::Colour;
use arl_media::text::Fit;
use arl_model::{Game, PadButton};
use arl_observable::Subscription;

use crate::anim::{Animation, Target, Timeline};
use crate::bind::{Frames, Watch};
use crate::screen::details::placed_over;
use crate::screen::{Hint, Host, Screen, Transition, canvas_width};
use crate::text::{CrossFade, Label, Picture};
use crate::texts::{Texts, Word};
use crate::texture::{Budget, ImageRequest};
use crate::widget::button::{add_rect, set_area, set_position};
use crate::{Action, InputDevice, InputMapper, NodeId, NodeKind, Ui, theme};

/// The UI as the details and launch screens need it: besides stage and words, the app, the image
/// sizes, frame requests, the input device, and the hand-over of the display.
pub trait Player: Host {
    fn app(&self) -> &Rc<App>;
    /// Image sizes of this device and screen; Details and launch use the thumbnail after `thumb`.
    fn budget(&self) -> Budget;
    fn frames(&self) -> &Frames;
    fn input(&mut self) -> &mut InputMapper;
    /// The launch screen has gone dark: the UI gives the display to the game (`Display::release`,
    /// then `launch.display_released()`) and takes it back once the launch has ended.
    fn hand_over(&mut self, launch: &Rc<Launch>);
}

/// `hand_over` asks the loop of `Ui::run` to release the display after this pass's updates; the
/// loop returns the error of a display that did not come back.
impl Player for Ui {
    fn app(&self) -> &Rc<App> {
        Ui::app(self)
    }

    fn budget(&self) -> Budget {
        Ui::budget(self)
    }

    fn frames(&self) -> &Frames {
        Ui::frames(self)
    }

    fn input(&mut self) -> &mut InputMapper {
        Ui::input(self)
    }

    fn hand_over(&mut self, launch: &Rc<Launch>) {
        self.set_handing_over(launch);
    }
}

/// The screen between Play and the game: the cover in the middle, the title, what is being prepared,
/// and how to get back. It goes black, hands the display over, and closes when the launch has ended.
pub struct LaunchScreen {
    launch: Rc<Launch>,
    cover: ImageRequest,
    /// The cover's place on the details page, where it starts.
    from: [f32; 4],
    nodes: Option<Nodes>,
    /// Marked when the phase changes, when the screen has stayed long enough and when it is dark.
    watch: Option<Watch>,
    _phase: Option<Subscription>,
    /// The way in has played and the screen has stayed its minimum time.
    shown: Rc<Cell<bool>>,
    /// The fade to black has ended.
    dark: Rc<Cell<bool>>,
    fading: bool,
    handed: bool,
    /// The hint word for Back.
    cancel: &'static str,
}

/// The nodes, made when the screen enters.
struct Nodes {
    root: NodeId,
    cover: Picture,
    title: Label,
    status: Label,
    /// The progress bar: its track, and the amber part inside it.
    track: NodeId,
    bar: NodeId,
    hints: Vec<Label>,
    black: NodeId,
    width: f32,
}

impl LaunchScreen {
    /// The cover in the middle: top, width, height.
    const COVER: (f32, f32, f32) = (150.0, 384.0, 480.0);
    const TITLE_Y: f32 = 670.0;
    const STATUS_Y: f32 = 742.0;
    /// The progress bar: top, width, height.
    const BAR: (f32, f32, f32) = (792.0, 384.0, 6.0);
    const HINTS_Y: f32 = 892.0;
    const HINTS_PITCH: f32 = 52.0;
    /// The way in (cover 400 ms, words from 300 to 500 ms), then at least 1200 ms before the screen
    /// goes black (`ux.md` 4, row 12).
    const STAYS: Duration = Duration::from_millis(1700);

    /// The screen of `launch`; `cover` is the cover as the details page asked for it, `from` its place there.
    pub fn new(launch: Rc<Launch>, cover: ImageRequest, from: [f32; 4]) -> LaunchScreen {
        LaunchScreen {
            launch,
            cover,
            from,
            nodes: None,
            watch: None,
            _phase: None,
            shown: Rc::default(),
            dark: Rc::default(),
            fading: false,
            handed: false,
            cancel: "",
        }
    }

    pub fn launch(&self) -> &Rc<Launch> {
        &self.launch
    }

    /// The lines on how to quit the emulator and change disks, with the names of the buttons on `device`.
    fn hint_lines(&self, texts: &Texts, device: InputDevice) -> Vec<String> {
        let gamepad = device == InputDevice::TheGamepad;
        let name = |button| match button {
            PadButton::Start if gamepad => "Ⓗ",
            PadButton::Back if gamepad => "Ⓜ",
            PadButton::LeftShoulder if gamepad => "Ⓛ",
            PadButton::RightShoulder if gamepad => "Ⓡ",
            PadButton::Start => "Start",
            PadButton::Back => "Back",
            PadButton::Guide => "Guide",
            PadButton::LeftShoulder => "LB",
            PadButton::RightShoulder => "RB",
            // The launcher's chords use only the buttons above.
            _ => "?",
        };
        let hints = self.launch.hints();
        let (home, menu) = hints.quit_chord;
        let quit = [
            texts.fill(Word::QuitHint, &[name(home), name(menu)]),
            texts.fill(Word::QuitKeys, &[hints.quit_key, hints.menu_key]),
        ];
        let mut lines = vec![quit.join("  ·  ")];
        lines.extend(
            hints.disk_swap.map(|(first, second)| {
                texts.fill(Word::NextDiskHint, &[name(first), name(second)])
            }),
        );
        lines
    }

    /// Shows what is being prepared; when the launch is ready and the screen has stayed long
    /// enough, it fades to black and then hands the display over.
    fn show_phase<U: Player>(&mut self, ui: &mut U) {
        let phase = self.launch.phase().get();
        let (step, progress) = match phase {
            LaunchPhase::Preparing(step, progress) => (step, progress),
            LaunchPhase::ReadyForDisplay => (Step::Starting, None),
            LaunchPhase::Running | LaunchPhase::Ended(_) => return,
        };
        let texts = ui.texts();
        let status = texts.get(match step {
            Step::Unpacking => Word::Unpacking,
            Step::GettingWhdload => Word::GettingWhdload,
            Step::Starting => Word::Starting,
        });
        let status = match progress {
            Some(done) => {
                let percent = ((done.clamp(0.0, 1.0) * 100.0) as u32).to_string();
                texts.fill(Word::Progress, &[status, &percent])
            }
            None => status.to_owned(),
        };
        let Some(nodes) = &mut self.nodes else {
            return;
        };
        nodes.status.set_text(ui, &status, None);
        let (_, bar, height) = Self::BAR;
        let scene = ui.scene();
        let left = (nodes.width - nodes.status.size().0) / 2.0;
        set_position(scene, nodes.status.root(), left, Self::STATUS_Y);
        let filled = progress.map_or(0.0, |done| bar * done.clamp(0.0, 1.0));
        set_area(scene, nodes.bar, [0.0, 0.0, filled, height]);
        scene.node(nodes.track).visible = progress.is_some();
        if phase != LaunchPhase::ReadyForDisplay || !self.shown.get() {
            return;
        }
        if self.dark.get() {
            if !self.handed {
                self.handed = true;
                ui.hand_over(&self.launch);
            }
        } else if !self.fading {
            self.fading = true;
            let (dark, watch) = (self.dark.clone(), self.watch.clone());
            ui.animator().play(
                Timeline::new()
                    .tween(nodes.black, Target::Opacity(1.0), Animation::LaunchBlack)
                    .on_end(move |_| {
                        dark.set(true);
                        if let Some(watch) = watch {
                            watch.mark();
                        }
                    }),
            );
        }
    }
}

impl<U: Player + 'static> Screen<U> for LaunchScreen {
    fn root(&self) -> NodeId {
        self.nodes
            .as_ref()
            .map_or_else(NodeId::default, |nodes| nodes.root)
    }

    fn game(&self) -> Option<&Rc<Game>> {
        Some(self.launch.game())
    }

    /// Lights down: plain `bg` over the page, the cover to the middle, then title, status and hints.
    fn enter(&mut self, ui: &mut U) {
        if self.nodes.is_some() {
            return;
        }
        let watch = Watch::new(ui.frames());
        self._phase = Some(watch.on(self.launch.phase().changed()));
        let device = ui.input().device().get();
        let lines = self.hint_lines(ui.texts(), device);
        self.cancel = ui.texts().get(Word::Cancel);
        let name = self.launch.game().title();

        let scene = ui.scene();
        let width = canvas_width(scene);
        let parent = scene.root();
        let root = scene.add(parent, NodeKind::Group);
        set_area(scene, root, [0.0, 0.0, width, theme::HEIGHT]);
        let plain = add_rect(scene, root, theme::BG, [0.0, 0.0, width, theme::HEIGHT]);
        scene.node(plain).opacity = 0.0;
        // The cover starts where the details page shows it: the same centre, scaled to that size.
        let (top, cover_width, cover_height) = Self::COVER;
        let left = (width - cover_width) / 2.0;
        let mut cover = Picture::new(scene, root, cover_width, cover_height);
        let node = scene.node(cover.root());
        (node.x, node.y, node.scale) = placed_over(self.from, cover_width, cover_height);
        let words = scene.add(root, NodeKind::Group);
        scene.node(words).opacity = 0.0;
        let line = |lines| Fit {
            width: width - 2.0 * theme::SAFE_X,
            lines,
            ..Fit::default()
        };
        let mut title = Label::new(scene, words, theme::DISPLAY_L, line(1));
        let mut status = Label::new(scene, words, theme::META, line(1));
        status.set_colour(scene, theme::TEXT_DIM);
        let (bar_top, bar_width, bar_height) = Self::BAR;
        let track = add_rect(
            scene,
            words,
            theme::LINE,
            [left, bar_top, bar_width, bar_height],
        );
        let bar = add_rect(scene, track, theme::ACCENT, [0.0; 4]);
        let mut hints: Vec<Label> = lines
            .iter()
            .map(|_| {
                let mut label = Label::new(scene, words, theme::META, line(1));
                label.set_colour(scene, theme::TEXT_DIM);
                label
            })
            .collect();
        let black = add_rect(scene, root, Colour::BLACK, [0.0, 0.0, width, theme::HEIGHT]);
        scene.node(black).opacity = 0.0;

        title.set_text(ui, &name, None);
        let centre = |label: &Label| (width - label.size().0) / 2.0;
        set_position(ui.scene(), title.root(), centre(&title), Self::TITLE_Y);
        let mut y = Self::HINTS_Y;
        for (label, text) in hints.iter_mut().zip(&lines) {
            label.set_text(ui, text, None);
            set_position(ui.scene(), label.root(), centre(label), y);
            y += Self::HINTS_PITCH;
        }
        cover.show(
            ui,
            self.cover.clone(),
            Some(CrossFade::arriving(Animation::CoverArrives)),
        );
        let moving = cover.root();
        ui.animator().play(
            Timeline::new()
                .tween(plain, Target::Opacity(1.0), Animation::LaunchFadeOut)
                .tween(moving, Target::X(left), Animation::LaunchCover)
                .tween(moving, Target::Y(top), Animation::LaunchCover)
                .tween(moving, Target::Scale(1.0), Animation::LaunchCover)
                .tween(words, Target::Opacity(1.0), Animation::LaunchTitleIn),
        );
        let (shown, mark) = (self.shown.clone(), watch.clone());
        ui.animator()
            .play(Timeline::new().pause(Self::STAYS).on_end(move |_| {
                shown.set(true);
                mark.mark();
            }));
        self.watch = Some(watch);
        self.nodes = Some(Nodes {
            root,
            cover,
            title,
            status,
            track,
            bar,
            hints,
            black,
            width,
        });
        self.show_phase(ui);
    }

    /// Black, or what is left of the lights-down, fades away over the details page.
    fn leave(&mut self, ui: &mut U) {
        let root = Screen::<U>::root(self);
        ui.animator()
            .animate(root, Target::Opacity(0.0), Animation::Return);
    }

    fn update(&mut self, ui: &mut U) {
        if let Some(nodes) = &mut self.nodes {
            nodes.cover.update(ui);
            nodes.title.update(ui);
            nodes.status.update(ui);
            for hint in &mut nodes.hints {
                hint.update(ui);
            }
        }
        if self.watch.as_ref().is_some_and(Watch::take) {
            self.show_phase(ui);
        }
    }

    /// Back cancels while the game is being prepared; nothing else is used until the game has run.
    fn act(&mut self, action: &Action, _ui: &mut U) -> Transition<U> {
        match action {
            Action::Back => {
                if matches!(self.launch.phase().get(), LaunchPhase::Preparing(..)) {
                    self.launch.cancel();
                }
                Transition::Stay
            }
            Action::Fullscreen | Action::Quit => Transition::Pass,
            _ => Transition::Stay,
        }
    }

    fn hints(&self) -> Vec<Hint> {
        match self.launch.phase().get() {
            LaunchPhase::Preparing(..) => vec![Hint {
                action: Action::Back,
                label: self.cancel,
            }],
            _ => Vec::new(),
        }
    }

    /// Back to the details page once the launch has ended.
    fn next(&mut self, _ui: &mut U) -> Transition<U> {
        match self.launch.phase().get() {
            LaunchPhase::Ended(_) => Transition::Pop,
            _ => Transition::Stay,
        }
    }
}

#[cfg(test)]
mod tests {
    use arl_core::LaunchOutcome;

    use super::*;
    use crate::Recipe;
    use crate::screen::details::DetailsScreen;
    use crate::screen::details::tests::{TestPlayer, focus_on_play, navigator, phases, play_hint};
    use crate::texture::{ImagePriority, ImageSource};

    #[test]
    fn play_runs_the_phases_hands_over_the_display_and_returns_with_the_focus_on_play() {
        let mut player = TestPlayer::new("t31-play");
        player.add_rom();
        let game = player.add_game("Nebula Run", "Games/Nebula Run/Disk1.adf", &[]);
        let mut navigator = navigator(&mut player, &game);
        assert!(play_hint(&navigator));
        let pressed = player.now;

        navigator.act(&Action::Accept, &mut player);
        assert_eq!(navigator.screens(), 2, "the launch screen is on top");
        let (seen, _subscription) = phases(&player);
        player.run_until(&mut navigator, |navigator, _| navigator.screens() == 1);

        let seen = seen.borrow();
        let at = |wanted: fn(&LaunchPhase) -> bool| seen.iter().position(wanted);
        let ready = at(|phase| *phase == LaunchPhase::ReadyForDisplay).expect("ready");
        let running = at(|phase| *phase == LaunchPhase::Running).expect("running");
        let ended = at(|phase| matches!(phase, LaunchPhase::Ended(LaunchOutcome::Normal { .. })))
            .expect("ended normally");
        assert!(ready < running && running < ended, "{seen:?}");
        let [(handed, shown)] = player.handed[..] else {
            panic!("one hand-over: {:?}", player.handed);
        };
        assert!(!shown, "the display is released while the game runs");
        assert!(
            handed - pressed >= LaunchScreen::STAYS,
            "the lights-down shows before the game"
        );
        assert!(player.host.kit.probe.shown(), "the display is back");
        assert_eq!(game.play_count(), 1);

        player.settle(&mut navigator);
        assert_eq!(navigator.overlays(), 0, "no dialog after a normal end");
        assert!(play_hint(&navigator));
        assert!(focus_on_play(&mut player));
    }

    #[test]
    fn the_launch_screen_tells_how_to_get_back_and_back_cancels_while_preparing() {
        let mut player = TestPlayer::new("t31-cancel");
        player.add_rom();
        let game = player.add_game("Nebula Run", "Games/Nebula Run/Disk1.adf", &[]);
        let mut navigator = navigator(&mut player, &game);
        navigator.act(&Action::Accept, &mut player);
        let launch = player
            .app
            .launcher()
            .current()
            .get()
            .expect("a launch runs");
        let screen = LaunchScreen::new(
            launch.clone(),
            ImageRequest {
                source: ImageSource::Qr("".into()),
                recipe: Recipe::Backdrop,
                priority: ImagePriority::Near,
            },
            DetailsScreen::COVER,
        );
        let lines = screen.hint_lines(player.texts(), InputDevice::TheGamepad);
        assert!(
            lines[0].contains("Ⓗ + Ⓜ") && lines[0].contains("F11"),
            "{lines:?}"
        );
        assert_eq!(lines.len(), 1, "one disk: no hint for the next one");
        let xbox = screen.hint_lines(player.texts(), InputDevice::Xbox);
        assert!(xbox[0].contains("Start + Back"), "{xbox:?}");

        // Without a pump the launch stays in Preparing.
        let now = player.now;
        navigator.update(&mut player, now);
        assert_eq!(
            navigator.hints(),
            [Hint {
                action: Action::Back,
                label: "Cancel",
            }]
        );
        navigator.act(&Action::Back, &mut player);
        player.run_until(&mut navigator, |navigator, _| navigator.screens() == 1);
        assert_eq!(
            launch.phase().get(),
            LaunchPhase::Ended(LaunchOutcome::Cancelled)
        );
        player.settle(&mut navigator);
        assert!(player.handed.is_empty(), "the display stayed");
        assert_eq!(navigator.overlays(), 0);
        assert!(play_hint(&navigator));
    }
}
