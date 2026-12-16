//! Aminet: the daily `INDEX` of all packages and a readme per package (task T46).

use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use arl_model::{
    CatalogEntry, Format, HardDriveUse, Kind, Link, MachineProfile, MetadataRecord, OnlineKey,
    Players, ProviderId, RemoteFile, SettingKey, SettingValue, Text, Timestamp,
};
use arl_net::{Clock, HttpError, Proceed, Request, RetryAfter, SystemClock, WorkContext};

use crate::{Catalog, ListState, OnlineSource, SourceError};

const KEY: &str = "aminet";
const SITE: &str = "https://aminet.net";
/// The official mirrors that serve files themselves (https://wiki.aminet.net/Mirrors, Dec 2026):
/// de.aminet.net by its server's name, which has HTTPS, and au.aminet.net, which has only HTTP; the
/// others forward to aminet.net. Their paths are those of aminet.net.
const MIRRORS: [&str; 2] = ["https://ftp.fau.de/aminet", "http://au.aminet.net"];
const LICENCE: &str =
    "Free download from Aminet for your own use; not necessarily freely distributable";
const DAY: i64 = 86_400;
/// Packages whose readme names only other systems, one path per line, in the cache folder.
const OTHER_SYSTEMS: &str = "aminet/other-systems.txt";

/// The client of aminet.net (Adapter): the playable packages of `game/`.
///
/// The list comes from the `INDEX` of all packages, fetched at most once a day; the readme of a
/// package is read only when the entry is opened or downloaded. Most packages are archives of
/// Workbench programs, not bootable disks; their entries carry the hint
/// `HardDriveUse::Installable`. When aminet.net cuts an answer off or gives none, the mirrors are
/// asked.
pub struct Aminet {
    clock: Arc<dyn Clock>,
    /// The mirror that answered last when aminet.net did not; it is asked first next time.
    mirror: Mutex<Option<&'static str>>,
}

impl Aminet {
    pub fn new(clock: Arc<dyn Clock>) -> Aminet {
        Aminet {
            clock,
            mirror: Mutex::new(None),
        }
    }

    /// Sends a request for a path to aminet.net, then to each mirror while the hosts fail; the
    /// error is aminet.net's. In Dec 2026 aminet.net cut answers off after about 4 to 5.5 MB per
    /// client within minutes, so its 7.3 MB INDEX did not come whole.
    fn ask<T>(
        &self,
        path: &str,
        send: impl Fn(&Request) -> Result<T, HttpError>,
    ) -> Result<T, HttpError> {
        let mirror = *self.mirror.lock().unwrap_or_else(PoisonError::into_inner);
        let others = MIRRORS.into_iter().filter(|other| Some(*other) != mirror);
        let mut failure = None;
        for host in [SITE].into_iter().chain(mirror).chain(others) {
            let error = match send(&Request::new(format!("{host}/{path}"))) {
                Ok(answer) => {
                    if host != SITE {
                        *self.mirror.lock().unwrap_or_else(PoisonError::into_inner) = Some(host);
                    }
                    return Ok(answer);
                }
                Err(error) => error,
            };
            match &error {
                // The job stopped, or the file could not be written: no host helps.
                HttpError::Stopped | HttpError::Io(_) => return Err(error),
                // Cut off, or no answer after asking again.
                HttpError::Incomplete
                | HttpError::Timeout
                | HttpError::Busy { .. }
                | HttpError::HostSuspended
                | HttpError::Status(500..) => {}
                // aminet.net says the file is gone or there is no network; a mirror may lack a
                // file or be down.
                _ if failure.is_none() => return Err(error),
                _ => {}
            }
            log::info!("{host}/{path}: {error}; asking a mirror");
            failure.get_or_insert(error);
        }
        Err(failure.expect("aminet.net was asked"))
    }

    /// The path of a file of aminet.net, which the mirrors share.
    fn path(file: &RemoteFile) -> Option<&str> {
        file.address.strip_prefix(SITE)?.strip_prefix('/')
    }

    /// The readme of an entry. `Gone` when there is none; `NotForThisMachine` when it names only
    /// systems other than the classic Amiga, and the package is noted and left out of later lists.
    fn readme(&self, entry: &CatalogEntry, ctx: &dyn WorkContext) -> Result<Readme, SourceError> {
        let (dir, name) = entry.entry.rsplit_once('/').unwrap_or(("", &entry.entry));
        let path = format!("{dir}/{}.readme", FileName(name).stem());
        let response = self
            .ask(&path, |request| ctx.http().get(request))
            .map_err(Aminet::failure)?;
        let address = format!("{SITE}/{path}");
        let readme = Readme::parse(address, &decode(&response.body));
        if readme.runs_on_classic() {
            return Ok(readme);
        }
        let file = ctx.cache_folder().join(OTHER_SYSTEMS);
        let noted = file
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| OpenOptions::new().create(true).append(true).open(&file))
            .and_then(|mut out| writeln!(out, "{}", entry.entry));
        if let Err(error) = noted {
            log::warn!("cannot note {} in {}: {error}", entry.entry, file.display());
        }
        Err(SourceError::NotForThisMachine)
    }

    /// A failed request; a missing file means the package is gone.
    fn failure(error: HttpError) -> SourceError {
        match error {
            HttpError::Status(404 | 410) => SourceError::Gone,
            error => SourceError::Http(error),
        }
    }
}

impl Default for Aminet {
    fn default() -> Aminet {
        Aminet::new(Arc::new(SystemClock::new()))
    }
}

impl OnlineSource for Aminet {
    fn key(&self) -> OnlineKey {
        OnlineKey(KEY.into())
    }

    fn name(&self) -> &str {
        "Aminet"
    }

    fn licence(&self) -> &str {
        LICENCE
    }

    fn refresh_after(&self) -> Duration {
        Duration::from_secs(7 * DAY as u64)
    }

