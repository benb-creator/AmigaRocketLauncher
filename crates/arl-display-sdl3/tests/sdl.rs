//! `Sdl3Display` on SDL's offscreen video and dummy sound drivers. SDL is one process-wide library that wants
//! its video on one thread, so these tests run in order on the main thread (`harness = false`).

use std::collections::BTreeSet;
use std::ffi::CStr;
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use arl_display_sdl3::{Sdl3Display, Sdl3Options};
use arl_ui::{
    Bitmap, Colour, Display, DisplaySeed, InputEvent, PadAxis, PadButton, PixelRect, Quad, Sampling,
};
use sdl3::sys::joystick as sys;

fn main() {
    // SAFETY: no other thread runs yet.
    unsafe {
        std::env::set_var("SDL_VIDEO_DRIVER", "offscreen");
        std::env::set_var("SDL_AUDIO_DRIVER", "dummy");
    }
    log::set_logger(&Logger).unwrap();
    log::set_max_level(log::LevelFilter::Warn);
    let tests: [(&str, fn()); 5] = [
        ("release_and_acquire_twice", release_and_acquire_twice),
        ("waker_ends_a_waiting_poll", waker_ends_a_waiting_poll),
        ("quads_blend_premultiplied", quads_blend_premultiplied),
        ("gamepad_from_mapping_file", gamepad_from_mapping_file),
        ("broken_input_gives_errors", broken_input_gives_errors),
    ];
    for (name, test) in tests {
        test();
        assert_eq!(WARNINGS.load(Ordering::SeqCst), 0, "{name} logged warnings");
        println!("test {name} ... ok");
    }
    println!("\ntest result: ok. {} passed", tests.len());
}

static WARNINGS: AtomicUsize = AtomicUsize::new(0);

/// Prints the display's warnings; a warning fails the test.
struct Logger;

impl log::Log for Logger {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::Level::Warn
    }

    fn log(&self, record: &log::Record) {
        WARNINGS.fetch_add(1, Ordering::SeqCst);
        eprintln!("{}: {}", record.level(), record.args());
    }

    fn flush(&self) {}
}

fn open() -> Sdl3Display {
    let options = Sdl3Options {
        title: "ARL test".into(),
        ..Sdl3Options::default()
    };
    Sdl3Display::open(options).expect("offscreen display")
}

/// The open file descriptors of this process with what they point to.
fn open_files() -> BTreeSet<String> {
    fs::read_dir("/proc/self/fd")
        .unwrap()
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let target = fs::read_link(entry.path()).ok()?;
            Some(format!(
                "{} → {}",
                entry.file_name().to_string_lossy(),
                target.display()
            ))
        })
        .collect()
}

fn assert_nothing_left_open(before: &BTreeSet<String>) {
    let now = open_files();
    let left: Vec<_> = now.difference(before).collect();
    assert!(left.is_empty(), "left open after release: {left:?}");
    for device in [
        "/dev/dri",
        "/dev/input",
        "/dev/snd",
        "/dev/hidraw",
        "/dev/fb",
    ] {
        assert!(
            !now.iter().any(|file| file.contains(device)),
            "{device} open: {now:?}"
        );
    }
}

fn bitmap(width: u32, height: u32, pixel: [u8; 4]) -> Bitmap {
    Bitmap {
        width,
        height,
        pixels: pixel.repeat((width * height) as usize),
    }
}

fn rect(x: f32, y: f32, width: f32, height: f32) -> PixelRect {
    PixelRect {
        x,
        y,
        width,
        height,
    }
}

/// A short 16-bit mono WAV file.
fn wav() -> Vec<u8> {
    let samples: Vec<i16> = (0..2205)
        .map(|i| ((i as f32 * 0.06).sin() * 8000.0) as i16)
        .collect();
    let data = (samples.len() * 2) as u32;
    let mut wav = Vec::new();
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&22050u32.to_le_bytes());
    wav.extend_from_slice(&44100u32.to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data.to_le_bytes());
    for sample in samples {
        wav.extend_from_slice(&sample.to_le_bytes());
    }
    wav
}

