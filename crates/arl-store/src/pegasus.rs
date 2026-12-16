//! `metadata.pegasus.txt`, Pegasus Frontend's metadata format (`metadata.md` 4.4): groups of
//! `key: value` entries, standard keys and ARL's `x-arl-` keys. Unknown keys, comments and their
//! order are kept; an entry that ARL does not change is written back as it was read.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::{fmt, fs, io};

use arl_model::{KnownId, Timestamp};

use crate::StoreError;
use crate::files::UserData;
use crate::safe_file::{SafeFile, read_existing};

/// A Pegasus metadata file: a collection or game group starts at a `collection:` or `game:`
/// entry and holds the entries up to the next one.
///
/// Format (pegasus-frontend.org/docs/dev/meta-syntax): a line `key: value` starts an entry; a line
/// starting with a space or tab adds a value to it; lines starting with `#` and blank lines are
/// ignored. Keys are case-insensitive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PegasusFile {
    /// The first group holds what comes before the first collection or game.
    groups: Vec<Group>,
    crlf: bool,
}

/// A collection or game of a Pegasus file: its entries with the comments and blank lines between
/// them, in file order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    items: Vec<Item>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Item {
    /// A comment, a blank line or a line Pegasus cannot read; written again as it was.
    Line(String),
    Entry(Entry),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
    key: String,
    /// Without surrounding white space.
    values: Vec<String>,
    /// The first value stands on the key's line.
    inline: bool,
    /// The lines as read, written again unchanged; empty once the entry changed.
    raw: Vec<String>,
}

impl PegasusFile {
    pub const NAME: &'static str = "metadata.pegasus.txt";

    /// A file as ARL starts one: a comment and the Amiga collection, no games.
    pub fn new() -> PegasusFile {
        PegasusFile::parse(
            "# Written by Amiga Rocket Launcher. Format: Pegasus Frontend metadata file.\n\
             # Keys starting with x-arl- are specific to this launcher; other keys are standard Pegasus keys.\n\
             collection: Amiga\n\
             shortname: amiga\n\
             extensions: adf, adz, dms, ipf, lha, zip, 7z\n",
        )
    }

    /// Reads a file; a missing file reads as `new()`. Text that is not UTF-8 is read as ISO-8859-1.
    pub fn read(path: &Path) -> Result<PegasusFile, StoreError> {
        let Some(bytes) = read_existing(path)? else {
            return Ok(PegasusFile::new());
        };
        Ok(match String::from_utf8(bytes) {
            Ok(text) => PegasusFile::parse(&text),
            Err(error) => {
                let text: String = error
                    .as_bytes()
                    .iter()
                    .map(|&byte| char::from(byte))
                    .collect();
                PegasusFile::parse(&text)
            }
        })
    }

    pub fn write(&self, path: &Path) -> Result<(), StoreError> {
        SafeFile::save(path, self.to_string().as_bytes())
    }

    /// Reads the text of a file; never fails, lines it cannot read are kept as they are.
    pub fn parse(text: &str) -> PegasusFile {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let mut groups = vec![Group { items: Vec::new() }];
        for line in text.lines() {
            let group = groups.last_mut().expect("the first group");
            let value = line.trim();
            if line.starts_with([' ', '\t']) && !value.is_empty() {
                let Some(place) = group
                    .items
                    .iter()
                    .rposition(|item| matches!(item, Item::Entry(_)))
                else {
                    group.items.push(Item::Line(line.to_owned()));
                    continue;
                };
                // Comments and blank lines between the lines of a value stay inside the entry.
                let between = group.items.split_off(place + 1);
                let Some(Item::Entry(entry)) = group.items.last_mut() else {
                    unreachable!("the entry found above");
                };
                for item in between {
                    if let Item::Line(text) = item {
                        entry.raw.push(text);
                    }
                }
                entry.raw.push(line.to_owned());
                entry.values.push(value.to_owned());
                continue;
            }
            let entry = line
                .split_once(':')
                .map(|(key, value)| (key.trim(), value.trim()))
                .filter(|(key, _)| !key.is_empty() && !line.starts_with('#'));
            let Some((key, value)) = entry else {
                group.items.push(Item::Line(line.to_owned()));
                continue;
            };
            let entry = Item::Entry(Entry {
                key: key.to_owned(),
                values: if value.is_empty() {
                    Vec::new()
                } else {
                    vec![value.to_owned()]
                },
                inline: !value.is_empty(),
                raw: vec![line.to_owned()],
            });
            if key.eq_ignore_ascii_case("game") || key.eq_ignore_ascii_case("collection") {
                groups.push(Group { items: vec![entry] });
            } else {
                group.items.push(entry);
            }
        }
        PegasusFile {
            groups,
            crlf: text.contains("\r\n"),
        }
    }

    /// The game groups, in file order.
    pub fn games(&self) -> impl Iterator<Item = &Group> {
        self.groups.iter().filter(|group| group.is_game())
    }

    pub fn games_mut(&mut self) -> impl Iterator<Item = &mut Group> {
        self.groups.iter_mut().filter(|group| group.is_game())
    }

