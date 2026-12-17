//! WHDLoad installs filled with the data of the user's floppy disk images (R08 of
//! `thea1200-frontend.md`; `docs/research/thea1200-route-b.md` §1.2). ARL fetches whdload.de's
//! weekly bulk archives of all game installs from archive.whdload.de into its cache, at most once a
//! week and with conditional requests (`decisions.md`), and `db/refs.txt`, the site's list of
//! installs with their names, vendors and Hall of Light and Lemon Amiga ids. It indexes the
//! installs by the method of their install script, finds the install of a floppy game, and builds
//! the install's archive from the game's disk images: `Disk.1` … for installs that take disk images
//! (DIC), the disks' files for installs that copy files. RawDIC and other imagers are left out.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use arl_formats::{
    Adf, Container, ContainerEntry, Containers, FileType, LhaAttributes, LhaWriter, Limits, Slave,
};
use arl_model::{Timestamp, TitleKey};
use arl_net::{Proceed, Request, WorkContext};

use crate::{Stage, TaskContext};

#[cfg(test)]
pub(crate) mod tests;

/// The game installs of whdload.de as the bulk archives in ARL's cache hold them.
#[derive(Default)]
pub(crate) struct WhdInstalls {
    folder: PathBuf,
    installs: Vec<WhdInstall>,
    /// Installs by their ids: `whdload:` and the name in lower case, refs.txt's `hol:` and
    /// `lemon:` ids.
    by_id: HashMap<String, usize>,
    /// Installs by the compact `TitleKey` of each of refs.txt's names, else of their own name.
    by_name: HashMap<String, Vec<usize>>,
    /// refs.txt's vendor of each install, compact.
    vendors: Vec<String>,
}

/// An install in a bulk archive, as the index knows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WhdInstall {
    /// The name of its archive without `.lha`, the key of refs.txt: `EddTheDuck`.
    pub(crate) name: String,
    /// The bulk archive's file in the cache folder.
    archive: String,
    pub(crate) method: InstallMethod,
    /// The folder of the game's data in the drawer (`#sub-dir`), "" for the drawer itself.
    data: String,
    /// The path of its slave in its archive: `EddTheDuck_Install/EddTheDuck.slave`; "" for none.
    pub(crate) slave: String,
}

/// How an install makes the game's data from the original disks: `(set #version N)` of its
/// install script (0 RawDIC, 1 Patcher, 2 DIC, 3 Files, 4 CD, 5 single file, 6 Arcadia).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InstallMethod {
    /// DIC: images `Disk.1` … of AmigaDOS tracks, which a plain ADF is.
    Images { disks: u8 },
    /// The files of the AmigaDOS disks.
    Files,
    /// RawDIC with the install's own track decoder.
    RawDic,
    /// The Patcher, a CD, a single file, Arcadia, or several versions to choose from.
    Other,
}

/// What refs.txt says of an install, in `TitleKey` compact form.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Refs {
    names: Vec<String>,
    vendor: String,
    /// `hol:1535`, `lemon:1081`.
    ids: Vec<String>,
}

/// What ARL knows of a game to find its install.
pub(crate) struct InstallClues<'a> {
    pub(crate) title: &'a str,
    pub(crate) publisher: &'a str,
    /// Its ids at other sites: `hol:1535`, `lemon:1081`, `whdload:Turrican2`.
    pub(crate) ids: &'a [String],
}

impl InstallClues<'_> {
    /// The id of a game at whdload.de, Hall of Light or Lemon Amiga from the address of its page
    /// there: `whdload:Turrican2`, `hol:1535`, `lemon:1081`.
    pub(crate) fn id_of(address: &str) -> Option<String> {
        let (_, rest) = address.split_once("://")?;
        let (host, path) = rest.split_once('/')?;
        let host = host.trim_start_matches("www.");
        let id = match host {
            "whdload.de" => format!(
                "whdload:{}",
                path.strip_prefix("games/")?.strip_suffix(".html")?
            ),
            "hol.abime.net" => format!("hol:{}", path.trim_end_matches('/')),
            "amiga.abime.net" => format!("hol:{}", path.strip_prefix("games/view/")?),
            "lemonamiga.com" => format!("lemon:{}", path.strip_prefix("games/details.php?id=")?),
            _ => return None,
        };
        let (_, value) = id.split_once(':')?;
        let valid = !value.is_empty()
            && value
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"+-_".contains(&byte));
        valid.then_some(id)
    }
}

