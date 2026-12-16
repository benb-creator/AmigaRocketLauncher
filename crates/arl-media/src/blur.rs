//! Box blur for backdrops and the fill behind whole covers. It runs on worker threads only; the
//! UI never blurs live (`ux.md` 1.6).

use crate::Bitmap;

impl Bitmap {
    /// Blurs with three box passes per direction, close to a Gaussian with a standard deviation
    /// of about `radius`; the edges are extended. Cost does not grow with the radius.
    pub fn blur(&mut self, radius: u32) {
        let (width, height) = (self.width as usize, self.height as usize);
        if radius == 0 || width == 0 || height == 0 {
            return;
        }
        let r = radius as usize;
        let window = 2 * r + 1;
        // Fixed point: a sum of at most 255 × window times this stays below 2^32.
        let scale = ((1u32 << 16) + window as u32 / 2) / window as u32;
        let stride = width * 4;
        let mut line = vec![0u8; stride];
        for _ in 0..3 {
            for row in self.pixels.chunks_exact_mut(stride) {
                line.copy_from_slice(row);
                let at = |x: usize| -> [u32; 4] {
                    let i = x.min(width - 1) * 4;
                    [0, 1, 2, 3].map(|c| u32::from(line[i + c]))
                };
                let mut sum = at(0).map(|v| v * (r as u32 + 1));
                for x in 1..=r {
                    let pixel = at(x);
                    (0..4).for_each(|c| sum[c] += pixel[c]);
                }
                for (x, target) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    let (enter, leave) = (at(x + r + 1), at(x.saturating_sub(r)));
                    for c in 0..4 {
                        target[c] = ((sum[c] * scale + (1 << 15)) >> 16) as u8;
                        sum[c] = sum[c] + enter[c] - leave[c];
                    }
                }
            }
        }
        let mut source = vec![0u8; self.pixels.len()];
        let mut sums = vec![0u32; stride];
        for _ in 0..3 {
            source.copy_from_slice(&self.pixels);
            let row = |y: usize| &source[y.min(height - 1) * stride..][..stride];
            for (i, sum) in sums.iter_mut().enumerate() {
                *sum = (r as u32 + 1) * u32::from(row(0)[i])
                    + (1..=r).map(|y| u32::from(row(y)[i])).sum::<u32>();
            }
            for y in 0..height {
                let (enter, leave) = (row(y + r + 1), row(y.saturating_sub(r)));
                let target = &mut self.pixels[y * stride..][..stride];
                for i in 0..stride {
                    target[i] = ((sums[i] * scale + (1 << 15)) >> 16) as u8;
                    sums[i] = sums[i] + u32::from(enter[i]) - u32::from(leave[i]);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Colour;

    #[test]
    fn a_flat_colour_stays() {
        let colour = Colour::rgba(200, 120, 40, 255);
        let mut bitmap = Bitmap::filled(13, 7, colour);
        bitmap.blur(4);
        assert!(
            bitmap
                .pixels
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| *p == colour.premultiplied())
        );
    }

    #[test]
    fn a_dot_spreads_symmetrically_and_keeps_its_weight() {
        let mut bitmap = Bitmap::new(41, 41);
        bitmap.draw(&Bitmap::filled(1, 1, Colour::WHITE), 20, 20);
        bitmap.blur(3);
        let centre = bitmap.pixel(20, 20)[3];
        assert!(centre > 0 && centre < 255);
        assert!(bitmap.pixel(25, 20)[3] > 0 && bitmap.pixel(25, 20)[3] < centre);
        assert_eq!(bitmap.pixel(15, 20), bitmap.pixel(25, 20));
        assert_eq!(bitmap.pixel(20, 15), bitmap.pixel(20, 25));
        assert_eq!(bitmap.pixel(0, 0), [0, 0, 0, 0]);
        let weight: u32 = bitmap
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| u32::from(p[3]))
            .sum();
        assert!(weight.abs_diff(255) < 40, "weight {weight}");
    }

    #[test]
    fn radius_larger_than_the_image_and_tiny_images_work() {
        let mut bitmap = Bitmap::filled(3, 2, Colour::rgb(10, 20, 30));
        bitmap.blur(50);
        assert_eq!(bitmap.pixel(2, 1), [10, 20, 30, 255]);
        Bitmap::new(0, 0).blur(2);
        Bitmap::new(1, 1).blur(2);
    }
}