/// Polls until `found` holds for the events so far, at most a second.
fn poll_until(display: &mut dyn Display, found: impl Fn(&[InputEvent]) -> bool) -> Vec<InputEvent> {
    let start = Instant::now();
    let mut events = Vec::new();
    while !found(&events) {
        assert!(
            start.elapsed() < Duration::from_secs(1),
            "not found in {events:?}"
        );
        display.poll(Some(Duration::from_millis(10)), &mut events);
    }
    events
}

fn draw_frame(display: &mut dyn Display) {
    let texture = display
        .create_texture(&bitmap(16, 16, [255, 255, 255, 255]), Sampling::Linear)
        .unwrap();
    display.begin(Colour::BLACK);
    display.draw(&Quad {
        texture,
        source: rect(0.0, 0.0, 16.0, 16.0),
        target: rect(10.0, 10.0, 100.0, 100.0),
        opacity: 0.8,
        tint: Colour::WHITE,
    });
    display.present();
}

fn release_and_acquire_twice() {
    let before = open_files();
    let mut display: Box<dyn Display> = Box::new(open());
    let info = display.info();
    assert!(info.width > 0 && info.height > 0 && info.windowed);
    let old_texture = display
        .create_texture(&bitmap(4, 4, [0, 0, 0, 255]), Sampling::Nearest)
        .unwrap();
    let sound = display.load_sound(&wav()).unwrap();
    display.play(sound);
    draw_frame(display.as_mut());
    let mut seed: Box<dyn DisplaySeed> = display.release();
    assert_nothing_left_open(&before);
    for _ in 0..2 {
        let mut display = seed.acquire().map_err(|(error, _)| error).unwrap();
        // The old texture is gone with the renderer; drawing it is ignored, new ids do not repeat it.
        display.draw(&Quad {
            texture: old_texture,
            source: rect(0.0, 0.0, 4.0, 4.0),
            target: rect(0.0, 0.0, 4.0, 4.0),
            opacity: 1.0,
            tint: Colour::WHITE,
        });
        let texture = display
            .create_texture(&bitmap(4, 4, [0, 0, 0, 255]), Sampling::Nearest)
            .unwrap();
        assert_ne!(texture, old_texture);
        // Sounds stay loaded.
        display.play(sound);
        draw_frame(display.as_mut());
        seed = display.release();
        assert_nothing_left_open(&before);
    }
}

fn waker_ends_a_waiting_poll() {
    let mut display: Box<dyn Display> = Box::new(open());
    let waker = display.waker();
    // Events of the new window first.
    display.poll(Some(Duration::from_millis(50)), &mut Vec::new());

    let start = Instant::now();
    let thread = thread::spawn({
        let waker = waker.clone();
        move || {
            thread::sleep(Duration::from_millis(30));
            waker();
            waker();
        }
    });
    let mut events = Vec::new();
    display.poll(None, &mut events);
    thread.join().unwrap();
    assert!(events.contains(&InputEvent::Woken), "{events:?}");
    assert!(start.elapsed() < Duration::from_secs(1));

    // Calls coalesce; a later call wakes the next poll again.
    display.poll(Some(Duration::from_millis(20)), &mut events);
    assert_eq!(
        events.iter().filter(|e| **e == InputEvent::Woken).count(),
        1
    );
    waker();
    let events = poll_until(display.as_mut(), |events| {
        events.contains(&InputEvent::Woken)
    });
    assert!(!events.is_empty());

    // Without anything to report, poll returns after the wait.
    let start = Instant::now();
    let mut events = Vec::new();
    display.poll(Some(Duration::from_millis(30)), &mut events);
    assert!(events.is_empty(), "{events:?}");
    assert!(start.elapsed() >= Duration::from_millis(30));

    // A wake while released reaches the first poll after acquire; the old waker keeps working.
    let seed = display.release();
    waker();
    let mut display = seed.acquire().map_err(|(error, _)| error).unwrap();
    poll_until(display.as_mut(), |events| {
        events.contains(&InputEvent::Woken)
    });
    waker();
    poll_until(display.as_mut(), |events| {
        events.contains(&InputEvent::Woken)
    });
    drop(display.release());
}

