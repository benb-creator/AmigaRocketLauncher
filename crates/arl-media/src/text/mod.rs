//! Fonts, text layout (wrap, lines, ellipsis, shrink) and rasterising with a glyph cache.

mod layout;
mod raster;

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub use layout::{Align, Fit, TextLayout, TextStyle};
use raster::GlyphCache;

/// One of the three bundled typefaces.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Face {
    /// Inter Regular: body text, rows, fact lines.
    Regular,
    /// Inter SemiBold: headings, labels, buttons.
    SemiBold,
    /// Barlow Condensed SemiBold: titles.
    Title,
}

impl Face {
    /// The face that draws the characters this one lacks.
    fn fallback(self) -> Option<Face> {
        match self {
            Face::Title => Some(Face::SemiBold),
            Face::Regular | Face::SemiBold => None,
        }
    }
}

/// Inter Regular, Inter SemiBold and Barlow Condensed SemiBold, with fallback to Inter.
/// Cheap to clone; clones share the fonts and the glyph cache, also across threads.
#[derive(Clone)]
pub struct FontSet {
    shared: Arc<Shared>,
}

struct Shared {
    /// Indexed by `Face as usize`.
    fonts: [fontdue::Font; 3],
    glyphs: Mutex<GlyphCache>,
}

impl FontSet {
    /// Loads the three font files from `folder` (`data/fonts/` of the install).
    pub fn load(folder: &Path) -> Result<FontSet, FontError> {
        const FILES: [&str; 3] = [
            "Inter-Regular.ttf",
            "Inter-SemiBold.ttf",
            "BarlowCondensed-SemiBold.ttf",
        ];
        // Without shaping, glyphs reached only through substitutions are never drawn; skipping them saves memory.
        let settings = fontdue::FontSettings {
            load_substitutions: false,
            ..fontdue::FontSettings::default()
        };
        let mut fonts = Vec::with_capacity(FILES.len());
        for name in FILES {
            let path = folder.join(name);
            let data = std::fs::read(&path).map_err(|source| FontError::Unreadable {
                path: path.clone(),
                source,
            })?;
            let font = fontdue::Font::from_bytes(data, settings)
                .map_err(|reason| FontError::Invalid { path, reason })?;
            fonts.push(font);
        }
        let fonts = fonts
            .try_into()
            .unwrap_or_else(|_| unreachable!("one font per file"));
        Ok(FontSet {
            shared: Arc::new(Shared {
                fonts,
                glyphs: Mutex::new(GlyphCache::new(1 << 20)),
            }),
        })
    }

    pub(crate) fn font(&self, face: Face) -> &fontdue::Font {
        &self.shared.fonts[face as usize]
    }

    /// Where the baseline lies in a line of `line` pixels of `face` at `size`: the font's ascent
    /// and descent centred in the line, as CSS does.
    pub(crate) fn baseline(&self, face: Face, size: f32, line: f32) -> f32 {
        let (ascent, descent) = self
            .font(face)
            .horizontal_line_metrics(size)
            .map_or((size, 0.0), |m| (m.ascent, m.descent));
        (line - ascent + descent) / 2.0 + ascent
    }

    /// The face and glyph index that draw `c` in `face`: from the face itself, from its fallback,
    /// or else the face's missing-glyph box.
    pub(crate) fn glyph(&self, face: Face, c: char) -> (Face, u16) {
        let mut candidate = Some(face);
        while let Some(current) = candidate {
            let index = self.font(current).lookup_glyph_index(c);
            if index != 0 {
                return (current, index);
            }
            candidate = current.fallback();
        }
        (face, 0)
    }
}

impl fmt::Debug for FontSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FontSet").finish_non_exhaustive()
    }
}

/// A font file that cannot be used.
#[derive(Debug, thiserror::Error)]
pub enum FontError {
    #[error("cannot read {path}: {source}")]
    Unreadable {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{path} is not a usable font: {reason}")]
    Invalid { path: PathBuf, reason: &'static str },
}

#[cfg(test)]
pub(crate) fn test_fonts() -> &'static FontSet {
    static FONTS: std::sync::OnceLock<FontSet> = std::sync::OnceLock::new();
    FONTS.get_or_init(|| {
        FontSet::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts"))
            .expect("bundled fonts")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_falls_back_to_inter_semibold() {
        let fonts = test_fonts();
        assert_eq!(fonts.glyph(Face::Title, 'A').0, Face::Title);
        // Barlow Condensed has no Cyrillic.
        let (face, index) = fonts.glyph(Face::Title, 'Ж');
        assert_eq!(face, Face::SemiBold);
        assert_ne!(index, 0);
    }

    #[test]
    fn missing_everywhere_gives_the_box_of_the_face() {
        let fonts = test_fonts();
        assert_eq!(fonts.glyph(Face::Title, '漢'), (Face::Title, 0));
        assert_eq!(fonts.glyph(Face::Regular, '漢'), (Face::Regular, 0));
        let metrics = fonts.font(Face::Regular).metrics_indexed(0, 28.0);
        assert!(metrics.width > 0 && metrics.height > 0);
    }

    #[test]
    fn shared_with_worker_threads() {
        fn send_and_sync<T: Send + Sync>() {}
        send_and_sync::<FontSet>();
        send_and_sync::<TextLayout>();
    }

    #[test]
    fn missing_folder_is_unreadable() {
        let error = FontSet::load(Path::new("/nonexistent/arl-fonts")).unwrap_err();
        assert!(matches!(error, FontError::Unreadable { .. }));
    }

    #[test]
    fn damaged_file_is_invalid() {
        let folder = std::env::temp_dir().join(format!("arl-media-fonts-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        for name in [
            "Inter-Regular.ttf",
            "Inter-SemiBold.ttf",
            "BarlowCondensed-SemiBold.ttf",
        ] {
            std::fs::write(folder.join(name), b"not a font").unwrap();
        }
        let result = FontSet::load(&folder);
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(matches!(result.unwrap_err(), FontError::Invalid { .. }));
    }
}
