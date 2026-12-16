//! Pictures for the stick catalog of the THEA1200 front end (`stick-catalog.md` 7): raw RGB565,
//! big-endian, on `bg`, so that a 68020 copies them to the screen without decoding.

use crate::scale::Area;
use crate::thumb::BG;
use crate::{Bitmap, Colour, CoverFacts, DecodeError, FontSet, Image, Recipe, Thumb, ThumbSize};

/// A game's picture in the stick catalog: a grid tile, or the cover of the details page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StickPicture {
    /// 144×180, a grid tile at 1280×720.
    Tile,
    /// 224×280, the cover of the details page and the launch screen.
    Cover,
}

impl StickPicture {
    /// Width and height in pixels.
    pub fn size(self) -> (u32, u32) {
        match self {
            StickPicture::Tile => (144, 180),
            StickPicture::Cover => (224, 280),
        }
    }

    /// The picture of an image file, made as the grid thumbnail (`ux.md` 1.4), with its ambient
    /// colour.
    pub fn of_image(self, image: Image) -> Result<Thumb, DecodeError> {
        Ok(self.finish(Recipe::Thumb(self.source()).make(image)?))
    }

    /// ARL's generated cover, for a game without a cover: the poster of the Library
    /// (`docs/design/icons/README.md` 5) with the screenshot, if there is one.
    pub fn generated(
        self,
        screenshot: Option<Image>,
        cover: &CoverFacts,
        fonts: &FontSet,
    ) -> Result<Thumb, DecodeError> {
        Ok(self.finish(self.source().generated(screenshot, cover, fonts)?))
    }

    /// The thumbnail size the picture is made from: the smallest that covers it.
    fn source(self) -> ThumbSize {
        match self {
            StickPicture::Tile => ThumbSize::S160,
            StickPicture::Cover => ThumbSize::S240,
        }
    }

    /// The thumbnail at this size, with corners of radius 4 (6 units of `ux.md` 1.3).
    fn finish(self, thumb: Thumb) -> Thumb {
        let (width, height) = self.size();
        let area = Area::whole(thumb.bitmap.width, thumb.bitmap.height);
        let mut bitmap = thumb.bitmap.scaled(area, width, height);
        bitmap.round_corners(4.0);
        Thumb {
            bitmap,
            ambient: thumb.ambient,
        }
    }
}

