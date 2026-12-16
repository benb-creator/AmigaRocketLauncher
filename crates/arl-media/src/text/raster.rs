//! Rasterising a layout through a cache of glyph images.

use std::collections::HashMap;
use std::sync::PoisonError;

use super::Face;
use super::layout::TextLayout;
use crate::{Bitmap, Colour};

/// A glyph of a face at a size.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct GlyphKey {
    pub face: Face,
    index: u16,
    /// The bits of the `f32` size: sizes come from the same computations, so equal sizes have equal bits.
    size: u32,
}

impl GlyphKey {
    pub(super) fn new(face: Face, index: u16, size: f32) -> GlyphKey {
        GlyphKey {
            face,
            index,
            size: size.to_bits(),
        }
    }
}

/// Coverage images of recently drawn glyphs, limited in bytes; the least recently used go first.
pub(super) struct GlyphCache {
    images: HashMap<GlyphKey, GlyphImage>,
    bytes: usize,
    budget: usize,
    clock: u64,
}

struct GlyphImage {
    coverage: Vec<u8>,
    used: u64,
}

impl GlyphCache {
    pub(super) fn new(budget: usize) -> GlyphCache {
        GlyphCache {
            images: HashMap::new(),
            bytes: 0,
            budget,
            clock: 0,
        }
    }

    /// The coverage of a glyph: one byte per pixel, rows from the top, in the size of its metrics.
    fn coverage(&mut self, font: &fontdue::Font, key: GlyphKey) -> &[u8] {
        self.clock += 1;
        if !self.images.contains_key(&key) {
            let (_, coverage) = font.rasterize_indexed(key.index, f32::from_bits(key.size));
            if self.bytes + coverage.len() > self.budget {
                // Down to three quarters, so that the next glyphs do not each sort the cache again.
                let mut by_age: Vec<(u64, GlyphKey)> = self
                    .images
                    .iter()
                    .map(|(key, image)| (image.used, *key))
                    .collect();
                by_age.sort_unstable_by_key(|(used, _)| *used);
                for (_, old) in by_age {
                    if self.bytes + coverage.len() <= self.budget * 3 / 4 {
                        break;
                    }
                    if let Some(image) = self.images.remove(&old) {
                        self.bytes -= image.coverage.len();
                    }
                }
            }
            self.bytes += coverage.len();
            self.images.insert(key, GlyphImage { coverage, used: 0 });
        }
        let image = self.images.get_mut(&key).expect("inserted above");
        image.used = self.clock;
        &image.coverage
    }
}

impl TextLayout {
    /// The text in `colour` on a transparent bitmap of the layout's size.
    pub fn rasterise(&self, colour: Colour) -> Bitmap {
        let mut bitmap = Bitmap::new(self.width(), self.height());
        self.draw(&mut bitmap, 0, 0, colour);
        bitmap
    }

