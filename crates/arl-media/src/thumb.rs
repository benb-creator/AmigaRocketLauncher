//! Thumbnail and backdrop recipes: a cover fitted to 4:5 by the rule of `ux.md` 1.4, the
//! blurred backdrop of 1.6, and generated covers.

use crate::decode::{DecodeError, Image};
use crate::scale::{Area, Filter};
use crate::shape::Shape;
use crate::text::{Align, Face, Fit, TextLayout, TextStyle};
use crate::{Bitmap, Colour, FontSet};

/// `surface` of `ux.md` 1.1: under transparent covers and the plate of generated covers.
const SURFACE: Colour = Colour::rgb(0x1C, 0x1E, 0x28);

/// The size of a grid thumbnail, by device class.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ThumbSize {
    /// 160×200.
    S160,
    /// 240×300.
    S240,
    /// 480×600.
    S480,
}

impl ThumbSize {
    pub fn width(self) -> u32 {
        match self {
            ThumbSize::S160 => 160,
            ThumbSize::S240 => 240,
            ThumbSize::S480 => 480,
        }
    }

    pub fn height(self) -> u32 {
        self.width() * 5 / 4
    }

    /// Pixels per design unit: the tile is 216×270 units.
    pub fn scale(self) -> f32 {
        self.width() as f32 / 216.0
    }

    /// A generated cover (`ux.md` 1.4): the screenshot in the upper 60 % with the title below in
    /// at most 2 lines, or without one the title in at most 4 lines on a plate with a thin frame.
    /// Plate, frame and title box as in `library.svg`. Like `Recipe::make`, without the corners.
    pub fn generated(
        self,
        screenshot: Option<Image>,
        title: &str,
        fonts: &FontSet,
    ) -> Result<Thumb, DecodeError> {
        let (width, height, unit) = (self.width(), self.height(), self.scale());
        let mut bitmap = Bitmap::filled(width, height, SURFACE);
        bitmap.fade_rows(0, height, Colour::rgb(0x34, 0x38, 0x48), 1.0, 0.0);
        // The title area: top, height, width of the text and lines.
        let (top, area, text_width, lines) = match screenshot {
            Some(image) => {
                let shot = (height as f32 * 0.6).round() as u32;
                let part = Area::centred(
                    image.width(),
                    image.height(),
                    f64::from(width) / f64::from(shot),
                );
                let mut pixels = image.decode(part, width, shot, Filter::Sharp)?;
                pixels.flatten(SURFACE);
                bitmap.draw(&pixels, 0, 0);
                (shot, height - shot, 192.0, 2)
            }
            None => {
                let inset = (10.0 * unit).round() as u32;
                let mut frame =
                    Shape::Ring(1.5 * unit).draw(width - 2 * inset, height - 2 * inset, 3.0 * unit);
                frame.tint(Colour::rgba(0x70, 0x75, 0x8A, 153));
                bitmap.draw(&frame, inset as i32, inset as i32);
                (0, height, 172.0, 4)
            }
        };
        // display-m in `text`; the line boxes are centred, the ink may reach out of them.
        let style = TextStyle::new(Face::Title, 36.0, 42.0).scaled(unit);
        let fit = Fit {
            width: text_width * unit,
            lines,
            shrink: Vec::new(),
            align: Align::Centre,
        };
        let layout = TextLayout::new(fonts, title, style, &fit);
        let lines_height = (layout.lines() as f32 * style.line).round() as i32;
        let x = (width as i32 - layout.width() as i32) / 2;
        let y = top as i32 + (area as i32 - lines_height) / 2 - layout.origin().1 as i32;
        layout.draw(&mut bitmap, x, y, Colour::rgb(0xEB, 0xEB, 0xEB));
        let ambient = bitmap.ambient();
        Ok(Thumb { bitmap, ambient })
    }
}

/// What to make of an image.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Recipe {
    /// A grid tile in 4:5.
    Thumb(ThumbSize),
    /// 480×270, blurred, darkened, top fade.
    Backdrop,
    /// The whole image within a maximum size.
    Fit { width: u32, height: u32 },
    /// A page of a manual at a width.
    Page { width: u32 },
}