    /// Appends a game group with this title, after a blank line.
    pub fn add_game(&mut self, title: &str) -> &mut Group {
        let last = self.groups.last().and_then(|group| group.items.last());
        if last.is_some_and(|item| !matches!(item, Item::Line(line) if line.trim().is_empty())) {
            let group = self.groups.last_mut().expect("a group");
            group.items.push(Item::Line(String::new()));
        }
        self.groups.push(Group {
            items: vec![Item::Entry(Entry::new(
                "game",
                vec![title.trim().to_owned()],
                true,
            ))],
        });
        self.groups.last_mut().expect("the group just added")
    }

    /// Removes the game group at this place among the games and gives it back.
    pub fn remove_game(&mut self, at: usize) -> Option<Group> {
        let (index, _) = (self.groups.iter().enumerate())
            .filter(|(_, group)| group.is_game())
            .nth(at)?;
        Some(self.groups.remove(index))
    }

    /// No games and, blank lines aside, nothing but what `new()` starts a file with: a file that ARL
    /// made and that may go with its last game.
    pub fn is_bare(&self) -> bool {
        let lines = |file: &PegasusFile| {
            let text = file.to_string();
            text.lines()
                .filter(|line| !line.trim().is_empty())
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        self.games().next().is_none() && lines(self) == lines(&PegasusFile::new())
    }
}

impl Default for PegasusFile {
    fn default() -> Self {
        PegasusFile::new()
    }
}

/// The Pegasus files being changed: the writers of one file take turns, each reading the file as
/// the last one left it, so that no change is lost.
#[derive(Default)]
pub struct PegasusFiles {
    /// The files a writer has taken.
    taken: Mutex<HashSet<PathBuf>>,
    /// Signalled when a file is given back.
    free: Condvar,
}

impl PegasusFiles {
    /// Reads the file at `path` (a missing one as `PegasusFile::new()`), lets `change` change it and
    /// replaces it when it changed, while other writers of the file wait; a file the change leaves
    /// bare is deleted. Gives what `change` returns.
    pub fn update<T>(
        &self,
        path: &Path,
        change: impl FnOnce(&mut PegasusFile) -> T,
    ) -> Result<T, StoreError> {
        let mut taken = self.taken();
        while taken.contains(path) {
            taken = self
                .free
                .wait(taken)
                .unwrap_or_else(PoisonError::into_inner);
        }
        taken.insert(path.to_owned());
        drop(taken);
        let _turn = Turn { files: self, path };
        let mut file = PegasusFile::read(path)?;
        let before = file.clone();
        let result = change(&mut file);
        if file != before {
            match file.is_bare() {
                true => fs::remove_file(path).or_else(|error| match error.kind() {
                    io::ErrorKind::NotFound => Ok(()),
                    _ => Err(error),
                })?,
                false => file.write(path)?,
            }
        }
        Ok(result)
    }

    fn taken(&self) -> MutexGuard<'_, HashSet<PathBuf>> {
        self.taken.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A file taken by one writer; given back when dropped, also on a panic.
struct Turn<'a> {
    files: &'a PegasusFiles,
    path: &'a Path,
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        self.files.taken().remove(self.path);
        self.files.free.notify_all();
    }
}

impl fmt::Display for PegasusFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let end = if self.crlf { "\r\n" } else { "\n" };
        for item in self.groups.iter().flat_map(|group| &group.items) {
            match item {
                Item::Line(line) => write!(f, "{line}{end}")?,
                Item::Entry(entry) if !entry.raw.is_empty() => {
                    for line in &entry.raw {
                        write!(f, "{line}{end}")?;
                    }
                }
                Item::Entry(entry) => {
                    let (first, rest) = match entry.values.split_first() {
                        Some((first, rest)) if entry.inline => (format!(" {first}"), rest),
                        _ => (String::new(), &entry.values[..]),
                    };
                    write!(f, "{}:{first}{end}", entry.key)?;
                    for value in rest {
                        write!(f, "  {value}{end}")?;
                    }
                }
            }
        }
        Ok(())
    }
}

impl Entry {
    fn new(key: &str, values: Vec<String>, inline: bool) -> Entry {
        Entry {
            key: key.to_owned(),
            values,
            inline,
            raw: Vec::new(),
        }
    }

    /// Whether the entry has this key, in any case and in Pegasus' other spellings.
    fn has_key(&self, key: &str) -> bool {
        const SPELLINGS: [(&str, &str); 12] = [
            ("files", "file"),
            ("developers", "developer"),
            ("publishers", "publisher"),
            ("genres", "genre"),
            ("tags", "tag"),
            ("extensions", "extension"),
            ("directories", "directory"),
            ("sort_title", "sort-by"),
            ("sort_name", "sort-by"),
            ("command", "launch"),
            ("cwd", "workdir"),
            ("ignore-files", "ignore-file"),
        ];
        fn main(key: &str) -> &str {
            SPELLINGS
                .iter()
                .find(|(other, _)| other.eq_ignore_ascii_case(key))
                .map_or(key, |&(_, main)| main)
        }
        main(&self.key).eq_ignore_ascii_case(main(key))
    }
}

impl Group {
    /// The game's title or the collection's name.
    pub fn name(&self) -> &str {
        match self.items.first() {
            Some(Item::Entry(entry)) => entry.values.first().map_or("", String::as_str),
            _ => "",
        }
    }

    pub fn is_game(&self) -> bool {
        matches!(self.items.first(), Some(Item::Entry(entry)) if entry.key.eq_ignore_ascii_case("game"))
    }