    /// Draws the text in `colour` over `target` with the layout's top-left corner at (`x`, `y`),
    /// clipped to the target.
    pub fn draw(&self, target: &mut Bitmap, x: i32, y: i32, colour: Colour) {
        // a·b/255, rounded.
        let mul = |a: u32, b: u32| (a * b + 127) / 255;
        let (target_width, target_height) = (target.width as i32, target.height as i32);
        let [red, green, blue, opacity] = [colour.r, colour.g, colour.b, colour.a].map(u32::from);
        let mut cache = self
            .fonts
            .shared
            .glyphs
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        for glyph in &self.glyphs {
            let (left, top) = (x + glyph.x, y + glyph.y);
            let columns = (-left).max(0)..(target_width - left).min(glyph.width as i32);
            let rows = (-top).max(0)..(target_height - top).min(glyph.height as i32);
            if columns.is_empty() || rows.is_empty() {
                continue;
            }
            let coverage = cache.coverage(self.fonts.font(glyph.key.face), glyph.key);
            for row in rows {
                let source = &coverage[row as usize * glyph.width..][..glyph.width];
                let line = ((top + row) * target_width) as usize;
                for column in columns.clone() {
                    let alpha = mul(source[column as usize].into(), opacity);
                    if alpha == 0 {
                        continue;
                    }
                    let at = (line + (left + column) as usize) * 4;
                    let pixel = &mut target.pixels[at..at + 4];
                    // Premultiplied "over": the glyph's colour plus what shows through.
                    let over = [mul(red, alpha), mul(green, alpha), mul(blue, alpha), alpha];
                    for (channel, value) in pixel.iter_mut().zip(over) {
                        *channel = (value + mul((*channel).into(), 255 - alpha)) as u8;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::{Fit, TextStyle, test_fonts};

    const BODY: TextStyle = TextStyle::new(Face::Regular, 28.0, 40.0);

    /// Columns and rows that hold ink: (left, top, right, bottom), right and bottom exclusive.
    fn ink(bitmap: &Bitmap) -> Option<(u32, u32, u32, u32)> {
        let mut found: Option<(u32, u32, u32, u32)> = None;
        for y in 0..bitmap.height {
            for x in 0..bitmap.width {
                if bitmap.pixels[((y * bitmap.width + x) * 4 + 3) as usize] > 0 {
                    found = Some(match found {
                        None => (x, y, x + 1, y + 1),
                        Some((l, t, r, b)) => (l.min(x), t.min(y), r.max(x + 1), b.max(y + 1)),
                    });
                }
            }
        }
        found
    }

    #[test]
    fn measured_width_equals_rasterised_width() {
        let styles = [
            BODY,
            TextStyle::new(Face::SemiBold, 32.0, 40.0),
            TextStyle::new(Face::Title, 76.0, 80.0),
            BODY.scaled(720.0 / 1080.0),
        ];
        for style in styles {
            for text in ["Hello", "Battle Isle", "WWWWW", "Ilyas", "Kick Off 2"] {
                let layout = TextLayout::new(test_fonts(), text, style, &Fit::default());
                let bitmap = layout.rasterise(Colour::WHITE);
                assert_eq!(
                    (bitmap.width, bitmap.height),
                    (layout.width(), layout.height())
                );
                let (left, _, right, _) = ink(&bitmap).unwrap();
                // The ink spans the measured width but for the side bearings of the first and last glyph.
                let bearings = (style.size * 0.15).ceil() as u32;
                assert!(
                    left <= layout.origin().0 + bearings,
                    "{text} at {}: ink starts at {left}",
                    style.size
                );
                assert!(
                    right + bearings >= layout.width(),
                    "{text} at {}: ink ends at {right}",
                    style.size
                );
            }
        }
    }

    #[test]
    fn wrapped_text_is_rasterised_within_its_width() {
        let text = "Another World is a cinematic platformer by Eric Chahi, published in 1991.";
        let fit = Fit {
            width: 300.0,
            ..Fit::default()
        };
        let layout = TextLayout::new(test_fonts(), text, BODY, &fit);
        let bitmap = layout.rasterise(Colour::WHITE);
        let (_, _, right, bottom) = ink(&bitmap).unwrap();
        assert!(layout.lines() > 1);
        assert!(layout.width() <= 300 + 2);
        assert!(right <= layout.width());
        assert!(bottom <= layout.height());
        assert!(bottom > (layout.lines() as u32 - 1) * 40);
    }

    #[test]
    fn ink_outside_the_line_box_is_kept() {
        let style = TextStyle::new(Face::Title, 76.0, 80.0);
        let layout = TextLayout::new(test_fonts(), "Jaguar XJ220", style, &Fit::default());
        let bitmap = layout.rasterise(Colour::WHITE);
        let (left, top, right, bottom) = ink(&bitmap).unwrap();
        assert!(
            left < bitmap.width
                && top < bitmap.height
                && right <= bitmap.width
                && bottom <= bitmap.height
        );
        // Barlow's 'g' reaches below the line box of 80.
        assert!(bottom > layout.origin().1 + 80);
    }

    #[test]
    fn fallback_glyph_is_drawn_from_inter() {
        let title = TextStyle::new(Face::Title, 52.0, 56.0);
        let inter = TextStyle::new(Face::SemiBold, 52.0, 56.0);
        let crop = |style: TextStyle| {
            let bitmap =
                TextLayout::new(test_fonts(), "Ж", style, &Fit::default()).rasterise(Colour::WHITE);
            let (l, t, r, b) = ink(&bitmap).unwrap();
            let rows: Vec<Vec<u8>> = (t..b)
                .map(|y| {
                    (l..r)
                        .map(|x| bitmap.pixels[((y * bitmap.width + x) * 4 + 3) as usize])
                        .collect()
                })
                .collect();
            rows
        };
        assert_eq!(crop(title), crop(inter));
    }

    #[test]
    fn missing_glyph_shows_a_box() {
        let layout = TextLayout::new(test_fonts(), "漢", BODY, &Fit::default());
        assert_eq!(layout.glyphs.len(), 1);
        assert!(ink(&layout.rasterise(Colour::WHITE)).is_some());
    }

    #[test]
    fn colour_is_premultiplied() {
        let layout = TextLayout::new(test_fonts(), "Elite", BODY, &Fit::default());
        let bitmap = layout.rasterise(Colour::rgba(255, 128, 0, 128));
        let pixels: Vec<&[u8]> = bitmap.pixels.chunks(4).collect();
        assert!(
            pixels
                .iter()
                .any(|p| p[3] == 128 && p[0] == 128 && p[1] == 64 && p[2] == 0)
        );
        assert!(
            pixels
                .iter()
                .all(|p| p[3] <= 128 && p[0] <= p[3] && p[1] <= p[3] && p[2] == 0)
        );
    }

    #[test]
    fn drawing_twice_gives_the_same_pixels() {
        let layout = TextLayout::new(test_fonts(), "Sensible Soccer", BODY, &Fit::default());
        let first = layout.rasterise(Colour::WHITE);
        assert_eq!(layout.rasterise(Colour::WHITE), first);
        let again = TextLayout::new(test_fonts(), "Sensible Soccer", BODY, &Fit::default());
        assert_eq!(again.rasterise(Colour::WHITE), first);
    }

    #[test]
    fn draws_over_a_bitmap_clipped() {
        let layout = TextLayout::new(test_fonts(), "Stunt Car Racer", BODY, &Fit::default());
        let mut target = Bitmap::new(60, 20);
        target.pixels.fill(255);
        layout.draw(&mut target, -10, -8, Colour::BLACK);
        // Opaque white under opaque black text: stays opaque, some pixels turn dark.
        assert!(target.pixels.chunks(4).all(|p| p[3] == 255));
        assert!(target.pixels.chunks(4).any(|p| p[0] < 128));
        layout.draw(&mut target, 1000, 1000, Colour::BLACK);
        layout.draw(&mut target, -1000, -1000, Colour::BLACK);
    }

    #[test]
    fn cache_stays_within_its_budget() {
        let fonts = test_fonts();
        let font = fonts.font(Face::Regular);
        let mut cache = GlyphCache::new(4000);
        for c in 'A'..='Z' {
            let key = GlyphKey::new(Face::Regular, font.lookup_glyph_index(c), 40.0);
            let coverage = cache.coverage(font, key).to_vec();
            assert_eq!(coverage, font.rasterize_indexed(key.index, 40.0).1);
            assert!(cache.bytes <= 4000);
            assert_eq!(
                cache.bytes,
                cache
                    .images
                    .values()
                    .map(|image| image.coverage.len())
                    .sum::<usize>()
            );
        }
        // The glyph used last is still there.
        let last = GlyphKey::new(Face::Regular, font.lookup_glyph_index('Z'), 40.0);
        assert!(cache.images.contains_key(&last));
        assert!(cache.images.len() < 26);
    }

    #[test]
    fn recently_used_glyphs_stay() {
        let fonts = test_fonts();
        let font = fonts.font(Face::Regular);
        let key = |c| GlyphKey::new(Face::Regular, font.lookup_glyph_index(c), 40.0);
        let mut cache = GlyphCache::new(3000);
        for c in 'a'..='z' {
            cache.coverage(font, key(c));
            cache.coverage(font, key('o'));
        }
        assert!(cache.images.contains_key(&key('o')));
    }
}
