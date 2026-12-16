//! AmigaVision's `titles.csv` (MIT): one row per WHDLoad install or archive of a game, demo or
//! disk magazine, with dates, companies, players, category, hardware and ids.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::SystemTime;

use arl_model::{
    AmigaModel, Chipset, ControlDevice, Cpu, Credit, Kind, KnownId, Language, MetadataRecord,
    PartialDate, Players, PortDevice, ProviderId, SettingKey, SettingValue, Text, Timestamp,
    VideoStandard, Year,
};
use arl_net::{Request, WorkContext};

use crate::index::Reference;
use crate::{Clues, KnownGame, Provider, ProviderError};

/// The AmigaVision game database.
pub struct AmigaVision {
    titles: RwLock<Arc<Titles>>,
    /// Where `refresh` keeps what it fetched, for the next start.
    saved: PathBuf,
}

impl AmigaVision {
    pub const ID: &'static str = "amigavision";
    /// The name of the shipped snapshot in `data/db/` and of the refreshed copy.
    pub const FILE: &'static str = "amigavision-titles.csv";
    const ADDRESS: &'static str =
        "https://raw.githubusercontent.com/amigavision/AmigaVision/main/data/db/titles.csv";

    /// The newer of the shipped snapshot and the copy an earlier `refresh` saved; no titles when
    /// neither can be read.
    pub fn open(snapshot: &Path, saved: PathBuf) -> AmigaVision {
        let modified = |path: &Path| {
            std::fs::metadata(path)
                .and_then(|data| data.modified())
                .ok()
        };
        let mut files = [snapshot, saved.as_path()];
        if modified(&saved) > modified(snapshot) {
            files.reverse();
        }
        let titles = files
            .iter()
            .find_map(|path| {
                let bytes = std::fs::read(path).ok()?;
                let fetched = modified(path).map_or(Timestamp(0), AmigaVision::timestamp);
                Titles::parse(&bytes, fetched)
                    .inspect_err(|error| log::warn!("{}: {error}", path.display()))
                    .ok()
            })
            .unwrap_or_default();
        AmigaVision {
            titles: RwLock::new(Arc::new(titles)),
            saved,
        }
    }

    fn timestamp(time: SystemTime) -> Timestamp {
        Timestamp(
            time.duration_since(SystemTime::UNIX_EPOCH)
                .map_or(0, |since| since.as_secs() as i64),
        )
    }

    fn titles(&self) -> Arc<Titles> {
        self.titles
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// The rows for the reference index; the versions each game prefers first, so that they give
    /// its title, and of them those without a note in brackets ("Superfrog (Intro)").
    pub fn references(&self) -> Vec<Reference> {
        let titles = self.titles();
        let mut rows: Vec<&Title> = titles.rows.iter().collect();
        rows.sort_by_key(|row| (!row.is_preferred(), row.title.contains(['(', '['])));
        rows.into_iter().map(Title::reference).collect()
    }
}

impl Provider for AmigaVision {
    fn id(&self) -> ProviderId {
        ProviderId(AmigaVision::ID.into())
    }

    fn credit(&self) -> Credit {
        Credit {
            provider: self.id(),
            name: "AmigaVision".to_string(),
            licence: Some("MIT".to_string()),
            address: Some("https://github.com/amigavision/AmigaVision".to_string()),
        }
    }

    /// Fetches the current file; conditional through the HTTP cache.
    fn refresh(&self, ctx: &dyn WorkContext) -> Result<(), ProviderError> {
        ctx.checkpoint()?;
        let response = ctx.http().get(&Request::new(AmigaVision::ADDRESS))?;
        if response.status == 304 {
            return Ok(());
        }
        let titles = Titles::parse(&response.body, AmigaVision::timestamp(SystemTime::now()))?;
        if let Some(folder) = self.saved.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let part = self.saved.with_extension("part");
        std::fs::write(&part, &response.body)?;
        std::fs::rename(&part, &self.saved)?;
        *self
            .titles
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Arc::new(titles);
        Ok(())
    }

