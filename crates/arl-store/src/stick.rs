//! The stick marker `/.arl/stick.json` and the identity rules (`formats-and-storage.md` 5.4).

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use arl_model::{StickId, Timestamp};
use serde::{Deserialize, Serialize};

use crate::StoreError;
use crate::safe_file::{SafeFile, read_existing};

/// The marker file that gives a stick its id; ARL writes it when it first sees a writable stick.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StickMarker {
    pub id: StickId,
    #[serde(default = "StickMarker::unknown_time")]
    pub created: Timestamp,
    /// The file-system serial of the volume the marker was written on; tells the original stick
    /// from a copy of its files.
    pub serial: Option<String>,
    #[serde(default)]
    pub label: String,
}

/// `stick.json` as stored.
#[derive(Serialize, Deserialize)]
struct MarkerFile {
    #[serde(default)]
    format: u32,
    #[serde(flatten)]
    marker: StickMarker,
}

impl StickMarker {
    /// The marker's place below the volume's root.
    pub const PATH: &'static str = ".arl/stick.json";

    /// A marker with a new random id (a version 4 UUID).
    pub fn new(serial: Option<String>, label: String, created: Timestamp) -> StickMarker {
        let mut id = [0u8; 16];
        if let Err(error) = getrandom::fill(&mut id) {
            // Unique enough for the few sticks of one person.
            log::warn!("no random numbers ({error}); the stick id comes from the time");
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |time| time.as_nanos());
            id = Fnv128::of(&[
                &nanos.to_le_bytes(),
                &std::process::id().to_le_bytes(),
                serial.as_deref().unwrap_or_default().as_bytes(),
                label.as_bytes(),
            ]);
        }
        id[6] = id[6] & 0x0f | 0x40;
        id[8] = id[8] & 0x3f | 0x80;
        StickMarker {
            id: StickId(id),
            created,
            serial,
            label,
        }
    }

    /// The marker of the volume mounted at `mount`; `None` when it has none.
    pub fn read(mount: &Path) -> Result<Option<StickMarker>, StoreError> {
        let Some(bytes) = read_existing(&mount.join(Self::PATH))? else {
            return Ok(None);
        };
        let file: MarkerFile = serde_json::from_slice(&bytes)?;
        Ok(Some(file.marker))
    }

    pub fn write(&self, mount: &Path) -> Result<(), StoreError> {
        let file = MarkerFile {
            format: 1,
            marker: self.clone(),
        };
        SafeFile::save_json(&mount.join(Self::PATH), &file)
    }

    fn unknown_time() -> Timestamp {
        Timestamp(0)
    }
}

/// A mounted volume as far as its identity depends on it; filled from the platform's volume info.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StickVolume {
    pub mount: PathBuf,
    pub label: String,
    pub serial: Option<String>,
    pub capacity: u64,
    pub read_only: bool,
}

/// The id of a mounted volume, with the marker it comes from; without a marker the id is derived
/// from the serial, label and capacity of a read-only volume.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StickIdentity {
    pub volume: StickVolume,
    pub id: StickId,
    pub marker: Option<StickMarker>,
}

impl StickIdentity {
    /// Writes a marker with this id on a volume that has none, so that it keeps the id.
    pub fn mark(&mut self, now: Timestamp) -> Result<(), StoreError> {
        if self.marker.is_some() {
            return Ok(());
        }
        let marker = StickMarker {
            id: self.id,
            created: now,
            serial: self.volume.serial.clone(),
            label: self.volume.label.clone(),
        };
        marker.write(&self.volume.mount)?;
        self.marker = Some(marker);
        Ok(())
    }

    /// Whether the volume is the one its marker was written on.
    fn is_original(&self) -> bool {
        match (&self.marker, &self.volume.serial) {
            (Some(marker), Some(serial)) => marker.serial.as_ref() == Some(serial),
            _ => false,
        }
    }
}

/// What `MountedSticks::add` decided.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mounted {
    pub stick: StickIdentity,
    /// A mounted copy of the new stick that had to give its id to it, with its new identity.
    pub displaced: Option<StickIdentity>,
}

