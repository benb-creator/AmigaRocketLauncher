use crate::Bitmap;

/// A colour with alpha, 8 bits per channel, not premultiplied.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Colour {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Colour {
    pub const WHITE: Colour = Colour::rgba(255, 255, 255, 255);
    pub const BLACK: Colour = Colour::rgba(0, 0, 0, 255);
    pub const TRANSPARENT: Colour = Colour::rgba(0, 0, 0, 0);

    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Colour {
        Colour { r, g, b, a }
    }

    pub const fn rgb(r: u8, g: u8, b: u8) -> Colour {
        Colour { r, g, b, a: 255 }
    }

    /// An opaque colour of `hue` (degrees, any number), `saturation` and `lightness` (0 to 1), as CSS `hsl()`.
    pub fn hsl(hue: f32, saturation: f32, lightness: f32) -> Colour {
        let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
        let sector = hue.rem_euclid(360.0) / 60.0;
        let second = chroma * (1.0 - (sector % 2.0 - 1.0).abs());
        let (r, g, b) = match sector as u32 {
            0 => (chroma, second, 0.0),
            1 => (second, chroma, 0.0),
            2 => (0.0, chroma, second),
            3 => (0.0, second, chroma),
            4 => (second, 0.0, chroma),
            _ => (chroma, 0.0, second),
        };
        let channel = |value: f32| ((value + lightness - chroma / 2.0) * 255.0).round() as u8;
        Colour::rgb(channel(r), channel(g), channel(b))
    }

    /// The colour as the four bytes of a `Bitmap` pixel.
    pub fn premultiplied(self) -> [u8; 4] {
        let a = u32::from(self.a);
        [
            mul(self.r.into(), a),
            mul(self.g.into(), a),
            mul(self.b.into(), a),
            self.a,
        ]
    }
}

impl Bitmap {
    /// The most saturated of the dominant colours, opaque (`ux.md` 1.6). Saturation is taken as
    /// chroma (the spread of the channels), so dark colours with a strong hue do not win over
    /// bright ones. Transparent pixels do not count.
    pub fn ambient(&self) -> Colour {
        // 3 bits per channel group the shades of one colour; a dominant colour has 5 % of the
        // counted pixels; below a chroma of 24 a colour counts as grey.
        const SAMPLES: usize = 16_384;
        const GREY: u32 = 24;
        let pixels = self.pixels.len() / 4;
        let step = (pixels / SAMPLES).max(1);
        let mut buckets = vec![[0u32; 4]; 512];
        let mut counted = 0;
        for pixel in self.pixels.as_chunks::<4>().0.iter().step_by(step) {
            let a = u32::from(pixel[3]);
            if a < 128 {
                continue;
            }
            let [r, g, b] = [0, 1, 2].map(|i| (u32::from(pixel[i]) * 255 + a / 2) / a);
            let bucket = &mut buckets[(r >> 5 << 6 | g >> 5 << 3 | b >> 5) as usize];
            bucket[0] += 1;
            bucket[1] += r;
            bucket[2] += g;
            bucket[3] += b;
            counted += 1;
        }
        let mean = |bucket: &[u32; 4]| {
            let n = bucket[0];
            [1, 2, 3].map(|i| ((bucket[i] + n / 2) / n) as u8)
        };
        let chroma =
            |rgb: [u8; 3]| u32::from(rgb.iter().max().unwrap() - rgb.iter().min().unwrap());
        let dominant = buckets
            .iter()
            .filter(|bucket| bucket[0] > 0 && bucket[0] * 20 >= counted);
        let colourful = dominant
            .map(mean)
            .max_by_key(|rgb| chroma(*rgb))
            .filter(|rgb| chroma(*rgb) >= GREY);
        let [r, g, b] = match colourful {
            Some(rgb) => rgb,
            None => match buckets.iter().max_by_key(|bucket| bucket[0]) {
                Some(bucket) if bucket[0] > 0 => mean(bucket),
                _ => [0, 0, 0],
            },
        };
        Colour::rgb(r, g, b)
    }
}

