//! Rounded mask, rings, glow, fills and gradients: white with alpha, so the UI tints them. They
//! are made once at start at the display's scale; their sizes come from the caller in pixels.

use crate::Bitmap;

/// What is drawn of a rounded rectangle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    /// Filled: plates, buttons, rows, dialogs.
    Fill,
    /// A line of this width along the inside of the edge: focus rings, frames.
    Ring(f32),
    /// Full inside, fading out to nothing this far outside: the glow behind a focused tile.
    Glow(f32),
}

/// A texture stretched in nine parts: the corners keep their size, the edges stretch along
/// themselves, the centre both ways.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NinePatch {
    pub bitmap: Bitmap,
    /// Left, top, right, bottom, in pixels.
    pub insets: [u32; 4],
}

impl Shape {
    /// The shape of a rounded rectangle of `width`×`height` with corners of `radius`. A glow's
    /// bitmap is larger by its spread on each side, with the rectangle in the middle.
    pub fn draw(self, width: u32, height: u32, radius: f32) -> Bitmap {
        let margin = match self {
            Shape::Glow(spread) => spread.ceil() as u32,
            _ => 0,
        };
        let mut bitmap = Bitmap::new(width + 2 * margin, height + 2 * margin);
        let (half_width, half_height) = (width as f32 / 2.0, height as f32 / 2.0);
        let radius = radius.clamp(0.0, half_width.min(half_height));
        let centre = (margin as f32 + half_width, margin as f32 + half_height);
        let columns = bitmap.width as usize;
        for (i, pixel) in bitmap.pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (x, y) = ((i % columns) as f32 + 0.5, (i / columns) as f32 + 0.5);
            // Signed distance to the edge of the rounded rectangle, negative inside.
            let qx = (x - centre.0).abs() - (half_width - radius);
            let qy = (y - centre.1).abs() - (half_height - radius);
            let distance = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius;
            let inside = (0.5 - distance).clamp(0.0, 1.0);
            let alpha = match self {
                Shape::Fill => inside,
                Shape::Ring(line) => inside - (0.5 - distance - line).clamp(0.0, 1.0),
                Shape::Glow(spread) => (1.0 - distance.max(0.0) / spread).max(0.0).powi(2),
            };
            pixel.fill((alpha * 255.0).round() as u8);
        }
        bitmap
    }

    /// The smallest bitmap of the shape that stretches in nine parts to any size, with its insets.
    pub fn nine_patch(self, radius: f32) -> NinePatch {
        let corner = match self {
            Shape::Ring(line) => radius.max(line),
            _ => radius,
        }
        .ceil() as u32;
        let bitmap = self.draw(2 * corner + 1, 2 * corner + 1, radius);
        let inset = (bitmap.width - 1) / 2;
        NinePatch {
            bitmap,
            insets: [inset; 4],
        }
    }
}

impl Bitmap {
    /// Cuts the corners round, with smooth edges.
    pub fn round_corners(&mut self, radius: f32) {
        // The corners of a filled square of twice the corner size are the corners of the bitmap.
        let (width, height) = (self.width, self.height);
        let corner = (radius.ceil() as u32).min(width / 2).min(height / 2);
        let mask = Shape::Fill.draw(2 * corner, 2 * corner, radius);
        for y in (0..corner).chain(height - corner..height) {
            let mask_y = if y < corner {
                y
            } else {
                y + 2 * corner - height
            };
            for x in (0..corner).chain(width - corner..width) {
                let mask_x = if x < corner {
                    x
                } else {
                    x + 2 * corner - width
                };
                let alpha = u32::from(mask.pixel(mask_x, mask_y)[3]);
                let i = (y * width + x) as usize * 4;
                for value in &mut self.pixels[i..i + 4] {
                    *value = crate::colour::mul((*value).into(), alpha);
                }
            }
        }
    }

    /// A strip one pixel wide and `height` high, white, with the opacity going linearly between
    /// `stops` of (position 0 to 1, opacity); the UI stretches and tints it (fades to `bg`).
    pub fn gradient(height: u32, stops: &[(f32, f32)]) -> Bitmap {
        let mut bitmap = Bitmap::new(1, height);
        for (y, pixel) in bitmap.pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let t = (y as f32 + 0.5) / height as f32;
            let after = stops
                .iter()
                .position(|&(at, _)| at >= t)
                .unwrap_or(stops.len());
            let opacity = match (after.checked_sub(1).map(|i| stops[i]), stops.get(after)) {
                (Some((from, a)), Some(&(to, b))) => a + (b - a) * (t - from) / (to - from),
                (Some((_, a)), None) => a,
                (None, Some(&(_, b))) => b,
                (None, None) => 0.0,
            };
            pixel.fill((opacity.clamp(0.0, 1.0) * 255.0).round() as u8);
        }
        bitmap
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Colour;

