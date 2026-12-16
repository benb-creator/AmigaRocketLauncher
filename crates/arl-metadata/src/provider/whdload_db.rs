//! Amiberry's `whdload_db.json`, read from the Amiberry installation: one entry per WHDLoad
//! archive with its SHA-1, slaves, hardware and pad mapping.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::SystemTime;

use arl_model::{
    Chipset, ControlDevice, ControlLine, Cpu, CpuSpeed, Credit, KnownId, MetadataRecord,
    PortDevice, ProviderId, SettingKey, SettingValue, Timestamp, VideoStandard,
};
use arl_net::WorkContext;
use serde_json::Value;

use crate::index::Reference;
use crate::{Clues, KnownGame, Provider, ProviderError};

/// Amiberry's WHDLoad database.
pub struct WhdloadDb {
    installs: Vec<Install>,
    by_sha1: HashMap<[u8; 20], usize>,
    /// By WHDLoad name as written.
    by_name: HashMap<String, Vec<usize>>,
    fetched: Timestamp,
    /// Where the data comes from, as the file says.
    address: String,
}

impl WhdloadDb {
    pub const ID: &'static str = "whdload-db";
    /// The file in a WHDBooter folder.
    pub const FILE: &'static str = "game-data/whdload_db.json";

    /// The database of the first WHDBooter folder that has one (the user's, which Amiberry keeps
    /// current, before the one it ships); empty when none can be read.
    pub fn open(whdboot: &[PathBuf]) -> WhdloadDb {
        let mut db = WhdloadDb {
            installs: Vec::new(),
            by_sha1: HashMap::new(),
            by_name: HashMap::new(),
            fetched: Timestamp(0),
            address: "https://github.com/BlitterStudio/amiberry-game-db".to_string(),
        };
        let Some((path, bytes)) = whdboot
            .iter()
            .map(|folder| folder.join(WhdloadDb::FILE))
            .find_map(|path| std::fs::read(&path).ok().map(|bytes| (path, bytes)))
        else {
            return db;
        };
        let value: Value = match serde_json::from_slice(&bytes) {
            Ok(value) => value,
            Err(error) => {
                log::warn!("{}: {error}", path.display());
                return db;
            }
        };
        db.fetched = std::fs::metadata(&path)
            .and_then(|data| data.modified())
            .ok()
            .and_then(|time| time.duration_since(SystemTime::UNIX_EPOCH).ok())
            .map_or(Timestamp(0), |since| Timestamp(since.as_secs() as i64));
        if let Some(source) = value["source"]
            .as_str()
            .filter(|source| source.starts_with("https://"))
        {
            db.address = source.to_string();
        }
        for install in value["games"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Install::parse)
        {
            let n = db.installs.len();
            if let Some(sha1) = install.sha1 {
                db.by_sha1.entry(sha1).or_insert(n);
            }
            db.by_name.entry(install.name.clone()).or_default().push(n);
            db.installs.push(install);
        }
        db
    }

    /// The installs for the reference index.
    pub fn references(&self) -> Vec<Reference> {
        self.installs.iter().map(Install::reference).collect()
    }
}

impl Provider for WhdloadDb {
    fn id(&self) -> ProviderId {
        ProviderId(WhdloadDb::ID.into())
    }

    fn credit(&self) -> Credit {
        Credit {
            provider: self.id(),
            name: "Amiberry WHDLoad database".to_string(),
            licence: None,
            address: Some(self.address.clone()),
        }
    }

    /// The entry of this very archive, else the game's newest install with the copy's slave,
    /// else its main install.
    fn record(
        &self,
        known: Option<&KnownGame>,
        clues: &Clues,
        _ctx: &dyn WorkContext,
    ) -> Result<Option<MetadataRecord>, ProviderError> {
        let by_hash = clues
            .hashes
            .iter()
            .filter_map(|hashes| hashes.sha1.as_ref())
            .find_map(|sha1| self.by_sha1.get(sha1).copied());
        let found = by_hash.or_else(|| {
            let names: Vec<&str> = known?
                .ids
                .iter()
                .filter_map(|id| id.0.strip_prefix("whdload:"))
                .collect();
            let installs: Vec<usize> = names
                .iter()
                .filter_map(|name| self.by_name.get(*name))
                .flatten()
                .copied()
                .collect();
            let slaves: Vec<&str> = clues
                .slaves
                .iter()
                .map(|slave| Reference::slave_name(slave))
                .collect();
            let newest = || installs.iter().rev().copied();
            let slave_fits = |n: &usize| {
                let slave = self.installs[*n].slave.as_deref();
                slave.is_some_and(|slave| {
                    slaves.iter().any(|other| other.eq_ignore_ascii_case(slave))
                })
            };
            let main = |n: &usize| {
                let folder = &self.installs[*n].folder;
                names.iter().any(|name| folder.eq_ignore_ascii_case(name))
            };
            newest()
                .find(slave_fits)
                .or_else(|| newest().find(main))
                .or_else(|| newest().next())
        });
        Ok(found.map(|n| self.installs[n].record(self.fetched)))
    }
}

