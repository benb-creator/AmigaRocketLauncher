//! Thumbnail and backdrop recipes: a cover fitted to 4:5 by the rule of `ux.md` 1.4, the
//! blurred backdrop of 1.6, and generated covers.

use std::sync::Arc;

use crate::decode::{DecodeError, Image};
use crate::scale::{Area, Filter};
use crate::shape::Shape;
use crate::text::{Face, Fit, TextLayout, TextStyle};
use crate::{Bitmap, Colour, FontSet};

/// `bg` of `ux.md` 1.1: the screen, under the pictures of the stick catalog.
pub(crate) const BG: Colour = Colour::rgb(0x11, 0x12, 0x18);
/// `surface` of `ux.md` 1.1: under transparent covers, the plate of category tiles.
pub(crate) const SURFACE: Colour = Colour::rgb(0x1C, 0x1E, 0x28);
/// `text` of `ux.md` 1.1: the words and moons of generated covers.
pub(crate) const TEXT: Colour = Colour::rgb(0xEB, 0xEB, 0xEB);
/// `text-dim` of `ux.md` 1.1: counts.
pub(crate) const TEXT_DIM: Colour = Colour::rgb(0xA9, 0xAD, 0xBA);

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

    /// A generated cover (`docs/design/icons/README.md` 5), a poster: the screenshot or a drawn
    /// motif at the top, the genre above it, the title in large letters below, then year and
    /// publisher; the colours come from the genre and the title. The corner of the badge (top
    /// right) is kept free of text. Like `Recipe::make`, without the corners.
    pub fn generated(
        self,
        screenshot: Option<Image>,
        cover: &CoverFacts,
        fonts: &FontSet,
    ) -> Result<Thumb, DecodeError> {
        // Sizes and places are on the design's grid of 240×300.
        const SMALL_PRINT: Colour = Colour::rgba(0xEB, 0xEB, 0xEB, 204);
        // Size, line and most lines of the title, largest first.
        const TITLES: [(f32, f32, usize); 5] = [
            (52.0, 47.0, 2),
            (44.0, 40.0, 2),
            (36.0, 33.0, 3),
            (30.0, 28.0, 3),
            (26.0, 25.0, 4),
        ];
        let (width, height) = (self.width(), self.height());
        let grid = width as f32 / 240.0;
        let hash = cover
            .title
            .to_lowercase()
            .bytes()
            .fold(0x811C_9DC5_u32, |hash, byte| {
                (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
            });
        let palette = Palette::new(cover.genre.as_deref(), hash);
        let mut bitmap = Bitmap::filled(width, height, palette.bottom);
        bitmap.fade_rows(0, height, palette.top, 1.0, 0.0);

        // The title in the first size that fits without breaking a word, else the smallest, cut.
        let upper = cover.title.to_uppercase();
        let mut title = None;
        for (size, line, lines) in TITLES {
            let style = TextStyle::new(Face::Title, size, line).scaled(grid);
            let fit = Fit {
                width: 204.0 * grid,
                lines,
                ..Fit::default()
            };
            let layout = TextLayout::new(fonts, &upper, style, &fit);
            let fits = !layout.is_cut() && !layout.is_broken();
            title = Some((size, line, layout));
            if fits {
                break;
            }
        }
        let (size, line, title) = title.expect("sizes to try");
        let publisher = cover.publisher.as_deref().map(str::trim);
        let credit: Vec<String> = cover
            .year
            .map(|year| year.to_string())
            .into_iter()
            .chain(
                publisher
                    .filter(|name| !name.is_empty())
                    .map(str::to_uppercase),
            )
            .collect();
        let last = if credit.is_empty() { 276.0 } else { 250.0 };
        let first = last - (title.lines().max(1) - 1) as f32 * line;
        // The picture fades out over 40 above F, 10 above the top of the title's capitals.
        let fade = (first - 0.7 * size - 10.0).min(204.0);

        let mut picture = Bitmap::new(width, (204.0 * grid).round() as u32);
        let shot = screenshot.is_some();
        match screenshot {
            Some(image) => {
                let area = Area::centred(
                    image.width(),
                    image.height(),
                    f64::from(width) / f64::from(picture.height),
                );
                // Screenshots of Amiga size keep their pixels; larger ones are photos or scans.
                let filter = if image.width() <= 400 {
                    Filter::Sharp
                } else {
                    Filter::Smooth
                };
                picture.draw(&image.decode(area, width, picture.height, filter)?, 0, 0);
            }
            None => Motif::of(hash).draw(&mut picture, &palette, hash & 1 << 16 != 0, grid),
        }
        picture.mask_rows(|y| (fade - (y + 0.5) / grid) / 40.0);
        bitmap.draw(&picture, 0, 0);
        bitmap.fade_rows(0, (60.0 * grid).round() as u32, Colour::BLACK, 0.4, 0.0);

        // Small print and title, placed by their baselines; the label ends before the badge at 186.
        let place = |layout: &TextLayout, baseline: f32| {
            let (left, _) = layout.origin();
            (
                (18.0 * grid).round() as i32 - left as i32,
                (baseline * grid).round() as i32 - layout.baseline() as i32,
            )
        };
        if let Some(label) = &cover.label {
            let style = TextStyle::new(Face::SemiBold, 12.0, 16.0)
                .spaced(1.2)
                .scaled(grid);
            let fit = Fit {
                width: 160.0 * grid,
                lines: 1,
                ..Fit::default()
            };
            let layout = TextLayout::new(fonts, &label.to_uppercase(), style, &fit);
            let (x, y) = place(&layout, 32.0);
            layout.draw(&mut bitmap, x, y, SMALL_PRINT);
        }
        let (x, y) = place(&title, first);
        title.draw(&mut bitmap, x, y, TEXT);
        if !credit.is_empty() {
            bitmap.fill_rect(
                18.0 * grid,
                262.0 * grid,
                24.0 * grid,
                2.0 * grid,
                palette.art,
            );
            let style = TextStyle::new(Face::SemiBold, 13.0, 16.0)
                .spaced(0.8)
                .scaled(grid);
            let fit = Fit {
                width: 204.0 * grid,
                lines: 1,
                ..Fit::default()
            };
            let layout = TextLayout::new(fonts, &credit.join(" · "), style, &fit);
            let (x, y) = place(&layout, 284.0);
            layout.draw(&mut bitmap, x, y, SMALL_PRINT);
        }
        let mut edge = Shape::Ring(grid).draw(width, height, 6.0 * self.scale());
        edge.tint(Colour::rgba(255, 255, 255, 26));
        bitmap.draw(&edge, 0, 0);
        let ambient = if shot { bitmap.ambient() } else { palette.art };
        Ok(Thumb { bitmap, ambient })
    }
}