    /// The row of the game that fits the copy best: same slave, chipset and language, else the
    /// version AmigaVision prefers.
    fn record(
        &self,
        known: Option<&KnownGame>,
        clues: &Clues,
        _ctx: &dyn WorkContext,
    ) -> Result<Option<MetadataRecord>, ProviderError> {
        let Some(known) = known else {
            return Ok(None);
        };
        let titles = self.titles();
        let slaves: Vec<&str> = clues
            .slaves
            .iter()
            .map(|slave| Reference::slave_name(slave))
            .collect();
        let fit = |row: &Title| {
            let slave = row.slave.as_deref().map(Reference::slave_name);
            (
                slave.is_some_and(|slave| {
                    slaves.iter().any(|other| other.eq_ignore_ascii_case(slave))
                }),
                clues
                    .name
                    .chipset
                    .is_some_and(|chipset| (chipset == Chipset::Aga) == row.aga),
                row.languages
                    .iter()
                    .any(|language| clues.name.languages.contains(language)),
                row.is_preferred(),
            )
        };
        let best = known
            .ids
            .iter()
            .filter_map(|id| id.0.strip_prefix("av:"))
            .filter_map(|id| titles.by_id.get(id))
            .map(|&n| &titles.rows[n])
            .rev()
            .max_by_key(|row| fit(row));
        Ok(best.map(|row| row.record(titles.fetched)))
    }
}

/// The rows of one `titles.csv`.
struct Titles {
    rows: Vec<Title>,
    by_id: HashMap<String, usize>,
    fetched: Timestamp,
}

impl Default for Titles {
    fn default() -> Titles {
        Titles {
            rows: Vec::new(),
            by_id: HashMap::new(),
            fetched: Timestamp(0),
        }
    }
}

impl Titles {
    fn parse(bytes: &[u8], fetched: Timestamp) -> Result<Titles, ProviderError> {
        let text = String::from_utf8_lossy(bytes);
        let mut records = records(&text, ';').into_iter();
        let header = records.next().unwrap_or_default();
        let columns: HashMap<&str, usize> = header
            .iter()
            .enumerate()
            .map(|(i, name)| (name.trim(), i))
            .collect();
        if !columns.contains_key("id") || !columns.contains_key("title") {
            return Err(ProviderError::Format(
                "titles.csv without id and title".to_string(),
            ));
        }
        let mut titles = Titles {
            fetched,
            ..Titles::default()
        };
        for record in records {
            if let Some(row) = Title::parse(&record, &columns) {
                titles
                    .by_id
                    .entry(row.id.clone())
                    .or_insert(titles.rows.len());
                titles.rows.push(row);
            }
        }
        if titles.rows.is_empty() {
            return Err(ProviderError::Format("titles.csv without rows".to_string()));
        }
        Ok(titles)
    }
}

/// One row: a version of a game, demo or disk magazine.
#[derive(Debug)]
struct Title {
    id: String,
    title: String,
    /// The row of the version AmigaVision prefers, when this is another one.
    preferred: Option<String>,
    redundant: bool,
    /// "OCS", "AGA/020", "CD32", "OCS/MT-32" …
    hardware: String,
    aga: bool,
    /// 1 NTSC, 2 PAL at 60 Hz, 3 tall pixels at 50 Hz.
    ntsc: u8,
    /// 1 CD32 pad, 2 two sticks.
    gamepad: u8,
    lightgun: bool,
    note: Option<String>,
    date: Option<PartialDate>,
    languages: Vec<Language>,
    developer: Option<String>,
    publisher: Option<String>,
    players: Option<Players>,
    /// "Turrican2/Turrican2.slave".
    slave: Option<String>,
    /// "game/Turrican2_v2.3_0029.lha".
    archive: Option<String>,
    kind: Kind,
    genres: Vec<String>,
    hol: Option<u32>,
    lemon: Option<u32>,
    demozoo: Option<u32>,
    pouet: Option<u32>,
}

impl Title {
    fn parse(record: &[String], columns: &HashMap<&str, usize>) -> Option<Title> {
        let field = |name: &str| {
            columns
                .get(name)
                .and_then(|&i| record.get(i))
                .map_or("", |field| field.trim())
        };
        let text = |name: &str| {
            Some(field(name))
                .filter(|text| !text.is_empty())
                .map(str::to_string)
        };
        let number = |name: &str| field(name).parse::<u32>().ok().filter(|&n| n > 0);
        let flag = |name: &str| field(name).parse::<u8>().unwrap_or(0);
        let id = text("id")?;
        let title = text("title")?;
        let genres: Vec<String> = field("subcategory")
            .split(',')
            .map(str::trim)
            .filter(|genre| !genre.is_empty())
            .map(str::to_string)
            .collect();
        let kind = match field("category") {
            "Game" => Kind::Game,
            _ if id.starts_with("mags") || genres.iter().any(|genre| genre == "Disk Magazine") => {
                Kind::DiskMagazine
            }
            "Demo" => Kind::Demo,
            _ if id.starts_with("demo") => Kind::Demo,
            _ => Kind::Game,
        };
        Some(Title {
            preferred: text("preferred_version"),
            redundant: flag("redundant") > 0,
            hardware: field("hardware").to_string(),
            aga: flag("aga") > 0
                || field("hardware").starts_with("AGA")
                || field("hardware").starts_with("CD32"),
            ntsc: flag("ntsc"),
            gamepad: flag("gamepad"),
            lightgun: flag("lightgun") > 0,
            note: text("note"),
            date: Title::date(field("release_date")),
            languages: field("language")
                .split(',')
                .filter_map(Title::language)
                .collect(),
            developer: text("developer"),
            publisher: text("publisher"),
            players: Title::players(field("players")),
            slave: text("slave_path"),
            archive: text("archive_path"),
            kind,
            genres,
            hol: number("hol_id"),
            lemon: number("lemon_id"),
            demozoo: number("demozoo_id"),
            pouet: number("pouet_id"),
            id,
            title,
        })
    }

