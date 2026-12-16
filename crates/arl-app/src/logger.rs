use std::backtrace::{Backtrace, BacktraceStatus};
use std::borrow::Cow;
use std::collections::VecDeque;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};
use std::{panic, process, thread};

use log::{Level, LevelFilter, Log, Metadata, Record};

/// The one logger of the process (`architecture.md` 7.2): the file `arl.log` in the log folder with three old
/// files, standard error for errors and with `--verbose` for all, and the last lines in memory.
pub struct Logger {
    verbose: bool,
    state: Mutex<State>,
}

struct State {
    /// None until the log folder is known; the lines are kept in memory meanwhile.
    file: Option<LogFile>,
    lines: VecDeque<String>,
}

impl Logger {
    /// Lines kept in memory, for Settings › Show log and for "Details" in dialogs.
    pub const KEPT: usize = 500;

    pub fn new(verbose: bool) -> Logger {
        Logger {
            verbose,
            state: Mutex::new(State {
                file: None,
                lines: VecDeque::with_capacity(Self::KEPT),
            }),
        }
    }

    /// Makes this the logger behind the `log` macros, for the rest of the process.
    pub fn install(self) -> &'static Logger {
        let logger: &'static Logger = Box::leak(Box::new(self));
        if log::set_logger(logger).is_ok() {
            log::set_max_level(if logger.verbose {
                LevelFilter::Debug
            } else {
                LevelFilter::Info
            });
        }
        logger
    }

    /// Writes to `<folder>/arl.log` from now on, starting with the lines logged so far.
    pub fn set_folder(&self, folder: &Path) {
        let opened = LogFile::open(folder);
        let mut state = self.state();
        match opened {
            Ok(mut file) => {
                for line in &state.lines {
                    file.write(line);
                }
                state.file = Some(file);
            }
            Err(error) => {
                drop(state);
                let message = format!("no log file in {}: {error}", folder.display());
                self.add(Level::Warn, module_path!(), &message);
            }
        }
    }

    /// The last lines, oldest first.
    #[allow(
        dead_code,
        reason = "for Settings › Show log, which has no way to the logger yet"
    )]
    pub fn lines(&self) -> Vec<String> {
        self.state().lines.iter().cloned().collect()
    }

    /// Logs every panic, with a backtrace when `RUST_BACKTRACE` asks for one. A panic on the calling thread (the
    /// main thread) also ends the process with code 70; the panic of a worker is caught by its lane afterwards and
    /// fails only its job.
    pub fn catch_panics(&'static self) {
        const SOFTWARE_ERROR: i32 = 70;
        let main = thread::current().id();
        panic::set_hook(Box::new(move |info| {
            let thread = thread::current();
            let name = thread.name().unwrap_or("without name");
            let backtrace = Backtrace::capture();
            let message = match backtrace.status() {
                BacktraceStatus::Captured => format!("thread {name} {info}\n{backtrace}"),
                _ => format!("thread {name} {info}"),
            };
            self.add(Level::Error, "panic", &message);
            if thread.id() == main {
                self.flush();
                process::exit(SOFTWARE_ERROR);
            }
        }));
    }

    fn add(&self, level: Level, target: &str, message: &str) {
        let time = utc(SystemTime::now());
        let line = format!("{time} {level:<5} {target}: {}", without_queries(message));
        if self.verbose || level == Level::Error {
            eprintln!("{line}");
        }
        let mut state = self.state();
        if let Some(file) = &mut state.file {
            file.write(&line);
        }
        if state.lines.len() == Self::KEPT {
            state.lines.pop_front();
        }
        state.lines.push_back(line);
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Log for Logger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        // Details only of our own crates: those of the libraries (TLS, HTTP) would drown them.
        metadata.level() <= Level::Info
            || (self.verbose
                && metadata.level() == Level::Debug
                && metadata.target().starts_with("arl"))
    }

    fn log(&self, record: &Record) {
        if self.enabled(record.metadata()) {
            self.add(record.level(), record.target(), &record.args().to_string());
        }
    }

    fn flush(&self) {
        if let Some(log) = &mut self.state().file {
            let _ = log.file.flush();
        }
    }
}

/// `arl.log`, with the old files `arl.log.1` (newest) to `arl.log.3`.
struct LogFile {
    path: PathBuf,
    file: File,
    size: u64,
}

impl LogFile {
    fn open(folder: &Path) -> io::Result<LogFile> {
        fs::create_dir_all(folder)?;
        let path = folder.join("arl.log");
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        let size = file.metadata()?.len();
        Ok(LogFile { path, file, size })
    }

    /// Appends a line; a full file becomes the first old one first.
    fn write(&mut self, line: &str) {
        const LIMIT: u64 = 1 << 20;
        let length = line.len() as u64 + 1;
        // If the files cannot be moved, the log grows instead: there is nobody to tell.
        if self.size > 0 && self.size + length > LIMIT {
            let _ = self.rotate();
        }
        if writeln!(self.file, "{line}").is_ok() {
            self.size += length;
        }
    }

    fn rotate(&mut self) -> io::Result<()> {
        const OLD: u32 = 3;
        let old = |number: u32| self.path.with_extension(format!("log.{number}"));
        for number in (1..OLD).rev() {
            if old(number).exists() {
                fs::rename(old(number), old(number + 1))?;
            }
        }
        fs::rename(&self.path, old(1))?;
        self.file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        self.size = 0;
        Ok(())
    }
}