/// The identities of the mounted volumes. Gives each newly mounted volume its id: the id of its
/// marker; else a new marker's when the volume is writable and marking is on; else one derived from
/// serial, label and capacity. Of two mounted volumes with one id (a copied stick), the one whose
/// serial matches the marker keeps the id, else the one mounted first; the other gets a new id.
#[derive(Debug)]
pub struct MountedSticks {
    sticks: Vec<StickIdentity>,
    marking: bool,
}

impl MountedSticks {
    /// Marking is on.
    pub fn new() -> MountedSticks {
        MountedSticks {
            sticks: Vec::new(),
            marking: true,
        }
    }

    /// Whether volumes without a marker get one; off, they get a derived id and are not written to.
    pub fn set_marking(&mut self, on: bool) {
        self.marking = on;
    }

    /// Identifies a volume that was just mounted. Reads its marker and writes one when needed, also
    /// on a displaced copy. Fails only when the marker cannot be read.
    pub fn add(&mut self, volume: StickVolume, now: Timestamp) -> Result<Mounted, StoreError> {
        self.remove(&volume.mount);
        let mut stick = match StickMarker::read(&volume.mount) {
            Ok(Some(marker)) => StickIdentity {
                volume,
                id: marker.id,
                marker: Some(marker),
            },
            Ok(None) => self.renewed(volume, now),
            Err(StoreError::Damaged(text)) => {
                log::warn!("damaged stick marker on {}: {text}", volume.mount.display());
                self.renewed(volume, now)
            }
            Err(error) => return Err(error),
        };
        let mut displaced = None;
        if let Some(place) = self.sticks.iter().position(|other| other.id == stick.id) {
            if stick.is_original() && !self.sticks[place].is_original() {
                let copy = self.sticks.remove(place);
                let renewed = self.renewed(copy.volume, now);
                self.sticks.push(renewed.clone());
                displaced = Some(renewed);
            } else {
                stick = self.renewed(stick.volume, now);
            }
        }
        self.sticks.push(stick.clone());
        Ok(Mounted { stick, displaced })
    }

    /// Forgets the volume mounted at `mount`.
    pub fn remove(&mut self, mount: &Path) -> Option<StickIdentity> {
        let place = self
            .sticks
            .iter()
            .position(|stick| stick.volume.mount == mount)?;
        Some(self.sticks.remove(place))
    }

    /// A new identity for a volume: a new marker, or a derived id when no marker is to be written.
    fn renewed(&self, volume: StickVolume, now: Timestamp) -> StickIdentity {
        if self.marking && !volume.read_only {
            let marker = StickMarker::new(volume.serial.clone(), volume.label.clone(), now);
            match marker.write(&volume.mount) {
                Ok(()) => {
                    return StickIdentity {
                        volume,
                        id: marker.id,
                        marker: Some(marker),
                    };
                }
                Err(error) => log::warn!(
                    "writing the stick marker on {} failed: {error}",
                    volume.mount.display()
                ),
            }
        }
        // Identical read-only copies are numbered: the second gets the next id.
        let serial = volume.serial.as_deref().unwrap_or_default();
        let id = (0u32..)
            .map(|copy| {
                let mut id = Fnv128::of(&[
                    serial.as_bytes(),
                    volume.label.as_bytes(),
                    &volume.capacity.to_le_bytes(),
                    &copy.to_le_bytes(),
                ]);
                // A version 8 UUID: never equal to the random ids of markers.
                id[6] = id[6] & 0x0f | 0x80;
                id[8] = id[8] & 0x3f | 0x80;
                StickId(id)
            })
            .find(|id| self.sticks.iter().all(|stick| stick.id != *id))
            .expect("an id that is free");
        StickIdentity {
            volume,
            id,
            marker: None,
        }
    }
}

impl Default for MountedSticks {
    fn default() -> MountedSticks {
        MountedSticks::new()
    }
}

/// FNV-1a with 128 bits; stable across versions, so derived ids stay the same.
struct Fnv128;

