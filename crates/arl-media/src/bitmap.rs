use crate::Colour;
use crate::colour::mul;

/// An image in memory: RGBA, premultiplied alpha, rows from the top.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bitmap {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl Bitmap {
    /// The bitmap as a PNG file, for screenshots; it must be opaque.
    pub fn png(&self) -> Vec<u8> {
        use image::ImageEncoder;
        let mut file = Vec::new();
        let encoder = image::codecs::png::PngEncoder::new(&mut file);
        // Writing into memory fails only for pixels that do not match the size.
        encoder
            .write_image(
                &self.pixels,
                self.width,
                self.height,
                image::ExtendedColorType::Rgba8,
            )
            .expect("the pixels match the size");
        file
    }

    /// A transparent bitmap.
    pub fn new(width: u32, height: u32) -> Bitmap {
        Bitmap {
            width,
            height,
            pixels: vec![0; width as usize * height as usize * 4],
        }
    }

    /// A bitmap of one colour.
    pub fn filled(width: u32, height: u32, colour: Colour) -> Bitmap {
        Bitmap {
            width,
            height,
            pixels: colour
                .premultiplied()
                .repeat(width as usize * height as usize),
        }
    }

    /// The pixel at `x`, `y`, premultiplied.
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let i = (y as usize * self.width as usize + x as usize) * 4;
        [
            self.pixels[i],
            self.pixels[i + 1],
            self.pixels[i + 2],
            self.pixels[i + 3],
        ]
    }

    /// The part of `width`×`height` at `left`, `top`, which lies inside the bitmap.
    pub fn cropped(&self, left: u32, top: u32, width: u32, height: u32) -> Bitmap {
        let (row, left, width) = (
            self.width as usize * 4,
            left as usize * 4,
            width as usize * 4,
        );
        let pixels = (top as usize..(top + height) as usize)
            .flat_map(|y| &self.pixels[y * row + left..][..width])
            .copied()
            .collect();
        Bitmap {
            width: (width / 4) as u32,
            height,
            pixels,
        }
    }

    /// Draws `source` over this bitmap with its top left corner at `x`, `y`; what lies outside is cut off.
    pub fn draw(&mut self, source: &Bitmap, x: i32, y: i32) {
        let left = x.max(0);
        let right = (x + source.width as i32).min(self.width as i32);
        if left >= right {
            return;
        }
        let row_bytes = (right - left) as usize * 4;
        for row in y.max(0)..(y + source.height as i32).min(self.height as i32) {
            let from = ((row - y) as usize * source.width as usize + (left - x) as usize) * 4;
            let to = (row as usize * self.width as usize + left as usize) * 4;
            let target = &mut self.pixels[to..to + row_bytes];
            for (dst, src) in target.as_chunks_mut::<4>().0.iter_mut().zip(
                source.pixels[from..from + row_bytes]
                    .as_chunks::<4>()
                    .0
                    .iter(),
            ) {
                let rest = 255 - u32::from(src[3]);
                for i in 0..4 {
                    dst[i] = src[i].saturating_add(mul(dst[i].into(), rest));
                }
            }
        }
    }

    /// Makes the bitmap opaque, as if drawn over `under`.
    pub fn flatten(&mut self, under: Colour) {
        let under = under.premultiplied();
        for pixel in self.pixels.as_chunks_mut::<4>().0.iter_mut() {
            let rest = 255 - u32::from(pixel[3]);
            for i in 0..3 {
                pixel[i] = pixel[i].saturating_add(mul(under[i].into(), rest));
            }
            pixel[3] = 255;
        }
    }

    /// Mixes the colours with black by `amount` (0 to 1); alpha stays. The result is dithered,
    /// so that dark gradients do not fall into bands.
    pub fn darken(&mut self, amount: f32) {
        // A 4×4 ordered dither replaces rounding; the factor is 16.16 fixed point.
        const BAYER: [u32; 16] = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
        let keep = ((1.0 - amount.clamp(0.0, 1.0)) * 65536.0) as u32;
        let width = self.width.max(1) as usize;
        for (i, pixel) in self.pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let threshold = (2 * BAYER[i / width % 4 * 4 + i % width % 4] + 1) << 11;
            for value in &mut pixel[..3] {
                *value = ((u32::from(*value) * keep + threshold) >> 16) as u8;
            }
        }
    }

    /// Multiplies every pixel by `colour`, as a texture tint does: white becomes the colour.
    pub fn tint(&mut self, colour: Colour) {
        let a = u32::from(colour.a);
        let factors = [colour.r, colour.g, colour.b].map(|c| u32::from(mul(c.into(), a)));
        for pixel in self.pixels.as_chunks_mut::<4>().0.iter_mut() {
            for i in 0..3 {
                pixel[i] = mul(pixel[i].into(), factors[i]);
            }
            pixel[3] = mul(pixel[3].into(), a);
        }
    }

    /// Multiplies each row (colours and alpha) by `opacity(y)`, 0 to 1, for the row from `y` to
    /// `y + 1`: masks that change only from row to row.
    pub fn mask_rows(&mut self, opacity: impl Fn(f32) -> f32) {
        let row_bytes = (self.width as usize * 4).max(1);
        for (y, row) in self.pixels.chunks_exact_mut(row_bytes).enumerate() {
            let amount = (opacity(y as f32).clamp(0.0, 1.0) * 255.0).round() as u32;
            if amount < 255 {
                for value in row {
                    *value = mul((*value).into(), amount);
                }
            }
        }
    }

    /// Mixes the rows from `top` toward `colour`, with an opacity going linearly from `from` at
    /// `top` to `to` at `top + rows` (fades and plates).
    pub fn fade_rows(&mut self, top: u32, rows: u32, colour: Colour, from: f32, to: f32) {
        let width = self.width as usize * 4;
        for row in top..(top + rows).min(self.height) {
            let t = (row - top) as f32 / rows.saturating_sub(1).max(1) as f32;
            let opacity = from + (to - from) * t;
            let src = Colour {
                a: (opacity.clamp(0.0, 1.0) * 255.0).round() as u8,
                ..colour
            }
            .premultiplied();
            let rest = 255 - u32::from(src[3]);
            let start = row as usize * width;
            for dst in self.pixels[start..start + width]
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
            {
                for i in 0..4 {
                    dst[i] = src[i].saturating_add(mul(dst[i].into(), rest));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draw_blends_and_clips() {
        let mut bitmap = Bitmap::filled(4, 4, Colour::rgb(0, 0, 200));
        let half_red = Bitmap::filled(3, 3, Colour::rgba(255, 0, 0, 128));
        bitmap.draw(&half_red, 2, -1);
        assert_eq!(bitmap.pixel(0, 0), [0, 0, 200, 255]);
        let [r, g, b, a] = bitmap.pixel(3, 1);
        assert!(r.abs_diff(128) <= 1 && g == 0 && b.abs_diff(100) <= 1 && a == 255);
        assert_eq!(bitmap.pixel(3, 2), bitmap.pixel(0, 2));
        bitmap.draw(&half_red, -5, 0);
        bitmap.draw(&half_red, 4, 0);
        assert_eq!(bitmap.pixel(0, 3), [0, 0, 200, 255]);
    }

    #[test]
    fn flatten_makes_opaque() {
        let mut bitmap = Bitmap::new(2, 1);
        bitmap.flatten(Colour::rgb(10, 20, 30));
        assert_eq!(bitmap.pixel(1, 0), [10, 20, 30, 255]);
    }

    #[test]
    fn darken_and_tint() {
        let mut bitmap = Bitmap::filled(1, 1, Colour::rgb(200, 100, 50));
        bitmap.darken(0.5);
        assert_eq!(bitmap.pixel(0, 0), [100, 50, 25, 255]);
        let mut white = Bitmap::filled(1, 1, Colour::rgba(255, 255, 255, 255));
        white.tint(Colour::rgba(200, 100, 0, 128));
        assert_eq!(
            white.pixel(0, 0),
            Colour::rgba(200, 100, 0, 128).premultiplied()
        );
    }

    #[test]
    fn darken_dithers_between_levels() {
        // 101 × 0.35 = 35.35: a 4×4 block holds 35s and 36s with that mean.
        let mut bitmap = Bitmap::filled(4, 4, Colour::rgb(101, 101, 101));
        bitmap.darken(0.65);
        let values: Vec<u32> = (0..16)
            .map(|i| bitmap.pixel(i % 4, i / 4)[0].into())
            .collect();
        assert!(values.iter().all(|&v| v == 35 || v == 36));
        assert_eq!(values.iter().sum::<u32>(), 35 * 16 + 6);
    }

    #[test]
    fn mask_rows_scales_whole_rows() {
        let mut bitmap = Bitmap::filled(2, 3, Colour::rgb(200, 100, 0));
        bitmap.mask_rows(|y| 1.0 - y / 2.0);
        assert_eq!(bitmap.pixel(1, 0), [200, 100, 0, 255]);
        assert_eq!(bitmap.pixel(0, 1), [100, 50, 0, 128]);
        assert_eq!(bitmap.pixel(1, 2), [0; 4]);
    }

    #[test]
    fn fade_rows_goes_from_one_opacity_to_the_other() {
        let mut bitmap = Bitmap::filled(2, 4, Colour::BLACK);
        bitmap.fade_rows(0, 3, Colour::WHITE, 1.0, 0.0);
        assert_eq!(bitmap.pixel(0, 0), [255, 255, 255, 255]);
        assert_eq!(bitmap.pixel(1, 1)[0], 128);
        assert_eq!(bitmap.pixel(0, 2), [0, 0, 0, 255]);
        assert_eq!(bitmap.pixel(0, 3), [0, 0, 0, 255]);
    }
}
