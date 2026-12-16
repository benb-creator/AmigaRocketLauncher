//! ADZ files: an ADF compressed with gzip.

use std::io::Read;

use flate2::read::GzDecoder;

/// An ADZ file decoded to its ADF.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdzImage {
    adf: Vec<u8>,
}

/// Why an ADZ file could not be decoded.
#[derive(Debug, thiserror::Error)]
pub enum AdzError {
    /// Unpacks to more than a floppy image holds.
    #[error("the ADZ file unpacks to more than a floppy image holds")]
    TooLarge,
    /// Not gzip, cut off, or the CRC does not match; the text is the decoder's.
    #[error("damaged ADZ file: {0}")]
    Damaged(String),
}

impl AdzImage {
    pub fn decode(file: &[u8]) -> Result<AdzImage, AdzError> {
        // ADFs have at most 1.76 MB; extended ADFs with raw tracks are larger, but not by this much.
        const LIMIT: u64 = 8 << 20;
        let mut adf = Vec::new();
        // gzip checks the CRC-32 and length of the data at its end.
        GzDecoder::new(file)
            .take(LIMIT + 1)
            .read_to_end(&mut adf)
            .map_err(|error| AdzError::Damaged(error.to_string()))?;
        if adf.len() as u64 > LIMIT {
            return Err(AdzError::TooLarge);
        }
        if adf.is_empty() {
            return Err(AdzError::Damaged("no data".into()));
        }
        Ok(AdzImage { adf })
    }

    pub fn adf(&self) -> &[u8] {
        &self.adf
    }

    pub fn into_adf(self) -> Vec<u8> {
        self.adf
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use arl_testkit::AdfBuilder;
    use flate2::Compression;
    use flate2::write::GzEncoder;

    use super::*;

    fn gzip(data: &[u8]) -> Vec<u8> {
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(data).unwrap();
        encoder.finish().unwrap()
    }

    #[test]
    fn decodes_to_the_same_adf() {
        let adf = AdfBuilder::new()
            .bootable()
            .volume("Zipped")
            .seed(3)
            .build();
        assert!(AdzImage::decode(&gzip(&adf)).unwrap().into_adf() == adf);
    }

    #[test]
    fn damaged_files_are_refused() {
        let file = gzip(&AdfBuilder::new().build());
        let mut crc = file.clone();
        let at = crc.len() - 8;
        crc[at] ^= 1;
        let cases = [
            ("not gzip", b"DMS!".repeat(30)),
            ("cut off", file[..file.len() / 2].to_vec()),
            ("CRC", crc),
            ("empty", gzip(&[])),
        ];
        for (case, file) in cases {
            assert!(
                matches!(AdzImage::decode(&file), Err(AdzError::Damaged(_))),
                "{case}"
            );
        }
    }

    #[test]
    fn huge_content_is_refused() {
        let file = gzip(&vec![0; 9 << 20]);
        assert!(matches!(AdzImage::decode(&file), Err(AdzError::TooLarge)));
    }
}
