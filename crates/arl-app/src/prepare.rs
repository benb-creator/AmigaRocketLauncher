//! `arl prepare-stick` (`ux.md` 2.17): prepares a USB stick for the THEA1200 without the window,
//! in the window's words.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, BufRead, Write};
use std::mem::{self, Discriminant};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use arl_core::{
    App, Environment, Job, JobFailure, JobKind, JobState, JobSubject, NoticeKind, PrepFloppies,
    PrepPlan, PrepTarget, PreparedFor, Stage, StartHook, Startup, StickContent,
};
use arl_media::FontSet;
use arl_model::{Source, SourceId, SourceKind, SourceState, Timestamp};
use arl_observable::{List, Subscriptions};
use arl_ui::{PrepareLook, Texts, Word};

/// How the tool ends; its exit code (`ux.md` 2.17).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// The stick is ready.
    Done,
    /// No stick was chosen.
    Nothing,
    /// The preparation failed; the stick is not ready.
    Failed,
    /// A wrong command line, or a question that can't be asked.
    Usage,
    /// No USB stick found, or `--stick` names no folder that can be used.
    NoStick,
    NoSpace,
    /// ARL has no games for the stick.
    NoGames,
    /// Stopped with Ctrl+C.
    Stopped,
}

impl End {
    pub fn code(self) -> u8 {
        match self {
            End::Done | End::Nothing => 0,
            End::Failed => 1,
            End::Usage => 2,
            End::NoStick => 3,
            End::NoSpace => 4,
            End::NoGames => 5,
            End::Stopped => 130,
        }
    }
}

/// What the user types: lines, and whether one is there yet.
pub trait Answers: BufRead {
    /// Waits up to `time` for a line; true when one is there, or when the input can't tell.
    fn ready(&mut self, _time: Duration) -> bool {
        true
    }

    /// Drops what was typed and not read yet: it was meant for a list that changed since.
    fn discard(&mut self) {}
}

/// The terminal's lines come whole once Return is pressed (canonical mode).
impl Answers for io::StdinLock<'_> {
    fn ready(&mut self, time: Duration) -> bool {
        #[cfg(unix)]
        {
            let mut input = libc::pollfd {
                fd: libc::STDIN_FILENO,
                events: libc::POLLIN,
                revents: 0,
            };
            let time = time.as_millis().min(i32::MAX as u128) as libc::c_int;
            // SAFETY: poll reads and writes the one struct it is given.
            unsafe { libc::poll(&mut input, 1, time) != 0 }
        }
        #[cfg(not(unix))]
        {
            let _ = time;
            true
        }
    }

    fn discard(&mut self) {
        // SAFETY: tcflush takes a descriptor; on one that is no terminal it fails harmlessly.
        #[cfg(unix)]
        unsafe {
            libc::tcflush(libc::STDIN_FILENO, libc::TCIFLUSH);
        }
    }
}

#[cfg(test)]
impl Answers for io::Cursor<Vec<u8>> {}

/// Where the tool reads and writes, and whether a person is there.
pub struct Console<'a> {
    pub input: &'a mut dyn Answers,
    pub out: &'a mut dyn Write,
    pub err: &'a mut dyn Write,
    /// The input is a terminal: the tool may ask.
    pub asking: bool,
    /// The output is a terminal: progress is rewritten in place.
    pub terminal: bool,
}

/// The tool: a client of `App` like the window.
pub struct PrepareStick {
    app: Rc<App>,
    texts: Texts,
    /// ARL's data folder: the notes of sticks and the lists of left-out games.
    data: PathBuf,
    /// The install's fonts, for the stick's pictures.
    fonts: PathBuf,
}

/// The plugged-in sticks as the list shows them.
struct StickList {
    rows: Vec<Row>,
}

/// A stick in the list.
struct Row {
    name: String,
    mount: PathBuf,
    free: Option<u64>,
    writable: bool,
    /// Its state: what it is prepared for, whether it was scanned.
    lines: Vec<String>,
}

/// Progress on standard output: on a terminal one line per job, rewritten in place; else a line
/// when a step starts and every 10 s.
struct Lines {
    terminal: bool,
    width: usize,
    /// The characters of the line being rewritten; none is open at 0.
    open: usize,
    shown: Option<Instant>,
    stage: Option<Discriminant<Stage>>,
}

/// The games that go to the Carousel alone, and those left out, by the row of their reason.
#[derive(Default)]
struct Reasons {
    carousel: BTreeMap<String, Vec<String>>,
    left_out: BTreeMap<String, Vec<String>>,
}

impl PrepareStick {
    pub fn new(app: Rc<App>, environment: &Environment) -> PrepareStick {
        let language = app.settings().system.language.value().get();
        PrepareStick {
            app,
            texts: Texts::new(language),
            data: environment.paths.data.clone(),
            fonts: environment.install.fonts(),
        }
    }