    /// The whole list from a new `INDEX`; no changes while the last one is younger than a day or
    /// the server still has the same.
    fn list(
        &self,
        previous: Option<&ListState>,
        ctx: &dyn WorkContext,
    ) -> Result<Catalog, SourceError> {
        let now = self.clock.now();
        // The INDEX is made once a day, and it is 7 MB.
        if let Some(previous) = previous
            && now - previous.fetched.0 < DAY
        {
            return Ok(Catalog {
                entries: Vec::new(),
                complete: false,
                state: previous.clone(),
            });
        }
        // A plain request: `Cached` makes it conditional and serves the kept body on 304.
        let response = self.ask("INDEX", |request| ctx.http().get(request))?;
        let state = ListState {
            fetched: Timestamp(now),
            marker: response
                .header("ETag")
                .or(response.header("Last-Modified"))
                .map(str::to_string),
        };
        if state.marker.is_some()
            && previous.is_some_and(|previous| previous.marker == state.marker)
        {
            return Ok(Catalog {
                entries: Vec::new(),
                complete: false,
                state,
            });
        }
        let body = &response.body;
        // An error page must not empty the list.
        if !String::from_utf8_lossy(&body[..body.len().min(100)]).contains("| Aminet index") {
            return Err(SourceError::Format("not an Aminet index".into()));
        }
        // Ages count back from the day the INDEX was made; `Last-Modified` is an HTTP date, the
        // form `RetryAfter` reads.
        let made = match response.header("Last-Modified").and_then(RetryAfter::parse) {
            Some(RetryAfter::At(time)) => time,
            _ => now,
        };
        let day = made - made.rem_euclid(DAY);
        let noted = fs::read_to_string(ctx.cache_folder().join(OTHER_SYSTEMS)).unwrap_or_default();
        let others: HashSet<&str> = noted.lines().collect();
        let mut entries = Vec::new();
        for (index, line) in body.split(|&byte| byte == b'\n').enumerate() {
            // About 86,000 lines: a cancelled job stops between chunks.
            if index % 1000 == 0 {
                ctx.checkpoint()?;
            }
            let line = decode(line);
            if let Some(package) = Package::parse(&line)
                && package.is_playable()
            {
                let entry = package.entry(day, Timestamp(now));
                if !others.contains(entry.entry.as_str()) {
                    entries.push(entry);
                }
            }
        }
        Ok(Catalog {
            entries,
            complete: true,
            state,
        })
    }

    /// Author and description from the readme.
    fn details(
        &self,
        entry: &CatalogEntry,
        ctx: &dyn WorkContext,
    ) -> Result<Option<MetadataRecord>, SourceError> {
        let readme = self.readme(entry, ctx)?;
        let mut record = MetadataRecord::new(ProviderId(KEY.into()), Timestamp(self.clock.now()));
        record.developer = readme.author();
        if !readme.body.is_empty() {
            record.descriptions.push(Text {
                language: None,
                text: readme.body,
                licence: None,
                address: Some(readme.address),
            });
        }
        Ok(Some(record))
    }

    /// The package with its exact size, after a look at the readme when the name does not show
    /// that it is for the classic Amiga.
    fn files(
        &self,
        entry: &CatalogEntry,
        ctx: &dyn WorkContext,
    ) -> Result<Vec<RemoteFile>, SourceError> {
        let Some(file) = entry.files.first() else {
            return Ok(Vec::new());
        };
        if FileName(&file.name).system() != System::Classic {
            self.readme(entry, ctx)?;
        }
        // The INDEX rounds sizes; the first byte of the file comes with the exact size.
        let first = |request: &Request| {
            let mut request = request.clone();
            request.range = Some((0, 0));
            ctx.http().get(&request)
        };
        let response = match Aminet::path(file) {
            Some(path) => self.ask(path, first),
            None => first(&Request::new(file.address.clone())),
        }
        .map_err(Aminet::failure)?;
        let size = match response.status {
            206 => response
                .header("Content-Range")
                .and_then(|range| range.rsplit_once('/')?.1.trim().parse().ok()),
            // A server that ignores the range sends the whole file.
            _ => Some(response.body.len() as u64),
        };
        Ok(vec![RemoteFile {
            size,
            ..file.clone()
        }])
    }

    /// From aminet.net, else from a mirror.
    fn download(
        &self,
        file: &RemoteFile,
        into: &Path,
        progress: &dyn Fn(u64, Option<u64>) -> Proceed,
        ctx: &dyn WorkContext,
    ) -> Result<u64, HttpError> {
        let send = |request: &Request| ctx.http().download(request, into, progress);
        match Aminet::path(file) {
            Some(path) => self.ask(path, send),
            None => send(&Request::new(file.address.clone())),
        }
    }
}

/// One line of the `INDEX`: `FatalM2.lha  game/shoot 482K 999 Shoot 'em up style game`.
struct Package<'a> {
    name: FileName<'a>,
    /// `game/shoot`
    dir: &'a str,
    /// Rounded to kilobytes or megabytes.
    size: Option<u64>,
    /// Days since the upload; 999 means that or more.
    age: u16,
    short: &'a str,
}