    /// The entries as key and values, in file order.
    pub fn entries(&self) -> impl Iterator<Item = (&str, &[String])> {
        self.items.iter().filter_map(|item| match item {
            Item::Entry(entry) => Some((entry.key.as_str(), &entry.values[..])),
            Item::Line(_) => None,
        })
    }

    /// The values of all entries with this key, one per line, in file order ("file" also finds
    /// "files").
    pub fn list(&self, key: &str) -> Vec<&str> {
        self.with_key(key)
            .flat_map(|entry| entry.values.iter().map(String::as_str))
            .collect()
    }

    /// The flowing text of the last entry with this key: lines joined by spaces, a line "." and
    /// the characters `\n` as line breaks.
    pub fn text(&self, key: &str) -> Option<String> {
        let entry = self
            .with_key(key)
            .filter(|entry| !entry.values.is_empty())
            .last()?;
        let mut text = String::new();
        for line in &entry.values {
            let piece = if line == "." {
                "\n".to_owned()
            } else {
                line.replace("\\n", "\n")
            };
            if !text.is_empty()
                && !text.ends_with(char::is_whitespace)
                && !piece.starts_with(char::is_whitespace)
            {
                text.push(' ');
            }
            text.push_str(&piece);
        }
        Some(text)
    }

    /// Sets the entry with this key to these items, one per line; no items removes it.
    pub fn set_list(&mut self, key: &str, items: &[impl AsRef<str>]) {
        let values: Vec<String> = items
            .iter()
            .map(|item| item.as_ref().replace(['\r', '\n'], " ").trim().to_owned())
            .filter(|item| !item.is_empty())
            .collect();
        if self.list(key) != values {
            // Pegasus' layout: one item on the key's line, several below it.
            let inline = values.len() == 1;
            self.set_values(key, values, inline);
        }
    }

    /// Sets the entry with this key to this text, a line break as a line "."; empty text removes it.
    pub fn set_text(&mut self, key: &str, text: &str) {
        let text = text.trim();
        if self.text(key).as_deref() == Some(text) || text.is_empty() && self.list(key).is_empty() {
            return;
        }
        let mut lines = Vec::new();
        for (number, line) in text.split('\n').enumerate() {
            if number > 0 {
                lines.push(".".to_owned());
            }
            let line = line.trim();
            if !line.is_empty() {
                lines.push(line.to_owned());
            }
        }
        self.set_values(key, lines, true);
    }

    pub fn remove(&mut self, key: &str) {
        self.set_values(key, Vec::new(), false);
    }

    /// Takes the entries of `other` but its title, as `other` lays them out; entries only this
    /// group has stay.
    pub fn merge(&mut self, other: &Group) {
        for item in other.items.iter().skip(1) {
            if let Item::Entry(entry) = item {
                self.set_values(&entry.key, entry.values.clone(), entry.inline);
            }
        }
    }

    /// Replaces the first entry with this key, removes the others; appends one after the last
    /// entry when there is none.
    fn set_values(&mut self, key: &str, values: Vec<String>, inline: bool) {
        let mut found = false;
        let mut values = Some(values).filter(|values| !values.is_empty());
        self.items.retain_mut(|item| match item {
            Item::Entry(entry) if entry.has_key(key) => {
                if found {
                    return false;
                }
                found = true;
                let Some(values) = values.take() else {
                    return false;
                };
                *entry = Entry::new(&entry.key, values, inline);
                true
            }
            _ => true,
        });
        if let Some(values) = values.filter(|_| !found) {
            let place = self
                .items
                .iter()
                .rposition(|item| matches!(item, Item::Entry(_)));
            let place = place.map_or(self.items.len(), |place| place + 1);
            self.items
                .insert(place, Item::Entry(Entry::new(key, values, inline)));
        }
    }

