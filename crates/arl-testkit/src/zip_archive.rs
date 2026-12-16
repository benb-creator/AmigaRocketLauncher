//! `ZipBuilder`.

use std::io::{Cursor, Write};

use zip::write::{FileOptions, SimpleFileOptions};
use zip::{CompressionMethod, DateTime, ZipWriter};

/// Builds a ZIP archive with the `zip` crate; entries keep the order they were added in.
#[derive(Clone, Debug, Default)]
pub struct ZipBuilder {
    stored: bool,
    entries: Vec<(Vec<u8>, Option<Vec<u8>>)>,
}

impl ZipBuilder {
    /// Files are deflated unless `stored()` is set.
    pub fn new() -> ZipBuilder {
        ZipBuilder::default()
    }

    /// Stores files without compression.
    pub fn stored(mut self) -> ZipBuilder {
        self.stored = true;
        self
    }

    /// A file at `path` (with `/`); non-ASCII names get the UTF-8 flag.
    pub fn add_file(self, path: &str, data: &[u8]) -> ZipBuilder {
        self.add_file_raw(path.as_bytes(), data)
    }

    /// A file whose name is raw bytes, written without the UTF-8 flag unless they are UTF-8, as
    /// old tools wrote CP437 or ISO-8859-1 names.
    pub fn add_file_raw(mut self, path: &[u8], data: &[u8]) -> ZipBuilder {
        self.entries.push((path.to_vec(), Some(data.to_vec())));
        self
    }

    /// A folder entry; the `/` at the end is added.
    pub fn add_folder(mut self, path: &str) -> ZipBuilder {
        self.entries.push((path.as_bytes().to_vec(), None));
        self
    }

    pub fn build(&self) -> Vec<u8> {
        let method = if self.stored {
            CompressionMethod::Stored
        } else {
            CompressionMethod::Deflated
        };
        let options: SimpleFileOptions = FileOptions::default()
            .compression_method(method)
            .last_modified_time(DateTime::from_date_and_time(1994, 5, 1, 12, 0, 0).unwrap());
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, data) in &self.entries {
            match data {
                Some(data) => {
                    zip.start_file_with_options(options.name(name)).unwrap();
                    zip.write_all(data).unwrap();
                }
                None => zip
                    .add_directory(String::from_utf8_lossy(name), options)
                    .unwrap(),
            }
        }
        zip.finish().unwrap().into_inner()
    }
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use zip::ZipArchive;

    use super::*;

    fn read(zip: &mut ZipArchive<Cursor<Vec<u8>>>, index: usize) -> Vec<u8> {
        let mut data = Vec::new();
        zip.by_index(index).unwrap().read_to_end(&mut data).unwrap();
        data
    }

    #[test]
    fn zip_crate_reads_names_folders_and_content() {
        let adf = vec![7u8; 4000];
        let bytes = ZipBuilder::new()
            .add_folder("Game")
            .add_file("Game/Game (Disk 1).adf", &adf)
            .add_file("Liesmich.txt", b"Hallo")
            .build();
        assert!(bytes.starts_with(b"PK\x03\x04"));
        let mut zip = ZipArchive::new(Cursor::new(bytes)).unwrap();
        assert_eq!(zip.len(), 3);
        assert!(zip.by_index(0).unwrap().is_dir());
        assert_eq!(zip.by_index(0).unwrap().name().unwrap(), "Game/");
        let disk = zip.by_index(1).unwrap();
        assert_eq!(disk.name().unwrap(), "Game/Game (Disk 1).adf");
        assert_eq!(disk.compression(), CompressionMethod::Deflated);
        assert!(disk.compressed_size() < 4000);
        drop(disk);
        assert_eq!(read(&mut zip, 1), adf);
        assert_eq!(read(&mut zip, 2), b"Hallo");
    }

    #[test]
    fn stored_files_are_not_compressed() {
        let bytes = ZipBuilder::new()
            .stored()
            .add_file("a.adf", &[0u8; 1000])
            .build();
        let mut zip = ZipArchive::new(Cursor::new(bytes)).unwrap();
        let file = zip.by_index(0).unwrap();
        assert_eq!(file.compression(), CompressionMethod::Stored);
        assert_eq!(file.compressed_size(), 1000);
    }

    #[test]
    fn raw_names_keep_their_bytes_and_unicode_names_their_flag() {
        // "Müller.adf" in CP437 (ü = 0x81) and in UTF-8.
        let bytes = ZipBuilder::new()
            .add_file_raw(b"M\x81ller.adf", b"1")
            .add_file("Müller.adf", b"2")
            .build();
        let mut zip = ZipArchive::new(Cursor::new(bytes.clone())).unwrap();
        assert_eq!(zip.by_index(0).unwrap().name_raw(), b"M\x81ller.adf");
        assert_eq!(zip.by_index(1).unwrap().name().unwrap(), "Müller.adf");
        // General purpose flag bit 11 (UTF-8) in the local headers, at offset 6.
        let headers: Vec<usize> = bytes
            .windows(4)
            .enumerate()
            .filter(|(_, w)| *w == b"PK\x03\x04")
            .map(|(at, _)| at)
            .collect();
        assert_eq!(bytes[headers[0] + 7] & 0x08, 0);
        assert_eq!(bytes[headers[1] + 7] & 0x08, 0x08);
    }
}
