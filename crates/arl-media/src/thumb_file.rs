//! The thumbnail file of the disk cache: an 8-byte header (`ARLT`, version, ambient colour as
//! RGB) and a JPEG. The JPEG has no alpha: transparent pixels are stored over black, and the
//! rounded corners are applied after reading (`Recipe::mask`).

use image::codecs::jpeg::JpegEncoder;
use image::{ExtendedColorType, ImageEncoder};

use crate::Colour;
use crate::decode::{DecodeError, Image};
use crate::scale::{Area, Filter};
use crate::thumb::Thumb;

const MAGIC: &[u8; 4] = b"ARLT";
const VERSION: u8 = 1;

impl Thumb {
    /// The contents of the thumbnail file.
    pub fn to_file(&self) -> Vec<u8> {
        let rgb: Vec<u8> = self
            .bitmap
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2]])
            .collect();
        let mut file = Vec::with_capacity(8 + rgb.len() / 8);
        file.extend(MAGIC);
        file.extend([VERSION, self.ambient.r, self.ambient.g, self.ambient.b]);
        JpegEncoder::new_with_quality(&mut file, 88)
            .write_image(
                &rgb,
                self.bitmap.width,
                self.bitmap.height,
                ExtendedColorType::Rgb8,
            )
            .expect("writing to memory works and the size is within JPEG limits");
        file
    }

    /// Reads a thumbnail file. One of another version is `Unsupported`: the caller makes it again.
    pub fn from_file(bytes: &[u8]) -> Result<Thumb, DecodeError> {
        let Some((header, jpeg)) = bytes.split_first_chunk::<8>() else {
            return Err(DecodeError::Damaged("thumbnail file too short".into()));
        };
        if header[..4] != MAGIC[..] || header[4] != VERSION {
            return Err(DecodeError::Unsupported);
        }
        let image = Image::read(jpeg)?;
        let (width, height) = (image.width(), image.height());
        let bitmap = image.decode(Area::whole(width, height), width, height, Filter::Smooth)?;
        Ok(Thumb {
            bitmap,
            ambient: Colour::rgb(header[5], header[6], header[7]),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::tests::{encode, picture};
    use crate::{Bitmap, Recipe, ThumbSize};
    use image::ImageFormat;

    fn thumb() -> Thumb {
        let bytes = encode(&picture(400, 500, 255), 400, 500, ImageFormat::Png);
        Recipe::Thumb(ThumbSize::S240)
            .make(Image::read(&bytes).unwrap())
            .unwrap()
    }

    #[test]
    fn round_trip_keeps_size_ambient_and_pixels() {
        let thumb = thumb();
        let file = thumb.to_file();
        assert_eq!(&file[..5], b"ARLT\x01");
        assert_eq!(
            file[5..8],
            [thumb.ambient.r, thumb.ambient.g, thumb.ambient.b]
        );
        let read = Thumb::from_file(&file).unwrap();
        assert_eq!(read.ambient, thumb.ambient);
        assert_eq!((read.bitmap.width, read.bitmap.height), (240, 300));
        let worst = read
            .bitmap
            .pixels
            .iter()
            .zip(&thumb.bitmap.pixels)
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .unwrap();
        let mean = read
            .bitmap
            .pixels
            .iter()
            .zip(&thumb.bitmap.pixels)
            .map(|(a, b)| u32::from(a.abs_diff(*b)))
            .sum::<u32>()
            / read.bitmap.pixels.len() as u32;
        assert!(mean <= 2 && worst <= 80, "mean {mean} worst {worst}");
        assert!(
            read.bitmap
                .pixels
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| p[3] == 255)
        );
    }

    #[test]
    fn a_masked_thumbnail_reads_back_with_its_corners() {
        let mut read = Thumb::from_file(&thumb().to_file()).unwrap();
        Recipe::Thumb(ThumbSize::S240).mask(&mut read.bitmap);
        assert_eq!(read.bitmap.pixel(0, 0), [0, 0, 0, 0]);
        assert_eq!(read.bitmap.pixel(120, 0)[3], 255);
    }

    #[test]
    fn foreign_and_damaged_files_give_errors() {
        let file = thumb().to_file();
        assert!(matches!(
            Thumb::from_file(b"ARLT"),
            Err(DecodeError::Damaged(_))
        ));
        let mut other = file.clone();
        other[4] = 2;
        assert!(matches!(
            Thumb::from_file(&other),
            Err(DecodeError::Unsupported)
        ));
        assert!(matches!(
            Thumb::from_file(&file[8..]),
            Err(DecodeError::Unsupported)
        ));
        let mut cut = file[..8].to_vec();
        cut.extend(&file[8..40]);
        assert!(Thumb::from_file(&cut).is_err());
        let small = Thumb {
            bitmap: Bitmap::filled(3, 2, Colour::rgb(200, 10, 10)),
            ambient: Colour::rgb(200, 10, 10),
        };
        assert_eq!(Thumb::from_file(&small.to_file()).unwrap().bitmap.width, 3);
    }
}
