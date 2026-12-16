//! Draws moving quads and prints the input.
//! `cargo run -p arl-display-sdl3 --example quads -- [options] [gamepad mapping files]`
//!
//! Options: `--fullscreen`, `--frames <n>` (stop after n frames).
//! Keys and pad: Escape quits; R or Start releases the display for three seconds and acquires it again (meanwhile
//! `ls -l /proc/<pid>/fd` shows that no DRM or input device is open); F toggles full screen; Space or A plays a sound.
//! Without a screen: `SDL_VIDEO_DRIVER=offscreen SDL_AUDIO_DRIVER=dummy … -- --frames 120`.

use std::f32::consts::TAU;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use std::{env, process, thread};

use arl_display_sdl3::{Sdl3Display, Sdl3Options};
use arl_ui::{
    Bitmap, Colour, Display, InputEvent, Key, PadButton, PixelRect, Quad, Sampling, TextureId,
};

fn main() {
    let mut options = Sdl3Options {
        title: "ARL quads".into(),
        ..Sdl3Options::default()
    };
    let mut frames = None;
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--fullscreen" => options.fullscreen = true,
            "--frames" => frames = args.next().and_then(|n| n.parse::<u32>().ok()),
            _ => options.mappings.push(arg.into()),
        }
    }
    let mut display: Box<dyn Display> = match Sdl3Display::open(options) {
        Ok(display) => Box::new(display),
        Err(error) => {
            eprintln!("{error}");
            process::exit(1);
        }
    };
    println!("{:?}, pid {}", display.info(), process::id());

    // A waker from another thread, as worker results use it.
    let waker = display.waker();
    let running = Arc::new(AtomicBool::new(true));
    let ticker = thread::spawn({
        let running = running.clone();
        move || {
            while running.load(Ordering::Relaxed) {
                thread::sleep(Duration::from_secs(2));
                waker();
            }
        }
    });

    let sound = display.load_sound(&beep()).expect("beep");
    let mut textures = create_textures(display.as_mut());
    let start = Instant::now();
    let mut fullscreen = false;
    let mut frame = 0;
    let mut events = Vec::new();
    'frames: loop {
        events.clear();
        display.poll(Some(Duration::from_millis(16)), &mut events);
        for event in events.drain(..) {
            println!("{event:?}");
            match event {
                InputEvent::Quit
                | InputEvent::Key {
                    key: Key::Escape,
                    down: true,
                    ..
                } => break 'frames,
                InputEvent::Key {
                    key: Key::Char('r'),
                    down: true,
                    ..
                }
                | InputEvent::PadButton {
                    button: PadButton::Start,
                    down: true,
                    ..
                } => {
                    let seed = display.release();
                    println!("released; acquiring again in 3 s");
                    thread::sleep(Duration::from_secs(3));
                    display = match seed.acquire() {
                        Ok(display) => display,
                        Err((error, _)) => {
                            eprintln!("acquire: {error}");
                            process::exit(75);
                        }
                    };
                    println!("acquired: {:?}", display.info());
                    textures = create_textures(display.as_mut());
                }
                InputEvent::Key {
                    key: Key::Char('f'),
                    down: true,
                    ..
                } => {
                    fullscreen = !fullscreen;
                    display.set_fullscreen(fullscreen);
                }
                InputEvent::Key {
                    key: Key::Space,
                    down: true,
                    ..
                }
                | InputEvent::PadButton {
                    button: PadButton::South,
                    down: true,
                    ..
                } => display.play(sound),
                _ => {}
            }
        }
        draw(display.as_mut(), &textures, start.elapsed().as_secs_f32());
        frame += 1;
        if frames.is_some_and(|frames| frame >= frames) {
            break;
        }
    }
    running.store(false, Ordering::Relaxed);
    drop(display.release());
    ticker.join().unwrap();
}

