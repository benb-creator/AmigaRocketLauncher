//! QR codes for link cards and the shop address (task T52).

use qrcodegen::{QrCode, QrCodeEcc};

use crate::{Bitmap, Colour};

/// A QR code of a text: its dark and light modules, with the quiet zone around them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Qr {
    /// Modules per side, quiet zone included.
    side: u32,
    dark: Vec<bool>,
}

/// The text does not fit into a QR code.
#[derive(Debug, thiserror::Error)]
#[error("the text is too long for a QR code")]
pub struct QrError;

impl Qr {
    /// Light modules a reader needs around the code.
    const QUIET: u32 = 4;

    /// The code of `text`, with medium error correction (phones read it from a screen across a room).
    pub fn new(text: &str) -> Result<Qr, QrError> {
        let code = QrCode::encode_text(text, QrCodeEcc::Medium).map_err(|_| QrError)?;
        let size = code.size() as u32;
        let side = size + 2 * Self::QUIET;
        let dark = (0..side * side)
            .map(|at| {
                let (x, y) = ((at % side) as i32, (at / side) as i32);
                let quiet = Self::QUIET as i32;
                code.get_module(x - quiet, y - quiet)
            })
            .collect();
        Ok(Qr { side, dark })
    }

    /// Modules per side, quiet zone included.
    pub fn side(&self) -> u32 {
        self.side
    }

    /// The code as dark modules on white, at the largest whole number of pixels per module that
    /// fits into `size` pixels (at least one), so every module is sharp.
    pub fn bitmap(&self, size: u32) -> Bitmap {
        let module = (size / self.side).max(1);
        let width = self.side * module;
        let mut bitmap = Bitmap::filled(width, width, Colour::WHITE);
        let dark = Colour::rgb(0x11, 0x12, 0x18).premultiplied();
        for (at, _) in self.dark.iter().enumerate().filter(|(_, dark)| **dark) {
            let (x, y) = (at as u32 % self.side, at as u32 / self.side);
            for row in y * module..(y + 1) * module {
                let start = (row * width + x * module) as usize * 4;
                let (pixels, _) =
                    bitmap.pixels[start..start + module as usize * 4].as_chunks_mut::<4>();
                pixels.fill(dark);
            }
        }
        bitmap
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_has_finder_patterns_and_a_quiet_zone() {
        let qr = Qr::new("https://www.lemonamiga.com/games/details.php?id=1535").unwrap();
        // Version 3 or 4 (29 or 33 modules) with 4 modules of quiet zone on each side.
        assert!((37..=41).contains(&qr.side()), "{}", qr.side());
        let bitmap = qr.bitmap(400);
        let module = 400 / qr.side();
        assert_eq!(bitmap.width, qr.side() * module);
        let at = |x: u32, y: u32| bitmap.pixel(x * module + module / 2, y * module + module / 2);
        let white = [255, 255, 255, 255];
        assert_eq!(at(0, 0), white, "quiet zone");
        assert_ne!(at(4, 4), white, "the finder's outer ring");
        assert_eq!(at(5, 5), white, "the finder's light ring");
        assert_ne!(at(7, 7), white, "the finder's centre");
        let last = qr.side() - 5;
        assert_ne!(at(last, 4), white, "the top right finder");
        assert_ne!(at(4, last), white, "the bottom left finder");
    }

    #[test]
    fn a_small_size_still_gives_one_pixel_per_module() {
        let qr = Qr::new("x").unwrap();
        assert_eq!(qr.bitmap(3).width, qr.side());
    }

    #[test]
    fn too_long_a_text_is_an_error() {
        assert!(Qr::new(&"x".repeat(5000)).is_err());
    }
}
