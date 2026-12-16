//! `IconAtlas`: the icons and hint glyphs of `docs/design/icons` at one size, from the atlases
//! that `tools/icons.py` renders (`assets/ui/icons/`, `data/ui/icons/` when installed).

use std::fs;
use std::path::{Path, PathBuf};

use crate::scale::{Area, Filter};
use crate::{Bitmap, Image};

/// One atlas: every icon in a cell of its own, white with alpha.
#[derive(Clone, Debug)]
pub struct IconAtlas {
    pixels: u32,
    /// In the order of the cells.
    names: Vec<String>,
    columns: u32,
    padding: u32,
    sheet: Bitmap,
}

/// An atlas that cannot be used.
#[derive(Debug, thiserror::Error)]
pub enum AtlasError {
    #[error("cannot read {path}: {source}")]
    Unreadable {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{path} is damaged: {reason}")]
    Damaged { path: PathBuf, reason: String },
}

impl IconAtlas {
    /// The atlas of `pixels` in `folder`, with its `index.json`.
    pub fn load(folder: &Path, pixels: u32) -> Result<IconAtlas, AtlasError> {
        let read = |path: PathBuf| {
            fs::read(&path).map_err(|source| AtlasError::Unreadable { path, source })
        };
        let damaged = |path: &Path, reason: String| AtlasError::Damaged {
            path: path.to_path_buf(),
            reason,
        };
        let index_path = folder.join("index.json");
        let index: serde_json::Value = serde_json::from_slice(&read(index_path.clone())?)
            .map_err(|error| damaged(&index_path, error.to_string()))?;
        let number = |key: &str| index[key].as_u64().map(|value| value as u32);
        let names: Vec<String> = (index["icons"].as_array().into_iter().flatten())
            .filter_map(|name| Some(name.as_str()?.to_string()))
            .collect();
        let (Some(columns), Some(padding)) = (number("columns"), number("padding")) else {
            return Err(damaged(&index_path, "no layout".to_string()));
        };
        let path = folder.join(format!("icons-{pixels}.png"));
        let bytes = read(path.clone())?;
        let image = Image::read(&bytes).map_err(|error| damaged(&path, error.to_string()))?;
        let (width, height) = (image.width(), image.height());
        let cell = pixels + 2 * padding;
        if columns == 0
            || width < columns * cell
            || height < names.len().div_ceil(columns as usize) as u32 * cell
        {
            return Err(damaged(
                &path,
                format!("{width}×{height} for {} icons", names.len()),
            ));
        }
        let sheet = image
            .decode(Area::whole(width, height), width, height, Filter::Sharp)
            .map_err(|error| damaged(&path, error.to_string()))?;
        Ok(IconAtlas {
            pixels,
            names,
            columns,
            padding,
            sheet,
        })
    }

    /// The icon `name` ("arrow-left"), white with alpha, `pixels` square; none for a name the
    /// atlas does not have.
    pub fn icon(&self, name: &str) -> Option<Bitmap> {
        let n = self.names.iter().position(|found| found == name)? as u32;
        let cell = self.pixels + 2 * self.padding;
        let (left, top) = (n % self.columns * cell, n / self.columns * cell);
        let (padding, pixels) = (self.padding, self.pixels);
        Some(
            self.sheet
                .cropped(left + padding, top + padding, pixels, pixels),
        )
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn atlas(pixels: u32) -> IconAtlas {
        IconAtlas::load(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/ui/icons"),
            pixels,
        )
        .unwrap()
    }

    #[test]
    fn icons_by_name() {
        let atlas = atlas(24);
        let play = atlas.icon("play").unwrap();
        assert_eq!((play.width, play.height), (24, 24));
        // The filled triangle covers the middle, not the corner.
        assert_eq!(play.pixel(12, 12)[3], 255);
        assert_eq!(play.pixel(0, 0)[3], 0);
        assert!(atlas.icon("play-off").is_some());
        assert!(atlas.icon("no-such-icon").is_none());
    }

    #[test]
    fn missing_or_damaged_atlas() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/ui/icons");
        assert!(matches!(
            IconAtlas::load(&folder, 25),
            Err(AtlasError::Unreadable { .. })
        ));
        assert!(matches!(
            IconAtlas::load(Path::new("/nonexistent"), 24),
            Err(AtlasError::Unreadable { .. })
        ));
    }
}
