//! Draws the 16 generated covers of `docs/design/icons/cover-examples.svg` at each thumbnail size,
//! for comparing by eye: `cargo run -p arl-media --example covers -- <folder>` writes
//! `covers-160.png`, `covers-240.png` and `covers-480.png` there.

use std::path::{Path, PathBuf};

use arl_media::{Bitmap, Colour, CoverFacts, FontSet, Image, Recipe, ThumbSize};

fn main() {
    let folder = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| ".".into()));
    let fonts = FontSet::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts"))
        .expect("the bundled fonts");
    let cover =
        |title: &str, genre: Option<(&str, &str)>, year, publisher: Option<&str>| CoverFacts {
            title: title.into(),
            genre: genre.map(|(id, _)| id.into()),
            label: genre.map(|(_, name)| name.into()),
            year,
            publisher: publisher.map(Into::into),
        };
    let long = "The Incredibly Long Journey of Captain Quillfeather and the Clockwork Compass";
    let covers = [
        cover(
            "Nebula Run",
            Some(("shooter", "Shooter")),
            Some(1991),
            Some("Orbit Works"),
        ),
        cover(
            "Solar Sails",
            Some(("platform", "Platform")),
            Some(1989),
            Some("Kestrel Software"),
        ),
        cover("Zeta", Some(("puzzle", "Puzzle")), Some(1993), None),
        cover(
            "Castle of the Seven Lanterns",
            Some(("adventure", "Adventure")),
            Some(1992),
            Some("Lanternhouse"),
        ),
        cover(
            "Vector Valley Grand Prix",
            Some(("racing", "Racing")),
            None,
            Some("Northlight"),
        ),
        cover("Aardvarks", None, None, None),
        cover(
            "Iron Harvest Tactics",
            Some(("strategy", "Strategy")),
            Some(1994),
            Some("Blue Meridian Interactive"),
        ),
        cover(
            long,
            Some(("rpg", "Role-playing")),
            Some(1990),
            Some("Tallow"),
        ),
        cover(
            "Midnight Kickoff",
            Some(("sports", "Sports")),
            Some(1992),
            Some("Half Volley"),
        ),
        cover(
            "Brawl Street",
            Some(("fighting/beat-em-up", "Fighting")),
            Some(1993),
            Some("Knuckle"),
        ),
        CoverFacts {
            label: Some("Application".into()),
            ..cover("Pixel Paint", None, Some(1988), Some("Easel"))
        },
        cover(
            "Dungeon of Ash",
            Some(("rpg", "Role-playing")),
            Some(1991),
            Some("Emberforge"),
        ),
        cover(
            "Nebula Run",
            Some(("shooter", "Shooter")),
            Some(1991),
            Some("Orbit Works"),
        ),
        cover(
            "Castle of the Seven Lanterns",
            Some(("adventure", "Adventure")),
            Some(1992),
            Some("Lanternhouse"),
        ),
        cover("Zeta", Some(("puzzle", "Puzzle")), None, None),
        cover(
            long,
            Some(("board", "Board, cards and casino")),
            Some(1990),
            Some("Tallow"),
        ),
    ];
    let screenshot = screenshot().png();
    for size in [ThumbSize::S160, ThumbSize::S240, ThumbSize::S480] {
        let (width, height) = (size.width(), size.height());
        let (margin, gap) = (width / 5, width * 3 / 20);
        let mut sheet = Bitmap::filled(
            2 * margin + 8 * width + 7 * gap,
            2 * margin + 2 * height + gap,
            Colour::rgb(0x11, 0x12, 0x18),
        );
        for (n, cover) in covers.iter().enumerate() {
            let shot = (n >= 12).then(|| Image::read(&screenshot).expect("a PNG"));
            let mut thumb = size.generated(shot, cover, &fonts).expect("drawn").bitmap;
            Recipe::Thumb(size).mask(&mut thumb);
            let (column, row) = (n as u32 % 8, n as u32 / 8);
            sheet.draw(
                &thumb,
                (margin + column * (width + gap)) as i32,
                (margin + row * (height + gap)) as i32,
            );
        }
        let path = folder.join(format!("covers-{width}.png"));
        std::fs::write(&path, sheet.png()).expect("written");
        println!("{}", path.display());
    }
}

/// A screenshot of an invented game in Amiga size: night sky, stars, towers, a ship.
fn screenshot() -> Bitmap {
    let mut shot = Bitmap::filled(320, 256, Colour::rgb(0x4A, 0x1B, 0x5E));
    for n in 0..14u32 {
        let (x, y) = ((n * 71 + 49) % 320, (n * 39 + 23) % 120);
        shot.fill_rect(
            x as f32,
            y as f32,
            4.0,
            4.0,
            Colour::rgba(0xEB, 0xEB, 0xEB, 204),
        );
    }
    let greens = [
        Colour::rgb(0x2E, 0x7D, 0x4F),
        Colour::rgb(0x3B, 0x8F, 0x5C),
        Colour::rgb(0x25, 0x6B, 0x43),
    ];
    for n in 0..10u32 {
        let top = 106 + (n * 23) % 70;
        shot.fill_rect(
            (n * 32) as f32,
            top as f32,
            32.0,
            (256 - top) as f32,
            greens[n as usize % 3],
        );
    }
    shot.fill_rect(128.0, 80.0, 32.0, 16.0, Colour::rgb(0xE5, 0x60, 0x4F));
    shot.fill_rect(144.0, 72.0, 16.0, 8.0, Colour::rgb(0xEB, 0xEB, 0xEB));
    shot.fill_rect(200.0, 56.0, 16.0, 8.0, Colour::rgb(0xFF, 0xD7, 0x5E));
    shot.fill_rect(240.0, 104.0, 16.0, 8.0, Colour::rgb(0xFF, 0xD7, 0x5E));
    shot
}