    /// "1991", "1994-01", "1994-01-15".
    fn date(text: &str) -> Option<PartialDate> {
        let mut parts = text.split('-').map(|part| part.trim().parse::<u16>().ok());
        let year = parts
            .next()
            .flatten()
            .filter(|year| (1950..=2100).contains(year))?;
        let month = parts
            .next()
            .flatten()
            .filter(|month| (1..=12).contains(month));
        let day = month
            .and(parts.next().flatten())
            .filter(|day| (1..=31).contains(day));
        Some(PartialDate {
            year: Year(year),
            month: month.map(|m| m as u8),
            day: day.map(|d| d as u8),
        })
    }

    /// "1 Player", "2 Players (Taking Turns)", "1-2 Players", "8 Players (2 Simultaneously)".
    fn players(text: &str) -> Option<Players> {
        let count = text
            .split_whitespace()
            .next()?
            .split('-')
            .filter_map(|n| n.parse::<u32>().ok())
            .max()?;
        let lower = text.to_lowercase();
        match count {
            0 => None,
            1 => Some(Players::One),
            2 if lower.contains("turns") || lower.contains("alternating") => {
                Some(Players::TwoInTurns)
            }
            2 => Some(Players::TwoTogether),
            _ => Some(Players::ThreeOrMore),
        }
    }