fn quads_blend_premultiplied() {
    let mut display = open();
    // White at half alpha (premultiplied), opaque white, opaque red.
    let half = display
        .create_texture(&bitmap(2, 2, [128, 128, 128, 128]), Sampling::Nearest)
        .unwrap();
    let white = display
        .create_texture(&bitmap(2, 2, [255, 255, 255, 255]), Sampling::Nearest)
        .unwrap();
    let source = rect(0.0, 0.0, 2.0, 2.0);
    let quad = |texture, x, opacity, tint| Quad {
        texture,
        source,
        target: rect(x, 0.0, 10.0, 10.0),
        opacity,
        tint,
    };
    display.begin(Colour::BLACK);
    display.draw(&quad(half, 0.0, 1.0, Colour::WHITE));
    display.draw(&quad(white, 10.0, 0.5, Colour::WHITE));
    display.draw(&quad(white, 20.0, 1.0, Colour::rgba(255, 0, 0, 255)));
    display.draw(&quad(white, 30.0, 1.0, Colour::rgba(255, 255, 255, 128)));
    display.fill(rect(40.0, 0.0, 10.0, 10.0), Colour::rgba(0, 0, 255, 128));
    // Clipped to the left half of a quad.
    display.clip(Some(rect(50.0, 0.0, 5.0, 10.0)));
    display.draw(&quad(white, 50.0, 1.0, Colour::WHITE));
    display.clip(None);
    let frame = display.pixels().unwrap();
    let pixel = |x: u32, y: u32| {
        let at = ((y * frame.width + x) * 4) as usize;
        [frame.pixels[at], frame.pixels[at + 1], frame.pixels[at + 2]]
    };
    let near = |found: [u8; 3], wanted: [u8; 3]| {
        let close = found.iter().zip(wanted).all(|(f, w)| f.abs_diff(w) <= 3);
        assert!(close, "{found:?}, wanted {wanted:?}");
    };
    near(pixel(5, 5), [128, 128, 128]);
    near(pixel(15, 5), [128, 128, 128]);
    near(pixel(25, 5), [255, 0, 0]);
    near(pixel(35, 5), [128, 128, 128]);
    near(pixel(45, 5), [0, 0, 128]);
    near(pixel(52, 5), [255, 255, 255]);
    near(pixel(57, 5), [0, 0, 0]);
    near(pixel(5, 15), [0, 0, 0]);
    display.present();
}

/// A virtual joystick that SDL maps as a gamepad only through a mapping file.
struct VirtualPad {
    id: sys::SDL_JoystickID,
    joystick: *mut sys::SDL_Joystick,
}

impl VirtualPad {
    fn attach() -> VirtualPad {
        let mut desc = sys::SDL_VirtualJoystickDesc::new();
        desc.r#type = sys::SDL_JOYSTICK_TYPE_UNKNOWN.0 as u16;
        desc.vendor_id = 0x1234;
        desc.product_id = 0x5678;
        desc.naxes = 1;
        desc.nbuttons = 4;
        desc.name = c"ARL virtual joystick".as_ptr();
        // SAFETY: SDL runs (a display is open); the description outlives the call.
        unsafe {
            let id = sys::SDL_AttachVirtualJoystick(&desc);
            assert_ne!(id.0, 0, "{}", sdl3::get_error());
            let joystick = sys::SDL_OpenJoystick(id);
            assert!(!joystick.is_null());
            VirtualPad { id, joystick }
        }
    }

    fn guid(&self) -> String {
        let mut text = [0 as std::ffi::c_char; 33];
        // SAFETY: the buffer holds the 32 hex digits and the terminating zero.
        unsafe {
            let guid = sys::SDL_GetJoystickGUIDForID(self.id);
            sdl3::sys::guid::SDL_GUIDToString(guid, text.as_mut_ptr(), text.len() as i32);
            CStr::from_ptr(text.as_ptr()).to_str().unwrap().to_owned()
        }
    }

    fn set_button(&self, button: i32, down: bool) {
        // SAFETY: the joystick is open until SDL quits.
        assert!(unsafe { sys::SDL_SetJoystickVirtualButton(self.joystick, button, down) });
    }