impl Recipe {
    /// Changes when the output of a recipe changes, so that cached thumbnails are made again.
    pub const VERSION: u8 = 1;

    /// Decodes and composes an image. Thumbnails and backdrops are opaque; the rounded corners
    /// come with `mask`, after the thumbnail file is written.
    pub fn make(self, image: Image) -> Result<Thumb, DecodeError> {
        let (width, height) = (image.width(), image.height());
        let bitmap = match self {
            Recipe::Thumb(size) => {
                let (tile_width, tile_height) = (size.width(), size.height());
                match CoverFit::of(width, height) {
                    CoverFit::Fill => {
                        let mut cover = image.decode(
                            Area::centred(width, height, 0.8),
                            tile_width,
                            tile_height,
                            Filter::Smooth,
                        )?;
                        cover.flatten(SURFACE);
                        cover
                    }
                    CoverFit::Whole => {
                        // The fill is made small from the fitted cover, blurred, enlarged and
                        // darkened like the 35 % black of the mockup: one decode, little work.
                        let scale = (f64::from(tile_width) / f64::from(width))
                            .min(f64::from(tile_height) / f64::from(height));
                        let fitted = |side: u32| ((f64::from(side) * scale).round() as u32).max(1);
                        let (cover_width, cover_height) = (fitted(width), fitted(height));
                        let mut cover = image.decode(
                            Area::whole(width, height),
                            cover_width,
                            cover_height,
                            Filter::Smooth,
                        )?;
                        cover.flatten(SURFACE);
                        let mut fill =
                            cover.scaled(Area::centred(cover_width, cover_height, 0.8), 60, 75);
                        fill.blur(4);
                        let mut tile = fill.scaled(Area::whole(60, 75), tile_width, tile_height);
                        tile.darken(0.35);
                        tile.draw(
                            &cover,
                            ((tile_width - cover_width) / 2) as i32,
                            ((tile_height - cover_height) / 2) as i32,
                        );
                        tile
                    }
                }
            }
            Recipe::Backdrop => {
                // Blurred at full size: enlarging a smaller blur leaves a grid of steps that
                // shows in the dark. 65 % darker; the top quarter fades to `bg` as in the
                // Library mockup.
                let mut backdrop = image.decode(
                    Area::centred(width, height, 16.0 / 9.0),
                    480,
                    270,
                    Filter::Smooth,
                )?;
                backdrop.flatten(SURFACE);
                backdrop.blur(18);
                backdrop.darken(0.65);
                backdrop.fade_rows(0, 65, Colour::rgb(0x11, 0x12, 0x18), 0.75, 0.0);
                backdrop
            }
            Recipe::Fit {
                width: max_width,
                height: max_height,
            } => {
                let scale = (f64::from(max_width) / f64::from(width))
                    .min(f64::from(max_height) / f64::from(height))
                    .min(1.0);
                let fitted = |side: u32| ((f64::from(side) * scale).round() as u32).max(1);
                image.decode(
                    Area::whole(width, height),
                    fitted(width),
                    fitted(height),
                    Filter::Smooth,
                )?
            }
            Recipe::Page { width: page_width } => {
                let page_height = ((u64::from(height) * u64::from(page_width)
                    + u64::from(width) / 2)
                    / u64::from(width))
                .max(1);
                image.decode(
                    Area::whole(width, height),
                    page_width,
                    page_height as u32,
                    Filter::Smooth,
                )?
            }
        };
        let ambient = bitmap.ambient();
        Ok(Thumb { bitmap, ambient })
    }

    /// Applies what the thumbnail file does not keep: the rounded corners of a tile (radius 6 units).
    pub fn mask(self, bitmap: &mut Bitmap) {
        if let Recipe::Thumb(size) = self {
            bitmap.round_corners(6.0 * size.scale());
        }
    }
}

/// How a cover goes into a 4:5 tile (`ux.md` 1.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoverFit {
    /// Fills the tile; the overflow is cropped, at most 5.5 % per side.
    Fill,
    /// The whole cover, centred on a blurred, darkened copy of itself.
    Whole,
}

