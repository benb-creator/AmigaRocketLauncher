//! Scaling with `fast_image_resize` (SIMD on x86 and on the ARM of a Raspberry Pi).

use fast_image_resize::images::ImageRef;
use fast_image_resize::{FilterType, IntoImageView, PixelType, ResizeAlg, ResizeOptions, Resizer};

use crate::Bitmap;

/// A part of an image, in its pixels; fractions are allowed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

impl Area {
    /// The whole image.
    pub fn whole(width: u32, height: u32) -> Area {
        Area {
            left: 0.0,
            top: 0.0,
            width: width.into(),
            height: height.into(),
        }
    }

    /// The largest centred part of an image with the aspect (width / height) `aspect`.
    pub fn centred(width: u32, height: u32, aspect: f64) -> Area {
        let (width, height) = (f64::from(width), f64::from(height));
        if width / height > aspect {
            let part = height * aspect;
            Area {
                left: (width - part) / 2.0,
                top: 0.0,
                width: part,
                height,
            }
        } else {
            let part = width / aspect;
            Area {
                left: 0.0,
                top: (height - part) / 2.0,
                width,
                height: part,
            }
        }
    }
}

/// How scaling treats the pixels when it enlarges an image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    /// Interpolated: covers, photos, scans.
    Smooth,
    /// Nearest neighbour: screenshots keep their crisp pixels (`ux.md` 7).
    Sharp,
}

impl Filter {
    /// Scales `area` of `source` to `width`×`height` pixels of the same type. Premultiplied
    /// pixels stay premultiplied: the alpha is not touched on the way.
    pub(crate) fn resize(
        self,
        source: &impl IntoImageView,
        area: Area,
        width: u32,
        height: u32,
    ) -> Vec<u8> {
        // Reducing: Hamming costs as little as bilinear and looks like bicubic. Enlarging: Catmull-Rom.
        let algorithm = if f64::from(width) < area.width && f64::from(height) < area.height {
            ResizeAlg::Convolution(FilterType::Hamming)
        } else if self == Filter::Smooth {
            ResizeAlg::Convolution(FilterType::CatmullRom)
        } else {
            ResizeAlg::Nearest
        };
        let options = ResizeOptions::new()
            .resize_alg(algorithm)
            .crop(area.left, area.top, area.width, area.height)
            .use_alpha(false);
        let pixel_type = source.pixel_type().expect("a known pixel type");
        let mut target = fast_image_resize::images::Image::new(width, height, pixel_type);
        Resizer::new()
            .resize(source, &mut target, &options)
            .expect("pixel types match and the area lies inside");
        target.into_vec()
    }
}

impl Bitmap {
    /// `area` of the bitmap, scaled smoothly to `width`×`height`.
    pub fn scaled(&self, area: Area, width: u32, height: u32) -> Bitmap {
        let source = ImageRef::new(self.width, self.height, &self.pixels, PixelType::U8x4)
            .expect("size matches");
        Bitmap {
            width,
            height,
            pixels: Filter::Smooth.resize(&source, area, width, height),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Colour;

    #[test]
    fn centred_area_cuts_the_longer_side() {
        let area = Area::centred(1000, 1000, 0.8);
        assert_eq!(
            area,
            Area {
                left: 100.0,
                top: 0.0,
                width: 800.0,
                height: 1000.0
            }
        );
        let area = Area::centred(800, 1200, 0.8);
        assert_eq!(
            area,
            Area {
                left: 0.0,
                top: 100.0,
                width: 800.0,
                height: 1000.0
            }
        );
        assert_eq!(Area::centred(400, 500, 0.8), Area::whole(400, 500));
    }

    #[test]
    fn scaled_has_the_size_and_keeps_a_flat_colour() {
        let colour = Colour::rgba(200, 100, 50, 128);
        let bitmap = Bitmap::filled(90, 70, colour);
        for (width, height) in [(30, 20), (200, 150), (1, 1), (90, 70)] {
            let scaled = bitmap.scaled(Area::whole(90, 70), width, height);
            assert_eq!(
                (scaled.width, scaled.height, scaled.pixels.len()),
                (width, height, (width * height * 4) as usize)
            );
            assert_eq!(scaled.pixel(width / 2, height / 2), colour.premultiplied());
        }
    }

    #[test]
    fn scaled_takes_only_the_area() {
        let mut bitmap = Bitmap::filled(100, 100, Colour::rgb(255, 0, 0));
        bitmap.draw(&Bitmap::filled(50, 100, Colour::rgb(0, 0, 255)), 50, 0);
        let right = bitmap.scaled(
            Area {
                left: 50.0,
                top: 0.0,
                width: 50.0,
                height: 100.0,
            },
            10,
            10,
        );
        // The filter reaches a little over the edge of the area, as it does inside an image.
        assert!((0..10).all(|y| (2..10).all(|x| right.pixel(x, y) == [0, 0, 255, 255])));
        assert!(right.pixel(0, 5)[2] > 200);
    }

    #[test]
    fn sharp_enlarging_keeps_pixels() {
        let mut bitmap = Bitmap::filled(2, 1, Colour::BLACK);
        bitmap.draw(&Bitmap::filled(1, 1, Colour::WHITE), 1, 0);
        let source = ImageRef::new(2, 1, &bitmap.pixels, PixelType::U8x4).unwrap();
        let sharp = Filter::Sharp.resize(&source, Area::whole(2, 1), 8, 1);
        let values: Vec<u8> = sharp.as_chunks::<4>().0.iter().map(|p| p[0]).collect();
        assert_eq!(values, [0, 0, 0, 0, 255, 255, 255, 255]);
        let smooth = Filter::Smooth.resize(&source, Area::whole(2, 1), 8, 1);
        assert!(
            smooth
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[0] > 0 && p[0] < 255)
        );
    }
}