/// Why an install cannot be filled from a game's disk images.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FillObstacle {
    /// The install reads the disks with RawDIC.
    RawDic,
    /// The install takes its data in another way.
    Method,
    /// The install takes more disks than the game has.
    Disks,
    /// The disk images are not what the install expects: no AmigaDOS disk, or damaged.
    Data,
    /// The install's archive cannot be read.
    Unreadable,
}

/// An install's archive filled with a game's data.
#[derive(Clone, Debug)]
pub(crate) struct Built {
    /// Paths in the archive and their data, none for a folder; each folder before its members.
    pub(crate) members: Vec<(String, Option<Vec<u8>>)>,
    /// The drawer in the archive and the slave's file name in it.
    pub(crate) drawer: String,
    pub(crate) slave: String,
    pub(crate) header: Slave,
    /// The disk images it holds; 0 for files.
    pub(crate) disks: u8,
    /// The date of its members: the slave's.
    mtime: Timestamp,
}

impl WhdInstalls {
    /// The bulk archives of game installs (`docs/research/thea1200-route-b.md` §1.5).
    const ARCHIVES: [&'static str; 9] = [
        "WHDIGames0-9.lzh",
        "WHDIGamesA-B.lzh",
        "WHDIGamesC-D.lzh",
        "WHDIGamesE-F.lzh",
        "WHDIGamesG-I.lzh",
        "WHDIGamesJ-M.lzh",
        "WHDIGamesN-R.lzh",
        "WHDIGamesS-T.lzh",
        "WHDIGamesU-Z.lzh",
    ];
    const REFS: &'static str = "refs.txt";

    /// ARL's folder of the bulk archives in its cache folder.
    pub(crate) fn cache_folder(cache: &Path) -> PathBuf {
        cache.join("whdload-installs")
    }

    /// Brings the archives in `folder` up to date, at most once a week, and reads them; on a
    /// worker. Without the network the archives already there are used.
    pub(crate) fn fetch(folder: &Path, ctx: &TaskContext<()>, now: i64) -> WhdInstalls {
        const WEEK: i64 = 7 * 86_400;
        if let Err(error) = fs::create_dir_all(folder) {
            log::warn!("{}: {error}", folder.display());
            return WhdInstalls::default();
        }
        let state_file = folder.join("fetched.txt");
        // Per file: when it was last asked for, and its ETag.
        let text = fs::read_to_string(&state_file).unwrap_or_default();
        let mut state: BTreeMap<String, (i64, String)> = (text.lines())
            .filter_map(|line| {
                let mut fields = line.split('\t');
                let name = fields.next()?.to_string();
                let checked = fields.next()?.parse().ok()?;
                Some((
                    name,
                    (checked, fields.next().unwrap_or_default().to_string()),
                ))
            })
            .collect();
        let files: Vec<&str> = std::iter::once(WhdInstalls::REFS)
            .chain(WhdInstalls::ARCHIVES)
            .collect();
        let total = files.len() as u32;
        for (done, name) in (1..).zip(files) {
            if ctx.checkpoint().is_err() {
                break;
            }
            let path = folder.join(name);
            let (checked, etag) = state.get(name).cloned().unwrap_or_default();
            if now - checked < WEEK && path.is_file() {
                continue;
            }
            ctx.set_stage(Stage::GettingInstalls { done, total });
            let address = match name {
                WhdInstalls::REFS => "https://www.whdload.de/db/refs.txt".to_string(),
                archive => format!("http://archive.whdload.de/{archive}"),
            };
            // First one byte, conditionally: 304 when the file is the one in the cache.
            let mut probe = Request::new(address.clone());
            probe.range = Some((0, 0));
            if path.is_file() && !etag.is_empty() {
                probe.headers.push(("If-None-Match".into(), etag.clone()));
            }
            let fetched = ctx.http().get(&probe).and_then(|answer| {
                let etag = answer.header("ETag").map_or(etag, str::to_string);
                if answer.status == 304 {
                    return Ok(etag);
                }
                let progress = |done, total| {
                    ctx.progress(done, total);
                    match ctx.checkpoint() {
                        Ok(()) => Proceed::Continue,
                        Err(_) => Proceed::Stop,
                    }
                };
                ctx.http()
                    .download(&Request::new(address.clone()), &path, &progress)?;
                Ok(etag)
            });
            match fetched {
                Ok(etag) => {
                    state.insert(name.to_string(), (now, etag));
                    let text: String = (state.iter())
                        .map(|(name, (checked, etag))| format!("{name}\t{checked}\t{etag}\n"))
                        .collect();
                    if let Err(error) = fs::write(&state_file, text) {
                        log::warn!("{}: {error}", state_file.display());
                    }
                }
                Err(error) => log::warn!("{address}: {error}"),
            }
        }
        WhdInstalls::read(folder)
    }