    /// Chooses the stick, brings the library up to date, looks at the stick and prepares it, for
    /// Both, with `floppies` the floppy games ARL starts.
    pub fn run(&self, stick: Option<&Path>, floppies: PrepFloppies, console: &mut Console) -> End {
        let texts = &self.texts;
        self.wait_until(|| self.app.startup().get() == Startup::Ready);
        let stick = match self.choose(stick, console) {
            Ok(stick) => stick,
            Err(end) => return end,
        };
        // From here on the stick is the user's choice: Ctrl+C stops what runs.
        Terminal::catch_interrupt();
        let name = stick.name().to_string();
        let sources = self.app.library().sources().snapshot();
        let folders = self.app.settings().library.device_folders.value().get();
        let sticks: Vec<&Rc<Source>> = (sources.iter())
            .filter(|source| *source.kind() == SourceKind::Stick)
            .collect();
        if folders.is_empty() && sticks.is_empty() {
            let _ = writeln!(console.err, "{}", texts.get(Word::NoGameFolderYet));
            return End::NoGames;
        }
        let mut lines = Lines::new(console.terminal);
        if !self.update_library(&folders, &sticks, console, &mut lines) {
            return self.stopped(&name, console);
        }

        // The look at the stick, for both targets.
        let fonts = match FontSet::load(&self.fonts) {
            Ok(fonts) => fonts,
            Err(error) => {
                let _ = writeln!(console.err, "arl: the fonts cannot be loaded: {error}");
                return End::Failed;
            }
        };
        let look = PrepareLook::new(texts.language(), self.app.library().sources(), &fonts);
        let prep = self.app.stick_prep();
        prep.target().set(PrepTarget::Both);
        prep.floppies().set(floppies);
        let planned = Rc::new(RefCell::new(None));
        prep.plan(&stick, Rc::new(look), {
            let planned = planned.clone();
            move |plan| *planned.borrow_mut() = Some(plan)
        });
        if !self.wait_until(|| planned.borrow().is_some() || prep.job().get().is_some()) {
            return self.stopped(&name, console);
        }
        if let Some(job) = prep.job().get() {
            let _ = writeln!(console.out, "{}", texts.fill(Word::JobLook, &[&name]));
            if !self.follow(&job, console, &mut lines) {
                return self.stopped(&name, console);
            }
        }
        if !self.wait_until(|| planned.borrow().is_some()) {
            return self.stopped(&name, console);
        }
        let plan = planned.take().expect("planned");
        let reasons = Reasons::of(&plan, texts);
        if plan.games() == 0 {
            let _ = writeln!(console.err, "{}", texts.get(Word::NoGameStarts));
            reasons.write(console.err, texts);
            return End::NoGames;
        }
        let space = texts.fill(
            Word::PrepSpace,
            &[&texts.size(plan.needed), &texts.size(plan.free)],
        );
        if plan.needed > plan.free {
            let space = space.trim_end_matches('.');
            let _ = writeln!(
                console.err,
                "{}.",
                texts.fill(Word::NotReadyBecause, &[&name, space])
            );
            return End::NoSpace;
        }

        let out = &mut *console.out;
        let (copy, convert) = (plan.copy.len() as u64, plan.convert.len() as u64);
        let games = plan.games() as u64;
        let _ = writeln!(out, "{}", texts.fill(Word::JobStickPrep, &[&name]));
        let summary = texts.fill(
            Word::GamesForStick,
            &[
                &texts.games(games as u32),
                &texts.number(copy),
                &texts.number(convert),
                &texts.number(games.saturating_sub(copy + convert)),
            ],
        );
        let _ = writeln!(out, "  {summary}");
        let _ = writeln!(out, "  {space}");
        let notes = [
            (!plan.whdload, Word::PrepNoWhdload),
            (!plan.front_end, Word::PrepNoProgram),
            (!plan.package, Word::PrepNoPackage),
        ];
        for (_, word) in notes.iter().filter(|(applies, _)| *applies) {
            let _ = writeln!(out, "  {}", texts.get(*word));
        }
        // Whether a step on the THEA1200 will be left, foreseen by the look.
        match &plan.hook {
            Some(StartHook::NoSystemDisk) => {
                let _ = writeln!(out, "  {}", texts.get(Word::PrepNoWorkbench));
            }
            Some(StartHook::Refused(reason)) => {
                let _ = writeln!(out, "  {}", texts.get(Word::PrepNoStartEntry));
                let _ = writeln!(out, "  {reason}");
            }
            _ => {}
        }
        if !plan.old_drawers.is_empty() {
            let size = plan.old_drawers.iter().map(|drawer| drawer.size).sum();
            let count = texts.number(plan.old_drawers.len() as u64);
            let line = texts.fill(Word::PrepOldDrawers, &[&count, &texts.size(size)]);
            let _ = writeln!(out, "  {line}");
        }
        let root = stick
            .root()
            .map(|root| root.to_path_buf())
            .unwrap_or_default();
        let job = prep.start(plan);
        if !self.follow(&job, console, &mut lines) {
            job.cancel();
            self.wait_until(|| job.state().is_ended());
            return self.stopped(&name, console);
        }
        match job.state() {
            JobState::Done => {}
            JobState::Failed(failure) => {
                let reason = match failure {
                    _ if !root.is_dir() => Word::StickRemoved,
                    JobFailure::ReadOnly => Word::StickReadOnly,
                    JobFailure::StorageFull => Word::PrepNoSpace,
                    _ => Word::FileNotWritten,
                };
                let reason = texts.get(reason);
                let _ = writeln!(
                    console.err,
                    "{}",
                    texts.fill(Word::NotReadyBecause, &[&name, reason])
                );
                return End::Failed;
            }
            _ => return self.stopped(&name, console),
        }
        let Some(result) = prep.result().get() else {
            return End::Failed;
        };

        // The result page of `ux.md` 2.16, line for line.
        let out = &mut *console.out;
        let _ = writeln!(out, "{}", texts.fill(Word::StickReady, &[&name]));
        let prepared = StickContent {
            prepared: match result.target {
                PrepTarget::Both => PreparedFor::Both,
                PrepTarget::Arl => PreparedFor::Arl,
                PrepTarget::TheaMenu => PreparedFor::Carousel,
            },
            at: None,
            games: result.games,
            started: false,
        };
        let took = texts.fill(Word::Took, &[&texts.clock(job.elapsed())]);
        let prepared = texts.prepared(&prepared, Timestamp(0), 0);
        let _ = writeln!(out, "{prepared}{}{took}", Texts::DOT);
        let there = result
            .games
            .saturating_sub(result.copied + result.converted);
        let _ = match result.copied + result.converted {
            0 => writeln!(out, "{}", texts.get(Word::PrepUpToDate)),
            _ => writeln!(
                out,
                "{}",
                texts.fill(
                    Word::CopiedConverted,
                    &[
                        &texts.number(result.copied.into()),
                        &texts.number(result.converted.into()),
                        &texts.number(there.into()),
                    ],
                )
            ),
        };
        if result.target == PrepTarget::Both {
            let (arl, carousel) = (texts.games(result.startable), texts.games(result.games));
            let _ = writeln!(out, "{}", texts.fill(Word::PerTarget, &[&arl, &carousel]));
        }
        reasons.write(out, texts);
        if !reasons.is_empty() {
            match self.write_left_out(&name, &reasons) {
                Ok(file) => {
                    let file = Texts::path(&file);
                    let _ = writeln!(out, "{}", texts.fill(Word::GamesBehindReasons, &[&file]));
                }
                Err(error) => log::warn!("the list of left-out games cannot be written: {error}"),
            }
        }
        // What is still to do on the THEA1200: nothing once the start hook is in its Workbench.
        let steps: &[Word] = match &result.hook {
            None => &[],
            Some(StartHook::Written | StartHook::Present) => &[Word::StartsByItself],
            Some(StartHook::NoSystemDisk) => &[
                Word::OneStepLeft,
                Word::StepSwitchToWorkbench,
                Word::StepPrepareAgain,
            ],
            Some(StartHook::Refused(_)) => &[
                Word::OneStepLeftOnThea,
                Word::StepStartWorkbench,
                Word::StepTypeInstall,
            ],
        };
        for step in steps {
            let _ = writeln!(out, "{}", texts.get(*step));
        }
        let boot = match result.target {
            PrepTarget::Both => Word::BootModeBoth,
            PrepTarget::Arl => Word::BootModeArl,
            PrepTarget::TheaMenu => Word::BootModeCarousel,
        };
        let _ = writeln!(out, "{}", texts.get(boot));
        let _ = writeln!(out, "{}", texts.fill(Word::EjectBefore, &[&name]));
        End::Done
    }