/// What a generated cover says: the title and the small print around it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct CoverFacts {
    pub title: Arc<str>,
    /// The id of the main genre in the genre tree ("shooter/shmup"); its first part gives the colours.
    pub genre: Option<Arc<str>>,
    /// Above the title: the name of the main genre, or the kind of an application, demo or disk
    /// magazine.
    pub label: Option<Arc<str>>,
    pub year: Option<u16>,
    pub publisher: Option<Arc<str>>,
}

impl CoverFacts {
    /// Changes when generated covers change, so that cached ones are made again.
    pub const VERSION: u8 = 2;
}

/// The colours of a generated cover.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Palette {
    /// The background from the top to the bottom.
    top: Colour,
    bottom: Colour,
    /// The motif and the rule above the credit.
    art: Colour,
    /// The shadow of the planet.
    shade: Colour,
}

impl Palette {
    /// The hue of the genre, turned by up to 12° by the title's `hash`; for an unknown genre a hue
    /// of the hash, a little greyer.
    fn new(genre: Option<&str>, hash: u32) -> Palette {
        const HUES: [(&str, f32); 15] = [
            ("shooter", 0.0),
            ("action-adventure", 18.0),
            ("racing", 36.0),
            ("educational", 54.0),
            ("strategy", 84.0),
            ("sports", 125.0),
            ("adventure", 158.0),
            ("puzzle", 178.0),
            ("platform", 198.0),
            ("simulation", 218.0),
            ("other", 238.0),
            ("rpg", 262.0),
            ("arcade", 286.0),
            ("board", 312.0),
            ("fighting", 338.0),
        ];
        let main = genre.and_then(|genre| genre.split('/').next());
        let (hue, grey) = match HUES.iter().find(|(id, _)| Some(*id) == main) {
            Some((_, hue)) => (hue + ((hash >> 8) % 5) as f32 * 6.0 - 12.0, 1.0),
            None => (((hash >> 20) % 360) as f32, 0.8),
        };
        let hsl = |turn: f32, saturation: f32, lightness: f32| {
            Colour::hsl(hue + turn, saturation * grey, lightness)
        };
        Palette {
            top: hsl(0.0, 0.5, 0.34),
            bottom: hsl(-24.0, 0.5, 0.13),
            art: hsl(28.0, 0.72, 0.6),
            shade: hsl(-40.0, 0.6, 0.3),
        }
    }
}

