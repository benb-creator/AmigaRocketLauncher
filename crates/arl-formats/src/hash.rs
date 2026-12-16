//! SHA-1, CRC-32 and MD5 of files and archive members in one pass, for matching by hash and the
//! `x-arl-sha1` entries of Pegasus files.

use std::io::{self, Read};
use std::path::Path;

use arl_model::Hashes;
use md5::Md5;
use sha1::{Digest, Sha1};

use crate::{ContainerError, Containers, FileSource, Limits};

/// The three checksums of a stream of bytes.
pub struct Checksums {
    sha1: Sha1,
    crc32: crc32fast::Hasher,
    md5: Md5,
}

impl Checksums {
    pub fn new() -> Checksums {
        Checksums {
            sha1: Sha1::new(),
            crc32: crc32fast::Hasher::new(),
            md5: Md5::new(),
        }
    }

    pub fn update(&mut self, bytes: &[u8]) {
        self.sha1.update(bytes);
        self.crc32.update(bytes);
        self.md5.update(bytes);
    }

    pub fn finish(self) -> Hashes {
        Hashes {
            sha1: Some(self.sha1.finalize().into()),
            crc32: Some(self.crc32.finalize()),
            md5: Some(self.md5.finalize().into()),
        }
    }

    /// Reads the source to its end. `proceed` is asked before each block; when it says no, the
    /// reading stops with `ErrorKind::Interrupted`.
    pub fn read(source: &mut dyn Read, proceed: &dyn Fn() -> bool) -> io::Result<Hashes> {
        const BLOCK: usize = 1 << 20;
        let mut checksums = Checksums::new();
        let mut buffer = vec![0; BLOCK];
        loop {
            if !proceed() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            match source.read(&mut buffer) {
                Ok(0) => return Ok(checksums.finish()),
                Ok(read) => checksums.update(&buffer[..read]),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(error),
            }
        }
    }

    /// A file on disk, or a member inside it: `inner` names the members to open, outermost first,
    /// as a `FileRef` does.
    pub fn of_file(
        file: &Path,
        inner: &[String],
        limits: &Limits,
        proceed: &dyn Fn() -> bool,
    ) -> Result<Hashes, ContainerError> {
        let Some((last, outer)) = inner.split_last() else {
            return Ok(Checksums::read(&mut FileSource::open(file)?, proceed)?);
        };
        let mut container = Containers::open_path(file, outer, limits)?;
        let entry = container.entry(last)?;
        Ok(Checksums::read(&mut container.open(&entry)?, proceed)?)
    }
}

impl Default for Checksums {
    fn default() -> Self {
        Checksums::new()
    }
}

#[cfg(test)]
mod tests {
    use arl_testkit::{AdfBuilder, StickTree, ZipBuilder};

    use super::*;

    fn digits_of(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    #[test]
    fn known_values_of_a_short_text() {
        let hashes = Checksums::read(&mut &b"abc"[..], &|| true).unwrap();
        assert_eq!(
            digits_of(&hashes.sha1.unwrap()),
            "a9993e364706816aba3e25717850c26c9cd0d89d"
        );
        assert_eq!(
            digits_of(&hashes.md5.unwrap()),
            "900150983cd24fb0d6963f7d28e17f72"
        );
        assert_eq!(hashes.crc32, Some(0x3524_41c2));
    }

    #[test]
    fn md5_of_the_rfc_examples_in_pieces() {
        let digits = "1234567890".repeat(8);
        for (text, sum) in [
            ("", "d41d8cd98f00b204e9800998ecf8427e"),
            ("message digest", "f96b697d7cb7938d525a2f31aaf161d0"),
            (digits.as_str(), "57edf4a22be3c955ac49da2e2107b67a"),
        ] {
            for pieces in [1, 7, 64, 1000] {
                let mut checksums = Checksums::new();
                for piece in text.as_bytes().chunks(pieces) {
                    checksums.update(piece);
                }
                let md5 = checksums.finish().md5.unwrap();
                assert_eq!(digits_of(&md5), sum, "{text:?} in pieces of {pieces}");
            }
        }
    }

    #[test]
    fn a_member_has_the_hashes_of_its_bytes() {
        let folder = StickTree::new();
        let disk = AdfBuilder::new().bootable().volume("Delta").build();
        let zip = ZipBuilder::new().add_file("Delta/Delta.adf", &disk).build();
        let archive = folder.add_file("Delta.zip", &zip);
        let loose = folder.add_file("Delta.adf", &disk);

        let member = Checksums::of_file(
            &archive,
            &["Delta/Delta.adf".to_string()],
            &Limits::default(),
            &|| true,
        )
        .unwrap();
        let file = Checksums::of_file(&loose, &[], &Limits::default(), &|| true).unwrap();
        assert_eq!(member, file);
        assert_eq!(file.crc32, Some(crc32fast::hash(&disk)));
        assert!(
            Checksums::of_file(
                &archive,
                &["Other.adf".to_string()],
                &Limits::default(),
                &|| true
            )
            .is_err()
        );
        // A refusal stops the reading.
        let stopped = Checksums::of_file(&loose, &[], &Limits::default(), &|| false);
        assert!(stopped.is_err());
    }
}