    /// The installs of the bulk archives in `folder`, by the index of each archive, which is made
    /// again when its archive changed, and refs.txt.
    pub(crate) fn read(folder: &Path) -> WhdInstalls {
        let mut installs = Vec::new();
        for archive in WhdInstalls::ARCHIVES {
            let path = folder.join(archive);
            let Ok(found) = fs::metadata(&path) else {
                continue;
            };
            let seconds = (found.modified().ok())
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |since| since.as_secs());
            // The form of the index, the archive's size and time.
            let stamp = format!("2\t{}\t{seconds}", found.len());
            let index = folder.join(format!("{archive}.idx"));
            let text = fs::read_to_string(&index).unwrap_or_default();
            let mut lines = text.lines();
            if lines.next() == Some(stamp.as_str()) {
                installs.extend(lines.filter_map(|line| WhdInstall::parse(line, archive)));
                continue;
            }
            let read = WhdInstall::index(&path, archive);
            let text: String = std::iter::once(stamp)
                .chain(read.iter().map(WhdInstall::line))
                .map(|line| line + "\n")
                .collect();
            if let Err(error) = fs::write(&index, text) {
                log::warn!("{}: {error}", index.display());
            }
            installs.extend(read);
        }
        let refs = fs::read(folder.join(WhdInstalls::REFS)).unwrap_or_default();
        let mut refs = Refs::parse(&String::from_utf8_lossy(&refs));
        let mut by_id = HashMap::new();
        let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
        let mut vendors = Vec::with_capacity(installs.len());
        for (index, install) in installs.iter().enumerate() {
            let name = install.name.to_ascii_lowercase();
            let Refs {
                mut names,
                vendor,
                ids,
            } = refs.remove(&name).unwrap_or_default();
            if names.is_empty() {
                names.push(TitleKey::of(&install.name).compact.to_string());
            }
            for name in names {
                by_name.entry(name).or_default().push(index);
            }
            for id in ids.into_iter().chain([format!("whdload:{name}")]) {
                by_id.entry(id).or_insert(index);
            }
            vendors.push(vendor);
        }
        WhdInstalls {
            folder: folder.to_path_buf(),
            installs,
            by_id,
            by_name,
            vendors,
        }
    }

    /// ARL's folder of the bulk archives these installs are in.
    pub(crate) fn folder(&self) -> &Path {
        &self.folder
    }

    /// True when no install is known: nothing fetched, or nothing readable.
    pub(crate) fn is_empty(&self) -> bool {
        self.installs.is_empty()
    }

    /// The install of a game: by its whdload.de name, by its Hall of Light or Lemon Amiga id in
    /// refs.txt, else by its title among the names refs.txt gives (or the install's own name),
    /// the one whose vendor names the publisher first.
    pub(crate) fn find(&self, clues: &InstallClues) -> Option<&WhdInstall> {
        // whdload.de's names first, as they name the install itself.
        let mut ids: Vec<String> = clues.ids.iter().map(|id| id.to_ascii_lowercase()).collect();
        ids.sort_by_key(|id| !id.starts_with("whdload:"));
        if let Some(&index) = ids.iter().find_map(|id| self.by_id.get(id)) {
            return Some(&self.installs[index]);
        }
        let title = TitleKey::of(clues.title).compact;
        let publisher = TitleKey::of(clues.publisher).compact;
        let found = self.by_name.get(&*title)?;
        let index = (found.iter())
            .find(|&&index| !publisher.is_empty() && self.vendors[index].contains(&*publisher))
            .or(found.first())?;
        Some(&self.installs[*index])
    }
}

