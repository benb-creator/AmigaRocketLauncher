//! "Prepare stick for THEA1200" for ARL's front end: the words and pictures the stick gets
//! (`StickLook`, `StickPainter` of `arl-core`), the reasons of games that cannot start there, and
//! the result with the steps the user takes once on the THEA1200 (`thea1200-frontend.md` 4).

use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use arl_core::{
    GameArt, GamePictures, PrepResult, PrepTarget, StartObstacle, StickLook, StickPainter,
};
use arl_media::{
    Arlf, CategoryTile, CategoryTop, CoverFacts, FontSet, IconAtlas, Image, StickPicture, Thumb,
};
use arl_model::{CategoryName, Game, Language, Source, TreeId};
use arl_observable::ObservableVec;

use crate::screen::details::Named;
use crate::screen::library::Captions;
use crate::screen::{Host, Transition};
use crate::texts::{Texts, Word};
use crate::widget::dialog::Dialog;
use crate::widget::topbar::TopBar;

/// The stick's words in the user's language and its painter with the UI's fonts.
pub(crate) struct PrepareLook {
    texts: Texts,
    captions: Captions,
    fonts: FontSet,
}

impl PrepareLook {
    pub(crate) fn new(
        language: Language,
        sources: &Rc<ObservableVec<Rc<Source>>>,
        fonts: &FontSet,
    ) -> PrepareLook {
        PrepareLook {
            texts: Texts::new(language),
            captions: Captions::new(language, sources),
            fonts: fonts.clone(),
        }
    }

    /// One sentence why a game cannot start on the THEA1200.
    pub(crate) fn reason(texts: &Texts, obstacle: StartObstacle) -> String {
        let word = match obstacle {
            StartObstacle::FloppiesWithoutInstall => Word::StartFloppies,
            StartObstacle::CopyProtected => Word::StartCopyProtected,
            StartObstacle::CdWithoutInstall => Word::StartCd,
            StartObstacle::HardFile => Word::StartHardFile,
            StartObstacle::Lzx => Word::StartLzx,
            StartObstacle::FileNames => Word::StartFileNames,
            StartObstacle::Kickstart(Some(version)) => {
                return texts.fill(Word::StartKickstart, &[version.name()]);
            }
            StartObstacle::Kickstart(None) => Word::StartAnyKickstart,
            StartObstacle::KickstartFiles(Some(version)) => {
                return texts.fill(Word::StartKickstartFiles, &[version.name()]);
            }
            StartObstacle::KickstartFiles(None) => Word::StartAnyKickstartFiles,
            StartObstacle::Unreadable => Word::StartUnreadable,
            StartObstacle::FailedOnDevice => Word::StartFailed,
        };
        texts.get(word).to_owned()
    }

    /// The page after a preparation: what the stick got and, for ARL, the steps that come once.
    pub(crate) fn result<U: Host + 'static>(
        texts: &Texts,
        name: &str,
        result: &PrepResult,
    ) -> Dialog<U> {
        let games = |count: u32| match count {
            1 => texts.get(Word::OneGame).to_owned(),
            count => texts.fill(Word::Games, &[&count.to_string()]),
        };
        let text = match result.target {
            PrepTarget::Arl => {
                let got = texts.fill(
                    Word::StickReadyArl,
                    &[&games(result.games), &result.cannot_start.to_string()],
                );
                format!("{got}\n{}", texts.get(Word::StickSteps))
            }
            PrepTarget::TheaMenu => texts.fill(
                Word::StickReadyMenu,
                &[&result.copied.to_string(), &result.converted.to_string()],
            ),
        };
        let text = match result.failed.len() {
            0 => text,
            failed => format!(
                "{text}\n{}",
                texts.fill(Word::StickNotWritten, &[&games(failed as u32)])
            ),
        };
        Dialog::new(texts.fill(Word::StickReady, &[name]), text)
            .width(1200.0)
            .button(texts.get(Word::Ok), |_| Transition::Close)
            .safe()
            .cancel()
    }
}

impl StickLook for PrepareLook {
    fn tree(&self, tree: TreeId) -> String {
        self.captions.tree(tree).to_owned()
    }

    fn tab(&self, tree: TreeId) -> String {
        TopBar::tab_word(&self.texts, tree).to_owned()
    }

    fn browse_by(&self) -> String {
        self.texts.get(Word::BrowseBy).to_owned()
    }

    fn cannot_start(&self) -> String {
        self.texts.get(Word::CantStartOnThea).to_owned()
    }

    fn category(&self, name: &CategoryName) -> String {
        self.captions.name(name.clone())
    }

    fn games(&self, count: u32) -> String {
        self.captions.games(count)
    }

    fn all(&self) -> String {
        self.texts.get(Word::All).to_owned()
    }

    fn reason(&self, obstacle: StartObstacle) -> String {
        Self::reason(&self.texts, obstacle)
    }

    fn credit(&self, source: &str, licence: &str) -> String {
        self.texts.fill(Word::DescriptionFrom, &[source, licence])
    }

    fn cover_label(&self, game: &Game) -> Option<String> {
        self.captions
            .cover(game)
            .label
            .map(|label| label.to_string())
    }

    fn version(&self) -> u32 {
        // The generated covers' version, and this painter's own.
        const DRAWING: u32 = 1;
        u32::from(CoverFacts::VERSION) << 8 | DRAWING
    }

    fn painter(&self, data: &Path) -> Box<dyn StickPainter> {
        Box::new(Painter {
            fonts: self.fonts.clone(),
            data: data.to_path_buf(),
        })
    }
}