    /// The stick at `mount`, or one the user picks from the plugged-in sticks.
    fn choose(&self, mount: Option<&Path>, console: &mut Console) -> Result<Rc<Source>, End> {
        let texts = &self.texts;
        let sources = self.app.sources();
        if let Some(mount) = mount {
            let Some(stick) = sources.stick_for(mount) else {
                let mount = mount.display().to_string();
                let _ = writeln!(console.err, "{}", texts.fill(Word::NotStickRoot, &[&mount]));
                return Err(End::NoStick);
            };
            if !stick.writable() {
                let reason = texts.get(Word::StickReadOnly);
                let name = stick.name();
                let _ = writeln!(
                    console.err,
                    "{}",
                    texts.fill(Word::NotReadyBecause, &[&name, reason])
                );
                return Err(End::NoStick);
            }
            return Ok(stick);
        }
        let mut sticks = sources.plugged_in();
        let mut list = self.stick_list(&sticks);
        // While the question waits, sticks that come or go change the list.
        let mut changed = || {
            self.app.pump(Duration::from_millis(50));
            let now = sources.plugged_in();
            let same = now.len() == sticks.len()
                && (now.iter().zip(&sticks))
                    .all(|(a, b)| Rc::ptr_eq(a, b) && a.writable() == b.writable());
            if same {
                return None;
            }
            sticks = now;
            Some(self.stick_list(&sticks))
        };
        let at = list.choose(texts, console, &mut changed)?;
        let writable: Vec<&Rc<Source>> = sticks.iter().filter(|stick| stick.writable()).collect();
        Ok(writable[at].clone())
    }