impl CoverFit {
    /// The fit for a cover of `width`×`height`: fill for an aspect of 0.72 to 0.89.
    pub fn of(width: u32, height: u32) -> CoverFit {
        let aspect = f64::from(width) / f64::from(height);
        if (0.72..=0.89).contains(&aspect) {
            CoverFit::Fill
        } else {
            CoverFit::Whole
        }
    }
}

/// An image made by a recipe, with its ambient colour (`ux.md` 1.6).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thumb {
    pub bitmap: Bitmap,
    pub ambient: Colour,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::tests::{encode, picture};
    use image::ImageFormat;

    /// A PNG of one colour with an optional frame of another colour, `frame` pixels wide on the left and right.
    fn png(width: u32, height: u32, colour: Colour, frame: (u32, Colour)) -> Vec<u8> {
        let mut bitmap = Bitmap::filled(width, height, colour);
        bitmap.draw(&Bitmap::filled(frame.0, height, frame.1), 0, 0);
        bitmap.draw(
            &Bitmap::filled(frame.0, height, frame.1),
            (width - frame.0) as i32,
            0,
        );
        encode(&bitmap.pixels, width, height, ImageFormat::Png)
    }

    fn make(recipe: Recipe, bytes: &[u8]) -> Thumb {
        recipe.make(Image::read(bytes).unwrap()).unwrap()
    }

    fn near(pixel: [u8; 4], rgb: [u8; 3], tolerance: u8) -> bool {
        pixel[3] == 255
            && pixel
                .iter()
                .zip(rgb)
                .all(|(a, b)| a.abs_diff(b) <= tolerance)
    }

    const RED: Colour = Colour::rgb(220, 30, 30);
    const BLUE: Colour = Colour::rgb(30, 40, 210);

    #[test]
    fn fit_rule_by_aspect() {
        for (width, height, fit) in [
            (720, 1000, CoverFit::Fill),
            (800, 1000, CoverFit::Fill),
            (790, 1000, CoverFit::Fill),
            (890, 1000, CoverFit::Fill),
            (719, 1000, CoverFit::Whole),
            (891, 1000, CoverFit::Whole),
            (1000, 1000, CoverFit::Whole),
            (1000, 700, CoverFit::Whole),
            (300, 1000, CoverFit::Whole),
        ] {
            assert_eq!(CoverFit::of(width, height), fit, "{width}×{height}");
        }
        // At the ends of the range the crop stays within 5.5 % per side.
        assert!(Area::centred(890, 1000, 0.8).left / 890.0 <= 0.055);
        assert!(Area::centred(720, 1000, 0.8).top / 1000.0 <= 0.055);
    }

    #[test]
    fn output_sizes() {
        let tall = encode(&picture(200, 250, 255), 200, 250, ImageFormat::Png);
        let square = encode(&picture(150, 150, 255), 150, 150, ImageFormat::Jpeg);
        let wide = encode(&picture(640, 400, 255), 640, 400, ImageFormat::Png);
        let small = encode(&picture(32, 24, 255), 32, 24, ImageFormat::WebP);
        let all = [&tall, &square, &wide, &small];
        for (size, images) in [
            (ThumbSize::S160, &all[..]),
            (ThumbSize::S240, &all[..]),
            (ThumbSize::S480, &all[3..]),
        ] {
            for bytes in images {
                let thumb = make(Recipe::Thumb(size), bytes);
                assert_eq!(
                    (thumb.bitmap.width, thumb.bitmap.height),
                    (size.width(), size.height())
                );
                assert_eq!(
                    thumb.bitmap.pixels.len(),
                    (size.width() * size.height() * 4) as usize
                );
            }
        }
        assert_eq!(
            (
                ThumbSize::S160.height(),
                ThumbSize::S240.height(),
                ThumbSize::S480.height()
            ),
            (200, 300, 600)
        );
        for bytes in all {
            let backdrop = make(Recipe::Backdrop, bytes).bitmap;
            assert_eq!((backdrop.width, backdrop.height), (480, 270));
        }
        let fit = |bytes: &[u8]| {
            let bitmap = make(
                Recipe::Fit {
                    width: 320,
                    height: 240,
                },
                bytes,
            )
            .bitmap;
            (bitmap.width, bitmap.height)
        };
        assert_eq!(fit(&wide), (320, 200));
        assert_eq!(fit(&tall), (192, 240));
        assert_eq!(fit(&small), (32, 24), "never enlarged");
        let page = make(Recipe::Page { width: 300 }, &tall).bitmap;
        assert_eq!((page.width, page.height), (300, 375));
    }

    #[test]
    fn a_cover_in_range_fills_the_tile_and_loses_its_overflow() {
        // 890×1000 loses 5.06 % per side; the red stripes of 3 % are cut off.
        let bytes = png(890, 1000, BLUE, (27, RED));
        let thumb = make(Recipe::Thumb(ThumbSize::S240), &bytes).bitmap;
        for y in [0, 150, 299] {
            for x in [0, 1, 120, 238, 239] {
                assert!(
                    near(thumb.pixel(x, y), [30, 40, 210], 3),
                    "{x},{y}: {:?}",
                    thumb.pixel(x, y)
                );
            }
        }
    }

    #[test]
    fn a_square_cover_sits_whole_on_its_blurred_darkened_copy() {
        let bytes = png(500, 500, RED, (100, BLUE));
        let thumb = make(Recipe::Thumb(ThumbSize::S240), &bytes).bitmap;
        // The cover is 240×240 in rows 30 to 269, its blue stripes 48 wide.
        assert!(near(thumb.pixel(120, 150), [220, 30, 30], 2));
        assert!(near(thumb.pixel(2, 150), [30, 40, 210], 2));
        assert!(near(thumb.pixel(120, 31), [220, 30, 30], 2));
        // Above and below: the 4:5 middle of the cover, 35 % darker and blurred.
        let above = thumb.pixel(120, 10);
        assert!(
            above[0] < 160 && above[0] > 100 && above[2] < 40,
            "{above:?}"
        );
        let corner = thumb.pixel(0, 5);
        assert!(
            corner[2] < 140 && corner[2] > 80 && corner[0] > 25,
            "{corner:?}"
        );
        assert!(thumb.pixels.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
    }

    #[test]
    fn transparent_covers_become_opaque_and_mask_rounds_the_corners() {
        let bytes = encode(&picture(400, 500, 0), 400, 500, ImageFormat::Png);
        let mut thumb = make(Recipe::Thumb(ThumbSize::S160), &bytes).bitmap;
        assert!(
            thumb
                .pixels
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| *p == SURFACE.premultiplied())
        );
        Recipe::Thumb(ThumbSize::S160).mask(&mut thumb);
        assert_eq!(thumb.pixel(0, 0), [0, 0, 0, 0]);
        assert_eq!(thumb.pixel(159, 199), [0, 0, 0, 0]);
        assert_eq!(thumb.pixel(80, 100), SURFACE.premultiplied());
        let mut backdrop = Bitmap::filled(480, 270, Colour::WHITE);
        Recipe::Backdrop.mask(&mut backdrop);
        assert_eq!(backdrop.pixel(0, 0), [255; 4]);
    }

    #[test]
    fn backdrop_is_darkened_and_fades_to_bg_at_the_top() {
        let bytes = png(400, 500, Colour::WHITE, (0, Colour::WHITE));
        let backdrop = make(Recipe::Backdrop, &bytes).bitmap;
        assert!(near(backdrop.pixel(240, 200), [89, 89, 89], 1));
        // 75 % `bg` over the darkened white.
        assert!(
            near(backdrop.pixel(240, 0), [35, 35, 40], 1),
            "{:?}",
            backdrop.pixel(240, 0)
        );
        assert!((4..80).all(|y| backdrop.pixel(100, y)[0] >= backdrop.pixel(100, y - 4)[0]));
        assert!(
            backdrop
                .pixels
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| p[3] == 255)
        );
    }

    #[test]
    fn ambient_colour_of_made_images() {
        // Mostly grey with an orange third: the orange is dominant and the most saturated.
        let mut bitmap = Bitmap::filled(400, 500, Colour::rgb(120, 120, 120));
        bitmap.draw(&Bitmap::filled(400, 170, Colour::rgb(235, 130, 30)), 0, 330);
        let bytes = encode(&bitmap.pixels, 400, 500, ImageFormat::Jpeg);
        for recipe in [
            Recipe::Thumb(ThumbSize::S240),
            Recipe::Fit {
                width: 200,
                height: 200,
            },
        ] {
            let ambient = make(recipe, &bytes).ambient;
            assert!(
                ambient.r > 200 && ambient.g > 100 && ambient.g < 160 && ambient.b < 70,
                "{recipe:?} {ambient:?}"
            );
        }
        let grey = encode(
            &Bitmap::filled(64, 80, Colour::rgb(90, 90, 90)).pixels,
            64,
            80,
            ImageFormat::Png,
        );
        assert_eq!(
            make(Recipe::Thumb(ThumbSize::S160), &grey).ambient,
            Colour::rgb(90, 90, 90)
        );
    }

    /// The bounding box of the light title pixels: left, top, right, bottom (exclusive).
    fn title_ink(bitmap: &Bitmap) -> (u32, u32, u32, u32) {
        let mut ink = (u32::MAX, u32::MAX, 0, 0);
        for y in 0..bitmap.height {
            for x in 0..bitmap.width {
                if bitmap.pixel(x, y)[..3].iter().all(|&v| v > 160) {
                    ink = (
                        ink.0.min(x),
                        ink.1.min(y),
                        ink.2.max(x + 1),
                        ink.3.max(y + 1),
                    );
                }
            }
        }
        ink
    }

    #[test]
    fn generated_cover_without_an_image_centres_the_title_in_a_frame() {
        let fonts = crate::text::test_fonts();
        let thumb = ThumbSize::S240
            .generated(None, "Orbit Kings", fonts)
            .unwrap()
            .bitmap;
        assert_eq!((thumb.width, thumb.height), (240, 300));
        let (left, top, right, bottom) = title_ink(&thumb);
        assert!(((left + right) / 2).abs_diff(120) <= 3, "{left} {right}");
        assert!(((top + bottom) / 2).abs_diff(150) <= 12, "{top} {bottom}");
        assert!(bottom - top < 120 && right - left < 191);
        // The frame 11 pixels in is lighter than the plate around it.
        assert!(thumb.pixel(120, 11)[0] > thumb.pixel(120, 6)[0] + 20);
        assert!(thumb.pixel(120, 288)[0] > thumb.pixel(120, 294)[0] + 20);
        // The plate darkens from top to bottom.
        assert!(thumb.pixel(120, 30)[0] > thumb.pixel(120, 270)[0]);
        assert!(thumb.pixels.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
        // A long title takes at most four lines and stays inside the frame.
        let long = "The Ultimate Collection of Very Long Titles That Never End on One Cover";
        let thumb = ThumbSize::S240.generated(None, long, fonts).unwrap().bitmap;
        let (left, top, right, bottom) = title_ink(&thumb);
        assert!(left > 11 && top > 11 && right < 229 && bottom < 289);
        assert!(
            bottom - top > 3 * 42 && bottom - top < 5 * 47,
            "{top} {bottom}"
        );
    }

    #[test]
    fn generated_cover_with_a_screenshot_has_it_on_top_and_the_title_below() {
        let fonts = crate::text::test_fonts();
        let size = ThumbSize::S160;
        let shot = png(320, 256, BLUE, (0, BLUE));
        let title = "Turrican II: The Final Fight and More";
        let thumb = size
            .generated(Some(Image::read(&shot).unwrap()), title, fonts)
            .unwrap();
        assert!(near(thumb.bitmap.pixel(80, 0), [30, 40, 210], 0));
        assert!(near(thumb.bitmap.pixel(0, 119), [30, 40, 210], 0));
        assert!(!near(thumb.bitmap.pixel(0, 120), [30, 40, 210], 20));
        // Two lines at most, in the middle of rows 120 to 199.
        let (_, top, _, bottom) = title_ink(&thumb.bitmap);
        assert!(
            top > 120 && bottom < 200 && bottom - top < 3 * 31,
            "{top} {bottom}"
        );
        assert!(((top + bottom) / 2).abs_diff(160) <= 10, "{top} {bottom}");
        assert!(thumb.ambient.b > 150 && thumb.ambient.r < 60);
        let damaged = &shot[..shot.len() / 3];
        assert!(
            Image::read(damaged)
                .and_then(|image| size.generated(Some(image), title, fonts))
                .is_err()
        );
    }
}