impl Fnv128 {
    /// The hash of the parts, each ended by a zero byte so that ("ab", "c") differs from ("a", "bc").
    fn of(parts: &[&[u8]]) -> [u8; 16] {
        const BASIS: u128 = 0x6c62272e07bb014262b821756295c58d;
        const PRIME: u128 = 0x0000000001000000000000000000013b;
        let mut hash = BASIS;
        for byte in parts.iter().flat_map(|part| part.iter().chain(&[0])) {
            hash = (hash ^ u128::from(*byte)).wrapping_mul(PRIME);
        }
        hash.to_be_bytes()
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::safe_file::TempFolder;

    const NOW: Timestamp = Timestamp(1_765_843_200);

    fn volume(folder: &TempFolder, name: &str, serial: &str) -> StickVolume {
        let mount = folder.path().join(name);
        fs::create_dir_all(&mount).unwrap();
        StickVolume {
            mount,
            label: "GAMES".into(),
            serial: Some(serial.into()),
            capacity: 32_000_000_000,
            read_only: false,
        }
    }

    fn marker_id(volume: &StickVolume) -> StickId {
        StickMarker::read(&volume.mount).unwrap().unwrap().id
    }

    #[test]
    fn a_new_marker_has_a_version_4_uuid() {
        let one = StickMarker::new(None, String::new(), NOW);
        let two = StickMarker::new(None, String::new(), NOW);
        assert_ne!(one.id, two.id);
        let text = one.id.to_string();
        assert_eq!(&text[14..15], "4");
        assert!(matches!(&text[19..20], "8" | "9" | "a" | "b"));
    }

    #[test]
    fn marker_file_round_trip() {
        let folder = TempFolder::new();
        let marker = StickMarker::new(Some("1A2B-3C4D".into()), "GAMES".into(), NOW);
        marker.write(folder.path()).unwrap();
        assert_eq!(
            StickMarker::read(folder.path()).unwrap(),
            Some(marker.clone())
        );

        let text = fs::read_to_string(folder.path().join(".arl/stick.json")).unwrap();
        let json: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(json["format"], 1);
        assert_eq!(json["id"], marker.id.to_string());
        assert_eq!(json["created"], 1_765_843_200);
        assert_eq!(json["serial"], "1A2B-3C4D");
        assert_eq!(json["label"], "GAMES");
    }

    #[test]
    fn a_marker_by_hand_or_of_a_later_version_is_read() {
        let folder = TempFolder::new();
        fs::create_dir(folder.path().join(".arl")).unwrap();
        let text =
            r#"{ "format": 2, "id": "6F1C2A3B-0D4E-4F5A-8B6C-7D8E9FA0B1C2", "colour": "red" }"#;
        fs::write(folder.path().join(".arl/stick.json"), text).unwrap();
        let marker = StickMarker::read(folder.path()).unwrap().unwrap();
        assert_eq!(
            marker.id.to_string(),
            "6f1c2a3b-0d4e-4f5a-8b6c-7d8e9fa0b1c2"
        );
        assert_eq!(marker.serial, None);
        assert_eq!(marker.created, Timestamp(0));
    }

    #[test]
    fn a_marker_without_id_is_damaged() {
        let folder = TempFolder::new();
        fs::create_dir(folder.path().join(".arl")).unwrap();
        fs::write(
            folder.path().join(".arl/stick.json"),
            r#"{ "id": "nonsense" }"#,
        )
        .unwrap();
        assert!(matches!(
            StickMarker::read(folder.path()),
            Err(StoreError::Damaged(_))
        ));
        assert_eq!(StickMarker::read(&folder.path().join("none")), Ok(None));
    }

    #[test]
    fn a_writable_stick_gets_a_marker_once() {
        let folder = TempFolder::new();
        let mut sticks = MountedSticks::new();
        let first = sticks.add(volume(&folder, "a", "AAAA-0001"), NOW).unwrap();
        let marker = first.stick.marker.clone().unwrap();
        assert_eq!(marker.serial.as_deref(), Some("AAAA-0001"));
        assert_eq!(marker.label, "GAMES");
        assert_eq!(marker.created, NOW);
        assert_eq!(marker_id(&first.stick.volume), first.stick.id);
        assert_eq!(first.displaced, None);

        // Pulled out and plugged in again, also with another label: the same id.
        let mount = first.stick.volume.mount.clone();
        assert!(sticks.remove(&mount).is_some());
        let mut again = volume(&folder, "a", "AAAA-0001");
        again.label = "RENAMED".into();
        let second = sticks.add(again, Timestamp(NOW.0 + 60)).unwrap();
        assert_eq!(second.stick.id, first.stick.id);
        assert_eq!(second.stick.marker, Some(marker));
    }

    #[test]
    fn without_marking_a_stick_is_not_written_until_marked() {
        let folder = TempFolder::new();
        let mut sticks = MountedSticks::new();
        sticks.set_marking(false);
        let stick = volume(&folder, "a", "AAAA-0001");
        let mut mounted = sticks.add(stick.clone(), NOW).unwrap().stick;
        assert_eq!(mounted.marker, None);
        assert_eq!(StickMarker::read(&stick.mount).unwrap(), None);

        // Chosen by the user: the marker keeps the derived id, also when marking is on again.
        let id = mounted.id;
        mounted.mark(NOW).unwrap();
        assert_eq!(marker_id(&stick), id);
        sticks.remove(&stick.mount);
        sticks.set_marking(true);
        assert_eq!(sticks.add(stick, NOW).unwrap().stick.id, id);
    }

    #[test]
    fn a_damaged_marker_is_replaced() {
        let folder = TempFolder::new();
        let stick = volume(&folder, "a", "AAAA-0001");
        fs::create_dir(stick.mount.join(".arl")).unwrap();
        fs::write(stick.mount.join(".arl/stick.json"), b"{ \"id\": ").unwrap();
        let mounted = MountedSticks::new().add(stick, NOW).unwrap();
        assert_eq!(marker_id(&mounted.stick.volume), mounted.stick.id);
    }

    #[test]
    fn a_read_only_stick_gets_a_derived_id() {
        let folder = TempFolder::new();
        let mut stick = volume(&folder, "a", "AAAA-0001");
        stick.read_only = true;
        let mut sticks = MountedSticks::new();
        let first = sticks.add(stick.clone(), NOW).unwrap();
        assert_eq!(first.stick.marker, None);
        assert!(!stick.mount.join(".arl").exists());
        assert_eq!(&first.stick.id.to_string()[14..15], "8");

        sticks.remove(&stick.mount);
        assert_eq!(
            sticks.add(stick.clone(), NOW).unwrap().stick.id,
            first.stick.id
        );
        sticks.remove(&stick.mount);
        let mut other = stick.clone();
        other.capacity += 1;
        assert_ne!(sticks.add(other, NOW).unwrap().stick.id, first.stick.id);

        // Two identical read-only copies mounted together still get two ids.
        let mut copy = volume(&folder, "b", "AAAA-0001");
        copy.read_only = true;
        sticks.remove(&stick.mount);
        let one = sticks.add(stick, NOW).unwrap().stick.id;
        let two = sticks.add(copy, NOW).unwrap().stick.id;
        assert_ne!(one, two);
    }

    #[test]
    fn a_read_only_stick_with_a_marker_keeps_its_id() {
        let folder = TempFolder::new();
        let mut stick = volume(&folder, "a", "AAAA-0001");
        let marker = StickMarker::new(Some("AAAA-0001".into()), "GAMES".into(), NOW);
        marker.write(&stick.mount).unwrap();
        stick.read_only = true;
        assert_eq!(
            MountedSticks::new().add(stick, NOW).unwrap().stick.id,
            marker.id
        );
    }

    #[test]
    fn a_copy_mounted_after_the_original_gets_a_new_id() {
        let folder = TempFolder::new();
        let original = volume(&folder, "a", "AAAA-0001");
        let copy = volume(&folder, "b", "BBBB-0002");
        let mut sticks = MountedSticks::new();
        let id = sticks.add(original.clone(), NOW).unwrap().stick.id;
        // The user copied all files, the marker too.
        fs::create_dir(copy.mount.join(".arl")).unwrap();
        fs::copy(
            original.mount.join(StickMarker::PATH),
            copy.mount.join(StickMarker::PATH),
        )
        .unwrap();

        let mounted = sticks.add(copy.clone(), NOW).unwrap();
        assert_ne!(mounted.stick.id, id);
        assert_eq!(mounted.displaced, None);
        let marker = StickMarker::read(&copy.mount).unwrap().unwrap();
        assert_eq!(marker.id, mounted.stick.id);
        assert_eq!(marker.serial.as_deref(), Some("BBBB-0002"));
        assert_eq!(marker_id(&original), id);
    }

    #[test]
    fn the_original_takes_its_id_back_from_a_copy_mounted_first() {
        let folder = TempFolder::new();
        let original = volume(&folder, "a", "AAAA-0001");
        let copy = volume(&folder, "b", "BBBB-0002");
        let marker = StickMarker::new(Some("AAAA-0001".into()), "GAMES".into(), NOW);
        marker.write(&original.mount).unwrap();
        marker.write(&copy.mount).unwrap();
        let mut sticks = MountedSticks::new();

        // Alone, the copy has the marker's id: a serial alone does not change an id.
        assert_eq!(sticks.add(copy.clone(), NOW).unwrap().stick.id, marker.id);
        let mounted = sticks.add(original.clone(), NOW).unwrap();
        assert_eq!(mounted.stick.id, marker.id);
        let displaced = mounted.displaced.unwrap();
        assert_eq!(displaced.volume.mount, copy.mount);
        assert_ne!(displaced.id, marker.id);
        assert_eq!(marker_id(&copy), displaced.id);
        assert_eq!(marker_id(&original), marker.id);

        // Both stay known under their ids.
        assert_eq!(sticks.remove(&copy.mount).unwrap().id, displaced.id);
        assert_eq!(sticks.remove(&original.mount).unwrap().id, marker.id);
    }

    #[test]
    fn of_two_copies_with_one_serial_the_first_keeps_the_id() {
        // A copy made by an imager has the serial too.
        let folder = TempFolder::new();
        let first = volume(&folder, "a", "AAAA-0001");
        let second = volume(&folder, "b", "AAAA-0001");
        let marker = StickMarker::new(Some("AAAA-0001".into()), "GAMES".into(), NOW);
        marker.write(&first.mount).unwrap();
        marker.write(&second.mount).unwrap();
        let mut sticks = MountedSticks::new();

        assert_eq!(sticks.add(first, NOW).unwrap().stick.id, marker.id);
        let mounted = sticks.add(second.clone(), NOW).unwrap();
        assert_ne!(mounted.stick.id, marker.id);
        assert_eq!(mounted.displaced, None);
        assert_eq!(marker_id(&second), mounted.stick.id);
    }

    #[test]
    fn a_read_only_copy_gets_a_derived_id() {
        let folder = TempFolder::new();
        let original = volume(&folder, "a", "AAAA-0001");
        let mut copy = volume(&folder, "b", "BBBB-0002");
        let marker = StickMarker::new(Some("AAAA-0001".into()), "GAMES".into(), NOW);
        marker.write(&original.mount).unwrap();
        marker.write(&copy.mount).unwrap();
        copy.read_only = true;
        let mut sticks = MountedSticks::new();

        sticks.add(original, NOW).unwrap();
        let mounted = sticks.add(copy.clone(), NOW).unwrap();
        assert_ne!(mounted.stick.id, marker.id);
        assert_eq!(mounted.stick.marker, None);
        assert_eq!(marker_id(&copy), marker.id);
    }

    #[test]
    fn derived_ids_are_stable() {
        // Changing this hash changes the ids of all read-only sticks. FNV-1a 128 of "a" and the
        // zero byte that ends each part.
        assert_eq!(
            Fnv128::of(&[b"a"]),
            0x0880954519ab1be95aa0733055b70e0c_u128.to_be_bytes()
        );
    }
}
