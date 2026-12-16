//! ILBM pictures for Amiga programs: the covers of the stick catalog (`docs/design/stick-catalog.md`).

use crate::scale::Area;
use crate::{Bitmap, DecodeError, Image, Recipe, ThumbSize};

/// A picture in at most 256 colours as an Amiga program reads it: an IFF ILBM file with
/// 8 bitplanes, its own palette and ByteRun1 compression.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ilbm {
    pub width: u32,
    pub height: u32,
    pub palette: Vec<[u8; 3]>,
    /// One palette index per pixel, rows from the top.
    pub pixels: Vec<u8>,
}

impl Ilbm {
    /// The image file `bytes` as a cover of `width`×`height` (4:5), made like a grid thumbnail.
    pub fn cover(bytes: &[u8], width: u32, height: u32) -> Result<Ilbm, DecodeError> {
        let tile = Recipe::Thumb(ThumbSize::S160)
            .make(Image::read(bytes)?)?
            .bitmap;
        let area = Area::whole(tile.width, tile.height);
        Ok(Ilbm::of(&tile.scaled(area, width, height)))
    }

    /// The bitmap in at most 256 colours, chosen by median cut; transparent parts become black.
    pub fn of(bitmap: &Bitmap) -> Ilbm {
        // Colours are counted in 15 bits. A box of such colours is split at the median pixel of
        // its widest side until there are 256 boxes; a box's colour is the mean of its pixels.
        const COLOURS: usize = 256;
        // Premultiplied pixels are already over black.
        let pixels = bitmap.pixels.as_chunks::<4>().0;
        let colour = |pixel: &[u8; 4]| {
            usize::from(pixel[0] >> 3) << 10
                | usize::from(pixel[1] >> 3) << 5
                | usize::from(pixel[2] >> 3)
        };
        let side = |colour: usize, axis: usize| (colour >> (10 - 5 * axis)) & 31;
        // Pixels and the sums of red, green and blue per colour.
        let mut counts = vec![[0u64; 4]; 1 << 15];
        for pixel in pixels {
            let count = &mut counts[colour(pixel)];
            count[0] += 1;
            for channel in 0..3 {
                count[channel + 1] += u64::from(pixel[channel]);
            }
        }
        let mut boxes: Vec<Vec<usize>> = vec![(0..1 << 15).filter(|&c| counts[c][0] > 0).collect()];
        while boxes.len() < COLOURS {
            let widest = boxes
                .iter()
                .enumerate()
                .filter(|(_, colours)| colours.len() > 1)
                .flat_map(|(index, colours)| {
                    (0..3).map(move |axis| {
                        let values = colours.iter().map(|&c| side(c, axis));
                        let range = values.clone().max().unwrap_or(0) - values.min().unwrap_or(0);
                        (range, index, axis)
                    })
                })
                .max();
            let Some((_, index, axis)) = widest else {
                break;
            };
            let mut colours = boxes.swap_remove(index);
            colours.sort_unstable_by_key(|&c| side(c, axis));
            let total: u64 = colours.iter().map(|&c| counts[c][0]).sum();
            let mut below = 0;
            let median = colours
                .iter()
                .position(|&c| {
                    below += counts[c][0];
                    below * 2 >= total
                })
                .unwrap_or(0);
            let upper = colours.split_off((median + 1).min(colours.len() - 1));
            boxes.push(colours);
            boxes.push(upper);
        }
        let mut index = vec![0u8; 1 << 15];
        let palette = boxes
            .iter()
            .enumerate()
            .map(|(i, colours)| {
                let mut sum = [0u64; 4];
                for &c in colours {
                    index[c] = i as u8;
                    for (total, part) in sum.iter_mut().zip(counts[c]) {
                        *total += part;
                    }
                }
                let mean = |channel: usize| (sum[channel] / sum[0].max(1)) as u8;
                [mean(1), mean(2), mean(3)]
            })
            .collect();
        Ilbm {
            width: bitmap.width,
            height: bitmap.height,
            palette,
            pixels: pixels.iter().map(|pixel| index[colour(pixel)]).collect(),
        }
    }