impl WhdInstall {
    /// The installs of a bulk archive: each member `<Name>.lha` with its install script.
    fn index(path: &Path, archive: &str) -> Vec<WhdInstall> {
        let mut bulk = match Containers::open_path(path, &[], &Limits::default()) {
            Ok(bulk) => bulk,
            Err(error) => {
                log::warn!("{}: {error}", path.display());
                return Vec::new();
            }
        };
        let members = bulk.entries().unwrap_or_default();
        let mut installs = Vec::new();
        for member in members.iter().filter(|member| !member.is_folder) {
            let Some(name) = member.name.strip_suffix(".lha") else {
                continue;
            };
            let (script, slave) = match bulk.open_container(member, FileType::Lha) {
                Ok(mut package) => WhdInstall::package(name, &mut *package),
                Err(_) => (None, String::new()),
            };
            let (method, data) = match script {
                Some(script) => WhdInstall::method(&script),
                None => (InstallMethod::Other, String::new()),
            };
            installs.push(WhdInstall {
                name: name.to_string(),
                archive: archive.to_string(),
                method,
                data,
                slave,
            });
        }
        installs
    }

    /// The text of the Installer script of the install `name` and the path of its slave. The
    /// script is a file whose name begins with `Install`, not an icon, that copies files; the
    /// slave the one named as the install, else the first.
    fn package(name: &str, package: &mut dyn Container) -> (Option<String>, String) {
        const LIMIT: usize = 1 << 20;
        let entries = package.entries().unwrap_or_default();
        fn file(entry: &ContainerEntry) -> &str {
            entry.name.rsplit('/').next().unwrap_or_default()
        }
        let script = (entries.iter())
            .filter(|entry| {
                let file = file(entry);
                !entry.is_folder && file.starts_with("Install") && !file.ends_with(".info")
            })
            .find_map(|entry| {
                let bytes = package.read(entry, LIMIT).ok()?;
                let text = String::from_utf8_lossy(&bytes).replace('\r', "\n");
                text.contains("(copyfiles").then_some(text)
            });
        let slaves: Vec<&ContainerEntry> = (entries.iter())
            .filter(|entry| {
                !entry.is_folder && file(entry).to_ascii_lowercase().ends_with(".slave")
            })
            .collect();
        let slave = (slaves.iter())
            .find(|entry| file(entry).eq_ignore_ascii_case(&format!("{name}.slave")))
            .or(slaves.first())
            .map_or(String::new(), |entry| entry.name.clone());
        (script, slave)
    }