    fn with_key<'a>(&'a self, key: &str) -> impl Iterator<Item = &'a Entry> {
        self.items.iter().filter_map(move |item| match item {
            Item::Entry(entry) if entry.has_key(key) => Some(entry),
            _ => None,
        })
    }

    /// The game's ids at other sites, from the `x-arl-id-<site>` entries ("x-arl-id-hol: 1535, 1536").
    pub fn known_ids(&self) -> Vec<KnownId> {
        let mut ids = Vec::new();
        for (key, values) in self.entries() {
            let Some(site) = key
                .get(9..)
                .filter(|site| !site.is_empty() && key[..9].eq_ignore_ascii_case("x-arl-id-"))
            else {
                continue;
            };
            let site = site.to_ascii_lowercase();
            let prefix = Site::prefix(&site);
            for id in values
                .iter()
                .flat_map(|value| value.split(','))
                .map(str::trim)
            {
                if !id.is_empty() {
                    ids.push(KnownId(format!("{prefix}:{id}").into()));
                }
            }
        }
        ids
    }

    /// Sets the `x-arl-id-<site>` entries to these ids; sites without ids lose their entry.
    pub fn set_known_ids(&mut self, ids: &[KnownId]) {
        let mut sites: Vec<(String, Vec<&str>)> = Vec::new();
        for (prefix, id) in ids.iter().filter_map(|id| id.0.split_once(':')) {
            let key = format!("x-arl-id-{}", Site::name(prefix));
            match sites.iter_mut().find(|(other, _)| *other == key) {
                Some((_, ids)) => ids.push(id),
                None => sites.push((key, vec![id])),
            }
        }
        let stale: Vec<String> = self
            .entries()
            .map(|(key, _)| key.to_ascii_lowercase())
            .filter(|key| key.starts_with("x-arl-id-") && sites.iter().all(|(site, _)| site != key))
            .collect();
        for key in stale {
            self.remove(&key);
        }
        for (key, ids) in sites {
            let current: Vec<&str> = self
                .list(&key)
                .iter()
                .flat_map(|value| value.split(','))
                .map(str::trim)
                .collect();
            if current != ids {
                self.set_list(&key, &[ids.join(", ")]);
            }
        }
    }

    /// The SHA-1 of each file, from `x-arl-sha1` ("Turrican2_v1.4.lha=<40 hex digits>"); lines that
    /// cannot be read are left out.
    pub fn hashes(&self) -> Vec<(String, [u8; 20])> {
        let mut hashes = Vec::new();
        for value in self.list("x-arl-sha1") {
            let Some((file, digits)) = value.rsplit_once('=') else {
                continue;
            };
            let digits = digits.trim().as_bytes();
            if digits.len() != 40 {
                continue;
            }
            let mut sha1 = [0u8; 20];
            let readable = sha1.iter_mut().zip(digits.chunks(2)).all(|(byte, pair)| {
                let digit = |at: usize| char::from(pair[at]).to_digit(16);
                digit(0)
                    .zip(digit(1))
                    .map(|(high, low)| *byte = (high << 4 | low) as u8)
                    .is_some()
            });
            if readable {
                hashes.push((file.trim().to_owned(), sha1));
            }
        }
        hashes
    }

    pub fn set_hashes(&mut self, hashes: &[(String, [u8; 20])]) {
        let lines: Vec<String> = hashes
            .iter()
            .map(|(file, sha1)| {
                let digits: String = sha1.iter().map(|byte| format!("{byte:02x}")).collect();
                format!("{file}={digits}")
            })
            .collect();
        self.set_list("x-arl-sha1", &lines);
    }

    /// The user data from `x-arl-favourite`, `x-arl-played`, `x-arl-last-played`, `x-arl-added`,
    /// `x-arl-chosen` and `x-arl-emu-user` (a line per copy: "Disk 1.adf: " and the settings as JSON); lines
    /// that cannot be read are left out.
    pub fn user_data(&self) -> UserData {
        let time = |key| self.text(key).and_then(|text| UtcTime::parse(&text));
        let settings = self
            .list("x-arl-emu-user")
            .into_iter()
            .filter_map(|line| {
                // The JSON has no ": ", a file name may.
                let (copy, json) = line.rsplit_once(": ")?;
                let values: Vec<_> = serde_json::from_str(json).ok()?;
                (!values.is_empty()).then(|| (copy.to_owned(), values))
            })
            .collect();
        UserData {
            favourite: self.text("x-arl-favourite").is_some_and(|text| {
                matches!(text.to_ascii_lowercase().as_str(), "yes" | "true" | "1")
            }),
            play_count: self
                .text("x-arl-played")
                .and_then(|text| text.parse().ok())
                .unwrap_or(0),
            last_played: time("x-arl-last-played"),
            added: time("x-arl-added"),
            chosen: self.text("x-arl-chosen"),
            settings,
        }
    }

    /// Sets the user-data entries; data that is not there removes its entry.
    pub fn set_user_data(&mut self, data: &UserData) {
        let old = self.user_data();
        if data.favourite != old.favourite {
            self.set_text("x-arl-favourite", if data.favourite { "yes" } else { "" });
        }
        if data.play_count != old.play_count {
            let count = Some(data.play_count).filter(|&count| count > 0);
            self.set_text(
                "x-arl-played",
                &count.map(|count| count.to_string()).unwrap_or_default(),
            );
        }
        for (key, time, old) in [
            ("x-arl-last-played", data.last_played, old.last_played),
            ("x-arl-added", data.added, old.added),
        ] {
            if time != old {
                self.set_text(
                    key,
                    &time
                        .map(|time| UtcTime::text(time, true))
                        .unwrap_or_default(),
                );
            }
        }
        self.set_text("x-arl-chosen", data.chosen.as_deref().unwrap_or_default());
        let settings: Vec<String> = (data.settings.iter())
            .filter_map(|(copy, values)| {
                let json = serde_json::to_string(values).ok()?;
                Some(format!("{copy}: {json}"))
            })
            .collect();
        self.set_list("x-arl-emu-user", &settings);
    }

    /// The files that ARL wrote for the game, relative to the folder (`x-arl-written`): pictures it
    /// fetched, pictures and texts it copied out of the game's archive, a download's other files.
    /// They go with the game.
    pub fn written(&self) -> Vec<&str> {
        self.list("x-arl-written")
    }

    /// Adds files to `x-arl-written`.
    pub fn add_written(&mut self, names: &[impl AsRef<str>]) {
        let mut list: Vec<String> = self.written().into_iter().map(str::to_owned).collect();
        for name in names {
            if !list.iter().any(|known| known == name.as_ref()) {
                list.push(name.as_ref().to_owned());
            }
        }
        self.set_list("x-arl-written", &list);
    }

    /// The date of the last metadata fetch (`x-arl-fetched`).
    pub fn fetched(&self) -> Option<Timestamp> {
        self.text("x-arl-fetched")
            .and_then(|text| UtcTime::parse(&text))
    }

    /// Sets `x-arl-fetched`; only the date is stored.
    pub fn set_fetched(&mut self, time: Timestamp) {
        let date = UtcTime::text(time, false);
        if self.fetched().map(|old| UtcTime::text(old, false)) != Some(date.clone()) {
            self.set_text("x-arl-fetched", &date);
        }
    }
}