/// One entry: a version of a WHDLoad install as one archive.
struct Install {
    /// The archive's file name without extension: "Turrican2_v2.3_0029".
    archive: String,
    /// The WHDLoad name: "Turrican2".
    name: String,
    title: String,
    /// The install folder: "Turrican2CDTV".
    folder: String,
    sha1: Option<[u8; 20]>,
    /// The name of the slave WHDBooter starts: "Turrican2CDTV".
    slave: Option<String>,
    settings: Vec<(SettingKey, SettingValue)>,
    devices: Vec<ControlDevice>,
    controls: Vec<ControlLine>,
}

impl Install {
    fn parse(game: &Value) -> Option<Install> {
        let archive = game["filename"]
            .as_str()
            .map(str::trim)
            .filter(|archive| !archive.is_empty())?;
        let name = Reference::whdload_name(archive).to_string();
        // "Pinball Fantasies [AGA] (NTSC)": the flags are the install's, not the title's.
        let title = Reference::clean_title(game["name"].as_str().unwrap_or(&name));

        let sha1 = game["sha1"].as_str().and_then(|text| {
            let text = text.trim();
            let mut sha1 = [0u8; 20];
            (text.len() == 40 && text.is_ascii()).then_some(())?;
            for (i, byte) in sha1.iter_mut().enumerate() {
                *byte = u8::from_str_radix(&text[2 * i..2 * i + 2], 16).ok()?;
            }
            Some(sha1)
        });

        let hardware = &game["hardware"];
        let mut settings = Vec::new();
        match hardware["chipset"]
            .as_str()
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("aga") => {
                settings.push((SettingKey::Chipset, SettingValue::Chipset(Chipset::Aga)))
            }
            Some("ecs") => {
                settings.push((SettingKey::Chipset, SettingValue::Chipset(Chipset::Ecs)))
            }
            _ => {}
        }
        let cpu = match hardware["cpu"].as_str() {
            Some("68000") => Some(Cpu::M68000),
            Some("68020") => Some(Cpu::M68020),
            Some("68030") => Some(Cpu::M68030),
            Some("68040" | "68060") => Some(Cpu::M68040),
            _ => None,
        };
        if let Some(cpu) = cpu {
            settings.push((SettingKey::Cpu, SettingValue::Cpu(cpu)));
        }
        if hardware["clock"].as_str() == Some("max") {
            settings.push((SettingKey::Speed, SettingValue::Speed(CpuSpeed::Fastest)));
        }
        if hardware["jit"].as_bool() == Some(true) {
            settings.push((SettingKey::Jit, SettingValue::Flag(true)));
        }
        if hardware["ntsc"].as_bool() == Some(true) {
            settings.push((SettingKey::Video, SettingValue::Video(VideoStandard::Ntsc)));
        }
        // Joysticks in both ports are WHDBooter's default; only the others say something.
        let mut devices = Vec::new();
        for (key, setting) in [("port0", SettingKey::Port0), ("port1", SettingKey::Port1)] {
            let port = match hardware[key].as_str() {
                Some("mouse") => PortDevice::Mouse,
                Some("cd32") => PortDevice::Cd32Pad,
                _ => continue,
            };
            settings.push((setting, SettingValue::Port(port)));
            if port == PortDevice::Cd32Pad && !devices.contains(&ControlDevice::Cd32Pad) {
                devices.push(ControlDevice::Cd32Pad);
            }
        }
        match hardware["primary_control"].as_str() {
            Some("mouse") => devices.insert(0, ControlDevice::Mouse),
            Some("joystick") => devices.insert(0, ControlDevice::Joystick),
            _ => {}
        }