    /// The method of an install script and the folder of its data, from what its procedure
    /// `P_MakeImages` runs. Two templates have it: wepl's, whose `(select #version …)` picks the
    /// method by `(set #version N)` (0 RawDIC, 1 Patcher, 2 DIC, 3 Files, 4 CD, 5 single file, 6
    /// Arcadia), and an older one, whose select picks the game's release (0 unless the user
    /// chooses); some have no select. With several releases all must take their data alike.
    fn method(script: &str) -> (InstallMethod, String) {
        let forms = Form::parse(script);
        let set = |variable: &str| {
            forms.iter().find_map(|form| match form.items() {
                [Form::Atom(set), Form::Atom(name), value, ..]
                    if set == "set" && name.eq_ignore_ascii_case(variable) =>
                {
                    Some(value.clone())
                }
                _ => None,
            })
        };
        let text = |form: Option<Form>| match form {
            Some(Form::Text(text)) => text,
            _ => String::new(),
        };
        let data = text(set("#sub-dir"));
        let defines = |form: &Form, wanted: Option<&str>| {
            matches!(form.items(), [Form::Atom(procedure), Form::Atom(name), ..]
                if procedure == "procedure" && wanted.is_none_or(|wanted| name == wanted))
        };
        let Some(procedure) = forms
            .iter()
            .find(|form| defines(form, Some("P_MakeImages")))
        else {
            // Scripts of their own: what runs at the top, with the procedures it calls.
            let procedures: HashMap<&str, &Form> = (forms.iter())
                .filter_map(|form| match form.items() {
                    [Form::Atom(procedure), Form::Atom(name), ..] if procedure == "procedure" => {
                        Some((name.as_str(), form))
                    }
                    _ => None,
                })
                .collect();
            let mut runs: Vec<Form> = Vec::new();
            let mut called = Vec::new();
            let mut next: Vec<&Form> = (forms.iter()).filter(|form| !defines(form, None)).collect();
            while let Some(form) = next.pop() {
                if let [Form::Atom(name)] = form.items()
                    && let Some(&procedure) = procedures.get(name.as_str())
                    && !called.contains(name)
                {
                    called.push(name.clone());
                    next.extend(&procedure.items()[2..]);
                }
                next.extend(form.items());
                runs.push(form.clone());
            }
            return (Form::List(runs).method(), data);
        };
        let select = (procedure.items().get(2)).filter(|body| {
            matches!(body.items(), [Form::Atom(select), Form::Atom(on), ..]
                if select == "select" && on.eq_ignore_ascii_case("#version"))
        });
        let Some(select) = select else {
            return (procedure.method(), data);
        };
        let branches = &select.items()[2..];
        let method = match text(set("#multiple-versions")).is_empty() {
            true => {
                let version = match set("#version") {
                    Some(Form::Atom(number)) => number.parse::<usize>().unwrap_or(0),
                    _ => 0,
                };
                // Beyond Files in wepl's template: CD, a single file, Arcadia.
                (branches.get(version))
                    .filter(|_| version < 4)
                    .map_or(InstallMethod::Other, Form::method)
            }
            false => {
                let methods: Vec<InstallMethod> = branches.iter().map(Form::method).collect();
                match methods.first() {
                    Some(&first) if methods.iter().all(|&method| method == first) => first,
                    _ => InstallMethod::Other,
                }
            }
        };
        (method, data)
    }

    /// Its line in an index file.
    fn line(&self) -> String {
        let (method, disks) = match self.method {
            InstallMethod::Images { disks } => ("images", disks),
            InstallMethod::Files => ("files", 0),
            InstallMethod::RawDic => ("rawdic", 0),
            InstallMethod::Other => ("other", 0),
        };
        format!(
            "{}\t{method}\t{disks}\t{}\t{}",
            self.name, self.data, self.slave
        )
    }

    fn parse(line: &str, archive: &str) -> Option<WhdInstall> {
        let mut fields = line.split('\t');
        let name = fields.next()?.to_string();
        let method = match (fields.next()?, fields.next()?.parse().ok()?) {
            ("images", disks) if disks > 0 => InstallMethod::Images { disks },
            ("files", _) => InstallMethod::Files,
            ("rawdic", _) => InstallMethod::RawDic,
            _ => InstallMethod::Other,
        };
        Some(WhdInstall {
            name,
            archive: archive.to_string(),
            method,
            data: fields.next()?.to_string(),
            slave: fields.next()?.to_string(),
        })
    }