impl<'a> Package<'a> {
    /// The fields of a line; `None` for header lines and damaged lines.
    fn parse(line: &'a str) -> Option<Package<'a>> {
        let mut rest = line;
        let mut word = || {
            let text = rest.trim_start();
            let (word, tail) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
            rest = tail;
            word
        };
        let (name, dir, size, age) = (word(), word(), word(), word());
        let size = [('K', 1u64 << 10), ('M', 1 << 20), ('G', 1 << 30)]
            .into_iter()
            .find_map(|(unit, factor)| {
                let number: f64 = size.strip_suffix(unit)?.parse().ok()?;
                (0.0..1e6)
                    .contains(&number)
                    .then_some((number * factor as f64) as u64)
            });
        Some(Package {
            name: FileName(name),
            dir,
            size,
            age: age.parse().ok()?,
            short: rest.trim(),
        })
    }

    /// A package of a game directory with something to play: no add-on data, hints, patches or
    /// editors, no sources or manuals, nothing for other systems.
    fn is_playable(&self) -> bool {
        const PLAYABLE: [&str; 14] = [
            "2play", "actio", "board", "demo", "gag", "jump", "misc", "race", "role", "shoot",
            "strat", "text", "think", "wb",
        ];
        // Packages that bundle commercial game data without a verified permission.
        const BLOCKED: [(&str, &str); 1] = [("game/shoot", "AB3D2_TKG.lha")];
        self.dir
            .strip_prefix("game/")
            .is_some_and(|dir| PLAYABLE.contains(&dir))
            && self.name.is_package()
            && self.name.system() != System::Other
            && !BLOCKED.contains(&(self.dir, self.name.0))
    }

    /// What the package is, as its description says: game directories also hold movies, music,
    /// pictures and tools for games, and game/gag holds jokes rather than games.
    fn kind(&self) -> Kind {
        const NOT_PLAYABLE: [&str; 6] = [
            "non playable",
            "non-playable",
            "not playable",
            "movie",
            "slideshow",
            "slide show",
        ];
        const GAMES: [&str; 8] = [
            "game", "games", "spiel", "clone", "player", "players", "jump", "playable",
        ];
        const SHOWS: [&str; 7] = [
            "music",
            "tunes",
            "soundtrack",
            "pictures",
            "picture",
            "animation",
            "anim",
        ];
        const TOOLS: [&str; 15] = [
            "editor",
            "leveleditor",
            "tool",
            "tools",
            "utility",
            "cheat",
            "trainer",
            "solver",
            "creator",
            "generator",
            "viewer",
            "font",
            "fonts",
            "icon",
            "screensaver",
        ];
        let short = self.short.to_lowercase();
        if NOT_PLAYABLE.iter().any(|text| short.contains(text)) {
            return Kind::Demo;
        }
        let words: Vec<&str> = short
            .split(|c: char| !c.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .collect();
        let says = |list: &[&str]| words.iter().any(|word| list.contains(word));
        if says(&GAMES) {
            Kind::Game
        } else if says(&SHOWS) {
            Kind::Demo
        } else if says(&TOOLS) || self.dir == "game/gag" {
            Kind::Application
        } else {
            Kind::Game
        }
    }

    /// The catalog entry; `day` is the start of the day the INDEX was made.
    fn entry(&self, day: i64, now: Timestamp) -> CatalogEntry {
        let path = format!("{}/{}", self.dir, self.name.0);
        let format = self.name.format();
        let kind = self.kind();
        let mut record = MetadataRecord::new(ProviderId(KEY.into()), now);
        record.title = Some(self.name.title());
        record.kind = Some(kind);
        if !self.short.is_empty() {
            record.descriptions.push(Text {
                language: None,
                text: self.short.to_string(),
                licence: None,
                address: None,
            });
        }
        // Labels the genre mapper knows; the other directories say nothing about the genre. The
        // short description may name it: "Tetris clone" (a hint of the genre mapper).
        let label = match self.dir {
            "game/actio" => Some("Action"),
            "game/board" => Some("Tabletop game"),
            "game/jump" => Some("Platform"),
            "game/race" => Some("Racing"),
            "game/role" => Some("RPG"),
            "game/shoot" => Some("Shooter"),
            "game/strat" => Some("Strategy"),
            "game/text" => Some("Text Adventure"),
            "game/think" => Some("Thinking game"),
            _ => None,
        };
        record.genre_labels.extend(label.map(String::from));
        if !self.short.is_empty() {
            record.genre_labels.push(format!("about:{}", self.short));
        }
        if self.dir == "game/2play" {
            record.players = Some(Players::TwoTogether);
        }
        record.links.push(Link {
            name: "Aminet".into(),
            address: format!("{SITE}/package/{}/{}", self.dir, self.name.stem()),
        });
        if format.is_none() {
            record.settings.push((
                SettingKey::HardDriveUse,
                SettingValue::HardDriveUse(HardDriveUse::Installable),
            ));
        }
        let says = |word: &str| {
            self.name.has_token(&[word])
                || self
                    .short
                    .split(|c: char| !c.is_ascii_alphanumeric())
                    .any(|text| text.eq_ignore_ascii_case(word))
        };
        let machine = match format {
            Some(Format::Cd) if says("cd32") => Some(MachineProfile::Cd32),
            _ if says("aga") => Some(MachineProfile::A1200),
            _ => None,
        };
        CatalogEntry {
            source: OnlineKey(KEY.into()),
            files: vec![RemoteFile {
                address: format!("{SITE}/{path}"),
                name: self.name.0.to_string(),
                size: self.size,
                md5: None,
                format,
            }],
            entry: path,
            kind,
            record,
            machine,
            licence: LICENCE.into(),
            updated: (self.age < 999).then(|| Timestamp(day - i64::from(self.age) * DAY)),
        }
    }
}

/// A package's file name, such as `MVT_Chess_AGA-2.adf`; it often tells format and system.
#[derive(Clone, Copy)]
struct FileName<'a>(&'a str);

impl<'a> FileName<'a> {
    /// The name without its last extension; readme and package page are named after it.
    fn stem(self) -> &'a str {
        self.0.rsplit_once('.').map_or(self.0, |(stem, _)| stem)
    }

    /// Whether a word of the name (split at `_`, `-`, `.`) is one of `words`, ignoring case.
    fn has_token(self, words: &[&str]) -> bool {
        self.stem()
            .split(['_', '-', '.', ' '])
            .any(|token| words.iter().any(|word| token.eq_ignore_ascii_case(word)))
    }

    /// Floppy or CD images, also packed (`.adf`, `.dms`, `.iso.zip`); `None` for other archives.
    fn format(self) -> Option<Format> {
        let (stem, last) = self.0.rsplit_once('.')?;
        let inner = stem.rsplit_once('.').map_or("", |(_, inner)| inner);
        let is = |kinds: &[&str]| {
            kinds
                .iter()
                .any(|kind| last.eq_ignore_ascii_case(kind) || inner.eq_ignore_ascii_case(kind))
        };
        if is(&["adf", "adz", "dms"]) {
            Some(Format::Floppy)
        } else if is(&["iso"]) {
            Some(Format::Cd)
        } else {
            None
        }
    }