    /// The IFF file: `BMHD`, `CMAP` with 256 colours, `BODY` with each plane row in ByteRun1.
    pub fn encode(&self) -> Vec<u8> {
        const PLANES: u8 = 8;
        let (width, height) = (self.width as u16, self.height as u16);
        let mut header = Vec::with_capacity(20);
        header.extend(width.to_be_bytes());
        header.extend(height.to_be_bytes());
        // Position, planes, no mask, ByteRun1, pad, transparent colour, square pixels, page.
        header.extend([0, 0, 0, 0, PLANES, 0, 1, 0, 0, 0, 1, 1]);
        header.extend(width.to_be_bytes());
        header.extend(height.to_be_bytes());

        let mut palette: Vec<u8> = self.palette.iter().flatten().copied().collect();
        palette.resize(3 << PLANES, 0);

        let row_bytes = usize::from(width).div_ceil(16) * 2;
        let mut body = Vec::new();
        let mut plane = vec![0u8; row_bytes];
        for row in self.pixels.chunks_exact(usize::from(width).max(1)) {
            for bit in 0..PLANES {
                plane.fill(0);
                for (x, index) in row.iter().enumerate() {
                    if index >> bit & 1 != 0 {
                        plane[x / 8] |= 0x80 >> (x % 8);
                    }
                }
                pack(&plane, &mut body);
            }
        }

        let mut form = b"ILBM".to_vec();
        for (id, chunk) in [(b"BMHD", header), (b"CMAP", palette), (b"BODY", body)] {
            form.extend(id);
            form.extend((chunk.len() as u32).to_be_bytes());
            form.extend(&chunk);
            if chunk.len() % 2 == 1 {
                form.push(0);
            }
        }
        let mut file = b"FORM".to_vec();
        file.extend((form.len() as u32).to_be_bytes());
        file.extend(form);
        file
    }
}

/// ByteRun1 of one plane row: `n` 0–127 copies the next `n + 1` bytes, `n` −1 to −127 repeats
/// the next byte `1 − n` times.
fn pack(row: &[u8], out: &mut Vec<u8>) {
    const MAX: usize = 128;
    let repeats = |at: usize| {
        row[at..]
            .iter()
            .take(MAX)
            .take_while(|&&byte| byte == row[at])
            .count()
    };
    let mut at = 0;
    while at < row.len() {
        // A repeat pays from three equal bytes on.
        let run = repeats(at);
        if run >= 3 {
            out.push((257 - run) as u8);
            out.push(row[at]);
            at += run;
            continue;
        }
        let start = at;
        while at < row.len() && at - start < MAX && repeats(at) < 3 {
            at += 1;
        }
        out.push((at - start - 1) as u8);
        out.extend(&row[start..at]);
    }
}

#[cfg(test)]
mod tests {
    use image::ImageFormat;

    use super::*;
    use crate::Colour;
    use crate::decode::tests::{encode, picture};

    /// Reads an ILBM as an Amiga program would: header, palette, planes; panics on anything else.
    fn read(file: &[u8]) -> Ilbm {
        let long = |at: usize| u32::from_be_bytes(file[at..at + 4].try_into().unwrap()) as usize;
        assert_eq!((&file[..4], &file[8..12]), (&b"FORM"[..], &b"ILBM"[..]));
        assert_eq!(long(4), file.len() - 8);
        let (mut width, mut height, mut palette, mut pixels) = (0, 0, Vec::new(), Vec::new());
        let mut at = 12;
        while at < file.len() {
            let (id, size) = (&file[at..at + 4], long(at + 4));
            let chunk = &file[at + 8..at + 8 + size];
            match id {
                b"BMHD" => {
                    width = usize::from(u16::from_be_bytes([chunk[0], chunk[1]]));
                    height = usize::from(u16::from_be_bytes([chunk[2], chunk[3]]));
                    assert_eq!((chunk[8], chunk[9], chunk[10]), (8, 0, 1));
                }
                b"CMAP" => palette = chunk.as_chunks::<3>().0.to_vec(),
                b"BODY" => {
                    let mut planes = Vec::new();
                    let mut i = 0;
                    while i < chunk.len() {
                        let n = chunk[i] as i8;
                        if n >= 0 {
                            planes.extend(&chunk[i + 1..i + 2 + n as usize]);
                            i += 2 + n as usize;
                        } else {
                            planes.extend(std::iter::repeat_n(chunk[i + 1], 1 + (-n) as usize));
                            i += 2;
                        }
                    }
                    let row_bytes = width.div_ceil(16) * 2;
                    assert_eq!(planes.len(), row_bytes * 8 * height);
                    for row in planes.chunks_exact(row_bytes * 8) {
                        for x in 0..width {
                            let bit =
                                |plane: usize| row[plane * row_bytes + x / 8] >> (7 - x % 8) & 1;
                            pixels.push((0..8).map(|plane| bit(plane) << plane).sum());
                        }
                    }
                }
                _ => {}
            }
            at += 8 + size + size % 2;
        }
        Ilbm {
            width: width as u32,
            height: height as u32,
            palette,
            pixels,
        }
    }