    fn alpha(bitmap: &Bitmap, x: u32, y: u32) -> u8 {
        bitmap.pixel(x, y)[3]
    }

    #[test]
    fn fill_has_round_corners() {
        let fill = Shape::Fill.draw(40, 30, 8.0);
        assert_eq!((fill.width, fill.height), (40, 30));
        assert_eq!(alpha(&fill, 0, 0), 0);
        assert_eq!(alpha(&fill, 39, 29), 0);
        assert_eq!(alpha(&fill, 20, 0), 255);
        assert_eq!(alpha(&fill, 20, 15), 255);
        let edge = alpha(&fill, 2, 2);
        assert!(edge > 0 && edge < 255, "{edge}");
        // White with alpha, premultiplied.
        assert!(fill.pixels.as_chunks::<4>().0.iter().all(|p| p[0] == p[3]));
    }

    #[test]
    fn ring_is_a_line_along_the_edge() {
        let ring = Shape::Ring(4.0).draw(60, 60, 14.0);
        assert_eq!(alpha(&ring, 30, 30), 0);
        assert_eq!(alpha(&ring, 30, 1), 255);
        assert_eq!(alpha(&ring, 1, 30), 255);
        assert_eq!(alpha(&ring, 30, 5), 0);
        assert_eq!(alpha(&ring, 0, 0), 0);
    }

    #[test]
    fn glow_fades_outside_the_rectangle() {
        let glow = Shape::Glow(48.0).draw(216, 270, 6.0);
        assert_eq!((glow.width, glow.height), (312, 366));
        assert_eq!(alpha(&glow, 156, 183), 255);
        assert_eq!(alpha(&glow, 156, 48), 255);
        let near = alpha(&glow, 156, 40);
        let far = alpha(&glow, 156, 10);
        assert!(far < near && near < 255 && far > 0, "{near} {far}");
        assert_eq!(alpha(&glow, 156, 0), 0);
        assert_eq!(alpha(&glow, 0, 0), 0);
    }

    #[test]
    fn nine_patch_has_the_corner_as_inset() {
        let ring = Shape::Ring(4.0).nine_patch(14.0);
        assert_eq!(
            (ring.bitmap.width, ring.bitmap.height, ring.insets),
            (29, 29, [14; 4])
        );
        // The middle row and column are the straight edges.
        assert_eq!(alpha(&ring.bitmap, 14, 0), 255);
        assert_eq!(alpha(&ring.bitmap, 14, 14), 0);
        let glow = Shape::Glow(48.0).nine_patch(6.0);
        assert_eq!((glow.bitmap.width, glow.insets), (109, [54; 4]));
        let thin = Shape::Ring(4.0).nine_patch(0.0);
        assert_eq!(alpha(&thin.bitmap, 4, 3), 255);
        assert_eq!(alpha(&thin.bitmap, 4, 4), 0);
    }

    #[test]
    fn round_corners_cuts_only_the_corners() {
        let colour = Colour::rgb(10, 200, 90);
        let mut bitmap = Bitmap::filled(24, 30, colour);
        bitmap.round_corners(6.0);
        assert_eq!(bitmap.pixel(0, 0), [0, 0, 0, 0]);
        assert_eq!(bitmap.pixel(23, 29), [0, 0, 0, 0]);
        assert_eq!(bitmap.pixel(12, 0), colour.premultiplied());
        assert_eq!(bitmap.pixel(0, 15), colour.premultiplied());
        assert_eq!(bitmap.pixel(6, 6), colour.premultiplied());
        let edge = bitmap.pixel(1, 1);
        assert!(edge[3] > 0 && edge[3] < 255 && edge[1] <= edge[3]);
        let mut tiny = Bitmap::filled(3, 1, colour);
        tiny.round_corners(6.0);
    }

    #[test]
    fn gradient_follows_the_stops() {
        let fade = Bitmap::gradient(100, &[(0.0, 0.0), (0.45, 0.9), (1.0, 0.96)]);
        assert_eq!((fade.width, fade.height), (1, 100));
        assert!(alpha(&fade, 0, 0) < 5);
        assert!(alpha(&fade, 0, 45).abs_diff(229) <= 2);
        assert!(alpha(&fade, 0, 99).abs_diff(245) <= 2);
        assert!((1..100).all(|y| alpha(&fade, 0, y) >= alpha(&fade, 0, y - 1)));
        assert!(Bitmap::gradient(4, &[]).pixels.iter().all(|&v| v == 0));
    }
}