    /// What the name says about the system; most ports for other systems carry it in the name.
    fn system(self) -> System {
        const CLASSIC: [&str; 9] = [
            "68k", "m68k", "020", "030", "040", "060", "ocs", "ecs", "aga",
        ];
        const OTHER: [&str; 14] = [
            "os4", "aos4", "amigaos4", "aros", "arosx86", "mos", "morphos", "ppc", "wos", "warpos",
            "warpup", "i386", "x86", "amd64",
        ];
        if self.format().is_some() || self.has_token(&CLASSIC) {
            System::Classic
        } else if self.has_token(&OTHER) {
            System::Other
        } else {
            System::Unknown
        }
    }

    /// An archive, program or image, and not only sources or a manual.
    fn is_package(self) -> bool {
        const EXTENSIONS: [&str; 15] = [
            "lha", "lzh", "lzx", "zip", "adf", "adz", "dms", "iso", "exe", "run", "tgz", "gz",
            "bz2", "xz", "7z",
        ];
        const NOT_GAMES: [&str; 7] = ["src", "source", "sources", "doc", "docs", "manual", "guide"];
        self.0.rsplit_once('.').is_some_and(|(_, extension)| {
            EXTENSIONS
                .iter()
                .any(|known| extension.eq_ignore_ascii_case(known))
        }) && !self.has_token(&NOT_GAMES)
    }

    /// The name without archive extensions, underscores as spaces: `MVT Chess AGA-2`.
    fn title(self) -> String {
        let stem = self.stem();
        let title = match stem.rsplit_once('.') {
            Some((title, inner))
                if inner.eq_ignore_ascii_case("iso") || inner.eq_ignore_ascii_case("tar") =>
            {
                title
            }
            _ => stem,
        };
        title.replace('_', " ")
    }
}

/// What a package name says about the system it runs on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum System {
    /// A 68k Amiga, as Amiberry emulates it.
    Classic,
    /// AmigaOS 4, MorphOS, AROS, PowerPC boards.
    Other,
    Unknown,
}

/// A package's readme: `Name: value` headers, then free text.
struct Readme {
    address: String,
    headers: Vec<(String, String)>,
    body: String,
}

impl Readme {
    fn parse(address: String, text: &str) -> Readme {
        let mut headers: Vec<(String, String)> = Vec::new();
        let mut used = 0;
        for line in text.lines() {
            if let Some((name, value)) = line.split_once(':')
                && !name.is_empty()
                && name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
            {
                headers.push((name.to_string(), value.trim().to_string()));
            } else if line.starts_with([' ', '\t'])
                && !line.trim().is_empty()
                && let Some((_, value)) = headers.last_mut()
            {
                // A long value goes on in indented lines.
                value.push(' ');
                value.push_str(line.trim());
            } else {
                break;
            }
            // `decode` left only `\n` as line ends.
            used += line.len() + 1;
        }
        let body = text.get(used..).unwrap_or_default();
        Readme {
            address,
            headers,
            body: body.trim_start_matches('\n').trim_end().to_string(),
        }
    }

    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    /// Whether `Architecture` names the classic Amiga (`m68k-amigaos >= 3.0; ppc-morphos`, or
    /// `generic`); older readmes have no such header.
    fn runs_on_classic(&self) -> bool {
        let Some(value) = self.header("Architecture") else {
            return true;
        };
        let mut systems = value
            .split([';', ','])
            .map(|system| system.trim().to_ascii_lowercase())
            .filter(|system| !system.is_empty())
            .peekable();
        systems.peek().is_none()
            || systems
                .any(|system| system.starts_with("m68k-amigaos") || system.starts_with("generic"))
    }

    /// The author without mail addresses: `rb@bigfoot.com (Robin Burrows)` gives `Robin Burrows`.
    fn author(&self) -> Option<String> {
        let (mut outside, mut inside) = (String::new(), String::new());
        let (mut depth, mut angle) = (0u32, false);
        for c in self.header("Author")?.chars() {
            match c {
                '(' => depth += 1,
                ')' => depth = depth.saturating_sub(1),
                '<' => angle = true,
                '>' => angle = false,
                _ if angle => {}
                _ if depth > 0 => inside.push(c),
                _ => outside.push(c),
            }
        }
        let words = |text: &str| {
            text.split_whitespace()
                .filter(|word| !word.contains('@'))
                .collect::<Vec<_>>()
                .join(" ")
                .replace(" ,", ",")
        };
        [words(&outside), words(&inside)]
            .into_iter()
            .find(|name| !name.is_empty())
    }
}