        // "joyport1_amiberry_custom_none_b=Joy2 Up": pad button b gives the joystick's up.
        let controls = game["custom_controls"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter_map(|line| {
                let (key, action) = line.split_once('=')?;
                let (_, button) = key.split_once("_custom_")?;
                let button = button.strip_prefix("axis_").unwrap_or(button);
                let input = match button.split_once('_')? {
                    ("none", button) => button.to_string(),
                    (modifier, button) => format!("{modifier}+{button}"),
                };
                let action = action.trim();
                (!action.is_empty() && !input.is_empty()).then(|| ControlLine {
                    device: ControlDevice::Joystick,
                    input,
                    action: action.to_string(),
                })
            })
            .collect();

        Some(Install {
            archive: archive.to_string(),
            title: if title.is_empty() {
                name.clone()
            } else {
                title
            },
            folder: game["subpath"]
                .as_str()
                .unwrap_or_default()
                .trim()
                .to_string(),
            sha1,
            slave: game["slave_default"]
                .as_str()
                .map(|slave| Reference::slave_name(slave.trim()).to_string())
                .filter(|slave| !slave.is_empty()),
            settings,
            devices,
            controls,
            name,
        })
    }

    fn reference(&self) -> Reference {
        Reference {
            ids: vec![KnownId(format!("whdload:{}", self.name).into())],
            archive: Some(self.archive.clone()),
            install: (!self.folder.is_empty()).then(|| format!("{}/{}", self.name, self.folder)),
            title: self.title.clone(),
            hashes: self.sha1.into_iter().collect(),
            slaves: self
                .slave
                .iter()
                .chain([&self.folder, &self.name])
                .cloned()
                .collect(),
            ..Reference::default()
        }
    }

    fn record(&self, fetched: Timestamp) -> MetadataRecord {
        let mut record = MetadataRecord::new(ProviderId(WhdloadDb::ID.into()), fetched);
        record.title = Some(self.title.clone());
        record.settings = self.settings.clone();
        record.control_devices = self.devices.clone();
        record.controls = self.controls.clone();
        record.ids = vec![KnownId(format!("whdload:{}", self.name).into())];
        record
    }
}

#[cfg(test)]
mod tests {
    use arl_model::{Format, Hashes, ParsedName};
    use arl_testkit::StickTree;

    use super::*;
    use crate::index::tests::{Context, fixtures, sample, sha1};

    fn id(text: &str) -> KnownId {
        KnownId(text.into())
    }

    fn clues(hash: Option<&str>, slaves: &[&str]) -> Clues {
        Clues {
            name: ParsedName::default(),
            format: Format::Whdload,
            slaves: slaves.iter().map(|slave| slave.to_string()).collect(),
            hashes: vec![Hashes {
                sha1: hash.map(sha1),
                ..Hashes::default()
            }],
            embedded_ids: Vec::new(),
        }
    }

    #[test]
    fn entries_become_references() {
        let references = sample().1.references();
        assert_eq!(references.len(), 20);
        let cdtv = references
            .iter()
            .find(|reference| reference.archive.as_deref() == Some("Turrican2_v2.3_CDTV"))
            .unwrap();
        assert_eq!(cdtv.title, "Turrican 2");
        assert_eq!(cdtv.install.as_deref(), Some("Turrican2/Turrican2CDTV"));
        assert_eq!(cdtv.ids, [id("whdload:Turrican2")]);
        assert_eq!(
            cdtv.hashes,
            [sha1("816a655fedd98ffe0ee6b293b4b647c96fa711e1")]
        );
        assert!(cdtv.slaves.contains(&"Turrican2CDTV".to_string()));
    }

    #[test]
    fn the_first_folder_with_a_database_counts() {
        let folder = StickTree::new();
        folder.add_file("broken/game-data/whdload_db.json", b"{\"games\": [");
        let whdboot = fixtures().join("whdboot");
        assert_eq!(
            WhdloadDb::open(&[folder.path("none"), whdboot.clone()])
                .references()
                .len(),
            20
        );
        assert!(
            WhdloadDb::open(&[folder.path("broken"), whdboot])
                .references()
                .is_empty()
        );
        assert!(WhdloadDb::open(&[]).references().is_empty());
    }