/// The sites of the `x-arl-id-<site>` keys and the prefixes of their `KnownId`s.
struct Site;

impl Site {
    const PREFIXES: [(&'static str, &'static str); 2] = [("wikidata", "wd"), ("amigavision", "av")];

    fn prefix(site: &str) -> &str {
        Self::PREFIXES
            .iter()
            .find(|(name, _)| *name == site)
            .map_or(site, |&(_, prefix)| prefix)
    }

    fn name(prefix: &str) -> &str {
        Self::PREFIXES
            .iter()
            .find(|(_, other)| *other == prefix)
            .map_or(prefix, |&(name, _)| name)
    }
}

/// Text forms of a time in Pegasus files: "2026-12-16" and "2026-12-16T18:04:05Z", in UTC.
struct UtcTime;

impl UtcTime {
    fn text(time: Timestamp, with_clock: bool) -> String {
        let days = time.0.div_euclid(86_400);
        let seconds = time.0.rem_euclid(86_400);
        // Howard Hinnant's civil_from_days.
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let day_of_era = z - era * 146_097;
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
        let year = year_of_era + era * 400 + i64::from(month <= 2);
        let date = format!("{year:04}-{month:02}-{day:02}");
        if !with_clock {
            return date;
        }
        let (hour, minute, second) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
        format!("{date}T{hour:02}:{minute:02}:{second:02}Z")
    }