impl Bitmap {
    /// The pixels over `bg` (what is transparent becomes `bg`, 0x1083) as RGB565, big-endian, rows
    /// from the top; reduced with an ordered 4×4 dither, so that gradients do not fall into bands.
    pub fn rgb565(&self) -> Vec<u8> {
        // Bayer's matrix; a pixel's threshold is (value + 0.5) / 16.
        const BAYER: [[u32; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
        let bg = BG.premultiplied();
        // Where only `bg` shows, its own value, undithered: the front end fills the screen with it.
        let plain = BG.rgb565().to_be_bytes();
        let width = self.width as usize;
        let mut pixels = Vec::with_capacity(self.pixels.len() / 2);
        for (index, pixel) in self.pixels.as_chunks::<4>().0.iter().enumerate() {
            if pixel[3] == 0 {
                pixels.extend(plain);
                continue;
            }
            let threshold = 2 * BAYER[index / width % 4][index % width % 4] + 1;
            let rest = 255 - u32::from(pixel[3]);
            // `value × levels / 255 + threshold`, rounded down, never above `levels`.
            let channel = |i: usize, levels: u32| {
                let value = u32::from(pixel[i]) + (u32::from(bg[i]) * rest + 127) / 255;
                ((value.min(255) * levels * 32 + threshold * 255) / (255 * 32)).min(levels)
            };
            let value = channel(0, 31) << 11 | channel(1, 63) << 5 | channel(2, 31);
            pixels.extend((value as u16).to_be_bytes());
        }
        pixels
    }
}

impl Colour {
    /// The colour as RGB565, rounded: the ambient colour of the stick catalog.
    pub fn rgb565(self) -> u16 {
        let channel = |value: u8, levels: u32| (u32::from(value) * levels + 127) / 255;
        (channel(self.r, 31) << 11 | channel(self.g, 63) << 5 | channel(self.b, 31)) as u16
    }
}

#[cfg(test)]
mod tests {
    use image::ImageFormat;

    use super::*;
    use crate::decode::tests::encode;
    use crate::text::test_fonts;

    fn png(width: u32, height: u32, colour: Colour) -> Vec<u8> {
        encode(
            &Bitmap::filled(width, height, colour).pixels,
            width,
            height,
            ImageFormat::Png,
        )
    }

    fn at(pixels: &[u8], width: u32, x: u32, y: u32) -> u16 {
        let i = ((y * width + x) * 2) as usize;
        u16::from_be_bytes([pixels[i], pixels[i + 1]])
    }

    #[test]
    fn sizes_byte_order_and_corners_on_bg() {
        let red = Colour::rgb(255, 0, 0);
        for picture in [StickPicture::Tile, StickPicture::Cover] {
            let thumb = picture
                .of_image(Image::read(&png(80, 100, red)).unwrap())
                .unwrap();
            let (width, height) = picture.size();
            assert_eq!((thumb.bitmap.width, thumb.bitmap.height), (width, height));
            let pixels = thumb.bitmap.rgb565();
            assert_eq!(pixels.len() as u32, width * height * 2);
            // Pure red is 0xF800, its high byte first.
            assert_eq!(&pixels[(width * height) as usize..][..2], &[0xF8, 0x00]);
            for (x, y) in [
                (0, 0),
                (width - 1, 0),
                (0, height - 1),
                (width - 1, height - 1),
            ] {
                assert_eq!(at(&pixels, width, x, y), BG.rgb565());
            }
            assert_eq!(thumb.ambient.rgb565(), 0xF800);
        }
        assert_eq!(BG.rgb565(), 0x1083);
    }

    #[test]
    fn dither_keeps_the_mean_and_the_extremes() {
        let grey = Bitmap::filled(16, 16, Colour::rgb(100, 100, 100));
        let pixels = grey.rgb565();
        let reds: Vec<u32> = (pixels.as_chunks::<2>().0.iter())
            .map(|pixel| u32::from(u16::from_be_bytes(*pixel) >> 11))
            .collect();
        // 100 × 31 / 255 = 12.16: mostly 12, some 13.
        let mean = reds.iter().sum::<u32>() as f32 / reds.len() as f32;
        assert!((mean - 12.16).abs() < 0.1, "{mean}");
        assert!(reds.iter().all(|red| (12..=13).contains(red)));
        for (colour, value) in [(Colour::BLACK, 0x0000), (Colour::WHITE, 0xFFFF)] {
            let pixels = Bitmap::filled(4, 4, colour).rgb565();
            assert!(
                pixels
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .all(|pixel| u16::from_be_bytes(*pixel) == value)
            );
        }
        assert!(
            (Bitmap::new(4, 4).rgb565().as_chunks::<2>().0.iter())
                .all(|pixel| u16::from_be_bytes(*pixel) == BG.rgb565())
        );
    }

    #[test]
    fn games_without_art_get_the_generated_cover() {
        let facts = CoverFacts {
            title: "Nebula Run".into(),
            genre: Some("shooter".into()),
            label: Some("Shooter".into()),
            year: Some(1991),
            publisher: Some("Synthetic".into()),
        };
        let thumb = StickPicture::Tile
            .generated(None, &facts, test_fonts())
            .unwrap();
        assert_eq!((thumb.bitmap.width, thumb.bitmap.height), (144, 180));
        let pixels = thumb.bitmap.rgb565();
        assert_eq!(at(&pixels, 144, 0, 0), BG.rgb565());
        // The poster is not a plain colour.
        let colours: std::collections::HashSet<u16> = (pixels.as_chunks::<2>().0.iter())
            .map(|pixel| u16::from_be_bytes(*pixel))
            .collect();
        assert!(colours.len() > 50);
    }
}