    fn set_axis(&self, value: i16) {
        // SAFETY: as above.
        assert!(unsafe { sys::SDL_SetJoystickVirtualAxis(self.joystick, 0, value) });
    }

    fn detach(self) {
        // SAFETY: as above; the joystick is not used afterwards.
        unsafe {
            sys::SDL_CloseJoystick(self.joystick);
            assert!(sys::SDL_DetachVirtualJoystick(self.id));
        }
    }
}

fn gamepad_from_mapping_file() {
    // Without a mapping the joystick is no gamepad and the display reports nothing.
    let mut display = open();
    let pad = VirtualPad::attach();
    let guid = pad.guid();
    let mut events = Vec::new();
    display.poll(Some(Duration::from_millis(50)), &mut events);
    assert!(
        !events.iter().any(|e| matches!(e, InputEvent::PadAdded(_))),
        "{events:?}"
    );
    pad.set_button(0, true);
    display.poll(Some(Duration::from_millis(30)), &mut events);
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, InputEvent::PadButton { .. }))
    );
    pad.detach();
    drop(display);

    let folder = std::env::temp_dir().join(format!("arl-sdl-test-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let file = folder.join("gamecontrollerdb.txt");
    let text = format!(
        "# test\n{guid},ARL test pad,a:b0,b:b1,x:b2,y:b3,lefttrigger:+a0,platform:{platform},\n\
         {guid},Pad of another platform,a:b3,platform:Other,\n",
        platform = sdl3::get_platform()
    );
    fs::write(&file, text).unwrap();
    let options = Sdl3Options {
        title: "ARL test".into(),
        mappings: vec![file],
        ..Sdl3Options::default()
    };
    let mut display = Sdl3Display::open(options).unwrap();
    fs::remove_dir_all(&folder).unwrap();
    let pad = VirtualPad::attach();
    let events = poll_until(&mut display, |events| {
        events.iter().any(|e| matches!(e, InputEvent::PadAdded(_)))
    });
    let info = events
        .iter()
        .find_map(|e| match e {
            InputEvent::PadAdded(info) => Some(info.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(info.name, "ARL test pad");
    assert_eq!((info.vendor, info.product), (0x1234, 0x5678));
    assert_eq!(display.gamepads(), vec![info.clone()]);

    let pressed = |button, down| InputEvent::PadButton {
        pad: info.id,
        button,
        down,
    };
    pad.set_button(0, true);
    poll_until(&mut display, |events| {
        events.contains(&pressed(PadButton::South, true))
    });
    // A trigger reports its axis and, with hysteresis, a button.
    pad.set_axis(32767);
    let events = poll_until(&mut display, |events| {
        events.contains(&pressed(PadButton::LeftTrigger, true))
    });
    assert!(events.iter().any(|e| matches!(
        e,
        InputEvent::PadAxis { axis: PadAxis::LeftTrigger, value, .. } if *value > 0.99
    )));
    pad.set_axis(12000);
    let events = poll_until(&mut display, |events| {
        events
            .iter()
            .any(|e| matches!(e, InputEvent::PadAxis { .. }))
    });
    assert!(
        !events.contains(&pressed(PadButton::LeftTrigger, false)),
        "{events:?}"
    );
    pad.set_axis(0);
    poll_until(&mut display, |events| {
        events.contains(&pressed(PadButton::LeftTrigger, false))
    });

    pad.detach();
    poll_until(&mut display, |events| {
        events.contains(&InputEvent::PadRemoved(info.id))
    });
    assert!(display.gamepads().is_empty());
}

fn broken_input_gives_errors() {
    let mut display = open();
    assert!(display.load_sound(b"RIFF but no wave").is_err());
    let short = Bitmap {
        width: 4,
        height: 4,
        pixels: vec![0; 10],
    };
    assert!(display.create_texture(&short, Sampling::Linear).is_err());
    assert!(
        display
            .create_texture(&bitmap(0, 4, [0; 4]), Sampling::Linear)
            .is_err()
    );
}