    /// The plugged-in sticks as the list shows them, with what each is prepared for and, for those
    /// in use, whether they were scanned.
    fn stick_list(&self, sticks: &[Rc<Source>]) -> StickList {
        let (texts, sources) = (&self.texts, self.app.sources());
        let (local, offset) = self.now();
        let in_use = |stick: &Source| {
            (self.app.library().sources().snapshot().iter()).any(|source| source.id() == stick.id())
        };
        let rows = (sticks.iter())
            .map(|stick| {
                let root = stick
                    .root()
                    .map(|root| root.to_path_buf())
                    .unwrap_or_default();
                let mut lines = Vec::new();
                match (stick.writable(), stick.id(), in_use(stick)) {
                    (false, _, _) => lines.push(texts.get(Word::CantBePrepared).to_string()),
                    // A stick in use is read; one that is not, only by ARL's note of it.
                    (true, SourceId::Stick(id), true) => {
                        let content = StickContent::read_noted(&root, &self.data, id);
                        lines.push(texts.prepared(&content, local, offset));
                    }
                    (true, SourceId::Stick(id), false) => {
                        lines.push(match StickContent::noted(&self.data, id) {
                            Some(content) => texts.prepared(&content, local, offset),
                            None => texts.get(Word::LeftUntouched).to_string(),
                        });
                    }
                    (true, _, _) => {}
                }
                if in_use(stick) {
                    let state = sources.scan_state(stick);
                    lines.push(texts.scan_state(&state, local, offset));
                }
                Row {
                    name: stick.name().to_string(),
                    mount: root,
                    free: stick.free_space().filter(|_| stick.writable()),
                    writable: stick.writable(),
                    lines,
                }
            })
            .collect();
        StickList { rows }
    }

    /// Lists the game folders and sticks in use, then shows the scans as at ARL's start until they
    /// and the look for Kickstarts ended; false when the user stopped.
    fn update_library(
        &self,
        folders: &[PathBuf],
        sticks: &[&Rc<Source>],
        console: &mut Console,
        lines: &mut Lines,
    ) -> bool {
        let texts = &self.texts;
        let sources = self.app.sources();
        let (local, offset) = self.now();
        let _ = writeln!(console.out, "{}", texts.get(Word::GameFolders));
        for folder in folders {
            let state = texts.scan_state(&sources.folder_scan(folder), local, offset);
            let _ = writeln!(console.out, "  {}  {state}", Texts::path(folder));
        }
        for stick in sticks {
            let state = texts.scan_state(&sources.scan_state(stick), local, offset);
            let name = texts.fill(Word::UsbNamed, &[&stick.name()]);
            let _ = writeln!(console.out, "  {name}  {state}");
        }
        // Sticks in use that are out, as the library remembers them.
        let chosen = self.app.settings().library.chosen_sticks.value().get();
        let away = (chosen.iter())
            .filter(|stick| !(sticks.iter()).any(|other| *other.id() == SourceId::Stick(stick.id)));
        for stick in away {
            let state = texts.scan_state(&sources.away_scan(&stick.id), local, offset);
            let name = texts.fill(Word::UsbNamed, &[&stick.name]);
            let _ = writeln!(console.out, "  {name}  {state}");
        }
        let finished = Rc::new(RefCell::new(Vec::new()));
        let mut subscriptions = Subscriptions::default();
        subscriptions.add(self.app.notices().events().subscribe({
            let (finished, texts) = (finished.clone(), Texts::new(texts.language()));
            move |notice| {
                if let NoticeKind::ScanFinished { name, games, new } = &notice.kind {
                    // The game folders together have no name of their own.
                    let name = match &**name {
                        "" => texts.get(Word::YourFolders),
                        name => name,
                    };
                    let new = texts.number((*new).into());
                    let line = texts.fill(Word::ScanResult, &[name, &texts.games(*games), &new]);
                    finished.borrow_mut().push(line);
                }
            }
        }));
        let scanning = || {
            let jobs = self.app.jobs().running().snapshot();
            let job = jobs.into_iter().find(|job| *job.kind() == JobKind::Scan);
            let busy = (self.app.library().sources().snapshot().iter())
                .any(|source| matches!(source.state(), SourceState::Scanning { .. }));
            (job, busy)
        };
        loop {
            self.app.pump(Duration::from_millis(50));
            for line in finished.take() {
                let _ = writeln!(console.out, "{line}");
            }
            match scanning() {
                (Some(job), _) => {
                    let source = (self.app.library().sources().snapshot().into_iter())
                        .find(|source| JobSubject::Source(source.id().clone()) == *job.subject());
                    let name = source.map_or_else(String::new, |source| texts.source(&source));
                    let _ = writeln!(console.out, "{}", texts.fill(Word::JobScan, &[&name]));
                    if !self.follow(&job, console, lines) {
                        return false;
                    }
                }
                (None, true) => {
                    if !self.wait_until(|| scanning().0.is_some() || !scanning().1) {
                        return false;
                    }
                }
                (None, false) => break,
            }
        }
        // The scan's results come after its job; the Kickstarts the stick gets are looked for too.
        let roms = self.app.roms();
        let ended = self.wait_until(|| !roms.scanning().get());
        self.app.pump(Duration::from_millis(50));
        for line in finished.take() {
            let _ = writeln!(console.out, "{line}");
        }
        ended
    }