/// Text of an Aminet file: UTF-8, else ISO-8859-1 as in older files; without control characters
/// other than line breaks and tabs.
fn decode(bytes: &[u8]) -> String {
    let keep = |c: &char| !c.is_control() || *c == '\n' || *c == '\t';
    match std::str::from_utf8(bytes) {
        Ok(text) => text.chars().filter(keep).collect(),
        Err(_) => bytes
            .iter()
            .map(|&byte| char::from(byte))
            .filter(keep)
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::path::{Path, PathBuf};

    use arl_net::{Cached, Cancelled, FakeClock, Http, ReplayHttp, Response, UreqHttp};

    use super::*;

    /// Wed, 16 Dec 2026 09:55:09 GMT, when the sample INDEX was recorded.
    const NOW: i64 = 1_797_414_909;
    /// The start of that day.
    const DAY_16: i64 = 1_797_379_200;

    /// A job's context over recorded answers, with its own cache folder; cancels at a checkpoint.
    struct Work {
        http: Box<dyn Http>,
        folder: PathBuf,
        cancel_at: Option<u32>,
        checkpoints: Cell<u32>,
    }

    impl Work {
        /// The answers of a folder below `tests/fixtures/http/aminet`; `cached` puts `Cached` in
        /// front, as the app does.
        fn new(answers: &str, cached: bool) -> Work {
            let replay = ReplayHttp::new(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("tests/fixtures/http/aminet")
                    .join(answers),
            );
            let folder = Work::folder();
            let http: Box<dyn Http> = if cached {
                Box::new(Cached::new(replay, folder.join("http")))
            } else {
                Box::new(replay)
            };
            Work {
                http,
                folder,
                cancel_at: None,
                checkpoints: Cell::new(0),
            }
        }

        /// A server that answers `body` for the INDEX.
        fn index(body: &[u8]) -> Work {
            let folder = Work::folder();
            let replay = folder.join("replay");
            fs::create_dir_all(&replay).unwrap();
            fs::write(
                replay.join("answers.txt"),
                "https://aminet.net/INDEX INDEX\n",
            )
            .unwrap();
            fs::write(replay.join("INDEX"), body).unwrap();
            Work {
                http: Box::new(ReplayHttp::new(replay)),
                folder,
                cancel_at: None,
                checkpoints: Cell::new(0),
            }
        }

        /// An empty folder of this test's own.
        fn folder() -> PathBuf {
            let folder = std::env::temp_dir().join(format!(
                "arl-aminet-{}-{:?}",
                std::process::id(),
                std::thread::current().id()
            ));
            let _ = fs::remove_dir_all(&folder);
            fs::create_dir_all(&folder).unwrap();
            folder
        }
    }

    impl Drop for Work {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.folder);
        }
    }

    impl WorkContext for Work {
        fn http(&self) -> &dyn Http {
            self.http.as_ref()
        }

        fn checkpoint(&self) -> Result<(), Cancelled> {
            self.checkpoints.set(self.checkpoints.get() + 1);
            match self.cancel_at {
                Some(at) if self.checkpoints.get() >= at => Err(Cancelled),
                _ => Ok(()),
            }
        }

        fn cache_folder(&self) -> &Path {
            &self.folder
        }
    }

    fn aminet() -> (Aminet, Arc<FakeClock>) {
        let clock = Arc::new(FakeClock::new(NOW));
        (Aminet::new(clock.clone()), clock)
    }

    fn ids(catalog: &Catalog) -> Vec<&str> {
        catalog
            .entries
            .iter()
            .map(|entry| entry.entry.as_str())
            .collect()
    }

    fn entry<'a>(catalog: &'a Catalog, id: &str) -> &'a CatalogEntry {
        catalog
            .entries
            .iter()
            .find(|entry| entry.entry == id)
            .unwrap_or_else(|| panic!("{id} is not in the list"))
    }

    #[test]
    fn index_lines_give_packages() {
        let package = Package::parse(
            "FatalM2.lha                    game/shoot 482K 999 Shoot 'em up style game (full)",
        )
        .unwrap();
        assert_eq!(package.name.0, "FatalM2.lha");
        assert_eq!(package.dir, "game/shoot");
        assert_eq!(package.size, Some(482 * 1024));
        assert_eq!(package.age, 999);
        assert_eq!(package.short, "Shoot 'em up style game (full)");

        let package = Package::parse("ASB_os4.lha  game/2play 1.4M   3").unwrap();
        assert_eq!(package.size, Some(1_468_006));
        assert_eq!(package.age, 3);
        assert_eq!(package.short, "");
        assert_eq!(
            Package::parse("x.lha game/race ?K 5 text").unwrap().size,
            None
        );

        for line in [
            "",
            "|",
            "| Aminet index, created on 16-Dec-2026",
            "x.lha game/race 3K",
            "x.lha game/race 3K old text",
        ] {
            assert!(Package::parse(line).is_none(), "{line}");
        }
    }

    #[test]
    fn packages_that_are_no_games_are_demos_or_applications() {
        let kind = |line: &str| Package::parse(line).unwrap().kind();
        for (line, expected) in [
            (
                "FatalM2.lha game/shoot 482K 999 Shoot 'em up style game",
                Kind::Game,
            ),
            (
                "Aquaria.lha game/actio 3.3M 476 Aquaria, underwater game",
                Kind::Game,
            ),
            (
                "Brian.dms game/demo 384K 999 GREAT AGA platform game demo",
                Kind::Game,
            ),
            (
                "Wonderland.lha game/jump 124K 999 Jump'n'run + editor",
                Kind::Game,
            ),
            (
                "CNGP.lha game/gag 22K 999 Stupid number guessing game.",
                Kind::Game,
            ),
            (
                "Fnurr.lha game/actio 9K 999 Guide a Hot Dog to safety.",
                Kind::Game,
            ),
            (
                "ring1.lha game/demo 591K 999 Non playable demo of Dungeonmaster style",
                Kind::Demo,
            ),
            (
                "EDoom_15.lha game/demo 2.6M 999 EvilsDoom Movie Part 15 of 18",
                Kind::Demo,
            ),
            (
                "Hook.lha game/demo 116K 999 Slide show of pictures from game 'Hook'",
                Kind::Demo,
            ),
            (
                "mbmus.lha game/misc 202K 999 Extra music for Megaball",
                Kind::Demo,
            ),
            (
                "Diamond.lha game/misc 340K 999 Tools for Diamond Caves V1.7",
                Kind::Application,
            ),
            (
                "Cheat.lha game/gag 9K 999 The BEST cheat finder ever",
                Kind::Application,
            ),
            (
                "HAMCu.lha game/gag 10K 999 Neat screen hack using copper list.",
                Kind::Application,
            ),
        ] {
            assert_eq!(kind(line), expected, "{line}");
        }
    }

    #[test]
    fn text_is_utf8_or_latin1_without_control_characters() {
        assert_eq!(decode(b"Mort\xe1l Szombat"), "Mortál Szombat");
        assert_eq!(decode("Mortál".as_bytes()), "Mortál");
        assert_eq!(decode(b"a\x1b[1mb\r\n\tc"), "a[1mb\n\tc");
    }

    #[test]
    fn names_tell_format_system_and_title() {
        let name = FileName("MVT_Chess_AGA-2.adf");
        assert_eq!(name.format(), Some(Format::Floppy));
        assert_eq!(name.system(), System::Classic);
        assert_eq!(name.title(), "MVT Chess AGA-2");

        let name = FileName("Fynn_Thorin_CD32.iso.zip");
        assert_eq!(name.format(), Some(Format::Cd));
        assert_eq!(name.stem(), "Fynn_Thorin_CD32.iso");
        assert_eq!(name.title(), "Fynn Thorin CD32");

        let name = FileName("FatalM2.lha");
        assert_eq!(name.format(), None);
        assert_eq!(name.system(), System::Unknown);
        assert_eq!(name.title(), "FatalM2");

        for other in [
            "ASB_os4.lha",
            "GunFight_AROSx86.lha",
            "bombic.i386-aros.zip",
            "Aquaria_ppc-morphos.lha",
            "CodeWar-MOS.lha",
            "tinytetris13.i386-aros.tar.gz",
        ] {
            assert_eq!(FileName(other).system(), System::Other, "{other}");
        }
        for classic in [
            "g17demo_68k_and_wos.lha",
            "Frotz-255R20-m68k-amiga.zip",
            "Alien3.dms",
        ] {
            assert_eq!(FileName(classic).system(), System::Classic, "{classic}");
        }
        for package in ["Highflyers.exe", "amibopin.run", "Game.LHA", "x.tar.gz"] {
            assert!(FileName(package).is_package(), "{package}");
        }
        for other in [
            "Oubliette_src.txt",
            "FirePower_src.lha",
            "Enemy-TOV_EN_DOCS.zip",
            "DM-Spells.png",
            "README",
        ] {
            assert!(!FileName(other).is_package(), "{other}");
        }
    }

    #[test]
    fn list_holds_the_playable_game_packages() {
        let (aminet, _) = aminet();
        let work = Work::new("", false);
        let catalog = aminet.list(None, &work).unwrap();
        assert!(catalog.complete);
        assert_eq!(catalog.state.fetched, Timestamp(NOW));
        assert_eq!(
            catalog.state.marker.as_deref(),
            Some("\"4b84a255c6ac062e957cfe9c6453803c\"")
        );
        let mut ids = ids(&catalog);
        ids.sort_unstable();
        // Of 41 lines: not other directories, add-on data, hints, patches, editors; not ports to
        // other systems, sources, manuals, pictures; not the blocked AB3D2_TKG.lha.
        assert_eq!(
            ids,
            [
                "game/2play/BoingPairs1.1.lha",
                "game/2play/Fynn_Thorin_CD32.iso.zip",
                "game/2play/Highflyers.exe",
                "game/2play/HuntingFrogsV1.adf",
                "game/actio/openmortal.lha",
                "game/board/GYPSY-11.lha",
                "game/board/MVT_Chess_AGA-2.adf",
                "game/demo/6thSense_1.lha",
                "game/demo/Alien3.dms",
                "game/demo/g17demo_68k_and_wos.lha",
                "game/gag/Schwurblomat.lha",
                "game/jump/FlappyBirdCD32.lha",
                "game/jump/bruce-amiga.lha",
                "game/misc/AbuSimbelTFAv12.lha",
                "game/misc/amibopin.run",
                "game/race/ManicCrossings.adf",
                "game/role/Frotz-255R20-m68k-amiga.zip",
                "game/shoot/FatalM2.lha",
                "game/shoot/UltimateGloomISO.zip",
                "game/strat/DuneDynasty_RTG.lha",
                "game/text/LaHoraRobada.lha",
                "game/think/AMICUBE.adf",
                "game/wb/Checkers-AI.lha",
            ]
        );
    }

    #[test]
    fn entries_carry_the_index_fields() {
        let (aminet, _) = aminet();
        let catalog = aminet.list(None, &Work::new("", false)).unwrap();

        let fatal = entry(&catalog, "game/shoot/FatalM2.lha");
        assert_eq!(fatal.source, OnlineKey("aminet".into()));
        assert_eq!(fatal.kind, Kind::Game);
        assert_eq!(fatal.record.title.as_deref(), Some("FatalM2"));
        assert!(fatal.record.descriptions[0].text.contains("full version"));
        assert_eq!(
            fatal.record.genre_labels,
            ["Shooter", "about:Shoot 'em up style game (full version)"],
            "the description may name the genre"
        );
        assert!(
            fatal
                .record
                .links
                .iter()
                .any(|link| link.address == "https://aminet.net/package/game/shoot/FatalM2")
        );
        assert_eq!(
            fatal.files,
            [RemoteFile {
                address: "https://aminet.net/game/shoot/FatalM2.lha".into(),
                name: "FatalM2.lha".into(),
                size: Some(482 * 1024),
                md5: None,
                format: None,
            }]
        );
        assert!(fatal.record.settings.contains(&(
            SettingKey::HardDriveUse,
            SettingValue::HardDriveUse(HardDriveUse::Installable)
        )));
        assert_eq!(fatal.machine, None);
        assert_eq!(fatal.updated, None);
        assert!(!fatal.licence.is_empty());

        let chess = entry(&catalog, "game/board/MVT_Chess_AGA-2.adf");
        assert_eq!(chess.files[0].format, Some(Format::Floppy));
        assert_eq!(chess.files[0].size, Some(901_120));
        assert!(chess.record.settings.is_empty());
        assert_eq!(chess.machine, Some(MachineProfile::A1200));
        assert_eq!(chess.updated, Some(Timestamp(DAY_16)));

        let crossings = entry(&catalog, "game/race/ManicCrossings.adf");
        assert_eq!(crossings.machine, Some(MachineProfile::A1200));
        assert_eq!(crossings.record.genre_labels[0], "Racing");

        let fynn = entry(&catalog, "game/2play/Fynn_Thorin_CD32.iso.zip");
        assert_eq!(fynn.files[0].format, Some(Format::Cd));
        assert_eq!(fynn.machine, Some(MachineProfile::Cd32));
        assert_eq!(fynn.record.players, Some(Players::TwoTogether));
        assert_eq!(fynn.updated, Some(Timestamp(DAY_16 - 240 * DAY)));

        let mortal = entry(&catalog, "game/actio/openmortal.lha");
        assert!(mortal.record.descriptions[0].text.contains("Mortál"));
        assert_eq!(mortal.files[0].size, Some(21 << 20));
    }

    #[test]
    fn index_is_fetched_at_most_once_a_day() {
        let (aminet, _) = aminet();
        // Any request would fail.
        let work = Work::new("offline", false);
        let mut previous = ListState {
            fetched: Timestamp(NOW - 3600),
            marker: Some("\"a\"".into()),
        };
        let catalog = aminet.list(Some(&previous), &work).unwrap();
        assert!(!catalog.complete);
        assert!(catalog.entries.is_empty());
        assert_eq!(catalog.state, previous);

        previous.fetched = Timestamp(NOW - DAY);
        assert_eq!(
            aminet.list(Some(&previous), &work),
            Err(SourceError::Http(HttpError::Offline))
        );
        assert_eq!(
            aminet.list(None, &work),
            Err(SourceError::Http(HttpError::Offline))
        );
    }

    #[test]
    fn an_unchanged_index_gives_no_changes() {
        let (aminet, clock) = aminet();
        let work = Work::new("", true);
        let first = aminet.list(None, &work).unwrap();
        clock.advance(Duration::from_secs(2 * DAY as u64));
        // `Cached` asks with `If-None-Match`, the server answers 304.
        let second = aminet.list(Some(&first.state), &work).unwrap();
        assert!(!second.complete);
        assert!(second.entries.is_empty());
        assert_eq!(second.state.marker, first.state.marker);
        assert_eq!(second.state.fetched, Timestamp(NOW + 2 * DAY));
    }

    #[test]
    fn vanished_packages_leave_the_list() {
        let (aminet, clock) = aminet();
        let first = aminet.list(None, &Work::new("", false)).unwrap();
        clock.advance(Duration::from_secs(DAY as u64));
        let later = aminet
            .list(Some(&first.state), &Work::new("later", false))
            .unwrap();
        assert!(later.complete);
        assert_ne!(later.state.marker, first.state.marker);
        let ids = ids(&later);
        assert!(!ids.contains(&"game/2play/Highflyers.exe"));
        assert!(ids.contains(&"game/actio/AmiHexagon.lha"));
        assert_eq!(ids.len(), first.entries.len());
        // A day later each age is a day more: the upload dates stay.
        let id = "game/board/MVT_Chess_AGA-2.adf";
        assert_eq!(entry(&later, id).updated, entry(&first, id).updated);
    }

    #[test]
    fn readme_gives_author_and_description() {
        let (aminet, _) = aminet();
        let work = Work::new("", false);
        let catalog = aminet.list(None, &work).unwrap();
        let record = aminet
            .details(entry(&catalog, "game/shoot/FatalM2.lha"), &work)
            .unwrap()
            .unwrap();
        assert_eq!(record.developer.as_deref(), Some("Robin Burrows"));
        let description = &record.descriptions[0];
        assert!(description.text.starts_with("This is the FULL version"));
        assert_eq!(
            description.address.as_deref(),
            Some("https://aminet.net/game/shoot/FatalM2.readme")
        );
    }

    #[test]
    fn packages_for_other_systems_leave_the_list_after_their_readme() {
        let (aminet, _) = aminet();
        let work = Work::new("", false);
        let first = aminet.list(None, &work).unwrap();
        let boing = entry(&first, "game/2play/BoingPairs1.1.lha");
        assert_eq!(
            aminet.details(boing, &work),
            Err(SourceError::NotForThisMachine)
        );
        assert_eq!(
            aminet.files(boing, &work),
            Err(SourceError::NotForThisMachine)
        );
        let second = aminet.list(None, &work).unwrap();
        assert!(!ids(&second).contains(&"game/2play/BoingPairs1.1.lha"));
        assert_eq!(second.entries.len(), first.entries.len() - 1);
    }

    #[test]
    fn files_have_the_exact_size() {
        let (aminet, _) = aminet();
        let work = Work::new("", false);
        let catalog = aminet.list(None, &work).unwrap();
        let fatal = entry(&catalog, "game/shoot/FatalM2.lha");
        let files = aminet.files(fatal, &work).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].size, Some(493_258));
        assert_eq!(files[0].address, fatal.files[0].address);

        // The readme is missing.
        let highflyers = entry(&catalog, "game/2play/Highflyers.exe");
        assert_eq!(aminet.files(highflyers, &work), Err(SourceError::Gone));

        // A disk image needs no readme: the only request is for the file, which is not recorded.
        let chess = entry(&catalog, "game/board/MVT_Chess_AGA-2.adf");
        match aminet.files(chess, &work) {
            Err(SourceError::Http(HttpError::Io(text))) => assert!(text.contains(".adf"), "{text}"),
            other => panic!("{other:?}"),
        }
    }

    /// A local server that answers a path with a whole answer, head and body, and notes the paths
    /// asked; other paths get 404.
    fn serve(answers: Vec<(&'static str, Vec<u8>)>) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let asked = Arc::new(Mutex::new(Vec::new()));
        let noted = asked.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(&stream);
                let mut line = String::new();
                let _ = reader.read_line(&mut line);
                let path = line.split(' ').nth(1).unwrap_or_default().to_string();
                // The head ends at an empty line.
                while reader.read_line(&mut line).is_ok_and(|count| count > 2) {}
                let answer = (answers.iter().find(|(known, _)| *known == path)).map_or(
                    &b"HTTP/1.1 404 Gone\r\nContent-Length: 0\r\n\r\n"[..],
                    |(_, answer)| answer,
                );
                noted.lock().unwrap().push(path);
                let _ = (&stream).write_all(answer);
            }
        });
        (base, asked)
    }

    /// Sends the requests for aminet.net and its mirrors to a local server, below `/<host>/`.
    struct Local {
        http: UreqHttp,
        base: String,
    }

    impl Local {
        fn local(&self, request: &Request) -> Request {
            let (_, rest) = request.address.split_once("://").unwrap();
            Request {
                address: format!("{}/{rest}", self.base),
                ..request.clone()
            }
        }
    }

    impl Http for Local {
        fn get(&self, request: &Request) -> Result<Response, HttpError> {
            self.http.get(&self.local(request))
        }

        fn download(
            &self,
            request: &Request,
            into: &Path,
            progress: &dyn Fn(u64, Option<u64>) -> Proceed,
        ) -> Result<u64, HttpError> {
            self.http.download(&self.local(request), into, progress)
        }
    }

    #[test]
    fn what_aminet_net_cuts_off_comes_from_a_mirror() {
        let (aminet, _) = aminet();
        // The recorded INDEX and its list; the work's folder goes with it.
        let recorded = Work::new("", false);
        let index = (recorded.http.get(&Request::new(format!("{SITE}/INDEX"))))
            .unwrap()
            .body;
        let expected = aminet.list(None, &recorded).unwrap();
        drop(recorded);
        let game: Vec<u8> = (0..200_000u32).map(|at| at as u8).collect();
        // The whole answer, of which the server sends `sent` bytes of the body before it hangs up.
        let answer = |body: &[u8], sent: usize| {
            let head = "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: ";
            let mut answer = format!("{head}{}\r\n\r\n", body.len()).into_bytes();
            answer.extend_from_slice(&body[..sent]);
            answer
        };
        let (base, asked) = serve(vec![
            ("/aminet.net/INDEX", answer(&index, index.len() / 2)),
            ("/ftp.fau.de/aminet/INDEX", answer(&index, index.len())),
            ("/aminet.net/game/shoot/FatalM2.lha", answer(&game, 1000)),
            (
                "/ftp.fau.de/aminet/game/shoot/FatalM2.lha",
                answer(&game, game.len()),
            ),
            (
                "/au.aminet.net/game/shoot/FatalM2.lha",
                answer(&game, game.len()),
            ),
        ]);
        let http = UreqHttp::new(Arc::new(FakeClock::new(NOW)));
        let work = Work {
            http: Box::new(Local { http, base }),
            folder: Work::folder(),
            cancel_at: None,
            checkpoints: Cell::new(0),
        };
        let catalog = aminet.list(None, &work).unwrap();
        assert!(catalog.complete);
        assert_eq!(ids(&catalog), ids(&expected));

        let file = &entry(&catalog, "game/shoot/FatalM2.lha").files[0];
        let into = work.folder.join("FatalM2.lha");
        let size = aminet.download(file, &into, &|_, _| Proceed::Continue, &work);
        assert_eq!(size, Ok(game.len() as u64));
        assert!(fs::read(&into).unwrap() == game);
        let asked = asked.lock().unwrap().clone();
        let count = |path: &str| asked.iter().filter(|asked| *asked == path).count();
        // aminet.net is asked three times for all of it, then the mirror, the same for the game.
        assert_eq!(count("/aminet.net/INDEX"), 3);
        assert_eq!(count("/ftp.fau.de/aminet/INDEX"), 1);
        assert_eq!(count("/aminet.net/game/shoot/FatalM2.lha"), 3);
        assert_eq!(count("/ftp.fau.de/aminet/game/shoot/FatalM2.lha"), 1);
        assert_eq!(count("/au.aminet.net/game/shoot/FatalM2.lha"), 0);
    }

    #[test]
    fn a_cancelled_job_stops_between_chunks() {
        let mut index = b"|\n| Aminet index, created on 16-Dec-2026\n|\n".to_vec();
        for number in 0..2500 {
            index.extend(format!("Game{number}.lha game/think 10K 5 A puzzle\n").bytes());
        }
        let (aminet, _) = aminet();
        let mut work = Work::index(&index);
        assert_eq!(aminet.list(None, &work).unwrap().entries.len(), 2500);

        work.checkpoints.set(0);
        work.cancel_at = Some(2);
        assert_eq!(aminet.list(None, &work), Err(SourceError::Cancelled));
        assert_eq!(work.checkpoints.get(), 2);
    }

    #[test]
    fn another_answer_is_not_an_index() {
        let (aminet, _) = aminet();
        let work = Work::index(b"<html><body>Down for maintenance</body></html>");
        assert!(matches!(
            aminet.list(None, &work),
            Err(SourceError::Format(_))
        ));
    }

    #[test]
    fn readme_headers_and_architecture() {
        let readme = Readme::parse(
            String::new(),
            concat!(
                "Short:        A game\n",
                "Author:       Robin Burrows <rb@example.org>\n",
                "Requires:     AGA,\n",
                "              4 MB fast\n",
                "Architecture: m68k-amigaos >= 3.0; ppc-morphos\n",
                "\n",
                "Text: with a colon.\n\n",
            ),
        );
        assert_eq!(readme.header("requires"), Some("AGA, 4 MB fast"));
        assert_eq!(readme.author().as_deref(), Some("Robin Burrows"));
        assert!(readme.runs_on_classic());
        assert_eq!(readme.body, "Text: with a colon.");

        let architecture = |value: &str| {
            Readme::parse(String::new(), &format!("Architecture: {value}\n\nText"))
                .runs_on_classic()
        };
        assert!(architecture("generic"));
        assert!(architecture(""));
        assert!(architecture("M68K-AmigaOS"));
        assert!(!architecture("ppc-morphos; ppc-amigaos"));
        assert!(!architecture("i386-aros"));
        assert!(Readme::parse(String::new(), "Short: Old\n\nText").runs_on_classic());

        let author =
            |value: &str| Readme::parse(String::new(), &format!("Author: {value}\n")).author();
        assert_eq!(
            author("rb@example.org (Robin Burrows)").as_deref(),
            Some("Robin Burrows")
        );
        assert_eq!(
            author("Petr Kaderka \"pecaN\"").as_deref(),
            Some("Petr Kaderka \"pecaN\"")
        );
        assert_eq!(author("A (a@b.c), B (d@e.f)").as_deref(), Some("A, B"));
        assert_eq!(author("a@b.c"), None);
    }
}
