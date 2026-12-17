use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use arl_core::{App, DeviceClass, Environment, JobId, Launch, LaunchPhase, PowerAction};
use arl_media::FontSet;
use arl_media::text::FontError;
use arl_observable::Subscriptions;

use crate::anim::Animator;
use crate::bind::{Frames, Watch};
use crate::input::InputMapper;
use crate::screen::controllers::MappingFiles;
use crate::screen::first_start::FirstStart;
use crate::screen::help::HelpScreen;
use crate::screen::library::LibraryScreen;
use crate::screen::splash::Splash;
use crate::screen::{Navigator, Screen, Transition};
use crate::sound::{Sound, Sounds};
use crate::texts::Texts;
use crate::texture::{Budget, DiskCache, MediaPool, TextureCache};
use crate::widget::notice_view::NoticeView;
use crate::widget::tile::TileLook;
use crate::{Action, Display, DisplayError, GamepadInfo, InputEvent, Scene};

/// How the user ended the program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    Quit,
    /// Shut down or restart the device (Menu on a kiosk device).
    Power(PowerAction),
}

/// The UI: owns the display, the scene and the UI services; runs the main loop.
pub struct Ui {
    app: Rc<App>,
    /// None while a game runs.
    display: Option<Box<dyn Display>>,
    scene: Scene,
    animator: Animator,
    textures: TextureCache,
    media: MediaPool,
    fonts: FontSet,
    input: InputMapper,
    texts: Texts,
    frames: Frames,
    budget: Budget,
    /// The canvas width in units, 1440–2520; the height is 1080.
    width: f32,
    /// Confirm button, screen fit, motion, button hints or the input device changed.
    settings: Watch,
    /// The setting "Full screen" changed.
    fullscreen: Watch,
    /// A launch started or ended.
    launched: Watch,
    sounds: Sounds,
    /// The last lines of the log, for Settings › Show log.
    log: Box<dyn Fn() -> Vec<String>>,
    /// The gamepad mappings that the display reads, for Remap.
    mappings: MappingFiles,
    /// The launch whose screen has gone dark: the loop gives it the display.
    handing_over: Option<Rc<Launch>>,
    /// Asked for by a screen; the loop returns it after the pass.
    ending: Option<Ending>,
    /// The stick preparation whose result the user has seen (`ux.md` 2.16: the Menu row says
    /// `done` until then).
    seen_preparation: Option<JobId>,
    /// Keeps the watches informed.
    _subscriptions: Subscriptions,
}

impl Ui {
    /// How long one pass of the loop applies worker results.
    const PUMP_BUDGET: Duration = Duration::from_millis(4);

    /// The UI on `display`, with the fonts and the thumbnail cache of `environment`. The device class comes from
    /// the environment; the screen makes a standard device large above 1350 pixels high, small up to 720.
    pub fn new(
        app: Rc<App>,
        mut display: Box<dyn Display>,
        environment: &Environment,
    ) -> Result<Ui, FontError> {
        let fonts = FontSet::load(&environment.install.fonts())?;
        let height = display.info().height;
        let class = match environment.device_class() {
            class if environment.device.device_class.is_some() => class,
            DeviceClass::Standard if height > 1350 => DeviceClass::Large,
            DeviceClass::Standard if height <= 720 => DeviceClass::Small,
            class => class,
        };
        let budget = Budget::of(class);
        let disk = DiskCache::new(environment.paths.cache.join("thumbs"), budget.disk);
        let media = MediaPool::new(budget.workers, disk, fonts.clone());
        let frames = Frames::new();
        let settings = app.settings();
        let input = InputMapper::new();
        let watch = Watch::new(&frames);
        let mut subscriptions = Subscriptions::default();
        subscriptions.add(watch.on(settings.controllers.confirm_with.value().changed()));
        subscriptions.add(watch.on(settings.screen.fit.value().changed()));
        subscriptions.add(watch.on(settings.screen.motion.value().changed()));
        subscriptions.add(watch.on(settings.screen.hints.value().changed()));
        subscriptions.add(watch.on(input.device().changed()));
        let (fullscreen, launched) = (Watch::new(&frames), Watch::new(&frames));
        subscriptions.add(fullscreen.on(settings.screen.fullscreen.value().changed()));
        subscriptions.add(launched.on(app.launcher().current().changed()));
        let mut ui = Ui {
            textures: TextureCache::new(budget.textures, &media, &frames),
            texts: Texts::new(settings.system.language.value().get()),
            sounds: Sounds::new(display.as_mut()),
            display: Some(display),
            scene: Scene::new(),
            animator: Animator::new(),
            input,
            settings: watch,
            app,
            media,
            fonts,
            frames,
            budget,
            width: 0.0,
            fullscreen,
            launched,
            log: Box::new(Vec::new),
            mappings: MappingFiles {
                bundled: environment.install.gamepad_mappings(),
                user: environment.user_mappings(),
            },
            handing_over: None,
            seen_preparation: None,
            ending: None,
            _subscriptions: subscriptions,
        };
        ui.set_wakers();
        ui.apply_settings();
        Ok(ui)
    }

