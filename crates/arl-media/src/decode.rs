//! Decoding PNG, JPEG, WebP and GIF (the first frame) into a `Bitmap` at the size it is shown.

use std::io::Cursor;

use fast_image_resize::{MulDiv, PixelType};
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageError, ImageReader, Limits};

use crate::Bitmap;
use crate::scale::{Area, Filter};

/// Why an image could not be decoded.
#[derive(Debug, thiserror::Error)]
pub enum DecodeError {
    /// Not PNG, JPEG, WebP or GIF, or a variant of them the decoders do not read.
    #[error("not a supported image format")]
    Unsupported,
    /// Larger than a decoder may allocate.
    #[error("image too large")]
    TooLarge,
    /// Damaged or cut off; the text is the decoder's.
    #[error("damaged image: {0}")]
    Damaged(String),
}

impl From<ImageError> for DecodeError {
    fn from(error: ImageError) -> DecodeError {
        match error {
            ImageError::Unsupported(_) => DecodeError::Unsupported,
            ImageError::Limits(_) => DecodeError::TooLarge,
            error => DecodeError::Damaged(error.to_string()),
        }
    }
}

/// An image file whose header is read: format and size are known, the pixels are decoded on demand.
pub struct Image<'a> {
    decoder: Box<dyn ImageDecoder + 'a>,
    orientation: Orientation,
    width: u32,
    height: u32,
}

impl<'a> Image<'a> {
    /// Reads the header of the image in `bytes`.
    pub fn read(bytes: &'a [u8]) -> Result<Image<'a>, DecodeError> {
        // A damaged header must not make the decoder allocate gigabytes: 16,384 pixels per side
        // and 192 MiB in all (a 64-megapixel scan in RGB).
        const SIDE: u32 = 16_384;
        const ALLOCATION: u64 = 192 << 20;
        let mut reader = ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .map_err(|error| DecodeError::Damaged(error.to_string()))?;
        let mut limits = Limits::default();
        limits.max_image_width = Some(SIDE);
        limits.max_image_height = Some(SIDE);
        limits.max_alloc = Some(ALLOCATION);
        reader.limits(limits);
        let mut decoder = reader.into_decoder()?;
        let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
        let (mut width, mut height) = decoder.dimensions();
        if width == 0 || height == 0 {
            return Err(DecodeError::Damaged("no pixels".into()));
        }
        if matches!(
            orientation,
            Orientation::Rotate90
                | Orientation::Rotate270
                | Orientation::Rotate90FlipH
                | Orientation::Rotate270FlipH
        ) {
            (width, height) = (height, width);
        }
        Ok(Image {
            decoder: Box::new(decoder),
            orientation,
            width,
            height,
        })
    }

    /// Width as shown, after the rotation the file asks for.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Height as shown, after the rotation the file asks for.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// Decodes `area` (in pixels as shown) scaled to `width`×`height`. The decoded pixels are
    /// scaled in the file's own channel layout (grey, RGB, ...) and only the result is expanded
    /// to RGBA, so a large JPEG costs three bytes per pixel and one pass.
    pub fn decode(
        self,
        area: Area,
        width: u32,
        height: u32,
        filter: Filter,
    ) -> Result<Bitmap, DecodeError> {
        let mut image = DynamicImage::from_decoder(self.decoder)?;
        image.apply_orientation(self.orientation);
        let (source_width, source_height) = (image.width(), image.height());
        let (pixel_type, bytes) = match image {
            DynamicImage::ImageRgb8(image) => (PixelType::U8x3, image.into_raw()),
            DynamicImage::ImageRgba8(image) => (PixelType::U8x4, image.into_raw()),
            DynamicImage::ImageLuma8(image) => (PixelType::U8, image.into_raw()),
            DynamicImage::ImageLumaA8(image) => (PixelType::U8x2, image.into_raw()),
            image if image.color().has_alpha() => (PixelType::U8x4, image.into_rgba8().into_raw()),
            image => (PixelType::U8x3, image.into_rgb8().into_raw()),
        };
        let mut source = fast_image_resize::images::Image::from_vec_u8(
            source_width,
            source_height,
            bytes,
            pixel_type,
        )
        .expect("the decoder gives whole rows");
        if matches!(pixel_type, PixelType::U8x2 | PixelType::U8x4) {
            MulDiv::new()
                .multiply_alpha_inplace(&mut source)
                .expect("pixel type has alpha");
        }
        let scaled = filter.resize(&source, area, width, height);
        let pixels = match pixel_type {
            PixelType::U8x3 => scaled
                .as_chunks()
                .0
                .iter()
                .flat_map(|&[r, g, b]| [r, g, b, 255])
                .collect(),
            PixelType::U8 => scaled.iter().flat_map(|&l| [l, l, l, 255]).collect(),
            PixelType::U8x2 => scaled
                .as_chunks()
                .0
                .iter()
                .flat_map(|&[l, a]| [l, l, l, a])
                .collect(),
            _ => scaled,
        };
        Ok(Bitmap {
            width,
            height,
            pixels,
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use image::{ExtendedColorType, ImageEncoder, ImageFormat};

    /// A test picture: four quadrants red, green, blue, white over grey, with alpha if asked.
    pub(crate) fn picture(width: u32, height: u32, alpha: u8) -> Vec<u8> {
        let mut pixels = Vec::new();
        for y in 0..height {
            for x in 0..width {
                let colour = match (x < width / 2, y < height / 2) {
                    (true, true) => [220, 30, 30],
                    (false, true) => [30, 200, 40],
                    (true, false) => [30, 40, 210],
                    (false, false) => [240, 240, 240],
                };
                pixels.extend(colour);
                pixels.push(alpha);
            }
        }
        pixels
    }

    pub(crate) fn encode(pixels: &[u8], width: u32, height: u32, format: ImageFormat) -> Vec<u8> {
        let mut bytes = Vec::new();
        let rgb: Vec<u8> = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2]])
            .collect();
        let cursor = &mut Cursor::new(&mut bytes);
        match format {
            ImageFormat::Png => image::codecs::png::PngEncoder::new(cursor)
                .write_image(pixels, width, height, ExtendedColorType::Rgba8)
                .unwrap(),
            ImageFormat::Jpeg => image::codecs::jpeg::JpegEncoder::new_with_quality(cursor, 95)
                .write_image(&rgb, width, height, ExtendedColorType::Rgb8)
                .unwrap(),
            ImageFormat::WebP => image::codecs::webp::WebPEncoder::new_lossless(cursor)
                .write_image(pixels, width, height, ExtendedColorType::Rgba8)
                .unwrap(),
            ImageFormat::Gif => {
                let frame = image::Frame::new(
                    image::RgbaImage::from_raw(width, height, pixels.to_vec()).unwrap(),
                );
                image::codecs::gif::GifEncoder::new(cursor)
                    .encode_frame(frame)
                    .unwrap();
            }
            _ => unreachable!(),
        }
        bytes
    }

    fn close(a: [u8; 4], b: [u8; 4], tolerance: u8) -> bool {
        a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= tolerance)
    }