    #[test]
    fn records_carry_hardware_and_controls() {
        let (_, db, _) = sample();
        let ctx = Context::new(&fixtures());
        let record = |hash: &str| {
            db.record(None, &clues(Some(hash), &[]), &ctx)
                .unwrap()
                .unwrap()
        };
        let has = |record: &MetadataRecord, key: SettingKey, value: SettingValue| {
            record.settings.contains(&(key, value))
        };

        let odyssey = record("ea0c89b220e3f6d0512b3f8e81959e76aa240c29");
        assert_eq!(odyssey.provider, ProviderId("whdload-db".into()));
        assert_eq!(odyssey.title.as_deref(), Some("Odyssey"));
        assert_eq!(odyssey.control_devices, [ControlDevice::Joystick]);
        let lines: Vec<(&str, &str)> = odyssey
            .controls
            .iter()
            .map(|line| (line.input.as_str(), line.action.as_str()))
            .collect();
        assert_eq!(
            lines,
            [
                ("b", "Joy2 Up"),
                ("x", "Help"),
                ("y", "Space"),
                ("start", "P")
            ]
        );
        assert!(
            odyssey
                .controls
                .iter()
                .all(|line| line.device == ControlDevice::Joystick)
        );

        let pinball = record("c3629c00d90cff7583c5e1b85ceb957696afc86e");
        assert_eq!(pinball.title.as_deref(), Some("Pinball Fntsies"));
        assert!(has(
            &pinball,
            SettingKey::Chipset,
            SettingValue::Chipset(Chipset::Aga)
        ));
        assert!(has(
            &pinball,
            SettingKey::Video,
            SettingValue::Video(VideoStandard::Ntsc)
        ));
        assert!(has(
            &pinball,
            SettingKey::Port1,
            SettingValue::Port(PortDevice::Cd32Pad)
        ));
        assert_eq!(
            pinball.control_devices,
            [ControlDevice::Joystick, ControlDevice::Cd32Pad]
        );

        let monkey = record("cca9d2dd5eceeb9a13ea2ae08d9125eb2e80267a");
        assert_eq!(monkey.control_devices, [ControlDevice::Mouse]);
        assert_eq!(
            monkey.settings,
            [(SettingKey::Port0, SettingValue::Port(PortDevice::Mouse))]
        );
        assert_eq!(monkey.controls.len(), 11);

        assert!(has(
            &record("dba82138915b03de5518bd4437602fb1add1ac70"),
            SettingKey::Cpu,
            SettingValue::Cpu(Cpu::M68030)
        ));
        assert!(has(
            &record("20d8f71c882860a4bc5151de436391cda6e2258d"),
            SettingKey::Speed,
            SettingValue::Speed(CpuSpeed::Fastest)
        ));
        assert!(has(
            &record("19dbbb154e494eba79f952d9bf73f7ac2f250ff4"),
            SettingKey::Jit,
            SettingValue::Flag(true)
        ));
        let off_road = record("8f0ea64bd198a7c529e8389b737a30f712bdd6a7");
        assert!(has(
            &off_road,
            SettingKey::Cpu,
            SettingValue::Cpu(Cpu::M68020)
        ));
        assert!(
            off_road
                .controls
                .iter()
                .any(|line| line.input == "b" && line.action == "Joy1 Up")
        );

        assert_eq!(
            db.record(None, &clues(None, &["Turrican2.slave"]), &ctx),
            Ok(None)
        );
    }

    #[test]
    fn a_known_game_gives_the_install_of_the_copy() {
        let (_, db, index) = sample();
        let ctx = Context::new(&fixtures());
        let turrican2 = index.get(&id("hol:1535"));
        let record = |slaves: &[&str]| {
            db.record(turrican2, &clues(None, slaves), &ctx)
                .unwrap()
                .unwrap()
        };
        let main = record(&[]);
        assert_eq!(main.title.as_deref(), Some("Turrican II - The Final Fight"));
        assert!(
            main.settings
                .contains(&(SettingKey::Port1, SettingValue::Port(PortDevice::Cd32Pad)))
        );
        assert_eq!(
            record(&["Turrican2CDTV/Turrican2CDTV.slave"])
                .title
                .as_deref(),
            Some("Turrican 2")
        );
        let aga = record(&["Turrican2AGA.slave"]);
        assert!(
            aga.settings
                .contains(&(SettingKey::Chipset, SettingValue::Chipset(Chipset::Aga)))
        );
        assert_eq!(aga.ids, [id("whdload:Turrican2")]);
    }
}
