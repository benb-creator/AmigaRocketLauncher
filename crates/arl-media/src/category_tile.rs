//! Category tiles for the stick catalog (`stick-catalog.md` 7): drawn on the PC as in the Library
//! (`ux.md` 2.1), at the 2/3 of 1280×720, since the front end draws no text into pictures.

use crate::scale::Area;
use crate::text::{Face, Fit, TextLayout, TextStyle};
use crate::thumb::{SURFACE, TEXT, TEXT_DIM};
use crate::{Bitmap, Colour, FontSet, StickPicture};

/// A category tile: in the upper part a 2×2 mosaic of covers of its games, or the dots of an
/// "All" tile; below, on `surface`, the name and the number of games.
#[derive(Clone, Copy, Debug)]
pub struct CategoryTile<'a> {
    pub name: &'a str,
    /// "214 games".
    pub count: &'a str,
    pub top: CategoryTop<'a>,
}

/// The upper part of a category tile.
#[derive(Clone, Copy, Debug)]
pub enum CategoryTop<'a> {
    /// Up to four covers in 4:5, each showing its middle; cells without one stay `surface`.
    Covers(&'a [&'a Bitmap]),
    /// The `all` icon of an "All" tile, white with alpha, 64 pixels.
    Dots(&'a Bitmap),
}

impl CategoryTile<'_> {
    /// The tile at the size of `StickPicture::Tile`, its corners transparent.
    pub fn draw(&self, fonts: &FontSet) -> Bitmap {
        // Units of `ux.md` to pixels at 720p; the sizes of `CategoryFace` in `arl-ui`.
        const SCALE: f32 = 2.0 / 3.0;
        const DOTS_OPACITY: f32 = 0.55;
        let (width, height) = StickPicture::Tile.size();
        let mosaic = (176.0 * SCALE).round() as u32;
        let padding = 14.0 * SCALE;
        let mut tile = Bitmap::filled(width, height, SURFACE);
        match self.top {
            CategoryTop::Covers(covers) => {
                let (half_width, half_height) = (width / 2, mosaic / 2);
                for (n, cover) in covers.iter().take(4).enumerate() {
                    let (column, row) = (n as u32 % 2, n as u32 / 2);
                    let cell_height = if row == 0 {
                        half_height
                    } else {
                        mosaic - half_height
                    };
                    let aspect = f64::from(half_width) / f64::from(cell_height);
                    let area = Area::centred(cover.width, cover.height, aspect);
                    let cell = cover.scaled(area, half_width, cell_height);
                    tile.draw(
                        &cell,
                        (column * half_width) as i32,
                        (row * half_height) as i32,
                    );
                }
                let divider = 3.0 * SCALE;
                let (middle, centre) = (half_width as f32, half_height as f32);
                tile.fill_rect(middle - divider / 2.0, 0.0, divider, mosaic as f32, SURFACE);
                tile.fill_rect(0.0, centre - divider / 2.0, width as f32, divider, SURFACE);
            }
            CategoryTop::Dots(dots) => {
                let mut dots = dots.clone();
                dots.tint(Colour {
                    a: (DOTS_OPACITY * 255.0).round() as u8,
                    ..TEXT_DIM
                });
                let x = (width as i32 - dots.width as i32) / 2;
                tile.draw(&dots, x, (mosaic as i32 - dots.height as i32) / 2);
            }
        }
        // Name and count, together centred in the lower part, placed by their line boxes.
        let style = |face| TextStyle::new(face, 24.0, 32.0).scaled(SCALE);
        let fit = |lines| Fit {
            width: width as f32 - 2.0 * padding,
            lines,
            ..Fit::default()
        };
        let name = TextLayout::new(fonts, self.name, style(Face::SemiBold), &fit(2));
        let count = TextLayout::new(fonts, self.count, style(Face::Regular), &fit(1));
        let line = 32.0 * SCALE;
        let boxes = (name.lines() + 1) as f32 * line;
        let mut top = mosaic as f32 + (height as f32 - mosaic as f32 - boxes) / 2.0;
        for (text, colour) in [(&name, TEXT), (&count, TEXT_DIM)] {
            let (left, above) = text.origin();
            let x = padding.round() as i32 - left as i32;
            text.draw(&mut tile, x, top.round() as i32 - above as i32, colour);
            top += text.lines() as f32 * line;
        }
        tile.round_corners(4.0);
        tile
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::test_fonts;

    fn mean(tile: &Bitmap, x: std::ops::Range<u32>, y: std::ops::Range<u32>) -> [u32; 3] {
        let mut sum = [0; 3];
        let mut count = 0;
        for y in y {
            for x in x.clone() {
                let pixel = tile.pixel(x, y);
                (0..3).for_each(|i| sum[i] += u32::from(pixel[i]));
                count += 1;
            }
        }
        sum.map(|value| value / count)
    }

    #[test]
    fn category_tile_has_four_covers_name_and_count() {
        let colours = [
            Colour::rgb(200, 0, 0),
            Colour::rgb(0, 200, 0),
            Colour::rgb(0, 0, 200),
            Colour::rgb(200, 200, 0),
        ];
        let covers = colours.map(|colour| Bitmap::filled(160, 200, colour));
        let covers: Vec<&Bitmap> = covers.iter().collect();
        let tile = CategoryTile {
            name: "Shoot 'em up",
            count: "214 games",
            top: CategoryTop::Covers(&covers),
        }
        .draw(test_fonts());
        assert_eq!((tile.width, tile.height), StickPicture::Tile.size());
        // The middle of each cell has its cover's colour.
        for (n, colour) in colours.iter().enumerate() {
            let (x, y) = (20 + 72 * (n as u32 % 2), 15 + 58 * (n as u32 / 2));
            assert_eq!(
                mean(&tile, x..x + 30, y..y + 25),
                [colour.r, colour.g, colour.b].map(u32::from)
            );
        }
        // Text below the mosaic: brighter than the plate.
        let plate = [SURFACE.r, SURFACE.g, SURFACE.b].map(u32::from);
        let lower = mean(&tile, 9..135, 125..170);
        assert!(lower[0] > plate[0] + 5, "{lower:?}");
        // Corners on bg once flattened.
        assert_eq!(tile.pixel(0, 0)[3], 0);
        assert_eq!(tile.pixel(72, 90)[3], 255);
    }

    #[test]
    fn all_tile_shows_the_dots_and_few_covers_leave_the_plate() {
        let dots = Bitmap::filled(64, 64, Colour::WHITE);
        let tile = CategoryTile {
            name: "All",
            count: "1 game",
            top: CategoryTop::Dots(&dots),
        }
        .draw(test_fonts());
        let plate = [SURFACE.r, SURFACE.g, SURFACE.b].map(u32::from);
        assert!(mean(&tile, 60..84, 50..66)[0] > plate[0] + 40);
        assert_eq!(mean(&tile, 2..20, 10..30), plate);

        let red = Bitmap::filled(40, 50, Colour::rgb(200, 0, 0));
        let tile = CategoryTile {
            name: "Racing",
            count: "1 game",
            top: CategoryTop::Covers(&[&red]),
        }
        .draw(test_fonts());
        assert_eq!(mean(&tile, 20..50, 15..40), [200, 0, 0]);
        assert_eq!(mean(&tile, 92..122, 15..40), plate);
    }
}