    fn language(name: &str) -> Option<Language> {
        const CODES: [(&str, &str); 21] = [
            ("English", "en"),
            ("German", "de"),
            ("French", "fr"),
            ("Italian", "it"),
            ("Spanish", "es"),
            ("Polish", "pl"),
            ("Danish", "da"),
            ("Swedish", "sv"),
            ("Finnish", "fi"),
            ("Czech", "cs"),
            ("Dutch", "nl"),
            ("Greek", "el"),
            ("Croatian", "hr"),
            ("Norwegian", "no"),
            ("Japanese", "ja"),
            ("Hungarian", "hu"),
            ("Portuguese", "pt"),
            ("Russian", "ru"),
            ("Turkish", "tr"),
            ("Slovak", "sk"),
            ("Slovenian", "sl"),
        ];
        let name = name.trim();
        CODES
            .iter()
            .find(|(known, _)| known.eq_ignore_ascii_case(name))
            .and_then(|(_, code)| Language::parse(code))
    }

    fn is_preferred(&self) -> bool {
        self.preferred.is_none() && !self.redundant
    }

    /// The WHDLoad name and install folder, for WHDLoad installs only.
    fn install(&self) -> Option<(&str, &str)> {
        let folder = self
            .slave
            .as_deref()?
            .split('/')
            .next()
            .filter(|folder| !folder.is_empty())?;
        Some((Reference::whdload_name(self.archive.as_deref()?), folder))
    }

    fn ids(&self) -> Vec<KnownId> {
        let mut ids = vec![KnownId(format!("av:{}", self.id).into())];
        for (site, number) in [
            ("hol", self.hol),
            ("lemon", self.lemon),
            ("demozoo", self.demozoo),
            ("pouet", self.pouet),
        ] {
            if let Some(number) = number {
                ids.push(KnownId(format!("{site}:{number}").into()));
            }
        }
        if let Some((name, _)) = self.install() {
            ids.push(KnownId(format!("whdload:{name}").into()));
        }
        ids
    }

    fn reference(&self) -> Reference {
        let mut ids = self.ids();
        if let Some(preferred) = &self.preferred {
            ids.push(KnownId(format!("av:{preferred}").into()));
        }
        let install = self.install();
        let slaves = self.slave.iter().cloned().chain(
            install
                .iter()
                .flat_map(|(name, folder)| [folder.to_string(), name.to_string()]),
        );
        let archive = self.archive.as_deref().map(|archive| {
            let name = archive.rsplit('/').next().unwrap_or(archive);
            name.rsplit_once('.')
                .map_or(name, |(stem, _)| stem)
                .to_string()
        });
        Reference {
            ids,
            archive,
            install: install.map(|(name, folder)| format!("{name}/{folder}")),
            title: self.title.clone(),
            year: self.date.map(|date| date.year),
            publisher: self.publisher.clone(),
            developer: self.developer.clone(),
            hashes: Vec::new(),
            slaves: slaves.collect(),
        }
    }

    /// Hints for the emulator: chipset or machine, CPU, NTSC, CD32 pad.
    fn settings(&self) -> Vec<(SettingKey, SettingValue)> {
        let mut settings = Vec::new();
        let mut parts = self.hardware.split('/');
        match parts.next().unwrap_or_default() {
            "CD32" => settings.push((SettingKey::Model, SettingValue::Model(AmigaModel::Cd32))),
            "CDTV" => settings.push((SettingKey::Model, SettingValue::Model(AmigaModel::Cdtv))),
            "ECS" => settings.push((SettingKey::Chipset, SettingValue::Chipset(Chipset::Ecs))),
            _ if self.aga => {
                settings.push((SettingKey::Chipset, SettingValue::Chipset(Chipset::Aga)))
            }
            _ => {}
        }
        let cpu = parts.find_map(|part| match part {
            "020" => Some(Cpu::M68020),
            "030" => Some(Cpu::M68030),
            "040" | "060" => Some(Cpu::M68040),
            _ => None,
        });
        if let Some(cpu) = cpu {
            settings.push((SettingKey::Cpu, SettingValue::Cpu(cpu)));
        }
        if matches!(self.ntsc, 1 | 2) {
            settings.push((SettingKey::Video, SettingValue::Video(VideoStandard::Ntsc)));
        }
        match self.gamepad {
            1 => settings.push((SettingKey::Port1, SettingValue::Port(PortDevice::Cd32Pad))),
            2 => settings.push((SettingKey::Port0, SettingValue::Port(PortDevice::Joystick))),
            _ => {}
        }
        settings
    }