/// `2026-12-16 09:55:01.123`, in UTC.
fn utc(time: SystemTime) -> String {
    let since = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    let (days, seconds) = (since.as_secs() / 86_400, since.as_secs() % 86_400);
    // Howard Hinnant's civil_from_days, for days after 1970.
    let shifted = days + 719_468;
    let (era, day_of_era) = (shifted / 146_097, shifted % 146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = if month_from_march < 10 {
        month_from_march + 3
    } else {
        month_from_march - 9
    };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}.{:03}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60,
        since.subsec_millis()
    )
}

/// The text with the query strings of its web addresses cut off: they may hold keys and what the user searched.
fn without_queries(text: &str) -> Cow<'_, str> {
    if !text.contains("://") {
        return Cow::Borrowed(text);
    }
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("://") {
        let (before, address) = rest.split_at(at);
        let end = address
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>'))
            .unwrap_or(address.len());
        let query = address[..end].find('?').unwrap_or(end);
        result.push_str(before);
        result.push_str(&address[..query]);
        rest = &address[end..];
    }
    result.push_str(rest);
    Cow::Owned(result)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn record(logger: &Logger, level: Level, target: &str, message: &str) {
        logger.log(
            &Record::builder()
                .args(format_args!("{message}"))
                .level(level)
                .target(target)
                .build(),
        );
    }

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("arl-app-{name}-{}", process::id()));
        let _ = fs::remove_dir_all(&folder);
        folder
    }

    #[test]
    fn the_last_lines_are_kept() {
        let logger = Logger::new(false);
        for number in 0..Logger::KEPT + 10 {
            record(&logger, Level::Info, "arl_core", &format!("line {number}"));
        }
        let lines = logger.lines();
        assert_eq!(lines.len(), Logger::KEPT);
        assert!(lines[0].ends_with("arl_core: line 10"));
        assert!(lines[0].contains(" INFO "));
    }

    #[test]
    fn details_only_with_verbose_and_only_ours() {
        let quiet = Logger::new(false);
        let verbose = Logger::new(true);
        for logger in [&quiet, &verbose] {
            record(logger, Level::Warn, "rustls::client", "a warning");
            record(logger, Level::Debug, "arl_net::cached", "a detail");
            record(logger, Level::Debug, "rustls::client", "a library detail");
            record(logger, Level::Trace, "arl_net::cached", "a trace");
        }
        assert_eq!(quiet.lines().len(), 1);
        let lines = verbose.lines();
        assert_eq!(lines.len(), 2);
        assert!(lines[1].ends_with("a detail"));
    }

    #[test]
    fn web_addresses_lose_their_queries() {
        assert_eq!(
            without_queries("GET https://api.example.org/v1/games?key=secret&q=lotus failed: 404"),
            "GET https://api.example.org/v1/games failed: 404"
        );
        assert_eq!(
            without_queries("\"http://a.org/x?y\" and https://b.org/c?d=1\tthen https://c.org"),
            "\"http://a.org/x\" and https://b.org/c\tthen https://c.org"
        );
        assert_eq!(without_queries("why? because"), "why? because");
    }

    #[test]
    fn times_are_utc() {
        let at = |seconds: u64| utc(UNIX_EPOCH + Duration::from_secs(seconds));
        assert_eq!(at(0), "1970-01-01 00:00:00.000");
        assert_eq!(at(1_767_225_600), "2026-01-01 00:00:00.000");
        assert_eq!(at(1_709_164_800 + 86_399), "2024-02-29 23:59:59.000");
        assert_eq!(at(4_107_542_400), "2100-03-01 00:00:00.000");
    }

    #[test]
    fn lines_before_the_folder_reach_the_file() {
        let folder = folder("log-early");
        let logger = Logger::new(false);
        record(&logger, Level::Info, "arl_app", "starting");
        logger.set_folder(&folder);
        record(&logger, Level::Info, "arl_app", "started");
        logger.flush();
        let text = fs::read_to_string(folder.join("arl.log")).unwrap();
        assert_eq!(text.lines().count(), 2);
        assert!(text.contains("starting") && text.contains("started"));
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_full_file_moves_to_the_old_ones() {
        let folder = folder("log-rotate");
        let logger = Logger::new(false);
        logger.set_folder(&folder);
        let long = "x".repeat(1000);
        // A little over four files.
        for number in 0..4300 {
            record(&logger, Level::Info, "arl_app", &format!("{number} {long}"));
        }
        logger.flush();
        let mut names: Vec<String> = fs::read_dir(&folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, ["arl.log", "arl.log.1", "arl.log.2", "arl.log.3"]);
        for name in &names {
            let size = fs::metadata(folder.join(name)).unwrap().len();
            assert!(size <= 1 << 20, "{name}: {size}");
        }
        let newest = fs::read_to_string(folder.join("arl.log")).unwrap();
        assert!(newest.trim_end().ends_with(&format!("4299 {long}")));
        let older = fs::read_to_string(folder.join("arl.log.1")).unwrap();
        let first = |text: &str| {
            text.lines()
                .next()
                .unwrap()
                .split_whitespace()
                .nth(4)
                .map(str::to_owned)
        };
        let (newer_first, older_first) = (first(&newest), first(&older));
        assert!(
            newer_first.unwrap().parse::<u32>().unwrap() > older_first.unwrap().parse().unwrap()
        );
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_worker_panic_is_logged_and_the_process_goes_on() {
        let logger: &'static Logger = Box::leak(Box::new(Logger::new(false)));
        logger.catch_panics();
        let worker = thread::Builder::new()
            .name("lane-cpu".into())
            .spawn(|| panic!("a damaged archive"))
            .unwrap();
        let ended = worker.join();
        // Back to the default hook before anything here may panic.
        let _ = panic::take_hook();
        assert!(ended.is_err());
        let lines = logger.lines();
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains("lane-cpu") && lines[0].contains("a damaged archive"));
        assert!(lines[0].contains("ERROR panic:"));
    }
}