    /// Reads "YYYY-MM-DD" with an optional "THH:MM[:SS][Z]" (also after a space).
    fn parse(text: &str) -> Option<Timestamp> {
        let text = text.trim();
        let (date, clock) = match text.split_once(['T', ' ']) {
            Some((date, clock)) => (date, Some(clock.trim_end_matches('Z'))),
            None => (text, None),
        };
        let mut date = date.split('-').map(|part| part.parse::<i64>().ok());
        let (year, month, day) = (date.next()??, date.next()??, date.next()??);
        if date.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
            return None;
        }
        let mut seconds = 0;
        if let Some(clock) = clock {
            let parts: Vec<i64> = clock
                .split(':')
                .map(|part| part.parse().ok())
                .collect::<Option<_>>()?;
            let (&hour, &minute) = (parts.first()?, parts.get(1)?);
            let second = parts.get(2).copied().unwrap_or(0);
            if parts.len() > 3
                || hour > 23
                || minute > 59
                || second > 60
                || hour.min(minute).min(second) < 0
            {
                return None;
            }
            seconds = hour * 3600 + minute * 60 + second;
        }
        // Howard Hinnant's days_from_civil.
        let year = year - i64::from(month <= 2);
        let era = year.div_euclid(400);
        let year_of_era = year - era * 400;
        let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
        let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
        Some(Timestamp(
            (era * 146_097 + day_of_era - 719_468) * 86_400 + seconds,
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use arl_model::{AmigaModel, SettingKey, SettingValue};

    use super::*;
    use crate::safe_file::TempFolder;

    /// `metadata.md` 4.4.
    const EXAMPLE: &str = "\
# Written by Amiga Rocket Launcher. Format: Pegasus Frontend metadata file.
# Keys starting with x-arl- are specific to this launcher; other keys are standard Pegasus keys.
collection: Amiga
shortname: amiga
extensions: adf, adz, dms, ipf, lha, zip, 7z

game: Turrican II: The Final Fight
sort-by: Turrican 2
file: Turrican2_v1.4.lha
developer: Factor 5
publisher: Rainbow Arts
genre: Run and gun
tag: shooter, platform, horizontal
players: 1
release: 1991
rating: 88%
description: First paragraph …
  .
  Second paragraph …
assets.box_front: media/box_front.jpg
assets.titlescreen: media/titlescreen.png
assets.screenshot: media/screenshot-01.png
x-arl-genre: shooter/run-and-gun
x-arl-genre-source: openretro=platform,shooter,horizontal; launchbox=Shooter;Platform
x-arl-id-openretro: e3aa812b-7b9a-5c21-8bdd-bb3881e6f697
x-arl-id-hol: 1535, 1536
x-arl-id-lemon: 1081
x-arl-id-wikidata: Q2269628
x-arl-id-whdload: Turrican2
x-arl-sha1: Turrican2_v1.4.lha=<sha1>
x-arl-match: whdload 1.00
x-arl-emu: model=A500 chipset=OCS chip=512 slow=512 kickstart=1.3
x-arl-controls: F10 quits (WHDLoad). Space in title screen: music menu.
x-arl-review: Amiga Format 18 (Jan 1991), 76%, https://amr.abime.net/review_845
x-arl-source: name=openretro; year=openretro; description=launchbox; box_front=openretro
x-arl-fetched: 2026-12-16
";

    fn ids(texts: &[&str]) -> Vec<KnownId> {
        texts.iter().map(|text| KnownId((*text).into())).collect()
    }

    #[test]
    fn the_example_round_trips() {
        let file = PegasusFile::parse(EXAMPLE);
        assert_eq!(file.to_string(), EXAMPLE);
        assert_eq!(PegasusFile::parse(&file.to_string()), file);

        let game = file.games().next().unwrap();
        assert_eq!(file.games().count(), 1);
        assert_eq!(game.name(), "Turrican II: The Final Fight");
        assert_eq!(game.list("files"), ["Turrican2_v1.4.lha"]);
        assert_eq!(game.text("SORT-BY").as_deref(), Some("Turrican 2"));
        assert_eq!(
            game.text("description").as_deref(),
            Some("First paragraph …\nSecond paragraph …")
        );
        assert_eq!(game.text("rating").as_deref(), Some("88%"));
        assert_eq!(
            game.known_ids(),
            ids(&[
                "openretro:e3aa812b-7b9a-5c21-8bdd-bb3881e6f697",
                "hol:1535",
                "hol:1536",
                "lemon:1081",
                "wd:Q2269628",
                "whdload:Turrican2",
            ])
        );
        // "<sha1>" is a placeholder, not a hash.
        assert!(game.hashes().is_empty());
        assert_eq!(
            game.fetched()
                .map(|time| UtcTime::text(time, false))
                .as_deref(),
            Some("2026-12-16")
        );
        assert!(game.user_data().is_empty());
    }

    #[test]
    fn setting_what_is_there_changes_nothing() {
        let mut file = PegasusFile::parse(EXAMPLE);
        let game = file.games_mut().next().unwrap();
        let ids = game.known_ids();
        let fetched = game.fetched().unwrap();
        let description = game.text("description").unwrap();
        game.set_known_ids(&ids);
        game.set_user_data(&UserData::default());
        game.set_fetched(Timestamp(fetched.0 + 3600));
        game.set_text("description", &description);
        game.set_list("tag", &["shooter, platform, horizontal"]);
        game.remove("x-arl-not-there");
        assert_eq!(file.to_string(), EXAMPLE);
    }

    #[test]
    fn unknown_keys_and_their_order_survive_a_change() {
        let text = "\
# my own notes\r
collection: Amiga\r
launch: amiberry {file.path}\r
\r
game: Agony\r
x-scrape-source: SomeScraper\r
File: Agony.adf\r
x-arl-played: 2\r
x-mine:\r
    first line\r
# a comment inside the value\r
    second line\r
summary: Owl.\r
\r
# The next game\r
game: Lotus\r
x-arl-favourite: yes\r
";
        let mut file = PegasusFile::parse(text);
        let game = file.games_mut().next().unwrap();
        assert_eq!(game.list("x-mine"), ["first line", "second line"]);
        let mut data = game.user_data();
        assert_eq!(data.play_count, 2);
        data.play_count = 3;
        data.favourite = true;
        data.last_played = Some(Timestamp(1_765_885_445));
        game.set_user_data(&data);
        game.set_text("description", "One.\n\nTwo.");

        let expected = text.replace("x-arl-played: 2", "x-arl-played: 3").replace(
            "summary: Owl.\r\n",
            "summary: Owl.\r\n\
                 x-arl-favourite: yes\r\n\
                 x-arl-last-played: 2025-12-16T11:44:05Z\r\n\
                 description: One.\r\n  .\r\n  .\r\n  Two.\r\n",
        );
        assert_eq!(file.to_string(), expected);
        let game = PegasusFile::parse(&expected)
            .games()
            .next()
            .unwrap()
            .clone();
        assert_eq!(game.user_data(), data);
        assert_eq!(game.text("description").as_deref(), Some("One.\n\nTwo."));
        assert_eq!(game.list("file"), ["Agony.adf"]);
    }

    #[test]
    fn a_new_file_with_a_game() {
        let mut file = PegasusFile::new();
        let game = file.add_game("Agony");
        game.set_list("file", &["Agony_v1.1.lha"]);
        game.set_text("description", "A first line\nand a second.");
        game.set_known_ids(&ids(&["hol:4", "wd:Q1", "av:9", "hol:5"]));
        game.set_hashes(&[("Agony_v1.1.lha".into(), [0xab; 20])]);
        game.set_fetched(Timestamp(1_765_885_445));
        let game = file.add_game("Second");
        game.set_list("files", &["Disk 1.adf", "Disk 2.adf"]);

        let text = file.to_string();
        let expected = format!(
            "{}\ngame: Agony\n\
             file: Agony_v1.1.lha\n\
             description: A first line\n  .\n  and a second.\n\
             x-arl-id-hol: 4, 5\n\
             x-arl-id-wikidata: Q1\n\
             x-arl-id-amigavision: 9\n\
             x-arl-sha1: Agony_v1.1.lha={}\n\
             x-arl-fetched: 2025-12-16\n\
             \n\
             game: Second\n\
             files:\n  Disk 1.adf\n  Disk 2.adf\n",
            PegasusFile::new(),
            "ab".repeat(20)
        );
        assert_eq!(text, expected);

        let file = PegasusFile::parse(&text);
        let game = file.games().next().unwrap();
        assert_eq!(game.known_ids(), ids(&["hol:4", "hol:5", "wd:Q1", "av:9"]));
        assert_eq!(game.hashes(), [("Agony_v1.1.lha".to_owned(), [0xab; 20])]);
        assert_eq!(
            file.games().nth(1).unwrap().list("file"),
            ["Disk 1.adf", "Disk 2.adf"]
        );
    }

    #[test]
    fn known_ids_replace_and_remove_sites() {
        let mut file = PegasusFile::parse(EXAMPLE);
        let game = file.games_mut().next().unwrap();
        game.set_known_ids(&ids(&["hol:1535", "wd:Q2269628", "lemon:1082"]));
        assert_eq!(
            game.known_ids(),
            ids(&["hol:1535", "lemon:1082", "wd:Q2269628"])
        );
        let text = file.to_string();
        assert!(
            text.contains(
                "x-arl-id-hol: 1535\nx-arl-id-lemon: 1082\nx-arl-id-wikidata: Q2269628\n"
            )
        );
        assert!(!text.contains("x-arl-id-openretro"));
        assert!(!text.contains("x-arl-id-whdload"));
    }

    #[test]
    fn the_first_of_several_entries_is_replaced_and_the_others_removed() {
        let mut file = PegasusFile::parse("game: A\nfile: a.adf\ntag: x\nfiles:\n  b.adf\n");
        let game = file.games_mut().next().unwrap();
        assert_eq!(game.list("file"), ["a.adf", "b.adf"]);
        game.set_list("file", &["a.adf", "b.adf"]);
        assert_eq!(
            file.to_string(),
            "game: A\nfile: a.adf\ntag: x\nfiles:\n  b.adf\n"
        );
        let game = file.games_mut().next().unwrap();
        game.set_list("file", &["c.adf"]);
        assert_eq!(file.to_string(), "game: A\nfile: c.adf\ntag: x\n");
        let game = file.games_mut().next().unwrap();
        game.remove("FILE");
        game.remove("tag");
        assert_eq!(file.to_string(), "game: A\n");
    }

    #[test]
    fn text_merging_follows_pegasus() {
        let file = PegasusFile::parse(
            "game: A\ndescription:\n  wrapped\n  line\\nnext\n  .\n  end\nsummary: \\n",
        );
        let game = file.games().next().unwrap();
        assert_eq!(
            game.text("description").as_deref(),
            Some("wrapped line\nnext\nend")
        );
        assert_eq!(game.text("summary").as_deref(), Some("\n"));
        assert_eq!(game.text("players"), None);
    }

    #[test]
    fn lines_pegasus_cannot_read_are_kept() {
        let text = "  stray value\nno colon here\n: no key\ngame: A\n\tx-tab: kept\n";
        let file = PegasusFile::parse(text);
        assert_eq!(file.to_string(), text);
        let game = file.games().next().unwrap();
        assert_eq!(game.list("game"), ["A", "x-tab: kept"]);
        assert_eq!(game.entries().count(), 1);
    }

    #[test]
    fn a_new_entry_goes_after_the_last_entry_of_its_game() {
        let mut file = PegasusFile::parse("game: A\nfile: a.adf\n\n# B\ngame: B\nfile: b.adf\n");
        file.games_mut()
            .next()
            .unwrap()
            .set_text("x-arl-played", "1");
        assert_eq!(
            file.to_string(),
            "game: A\nfile: a.adf\nx-arl-played: 1\n\n# B\ngame: B\nfile: b.adf\n"
        );
    }

    #[test]
    fn read_and_write_a_file() {
        let folder = TempFolder::new();
        let path = folder.path().join(PegasusFile::NAME);
        assert_eq!(PegasusFile::read(&path).unwrap(), PegasusFile::new());

        let mut file = PegasusFile::new();
        file.add_game("Agony").set_user_data(&UserData {
            favourite: true,
            ..UserData::default()
        });
        file.write(&path).unwrap();
        assert_eq!(
            PegasusFile::read(&path).unwrap().to_string(),
            file.to_string()
        );
        assert_eq!(folder.names(), [PegasusFile::NAME]);
    }

    #[test]
    fn writers_of_one_file_take_turns_and_lose_no_change() {
        let folder = TempFolder::new();
        let path = folder.path().join(PegasusFile::NAME);
        let files = PegasusFiles::default();
        std::thread::scope(|scope| {
            for writer in 0..4 {
                let (files, path) = (&files, &path);
                scope.spawn(move || {
                    for round in 0..5 {
                        let title = format!("Game {writer}-{round}");
                        files
                            .update(path, |file| {
                                file.add_game(&title).set_user_data(&UserData {
                                    favourite: true,
                                    ..UserData::default()
                                })
                            })
                            .unwrap();
                    }
                });
            }
        });
        let file = PegasusFile::read(&path).unwrap();
        let mut titles: Vec<&str> = file.games().map(Group::name).collect();
        titles.sort();
        assert_eq!(titles.len(), 20, "{titles:?}");
        assert!(titles.windows(2).all(|pair| pair[0] != pair[1]));
        assert!(file.games().all(|game| game.user_data().favourite));
        assert_eq!(folder.names(), [PegasusFile::NAME]);
    }

    #[test]
    fn an_update_writes_only_a_change_and_deletes_a_bare_file() {
        let folder = TempFolder::new();
        let path = folder.path().join(PegasusFile::NAME);
        let files = PegasusFiles::default();
        files.update(&path, |_| ()).unwrap();
        assert!(
            folder.names().is_empty(),
            "nothing changed, nothing written"
        );
        files
            .update(&path, |file| {
                file.add_game("Agony").set_list("file", &["Agony.adf"])
            })
            .unwrap();
        let count = files.update(&path, |file| file.games().count()).unwrap();
        assert_eq!(count, 1);
        files.update(&path, |file| file.remove_game(0)).unwrap();
        assert!(folder.names().is_empty());
    }

    #[test]
    fn a_merged_group_keeps_its_own_entries() {
        let mut file = PegasusFile::parse(
            "game: Agony\nfile: Agony.adf\nx-arl-favourite: yes\ndeveloper: Art & Magic\n",
        );
        let mut other = PegasusFile::new();
        let block = other.add_game("Agony (1992)");
        block.set_list("files", &["Agony.adf", "Agony-2.adf"]);
        block.set_text("developer", "Art and Magic");
        file.games_mut().next().unwrap().merge(block);
        let merged = file.games().next().unwrap();
        assert_eq!(merged.name(), "Agony");
        assert_eq!(merged.list("files"), ["Agony.adf", "Agony-2.adf"]);
        assert_eq!(merged.text("developer").as_deref(), Some("Art and Magic"));
        assert!(merged.user_data().favourite);
    }

    #[test]
    fn latin_1_and_a_byte_order_mark_are_read() {
        let folder = TempFolder::new();
        let path = folder.path().join(PegasusFile::NAME);
        fs::write(&path, b"game: Sch\xf6ne Welt\n").unwrap();
        assert_eq!(
            PegasusFile::read(&path)
                .unwrap()
                .games()
                .next()
                .unwrap()
                .name(),
            "Schöne Welt"
        );
        fs::write(&path, "\u{feff}game: Schöne Welt\n").unwrap();
        let file = PegasusFile::read(&path).unwrap();
        assert_eq!(file.games().next().unwrap().name(), "Schöne Welt");
        assert_eq!(file.to_string(), "game: Schöne Welt\n");
    }

    #[test]
    fn user_data_round_trip() {
        let data = UserData {
            favourite: true,
            play_count: 12,
            last_played: Some(Timestamp(951_827_696)),
            added: Some(Timestamp(-86_399)),
            chosen: Some("Disk 1.adf".into()),
            settings: vec![
                (
                    "Disk: 1.adf".into(),
                    vec![(SettingKey::Model, SettingValue::Model(AmigaModel::A1200))],
                ),
                (
                    "Game.lha".into(),
                    vec![(SettingKey::Jit, SettingValue::Flag(true))],
                ),
            ],
        };
        let mut file = PegasusFile::new();
        file.add_game("A").set_user_data(&data);
        let text = file.to_string();
        assert!(text.contains("x-arl-last-played: 2000-02-29T12:34:56Z\n"));
        assert!(text.contains("\n  Disk: 1.adf: [[\"Model\",{\"Model\":\"A1200\"}]]\n"));
        assert!(text.contains("x-arl-added: 1969-12-31T00:00:01Z\n"));
        let mut file = PegasusFile::parse(&text);
        let game = file.games_mut().next().unwrap();
        assert_eq!(game.user_data(), data);
        game.set_user_data(&UserData::default());
        assert_eq!(
            file.to_string(),
            format!("{}\ngame: A\n", PegasusFile::new())
        );
    }

    #[test]
    fn a_file_without_its_games_is_bare_only_as_arl_starts_one() {
        let mut file = PegasusFile::new();
        file.add_game("A").set_list("file", &["A.adf"]);
        file.add_game("B")
            .add_written(&["media/B/boxFront.png", "media/B/boxFront.png"]);
        assert!(!file.is_bare());
        let removed = file.remove_game(1).unwrap();
        assert_eq!(removed.name(), "B");
        assert_eq!(removed.written(), ["media/B/boxFront.png"]);
        assert_eq!(file.remove_game(1), None);
        file.remove_game(0).unwrap();
        assert!(file.is_bare());

        let mut own = PegasusFile::parse("collection: Mine\ngame: A\nfile: A.adf\n");
        own.remove_game(0).unwrap();
        assert!(!own.is_bare());
    }

    #[test]
    fn times() {
        for (time, text) in [
            (0, "1970-01-01T00:00:00Z"),
            (951_782_400, "2000-02-29T00:00:00Z"),
            (1_765_885_445, "2025-12-16T11:44:05Z"),
            (4_107_542_399, "2100-02-28T23:59:59Z"),
        ] {
            assert_eq!(UtcTime::text(Timestamp(time), true), text);
            assert_eq!(UtcTime::parse(text), Some(Timestamp(time)));
        }
        assert_eq!(UtcTime::parse("2000-02-29"), Some(Timestamp(951_782_400)));
        assert_eq!(
            UtcTime::parse("2000-02-29 01:02"),
            Some(Timestamp(951_786_120))
        );
        for text in [
            "",
            "2000",
            "2000-13-01",
            "2000-01-01T25:00",
            "yesterday",
            "2000-01-01T1:2:3:4",
        ] {
            assert_eq!(UtcTime::parse(text), None, "{text}");
        }
    }
}
