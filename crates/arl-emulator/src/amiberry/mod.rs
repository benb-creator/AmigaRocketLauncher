//! Amiberry 8.5 or newer.

use std::collections::VecDeque;
use std::io::{self, BufRead, BufReader, Read};
use std::mem;
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use crate::{
    CommandLine, Emulator, EmulatorError, EmulatorInfo, LaunchPlan, RunOutcome, StartFailure,
    WhdloadFailure, WhdloadState,
};

pub mod command;
pub mod controller;
pub mod host_config;

pub use command::AmiberryCommand;
pub use controller::ControllerFiles;
pub use host_config::HostConfig;

/// Amiberry, started as a child process with a host configuration ARL owns.
pub struct Amiberry {
    program: PathBuf,
    host: HostConfig,
    /// A run that ends sooner did not start.
    early: Duration,
    /// The running program, for `stop`.
    child: Mutex<Option<Child>>,
    /// What the running program printed.
    log: Mutex<Log>,
    /// `stop` was asked during this run.
    stopped: AtomicBool,
}

impl Amiberry {
    /// `home` is `<data>/amiberry`: ARL's Amiberry home, configuration and WHDLoad folders.
    pub fn new(program: PathBuf, home: PathBuf) -> Amiberry {
        Amiberry {
            program,
            host: HostConfig::new(home),
            early: Duration::from_secs(5),
            child: Mutex::new(None),
            log: Mutex::new(Log::default()),
            stopped: AtomicBool::new(false),
        }
    }

    pub fn host(&self) -> &HostConfig {
        &self.host
    }

    fn child(&self) -> MutexGuard<'_, Option<Child>> {
        self.child.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn log(&self) -> MutexGuard<'_, Log> {
        self.log.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Emulator for Amiberry {
    fn probe(&self) -> Result<EmulatorInfo, EmulatorError> {
        let output = Command::new(&self.program)
            .arg("--version")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .map_err(|error| match error.kind() {
                io::ErrorKind::NotFound => EmulatorError::NotFound,
                _ => EmulatorError::StartFailed(error.to_string()),
            })?;
        let text = String::from_utf8_lossy(&output.stdout);
        let line = text.lines().next().unwrap_or_default().trim();
        // "Amiberry 8.5.0 (2026.10.27)"; older versions print their help instead.
        let version = line.strip_prefix("Amiberry ").and_then(|rest| {
            let mut numbers = rest
                .split(|c: char| !c.is_ascii_digit())
                .map(str::parse::<u32>);
            Some((
                numbers.next()?.ok()?,
                numbers.next()?.ok()?,
                numbers.next()?.ok()?,
            ))
        });
        match version {
            Some(version) if version >= (8, 5, 0) => Ok(EmulatorInfo {
                name: "Amiberry".to_string(),
                version: Some(version),
                program: self.program.clone(),
            }),
            _ => Err(EmulatorError::TooOld {
                found: line.to_string(),
            }),
        }
    }

    /// `Ready` or `Missing`: fetching and its failure are states of the launcher.
    fn whdload_state(&self) -> WhdloadState {
        if self.host.whdboot().join("WHDLoad").is_file() {
            WhdloadState::Ready
        } else {
            WhdloadState::Missing
        }
    }

    /// Runs `amiberry --download-whdboot`: WHDLoad from whdload.de, Kickstart relocation files and
    /// libraries from Aminet, the game database from GitHub. Runs without a display.
    fn fetch_whdload(&self, progress: &dyn Fn(Option<f32>)) -> Result<(), WhdloadFailure> {
        // Amiberry prints no progress; each step logs "Downloading <file> ...", and a first fetch has
        // nine: WHDLoad, host-quit, boot-data.zip, Kickstart files, four libraries, the game database.
        const STEPS: f32 = 9.0;
        let command = self
            .host
            .command(&self.program, None, vec!["--download-whdboot".into()]);
        command
            .prepare()
            .map_err(|error| WhdloadFailure::NotWritable(error.to_string()))?;
        progress(Some(0.0));
        let mut child = command
            .process()
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| WhdloadFailure::DownloadFailed(error.to_string()))?;
        let mut steps = 0.0;
        let mut offline = false;
        let mut failure = None;
        for line in child.stdout.take().into_iter().flat_map(lines) {
            if line.starts_with("Downloading ") && line.ends_with(" ...") {
                steps += 1.0;
                progress(Some((steps / STEPS).min(0.95)));
            } else if let Some(reason) = line.strip_prefix("Download failed: ") {
                // curl's "Couldn't resolve host name", "Couldn't connect to server".
                offline |= reason.contains("resolve") || reason.contains("connect");
                failure = Some(reason.to_string());
            }
        }
        let status = child.wait();
        // Success is WHDLoad being there: a partial failure (exit code 2) may concern only a library.
        if self.whdload_state() == WhdloadState::Ready {
            progress(Some(1.0));
            return Ok(());
        }
        Err(match (offline, failure) {
            (true, _) => WhdloadFailure::Offline,
            (false, Some(reason)) => WhdloadFailure::DownloadFailed(reason),
            (false, None) => WhdloadFailure::DownloadFailed(match status {
                Ok(status) => format!("Amiberry ended with {status}"),
                Err(error) => error.to_string(),
            }),
        })
    }