    /// The main loop (`architecture.md` 6.1); returns how the user ended the program, or the error of a display
    /// that did not come back after a game. The splash shows until the database is open, then the first start
    /// while ROMs or games are missing, else the library.
    pub fn run(&mut self) -> Result<Ending, DisplayError> {
        const UPLOADS: usize = 2;
        let mut events = Vec::new();
        let mut actions = Vec::new();
        let mut splash = Splash::new(self);
        splash.enter(self);
        let mut navigator: Option<Navigator> = None;
        // Heard from the start; shown once the library is there.
        let mut notices = NoticeView::new(self.app.notices(), &self.frames, Some(self.app.clone()));
        loop {
            // First, so results that arrived before the waker was set are not left waiting.
            let worked = self.app.pump(Self::PUMP_BUDGET);
            if self.settings.take() {
                self.apply_settings();
                if let Some(navigator) = &mut navigator {
                    self.set_hints(navigator);
                }
            }
            if self.fullscreen.take()
                && let Some(display) = self.display.as_deref_mut()
                && display.info().windowed
            {
                display.set_fullscreen(self.app.settings().screen.fullscreen.value().get());
            }
            if self.launched.take() && self.app.launcher().current().get().is_some() {
                self.play(Sound::Launch);
            }
            let now = Instant::now();
            match &mut navigator {
                Some(navigator) => {
                    navigator.update(self, now);
                    notices.update(self, navigator);
                }
                None if splash.is_done(self) => {
                    splash.leave(self);
                    let screen: Box<dyn Screen> = match FirstStart::is_needed(&self.app) {
                        true => Box::new(FirstStart::new(self)),
                        false => Box::new(LibraryScreen::new(self)),
                    };
                    let mut first =
                        Navigator::new(self, screen, |action, ui: &mut Ui| match action {
                            Action::Help => Transition::Push(Box::new(HelpScreen::new(ui))),
                            Action::Fullscreen if !ui.app().capabilities().kiosk => {
                                let fullscreen = &ui.app().settings().screen.fullscreen;
                                fullscreen.set(!fullscreen.value().get());
                                Transition::Stay
                            }
                            _ => Transition::Pass,
                        });
                    self.set_hints(&mut first);
                    navigator = Some(first);
                }
                None => splash.update(self),
            }
            // The launch screen asked for it in its update, once it was dark.
            if let Some(launch) = self.handing_over.take() {
                self.hand_over(&launch)?;
            }
            self.animator.advance(now, &mut self.scene);
            let display = self
                .display
                .as_deref_mut()
                .expect("shown outside hand_over");
            self.textures.upload(display, UPLOADS);
            if self.scene.dirty() {
                self.scene.draw(display, self.textures.sprites());
                display.present();
            }
            // A used-up budget may have left results waiting: look again without sleeping. `|` uses up a frame
            // request in any case.
            let wait = if worked | self.frames.take() {
                Some(Duration::ZERO)
            } else {
                let toasts = navigator.as_ref().and_then(|navigator| navigator.wait(now));
                let timed = self.frames.wait(now);
                [self.animator.wait(now), self.input.wait(now), toasts, timed]
                    .into_iter()
                    .flatten()
                    .min()
            };
            display.poll(wait, &mut events);
            if events.contains(&InputEvent::Resized) {
                self.fit_screen();
            }
            self.input.map(&events, Instant::now(), &mut actions);
            events.clear();
            for action in actions.drain(..) {
                if action == Action::Quit {
                    return Ok(Ending::Quit);
                }
                if let Some(navigator) = &mut navigator {
                    navigator.act(&action, self);
                }
            }
            if let Some(ending) = self.ending.take() {
                return Ok(ending);
            }
        }
    }

