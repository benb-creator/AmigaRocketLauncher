//! `ARLF`: tables of 256 coverage pictures indexed by a byte, the fonts, icons and shapes of the
//! THEA1200 front end in `ARL/ui/` (`stick-catalog.md` 7), made from ARL's own fonts and icons so
//! that the front end draws text and rounded shapes without a rasteriser.

use std::path::Path;

use crate::icon_atlas::{AtlasError, IconAtlas};
use crate::text::{Face, TextStyle};
use crate::{Bitmap, FontSet, Shape};

/// One `ARLF` file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arlf {
    /// Line height in pixels.
    pub line: u16,
    /// From the top of the line to the baseline.
    pub ascent: u16,
    /// 256, by code.
    pub glyphs: Vec<Glyph>,
}

/// A picture of coverage values: a character, an icon or a mask.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Glyph {
    pub width: u16,
    /// 0 when there is nothing to draw.
    pub height: u16,
    /// From the pen position to its left edge.
    pub left: i8,
    /// From the baseline up to its top edge.
    pub top: i8,
    pub advance: u16,
    /// One byte per pixel, 0 (nothing) to 255 (full), rows from the top.
    pub coverage: Vec<u8>,
}

impl Arlf {
    /// The front end's icons by number: those of its screens, then its hint glyphs from 32.
    pub const ICONS: [(u8, &'static str); 22] = [
        (1, "arrow-left"),
        (2, "chevron-down"),
        (3, "more"),
        (4, "star"),
        (5, "star-fill"),
        (6, "play"),
        (7, "play-off"),
        (8, "exit"),
        (9, "info"),
        (10, "warning"),
        (11, "error"),
        (12, "check"),
        (32, "pad-a"),
        (33, "pad-b"),
        (34, "pad-x"),
        (35, "pad-y"),
        (36, "pad-l"),
        (37, "pad-r"),
        (38, "pad-menu"),
        (39, "pad-dpad"),
        (40, "mouse-left"),
        (41, "mouse-right"),
    ];
    const MAGIC: &'static [u8; 4] = b"ARLF";
    const VERSION: u16 = 1;
    const HEADER: usize = 16;
    const RECORD: usize = 12;

    /// The files of `ARL/ui/` by name: five fonts, the icons at 24 and 19 pixels from the atlases
    /// in `icons`, and the shapes.
    pub fn ui(fonts: &FontSet, icons: &Path) -> Result<Vec<(&'static str, Arlf)>, AtlasError> {
        // The styles of `ux.md` 1.2 at 1280×720 (2/3), rounded: size and line height in pixels.
        const FONTS: [(&str, Face, f32, f32); 5] = [
            ("title-xl.fnt", Face::Title, 51.0, 53.0),
            ("title.fnt", Face::Title, 35.0, 37.0),
            ("body.fnt", Face::Regular, 19.0, 27.0),
            ("label.fnt", Face::SemiBold, 17.0, 21.0),
            ("meta.fnt", Face::Regular, 16.0, 21.0),
        ];
        let mut files: Vec<(&str, Arlf)> = (FONTS.iter())
            .map(|&(name, face, size, line)| {
                (name, Arlf::font(fonts, TextStyle::new(face, size, line)))
            })
            .collect();
        for (name, pixels) in [("icons-24.fnt", 24), ("icons-19.fnt", 19)] {
            files.push((name, Arlf::icons(&IconAtlas::load(icons, pixels)?)));
        }
        files.push(("shapes.fnt", Arlf::shapes()));
        Ok(files)
    }

    /// A font: the printable codes of ISO-8859-1, and four of Windows-1252 at their places there
    /// that the front end's own texts use. Glyphs missing in Barlow Condensed come from Inter.
    pub fn font(fonts: &FontSet, style: TextStyle) -> Arlf {
        const EXTRA: [(u8, char); 4] = [(133, '…'), (139, '‹'), (150, '–'), (155, '›')];
        let codes = (32..=126u8)
            .chain(160..=255)
            .map(|code| (code, char::from(code)))
            .chain(EXTRA);
        let mut glyphs = vec![Glyph::default(); 256];
        for (code, c) in codes {
            let (face, index) = fonts.glyph(style.face, c);
            let font = fonts.font(face);
            let (metrics, coverage) = font.rasterize_indexed(index, style.size);
            // The layout's advance, rounded: the front end places glyphs on whole pixels.
            let advance = metrics.advance_width.round() as u16;
            glyphs[usize::from(code)] = if coverage.iter().any(|&value| value > 0) {
                Glyph {
                    width: metrics.width as u16,
                    height: metrics.height as u16,
                    left: metrics.xmin.clamp(-128, 127) as i8,
                    top: (metrics.ymin + metrics.height as i32).clamp(-128, 127) as i8,
                    advance,
                    coverage,
                }
            } else {
                Glyph {
                    advance,
                    ..Glyph::default()
                }
            };
        }
        Arlf {
            line: style.line.round() as u16,
            ascent: fonts.baseline(style.face, style.size, style.line).round() as u16,
            glyphs,
        }
    }

    /// The icons of `ICONS` from `atlas`, placed by their top left corner. A name the atlas lacks
    /// leaves its number empty.
    pub fn icons(atlas: &IconAtlas) -> Arlf {
        let mut glyphs = vec![Glyph::default(); 256];
        let mut size = 0;
        for (number, name) in Self::ICONS {
            if let Some(icon) = atlas.icon(name) {
                size = icon.height as u16;
                glyphs[usize::from(number)] = Glyph::mask(&icon);
            }
        }
        Arlf {
            line: size,
            ascent: 0,
            glyphs,
        }
    }

    /// The masks of the front end (`thea1200-frontend.md` 5.4), placed by their top left corner:
    /// 1 the glow of the focused tile (the tile and 32 around it), 2 its ring (3 thick, 3 away),
    /// 3 to 6 the top left quarters of circles of radius 8, 14, 16 and 21.
    pub fn shapes() -> Arlf {
        // A tile is 144×180 with corners of radius 4; the ring's corners follow them.
        let mut glyphs = vec![Glyph::default(); 256];
        glyphs[1] = Glyph::mask(&Shape::Glow(32.0).draw(144, 180, 4.0));
        glyphs[2] = Glyph::mask(&Shape::Ring(3.0).draw(156, 192, 10.0));
        for (number, radius) in [(3, 8), (4, 14), (5, 16), (6, 21)] {
            let disc = Shape::Fill.draw(2 * radius, 2 * radius, radius as f32);
            glyphs[number] = Glyph::mask(&disc.cropped(0, 0, radius, radius));
        }
        Arlf {
            line: 0,
            ascent: 0,
            glyphs,
        }
    }

    /// The file.
    pub fn encode(&self) -> Vec<u8> {
        let data: usize = self.glyphs.iter().map(|glyph| glyph.coverage.len()).sum();
        let mut bytes = Vec::with_capacity(Self::HEADER + 256 * Self::RECORD + data);
        bytes.extend(Self::MAGIC);
        for word in [Self::VERSION, 256, self.line, self.ascent] {
            bytes.extend(word.to_be_bytes());
        }
        bytes.extend((data as u32).to_be_bytes());
        let mut offset = 0u32;
        for glyph in &self.glyphs {
            bytes.extend(offset.to_be_bytes());
            bytes.extend(glyph.width.to_be_bytes());
            bytes.extend(glyph.height.to_be_bytes());
            bytes.extend([glyph.left as u8, glyph.top as u8]);
            bytes.extend(glyph.advance.to_be_bytes());
            offset += glyph.coverage.len() as u32;
        }
        for glyph in &self.glyphs {
            bytes.extend(&glyph.coverage);
        }
        bytes
    }

    /// The reference reader: a sound file of version 1, every glyph's pixels inside its data;
    /// none otherwise.
    pub fn read(bytes: &[u8]) -> Option<Arlf> {
        let word = |at: usize| u16::from_be_bytes([bytes[at], bytes[at + 1]]);
        let records = Self::HEADER + 256 * Self::RECORD;
        if bytes.len() < records
            || !bytes.starts_with(Self::MAGIC)
            || word(4) != Self::VERSION
            || word(6) != 256
        {
            return None;
        }
        let size = u32::from_be_bytes(bytes[12..16].try_into().ok()?) as usize;
        let data = bytes.get(records..records + size)?;
        let glyphs = (bytes[Self::HEADER..records].as_chunks::<12>().0.iter())
            .map(|record| {
                let offset = u32::from_be_bytes(record[..4].try_into().ok()?) as usize;
                let (width, height) = (
                    u16::from_be_bytes([record[4], record[5]]),
                    u16::from_be_bytes([record[6], record[7]]),
                );
                let length = usize::from(width) * usize::from(height);
                Some(Glyph {
                    width,
                    height,
                    left: record[8] as i8,
                    top: record[9] as i8,
                    advance: u16::from_be_bytes([record[10], record[11]]),
                    coverage: data.get(offset..offset + length)?.to_vec(),
                })
            })
            .collect::<Option<Vec<Glyph>>>()?;
        Some(Arlf {
            line: word(8),
            ascent: word(10),
            glyphs,
        })
    }
}

impl Glyph {
    /// The alpha of `bitmap` as a picture placed by its top left corner.
    fn mask(bitmap: &Bitmap) -> Glyph {
        Glyph {
            width: bitmap.width as u16,
            height: bitmap.height as u16,
            left: 0,
            top: 0,
            advance: bitmap.width as u16,
            coverage: bitmap
                .pixels
                .as_chunks::<4>()
                .0
                .iter()
                .map(|pixel| pixel[3])
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use super::*;
    use crate::icon_atlas::tests::atlas;
    use crate::text::test_fonts;

    fn fixture() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../amiga/tests/fixtures/ui")
    }

    fn meta() -> Arlf {
        Arlf::font(test_fonts(), TextStyle::new(Face::Regular, 16.0, 21.0))
    }

    /// The C tests read a font and an icon file of the repository; the writer must still make
    /// them byte for byte. `ARL_WRITE_FIXTURES=1` writes them anew.
    #[test]
    fn samples_are_the_fixtures_of_the_c_tests() {
        let files = [
            ("meta.fnt", meta()),
            ("icons-19.fnt", Arlf::icons(&atlas(19))),
        ];
        for (name, arlf) in &files {
            if std::env::var_os("ARL_WRITE_FIXTURES").is_some() {
                fs::write(fixture().join(name), arlf.encode()).unwrap();
            }
            assert!(
                fs::read(fixture().join(name)).unwrap() == arlf.encode(),
                "{name} differs from amiga/tests/fixtures/ui; ARL_WRITE_FIXTURES=1 writes it anew"
            );
        }
    }

    #[test]
    fn a_written_font_is_read_back_with_the_rasteriser_advances() {
        let fonts = test_fonts();
        for style in [
            TextStyle::new(Face::Title, 51.0, 53.0),
            TextStyle::new(Face::Regular, 16.0, 21.0),
        ] {
            let font = Arlf::font(fonts, style);
            assert_eq!(Arlf::read(&font.encode()), Some(font.clone()));
            for code in (32..=126u8).chain(160..=255) {
                let (face, index) = fonts.glyph(style.face, char::from(code));
                let advance = fonts
                    .font(face)
                    .metrics_indexed(index, style.size)
                    .advance_width;
                assert_eq!(
                    font.glyphs[usize::from(code)].advance,
                    advance.round() as u16
                );
            }
            // Letters have pixels; a space only moves the pen; control codes are empty.
            assert!(font.glyphs[usize::from(b'A')].height > 0);
            assert!(font.glyphs[usize::from(b'g')].top < font.glyphs[usize::from(b'A')].top);
            let space = &font.glyphs[usize::from(b' ')];
            assert!(space.height == 0 && space.advance > 0);
            assert_eq!(font.glyphs[10], Glyph::default());
            assert!(font.glyphs[133].height > 0 && font.glyphs[155].height > 0);
            assert!(font.ascent > 0 && font.ascent < font.line);
        }
    }

    #[test]
    fn every_icon_number_is_filled() {
        let icons = Arlf::icons(&atlas(24));
        for (number, name) in Arlf::ICONS {
            let glyph = &icons.glyphs[usize::from(number)];
            assert_eq!(
                (glyph.width, glyph.height, glyph.advance),
                (24, 24, 24),
                "{name}"
            );
            assert!(glyph.coverage.contains(&255), "{name}");
        }
        assert_eq!(icons.glyphs[0], Glyph::default());
        assert_eq!(Arlf::read(&icons.encode()), Some(icons));
    }

    #[test]
    fn shapes_of_the_focus_look() {
        let shapes = Arlf::shapes();
        let size = |number: usize| (shapes.glyphs[number].width, shapes.glyphs[number].height);
        assert_eq!((size(1), size(2)), ((208, 244), (156, 192)));
        assert_eq!((size(3), size(6)), ((8, 8), (21, 21)));
        // The glow is full under the tile and fades out; the ring is empty inside.
        let glow = &shapes.glyphs[1];
        assert_eq!(glow.coverage[122 * 208 + 104], 255);
        assert_eq!(glow.coverage[0], 0);
        let ring = &shapes.glyphs[2];
        assert_eq!(ring.coverage[96 * 156 + 78], 0);
        assert_eq!(ring.coverage[96 * 156 + 1], 255);
        // A quarter: the outside corner empty, the inside corner full.
        let quarter = &shapes.glyphs[6];
        assert_eq!(
            (quarter.coverage[0], quarter.coverage[21 * 21 - 1]),
            (0, 255)
        );
    }

    #[test]
    fn damaged_files_are_refused() {
        let bytes = meta().encode();
        assert_eq!(Arlf::read(&bytes[..100]), None);
        let mut short = bytes.clone();
        short.truncate(bytes.len() - 1);
        assert_eq!(Arlf::read(&short), None);
        let mut version = bytes;
        version[5] = 2;
        assert_eq!(Arlf::read(&version), None);
    }

    #[test]
    fn ui_files_from_the_assets() {
        let icons = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/ui/icons");
        let files = Arlf::ui(test_fonts(), &icons).unwrap();
        let names: Vec<&str> = files.iter().map(|(name, _)| *name).collect();
        assert_eq!(names.len(), 8);
        assert!(names.contains(&"title-xl.fnt") && names.contains(&"shapes.fnt"));
    }
}