    fn command(&self, plan: &LaunchPlan) -> CommandLine {
        self.host.command(
            &self.program,
            Some(plan),
            AmiberryCommand::new(plan).arguments(),
        )
    }

    fn run(&self, command: &CommandLine) -> RunOutcome {
        let not_launched = |error: io::Error| RunOutcome::DidNotStart {
            reason: StartFailure::NotLaunched(error.to_string()),
            log: Vec::new(),
        };
        *self.log() = Log::default();
        self.stopped.store(false, Ordering::SeqCst);
        if let Err(error) = command.prepare() {
            return not_launched(error);
        }
        let started = Instant::now();
        let mut child = match command
            .process()
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
        {
            Ok(child) => child,
            Err(error) => return not_launched(error),
        };
        log::info!("started {}", command.program.display());
        let streams = (child.stdout.take(), child.stderr.take());
        *self.child() = Some(child);
        // Both streams end when the program does.
        if let (Some(stdout), Some(stderr)) = streams {
            thread::scope(|scope| {
                scope.spawn(|| {
                    for line in lines(stderr) {
                        self.log().add(line);
                    }
                });
                for line in lines(stdout) {
                    self.log().add(line);
                }
            });
        }
        let status = self.child().take().and_then(|mut child| child.wait().ok());
        let play_time = started.elapsed();
        log::info!(
            "{} ended after {play_time:?}: {status:?}",
            command.program.display()
        );
        mem::take(&mut *self.log()).outcome(
            status,
            play_time,
            self.early,
            self.stopped.load(Ordering::SeqCst),
        )
    }

    /// Sends `QUIT` through Amiberry's IPC socket, so that Amiberry closes as from its menu; kills the
    /// program when there is no socket or it does not answer. The run then counts as a normal end.
    fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        #[cfg(unix)]
        {
            use std::io::Write;
            use std::os::unix::net::UnixStream;

            let socket = self.log().socket.clone();
            if let Some(socket) = socket {
                // One command per line; the answer is `OK` or `ERROR`.
                let quit = UnixStream::connect(&socket).and_then(|mut stream| {
                    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
                    stream.write_all(b"QUIT\n")?;
                    let mut answer = [0; 2];
                    stream.read_exact(&mut answer)?;
                    match &answer {
                        b"OK" => Ok(()),
                        _ => Err(io::Error::other("QUIT refused")),
                    }
                });
                match quit {
                    Ok(()) => return,
                    Err(error) => {
                        log::warn!("cannot quit Amiberry through {}: {error}", socket.display())
                    }
                }
            }
        }
        if let Some(child) = self.child().as_mut() {
            let _ = child.kill();
        }
    }
}

/// The lines of a stream, decoded leniently, until it ends.
fn lines(stream: impl Read) -> impl Iterator<Item = String> {
    BufReader::new(stream)
        .split(b'\n')
        .map_while(Result::ok)
        .map(|line| String::from_utf8_lossy(&line).trim_end().to_string())
}

/// What Amiberry printed with `--log`: the last lines, the first known failure, the IPC socket.
#[derive(Debug, Default)]
struct Log {
    lines: VecDeque<String>,
    failure: Option<StartFailure>,
    /// Between "ROM loader.." and "ROM loader end", where "Failed to open" concerns the Kickstart.
    rom_loader: bool,
    socket: Option<PathBuf>,
}

impl Log {
    /// The failures are found while the lines arrive: a long run pushes the start out of the tail.
    fn add(&mut self, line: String) {
        const TAIL: usize = 200;
        // Lines written while the emulation runs carry a time prefix, so markers are searched anywhere.
        if line.contains("ROM loader..") {
            self.rom_loader = true;
        } else if line.contains("ROM loader end") {
            self.rom_loader = false;
        } else if let Some((_, socket)) = line.split_once("IPC: Listening on ") {
            self.socket = Some(PathBuf::from(socket.trim()));
        }
        if self.failure.is_none() {
            self.failure = if self.rom_loader && line.contains("Failed to open '") {
                Some(StartFailure::RomRejected)
            } else if line.contains("WHDLoad is not installed") {
                Some(StartFailure::WhdloadMissing)
            } else if line.contains("WHDBooter - WARNING: No slave file found")
                || line.contains("WHDBooter - Auto-detect: failed to open archive")
                || line.contains("Unknown extension for autoload")
            {
                Some(StartFailure::MediaUnreadable)
            } else {
                None
            };
        }
        if self.lines.len() == TAIL {
            self.lines.pop_front();
        }
        self.lines.push_back(line);
    }

    /// A known failure line wins; a run ended by `stop` is normal; then an early end; then the status.
    fn outcome(
        self,
        status: Option<ExitStatus>,
        play_time: Duration,
        early: Duration,
        stopped: bool,
    ) -> RunOutcome {
        let log = Vec::from(self.lines);
        if let Some(reason) = self.failure {
            return RunOutcome::DidNotStart { reason, log };
        }
        if stopped {
            return RunOutcome::Normal { play_time };
        }
        if play_time < early {
            let code = status.and_then(|status| status.code());
            return RunOutcome::DidNotStart {
                reason: StartFailure::EndedEarly { code },
                log,
            };
        }
        match status {
            Some(status) if status.success() => RunOutcome::Normal { play_time },
            _ => RunOutcome::Crashed { log },
        }
    }
}

#[cfg(all(test, unix))]
mod tests;
