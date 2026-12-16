//! `ARL/state/state.dat` (`stick-catalog.md` 8): what the user did on the THEA1200. The front end
//! writes it; ARL on the PC reads it when it prepares the stick again.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use arl_model::Timestamp;

use crate::StoreError;

/// The state file of a stick.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StickState {
    /// `created` of the catalog it was written with; none for an empty state.
    pub catalog: Option<Timestamp>,
    /// The number of the last start: every start of a game gets the next.
    pub last_start: u32,
    pub session: Session,
    /// One per game the user started or changed there.
    pub games: Vec<StateGame>,
}

/// Where the user was.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Session {
    pub tree: u16,
    /// None at the top of the tree.
    pub category: Option<u16>,
    /// Inside the "All" tile of that category.
    pub all: bool,
    /// On the details page, else in the Library.
    pub details: bool,
    pub focused_category: Option<u16>,
    /// The id of the focused game.
    pub focused_game: Option<u32>,
}

/// What happened to one game on the stick.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StateGame {
    pub id: u32,
    /// The number of its last start; none when never started there.
    pub last_start: Option<u32>,
    pub starts: u16,
    /// Set when the favourite was changed there.
    pub favourite: Option<bool>,
    /// 0 fine, else WHDLoad's return code (255 for more).
    pub result: u8,
    /// Which of its launch records started last, counted from 0.
    pub launch: Option<u8>,
}

impl StickState {
    /// The folder of the state files, relative to the stick root.
    pub const FOLDER: &'static str = "ARL/state";
    const MAGIC: &'static [u8; 4] = b"ARLS";
    const MAJOR: u16 = 1;
    const MINOR: u16 = 0;
    const HEADER_SIZE: usize = 32;
    const SESSION_SIZE: usize = 16;
    const GAME_SIZE: usize = 16;
    /// Seconds from 1970 to the Amiga's epoch, 1978-01-01.
    const AMIGA_EPOCH: i64 = 252_460_800;

    /// The state in `folder`: `state.dat` if it is sound, else `state.new` (the front end writes
    /// it first and renames it), else an empty state. Never an error: the state is a convenience.
    pub fn read(folder: &Path) -> StickState {
        ["state.dat", "state.new"]
            .iter()
            .find_map(|name| StickState::parse(&fs::read(folder.join(name)).ok()?))
            .unwrap_or_default()
    }

    /// Removes the state files from `folder`, once ARL on the PC has taken them into its library.
    pub fn remove(folder: &Path) -> Result<(), StoreError> {
        for name in ["state.dat", "state.new"] {
            match fs::remove_file(folder.join(name)) {
                Err(error) if error.kind() != ErrorKind::NotFound => return Err(error.into()),
                _ => {}
            }
        }
        Ok(())
    }

    /// A sound file: magic, major version, size and checksum fit. Fields and records of a later
    /// minor version are passed over.
    fn parse(bytes: &[u8]) -> Option<StickState> {
        let word = |at: usize| u16::from_be_bytes([bytes[at], bytes[at + 1]]);
        let long = |at: usize| u32::from_be_bytes(bytes[at..at + 4].try_into().expect("4 bytes"));
        if bytes.len() < Self::HEADER_SIZE
            || !bytes.starts_with(Self::MAGIC)
            || word(4) != Self::MAJOR
            || long(8) as usize != bytes.len()
            || long(12) != Self::checksum(bytes)
        {
            return None;
        }
        let (session_size, game_size) = (usize::from(word(24)), usize::from(word(26)));
        let count = long(28) as usize;
        let games_at = Self::HEADER_SIZE + session_size;
        if session_size < Self::SESSION_SIZE
            || game_size < Self::GAME_SIZE
            || count
                .checked_mul(game_size)
                .is_none_or(|size| games_at + size > bytes.len())
        {
            return None;
        }
        let session = &bytes[Self::HEADER_SIZE..];
        let at = |value: u16| Some(value).filter(|&value| value != 0xFFFF);
        let session_word = |at: usize| u16::from_be_bytes([session[at], session[at + 1]]);
        Some(StickState {
            catalog: Some(Timestamp(Self::AMIGA_EPOCH + i64::from(long(16)))),
            last_start: long(20),
            session: Session {
                tree: session_word(0),
                category: at(session_word(2)),
                all: session[4] == 1,
                details: session[5] == 1,
                focused_category: at(session_word(6)),
                focused_game: Some(u32::from_be_bytes(session[8..12].try_into().ok()?))
                    .filter(|&id| id != 0),
            },
            games: (bytes[games_at..].chunks_exact(game_size).take(count))
                .map(|record| StateGame {
                    id: u32::from_be_bytes([record[0], record[1], record[2], record[3]]),
                    last_start: Some(u32::from_be_bytes([
                        record[4], record[5], record[6], record[7],
                    ]))
                    .filter(|&start| start != 0),
                    starts: u16::from_be_bytes([record[8], record[9]]),
                    favourite: (record[10] & 1 != 0).then_some(record[10] & 2 != 0),
                    result: record[11],
                    launch: Some(record[12]).filter(|&launch| launch != 255),
                })
                .collect(),
        })
    }