    /// Shows the progress of `job` until it ends; false when the user stopped.
    fn follow(&self, job: &Rc<Job>, console: &mut Console, lines: &mut Lines) -> bool {
        loop {
            self.app.pump(Duration::from_millis(50));
            let ended = job.state().is_ended();
            let line = format!("  {}", self.texts.progress(job));
            lines.show(console.out, &line, job.progress().stage, ended);
            if ended {
                return true;
            }
            if Terminal::interrupted() {
                lines.end(console.out);
                return false;
            }
            self.app.wait(Some(Duration::from_millis(250)));
        }
    }

    /// Now as local time (seconds since 1970 in the local time zone), and the seconds the time
    /// zone is ahead of UTC, as the platform tells them.
    fn now(&self) -> (Timestamp, i64) {
        let now = (SystemTime::now().duration_since(UNIX_EPOCH))
            .map_or(0, |since| since.as_secs() as i64);
        let offset = self.app.utc_offset(now);
        (Timestamp(now + offset), offset)
    }

    /// Applies worker results until `done` holds; false when the user stopped.
    fn wait_until(&self, done: impl Fn() -> bool) -> bool {
        loop {
            self.app.pump(Duration::from_millis(50));
            if done() {
                return true;
            }
            if Terminal::interrupted() {
                return false;
            }
            self.app.wait(Some(Duration::from_millis(250)));
        }
    }

    fn stopped(&self, name: &str, console: &mut Console) -> End {
        let line = self.texts.fill(Word::StoppedNotReady, &[name]);
        let _ = writeln!(console.out, "{line}");
        End::Stopped
    }

    /// `<data>/prepare/<label>-left-out.txt`: each reason, then its games by title. One file per
    /// stick, replaced at each preparation.
    fn write_left_out(&self, name: &str, reasons: &Reasons) -> std::io::Result<PathBuf> {
        let label: String = (name.chars())
            .map(|c| match c {
                '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '-',
                c => c,
            })
            .collect();
        let file = self
            .data
            .join("prepare")
            .join(format!("{label}-left-out.txt"));
        let mut text = Vec::new();
        reasons.write_titles(&mut text, &self.texts);
        fs::create_dir_all(file.parent().expect("a folder"))?;
        fs::write(&file, text)?;
        Ok(file)
    }
}

impl StickList {
    /// Shows the sticks and asks for one by its number; the index among the writable ones. While
    /// it waits, `changed` gives the list anew when sticks came or went: it is shown again, and
    /// what was typed meanwhile is dropped, as its number may now mean another stick.
    fn choose(
        &mut self,
        texts: &Texts,
        console: &mut Console,
        changed: &mut dyn FnMut() -> Option<StickList>,
    ) -> Result<usize, End> {
        const LOOK: Duration = Duration::from_millis(250);
        if self.rows.is_empty() {
            let lines = match cfg!(target_os = "linux") {
                true => [Word::NoStickFound, Word::PlugInOrGive],
                false => [Word::NoStickDetection, Word::GiveFolder],
            };
            for word in lines {
                let _ = writeln!(console.err, "{}", texts.get(word));
            }
            return Err(End::NoStick);
        }
        self.show(texts, console);
        if !console.asking {
            let _ = writeln!(console.err, "{}", texts.get(Word::GiveStick));
            return Err(End::Usage);
        }
        loop {
            let _ = write!(console.out, "{} ", texts.get(Word::WhichStick));
            let _ = console.out.flush();
            while !console.input.ready(LOOK) {
                if let Some(list) = changed() {
                    *self = list;
                    console.input.discard();
                    let _ = writeln!(console.out);
                    self.show(texts, console);
                    let _ = write!(console.out, "{} ", texts.get(Word::WhichStick));
                    let _ = console.out.flush();
                }
            }
            let mut answer = String::new();
            let read = console.input.read_line(&mut answer).unwrap_or(0);
            let answer = answer.trim();
            if read == 0 || answer.is_empty() {
                let _ = writeln!(console.out, "{}", texts.get(Word::NothingPrepared));
                return Err(End::Nothing);
            }
            let writable = self.rows.iter().filter(|row| row.writable).count();
            match answer.parse::<usize>() {
                Ok(number) if (1..=writable).contains(&number) => return Ok(number - 1),
                // No stick left to prepare: how to get one.
                _ if writable == 0 => {
                    let _ = writeln!(console.out, "{}.", texts.get(Word::PlugInStick));
                }
                _ => {
                    let count = writable.to_string();
                    let _ = writeln!(console.out, "{}", texts.fill(Word::TypeNumber, &[&count]));
                }
            }
        }
    }