    #[test]
    fn decodes_the_four_formats_at_the_asked_size() {
        let pixels = picture(64, 48, 255);
        for (format, tolerance) in [
            (ImageFormat::Png, 0),
            (ImageFormat::Jpeg, 12),
            (ImageFormat::WebP, 0),
            (ImageFormat::Gif, 12),
        ] {
            let bytes = encode(&pixels, 64, 48, format);
            let image = Image::read(&bytes).unwrap();
            assert_eq!((image.width(), image.height()), (64, 48), "{format:?}");
            let bitmap = image
                .decode(Area::whole(64, 48), 32, 24, Filter::Smooth)
                .unwrap();
            assert_eq!(
                (bitmap.width, bitmap.height, bitmap.pixels.len()),
                (32, 24, 32 * 24 * 4)
            );
            assert!(
                close(bitmap.pixel(4, 4), [220, 30, 30, 255], tolerance),
                "{format:?} {:?}",
                bitmap.pixel(4, 4)
            );
            assert!(
                close(bitmap.pixel(28, 20), [240, 240, 240, 255], tolerance),
                "{format:?}"
            );
        }
    }

    #[test]
    fn decodes_an_area() {
        let bytes = encode(&picture(64, 48, 255), 64, 48, ImageFormat::Png);
        let area = Area {
            left: 32.0,
            top: 24.0,
            width: 32.0,
            height: 24.0,
        };
        let bitmap = Image::read(&bytes)
            .unwrap()
            .decode(area, 10, 10, Filter::Smooth)
            .unwrap();
        assert!((2..10).all(|y| (2..10).all(|x| bitmap.pixel(x, y) == [240, 240, 240, 255])));
    }

    #[test]
    fn alpha_comes_out_premultiplied() {
        let bytes = encode(&picture(8, 8, 128), 8, 8, ImageFormat::Png);
        let bitmap = Image::read(&bytes)
            .unwrap()
            .decode(Area::whole(8, 8), 8, 8, Filter::Smooth)
            .unwrap();
        assert!(
            close(bitmap.pixel(0, 0), [110, 15, 15, 128], 1),
            "{:?}",
            bitmap.pixel(0, 0)
        );
    }

    #[test]
    fn grey_images_become_rgba() {
        let mut bytes = Vec::new();
        image::codecs::png::PngEncoder::new(&mut bytes)
            .write_image(&[0, 100, 200, 255], 2, 2, ExtendedColorType::L8)
            .unwrap();
        let bitmap = Image::read(&bytes)
            .unwrap()
            .decode(Area::whole(2, 2), 2, 2, Filter::Sharp)
            .unwrap();
        assert_eq!(bitmap.pixel(1, 0), [100, 100, 100, 255]);
        assert_eq!(bitmap.pixel(1, 1), [255, 255, 255, 255]);
    }

    #[test]
    fn damaged_input_gives_an_error() {
        assert!(matches!(Image::read(b""), Err(DecodeError::Unsupported)));
        assert!(matches!(
            Image::read(b"this is not an image at all"),
            Err(DecodeError::Unsupported)
        ));
        for format in [
            ImageFormat::Png,
            ImageFormat::Jpeg,
            ImageFormat::WebP,
            ImageFormat::Gif,
        ] {
            let bytes = encode(&picture(64, 48, 255), 64, 48, format);
            let cut = &bytes[..bytes.len() / 2];
            let result = Image::read(cut)
                .and_then(|image| image.decode(Area::whole(64, 48), 16, 12, Filter::Smooth));
            assert!(
                matches!(result, Err(DecodeError::Damaged(_))),
                "{format:?}: {result:?}"
            );
        }
        // A JPEG whose frame header claims 60,000 × 60,000 pixels is refused before decoding.
        let mut bytes = encode(&picture(8, 8, 255), 8, 8, ImageFormat::Jpeg);
        let frame = bytes
            .windows(2)
            .position(|marker| marker == [0xFF, 0xC0])
            .unwrap();
        bytes[frame + 5..frame + 9].copy_from_slice(&[0xEA, 0x60, 0xEA, 0x60]);
        assert!(matches!(Image::read(&bytes), Err(DecodeError::TooLarge)));
    }
}