    fn record(&self, fetched: Timestamp) -> MetadataRecord {
        let mut record = MetadataRecord::new(ProviderId(AmigaVision::ID.into()), fetched);
        record.title = Some(self.title.clone());
        record.date = self.date;
        record.developer = self.developer.clone();
        record.publisher = self.publisher.clone();
        record.players = self.players;
        record.languages = self.languages.clone();
        record.kind = Some(self.kind);
        record.genre_labels = self.genres.clone();
        record.instructions = self.note.as_ref().map(|note| Text {
            language: None,
            text: note.clone(),
            licence: Some("MIT".to_string()),
            address: None,
        });
        if self.gamepad == 1 || self.hardware.starts_with("CD32") {
            record.control_devices.push(ControlDevice::Cd32Pad);
        }
        if self.gamepad == 2 {
            record.control_devices.push(ControlDevice::Joystick);
        }
        if self.lightgun {
            record.control_devices.push(ControlDevice::LightGun);
        }
        record.settings = self.settings();
        record.ids = self.ids();
        record
    }
}

/// The records of a separated text: fields may be quoted ("a;b", "say ""hi""", line breaks).
fn records(text: &str, separator: char) -> Vec<Vec<String>> {
    let mut records = Vec::new();
    let mut record = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            '"' if quoted => quoted = false,
            '"' if field.is_empty() => quoted = true,
            _ if quoted => field.push(c),
            '\r' => {}
            '\n' => {
                record.push(std::mem::take(&mut field));
                if record.iter().any(|field| !field.is_empty()) {
                    records.push(std::mem::take(&mut record));
                }
                record.clear();
            }
            _ if c == separator => record.push(std::mem::take(&mut field)),
            _ => field.push(c),
        }
    }
    record.push(field);
    if record.iter().any(|field| !field.is_empty()) {
        records.push(record);
    }
    records
}

#[cfg(test)]
mod tests {
    use arl_formats::FileName;
    use arl_model::{Format, Hashes};
    use arl_net::HttpError;
    use arl_testkit::StickTree;

    use super::*;
    use crate::index::tests::{Context, fixtures, sample};

    fn id(text: &str) -> KnownId {
        KnownId(text.into())
    }

    fn clues(file: &str, slaves: &[&str]) -> Clues {
        Clues {
            name: FileName::parse(file).name,
            format: Format::Whdload,
            slaves: slaves.iter().map(|slave| slave.to_string()).collect(),
            hashes: vec![Hashes::default()],
            embedded_ids: Vec::new(),
        }
    }

    fn snapshot() -> PathBuf {
        fixtures().join("amigavision/titles.csv")
    }

    #[test]
    fn rows_become_references() {
        let references = sample().0.references();
        assert_eq!(references.len(), 38);
        let find = |av: &str| {
            let at = references
                .iter()
                .position(|reference| reference.ids[0] == id(av))
                .unwrap();
            (at, &references[at])
        };
        let (main, turrican2) = find("av:game--turrican2--turrican2");
        assert_eq!(turrican2.archive.as_deref(), Some("Turrican2_v2.3_0029"));
        assert_eq!(turrican2.install.as_deref(), Some("Turrican2/Turrican2"));
        for other in ["hol:1535", "lemon:1081", "whdload:Turrican2"] {
            assert!(turrican2.ids.contains(&id(other)));
        }
        assert_eq!(turrican2.year, Some(Year(1991)));
        // Other versions name the one AmigaVision prefers, and come after it.
        let (cdtv, version) = find("av:game--turrican2cdtv--turrican2cdtv");
        assert!(version.ids.contains(&id("av:game--turrican2--turrican2")));
        assert!(main < cdtv);
        // A game that is no WHDLoad install has no WHDLoad name.
        let (_, notwhdl) = find("av:game-notwhdl--monkeyisland2aga");
        assert_eq!(notwhdl.install, None);
        assert!(!notwhdl.ids.iter().any(|id| id.0.starts_with("whdload:")));
    }