    /// Ends the loop after this pass; the program shuts the app down, then the device if asked.
    pub fn request_quit(&mut self, ending: Ending) {
        self.ending = Some(ending);
    }

    /// The launch screen has gone dark: the loop gives the display to the game after this pass's updates.
    pub(crate) fn set_handing_over(&mut self, launch: &Rc<Launch>) {
        if launch.phase().get() == LaunchPhase::ReadyForDisplay {
            self.handing_over = Some(launch.clone());
        }
    }

    /// Gives the display to the game and takes it back when the launch has ended. While the game runs there is
    /// no display: only worker results wake the loop.
    fn hand_over(&mut self, launch: &Launch) -> Result<(), DisplayError> {
        const RETRY: Duration = Duration::from_millis(200);
        const PATIENCE: Duration = Duration::from_secs(10);
        let display = self.display.take().expect("shown outside hand_over");
        let pads = display.gamepads().into_iter().map(|pad| pad.name).collect();
        let mut seed = display.release();
        self.textures.forget_textures();
        launch.display_released(pads);
        loop {
            self.app.pump(Self::PUMP_BUDGET);
            if matches!(launch.phase().get(), LaunchPhase::Ended(_)) {
                break;
            }
            self.app.wait(None);
        }
        // The emulator's hold on the screen may outlast its process for a moment.
        let deadline = Instant::now() + PATIENCE;
        let display = loop {
            match seed.acquire() {
                Ok(display) => break display,
                Err((error, back)) if Instant::now() < deadline => {
                    log::debug!("the display is not free yet: {error}");
                    seed = back;
                    thread::sleep(RETRY);
                }
                Err((error, _)) => return Err(error),
            }
        };
        self.display = Some(display);
        self.set_wakers();
        // The screen may have another size now; the scene is drawn again in any case.
        self.fit_screen();
        Ok(())
    }

    /// Worker results and finished images end a waiting `poll()`.
    fn set_wakers(&self) {
        if let Some(display) = &self.display {
            self.app.set_waker(display.waker());
            self.media.set_waker(display.waker());
        }
    }

    /// Plays a UI sound unless they are switched off.
    fn play(&mut self, sound: Sound) {
        if self.app.settings().screen.sounds.value().get()
            && let Some(display) = self.display.as_deref_mut()
        {
            self.sounds.play(display, sound);
        }
    }

    /// The glyphs of the device used last and the setting "Button hints".
    fn set_hints(&mut self, navigator: &mut Navigator) {
        let settings = self.app.settings().clone();
        let confirm = settings.controllers.confirm_with.value().get();
        navigator.set_device(self, self.input.device().get(), confirm);
        navigator.set_hints_shown(&mut self.scene, settings.screen.hints.value().get());
    }

    /// Confirm button, motion and screen fit from the settings.
    fn apply_settings(&mut self) {
        let settings = self.app.settings();
        self.input
            .set_confirm(settings.controllers.confirm_with.value().get());
        self.animator
            .set_motion(settings.screen.motion.value().get());
        self.fit_screen();
    }