/// The picture of a generated cover without a screenshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Motif {
    /// A setting sun cut by gaps.
    Sun,
    /// A planet with its shadow and two moons.
    Planet,
    /// Three rings around a point at the left.
    Rings,
    /// Four bars, widening downwards.
    Bars,
}

impl Motif {
    fn of(hash: u32) -> Motif {
        [Motif::Sun, Motif::Planet, Motif::Rings, Motif::Bars][hash as usize % 4]
    }

    /// Draws the motif on the picture, which is 240 grid units wide, `grid` pixels each.
    fn draw(self, picture: &mut Bitmap, palette: &Palette, mirrored: bool, grid: f32) {
        let x = |x: f32| (if mirrored { 240.0 - x } else { x }) * grid;
        let faded = |colour: Colour, opacity: f32| Colour {
            a: (opacity * 255.0).round() as u8,
            ..colour
        };
        match self {
            Motif::Sun => {
                const GAPS: [(f32, f32); 4] = [
                    (112.0, 116.0),
                    (126.0, 132.0),
                    (142.0, 150.0),
                    (160.0, 170.0),
                ];
                picture.fill_circle((x(120.0), 104.0 * grid), 76.0 * grid, None, palette.art);
                picture.mask_rows(|y| {
                    let (top, bottom) = (y / grid, (y + 1.0) / grid);
                    let gaps: f32 = GAPS
                        .iter()
                        .map(|&(from, to)| (bottom.min(to) - top.max(from)).max(0.0))
                        .sum();
                    1.0 - gaps * grid
                });
            }
            Motif::Planet => {
                let discs = [
                    (104.0, 100.0, 78.0, palette.art),
                    (84.0, 82.0, 78.0, faded(palette.shade, 0.4)),
                    (204.0, 140.0, 9.0, faded(TEXT, 0.85)),
                    (214.0, 90.0, 3.5, faded(TEXT, 0.7)),
                ];
                for (left, top, radius, colour) in discs {
                    picture.fill_circle((x(left), top * grid), radius * grid, None, colour);
                }
            }
            Motif::Rings => {
                for (radius, opacity) in [(44.0, 0.9), (84.0, 0.6), (124.0, 0.35)] {
                    let colour = faded(palette.art, opacity);
                    picture.fill_circle(
                        (x(72.0), 150.0 * grid),
                        radius * grid,
                        Some(12.0 * grid),
                        colour,
                    );
                }
            }
            Motif::Bars => {
                let bars = [
                    (40.0, 60.0, 12.0, 1.0),
                    (62.0, 108.0, 14.0, 0.8),
                    (86.0, 160.0, 16.0, 0.6),
                    (112.0, 216.0, 18.0, 0.4),
                ];
                for (top, width, height, opacity) in bars {
                    let colour = faded(palette.art, opacity);
                    let left = (120.0 - width / 2.0) * grid;
                    picture.fill_rect(left, top * grid, width * grid, height * grid, colour);
                }
            }
        }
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
                backdrop.fade_rows(0, 65, BG, 0.75, 0.0);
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

    /// The bounding box of the light text pixels in `rows`: left, top, right, bottom (exclusive).
    fn ink(bitmap: &Bitmap, rows: std::ops::Range<u32>) -> (u32, u32, u32, u32) {
        let mut ink = (u32::MAX, u32::MAX, 0, 0);
        for y in rows {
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

    fn facts(
        title: &str,
        genre: Option<&str>,
        year: Option<u16>,
        publisher: Option<&str>,
    ) -> CoverFacts {
        CoverFacts {
            title: title.into(),
            genre: genre.map(Into::into),
            label: genre.map(|genre| genre.to_uppercase().into()),
            year,
            publisher: publisher.map(Into::into),
        }
    }

    const SIZES: [ThumbSize; 3] = [ThumbSize::S160, ThumbSize::S240, ThumbSize::S480];
    const NIGHT: Colour = Colour::rgb(20, 24, 70);

    /// A dark screenshot of one colour, so that the light pixels are the words.
    fn night() -> Vec<u8> {
        png(320, 256, NIGHT, (0, NIGHT))
    }

    #[test]
    fn generated_covers_have_the_size_of_the_thumbnail_and_are_opaque() {
        let fonts = crate::text::test_fonts();
        let shot = night();
        let cover = facts(
            "Nebula Run",
            Some("shooter"),
            Some(1991),
            Some("Orbit Works"),
        );
        for size in SIZES {
            for screenshot in [None, Some(&shot)] {
                let image = screenshot.map(|bytes| Image::read(bytes).unwrap());
                let thumb = size.generated(image, &cover, fonts).unwrap().bitmap;
                assert_eq!((thumb.width, thumb.height), (size.width(), size.height()));
                assert!(thumb.pixels.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
            }
        }
        let damaged = &shot[..shot.len() / 3];
        assert!(
            Image::read(damaged)
                .and_then(|image| ThumbSize::S160.generated(Some(image), &cover, fonts))
                .is_err()
        );
    }

    #[test]
    fn generated_covers_are_the_same_every_time() {
        let fonts = crate::text::test_fonts();
        let cover = facts("Solar Sails", Some("platform"), Some(1989), Some("Kestrel"));
        let make = |cover: &CoverFacts| ThumbSize::S240.generated(None, cover, fonts).unwrap();
        assert_eq!(make(&cover), make(&cover));
        let shot = night();
        let with_shot = |cover: &CoverFacts| {
            ThumbSize::S160
                .generated(Some(Image::read(&shot).unwrap()), cover, fonts)
                .unwrap()
        };
        assert_eq!(with_shot(&cover), with_shot(&cover));
        // Another title or another year is another cover.
        let other = CoverFacts {
            title: "Solar Wind".into(),
            ..cover.clone()
        };
        assert_ne!(make(&cover).bitmap, make(&other).bitmap);
        let later = CoverFacts {
            year: Some(1990),
            ..cover.clone()
        };
        assert_ne!(make(&cover).bitmap, make(&later).bitmap);
    }

    #[test]
    fn colours_come_from_the_genre_and_the_title() {
        let hash = |title: &str| {
            title.bytes().fold(0x811C_9DC5_u32, |hash, byte| {
                (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
            })
        };
        // The examples of the design.
        let top = |genre, title| Palette::new(genre, hash(title)).top;
        assert_eq!(
            top(Some("shooter"), "nebula run"),
            Colour::rgb(0x82, 0x2B, 0x2B)
        );
        assert_eq!(
            top(Some("platform"), "solar sails"),
            Colour::rgb(0x2B, 0x68, 0x82)
        );
        assert_eq!(
            top(Some("rpg"), "dungeon of ash"),
            Colour::rgb(0x54, 0x2B, 0x82)
        );
        assert_eq!(top(None, "aardvarks"), Colour::rgb(0x78, 0x79, 0x34));
        assert_eq!(
            Palette::new(Some("shooter/shmup/vertical"), hash("nebula run")),
            Palette::new(Some("shooter"), hash("nebula run"))
        );
        // A genre the table does not know counts as unknown.
        assert_eq!(
            Palette::new(Some("pinball-wizardry"), 7),
            Palette::new(None, 7)
        );
        // Titles turn the genre's hue by at most 12°: sports (125°) stays green.
        for title in [
            "kick off",
            "sensible soccer",
            "speedball 2",
            "pga tour golf",
            "jahangir khan",
        ] {
            let Palette {
                top, bottom, art, ..
            } = Palette::new(Some("sports"), hash(title));
            for colour in [top, art] {
                assert!(
                    colour.g > colour.r && colour.g > colour.b,
                    "{title}: {colour:?}"
                );
            }
            assert!(bottom.g < 60 && art.g > 180, "{title}");
        }

        let fonts = crate::text::test_fonts();
        let cover = facts(
            "Nebula Run",
            Some("shooter"),
            Some(1991),
            Some("Orbit Works"),
        );
        let palette = Palette::new(Some("shooter"), hash("nebula run"));
        let thumb = ThumbSize::S240.generated(None, &cover, fonts).unwrap();
        assert_eq!(thumb.ambient, palette.art);
        // Bars (motif 3) in art at the top; the background goes to the bottom colour.
        assert!(near(
            thumb.bitmap.pixel(120, 46),
            [palette.art.r, palette.art.g, palette.art.b],
            30
        ));
        let [r, g, b, _] = thumb.bitmap.pixel(236, 290);
        assert!(
            r.abs_diff(palette.bottom.r) < 12
                && g.abs_diff(palette.bottom.g) < 12
                && b.abs_diff(palette.bottom.b) < 12
        );
        assert!(thumb.bitmap.pixel(236, 150)[0] > thumb.bitmap.pixel(236, 290)[0]);
    }

    #[test]
    fn a_screenshot_fills_the_top_and_fades_above_the_title() {
        let fonts = crate::text::test_fonts();
        let cover = facts(
            "Nebula Run",
            Some("shooter"),
            Some(1991),
            Some("Orbit Works"),
        );
        let shot = png(320, 256, BLUE, (0, BLUE));
        let thumb = ThumbSize::S240
            .generated(Some(Image::read(&shot).unwrap()), &cover, fonts)
            .unwrap();
        // Two lines of 52 end at 250: opaque to 117, gone at 157; the top is shaded.
        assert!(near(thumb.bitmap.pixel(120, 80), [30, 40, 210], 2));
        assert!(near(thumb.bitmap.pixel(230, 115), [30, 40, 210], 4));
        assert!(!near(thumb.bitmap.pixel(230, 158), [30, 40, 210], 60));
        assert!(thumb.bitmap.pixel(120, 2)[2] < 150);
        assert!(thumb.ambient.b > 150 && thumb.ambient.r < 60);
    }

    #[test]
    fn words_fit_their_places_and_keep_the_badge_corner_free() {
        let fonts = crate::text::test_fonts();
        let shot = night();
        let long = "The Incredibly Long Journey of Captain Quillfeather and the Clockwork Compass";
        let covers = [
            facts(
                long,
                Some("board, cards and casino"),
                Some(1990),
                Some("Blue Meridian Interactive Entertainment"),
            ),
            facts(
                "Supercalifragilisticexpialidocious",
                Some("rpg"),
                None,
                Some("Tallow"),
            ),
            facts("Zeta", Some("puzzle"), None, None),
            facts("Nebula Run", None, Some(1991), None),
        ];
        for size in SIZES {
            let grid = size.width() as f32 / 240.0;
            let at = |units: f32| (units * grid).round() as u32;
            for cover in &covers {
                let image = Image::read(&shot).unwrap();
                let thumb = size.generated(Some(image), cover, fonts).unwrap().bitmap;
                let all = ink(&thumb, 0..thumb.height);
                assert!(
                    all.0 + 1 >= at(18.0) && all.2 <= at(222.0) + 1,
                    "{size:?} {cover:?}: {all:?}"
                );
                // Nothing in the badge's corner; the label ends before it.
                let badge = (at(186.0)..at(231.0), at(9.0)..at(53.0));
                assert!(
                    badge
                        .1
                        .clone()
                        .all(|y| badge.0.clone().all(|x| thumb.pixel(x, y)[0] < 160)),
                    "{size:?} {cover:?}"
                );
                let label = ink(&thumb, 0..at(60.0));
                assert_eq!(label.0 == u32::MAX, cover.label.is_none());
                assert!(label.2 <= at(186.0), "{size:?} {cover:?}: {label:?}");
                // The title stays between the picture and the credit, the credit above the edge.
                let title = ink(&thumb, at(60.0)..at(256.0));
                assert!(
                    title.1 >= at(140.0) && title.3 <= at(256.0),
                    "{size:?} {cover:?}: {title:?}"
                );
                assert!(all.3 <= at(292.0), "{size:?} {cover:?}: {all:?}");
            }
        }
        // A short title in the largest size, at the bottom without a credit: capitals of 0.7 × 52.
        let thumb = ThumbSize::S240
            .generated(Some(Image::read(&shot).unwrap()), &covers[2], fonts)
            .unwrap()
            .bitmap;
        let (_, top, _, bottom) = ink(&thumb, 60..300);
        assert!(
            bottom.abs_diff(276) <= 2 && (bottom - top).abs_diff(36) <= 3,
            "{top} {bottom}"
        );
    }
}