    #[test]
    fn the_record_is_of_the_version_that_fits_the_copy() {
        let (amigavision, _, index) = sample();
        let ctx = Context::new(&fixtures());
        let turrican2 = index.get(&id("hol:1535"));
        let record = |clues: &Clues| amigavision.record(turrican2, clues, &ctx).unwrap().unwrap();

        let preferred = record(&clues("Turrican2.lha", &[]));
        assert_eq!(preferred.provider, ProviderId("amigavision".into()));
        assert_eq!(
            preferred.title.as_deref(),
            Some("Turrican II: The Final Fight")
        );
        assert_eq!(
            preferred.date,
            Some(PartialDate {
                year: Year(1991),
                month: None,
                day: None
            })
        );
        assert_eq!(preferred.developer.as_deref(), Some("Factor 5"));
        assert_eq!(preferred.publisher.as_deref(), Some("Rainbow Arts"));
        assert_eq!(preferred.players, Some(Players::One));
        assert_eq!(preferred.kind, Some(Kind::Game));
        assert_eq!(preferred.genre_labels, ["Platform"]);
        assert_eq!(preferred.languages, [Language::parse("en").unwrap()]);
        assert_eq!(preferred.control_devices, [ControlDevice::Cd32Pad]);
        assert_eq!(
            preferred.settings,
            [(SettingKey::Port1, SettingValue::Port(PortDevice::Cd32Pad))]
        );
        assert!(preferred.ids.contains(&id("hol:1535")));

        let cdtv = record(&clues("Turrican2_v2.3_CDTV.lha", &["Turrican2CDTV.slave"]));
        assert!(cdtv.ids.contains(&id("hol:1536")));
        assert!(
            cdtv.settings
                .contains(&(SettingKey::Model, SettingValue::Model(AmigaModel::Cdtv)))
        );

        let mut aga = clues("Turrican 2.lha", &[]);
        aga.name.chipset = Some(Chipset::Aga);
        let aga = record(&aga);
        assert_eq!(aga.date.map(|date| date.year), Some(Year(2022)));
        assert!(
            aga.settings
                .contains(&(SettingKey::Chipset, SettingValue::Chipset(Chipset::Aga)))
        );

        // Games that AmigaVision does not list have no record.
        assert_eq!(
            amigavision.record(
                index.get(&id("whdload:Agony")),
                &clues("Agony.lha", &[]),
                &ctx
            ),
            Ok(None)
        );
        assert_eq!(
            amigavision.record(None, &clues("Turrican2.lha", &[]), &ctx),
            Ok(None)
        );
    }