/// `a × b / 255`, rounded.
pub(crate) fn mul(a: u32, b: u32) -> u8 {
    let v = a * b + 128;
    ((v + (v >> 8)) >> 8) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(parts: &[(Colour, u32)]) -> Bitmap {
        let mut bitmap = Bitmap::new(100, parts.iter().map(|(_, rows)| rows).sum());
        let mut y = 0;
        for &(colour, rows) in parts {
            let pixel = colour.premultiplied();
            for row in y..y + rows {
                for x in 0..100 {
                    let i = (row as usize * 100 + x) * 4;
                    bitmap.pixels[i..i + 4].copy_from_slice(&pixel);
                }
            }
            y += rows;
        }
        bitmap
    }

    fn near(a: Colour, b: Colour) -> bool {
        a.r.abs_diff(b.r) <= 2 && a.g.abs_diff(b.g) <= 2 && a.b.abs_diff(b.b) <= 2 && a.a == b.a
    }

    #[test]
    fn hsl_as_css() {
        assert_eq!(Colour::hsl(0.0, 0.5, 0.34), Colour::rgb(0x82, 0x2B, 0x2B));
        assert_eq!(Colour::hsl(198.0, 0.5, 0.34), Colour::rgb(0x2B, 0x68, 0x82));
        assert_eq!(Colour::hsl(-24.0, 0.5, 0.13), Colour::hsl(336.0, 0.5, 0.13));
        assert_eq!(Colour::hsl(120.0, 1.0, 0.5), Colour::rgb(0, 255, 0));
        assert_eq!(Colour::hsl(77.0, 0.0, 1.0), Colour::WHITE);
    }

    #[test]
    fn ambient_of_one_colour_is_that_colour() {
        let green = Colour::rgb(40, 180, 60);
        assert!(near(image(&[(green, 50)]).ambient(), green));
    }

    #[test]
    fn ambient_prefers_the_saturated_dominant_colour() {
        let navy = Colour::rgb(20, 22, 60);
        let orange = Colour::rgb(230, 120, 20);
        let grey = Colour::rgb(128, 128, 128);
        assert!(near(
            image(&[(navy, 60), (orange, 20), (grey, 20)]).ambient(),
            orange
        ));
        // A dark red with a strong hue loses against a bright yellow.
        let dark_red = Colour::rgb(60, 0, 0);
        let yellow = Colour::rgb(240, 200, 60);
        assert!(near(
            image(&[(dark_red, 50), (yellow, 50)]).ambient(),
            yellow
        ));
    }

    #[test]
    fn small_spots_are_not_dominant() {
        let grey = Colour::rgb(90, 90, 90);
        let red = Colour::rgb(250, 0, 0);
        // 2 % red: the grey is the only dominant colour.
        assert!(near(image(&[(grey, 98), (red, 2)]).ambient(), grey));
    }

    #[test]
    fn ambient_of_a_grey_image_is_its_main_grey() {
        let dark = Colour::rgb(30, 30, 30);
        let light = Colour::rgb(200, 200, 200);
        assert!(near(image(&[(dark, 70), (light, 30)]).ambient(), dark));
    }

    #[test]
    fn transparent_pixels_do_not_count() {
        let blue = Colour::rgb(30, 60, 220);
        let ambient = image(&[(Colour::rgba(250, 0, 0, 40), 80), (blue, 20)]).ambient();
        assert!(near(ambient, blue));
        assert_eq!(Bitmap::new(4, 4).ambient(), Colour::BLACK);
    }

    #[test]
    fn half_transparent_colours_count_unpremultiplied() {
        let teal = Colour::rgba(0, 160, 160, 200);
        assert!(near(
            image(&[(teal, 10)]).ambient(),
            Colour::rgb(0, 160, 160)
        ));
    }
}