    /// Scales the root to the screen (`ux.md` 1.3): 1080 units high, 1440–2520 wide, letterboxed outside that,
    /// shrunk around the centre by the setting "Screen fit".
    fn fit_screen(&mut self) {
        const HEIGHT: f32 = 1080.0;
        const NARROWEST: f32 = 1440.0;
        const WIDEST: f32 = 2520.0;
        let Some(display) = self.display.as_deref_mut() else {
            return;
        };
        let info = display.info();
        let (width, height) = (info.width as f32, info.height as f32);
        let unit = (height / HEIGHT).min(width / NARROWEST);
        self.width = (width / unit).min(WIDEST);
        let scale = unit * (1.0 - f32::from(self.app.settings().screen.fit.value().get()) / 100.0);
        let (left, top) = (
            (width - self.width * scale) / 2.0,
            (height - HEIGHT * scale) / 2.0,
        );
        self.input.set_screen(scale, left, top);
        let root = self.scene.root();
        let node = self.scene.node(root);
        node.scale = scale;
        node.x = left;
        node.y = top;
        node.width = self.width;
        node.height = HEIGHT;
        node.clip = true;
    }

    /// Asks for folders in the system's dialog (`Display::choose_folders`); the loop wakes when
    /// `then` has the answer. While a game has the display there is no dialog.
    pub fn choose_folders(
        &mut self,
        start: Option<&Path>,
        many: bool,
        then: impl FnOnce(Result<Vec<PathBuf>, DisplayError>) + Send + 'static,
    ) {
        let Some(display) = self.display.as_deref_mut() else {
            then(Err(DisplayError::Unavailable(
                "a game has the display".into(),
            )));
            return;
        };
        let waker = display.waker();
        display.choose_folders(
            start,
            many,
            Box::new(move |chosen| {
                then(chosen);
                waker();
            }),
        );
    }

    pub fn app(&self) -> &Rc<App> {
        &self.app
    }

    /// Where Settings › Show log gets the last lines of the log.
    pub fn set_log(&mut self, lines: impl Fn() -> Vec<String> + 'static) {
        self.log = Box::new(lines);
    }

    /// The last lines of the log, oldest first; none without a logger.
    pub fn log_lines(&self) -> Vec<String> {
        (self.log)()
    }

    /// The gamepad mapping files of the install and the user.
    pub fn mapping_files(&self) -> &MappingFiles {
        &self.mappings
    }

    /// The pads connected now; none while a game has the display.
    pub fn gamepads(&self) -> Vec<GamepadInfo> {
        self.display
            .as_ref()
            .map(|display| display.gamepads())
            .unwrap_or_default()
    }

    /// The canvas width in units (1440–2520); the height is always 1080.
    pub fn width(&self) -> f32 {
        self.width
    }

    /// Image sizes and limits of this device and screen; `thumb` is the grid's thumbnail.
    pub fn budget(&self) -> Budget {
        self.budget
    }

    /// What the tiles share on this device.
    pub fn tile_look(&self) -> TileLook {
        TileLook::new(self.budget.thumb)
    }

    /// Requests for another pass of the loop, for `Watch` and `ListWatch`.
    pub fn frames(&self) -> &Frames {
        &self.frames
    }

    pub fn input(&mut self) -> &mut InputMapper {
        &mut self.input
    }

    pub fn scene(&mut self) -> &mut Scene {
        &mut self.scene
    }

    pub fn animator(&mut self) -> &mut Animator {
        &mut self.animator
    }

    pub fn textures(&mut self) -> &mut TextureCache {
        &mut self.textures
    }

    pub fn media(&mut self) -> &mut MediaPool {
        &mut self.media
    }

    pub fn fonts(&self) -> &FontSet {
        &self.fonts
    }

    pub fn texts(&self) -> &Texts {
        &self.texts
    }

    /// The stick preparation whose result the user has seen.
    pub fn seen_preparation(&self) -> Option<JobId> {
        self.seen_preparation
    }

    pub fn set_seen_preparation(&mut self, job: JobId) {
        self.seen_preparation = Some(job);
    }
}