    #[test]
    fn values_are_read_with_care() {
        let (amigavision, _, index) = sample();
        let ctx = Context::new(&fixtures());
        let record = |known: &str| {
            amigavision
                .record(index.get(&id(known)), &clues("", &[]), &ctx)
                .unwrap()
                .unwrap()
        };
        let pinball = record("av:game--pinballfntsiescd32--pinballfntsiescd32");
        assert_eq!(pinball.players, Some(Players::ThreeOrMore));
        assert_eq!(
            pinball.settings,
            [(SettingKey::Model, SettingValue::Model(AmigaModel::Cd32))]
        );
        assert_eq!(
            pinball.instructions.unwrap().text,
            "HELP/F11 or R1/L1: switch to second table set"
        );

        let dune = record("av:game--dune2ntsc--dune2ntsc");
        let codes: Vec<String> = dune.languages.iter().map(Language::to_string).collect();
        assert_eq!(codes, ["en", "de", "fr"]);
        assert_eq!(
            dune.settings,
            [(SettingKey::Video, SettingValue::Video(VideoStandard::Ntsc))]
        );
        assert_eq!(
            dune.instructions.unwrap().text,
            "Also known as \"The Battle for Arrakis\""
        );
        let vikings = record("av:game--lostvikings--lostvikings");
        assert_eq!(
            vikings.instructions.unwrap().text,
            "DEL switches characters; F10 to exit"
        );

        assert_eq!(
            record("av:demo--copperslave--copperslave").kind,
            Some(Kind::Demo)
        );
        let magazine = record("av:mags--42issue1aga--42issue1aga");
        assert_eq!(magazine.kind, Some(Kind::DiskMagazine));
        assert_eq!(
            magazine.date,
            Some(PartialDate {
                year: Year(1994),
                month: Some(4),
                day: None
            })
        );
        assert_eq!(
            record("av:game--lotus2--lotus2").players,
            Some(Players::TwoTogether)
        );

        assert_eq!(
            Title::players("2 Players (Taking Turns)"),
            Some(Players::TwoInTurns)
        );
        assert_eq!(Title::players("1-2 Players"), Some(Players::TwoTogether));
        assert_eq!(Title::players("0"), None);
        assert_eq!(Title::players(""), None);
        assert_eq!(
            Title::date("1994-13"),
            Some(PartialDate {
                year: Year(1994),
                month: None,
                day: None
            })
        );
        assert_eq!(Title::date("199x"), None);
    }

    #[test]
    fn quoted_fields_are_read() {
        let text = "a;\"b;c\";\"say \"\"hi\"\"\"\r\nx;\"two\nlines\";\n\n";
        assert_eq!(
            records(text, ';'),
            [vec!["a", "b;c", "say \"hi\""], vec!["x", "two\nlines", ""]]
        );
    }

    #[test]
    fn refresh_fetches_the_file_and_keeps_it() {
        let folder = StickTree::new();
        let mut csv = std::fs::read(snapshot()).unwrap();
        csv.extend_from_slice(b"game--new--new;A New Game;;;;OCS;;0;;;;;;;;;;2026;;English;;;1;;v1.0;New/New.slave;game/New_v1.0.lha;Game;Puzzle;;;;\n");
        folder.add_file("titles.csv", &csv);
        folder.add_file(
            "answers.txt",
            format!("{} titles.csv\n", AmigaVision::ADDRESS).as_bytes(),
        );
        let saved = folder.path("cache/amigavision-titles.csv");
        let amigavision = AmigaVision::open(&snapshot(), saved.clone());
        assert_eq!(amigavision.references().len(), 38);

        amigavision.refresh(&Context::new(folder.root())).unwrap();
        assert_eq!(amigavision.references().len(), 39);
        assert_eq!(std::fs::read(&saved).unwrap(), csv);
        // The next start reads the newer copy.
        assert_eq!(
            AmigaVision::open(&snapshot(), saved.clone())
                .references()
                .len(),
            39
        );

        // A failed fetch or a damaged file keeps what there is.
        folder.add_file("damaged.csv", b"<html>not the file</html>");
        folder.add_file(
            "answers.txt",
            format!("{} damaged.csv\n", AmigaVision::ADDRESS).as_bytes(),
        );
        assert!(matches!(
            amigavision.refresh(&Context::new(folder.root())),
            Err(ProviderError::Format(_))
        ));
        folder.add_file(
            "answers.txt",
            format!("{} !offline\n", AmigaVision::ADDRESS).as_bytes(),
        );
        assert_eq!(
            amigavision.refresh(&Context::new(folder.root())),
            Err(ProviderError::Http(HttpError::Offline))
        );
        assert_eq!(amigavision.references().len(), 39);
        assert_eq!(std::fs::read(&saved).unwrap(), csv);

        assert!(
            AmigaVision::open(&folder.path("missing.csv"), folder.path("missing too.csv"))
                .references()
                .is_empty()
        );
    }
}