    /// The list of sticks, numbered; read-only ones without a number.
    fn show(&self, texts: &Texts, console: &mut Console) {
        let out = &mut *console.out;
        if self.rows.is_empty() {
            let _ = writeln!(out, "{}", texts.get(Word::NoStickFound));
            return;
        }
        let _ = writeln!(out, "{}", texts.get(Word::UsbSticks));
        let mut number = 0;
        for row in &self.rows {
            let at = match row.writable {
                true => {
                    number += 1;
                    number.to_string()
                }
                false => "–".to_string(),
            };
            let mut head = format!("  {at}  {}  {}", row.name, row.mount.display());
            if let Some(free) = row.free {
                head.push_str("  ");
                head.push_str(&texts.fill(Word::SizeFree, &[&texts.size(free)]));
            }
            let _ = writeln!(out, "{head}");
            for line in &row.lines {
                let _ = writeln!(out, "     {line}");
            }
        }
    }
}

impl Lines {
    fn new(terminal: bool) -> Lines {
        Lines {
            terminal,
            width: Terminal::width(),
            open: 0,
            shown: None,
            stage: None,
        }
    }

    /// Shows a job's line; `last` when the job ended, whose line stays.
    fn show(&mut self, out: &mut dyn Write, line: &str, stage: Stage, last: bool) {
        const TERMINAL: Duration = Duration::from_millis(250);
        const PLAIN: Duration = Duration::from_secs(10);
        let now = Instant::now();
        let since = self.shown.map(|shown| now.duration_since(shown));
        if self.terminal {
            if !last && since.is_some_and(|since| since < TERMINAL) {
                return;
            }
            // Cut at the terminal's width, from the right.
            let line: String = line.chars().take(self.width.saturating_sub(1)).collect();
            let length = line.chars().count();
            let pad = " ".repeat(self.open.saturating_sub(length));
            let _ = write!(out, "\r{line}{pad}");
            self.open = length;
            if last {
                self.end(out);
            }
        } else {
            let stage = Some(mem::discriminant(&stage));
            if !last && self.stage == stage && since.is_some_and(|since| since < PLAIN) {
                return;
            }
            let _ = writeln!(out, "{line}");
            self.stage = stage;
        }
        self.shown = Some(now);
        let _ = out.flush();
        if last {
            (self.shown, self.stage) = (None, None);
        }
    }

    /// Ends the line being rewritten, so the next output starts on a new line.
    fn end(&mut self, out: &mut dyn Write) {
        if self.open > 0 {
            let _ = writeln!(out);
            self.open = 0;
        }
    }
}

impl Reasons {
    /// The games a plan leaves to the Carousel alone (for both targets) and those it leaves out.
    fn of(plan: &PrepPlan, texts: &Texts) -> Reasons {
        let mut reasons = Reasons::default();
        let carousel = match plan.target {
            PrepTarget::Both => &mut reasons.carousel,
            PrepTarget::Arl | PrepTarget::TheaMenu => &mut reasons.left_out,
        };
        for (game, obstacle) in &plan.cannot_start {
            let titles = carousel.entry(texts.start_reason(*obstacle)).or_default();
            titles.push(game.title().to_string());
        }
        for (game, obstacle) in &plan.impossible {
            let titles = reasons
                .left_out
                .entry(texts.prep_reason(*obstacle))
                .or_default();
            titles.push(game.title().to_string());
        }
        reasons
    }

    fn is_empty(&self) -> bool {
        self.carousel.is_empty() && self.left_out.is_empty()
    }

    fn lists(&self) -> [(Word, &BTreeMap<String, Vec<String>>); 2] {
        [
            (Word::CarouselOnlyCount, &self.carousel),
            (Word::LeftOut, &self.left_out),
        ]
    }

    /// The two lists with each reason and its number of games, most games first.
    fn write(&self, out: &mut dyn Write, texts: &Texts) {
        for (word, list) in self
            .lists()
            .into_iter()
            .filter(|(_, list)| !list.is_empty())
        {
            let games = list.values().map(Vec::len).sum::<usize>() as u32;
            let _ = writeln!(out, "{}", texts.fill(word, &[&texts.games(games)]));
            let mut rows: Vec<(&String, usize)> = list
                .iter()
                .map(|(reason, titles)| (reason, titles.len()))
                .collect();
            rows.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
            for (reason, count) in rows {
                let _ = writeln!(out, "{:>8}  {reason}", texts.number(count as u64));
            }
        }
    }

    /// The same with the titles below each reason.
    fn write_titles(&self, out: &mut dyn Write, texts: &Texts) {
        for (word, list) in self
            .lists()
            .into_iter()
            .filter(|(_, list)| !list.is_empty())
        {
            let games = list.values().map(Vec::len).sum::<usize>() as u32;
            let _ = writeln!(out, "{}", texts.fill(word, &[&texts.games(games)]));
            for (reason, titles) in list {
                let _ = writeln!(out, "\n{reason}");
                let mut titles = titles.clone();
                titles.sort();
                for title in titles {
                    let _ = writeln!(out, "  {title}");
                }
            }
            let _ = writeln!(out);
        }
    }
}