/// Draws a stick's pictures with `arl-media`, as the Library draws its tiles.
struct Painter {
    fonts: FontSet,
    /// The install's data folder: `fonts/` with the licences, `ui/icons/`.
    data: PathBuf,
}

impl Painter {
    /// The picture of a game at one size: of its cover image, else the generated cover with its
    /// screenshot, else the generated cover alone.
    fn draw(&self, picture: StickPicture, art: &GameArt) -> Option<Thumb> {
        let bytes = art.image.as_ref().and_then(|path| fs::read(path).ok());
        let image = || bytes.as_deref().and_then(|bytes| Image::read(bytes).ok());
        let facts = CoverFacts {
            title: art.title.as_str().into(),
            genre: art.genre.as_deref().map(Arc::from),
            label: art.label.as_deref().map(Arc::from),
            year: art.year,
            publisher: art.publisher.as_deref().map(Arc::from),
        };
        let cover = (!art.screenshot)
            .then(image)
            .flatten()
            .and_then(|image| picture.of_image(image).ok());
        cover
            .or_else(|| {
                picture
                    .generated(image().filter(|_| art.screenshot), &facts, &self.fonts)
                    .ok()
            })
            .or_else(|| picture.generated(None, &facts, &self.fonts).ok())
    }

    /// A picture that could not be drawn: `bg` alone.
    fn plain(picture: StickPicture) -> Vec<u8> {
        let (width, height) = picture.size();
        [0x10, 0x83].repeat((width * height) as usize)
    }
}

impl StickPainter for Painter {
    fn game(&mut self, art: &GameArt) -> GamePictures {
        let tile = self.draw(StickPicture::Tile, art);
        let cover = self.draw(StickPicture::Cover, art);
        GamePictures {
            ambient: tile.as_ref().map_or(0, |tile| tile.ambient.rgb565()),
            tile: tile.map_or_else(
                || Self::plain(StickPicture::Tile),
                |tile| tile.bitmap.rgb565(),
            ),
            cover: cover.map_or_else(
                || Self::plain(StickPicture::Cover),
                |cover| cover.bitmap.rgb565(),
            ),
        }
    }

    fn category(&mut self, name: &str, count: &str, covers: &[GameArt]) -> Vec<u8> {
        let bitmaps: Vec<_> = (covers.iter())
            .filter_map(|art| self.draw(StickPicture::Tile, art))
            .map(|thumb| thumb.bitmap)
            .collect();
        let bitmaps: Vec<_> = bitmaps.iter().collect();
        let tile = CategoryTile {
            name,
            count,
            top: CategoryTop::Covers(&bitmaps),
        };
        tile.draw(&self.fonts).rgb565()
    }

    fn all(&mut self, word: &str, count: &str) -> Vec<u8> {
        // The dots of the Library's "All" tile.
        const DOTS: u32 = 64;
        let dots = (IconAtlas::load(&self.data.join("ui").join("icons"), DOTS).ok())
            .and_then(|atlas| atlas.icon("all"));
        let top = match &dots {
            Some(dots) => CategoryTop::Dots(dots),
            None => CategoryTop::Covers(&[]),
        };
        let tile = CategoryTile {
            name: word,
            count,
            top,
        };
        tile.draw(&self.fonts).rgb565()
    }

    fn ui(&mut self) -> Vec<(String, Vec<u8>)> {
        let mut files: Vec<(String, Vec<u8>)> =
            match Arlf::ui(&self.fonts, &self.data.join("ui").join("icons")) {
                Ok(files) => (files.into_iter())
                    .map(|(name, file)| (name.to_owned(), file.encode()))
                    .collect(),
                Err(error) => {
                    log::warn!("no UI files for the stick: {error}");
                    Vec::new()
                }
            };
        // The fonts are Modified Versions under the OFL, which travels with them.
        let fonts = self.data.join("fonts");
        for (name, licence) in [
            ("OFL-1.1-Inter.txt", "Inter-OFL.txt"),
            ("OFL-1.1-BarlowCondensed.txt", "BarlowCondensed-OFL.txt"),
        ] {
            match fs::read(fonts.join(licence)) {
                Ok(text) => files.push((name.to_owned(), text)),
                Err(error) => log::warn!("{licence}: {error}"),
            }
        }
        files
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texture::tests::fonts;

    #[test]
    fn the_painter_draws_pictures_of_the_catalog_sizes_and_the_ui_files() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let mut painter = Painter {
            fonts: fonts(),
            data,
        };
        // No image: ARL's generated cover.
        let art = GameArt {
            title: "Agony".to_string(),
            genre: Some("shooter".to_string()),
            year: Some(1992),
            ..GameArt::default()
        };
        let pictures = painter.game(&art);
        assert_eq!(pictures.tile.len(), 144 * 180 * 2);
        assert_eq!(pictures.cover.len(), 224 * 280 * 2);
        assert_ne!(pictures.ambient, 0);
        for tile in [
            painter.category("Shooter", "2 games", &[art.clone(), art]),
            painter.all("All", "2 games"),
        ] {
            assert_eq!(tile.len(), 144 * 180 * 2);
        }
        let names: Vec<String> = painter.ui().into_iter().map(|(name, _)| name).collect();
        for name in [
            "meta.fnt",
            "icons-19.fnt",
            "shapes.fnt",
            "OFL-1.1-Inter.txt",
            "OFL-1.1-BarlowCondensed.txt",
        ] {
            assert!(
                names.iter().any(|found| found == name),
                "{name} in {names:?}"
            );
        }
    }
}