    fn colours(ilbm: &Ilbm) -> Vec<[u8; 3]> {
        ilbm.pixels
            .iter()
            .map(|&index| ilbm.palette[usize::from(index)])
            .collect()
    }

    #[test]
    fn few_colours_stay_exact() {
        let pixels = picture(13, 6, 255);
        let bitmap = Bitmap {
            width: 13,
            height: 6,
            pixels: pixels.clone(),
        };
        let ilbm = Ilbm::of(&bitmap);
        assert_eq!(ilbm.palette.len(), 4);
        let original: Vec<[u8; 3]> = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| [p[0], p[1], p[2]])
            .collect();
        assert_eq!(colours(&ilbm), original);

        let read = read(&ilbm.encode());
        assert_eq!(
            (read.width, read.height, &read.pixels),
            (13, 6, &ilbm.pixels)
        );
        assert_eq!(read.palette.len(), 256);
        assert_eq!(read.palette[..4], ilbm.palette[..]);
    }

    #[test]
    fn many_colours_reduced_to_256() {
        let (width, height) = (144u32, 180u32);
        let mut bitmap = Bitmap::new(width, height);
        for (i, pixel) in bitmap.pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (x, y) = (i as u32 % width, i as u32 / width);
            pixel.copy_from_slice(&[
                (x * 255 / width) as u8,
                (y * 255 / height) as u8,
                ((x + y) % 256) as u8,
                255,
            ]);
        }
        let ilbm = Ilbm::of(&bitmap);
        assert_eq!(ilbm.palette.len(), 256);
        let error = colours(&ilbm)
            .iter()
            .zip(bitmap.pixels.as_chunks::<4>().0)
            .map(|(a, b)| (0..3).map(|c| a[c].abs_diff(b[c]) as u32).max().unwrap())
            .max()
            .unwrap();
        assert!(error < 48, "error {error}");
        assert_eq!(read(&ilbm.encode()).pixels, ilbm.pixels);
    }

    #[test]
    fn runs_packed() {
        let mut row = vec![7u8; 200];
        row[150..153].copy_from_slice(&[1, 2, 1]);
        let mut packed = Vec::new();
        pack(&row, &mut packed);
        assert!(packed.len() < 12, "{packed:?}");
        // An empty picture and odd sizes encode as well.
        let blank = Ilbm::of(&Bitmap::filled(3, 1, Colour::rgb(9, 9, 9)));
        assert_eq!(read(&blank.encode()).pixels, [0, 0, 0]);
    }

    #[test]
    fn cover_from_an_image_file() {
        let file = encode(&picture(90, 120, 255), 90, 120, ImageFormat::Png);
        let cover = Ilbm::cover(&file, 144, 180).unwrap();
        assert_eq!(
            (cover.width, cover.height, cover.pixels.len()),
            (144, 180, 144 * 180)
        );
        // The red quadrant is top left.
        let [r, g, b] = cover.palette[usize::from(cover.pixels[20 * 144 + 20])];
        assert!(r > 150 && g < 100 && b < 100);
        assert!(Ilbm::cover(b"not an image", 144, 180).is_err());
    }
}