/// What the tool asks of the terminal and the system.
struct Terminal;

#[cfg(unix)]
mod signal {
    use std::sync::atomic::{AtomicBool, Ordering};

    /// Set by the handler of SIGINT: a signal handler can only reach a static.
    pub static INTERRUPTED: AtomicBool = AtomicBool::new(false);

    pub extern "C" fn on_interrupt(_: libc::c_int) {
        INTERRUPTED.store(true, Ordering::Relaxed);
    }

    pub fn interrupted() -> bool {
        INTERRUPTED.load(Ordering::Relaxed)
    }
}

impl Terminal {
    /// Ctrl+C stops the work in hand once; a second one ends the program at once.
    fn catch_interrupt() {
        #[cfg(unix)]
        // SAFETY: the handler only stores into an atomic; the action is fully set before use.
        unsafe {
            let mut action: libc::sigaction = mem::zeroed();
            action.sa_sigaction = signal::on_interrupt as *const () as usize;
            action.sa_flags = libc::SA_RESETHAND;
            libc::sigemptyset(&mut action.sa_mask);
            libc::sigaction(libc::SIGINT, &action, std::ptr::null_mut());
        }
    }

    fn interrupted() -> bool {
        #[cfg(unix)]
        return signal::interrupted();
        #[cfg(not(unix))]
        false
    }

    /// The width of the terminal on standard output; 80 where it is not known.
    fn width() -> usize {
        #[cfg(unix)]
        {
            // SAFETY: TIOCGWINSZ fills the struct it is given.
            let mut size: libc::winsize = unsafe { mem::zeroed() };
            if unsafe { libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, &mut size) } == 0
                && size.ws_col > 0
            {
                return usize::from(size.ws_col);
            }
        }
        80
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;
    use std::sync::Arc;

    use arl_model::Language;
    use arl_platform::FakePlatform;
    use arl_testkit::StickTree;

    use super::*;

    /// What the tool wrote, and how it ended.
    struct Ran {
        end: End,
        out: String,
        err: String,
    }

    /// Runs `run` with `input` as what the user types; `asking`: a person is there.
    fn run(input: &str, asking: bool, tool: impl FnOnce(&mut Console) -> End) -> Ran {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let mut console = Console {
            input: &mut Cursor::new(input.as_bytes().to_vec()),
            out: &mut out,
            err: &mut err,
            asking,
            terminal: false,
        };
        let end = tool(&mut console);
        Ran {
            end,
            out: String::from_utf8(out).unwrap(),
            err: String::from_utf8(err).unwrap(),
        }
    }

    fn texts() -> Texts {
        Texts::new(Language(*b"en"))
    }

    fn row(name: &str, writable: bool) -> Row {
        Row {
            name: name.into(),
            mount: PathBuf::from("/media/ben").join(name),
            free: writable.then_some(21_400_000_000),
            writable,
            lines: vec!["Left untouched so far".into()],
        }
    }

    fn list() -> StickList {
        StickList {
            rows: vec![
                row("BACKUP", false),
                row("GAMES-1", true),
                row("PHOTO", true),
            ],
        }
    }

    #[test]
    fn exit_codes_are_those_of_the_design() {
        let codes = [
            End::Done,
            End::Nothing,
            End::Failed,
            End::Usage,
            End::NoStick,
            End::NoSpace,
            End::NoGames,
            End::Stopped,
        ]
        .map(End::code);
        assert_eq!(codes, [0, 0, 1, 2, 3, 4, 5, 130]);
    }

    #[test]
    fn a_stick_is_picked_by_its_number_after_a_wrong_one() {
        let ran = run("x\n3\n2\n", true, |console| {
            match list().choose(&texts(), console, &mut || None) {
                Ok(at) => {
                    assert_eq!(at, 1, "PHOTO, the second stick that can be written");
                    End::Done
                }
                Err(end) => end,
            }
        });
        assert_eq!(ran.end, End::Done);
        assert!(ran.out.contains("USB sticks"));
        assert!(ran.out.contains("  –  BACKUP  /media/ben/BACKUP\n"));
        assert!(
            ran.out
                .contains("  1  GAMES-1  /media/ben/GAMES-1  21.4 GB free")
        );
        assert_eq!(ran.out.matches("Type a number from 1 to 2.").count(), 2);
    }

    /// Answers that come after `waits` looks found none.
    struct Late {
        lines: Cursor<Vec<u8>>,
        waits: usize,
    }