    /// The file as the front end writes it.
    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(
            Self::HEADER_SIZE + Self::SESSION_SIZE + self.games.len() * Self::GAME_SIZE,
        );
        bytes.extend(Self::MAGIC);
        bytes.extend(Self::MAJOR.to_be_bytes());
        bytes.extend(Self::MINOR.to_be_bytes());
        bytes.extend([0; 8]); // size and checksum, below
        let created = self.catalog.map_or(0, |created| {
            (created.0 - Self::AMIGA_EPOCH).clamp(0, u32::MAX.into()) as u32
        });
        bytes.extend(created.to_be_bytes());
        bytes.extend(self.last_start.to_be_bytes());
        bytes.extend((Self::SESSION_SIZE as u16).to_be_bytes());
        bytes.extend((Self::GAME_SIZE as u16).to_be_bytes());
        bytes.extend((self.games.len() as u32).to_be_bytes());
        let session = &self.session;
        bytes.extend(session.tree.to_be_bytes());
        bytes.extend(session.category.unwrap_or(0xFFFF).to_be_bytes());
        bytes.extend([u8::from(session.all), u8::from(session.details)]);
        bytes.extend(session.focused_category.unwrap_or(0xFFFF).to_be_bytes());
        bytes.extend(session.focused_game.unwrap_or(0).to_be_bytes());
        bytes.extend([0; 4]);
        for game in &self.games {
            bytes.extend(game.id.to_be_bytes());
            bytes.extend(game.last_start.unwrap_or(0).to_be_bytes());
            bytes.extend(game.starts.to_be_bytes());
            bytes.extend([
                game.favourite
                    .map_or(0, |favourite| 1 | u8::from(favourite) << 1),
                game.result,
                game.launch.unwrap_or(255),
                0,
                0,
                0,
            ]);
        }
        let size = bytes.len() as u32;
        bytes[8..12].copy_from_slice(&size.to_be_bytes());
        let checksum = Self::checksum(&bytes);
        bytes[12..16].copy_from_slice(&checksum.to_be_bytes());
        bytes
    }

    /// The sum of all bytes from offset 16, modulo 2³².
    fn checksum(bytes: &[u8]) -> u32 {
        (bytes[16..].iter()).fold(0u32, |sum, &byte| sum.wrapping_add(u32::from(byte)))
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn sample() -> StickState {
        StickState {
            catalog: Some(Timestamp(1_797_379_200)),
            last_start: 3,
            session: Session {
                tree: 2,
                category: Some(4),
                all: false,
                details: true,
                focused_category: None,
                focused_game: Some(103),
            },
            games: vec![
                StateGame {
                    id: 103,
                    last_start: Some(3),
                    starts: 2,
                    favourite: Some(false),
                    result: 0,
                    launch: Some(1),
                },
                StateGame {
                    id: 106,
                    last_start: Some(1),
                    starts: 1,
                    favourite: None,
                    result: 109,
                    launch: Some(0),
                },
                StateGame {
                    id: 101,
                    favourite: Some(true),
                    ..StateGame::default()
                },
            ],
        }
    }

    struct Folder(PathBuf);

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn folder(name: &str) -> Folder {
        let path = std::env::temp_dir().join(format!("arl-state-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Folder(path)
    }

    fn fixture() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../amiga/tests/fixtures/state/state.dat")
    }

    /// The C tests read the sample of the repository; `ARL_WRITE_FIXTURES=1` writes it anew.
    #[test]
    fn sample_is_the_fixture_of_the_c_tests() {
        if std::env::var_os("ARL_WRITE_FIXTURES").is_some() {
            fs::create_dir_all(fixture().parent().unwrap()).unwrap();
            fs::write(fixture(), sample().encode()).unwrap();
        }
        assert!(fs::read(fixture()).unwrap() == sample().encode());
    }

    #[test]
    fn read_back_equal() {
        let folder = folder("round-trip");
        fs::write(folder.0.join("state.dat"), sample().encode()).unwrap();
        assert_eq!(StickState::read(&folder.0), sample());
    }

    #[test]
    fn removed_once_taken_in() {
        let folder = folder("removed");
        fs::write(folder.0.join("state.dat"), sample().encode()).unwrap();
        fs::write(folder.0.join("state.new"), sample().encode()).unwrap();
        StickState::remove(&folder.0).unwrap();
        assert_eq!(StickState::read(&folder.0), StickState::default());
        StickState::remove(&folder.0).unwrap();
    }

    #[test]
    fn torn_file_falls_back_to_the_new_one() {
        let folder = folder("torn");
        let bytes = sample().encode();
        fs::write(folder.0.join("state.dat"), &bytes[..40]).unwrap();
        let newer = StickState {
            last_start: 4,
            ..sample()
        };
        fs::write(folder.0.join("state.new"), newer.encode()).unwrap();
        assert_eq!(StickState::read(&folder.0), newer);
    }

    #[test]
    fn unsound_files_give_an_empty_state() {
        let folder = folder("unsound");
        assert_eq!(StickState::read(&folder.0), StickState::default());
        let mut bytes = sample().encode();
        bytes[40] ^= 1;
        fs::write(folder.0.join("state.dat"), &bytes).unwrap();
        assert_eq!(StickState::read(&folder.0), StickState::default());
        let mut major = sample().encode();
        major[5] = 2;
        fs::write(folder.0.join("state.dat"), &major).unwrap();
        assert_eq!(StickState::read(&folder.0), StickState::default());
    }

    /// Longer records and a longer session block of a later minor version are passed over.
    #[test]
    fn reads_a_later_minor_version() {
        let bytes = sample().encode();
        let mut later = bytes[..32].to_vec();
        later[24..26].copy_from_slice(&20u16.to_be_bytes());
        later[26..28].copy_from_slice(&18u16.to_be_bytes());
        later.extend(&bytes[32..48]);
        later.extend([0xAB; 4]);
        for record in bytes[48..].as_chunks::<16>().0 {
            later.extend(record);
            later.extend([0xCD; 2]);
        }
        let size = later.len() as u32;
        later[8..12].copy_from_slice(&size.to_be_bytes());
        let checksum = StickState::checksum(&later);
        later[12..16].copy_from_slice(&checksum.to_be_bytes());
        assert_eq!(StickState::parse(&later), Some(sample()));
    }
}