    /// The install's drawer with the game's data from `disks`, in order; `folder` is that of the
    /// bulk archives.
    pub(crate) fn build(&self, folder: &Path, disks: &[Vec<u8>]) -> Result<Built, FillObstacle> {
        // Slaves are small; their header and strings are near the start.
        const SLAVE_LIMIT: usize = 1 << 20;
        // Sources; with the Installer scripts and the imagers they are not part of an install.
        const SOURCES: [&str; 3] = ["src", "source", "sources"];
        let disk_count = match self.method {
            InstallMethod::Images { disks: needed } if disks.len() < usize::from(needed) => {
                return Err(FillObstacle::Disks);
            }
            InstallMethod::Images { disks } => disks,
            InstallMethod::Files => 0,
            InstallMethod::RawDic => return Err(FillObstacle::RawDic),
            InstallMethod::Other => return Err(FillObstacle::Method),
        };
        let unreadable = |_| FillObstacle::Unreadable;
        let inner = [format!("{}.lha", self.name)];
        let mut package =
            Containers::open_path(&folder.join(&self.archive), &inner, &Limits::default())
                .map_err(unreadable)?;
        let entries = package.entries().map_err(unreadable)?;
        // The package's drawer: the folder of its slave.
        let slave = (entries.iter())
            .find(|entry| !self.slave.is_empty() && entry.name == self.slave)
            .ok_or(FillObstacle::Unreadable)?;
        let (package_drawer, slave_name) = slave.name.rsplit_once('/').unwrap_or(("", &slave.name));
        let header = (package.read(slave, SLAVE_LIMIT).ok())
            .and_then(|bytes| Slave::parse(&bytes))
            .ok_or(FillObstacle::Unreadable)?;
        let drawer = self.name.clone();
        // WHDLoad reads the game's files from the slave's `ws_CurrentDir`; older slaves without
        // one take the script's `#sub-dir`.
        let data = match (header.current_dir.as_deref())
            .filter(|folder| !folder.contains(':'))
            .unwrap_or(&self.data)
            .trim_matches('/')
        {
            "" => drawer.clone(),
            folder => format!("{drawer}/{folder}"),
        };
        let mut members: Vec<(String, Option<Vec<u8>>)> = vec![(drawer.clone(), None)];
        if data != drawer {
            members.push((data.clone(), None));
        }
        let prefix = match package_drawer {
            "" => String::new(),
            folder => format!("{folder}/"),
        };
        for entry in &entries {
            let Some(path) = entry.name.strip_prefix(&prefix) else {
                continue;
            };
            let lower = path.to_ascii_lowercase();
            let first = lower.split('/').next().unwrap_or_default();
            if path.is_empty()
                || first.starts_with("install")
                || SOURCES.contains(&first)
                || lower.ends_with(".islave")
                || lower.ends_with(".imager")
            {
                continue;
            }
            let bytes = match entry.is_folder {
                true => None,
                false => Some(package.read(entry, usize::MAX).map_err(unreadable)?),
            };
            // Old installs ship WHDLoad's OS emulation, which their slave loads like a game file;
            // their scripts copy it into the data folder.
            let place = match lower.starts_with("osemu.") {
                true => &data,
                false => &drawer,
            };
            members.push((format!("{place}/{path}"), bytes));
        }
        match self.method {
            InstallMethod::Images { disks: needed } => {
                for (number, image) in (1..=needed).zip(disks) {
                    members.push((format!("{data}/Disk.{number}"), Some(image.clone())));
                }
            }
            _ => {
                // The disks' files, the first disk's where names meet.
                let mut seen = Vec::new();
                for image in disks {
                    for file in Adf::files(image).map_err(|_| FillObstacle::Data)? {
                        let path = format!("{data}/{}", file.path);
                        if seen
                            .iter()
                            .any(|other: &String| other.eq_ignore_ascii_case(&path))
                        {
                            continue;
                        }
                        seen.push(path.clone());
                        members.push((path, file.data));
                    }
                }
            }
        }
        // Folders before their members, as an Amiga unpacker makes them.
        members.sort_by(|a, b| a.0.cmp(&b.0));
        members.dedup_by(|a, b| a.0.eq_ignore_ascii_case(&b.0));
        Ok(Built {
            members,
            drawer,
            slave: slave_name.to_string(),
            header,
            disks: disk_count,
            mtime: slave.mtime.unwrap_or(Timestamp(0)),
        })
    }
}

