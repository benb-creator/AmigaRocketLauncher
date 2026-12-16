//! M3U playlist reader: the disks of a multi-disk game in order (`formats-and-storage.md` 1.5).

use crate::text::Encoding;

/// An M3U playlist.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Playlist {
    /// The listed files as written, with `/` as separator, relative to the playlist's folder.
    pub entries: Vec<String>,
}

impl Playlist {
    /// Reads a playlist in UTF-8 (`.m3u8`), ISO-8859-1 or CP437. Comments (`#…`) and empty lines
    /// are skipped.
    pub fn parse(bytes: &[u8]) -> Playlist {
        let text = Encoding::of(bytes).decode(bytes);
        let entries = text
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .map(|line| {
                let line = line.replace('\\', "/");
                line.strip_prefix("./").map_or(line.clone(), str::to_string)
            })
            .collect();
        Playlist { entries }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_in_order_without_comments() {
        let playlist = Playlist::parse(
            b"#EXTM3U\r\n#EXTINF:-1,Disk 1\r\nGame (Disk 1 of 2).adf\r\n\r\n  ./disks\\Game (Disk 2 of 2).adf  \r\n",
        );
        assert_eq!(
            playlist.entries,
            ["Game (Disk 1 of 2).adf", "disks/Game (Disk 2 of 2).adf"]
        );
    }

    #[test]
    fn latin1_and_utf8_names() {
        assert_eq!(Playlist::parse(b"K\xF6nig.adf\n").entries, ["König.adf"]);
        assert_eq!(
            Playlist::parse("\u{FEFF}König.adf\n".as_bytes()).entries,
            ["König.adf"]
        );
        assert!(Playlist::parse(b"").entries.is_empty());
    }
}
