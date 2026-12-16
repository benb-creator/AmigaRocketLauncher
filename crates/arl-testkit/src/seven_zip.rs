//! `SevenZipBuilder`.

use std::io::Cursor;

use sevenz_rust2::{
    ArchiveEntry, ArchiveWriter, EncoderConfiguration, EncoderMethod, SourceReader,
};

/// Builds a 7z archive with the `sevenz-rust2` crate: LZMA2, one block per file unless `solid()`;
/// folders come before the files.
#[derive(Clone, Debug, Default)]
pub struct SevenZipBuilder {
    solid: bool,
    stored: bool,
    entries: Vec<(String, Option<Vec<u8>>)>,
}

impl SevenZipBuilder {
    pub fn new() -> SevenZipBuilder {
        SevenZipBuilder::default()
    }

    /// All files in one block, so a file can only be read by decoding the ones before it.
    pub fn solid(mut self) -> SevenZipBuilder {
        self.solid = true;
        self
    }

    /// The COPY method instead of LZMA2.
    pub fn stored(mut self) -> SevenZipBuilder {
        self.stored = true;
        self
    }

    /// A file at `path` (with `/`).
    pub fn add_file(mut self, path: &str, data: &[u8]) -> SevenZipBuilder {
        self.entries.push((path.to_string(), Some(data.to_vec())));
        self
    }

    pub fn add_folder(mut self, path: &str) -> SevenZipBuilder {
        self.entries.push((path.to_string(), None));
        self
    }

    pub fn build(&self) -> Vec<u8> {
        let mut writer = ArchiveWriter::new(Cursor::new(Vec::new())).unwrap();
        if self.stored {
            writer.set_content_methods(vec![EncoderConfiguration::new(EncoderMethod::COPY)]);
        }
        let folders = self.entries.iter().filter(|(_, data)| data.is_none());
        for (path, _) in folders {
            writer
                .push_archive_entry(ArchiveEntry::new_directory(path), None::<&[u8]>)
                .unwrap();
        }
        let files = self
            .entries
            .iter()
            .filter_map(|(path, data)| Some((ArchiveEntry::new_file(path), data.as_deref()?)));
        if self.solid {
            let (entries, readers): (Vec<_>, Vec<_>) = files
                .map(|(entry, data)| (entry, SourceReader::new(data)))
                .unzip();
            writer.push_archive_entries(entries, readers).unwrap();
        } else {
            for (entry, data) in files {
                writer.push_archive_entry(entry, Some(data)).unwrap();
            }
        }
        writer.finish().unwrap().into_inner()
    }
}

#[cfg(test)]
mod tests {
    use sevenz_rust2::{ArchiveReader, Password};

    use super::*;

    fn reader(bytes: Vec<u8>) -> ArchiveReader<Cursor<Vec<u8>>> {
        ArchiveReader::new(Cursor::new(bytes), Password::empty()).unwrap()
    }

    #[test]
    fn sevenz_crate_reads_names_and_content() {
        let adf = vec![3u8; 5000];
        let bytes = SevenZipBuilder::new()
            .add_folder("Spiel")
            .add_file("Spiel/Spiel.adf", &adf)
            .add_file("Spiel/Lösung.txt", b"links, rechts")
            .build();
        assert!(bytes.starts_with(&[0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C]));
        let mut archive = reader(bytes);
        let names: Vec<&str> = archive.archive().files.iter().map(|f| f.name()).collect();
        assert_eq!(names, ["Spiel", "Spiel/Spiel.adf", "Spiel/Lösung.txt"]);
        assert!(archive.archive().files[0].is_directory());
        assert!(!archive.archive().is_solid);
        assert_eq!(archive.archive().blocks.len(), 2);
        assert_eq!(archive.read_file("Spiel/Spiel.adf").unwrap(), adf);
        assert_eq!(
            archive.read_file("Spiel/Lösung.txt").unwrap(),
            b"links, rechts"
        );
    }

    #[test]
    fn solid_archive_has_one_block() {
        let bytes = SevenZipBuilder::new()
            .solid()
            .add_file("a.adf", &[1; 100])
            .add_file("b.adf", &[2; 100])
            .build();
        let mut archive = reader(bytes);
        assert!(archive.archive().is_solid);
        assert_eq!(archive.archive().blocks.len(), 1);
        assert_eq!(archive.read_file("b.adf").unwrap(), [2; 100]);
    }

    #[test]
    fn stored_archive_uses_the_copy_method() {
        let bytes = SevenZipBuilder::new()
            .stored()
            .add_file("a.adf", &[9; 300])
            .build();
        let mut archive = reader(bytes);
        let coder = &archive.archive().blocks[0].coders[0];
        assert_eq!(coder.encoder_method_id(), EncoderMethod::ID_COPY);
        assert_eq!(archive.read_file("a.adf").unwrap(), [9; 300]);
    }
}