impl Built {
    /// The bytes of its archive.
    pub(crate) fn size(&self) -> u64 {
        LhaWriter::size(
            (self.members.iter())
                .map(|(path, data)| (path.as_str(), data.as_ref().map(|data| data.len() as u64))),
        )
    }

    /// The bytes of its files.
    pub(crate) fn unpacked(&self) -> u64 {
        (self.members.iter())
            .filter_map(|(_, data)| data.as_ref().map(|data| data.len() as u64))
            .sum()
    }

    /// Writes its archive.
    pub(crate) fn write(&self, out: &mut dyn std::io::Write) -> std::io::Result<()> {
        let attributes = LhaAttributes {
            protect: 0,
            mtime: self.mtime,
        };
        let mut writer = LhaWriter::new(out);
        for (path, data) in &self.members {
            match data {
                None => writer.add_folder(path, attributes)?,
                Some(data) => writer.add_file(path, data, attributes)?,
            }
        }
        writer.finish()
    }
}

impl Refs {
    /// The game installs of refs.txt: lines of fields separated by `#`: category, install name,
    /// full names separated by `*`, vendor, authors, images, Hall of Light ids, Lemon Amiga ids, …;
    /// an id may start with `!` (not to be updated there).
    fn parse(text: &str) -> HashMap<String, Refs> {
        let mut refs = HashMap::new();
        for line in text.lines() {
            let fields: Vec<&str> = line.split('#').collect();
            let [category, name, names, vendor, _, _, hol, lemon, ..] = fields.as_slice() else {
                continue;
            };
            if *category != "games" || name.is_empty() {
                continue;
            }
            let ids = |site: &str, field: &str| -> Vec<String> {
                (field.split(','))
                    .map(|id| id.trim().trim_start_matches('!'))
                    .filter(|id| !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit()))
                    .map(|id| format!("{site}:{id}"))
                    .collect()
            };
            let record = Refs {
                names: (names.split('*'))
                    .map(|name| TitleKey::of(name).compact.to_string())
                    .filter(|name| !name.is_empty())
                    .collect(),
                vendor: TitleKey::of(vendor).compact.to_string(),
                ids: [ids("hol", hol), ids("lemon", lemon)].concat(),
            };
            refs.insert(name.to_ascii_lowercase(), record);
        }
        refs
    }
}

/// An expression of an Installer script: a list, a word or number, or a quoted text.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Form {
    List(Vec<Form>),
    Atom(String),
    Text(String),
}