    impl io::Read for Late {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            io::Read::read(&mut self.lines, buffer)
        }
    }

    impl BufRead for Late {
        fn fill_buf(&mut self) -> io::Result<&[u8]> {
            self.lines.fill_buf()
        }

        fn consume(&mut self, amount: usize) {
            self.lines.consume(amount)
        }
    }

    impl Answers for Late {
        fn ready(&mut self, _time: Duration) -> bool {
            self.waits = self.waits.saturating_sub(1);
            self.waits == 0
        }

        fn discard(&mut self) {
            self.lines = Cursor::new(b"1\n".to_vec());
        }
    }

    #[test]
    fn the_list_follows_sticks_that_come_or_go_while_it_asks() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let mut input = Late {
            lines: Cursor::new(b"2\n".to_vec()),
            waits: 3,
        };
        let mut console = Console {
            input: &mut input,
            out: &mut out,
            err: &mut err,
            asking: true,
            terminal: false,
        };
        // GAMES-1 is pulled, NEW comes: the list is shown again and what was typed is dropped.
        let mut lists = vec![StickList {
            rows: vec![row("NEW", true), row("PHOTO", true)],
        }];
        let at = list().choose(&texts(), &mut console, &mut || lists.pop());
        assert_eq!(at, Ok(0), "NEW, the first stick of the new list");
        let out = String::from_utf8(out).unwrap();
        assert_eq!(out.matches("USB sticks").count(), 2, "{out}");
        assert!(out.contains("  1  NEW  /media/ben/NEW"), "{out}");
    }

    #[test]
    fn enter_alone_prepares_nothing_and_a_script_is_not_asked() {
        let ran = run("\n", true, |console| {
            list().choose(&texts(), console, &mut || None).unwrap_err()
        });
        assert_eq!(ran.end, End::Nothing);
        assert!(ran.out.ends_with("Nothing prepared.\n"));

        let ran = run("1\n", false, |console| {
            list().choose(&texts(), console, &mut || None).unwrap_err()
        });
        assert_eq!(ran.end, End::Usage);
        assert!(ran.out.contains("GAMES-1"));
        assert!(ran.err.contains("--stick <mount point>"));
    }

    #[test]
    fn no_stick_says_how_to_go_on() {
        let mut empty = StickList { rows: Vec::new() };
        let ran = run("", true, |console| {
            empty.choose(&texts(), console, &mut || None).unwrap_err()
        });
        assert_eq!(ran.end, End::NoStick);
        assert!(ran.out.is_empty());
        assert!(ran.err.contains("arl prepare-stick --stick <mount point>"));
    }

    /// The tool on a desktop with these sticks plugged in, its home in `home`.
    fn tool(home: &Path, sticks: &[&StickTree]) -> (PrepareStick, Rc<App>) {
        let platform = Arc::new(FakePlatform::new(home));
        let volumes = sticks.iter().enumerate();
        let volumes = volumes
            .map(|(at, stick)| FakePlatform::stick(stick.root(), &format!("GAMES-{}", at + 1)));
        platform.set_volumes(volumes.collect());
        let environment = Environment {
            platform,
            ..Environment::for_tests(home)
        };
        let app = App::new(environment.clone());
        (PrepareStick::new(app.clone(), &environment), app)
    }

    #[test]
    fn times_are_local_as_the_platform_tells() {
        let home = StickTree::new();
        let platform = Arc::new(FakePlatform::new(home.root()));
        platform.set_utc_offset(7200);
        let environment = Environment {
            platform,
            ..Environment::for_tests(home.root())
        };
        let app = App::new(environment.clone());
        let (local, offset) = PrepareStick::new(app.clone(), &environment).now();
        app.shutdown();
        let utc = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        assert_eq!(offset, 7200);
        assert!((local.0 - offset - utc).abs() <= 1);
    }

    #[test]
    fn no_stick_plugged_in() {
        let home = StickTree::new();
        let (tool, app) = tool(home.root(), &[]);
        let ran = run("", true, |console| {
            tool.run(None, PrepFloppies::DosDisks, console)
        });
        app.shutdown();
        assert_eq!(ran.end, End::NoStick);
        assert!(ran.err.contains("No USB stick found."));
    }

    #[test]
    fn a_stick_picked_from_the_list_or_named_needs_games_to_prepare() {
        let (home, stick) = (StickTree::new(), StickTree::new());
        let (tool, app) = tool(home.root(), &[&stick]);
        // Not in use: shown by its name alone, nothing on it is read.
        let ran = run("1\n", true, |console| {
            tool.run(None, PrepFloppies::DosDisks, console)
        });
        assert_eq!(ran.end, End::NoGames);
        assert!(ran.out.contains("GAMES-1"));
        assert!(ran.out.contains("Left untouched so far"));
        assert!(ran.err.contains("No game folder is chosen yet."));

        let ran = run("", false, |console| {
            tool.run(Some(stick.root()), PrepFloppies::DosDisks, console)
        });
        assert_eq!(ran.end, End::NoGames);
        assert!(ran.out.is_empty(), "no question: {}", ran.out);
        app.shutdown();
    }

    #[test]
    fn a_folder_that_is_no_stick_is_refused() {
        let (home, stick) = (StickTree::new(), StickTree::new());
        let (tool, app) = tool(home.root(), &[&stick]);
        let folder = stick.add_folder("Games");
        let ran = run("", false, |console| {
            tool.run(Some(&folder), PrepFloppies::DosDisks, console)
        });
        app.shutdown();
        assert_eq!(ran.end, End::NoStick);
        assert!(
            ran.err
                .contains("is not the root folder of a plugged-in stick.")
        );
    }
}