/// A gradient, a checker board (drawn with nearest sampling) and a soft dot; premultiplied like `arl-media` makes them.
fn create_textures(display: &mut dyn Display) -> [TextureId; 3] {
    let make = |size: u32, pixel: &dyn Fn(u32, u32) -> [u8; 4]| Bitmap {
        width: size,
        height: size,
        pixels: (0..size * size)
            .flat_map(|i| pixel(i % size, i / size))
            .collect(),
    };
    let gradient = make(64, &|x, y| [(x * 4) as u8, (y * 4) as u8, 160, 255]);
    let checker = make(8, &|x, y| {
        if (x + y) % 2 == 0 {
            [240, 240, 240, 255]
        } else {
            [30, 30, 30, 255]
        }
    });
    let dot = make(64, &|x, y| {
        let (dx, dy) = (x as f32 - 31.5, y as f32 - 31.5);
        let alpha = (1.0 - (dx * dx + dy * dy).sqrt() / 32.0).clamp(0.0, 1.0);
        let a = (alpha * 255.0) as u8;
        [a, (alpha * 200.0) as u8, (alpha * 80.0) as u8, a]
    });
    [
        display.create_texture(&gradient, Sampling::Linear).unwrap(),
        display.create_texture(&checker, Sampling::Nearest).unwrap(),
        display.create_texture(&dot, Sampling::Linear).unwrap(),
    ]
}

fn draw(display: &mut dyn Display, textures: &[TextureId; 3], seconds: f32) {
    let info = display.info();
    let (width, height) = (info.width as f32, info.height as f32);
    let size = height / 6.0;
    display.begin(Colour::rgba(16, 20, 32, 255));
    display.fill(
        PixelRect {
            x: 0.0,
            y: height * 0.8,
            width,
            height: height * 0.2,
        },
        Colour::rgba(255, 255, 255, 40),
    );
    for i in 0..12 {
        let phase = i as f32 / 12.0 * TAU;
        let texture = textures[i % 3];
        let x = (width - size) * (0.5 + 0.45 * (seconds * 0.7 + phase).sin());
        let y = (height - size) * (0.5 + 0.45 * (seconds * 1.1 + phase * 2.0).cos());
        let source = if texture == textures[1] { 8.0 } else { 64.0 };
        display.draw(&Quad {
            texture,
            source: PixelRect {
                x: 0.0,
                y: 0.0,
                width: source,
                height: source,
            },
            target: PixelRect {
                x,
                y,
                width: size,
                height: size,
            },
            opacity: 0.55 + 0.45 * (seconds * 2.0 + phase).sin(),
            tint: Colour::rgba(255, 255 - (i * 15) as u8, 255, 255),
        });
    }
    // A band that only shows what passes through it.
    let band = PixelRect {
        x: 0.0,
        y: height * 0.45,
        width,
        height: height * 0.1,
    };
    display.clip(Some(band));
    display.fill(band, Colour::rgba(255, 80, 80, 90));
    display.clip(None);
    display.present();
}

/// A short beep as a WAV file.
fn beep() -> Vec<u8> {
    let samples: Vec<i16> = (0..4410)
        .map(|i| ((i as f32 * 880.0 * TAU / 44100.0).sin() * 6000.0) as i16)
        .collect();
    let data = samples.len() as u32 * 2;
    let mut wav = Vec::new();
    for part in [
        &b"RIFF"[..],
        &(36 + data).to_le_bytes(),
        b"WAVEfmt ",
        &16u32.to_le_bytes(),
        &1u16.to_le_bytes(),
        &1u16.to_le_bytes(),
        &44100u32.to_le_bytes(),
        &88200u32.to_le_bytes(),
        &2u16.to_le_bytes(),
        &16u16.to_le_bytes(),
        b"data",
        &data.to_le_bytes(),
    ] {
        wav.extend_from_slice(part);
    }
    wav.extend(samples.iter().flat_map(|sample| sample.to_le_bytes()));
    wav
}