impl Form {
    /// The top-level forms of a script; `;` starts a comment, `\` escapes in a text.
    fn parse(script: &str) -> Vec<Form> {
        // The lists being read, the top level first; never empty.
        let mut stack: Vec<Vec<Form>> = vec![Vec::new()];
        let add = |stack: &mut Vec<Vec<Form>>, form| {
            if let Some(top) = stack.last_mut() {
                top.push(form);
            }
        };
        let mut chars = script.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '(' => stack.push(Vec::new()),
                ')' if stack.len() > 1 => {
                    let list = stack.pop().unwrap_or_default();
                    add(&mut stack, Form::List(list));
                }
                ';' => while chars.next_if(|&c| c != '\n').is_some() {},
                '"' => {
                    let mut text = String::new();
                    while let Some(c) = chars.next() {
                        match c {
                            '"' => break,
                            '\\' => text.extend(chars.next()),
                            c => text.push(c),
                        }
                    }
                    add(&mut stack, Form::Text(text));
                }
                c if c.is_whitespace() || c == ')' => {}
                c => {
                    let mut atom = c.to_string();
                    while let Some(c) = chars
                        .next_if(|&c| !c.is_whitespace() && !matches!(c, '(' | ')' | '"' | ';'))
                    {
                        atom.push(c);
                    }
                    add(&mut stack, Form::Atom(atom));
                }
            }
        }
        // An unclosed list still counts.
        while stack.len() > 1 {
            let list = stack.pop().unwrap_or_default();
            add(&mut stack, Form::List(list));
        }
        stack.pop().unwrap_or_default()
    }

    fn items(&self) -> &[Form] {
        match self {
            Form::List(items) => items,
            _ => &[],
        }
    }

    /// How the code of this form makes the game's data: RawDIC or its `.islave`; the Patcher, a
    /// file to select, an Arcadia ROM; DIC images; else files copied.
    fn method(&self) -> InstallMethod {
        let mut words = String::new();
        let mut forms = vec![self];
        while let Some(form) = forms.pop() {
            match form {
                Form::List(items) => forms.extend(items),
                Form::Atom(text) | Form::Text(text) => {
                    words.push_str(&text.to_ascii_lowercase());
                    words.push(' ');
                }
            }
        }
        let has = |word: &str| words.contains(word);
        if has("rawdic") || has(".islave") {
            InstallMethod::RawDic
        } else if has("patcher") || has("p_selectfile") || has("arcadia") {
            InstallMethod::Other
        } else if has("p_createimage") || has("#ci_disknum") {
            match self.disks() {
                0 => InstallMethod::Other,
                disks => InstallMethod::Images { disks },
            }
        } else if self.copies_disk() {
            InstallMethod::Files
        } else {
            InstallMethod::Other
        }
    }

    /// True when a `copyfiles` below copies from a disk: its `source` names a volume (`"%s:"`,
    /// `"Game Disk 1:"`), not a file of the install such as its slave.
    fn copies_disk(&self) -> bool {
        let items = self.items();
        let volume = |form: &Form| match form.items() {
            [Form::Atom(source), rest @ ..] if source == "source" => {
                let mut forms: Vec<&Form> = rest.iter().collect();
                while let Some(form) = forms.pop() {
                    match form {
                        Form::Text(text) if text.contains(':') => return true,
                        Form::List(items) => forms.extend(items),
                        _ => {}
                    }
                }
                false
            }
            _ => false,
        };
        match items {
            [Form::Atom(copy), rest @ ..] if copy == "copyfiles" => rest.iter().any(volume),
            _ => items.iter().any(Form::copies_disk),
        }
    }

    /// The disk images a DIC branch makes: the highest number given to `#CI_disknum`, one less
    /// after a `<`; else the number of `(P_CreateImage)` calls.
    fn disks(&self) -> u8 {
        let mut highest = 0;
        let mut calls = 0;
        let mut forms = vec![self];
        while let Some(form) = forms.pop() {
            let items = form.items();
            if matches!(items, [Form::Atom(call)] if call == "P_CreateImage") {
                calls += 1;
            }
            for (index, item) in items.iter().enumerate() {
                if let (Form::Atom(name), Some(Form::Atom(number))) = (item, items.get(index + 1))
                    && name.eq_ignore_ascii_case("#CI_disknum")
                    && let Ok(number) = number.parse::<u8>()
                {
                    let less = matches!(items.first(), Some(Form::Atom(op)) if op == "<");
                    highest = highest.max(if less {
                        number.saturating_sub(1)
                    } else {
                        number
                    });
                }
                forms.push(item);
            }
        }
        if highest > 0 { highest } else { calls }
    }
}