#[cfg(test)]
impl Ui {
    /// Makes the texts asked for and plays the animations to their end; a screen's next update
    /// shows the texts.
    pub(crate) fn settle(&mut self) {
        if let Some(display) = self.display.as_deref_mut() {
            self.textures.upload(display, usize::MAX);
        }
        let now = Instant::now();
        self.animator.advance(now, &mut self.scene);
        self.animator
            .advance(now + Duration::from_secs(5), &mut self.scene);
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::mpsc;

    use arl_core::{JobSpec, Lane, Notice, NoticeKind, Startup, Task, TaskContext};

    use super::*;
    use crate::{HeadlessDisplay, HeadlessProbe};

    /// A home folder for one test; removed with the value.
    struct Home(PathBuf);

    impl Home {
        fn new(name: &str) -> Home {
            let path = std::env::temp_dir().join(format!("arl-ui-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            Home(path)
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A UI on a headless display of the given size.
    fn ui(home: &Path, width: u32, height: u32, fit: u8) -> (Ui, HeadlessProbe) {
        let environment = Environment::for_tests(home);
        let app = App::new(environment.clone());
        app.settings().screen.fit.set(fit);
        let display = HeadlessDisplay::new(width, height);
        let probe = display.probe();
        (
            Ui::new(app, Box::new(display), &environment).unwrap(),
            probe,
        )
    }

    /// A worker that sends a result for each signal of the test, until the test drops its end.
    struct Relay(mpsc::Receiver<()>);

    impl Task for Relay {
        type Update = ();
        type Done = ();
        fn run(self: Box<Self>, ctx: &TaskContext<()>) {
            for () in self.0 {
                ctx.send(());
            }
        }
    }

    /// Waits for `done`, long enough for a machine under load; false if it never holds.
    fn wait_for(done: impl Fn() -> bool) -> bool {
        let deadline = Instant::now() + Duration::from_secs(60);
        while !done() {
            if Instant::now() > deadline {
                return false;
            }
            thread::sleep(Duration::from_millis(5));
        }
        true
    }

    /// Without timing: the loop is seen asleep in a poll without deadline, and a round counts only when the
    /// worker's result was the one thing that woke it, as results of the start may come late on a busy machine.
    #[test]
    fn the_idle_loop_sleeps_and_a_worker_result_wakes_it() {
        const ROUNDS: usize = 20;
        let home = Home::new("idle");
        let (mut ui, probe) = ui(&home.0, 1920, 1080, 0);
        let (send, signals) = mpsc::channel();
        let (applied, results) = mpsc::channel();
        // Each result tells whether the database was open: then the splash gave way to the library.
        let app = Rc::downgrade(ui.app());
        ui.app().jobs().start(
            JobSpec::internal(Lane::Cpu),
            Relay(signals),
            move |()| {
                let opened = app
                    .upgrade()
                    .is_some_and(|app| app.startup().get() != Startup::OpeningDatabase);
                let _ = applied.send(opened);
            },
            |_| {},
        );
        let driver = thread::spawn(move || {
            // Slept, woken by the result, and the polls and frames of a round with no other wake.
            let mut seen = (true, true, None);
            for _ in 0..ROUNDS {
                // The start settles (the splash, then the library comes in), then nothing happens.
                if !wait_for(|| probe.is_asleep()) {
                    seen.0 = false;
                    break;
                }
                let (polls, frames, wakes) = (probe.polls(), probe.frames(), probe.wakes());
                send.send(()).unwrap();
                let Ok(opened) = results.recv_timeout(Duration::from_secs(60)) else {
                    seen.1 = false;
                    break;
                };
                if !wait_for(|| probe.is_asleep()) {
                    seen.0 = false;
                    break;
                }
                if opened && probe.wakes() == wakes + 1 {
                    seen.2 = Some((probe.polls() - polls, probe.frames() - frames));
                    break;
                }
            }
            probe.add_input([InputEvent::Quit]);
            seen
        });
        ui.run().unwrap();
        let (slept, woken, round) = driver.join().unwrap();
        assert!(slept, "the idle loop does not sleep");
        assert!(woken, "the worker result did not wake the loop");
        let (polls, frames) = round.expect("no round without other wakes");
        assert!(polls <= 3, "{polls} polls for one result");
        assert_eq!(frames, 0, "nothing changed, so nothing is drawn again");
        // The splash gave way to the library: the navigator's layers (screens, overlays, hint bar,
        // toasts) are what is left.
        let root = ui.scene().root();
        assert_eq!(ui.scene().get(root).unwrap().children().len(), 4);
        ui.app().shutdown();
    }

    #[test]
    fn notices_show_as_toasts() {
        let home = Home::new("toasts");
        let (mut ui, probe) = ui(&home.0, 1920, 1080, 0);
        let (open, gate) = mpsc::channel();
        let notices = ui.app().notices().clone();
        ui.app().jobs().start(
            JobSpec::internal(Lane::Cpu),
            Relay(gate),
            move |()| {
                notices.emit(Notice {
                    kind: NoticeKind::SourceConnected {
                        name: "GAMES-1".into(),
                    },
                    technical: None,
                    actions: Vec::new(),
                })
            },
            |_| {},
        );
        let driver = thread::spawn(move || {
            open.send(()).unwrap();
            // The splash gives way to the library, which shows the toast.
            thread::sleep(Duration::from_millis(1500));
            probe.add_input([InputEvent::Quit]);
        });
        ui.run().unwrap();
        driver.join().unwrap();
        let root = ui.scene().root();
        let layers = ui.scene().get(root).unwrap().children().to_vec();
        let toasts = *layers.last().unwrap();
        assert_eq!(ui.scene().get(toasts).unwrap().children().len(), 1);
        ui.app().shutdown();
    }

    #[test]
    fn the_first_frame_comes_before_the_first_wait() {
        let home = Home::new("first");
        let (mut ui, probe) = ui(&home.0, 1280, 720, 0);
        probe.add_input([InputEvent::Quit]);
        ui.run().unwrap();
        assert_eq!(probe.frames(), 1);
        assert_eq!(probe.polls(), 1);
        ui.app().shutdown();
    }

    #[test]
    fn a_changed_setting_applies_in_the_next_pass() {
        let home = Home::new("setting");
        let (mut ui, probe) = ui(&home.0, 1920, 1080, 0);
        ui.app().settings().screen.fit.set(5);
        probe.add_input([InputEvent::Quit]);
        ui.run().unwrap();
        let root = ui.scene().root();
        assert_eq!(ui.scene().get(root).unwrap().scale, 0.95);
        ui.app().shutdown();
    }

    #[test]
    fn the_canvas_fits_the_screen() {
        let home = Home::new("fit");
        // Screen, fit, then canvas width in units, scale, left and top in pixels.
        let cases = [
            ((1920, 1080), 0, (1920.0, 1.0, 0.0, 0.0)),
            ((1280, 720), 0, (1920.0, 2.0 / 3.0, 0.0, 0.0)),
            ((1024, 768), 0, (1440.0, 768.0 / 1080.0, 0.0, 0.0)),
            ((2560, 1080), 0, (2520.0, 1.0, 20.0, 0.0)),
            ((1280, 1024), 0, (1440.0, 1280.0 / 1440.0, 0.0, 32.0)),
            ((1920, 1080), 4, (1920.0, 0.96, 38.4, 21.6)),
        ];
        for ((width, height), fit, (units, scale, x, y)) in cases {
            let (mut ui, _probe) = ui(&home.0, width, height, fit);
            assert_eq!(ui.width(), units, "{width}×{height}");
            let root = ui.scene().root();
            let node = ui.scene().get(root).unwrap();
            let close = |a: f32, b: f32| (a - b).abs() < 0.01;
            assert!(close(node.scale, scale), "{width}×{height}: {}", node.scale);
            assert!(close(node.x, x) && close(node.y, y), "{width}×{height}");
            assert!(node.clip);
            ui.app().shutdown();
        }
    }
}
