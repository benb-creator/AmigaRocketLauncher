//! Cue sheet reader: the files and tracks of a CD image (CD32 and CDTV games with audio tracks).

use crate::text::Encoding;

/// A cue sheet: the files of a CD image and their tracks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CueSheet {
    pub files: Vec<CueFile>,
}

/// One `FILE` of a cue sheet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CueFile {
    /// As written, relative to the cue sheet's folder.
    pub name: String,
    pub tracks: Vec<CueTrack>,
}

/// One `TRACK` of a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CueTrack {
    pub number: u8,
    pub mode: TrackMode,
}

/// What a track holds and the size of its sectors as stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackMode {
    Audio,
    /// `MODE1/2048`, `MODE1/2352`.
    Mode1 {
        sector: u16,
    },
    /// `MODE2/2336`, `MODE2/2352`.
    Mode2 {
        sector: u16,
    },
    Other,
}

impl CueSheet {
    /// Reads a cue sheet in UTF-8, ISO-8859-1 or CP437. Lines it does not know are skipped; a
    /// `TRACK` before any `FILE` is dropped.
    pub fn parse(bytes: &[u8]) -> CueSheet {
        let text = Encoding::of(bytes).decode(bytes);
        let mut files: Vec<CueFile> = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            let (keyword, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
            let rest = rest.trim();
            if keyword.eq_ignore_ascii_case("FILE") {
                // FILE "name with spaces.bin" BINARY, or FILE name.bin BINARY
                let name = match rest.strip_prefix('"') {
                    Some(quoted) => quoted.split('"').next().unwrap_or(""),
                    None => rest
                        .rsplit_once(char::is_whitespace)
                        .map_or(rest, |(name, _)| name),
                };
                files.push(CueFile {
                    name: name.trim().to_string(),
                    tracks: Vec::new(),
                });
            } else if keyword.eq_ignore_ascii_case("TRACK") {
                let mut words = rest.split_whitespace();
                let number = words.next().and_then(|n| n.parse().ok());
                let mode = words.next().unwrap_or("").to_ascii_uppercase();
                let sector = |text: &str| text.parse().ok();
                let mode =
                    match mode.split_once('/') {
                        _ if mode == "AUDIO" => TrackMode::Audio,
                        Some(("MODE1", size)) => sector(size)
                            .map_or(TrackMode::Other, |sector| TrackMode::Mode1 { sector }),
                        Some(("MODE2", size)) => sector(size)
                            .map_or(TrackMode::Other, |sector| TrackMode::Mode2 { sector }),
                        _ => TrackMode::Other,
                    };
                if let (Some(file), Some(number)) = (files.last_mut(), number) {
                    file.tracks.push(CueTrack { number, mode });
                }
            }
        }
        CueSheet { files }
    }

    /// True if the sheet has at least one file with a track.
    pub fn is_valid(&self) -> bool {
        self.files.iter().any(|file| !file.tracks.is_empty())
    }

    /// True if the image has CD audio tracks, which makes it a CD game (`formats-and-storage.md` 1.4).
    pub fn has_audio(&self) -> bool {
        self.files
            .iter()
            .flat_map(|file| &file.tracks)
            .any(|track| track.mode == TrackMode::Audio)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_and_tracks_of_a_cd32_image() {
        let sheet = CueSheet::parse(
            b"REM generated\r\nFILE \"Game (CD32).bin\" BINARY\r\n  TRACK 01 MODE1/2352\r\n    INDEX 01 00:00:00\r\n  TRACK 02 AUDIO\r\n    PREGAP 00:02:00\r\n    INDEX 01 23:45:67\r\nFILE track03.wav WAVE\r\n  track 03 audio\r\n",
        );
        assert!(sheet.is_valid());
        assert!(sheet.has_audio());
        assert_eq!(sheet.files.len(), 2);
        assert_eq!(sheet.files[0].name, "Game (CD32).bin");
        assert_eq!(
            sheet.files[0].tracks,
            [
                CueTrack {
                    number: 1,
                    mode: TrackMode::Mode1 { sector: 2352 }
                },
                CueTrack {
                    number: 2,
                    mode: TrackMode::Audio
                },
            ]
        );
        assert_eq!(sheet.files[1].name, "track03.wav");
        assert_eq!(sheet.files[1].tracks[0].number, 3);
    }

    #[test]
    fn data_only_image_has_no_audio() {
        let sheet = CueSheet::parse(b"FILE game.bin BINARY\nTRACK 1 MODE2/2352\nTRACK 2 CDG\n");
        assert!(sheet.is_valid());
        assert!(!sheet.has_audio());
        assert_eq!(
            sheet.files[0].tracks[0].mode,
            TrackMode::Mode2 { sector: 2352 }
        );
        assert_eq!(sheet.files[0].tracks[1].mode, TrackMode::Other);
    }

    #[test]
    fn latin1_names_and_broken_sheets() {
        let sheet = CueSheet::parse(b"FILE \"Sp\xE4\xDF.bin\" BINARY\nTRACK 01 MODE1/2048\n");
        assert_eq!(sheet.files[0].name, "Späß.bin");
        assert!(!CueSheet::parse(b"TRACK 01 AUDIO\nnonsense").is_valid());
        assert!(!CueSheet::parse(b"").is_valid());
    }
}
